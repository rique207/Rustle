// The tempo of a finished beat, found in its name or by listening to where the hits fall.
use super::*;

// Measurements of a second.
const RATE: f32 = 200.;
const LOW: f32 = 80.;
// Steadiness of the hits below which there is no beat to follow.
const STEADY: f32 = 0.1;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tempo {
    // Not asked for.
    Off,
    // The song has notes that were written in its own tempo.
    Own,
    Unclear,
    Found(f32),
}

// Recordings follow the clock and not the bars, so a new tempo moves their places in the grid
// and nothing that is heard.
pub fn retime(p: &mut Project, bpm: f32) {
    let u = bpm / p.bpm;
    if u == 1. {
        return;
    }
    p.bpm = bpm;
    p.bars = ((p.bars as f32 * u - 0.01).ceil() as usize).clamp(1, 4096);
    for t in p.tracks.iter_mut().chain([&mut p.bus]) {
        t.size *= u;
        for c in &mut t.clips {
            for v in [&mut c.at, &mut c.offset, &mut c.len, &mut c.fade, &mut c.out] {
                *v *= u;
            }
        }
        for n in t.patterns.iter_mut().flatten() {
            n.at *= u;
            n.len *= u;
        }
        let lanes = t.native.lanes.iter_mut().flat_map(|l| &mut l.3);
        lanes.chain(&mut t.auto).for_each(|a| a[0] *= u);
    }
}
// Only recordings on the whole track. Anything played by notes belongs to the grid.
fn free(p: &Project) -> bool {
    p.tracks.iter().all(|t| {
        t.clips.iter().all(|c| {
            let notes = &t.patterns[c.pat];
            let sample = |s: &Track| s.sound == Sound::Sample && !s.audio.is_empty();
            notes.is_empty()
                || notes.len() == 1
                    && notes[0].repeat == 1
                    && sample(c.source.as_deref().unwrap_or(t))
                    && (t.instrument.is_none() || c.source.is_some())
        })
    })
}
// "Beat 140bpm Am", "140 BPM - Night", "bpm 92.5".
fn named(name: &str) -> Option<f32> {
    let name = name.to_lowercase();
    let good = |v: f32| (40. ..=300.).contains(&v).then_some(v);
    for (k, _) in name.match_indices("bpm") {
        let digit = |c: char| c.is_ascii_digit() || c == '.' || c == ',';
        let gap = |c: char| matches!(c, ' ' | '_' | '-' | ':' | '=' | '(' | '[');
        let read = |s: &str| s.replace(',', ".").trim_matches('.').parse().ok().and_then(good);
        let before = name[..k].trim_end_matches(gap);
        let start = before.trim_end_matches(digit).len();
        if let Some(v) = read(&before[start..]) {
            return Some(v);
        }
        let after = name[k + 3..].trim_start_matches(gap);
        let end = after.len() - after.trim_start_matches(digit).len();
        if let Some(v) = read(&after[..end]) {
            return Some(v);
        }
    }
    None
}
// How much louder the lows, mids and highs of all recordings get from moment to moment.
fn hits(p: &Project) -> Vec<f32> {
    let unit = 15. / p.bpm;
    let mut out = vec![0f32; (p.bars as f32 * 16. * unit * RATE) as usize + 1];
    for t in p.tracks.iter().filter(|t| !t.mute) {
        // Voices go around the beat.
        if matches!(by_name(&t.name), Some(Vocal | Harmony | Adlib)) {
            continue;
        }
        for c in t.clips.iter().filter(|c| !c.muted && c.gain > 0.) {
            let src = c.source.as_deref().unwrap_or(t);
            let Some(n) = t.patterns[c.pat].first().filter(|_| !src.audio.is_empty()) else {
                continue;
            };
            let speed = 2f64.powf((t.pitch as f64 + n.key as f64 - 60.) / 12.);
            let zero = ((c.at + n.at - c.offset) * unit) as f64;
            let first = ((c.at * unit).max(0.) as f64).max(zero);
            let last = ((c.at + c.len) * unit) as f64;
            let hz = src.hz as f64 * speed;
            let hop = hz / RATE as f64;
            let (a, b) = [110., 2500.].map(|f| 1. - (-std::f32::consts::TAU * f / hz as f32).exp()).into();
            let (mut low, mut mid) = (0f32, 0f32);
            let mut energy: [Vec<f32>; 3] = Default::default();
            let start = (first * RATE as f64).ceil() as usize;
            let len = src.audio.len();
            for k in start..out.len() {
                let x = k as f64 / RATE as f64;
                let i = ((x - zero) * hz) as usize;
                let j = ((x - zero) * hz + hop) as usize;
                if x >= last || j > len {
                    break;
                }
                let mut sum = [0f32; 3];
                for f in i..j {
                    let f = src.audio[if src.rev { len - 1 - f } else { f }];
                    let v = f[0] + f[1];
                    low += a * (v - low);
                    mid += b * (v - mid);
                    for (s, v) in sum.iter_mut().zip([low, mid - low, v - mid]) {
                        *s += v * v;
                    }
                }
                energy.iter_mut().zip(sum).for_each(|(e, s)| e.push(s / (j - i).max(1) as f32));
            }
            for e in &energy {
                let top = e.iter().fold(1e-9f32, |m, v| m.max(*v));
                let level: Vec<f32> = e.iter().map(|v| (v / top * 1000. + 1.).ln()).collect();
                for k in 2..level.len() {
                    out[start + k] += (level[k] - level[k - 2]).max(0.) * c.gain * t.level;
                }
            }
        }
    }
    // A hit counts more than a swell.
    let n = RATE as usize / 5;
    let mut sum = 0.;
    let old = out.clone();
    for k in 0..old.len() + n {
        sum += old.get(k).unwrap_or(&0.);
        if k >= 2 * n {
            sum -= old[k - 2 * n];
        }
        if k >= n {
            out[k - n] = (old[k - n] - sum / (2 * n) as f32).max(0.);
        }
    }
    out
}
// How well all hits of the song fall on beats, halves and quarters of this tempo.
fn steady(hits: &[f32], bpm: f32) -> f32 {
    let total = hits.iter().sum::<f32>().max(1e-9);
    [1., 2., 4.]
        .iter()
        .map(|m| {
            let w = std::f64::consts::TAU * (bpm / 60. * m / RATE) as f64;
            let (ws, wc) = w.sin_cos();
            let (mut s, mut c) = (0f64, 1f64);
            let (mut x, mut y) = (0f64, 0f64);
            for v in hits {
                x += *v as f64 * c;
                y += *v as f64 * s;
                (s, c) = (s * wc + c * ws, c * wc - s * ws);
            }
            ((x * x + y * y).sqrt() / total as f64) as f32
        })
        .sum::<f32>()
        / 3.
}
fn listen(hits: &[f32], now: f32) -> Option<f32> {
    if hits.len() < RATE as usize * 4 {
        return None;
    }
    // Roughly, from how alike the song is to itself a few beats later.
    let longest = (RATE * 60. / LOW * 4.) as usize + 3;
    let same: Vec<f32> = (0..longest.min(hits.len() / 2))
        .map(|lag| hits.iter().zip(&hits[lag..]).map(|(a, b)| a * b).sum())
        .collect();
    let like = |lag: f32| {
        let k = lag.round() as usize;
        (k.saturating_sub(1)..=k + 1).filter_map(|k| same.get(k)).fold(0f32, |m, v| m.max(*v))
    };
    let all: Vec<(f32, f32)> = (0..(LOW * 4.) as usize)
        .map(|k| {
            let bpm = LOW + k as f32 / 4.;
            let beat = RATE * 60. / bpm;
            (bpm, like(beat) + like(beat * 2.) + like(beat * 4.) + 0.5 * like(beat / 2.))
        })
        .collect();
    let mut best: Vec<(f32, f32)> = vec![];
    for _ in 0..4 {
        let far = |b: f32| best.iter().all(|o| (o.0 / b - 1.).abs() > 0.03);
        let next = all.iter().filter(|a| far(a.0)).max_by(|a, b| a.1.total_cmp(&b.1));
        best.extend(next);
    }
    // Then exactly, along the whole song.
    let top = best.first()?.1;
    let (mut bpm, mut most) = (0., 0.);
    for (near, alike) in best {
        for k in -60..=60 {
            let b = near * (1. + k as f32 * 0.0004);
            let v = steady(hits, b);
            if v * (alike / top) > most {
                (bpm, most) = (b, v * (alike / top));
            }
        }
    }
    for k in -20..=20 {
        let b = bpm * (1. + k as f32 * 0.00002);
        let v = steady(hits, b);
        if v > most {
            (bpm, most) = (b, v);
        }
    }
    #[cfg(test)]
    println!("  listened: {bpm:.2} bpm, steady {most:.3}");
    if most < STEADY {
        return None;
    }
    // The tempo of the song when it is right, also at half or double speed. Then round numbers.
    let fits = |b: f32| steady(hits, b) > most * 0.96;
    for m in [1., 0.5, 2.] {
        if (now * m / bpm - 1.).abs() < 0.01 && fits(now * m) {
            return Some(now);
        }
    }
    for b in [bpm.round(), (bpm * 2.).round() / 2., (bpm * 10.).round() / 10.] {
        if fits(b) {
            return Some(b);
        }
    }
    Some((bpm * 100.).round() / 100.)
}
pub fn find(p: &Project) -> Tempo {
    if !free(p) {
        return Tempo::Own;
    }
    // Written on the beat by whoever made it.
    let mut names = p.tracks.iter().filter(|t| !t.mute && !t.clips.is_empty());
    if let Some(v) = names.find_map(|t| named(&t.name)) {
        return Tempo::Found(v);
    }
    listen(&hits(p), p.bpm).map_or(Tempo::Unclear, Tempo::Found)
}
// Gives the song its tempo before anything is measured.
pub fn set(p: &mut Project, wishes: &Wishes) -> Tempo {
    if wishes.keep_tempo {
        return Tempo::Off;
    }
    let found = match wishes.bpm {
        Some(v) if free(p) => Tempo::Found(v),
        _ => find(p),
    };
    if let Tempo::Found(v) = found {
        retime(p, v);
    }
    found
}

