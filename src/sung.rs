// Moves the pitch of a voice and leaves its character alone. Every vibration of the voice is
// found once. Then the same vibrations are placed closer together or further apart, each at its
// own speed, so the vowels keep their colour. Breath and consonants are not touched at all.
use crate::project::Frame;

// Measurements of the pitch in a second.
pub const RATE: u32 = 200;
const LOW: f32 = 65.;
const HIGH: f32 = 1050.;

#[derive(Default)]
pub struct Voice {
    // Frequency and loudness, `RATE` times a second. Zero where nothing is sung.
    pub line: Vec<[f32; 2]>,
    // Where the vibrations are in the recording, and which connected stretch each belongs to.
    marks: Vec<(f64, u32)>,
    // Whether this is one voice, and not a chord or a drum.
    pub single: bool,
}
impl Voice {
    pub fn find(data: &[Frame], hz: u32) -> Self {
        let line = pitch(data, hz);
        let loud: f32 = line.iter().map(|p| p[1] * p[1]).sum();
        let sung: f32 = line.iter().filter(|p| p[0] > 0.).map(|p| p[1] * p[1]).sum();
        let single = loud > 0. && sung > loud * 0.5 && !whistle(data, hz, &line);
        let marks = if single { marks(data, hz, &line) } else { vec![] };
        Self { line, marks, single }
    }
    fn at(&self, pos: f64) -> usize {
        self.marks.partition_point(|m| m.0 <= pos)
    }
    fn near(&self, pos: f64) -> Option<usize> {
        let k = self.at(pos);
        let far = |i: usize| self.marks.get(i).map_or(f64::MAX, |m| (m.0 - pos).abs());
        let i = if k > 0 && far(k - 1) < far(k) { k - 1 } else { k };
        self.marks.get(i).map(|_| i)
    }
    // Distance to the next and the previous vibration of the same stretch.
    fn gap(&self, i: usize, next: bool) -> Option<f64> {
        let j = if next { i + 1 } else { i.checked_sub(1)? };
        let (a, b) = (self.marks[i], self.marks.get(j)?);
        (a.1 == b.1).then(|| (a.0 - b.0).abs())
    }
    fn period(&self, i: usize) -> Option<f64> {
        match (self.gap(i, false), self.gap(i, true)) {
            (Some(a), Some(b)) => Some((a + b) * 0.5),
            (a, b) => a.or(b),
        }
    }
}
// A tone without overtones has no vowel to keep, and would fade away from its own pitch.
fn whistle(data: &[Frame], hz: u32, line: &[[f32; 2]]) -> bool {
    let (mut both, mut own) = (0f64, 0f64);
    for (n, p) in line.iter().enumerate().filter(|(_, p)| p[0] > 0.) {
        let (a, half) = ((n as u64 * hz as u64 / RATE as u64) as usize, (hz as f32 / p[0] * 0.5).round() as usize);
        let Some(x) = data.get(a..a + half * 3) else { continue };
        for i in (0..half * 2).step_by((half / 40).max(1)) {
            let (u, v) = ((x[i][0] + x[i][1]) as f64, (x[i + half][0] + x[i + half][1]) as f64);
            both += u * v;
            own += (u * u + v * v) * 0.5;
        }
    }
    both < own * -0.94
}
// The pitch over time. Several guesses for every moment, then the smoothest way through them.
fn pitch(data: &[Frame], hz: u32) -> Vec<[f32; 2]> {
    const GUESSES: usize = 6;
    let stride = (hz / 12000).max(1) as usize;
    let rate = hz as f32 / stride as f32;
    let low: Vec<f32> = data
        .chunks(stride)
        .map(|c| c.iter().map(|x| x[0] + x[1]).sum::<f32>() / (c.len() * 2) as f32)
        .collect();
    let (first, last) = (((rate / HIGH) as usize).max(3), (rate / LOW).ceil() as usize + 1);
    let size = (rate * 0.022) as usize;
    let count = (data.len() as u64 * RATE as u64 / hz as u64) as usize;
    let mut sums = vec![0f64; low.len() + 1];
    for (i, v) in low.iter().enumerate() {
        sums[i + 1] = sums[i] + (*v as f64).powi(2);
    }
    let energy = |a: usize, n: usize| (sums[a + n] - sums[a]) as f32;
    // Lag, and how well the sound repeats after it.
    let look = |n: usize| -> (f32, [(f32, f32); GUESSES]) {
        let mut out = [(0f32, 0f32); GUESSES];
        let mid = (n as f64 * rate as f64 / RATE as f64) as usize;
        let half = (size + last) / 2;
        if mid < half || mid + half + 2 > low.len() {
            return (0., out);
        }
        let loud = (energy(mid - size / 2, size) / size as f32).sqrt();
        if loud < 0.0015 {
            return (loud, out);
        }
        let mut scores = [0f32; 260];
        let last = last.min(258);
        for (k, s) in scores.iter_mut().enumerate().take(last + 1).skip(first - 1) {
            let a = mid - (size + k) / 2;
            let (x, y) = (&low[a..a + size], &low[a + k..a + k + size]);
            let mut lanes = [0f32; 8];
            for (x, y) in x.chunks_exact(8).zip(y.chunks_exact(8)) {
                for i in 0..8 {
                    lanes[i] += x[i] * y[i];
                }
            }
            *s = 2. * lanes.iter().sum::<f32>() / (energy(a, size) + energy(a + k, size) + 1e-9);
        }
        for k in first..last {
            let (l, c, r) = (scores[k - 1], scores[k], scores[k + 1]);
            if c < 0.4 || c < l || c <= r {
                continue;
            }
            let bend = l - 2. * c + r;
            let shift = if bend < -1e-7 { (0.5 * (l - r) / bend).clamp(-0.5, 0.5) } else { 0. };
            let best = c - 0.25 * (l - r) * shift;
            // Twice the period repeats just as well, so the shorter one is preferred a little.
            let worth = best - 0.06 * (k as f32 / first as f32).log2() / 4.;
            let weak = (0..GUESSES).min_by(|a, b| out[*a].1.total_cmp(&out[*b].1)).unwrap();
            if worth > out[weak].1 {
                out[weak] = (k as f32 + shift, worth);
            }
        }
        (loud, out)
    };
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 6);
    let part = count.div_ceil(workers).max(1);
    let seen: Vec<(f32, [(f32, f32); GUESSES])> = std::thread::scope(|s| {
        let jobs: Vec<_> = (0..workers)
            .map(|w| {
                let look = &look;
                s.spawn(move || (w * part..((w + 1) * part).min(count)).map(look).collect::<Vec<_>>())
            })
            .collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
    });
    // State 0 is silence or breath, the others are the guesses.
    let mut cost = [0f32; GUESSES + 1];
    let mut back: Vec<[u8; GUESSES + 1]> = Vec::with_capacity(count);
    for n in 0..count {
        let mut now = [f32::MAX; GUESSES + 1];
        let mut from = [0u8; GUESSES + 1];
        for s in 0..=GUESSES {
            let own = match s {
                0 => 0.34,
                _ if seen[n].1[s - 1].1 > 0. => 1. - seen[n].1[s - 1].1,
                _ => continue,
            };
            for p in 0..=GUESSES {
                if cost[p] == f32::MAX {
                    continue;
                }
                let step = match (p, s) {
                    (0, 0) => 0.,
                    (0, _) | (_, 0) => 0.2,
                    _ => {
                        let far = (seen[n].1[s - 1].0 / seen[n - 1].1[p - 1].0).log2().abs();
                        (far * 2.2).min(0.9)
                    }
                };
                if cost[p] + step + own < now[s] {
                    (now[s], from[s]) = (cost[p] + step + own, p as u8);
                }
            }
        }
        let least = now.iter().copied().fold(f32::MAX, f32::min);
        now.iter_mut().filter(|v| **v < f32::MAX).for_each(|v| *v -= least);
        cost = now;
        back.push(from);
    }
    let mut s = (0..=GUESSES).min_by(|a, b| cost[*a].total_cmp(&cost[*b])).unwrap_or(0);
    let mut line = vec![[0f32; 2]; count];
    for n in (0..count).rev() {
        line[n] = [if s > 0 { rate / seen[n].1[s - 1].0 } else { 0. }, seen[n].0];
        s = back[n][s] as usize;
    }
    // A voice does not sing for two hundredths of a second.
    let mut i = 0;
    while i < count {
        let n = line[i..].iter().take_while(|p| (p[0] > 0.) == (line[i][0] > 0.)).count();
        if line[i][0] > 0. && n < 5 {
            line[i..i + n].iter_mut().for_each(|p| p[0] = 0.);
        }
        i += n;
    }
    line
}
// One mark for every vibration, each where the sound looks most like the one before.
fn marks(data: &[Frame], hz: u32, line: &[[f32; 2]]) -> Vec<(f64, u32)> {
    let hop = hz as f64 / RATE as f64;
    let mono = |i: i64| usize::try_from(i).ok().and_then(|i| data.get(i)).map_or(0., |v| v[0] + v[1]);
    let period = |pos: f64| {
        let k = (pos / hop).round() as usize;
        let f = line.get(k).map_or(0., |p| p[0]);
        (f > 0.).then(|| hz as f64 / f as f64)
    };
    let mut out = vec![];
    let (mut i, mut run) = (0, 0u32);
    while i < line.len() {
        let n = line[i..].iter().take_while(|p| (p[0] > 0.) == (line[i][0] > 0.)).count();
        if line[i][0] == 0. {
            i += n;
            continue;
        }
        // From the loudest moment to both ends.
        let top = (i..i + n).max_by(|a, b| line[*a][1].total_cmp(&line[*b][1])).unwrap();
        let p = hz as f64 / line[top][0] as f64;
        let from = (top as f64 * hop - p * 0.5) as i64;
        let peak = (from..from + p as i64 + 1)
            .max_by(|a, b| mono(*a).abs().total_cmp(&mono(*b).abs()))
            .unwrap_or(from) as f64;
        let walk = |forward: bool| {
            let mut list = vec![];
            let mut at = peak;
            while let Some(p) = period(at) {
                let sign = if forward { 1. } else { -1. };
                let guess = (at + sign * p).round() as i64;
                let (half, reach) = ((p * 0.7) as i64, ((p * 0.14) as i64).max(2));
                // Long vibrations need not be compared at every sample.
                let skip = (p as usize / 120).max(1);
                let base = at.round() as i64;
                let old: Vec<f32> = (-half..=half).step_by(skip).map(|d| mono(base + d)).collect();
                let score = |g: i64| {
                    let (mut both, mut own) = (0f32, 1e-9f32);
                    for (x, d) in old.iter().zip((-half..=half).step_by(skip)) {
                        let y = mono(g + d);
                        both += x * y;
                        own += y * y;
                    }
                    both / own.sqrt()
                };
                let best = (guess - reach..=guess + reach)
                    .map(|g| (g, score(g)))
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .unwrap();
                let (l, c, r) = (score(best.0 - 1), best.1, score(best.0 + 1));
                let bend = l - 2. * c + r;
                let fine = if bend < -1e-9 { (0.5 * (l - r) / bend).clamp(-0.5, 0.5) as f64 } else { 0. };
                // The fraction of the last mark was not in the comparison.
                let next = best.0 as f64 + fine + (at - base as f64);
                if next < 0. || next >= data.len() as f64 || (next - at) * sign < p * 0.5 {
                    break;
                }
                list.push(next);
                at = next;
            }
            list
        };
        let mut all = walk(false);
        all.reverse();
        all.push(peak);
        all.extend(walk(true));
        // Two stretches may meet.
        let after = out.last().map_or(f64::MIN, |m: &(f64, u32)| m.0 + 1.);
        out.extend(all.into_iter().filter(|m| *m > after).map(|m| (m, run)));
        run += 1;
        i += n;
    }
    out
}

