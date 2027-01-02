// Cuts a sung line into notes, and takes each note apart: its center, the slow way it wanders
// off, and the quick movement that makes it alive. Each of them can then be changed alone.
use crate::sung::Voice;

// The distance of two points that belong together in the lane. Nothing else is this close.
pub const GAP: f32 = 0.002;
// Measurements of a note in a second.
const PACE: f32 = 100.;
pub const SCALES: [(&str, &[i32]); 7] = [
    ("All notes", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
    ("Major", &[0, 2, 4, 5, 7, 9, 11]),
    ("Minor", &[0, 2, 3, 5, 7, 8, 10]),
    ("Harmonic minor", &[0, 2, 3, 5, 7, 8, 11]),
    ("Pentatonic major", &[0, 2, 4, 7, 9]),
    ("Pentatonic minor", &[0, 3, 5, 7, 10]),
    ("Blues", &[0, 3, 5, 6, 7, 10]),
];
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Scale {
    pub root: i32,
    pub kind: usize,
}
impl Scale {
    pub fn has(self, k: i32) -> bool {
        SCALES[self.kind].1.contains(&(k - self.root).rem_euclid(12))
    }
    pub fn near(self, key: f32) -> f32 {
        let c = key.round() as i32;
        (c - 6..=c + 6)
            .filter(|k| self.has(*k))
            .map(|k| k as f32)
            .min_by(|a, b| (a - key).abs().total_cmp(&(b - key).abs()))
            .unwrap_or(key.round())
    }
}
// How much of the center and of the wandering is corrected, and how much vibrato stays.
pub const WAYS: [(&str, [f32; 3]); 3] = [
    ("Light", [0.65, 0.25, 1.]),
    ("Natural", [0.92, 0.6, 1.]),
    ("Exact", [1., 0.95, 0.6]),
];
fn smooth(u: f32) -> f32 {
    let u = u.clamp(0., 1.);
    u * u * (3. - 2. * u)
}
// One sung note: what was recorded and what was asked of it.
#[derive(Clone)]
pub struct Tone {
    pub a: f32,
    pub b: f32,
    pub key: f32,
    // Time, detected pitch and loudness.
    pub line: Vec<[f32; 3]>,
    // The pitch without vibrato, for each point of the line.
    slow: Vec<f32>,
    pub shift: f32,
    pub center: f32,
    // How much of the slow wandering is taken away.
    pub firm: f32,
    pub vary: f32,
    // How long the way from the note before takes, as far as the two are moved differently.
    pub glide: f32,
}
impl Tone {
    pub fn new(line: Vec<[f32; 3]>, step: f32) -> Self {
        // A window as long as one and a half waves of a slow vibrato.
        const HALF: usize = 13;
        let n = line.len();
        let mut keys: Vec<f32> = line.iter().map(|p| p[1]).collect();
        keys.sort_by(f32::total_cmp);
        let usual = keys[n / 2];
        // A consonant at the end may be heard far off, and would pull the rest along.
        let tame = |k: usize| line[k][1].clamp(usual - 2., usual + 2.);
        let slow: Vec<f32> = (0..n)
            .map(|i| {
                // As far to one side as to the other, so a slope stays a slope.
                let half = HALF.min(i.max(3)).min((n - 1 - i).max(3));
                let (mut sum, mut all) = (0., 0.);
                for j in i.saturating_sub(half)..(i + half + 1).min(n) {
                    let u = (j as f32 - i as f32) / (half + 1) as f32;
                    let w = 0.5 + 0.5 * (std::f32::consts::PI * u).cos();
                    sum += w * tame(j);
                    all += w;
                }
                sum / all
            })
            .collect();
        // What the ear takes for the pitch: where the note rests and is loud, not its ends.
        let edge = (n / 4).min(9);
        let (mut sum, mut all) = (0f32, 1e-9f32);
        for i in edge..n - edge {
            let slope = (slow[(i + 2).min(n - 1)] - slow[i.saturating_sub(2)]).abs() / 4. * PACE;
            let w = (line[i][2] + 1e-5) / (1. + slope * slope * 0.05);
            sum += w * slow[i];
            all += w;
        }
        Self {
            a: line[0][0],
            b: line[n - 1][0] + step,
            key: sum / all,
            line,
            slow,
            shift: 0.,
            center: 0.,
            firm: 0.,
            vary: 1.,
            glide: 10. * step,
        }
    }
    pub fn edited(&self) -> bool {
        self.shift != 0. || self.center != 0. || self.firm != 0. || self.vary != 1.
    }
    pub fn reset(&mut self, step: f32) {
        (self.shift, self.center, self.firm, self.vary, self.glide) = (0., 0., 0., 1., 10. * step);
    }
    pub fn move_by(&mut self, semitones: f32) {
        if (self.shift + semitones).abs() <= 12.5 {
            self.shift += semitones;
        }
    }
    // In tune, as strongly as asked. A very short note has no time to wander.
    pub fn tune(&mut self, way: usize, step: f32) {
        let [center, firm, vary] = WAYS[way].1;
        let short = ((self.b - self.a) / step / 20.).clamp(0., 1.);
        (self.center, self.firm, self.vary) = (center, firm * short, 1. + (vary - 1.) * short);
    }
    pub fn target(&self, scale: Scale) -> f32 {
        let raw = self.key + self.shift;
        raw + self.center * (scale.near(raw) - raw)
    }
    // The center is not in these: how far the note has wandered, and its quick movement.
    fn parts(&self, x: f32) -> (f32, f32) {
        let k = self.line.partition_point(|p| p[0] <= x);
        let (i, j) = (k.saturating_sub(1), k.min(self.line.len() - 1));
        let (l, r) = (self.line[i], self.line[j]);
        let u = if r[0] > l[0] { ((x - l[0]) / (r[0] - l[0])).clamp(0., 1.) } else { 0. };
        let slow = self.slow[i] + (self.slow[j] - self.slow[i]) * u;
        let sung = l[1] + (r[1] - l[1]) * u;
        // The way into a note and out of it belongs to how it is sung.
        let edge = (self.b - self.a).min(0.8) * 0.25;
        let inside = smooth((x - self.a) / edge).min(smooth((self.b - x) / edge));
        // Who goes this far means it.
        let meant = |v: f32| v * (1. - smooth((v.abs() - 0.9) / 0.9));
        (meant(slow - self.key) * (0.25 + 0.75 * inside), meant((sung - slow) * 0.6) / 0.6)
    }
    // How far the audio moves at one moment, in semitones.
    pub fn delta(&self, x: f32, scale: Scale) -> f32 {
        let (wander, quick) = self.parts(x);
        self.target(scale) - self.key - wander * self.firm + quick * (self.vary - 1.)
    }
    pub fn split(&self, x: f32, step: f32) -> Option<(Self, Self)> {
        let k = self.line.partition_point(|p| p[0] < x);
        if k < 3 || self.line.len() - k < 3 {
            return None;
        }
        let half = |line: &[[f32; 3]]| Self { ..self.like(Self::new(line.to_vec(), step)) };
        let (mut l, mut r) = (half(&self.line[..k]), half(&self.line[k..]));
        l.b = r.a;
        r.b = self.b;
        r.glide = 10. * step;
        Some((l, r))
    }
    // Another note with what was asked of this one.
    fn like(&self, other: Self) -> Self {
        Self { shift: self.shift, center: self.center, firm: self.firm, vary: self.vary, glide: self.glide, ..other }
    }
}
// Two notes that follow each other without a breath.
pub fn joined(l: &Tone, r: &Tone) -> bool {
    r.a - l.b < 0.05
}
pub fn join(l: &Tone, r: &Tone, step: f32) -> Tone {
    let all: Vec<_> = l.line.iter().chain(&r.line).copied().collect();
    let longer = if l.b - l.a >= r.b - r.a { l } else { r };
    let mut t = longer.like(Tone::new(all, step));
    (t.a, t.b, t.glide) = (l.a, r.b, l.glide);
    t
}
// Two notes that touch, with their border somewhere else.
pub fn part(l: &Tone, r: &Tone, x: f32, step: f32) -> Option<(Tone, Tone)> {
    let (mut a, mut b) = join(l, r, step).split(x, step)?;
    (a, b) = (l.like(a), r.like(b));
    Some((a, b))
}
// Half of the way between two notes, on either side of their border.
fn reach(l: &Tone, r: &Tone) -> f32 {
    (r.glide * 0.5).min((l.b - l.a) * 0.4).min((r.b - r.a) * 0.4)
}
// How far the audio moves at one moment of a note, with the ways from and to its neighbours.
pub fn moved(tones: &[Tone], i: usize, x: f32, scale: Scale) -> f32 {
    let t = &tones[i];
    let own = t.delta(x, scale);
    let blend = |l: &Tone, r: &Tone| {
        let h = reach(l, r).max(GAP * 2.);
        let u = smooth((x - r.a + h) / (h * 2.));
        l.delta(x, scale) * (1. - u) + r.delta(x, scale) * u
    };
    if let Some(l) = i.checked_sub(1).map(|k| &tones[k]).filter(|l| joined(l, t)) {
        if x < t.a + reach(l, t) {
            return blend(l, t);
        }
    }
    if let Some(r) = tones.get(i + 1).filter(|r| joined(t, r)) {
        if x > r.a - reach(t, r) {
            return blend(t, r);
        }
    }
    own
}
// All of it as points of time and semitones. Every note starts with two that are a `GAP` apart.
pub fn curve(tones: &[Tone], step: f32, scale: Scale) -> Vec<[f32; 2]> {
    let mut out: Vec<[f32; 2]> = vec![];
    for (i, t) in tones.iter().enumerate() {
        let value = |x: f32| [x, moved(tones, i, x, scale)];
        out.push([t.a - GAP, value(t.a)[1]]);
        out.push(value(t.a));
        let end = t.b - GAP * 2.;
        let count = ((end - t.a) / step) as usize;
        let inner: Vec<_> = (1..count).map(|k| value(t.a + k as f32 * step)).chain([value(end)]).collect();
        // Points on a straight line say nothing.
        let mut from = value(t.a);
        let mut kept = 0;
        for k in 1..inner.len() {
            let to = inner[k];
            let straight = inner[kept..k].iter().all(|p| {
                let u = (p[0] - from[0]) / (to[0] - from[0]);
                (from[1] + (to[1] - from[1]) * u - p[1]).abs() < 0.006
            });
            if !straight || k - kept > 60 {
                from = inner[k - 1];
                out.push(from);
                kept = k;
            }
        }
        out.extend(inner.last());
    }
    out
}

// The stretch of the recording from `from` to `to`, cut into notes.
pub fn analyze(voice: &Voice, hz: u32, from: usize, to: usize, at: f32, bpm: f32) -> Vec<Tone> {
    let step = bpm / 15. / PACE;
    let hop = hz as f64 / PACE as f64;
    let count = (to.saturating_sub(from) as f64 / hop) as usize;
    let spot = |n: usize| ((from as f64 + n as f64 * hop) * crate::sung::RATE as f64 / hz as f64).round() as usize;
    let middle = |list: &mut Vec<f32>| {
        list.sort_by(f32::total_cmp);
        list.get(list.len() / 2).copied()
    };
    let key = |k: usize| voice.line.get(k).filter(|p| p[0] > 0.).map(|p| 69. + 12. * (p[0] / 440.).log2());
    let mut found: Vec<Option<[f32; 3]>> = (0..count)
        .map(|n| {
            let k = spot(n);
            key(k)?;
            let mut near: Vec<f32> = (k.saturating_sub(2)..k + 3).filter_map(key).collect();
            Some([at + n as f32 * step, middle(&mut near)?, voice.line[k][1]])
        })
        .collect();
    // A moment that is heard an octave off goes back to what is around it.
    for n in 0..count {
        let Some(p) = found[n] else { continue };
        let mut near: Vec<f32> = found[n.saturating_sub(18)..(n + 19).min(count)].iter().flatten().map(|p| p[1]).collect();
        let off = p[1] - middle(&mut near).unwrap();
        if (off.abs() - 12.).abs() < 1.2 {
            found[n].as_mut().unwrap()[1] -= 12. * off.signum();
        }
    }
    let loud = |n: usize| voice.line.get(spot(n)).map_or(0., |p| p[1]).max(1e-5);
    // Where it gets much softer for a moment, a new syllable begins.
    let dip = |n: usize| {
        let here = loud(n);
        let most = |a: usize, b: usize| (a..b.min(count)).map(loud).fold(0f32, f32::max);
        let least = (n.saturating_sub(4)..(n + 5).min(count)).all(|k| loud(k) >= here);
        if least { 20. * (most(n.saturating_sub(12), n).min(most(n + 1, n + 13)) / here).max(1.).log10() } else { 0. }
    };
    let mut tones: Vec<Tone> = vec![];
    let mut n = 0;
    while n < count {
        if found[n].is_none() {
            n += 1;
            continue;
        }
        // A breath of less than four hundredths does not end a phrase.
        let (start, mut end, mut k) = (n, n + 1, n + 1);
        while k < count && k - end < 4 {
            if found[k].is_some() {
                end = k + 1;
            }
            k += 1;
        }
        n = end;
        let run: Vec<(usize, [f32; 3])> = (start..end).filter_map(|k| Some((k, found[k]?))).collect();
        for (i, j) in phrase(&run, &dip) {
            tones.push(Tone::new(run[i..j].iter().map(|p| p.1).collect(), step));
        }
    }
    // Notes that touch share one border.
    for i in 1..tones.len() {
        if tones[i].a - tones[i - 1].b < step * 3. {
            tones[i - 1].b = tones[i].a;
        }
    }
    tones
}
// The borders of the notes in one phrase: the fewest level stretches that explain the line.
// A vibrato stays around its level and a glide crosses over, so neither makes notes.
fn phrase(run: &[(usize, [f32; 3])], dip: &dyn Fn(usize) -> f32) -> Vec<(usize, usize)> {
    const FINE: f32 = 8.;
    const NEW: f32 = 5.;
    const LEAST: usize = 7;
    let (lo, hi) = run.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.1[1]), a.1.max(p.1[1])));
    let states = ((hi - lo) * FINE) as usize + 2;
    let mut cost = vec![0f32; states];
    let mut best = vec![0usize; run.len()];
    let mut back: Vec<Vec<bool>> = Vec::with_capacity(run.len());
    let mut top: Vec<f32> = run.iter().map(|p| p.1[2]).collect();
    top.sort_by(f32::total_cmp);
    let usual = top[top.len() / 2].max(1e-6);
    let dips: Vec<f32> = run.iter().enumerate().map(|(i, p)| {
        let breath = i > 0 && p.0 > run[i - 1].0 + 1;
        if breath { 6. } else { dip(p.0) }
    }).collect();
    for (i, (_, p)) in run.iter().enumerate() {
        let (at, least) = cost.iter().copied().enumerate().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        best[i] = at;
        let fresh = least + NEW * (1. - dips[i] / 10.).clamp(0.2, 1.);
        // Soft ends are often sung past the note.
        let weight = (p[2] / usual).clamp(0.25, 1.);
        let mut moved = vec![false; states];
        for (s, c) in cost.iter_mut().enumerate() {
            if i > 0 && fresh < *c {
                *c = fresh;
                moved[s] = true;
            }
            let far = (p[1] - lo - s as f32 / FINE).abs();
            *c += (far - 0.2).clamp(0., 2.5) * weight;
        }
        back.push(moved);
    }
    let mut s = (0..states).min_by(|a, b| cost[*a].total_cmp(&cost[*b])).unwrap();
    let mut cuts = vec![run.len()];
    for i in (1..run.len()).rev() {
        if back[i][s] {
            cuts.push(i);
            s = best[i];
        }
    }
    // The same note again, after a clear pause in the sound.
    cuts.extend((LEAST..run.len().saturating_sub(LEAST)).filter(|&i| dips[i] > 9.));
    cuts.push(0);
    cuts.sort();
    cuts.dedup();
    let mut list: Vec<(usize, usize)> = cuts.windows(2).map(|w| (w[0], w[1])).collect();
    let level = |(i, j): (usize, usize)| {
        let edge = (j - i) / 4;
        let mut all: Vec<f32> = run[i + edge..j - edge].iter().map(|p| p.1[1]).collect();
        all.sort_by(f32::total_cmp);
        all[all.len() / 2]
    };
    // A jump for a moment is a consonant and not a note. What is too short goes to the neighbour that is closer, and two notes that are almost
    // the same are one that wandered.
    while list.len() > 1 {
        let found = (0..list.len()).find(|&i| {
            let far = |k: Option<usize>| k.and_then(|k| list.get(k)).is_none_or(|s| (level(*s) - level(list[i])).abs() > 4.5);
            list[i].1 - list[i].0 < LEAST + 2 && far(i.checked_sub(1)) && far(Some(i + 1))
        });
        let Some(i) = found else { break };
        list.remove(i);
    }
    loop {
        let odd = (0..list.len()).filter(|&i| list[i].1 - list[i].0 < LEAST).min_by_key(|&i| list[i].1 - list[i].0);
        let whole = |i: usize| list.get(i + 1).is_some_and(|n| n.0 == list[i].1);
        let pair = odd.filter(|&i| whole(i) || i > 0 && whole(i - 1)).map(|i| {
            let far = |k: usize| (level(list[k]) - level(list[i])).abs();
            if i == 0 || !whole(i - 1) || whole(i) && far(i + 1) < far(i - 1) { i } else { i - 1 }
        });
        let pair = pair.or_else(|| (0..list.len().saturating_sub(1)).find(|&i| whole(i) && dips[list[i].1] < 5. && (level(list[i]) - level(list[i + 1])).abs() < 0.55));
        let Some(i) = pair else { break };
        list[i].1 = list[i + 1].1;
        list.remove(i + 1);
    }
    list.retain(|s| s.1 - s.0 >= LEAST - 1);
    list
}