#[test]
fn tempo_is_read_from_names() {
    for (name, want) in [
        ("Beat 140bpm Am", Some(140.)),
        ("[FREE] Night - 92,5 BPM (prod)", Some(92.5)),
        ("trap_bpm_150_Fm", Some(150.)),
        ("Voz 2", None),
        ("7 bpm", None),
        ("bpm", None),
        ("ção bpm é", None),
    ] {
        assert_eq!(named(name), want, "{name}");
    }
}
// A beat in each style of the melody ideas and a song, rendered and put in a new project.
#[test]
fn tempo_is_heard() {
    use crate::ideas::beat_for_tests as drums;
    let wrong: Vec<String> = std::thread::scope(|s| {
        let jobs: Vec<_> = (0..12usize)
            .map(|k| {
                s.spawn(move || {
                    let bpm = [140., 92., 128., 87.5, 150., 110., 133., 98., 122., 145., 103.3, 81.][k];
                    let mut beat = drums(k);
                    beat.bpm = bpm;
                    let mut e = Engine::new(&beat.offline(24000).unwrap(), 24000);
                    let n = (beat.bars as f32 * 240. / bpm * 24000.) as u64;
                    let x: Vec<Frame> = (0..n).map(|i| e.frame(i, false)).collect();
                    let mut p = Project::blank();
                    p.tracks = vec![Track::sample("Audio 1".into(), x, 24000, p.bpm, 3.)];
                    p.bars = 64;
                    let start = Instant::now();
                    let got = find(&p);
                    println!("{k}: want {bpm}, got {got:?} in {:?}", start.elapsed());
                    // It may say that it does not know, but never a wrong number.
                    (got != Tempo::Found(bpm)).then(|| format!("{k}: {bpm} {got:?}"))
                })
            })
            .collect();
        jobs.into_iter().filter_map(|j| j.join().unwrap()).collect()
    });
    assert!(wrong.len() < 2 && wrong.iter().all(|w| w.ends_with("Unclear")), "{wrong:#?}");
}
#[test]
fn a_new_tempo_moves_no_sound() {
    let x: Vec<Frame> = (0..24000 * 9).map(|i| [((i as f32 * i as f32) / 977.).sin() * 0.3; 2]).collect();
    let mut p = Project::blank();
    p.bpm = 112.;
    for at in [0., 7.] {
        let mut t = Track::sample("Audio".into(), x.clone(), 24000, p.bpm, at);
        t.clips[0].offset = 2.;
        t.clips[0].len -= 5.;
        t.clips[0].fade = 3.;
        t.auto = vec![[0., 0.2], [40., 1.]];
        p.tracks.push(t);
    }
    let render = |p: &Project| -> Vec<Frame> {
        let mut e = Engine::new(&p.offline(24000).unwrap(), 24000);
        (0..24000 * 10).map(|i| e.frame(i, false)).collect()
    };
    let old = render(&p);
    let mut q = p.clone();
    retime(&mut q, 140.);
    q.validate().unwrap();
    assert!(q.bpm == 140. && q.bars == 10);
    let new = render(&q);
    // Edges may fall on the neighbouring sample.
    let off = old.iter().zip(&new).filter(|(a, b)| (a[0] - b[0]).abs() > 0.002).count();
    assert!(off < 20, "{off}");
    // Written notes stay with the tempo they were written in.
    p.tracks.push(Track::new(Sound::Kick, 0));
    p.tracks[2].patterns[0].extend([Note::new(0., 36), Note::new(4., 36)]);
    assert_eq!(find(&p), Tempo::Own);
}