const MOST: usize = 12;
#[derive(Clone, Copy, Default)]
struct Pulse {
    // Where it is heard, and where it was recorded.
    at: f64,
    from: f64,
    left: f64,
    right: f64,
    gain: f32,
    mark: Option<u32>,
    // The vibration on the other side of the place, and how much of it is heard.
    other: f64,
    mix: f32,
}
// What is being played. Kept between samples, so the pitch can move freely.
#[derive(Clone, Copy, Default)]
pub struct Singer {
    live: bool,
    time: f64,
    count: usize,
    pulses: [Pulse; MOST],
    air: [[f32; 2]; 2],
}
impl Singer {
    pub fn next(&mut self, v: &Voice, time: f64, pitch: f64, hz: f64, read: &impl Fn(f64) -> Frame) -> Frame {
        let plain = (pitch - 1.).abs() < 1e-4;
        let pitch = if plain { 1. } else { pitch.clamp(0.25, 4.) };
        let dt = time - self.time;
        self.time = time;
        if !(0. ..hz * 0.01).contains(&dt) {
            self.live = false;
        }
        let dry = read(time);
        if !self.live {
            if plain {
                return dry;
            }
            // Begins on the recording itself.
            let k = v.at(time).checked_sub(1).filter(|&k| v.gap(k, true).is_some_and(|g| v.marks[k].0 + g > time));
            let at = k.map_or(time, |k| v.marks[k].0);
            *self = Self { live: true, time, count: 1, ..Default::default() };
            self.pulses[0] = Pulse { at, from: at, left: 0., right: hz * 0.004, gain: 1., mark: k.map(|k| k as u32), ..Default::default() };
        }
        while self.count < MOST {
            let (next, right) = self.follow(v, pitch, plain, hz);
            let last = self.pulses[self.count - 1];
            if last.at > time && next.at - next.left > time {
                break;
            }
            self.pulses[self.count - 1].right = right;
            self.pulses[self.count] = next;
            self.count += 1;
        }
        let mut y = [0f32; 2];
        for p in &self.pulses[..self.count] {
            let d = time - p.at;
            let u = if d < 0. { -d / p.left.max(1e-9) } else { d / p.right.max(1e-9) };
            if u < 1. {
                let w = (0.5 + 0.5 * (std::f32::consts::PI * u as f32).cos()) * p.gain;
                let mut s = read(p.from + d);
                if p.mix > 0. {
                    let o = read(p.other + d);
                    (0..2).for_each(|k| s[k] += (o[k] - s[k]) * p.mix);
                }
                y[0] += s[0] * w;
                y[1] += s[1] * w;
            }
        }
        while self.count > 1 && self.pulses[0].at + self.pulses[0].right <= time && self.pulses[1].at <= time {
            self.pulses.copy_within(1..self.count, 0);
            self.count -= 1;
        }
        // Breath above the vowels would buzz if it were repeated. It comes from the recording.
        let (a, b, c, d) = air(hz as f32);
        let mut rest = 0f32;
        for k in 0..2 {
            let x = dry[k] - y[k];
            let z = &mut self.air[k];
            let h = a * x + z[0];
            z[0] = -2. * a * x - c * h + z[1];
            z[1] = b * x - d * h;
            if z[0].abs() + z[1].abs() < 1e-12 {
                *z = [0.; 2];
            }
            rest = rest.max(z[0].abs()).max(z[1].abs()).max(x.abs());
            y[k] += h;
        }
        if plain && rest < 1e-5 && self.pulses[..self.count].iter().all(|p| (p.at - p.from).abs() < 1e-6 && p.gain == 1.) {
            self.live = false;
            return dry;
        }
        y
    }
    // The vibration after the last one, and how long the last one takes to fade.
    fn follow(&self, v: &Voice, pitch: f64, plain: bool, hz: f64) -> (Pulse, f64) {
        let last = self.pulses[self.count - 1];
        let breath = hz * 0.004;
        let aside = |at: f64| {
            let d = at - last.at;
            (Pulse { at, from: at, left: d, right: d, gain: 1., ..Default::default() }, d)
        };
        let Some(m) = last.mark.map(|m| m as usize) else {
            // Waiting for the next vibration.
            let k = v.at(last.at + 1e-6);
            return match v.marks.get(k) {
                Some(m) if m.0 - last.at < breath * 1.5 => {
                    let (mut p, d) = aside(m.0);
                    p.mark = Some(k as u32);
                    (p, d)
                }
                _ => aside(last.at + breath),
            };
        };
        let run = v.marks[m].1;
        let here = v.near(last.at).filter(|&k| v.marks[k].1 == run).unwrap_or(m);
        let Some(period) = v.period(here) else { return aside(last.at + breath) };
        let mut at = last.at + period / pitch;
        let Some(k) = v.near(at).filter(|&k| v.marks[k].1 == run && (v.marks[k].0 - at).abs() < period * 0.75) else {
            return aside(last.at + breath);
        };
        let from = v.marks[k].0;
        if plain {
            // Back on the recording, a little with every vibration.
            at -= (at - from).clamp(-period * 0.04, period * 0.04);
            if (at - from).abs() < 1e-6 {
                at = from;
            }
        }
        let d = at - last.at;
        let least = d * 0.55;
        let left = v.gap(k, false).unwrap_or(d).max(least);
        let right = v.gap(m, true).unwrap_or(d).max(least);
        let gain = if at == from && plain { 1. } else { (d / period).clamp(0.25, 4.).sqrt() as f32 };
        // The voice goes from one vibration to the next without steps. Taking only the closest
        // one would play some of them twice, which is heard as a tremble.
        let (mut other, mut mix) = (0., 0f32);
        if !plain {
            let j = if at > from { Some(k + 1) } else { k.checked_sub(1) };
            if let Some(o) = j.and_then(|j| v.marks.get(j)).filter(|o| o.1 == run) {
                other = o.0;
                mix = ((at - from) / (o.0 - from)).clamp(0., 0.5) as f32;
            }
        }
        (Pulse { at, from, left, right: v.gap(k, true).unwrap_or(d), gain, mark: Some(k as u32), other, mix }, right)
    }
}
// A gentle high pass at 10 kHz. Lower down, the recording would be heard beside the moved voice.
fn air(hz: f32) -> (f32, f32, f32, f32) {
    let w = std::f32::consts::TAU * 10000f32.min(hz * 0.4) / hz;
    let (sin, cos) = w.sin_cos();
    let alpha = sin / 1.3;
    let n = 1. / (1. + alpha);
    let a = (1. + cos) * 0.5 * n;
    (a, a, -2. * cos * n, (1. - alpha) * n)
}