// Reads earlier edits back from the points of the lane, in semitones.
pub fn recall(tones: &mut Vec<Tone>, pts: &[[f32; 2]], step: f32, scale: Scale) {
    tones.iter_mut().for_each(|t| t.reset(step));
    let (Some(first), Some(last)) = (tones.first().map(|t| t.a), tones.last().map(|t| t.b)) else { return };
    let close = |a: f32, b: f32| b - a < GAP * 1.6;
    // Each note starts with two points beside each other. The one before them ends a note.
    let starts: Vec<(f32, f32)> = (1..pts.len().saturating_sub(1))
        .filter(|&k| close(pts[k - 1][0], pts[k][0]) && !close(pts[k][0], pts[k + 1][0]))
        .map(|k| (pts[k][0], if k > 1 { pts[k - 2][0] + GAP * 2. } else { f32::MIN }))
        .filter(|s| s.0 > first - step && s.0 < last)
        .collect();
    if starts.is_empty() {
        return;
    }
    // The borders are where they were left, whatever would be found today.
    let all: Vec<[f32; 3]> = tones.iter().flat_map(|t| &t.line).copied().collect();
    let close_by = |x: f32| tones.iter().flat_map(|t| [t.a, t.b]).find(|b| (b - x).abs() < GAP * 2.);
    let made: Vec<Tone> = (0..starts.len())
        .filter_map(|i| {
            let a = starts[i].0;
            let b = match starts.get(i + 1) {
                Some(s) => s.1.min(s.0),
                None => pts.iter().rev().find(|p| p[0] < last).map_or(last, |p| p[0] + GAP * 2.).max(a + step),
            };
            let line: Vec<_> = all.iter().filter(|p| p[0] > a - step * 0.4 && p[0] < b - step * 0.4).copied().collect();
            (line.len() >= 3).then(|| {
                let mut t = Tone::new(line, step);
                (t.a, t.b) = (close_by(a).unwrap_or(a), close_by(b).unwrap_or(b));
                t
            })
        })
        .collect();
    // A lane that was drawn by hand has no notes in it.
    if made.iter().map(|t| t.b - t.a).sum::<f32>() > tones.iter().map(|t| t.b - t.a).sum::<f32>() * 0.5 {
        *tones = made;
    }
    for i in 0..tones.len() {
        let near = |k: Option<usize>| k.and_then(|k| tones.get(k)).is_some();
        let t = &tones[i];
        let edge = ((t.b - t.a) * 0.3).min(step * 12.);
        let (a, b) = (if near(i.checked_sub(1)) { t.a + edge } else { t.a }, if near(Some(i + 1)) { t.b - edge } else { t.b - GAP * 3. });
        // What was asked of the note explains the curve: one part is level, one follows the
        // slow way and one the quick one. A part that is not there says nothing.
        let rows: Vec<([f32; 3], f32)> = (t.line.iter())
            .filter(|p| p[0] >= a && p[0] <= b && !crate::project::outside_clip(pts, p[0]))
            .map(|p| {
                let (wander, quick) = t.parts(p[0]);
                ([1., -wander, quick], at(pts, p[0]))
            })
            .collect();
        if rows.is_empty() {
            continue;
        }
        let n = rows.len() as f32;
        let mut m = [[0f32; 4]; 3];
        for (r, v) in &rows {
            for i in 0..3 {
                for j in 0..3 {
                    m[i][j] += r[i] * r[j] / n;
                }
                m[i][3] += r[i] * v / n;
            }
        }
        (1..3).for_each(|k| m[k][k] += 2e-6);
        for i in 0..3 {
            let d = m[i][i];
            m[i].iter_mut().for_each(|v| *v /= d);
            for j in (0..3).filter(|j| *j != i) {
                let u = m[j][i];
                for k in 0..4 {
                    m[j][k] -= u * m[i][k];
                }
            }
        }
        let [moved, firm, vary] = m.map(|r| r[3]);
        let t = &mut tones[i];
        if firm.abs() > 0.03 {
            t.firm = firm.clamp(0., 1.);
        }
        if vary.abs() > 0.03 {
            t.vary = (1. + vary).clamp(0., 2.);
        }
        if moved.abs() > 0.012 {
            // Whole steps and a part of the way to the closest note, if that explains it.
            let way = [0., 1., -1.].map(|d| (moved - (scale.near(t.key) - t.key) * 0.5).round() + d);
            let found = way.into_iter().find_map(|whole| {
                let raw = t.key + whole;
                let e = scale.near(raw) - raw;
                let part = if e.abs() > 0.01 { (moved - whole) / e } else { 0. };
                let fits = (-0.03..=1.03).contains(&part) && (whole + part.clamp(0., 1.) * e - moved).abs() < 0.02;
                fits.then_some((whole, part.clamp(0., 1.)))
            });
            (t.shift, t.center) = found.unwrap_or((moved, 0.));
        }
    }
    // How long each way takes shows at the borders.
    for i in 1..tones.len() {
        if !joined(&tones[i - 1], &tones[i]) {
            continue;
        }
        let miss = |tones: &[Tone], g: f32| {
            let mut pair = [tones[i - 1].clone(), tones[i].clone()];
            pair[1].glide = g;
            let edge = pair[1].a;
            let all: f32 = (-12..=12)
                .map(|k| edge + k as f32 * step)
                .filter(|x| *x > pair[0].a && *x < pair[1].b - GAP * 3.)
                .map(|x| (moved(&pair, usize::from(x >= edge), x, Scale::default()) - at(pts, x)).powi(2))
                .sum();
            all
        };
        let usual = miss(tones, tones[i].glide);
        if let Some((g, least)) = (0..=25).map(|k| k as f32 * step).map(|g| (g, miss(tones, g))).min_by(|a, b| a.1.total_cmp(&b.1)) {
            if least < usual * 0.8 - 1e-4 {
                tones[i].glide = g;
            }
        }
    }
}
pub fn at(pts: &[[f32; 2]], x: f32) -> f32 {
    let k = pts.partition_point(|p| p[0] <= x);
    let (Some(l), Some(r)) = (pts.get(k.saturating_sub(1)), pts.get(k.min(pts.len().max(1) - 1))) else {
        return 0.;
    };
    if r[0] <= l[0] {
        return l[1];
    }
    l[1] + (r[1] - l[1]) * (x - l[0]) / (r[0] - l[0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Frame;
    const HZ: u32 = 48000;
    const STEP: f32 = 120. / 1500.;
    // A voice that sings `key` at every moment.
    fn sung(seconds: f32, key: impl Fn(f32) -> f32) -> Vec<Frame> {
        let (mut phase, mut z) = (0f32, [[0f32; 2]; 3]);
        (0..(seconds * HZ as f32) as usize)
            .map(|i| {
                phase += 440. * 2f32.powf((key(i as f32 / HZ as f32) - 69.) / 12.) / HZ as f32;
                let x = if phase >= 1. { phase -= 1.; 1. } else { 0. };
                let mut y = 0.;
                for (z, (f, w, g)) in z.iter_mut().zip([(700f32, 90f32, 1f32), (1220., 110., 0.6), (2600., 160., 0.35)]) {
                    let r = (-std::f32::consts::PI * w / HZ as f32).exp();
                    let v = x * g + 2. * r * (std::f32::consts::TAU * f / HZ as f32).cos() * z[0] - r * r * z[1];
                    *z = [v, z[0]];
                    y += v;
                }
                [y * 0.06; 2]
            })
            .collect()
    }
    fn notes(x: &[Frame]) -> Vec<Tone> {
        analyze(&Voice::find(x, HZ), HZ, 0, x.len(), 0., 120.)
    }
    fn vibrato(t: f32) -> f32 {
        0.3 * (t * 5.5 * std::f32::consts::TAU).sin()
    }
    #[test]
    fn a_note_that_wanders_becomes_steady_and_keeps_its_vibrato() {
        // It starts a third of a semitone low, and ends as much too high.
        let x = sung(2., |t| 57.1 + (t - 1.) * 0.45 + vibrato(t));
        let mut t = notes(&x);
        assert_eq!(t.len(), 1);
        t[0].tune(1, STEP);
        let pts = curve(&t, STEP, Scale::default());
        let (v, mut s) = (Voice::find(&x, HZ), crate::sung::Singer::default());
        let read = |p: f64| x.get(p as usize).copied().unwrap_or_default();
        let y: Vec<Frame> = (0..x.len())
            .map(|i| s.next(&v, i as f64, 2f64.powf(at(&pts, i as f32 / HZ as f32 * 8.) as f64 / 12.), HZ as f64, &read))
            .collect();
        let now = &notes(&y)[0];
        let part = |t: &Tone, a: f32, b: f32| -> Vec<f32> { t.line.iter().filter(|p| p[0] > a * 8. && p[0] < b * 8.).map(|p| p[1]).collect() };
        let mean = |v: Vec<f32>| v.iter().sum::<f32>() / v.len() as f32;
        // Whole waves of the vibrato.
        let (begin, end) = (mean(part(now, 0.3, 0.664)), mean(part(now, 1.3, 1.664)));
        assert!((begin - 57.).abs() < 0.13 && (end - 57.).abs() < 0.13, "{begin} {end}");
        let wide = |v: Vec<f32>| v.iter().copied().fold(f32::MIN, f32::max) - v.iter().copied().fold(f32::MAX, f32::min);
        let left = wide(part(now, 0.8, 1.2));
        assert!((0.48..0.75).contains(&left), "{left}");
    }
    #[test]
    fn vibrato_and_glides_make_no_notes() {
        // Three notes with a glide of a tenth of a second between them, and one sung twice.
        let keys = [57f32, 60., 59.];
        let x = sung(1.8, |t| {
            let (k, u) = (((t / 0.6) as usize).min(2), t % 0.6);
            let before = keys[k.saturating_sub(1)];
            before + (keys[k] - before) * smooth(u / 0.1) + vibrato(t) * 1.6
        });
        let t = notes(&x);
        assert_eq!(t.len(), 3, "{:?}", t.iter().map(|t| t.key).collect::<Vec<_>>());
        t.iter().zip(keys).for_each(|(t, k)| assert!((t.key - k).abs() < 0.2, "{} {k}", t.key));
        let mut y = sung(1.2, |_| 57.);
        for (i, v) in y.iter_mut().enumerate() {
            let soft = ((i as f32 / HZ as f32 - 0.6).abs() / 0.05).clamp(0.05, 1.);
            *v = [v[0] * soft; 2];
        }
        assert_eq!(notes(&y).len(), 2);
    }
    #[test]
    fn edits_are_read_back_and_borders_stay_where_they_are_put() {
        let x = sung(1.8, |t| [57.2f32, 59.7, 62.1][((t / 0.6) as usize).min(2)] + vibrato(t) + 0.3 * (t * 4.).sin());
        let found = notes(&x);
        assert_eq!(found.len(), 3);
        let s = Scale { root: 0, kind: 1 };
        let mut t = found.clone();
        t[0].tune(1, STEP);
        (t[1].shift, t[1].firm, t[1].vary, t[1].glide) = (-1.5, 0.8, 0.4, 2. * STEP);
        let (l, r) = part(&t[1], &t[2], t[2].a - 8. * STEP, STEP).unwrap();
        t.splice(1..3, [l, r]);
        let (l, r) = t[0].split(t[0].a + 20. * STEP, STEP).unwrap();
        t.splice(0..1, [l, r]);
        let want = curve(&t, STEP, s);
        let mut back = found.clone();
        recall(&mut back, &want, STEP, s);
        assert_eq!(back.len(), 4);
        for (a, b) in t.iter().zip(&back) {
            assert!((a.a - b.a).abs() < 0.01 && (a.b - b.b).abs() < 0.01, "{} {} {} {}", a.a, b.a, a.b, b.b);
            for (x, y) in [(a.target(s), b.target(s)), (a.firm, b.firm), (a.vary, b.vary)] {
                assert!((x - y).abs() < 0.12, "{x} {y}");
            }
        }
        let now = curve(&back, STEP, s);
        let miss = (0..1400).map(|k| k as f32 * 0.01 + 0.1).map(|x| (at(&want, x) - at(&now, x)).abs()).sum::<f32>() / 1400.;
        assert!(miss < 0.03, "{miss}");
        // Two that are joined are one again, and an empty lane is the recording.
        assert_eq!(join(&t[0], &t[1], STEP).line.len(), found[0].line.len());
        recall(&mut back, &[], STEP, s);
        assert!(!back.iter().any(Tone::edited));
    }
}