// A vowel: pulses through three resonances, with breath and a slow vibrato.
#[cfg(test)]
pub fn vowel(key: f32, seconds: f32, hz: u32, vibrato: f32) -> Vec<Frame> {
    let (mut phase, mut z, mut seed) = (0f32, [[0f32; 2]; 3], 1u32);
    (0..(seconds * hz as f32) as usize)
        .map(|i| {
            let t = i as f32 / hz as f32;
            let f = 440. * 2f32.powf((key + vibrato * (t * 5.5 * std::f32::consts::TAU).sin() - 69.) / 12.);
            phase += f / hz as f32;
            let hit = if phase >= 1. { phase -= 1.; 1. } else { 0. };
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let x = hit + (seed >> 8) as f32 / 16777216. * 0.01 - 0.005;
            let mut y = 0.;
            for (z, (f, w, g)) in z.iter_mut().zip([(700f32, 90f32, 1f32), (1220., 110., 0.6), (2600., 160., 0.35)]) {
                let r = (-std::f32::consts::PI * w / hz as f32).exp();
                let v = x * g + 2. * r * (std::f32::consts::TAU * f / hz as f32).cos() * z[0] - r * r * z[1];
                *z = [v, z[0]];
                y += v;
            }
            [y * 0.06; 2]
        })
        .collect()
}
#[cfg(test)]
fn sing(data: &[Frame], hz: u32, semitones: impl Fn(f32) -> f32) -> Vec<Frame> {
    let v = Voice::find(data, hz);
    assert!(v.single);
    let mut s = Singer::default();
    let read = |x: f64| -> Frame {
        let i = x as usize;
        let u = x.fract() as f32;
        let at = |i: usize| data.get(i).copied().unwrap_or_default();
        let (a, b) = (at(i), at(i + 1));
        [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u]
    };
    (0..data.len()).map(|i| s.next(&v, i as f64, 2f64.powf(semitones(i as f32 / hz as f32) as f64 / 12.), hz as f64, &read)).collect()
}
// Loudness around a frequency, over the whole stretch.
#[cfg(test)]
fn band(x: &[Frame], hz: u32, f: f32, width: f32) -> f32 {
    let r = (-std::f32::consts::PI * width / hz as f32).exp();
    let w = std::f32::consts::TAU * f / hz as f32;
    let (mut a, mut b, mut e) = (0f32, 0f32, 0f32);
    for v in x {
        let y = v[0] * (1. - r) + 2. * r * w.cos() * a - r * r * b;
        (b, a) = (a, y);
        e += y * y;
    }
    10. * (e / x.len() as f32).max(1e-12).log10()
}
#[test]
fn a_moved_voice_keeps_its_vowel() {
    let hz = 48000;
    for key in [45f32, 57., 69.] {
        let x = vowel(key, 2., hz, 0.2);
        for move_by in [-5f32, -2., 0.4, 3., 7.] {
            let y = sing(&x, hz, |_| move_by);
            let line = Voice::find(&y, hz).line;
            let mut keys: Vec<f32> = line[60..340].iter().filter(|p| p[0] > 0.).map(|p| 69. + 12. * (p[0] / 440.).log2()).collect();
            assert!(keys.len() > 274, "{key} {move_by}: {} of 280 still sung", keys.len());
            keys.sort_by(f32::total_cmp);
            let mid = keys[keys.len() / 2];
            assert!((mid - key - move_by).abs() < 0.06, "{key} {move_by}: {mid}");
            assert!(keys[2] > mid - 0.45 && keys[keys.len() - 3] < mid + 0.45, "{key} {move_by}: {} to {}", keys[2], keys[keys.len() - 3]);
            // A voice made at the new pitch says what the vowel should be like.
            let want = vowel(key + move_by, 2., hz, 0.2);
            // High notes have too few overtones to tell.
            for f in [700., 1220., 2600.].into_iter().filter(|_| key < 60.) {
                let d = band(&y[9600..], hz, f, 300.) - band(&want[9600..], hz, f, 300.);
                assert!(d.abs() < 4., "{key} {move_by} at {f}: {d} dB");
            }
            // No trembling.
            let power: Vec<f32> = y[9600..86400].chunks(1920).map(|c| (c.iter().map(|v| v[0] * v[0]).sum::<f32>()).sqrt()).collect();
            let (lo, hi) = power.iter().fold((f32::MAX, 0f32), |a, v| (a.0.min(*v), a.1.max(*v)));
            assert!(lo > hi * 0.7, "{key} {move_by}: {lo} {hi}");
        }
    }
}
#[test]
fn breath_and_untouched_notes_are_the_recording() {
    let hz = 48000;
    let mut x = vowel(57., 1., hz, 0.);
    let mut seed = 7u32;
    x.extend((0..hz / 2).map(|_| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        [((seed >> 8) as f32 / 16777216. - 0.5) * 0.05; 2]
    }));
    x.extend(vowel(60., 1., hz, 0.));
    // Only the first note moves.
    let y = sing(&x, hz, |t| if t < 0.8 { 3. } else { 0. });
    let wrong = |a: usize, b: usize| (a..b).map(|i| (x[i][0] - y[i][0]).abs()).fold(0f32, f32::max);
    assert!(wrong(50400, 71000) < 1e-3, "breath {}", wrong(50400, 71000));
    assert!(wrong(74000, 119000) < 1e-3, "second note {}", wrong(74000, 119000));
    assert!(wrong(9600, 33600) > 0.01);
}

// The earlier way and this one on a voice of your own: RUSTLE_TEST_SONG and RUSTLE_TEST_OUT.
#[test]
#[ignore]
fn a_real_voice() {
    use crate::project::{Note, Project};
    let var = |n: &str| std::env::var(n).unwrap();
    let p = Project::load(var("RUSTLE_TEST_SONG").as_ref()).unwrap();
    for (n, t) in p.tracks.iter().filter(|t| !t.audio.is_empty() || t.clips.iter().any(|c| c.source.is_some())).enumerate() {
        let t = t.clips.iter().find_map(|c| c.source.as_deref()).unwrap_or(t);
        let hz = t.hz;
        let clock = std::time::Instant::now();
        let v = t.sung();
        println!("{}: {:.0} s, {} marks, one voice {}, found in {:?}", t.name, t.audio.len() as f32 / hz as f32, v.marks.len(), v.single, clock.elapsed());
        // The fullest ten seconds.
        let wide = RATE as usize * 10;
        let sung: Vec<usize> = v.line.iter().scan(0, |a, p| { *a += usize::from(p[0] > 0.); Some(*a) }).collect();
        let from = (0..sung.len().saturating_sub(wide)).max_by_key(|i| sung[i + wide] - sung[*i]).unwrap_or(0);
        let (a, size) = (from * hz as usize / RATE as usize, hz as usize * 10);
        let piece: Vec<Frame> = t.audio[a..(a + size).min(t.audio.len())].to_vec();
        let mut save = vec![("original", piece.clone())];
        let judge = |x: &[Frame], by: f32| {
            let w = Voice::find(x, hz);
            let (mut wrong, mut all, mut lost) = (0., 0., 0.);
            for (i, p) in w.line.iter().enumerate() {
                let Some(o) = v.line.get(from + i).filter(|o| o[0] > 0.) else { continue };
                all += 1.;
                if p[0] == 0. {
                    lost += 1.;
                } else if (12. * (p[0] / o[0]).log2() - by).abs() > 0.5 {
                    wrong += 1.;
                }
            }
            let colour: f32 = [400f32, 800., 1400., 2200., 3200., 4500., 6500., 9000.]
                .iter()
                .map(|f| (band(x, hz, *f, f * 0.3) - band(&piece, hz, *f, f * 0.3)).powi(2))
                .sum::<f32>();
            format!("lost {:.1}%, off {:.1}%, colour changed {:.1} dB", lost / all * 100., wrong / all * 100., (colour / 8.).sqrt())
        };
        for (name, by) in [("down2", -2f32), ("up3", 3.), ("up7", 7.)] {
            for new in [false, true] {
                let (mut grain, mut singer) = Default::default();
                let clock = std::time::Instant::now();
                let y: Vec<Frame> = (0..piece.len())
                    .map(|i| {
                        let at = (a + i) as f64 / hz as f64;
                        let voice = new.then_some((v, &mut singer));
                        let mut n = Note::new(0., 60);
                        n.vel = 1.;
                        crate::dsp::tuned(t, 2f32.powf(by / 12.), n, at, 1e9, Some(&mut grain), voice)
                    })
                    .collect();
                println!("  {name} {}: {}, {:.1}% of a core", if new { "new" } else { "old" }, judge(&y, by), clock.elapsed().as_secs_f32() * 10.);
                save.push((name, y));
            }
        }
        for (k, (name, x)) in save.iter().enumerate() {
            let raw: Vec<u8> = x.iter().flat_map(|v| ((v[0] + v[1]) * 0.5).to_le_bytes()).collect();
            let way = if k == 0 { "" } else if k % 2 == 0 { "-new" } else { "-old" };
            std::fs::write(std::path::Path::new(&var("RUSTLE_TEST_OUT")).join(format!("voice{n}-{name}{way}.raw")), raw).unwrap();
        }
    }
}
