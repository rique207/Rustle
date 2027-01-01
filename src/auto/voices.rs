// Who sings what, and in which key. A lead, its doubles and the ad-libs differ less in how
// they sound than in when they sing, so the recordings are compared along the whole song.
use super::*;
use crate::native::tune;

const STEP: f32 = 0.05;

// Loudness of the recordings on a track, twenty times a second.
fn envelope(p: &Project, i: usize) -> Vec<f32> {
    let t = &p.tracks[i];
    let unit = STEP * p.bpm / 15.;
    let mut out = vec![0f32; (p.bars as f32 * 16. / unit) as usize + 1];
    for c in t.clips.iter().filter(|c| !c.muted && c.gain > 0.) {
        let src = c.source.as_deref().unwrap_or(t);
        if src.sound != Sound::Sample || src.audio.is_empty() {
            continue;
        }
        let hz = src.hz as f32 * 15. / p.bpm;
        for n in &t.patterns[c.pat] {
            let zero = c.at + n.at - c.offset;
            let from = zero.max(c.at).max(0.);
            let to = (zero + n.len).min(c.at + c.len);
            let first = (from / unit).ceil() as usize;
            for (k, o) in out.iter_mut().enumerate().skip(first) {
                let x = k as f32 * unit;
                if x >= to {
                    break;
                }
                let a = ((x - zero) * hz) as usize;
                let b = (a + (unit * hz) as usize).min(src.audio.len());
                if a < b {
                    let [lo, hi] = src.range(a, b);
                    *o = o.max(hi.max(-lo) * c.gain * n.vel);
                }
            }
        }
    }
    out
}
pub fn recorded(t: &Track) -> bool {
    let sample = |s: &Track| s.sound == Sound::Sample && !s.audio.is_empty();
    t.clips.iter().any(|c| sample(c.source.as_deref().unwrap_or(t)))
        && (t.instrument.is_none() || t.clips.iter().any(|c| c.source.is_some()))
}
struct Line {
    env: Vec<f32>,
    on: Vec<bool>,
    // Steps with singing, and the usual length of a phrase in seconds.
    sung: usize,
    phrase: f32,
}
impl Line {
    fn new(env: Vec<f32>) -> Self {
        let mut loud: Vec<f32> = env.iter().copied().filter(|v| *v > 1e-4).collect();
        loud.sort_by(f32::total_cmp);
        let top = loud.get(loud.len() * 9 / 10).copied().unwrap_or(1.);
        let mut on: Vec<bool> = env.iter().map(|v| *v > top * 0.08).collect();
        // Breaths and consonants do not end a phrase.
        let mut last = None;
        for k in 0..on.len() {
            if on[k] {
                if let Some(l) = last.filter(|l| k - l > 1 && k - l <= 8) {
                    on[l..k].fill(true);
                }
                last = Some(k);
            }
        }
        let mut phrases: Vec<usize> =
            on.split(|v| !*v).map(|s| s.len()).filter(|n| *n > 2).collect();
        phrases.sort();
        let phrase = phrases.get(phrases.len() / 2).map_or(0., |n| *n as f32 * STEP);
        Self { sung: on.iter().filter(|v| **v).count(), env, on, phrase }
    }
    // Part of this line that is sung together with the other.
    fn with(&self, on: &[bool]) -> f32 {
        let both = self.on.iter().zip(on).filter(|(a, b)| **a && **b).count();
        both as f32 / self.sung.max(1) as f32
    }
    // One when both say the same words at the same time.
    fn same(&self, other: &Line) -> f32 {
        let pairs: Vec<(f32, f32)> = (0..self.env.len().min(other.env.len()))
            .filter(|&k| self.on[k])
            .map(|k| (self.env[k].sqrt(), other.env[k].sqrt()))
            .collect();
        let n = pairs.len().max(1) as f32;
        let (a, b) = pairs.iter().fold((0., 0.), |s, v| (s.0 + v.0 / n, s.1 + v.1 / n));
        let (mut ab, mut aa, mut bb) = (0., 1e-9, 1e-9);
        for (x, y) in pairs {
            ab += (x - a) * (y - b);
            aa += (x - a) * (x - a);
            bb += (y - b) * (y - b);
        }
        ab / (aa * bb).sqrt()
    }
}
// Splits the voices into leads, doubles and ad-libs. `known` are not questioned.
pub fn sort(p: &Project, voices: &[(usize, f32)], known: &BTreeMap<usize, Role>) -> BTreeMap<usize, Role> {
    let mut out = known.clone();
    let mut lines: Vec<(usize, f32, Line)> = voices
        .iter()
        .filter(|v| recorded(&p.tracks[v.0]))
        .map(|&(i, lufs)| (i, lufs, Line::new(envelope(p, i))))
        .filter(|l| l.2.sung > 0)
        .collect();
    // Whoever sings most is in front. Level counts too, but it is what the mix is there for.
    let most = lines.iter().map(|l| l.2.sung).max().unwrap_or(1) as f32;
    let score = |l: &(usize, f32, Line)| {
        let named = if known.get(&l.0) == Some(&Vocal) { 100. } else { 0. };
        named + 20. * (l.2.sung as f32 / most).log10() + l.1 * 0.25 + l.2.phrase.min(4.)
    };
    lines.sort_by(|a, b| score(b).total_cmp(&score(a)));
    let mut front: Vec<usize> = vec![];
    for k in 0..lines.len() {
        let (i, _, line) = &lines[k];
        let role = known.get(i).copied().unwrap_or_else(|| {
            if front.is_empty() {
                return Vocal;
            }
            let mut on = vec![false; line.on.len()];
            for &f in &front {
                on.iter_mut().zip(&lines[f].2.on).for_each(|(a, b)| *a |= b);
            }
            let over = line.with(&on);
            let same = front.iter().map(|&f| line.same(&lines[f].2)).fold(-1., f32::max);
            let lead = lines[front[0]].2.sung as f32;
            let little = line.phrase < 1.3 || (line.sung as f32) < lead * 0.2;
            if over > 0.6 && same > 0.45 {
                Harmony
            } else if little {
                Adlib
            } else if over < 0.35 {
                // Another verse, or a guest.
                Vocal
            } else {
                Harmony
            }
        });
        if role == Vocal {
            front.push(k);
        }
        out.insert(*i, role);
    }
    out
}
pub fn beat(p: &Project, i: usize, s: &Reading) -> bool {
    let long = s.seconds * s.active > 5. && s.active > 0.85;
    let (low, bright) = (s.below(120.), 1. - s.below(4000.));
    // A voice has pauses and no bass. A finished beat has neither pauses nor a gap anywhere.
    recorded(&p.tracks[i]) && long && low > 0.1 && bright > 0.001 && s.below(60.) < 0.85 && (s.hits > 0.8 || s.side > -24.)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tonality {
    pub key: u8,
    // As in the melody creator: major, minor, harmonic minor, dorian, phrygian, mixolydian.
    pub scale: usize,
}
impl Tonality {
    pub fn name(self) -> String {
        let scale = ["major", "minor", "harmonic minor", "dorian", "phrygian", "mixolydian"];
        format!("{} {}", native::KEYS[self.key as usize % 12], scale[self.scale.min(5)])
    }
    pub fn set(self) -> Vec<(usize, f32)> {
        let minor = (1..5).contains(&self.scale);
        let mut set = vec![(tune::KEY, self.key as f32), (tune::SCALE, if minor { 2. } else { 1. })];
        let note = |up: u8, on: f32| (tune::NOTES + (self.key + up) as usize % 12, on);
        match self.scale {
            // Both sevenths are sung in a harmonic minor.
            2 => set.push(note(11, 2.)),
            3 => set.extend([note(8, 1.), note(9, 2.)]),
            4 => set.extend([note(2, 1.), note(1, 2.)]),
            5 => set.extend([note(11, 1.), note(10, 2.)]),
            _ => {}
        }
        set
    }
}
// The key with the closest usual balance of tones, if it clearly beats other sets of notes.
pub fn fit(sum: &[f32; 12]) -> Option<Tonality> {
    const MAJOR: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MINOR: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.6, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let mean = sum.iter().sum::<f32>() / 12.;
    let size = sum.iter().map(|v| (v - mean).powi(2)).sum::<f32>().sqrt();
    if size < 1e-9 || sum.iter().filter(|v| **v > mean * 0.4).count() < 3 {
        return None;
    }
    let near = |key: usize, shape: &[f32; 12]| {
        let usual = shape.iter().sum::<f32>() / 12.;
        let long = shape.iter().map(|v| (v - usual).powi(2)).sum::<f32>().sqrt();
        (0..12).map(|i| (shape[i] - usual) * (sum[(i + key) % 12] - mean)).sum::<f32>() / long / size
    };
    let mut all: Vec<(f32, usize, bool)> = (0..12)
        .flat_map(|k| [(near(k, &MAJOR), k, false), (near(k, &MINOR), k, true)])
        .collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    // A minor and its parallel major hold the same notes.
    let notes = |k: usize, minor: bool| if minor { (k + 3) % 12 } else { k };
    let (best, key, minor) = all[0];
    let next = all.iter().find(|a| notes(a.1, a.2) != notes(key, minor))?.0;
    (best > 0.5 && best - next > 0.02).then_some(Tonality { key: key as u8, scale: minor as usize })
}
// Beats are often sold with the key in their name: "Dark 140bpm C#m".
pub fn named(name: &str) -> Option<Tonality> {
    let low = name.to_lowercase().replace('♯', "#").replace('♭', "b");
    let words: Vec<&str> = low
        .split(|c: char| !c.is_alphanumeric() && c != '#')
        .filter(|w| !w.is_empty())
        .collect();
    let digits = low.chars().any(|c| c.is_ascii_digit());
    words.iter().enumerate().find_map(|(k, w)| {
        let base = [9, 11, 0, 2, 4, 5, 7].get(w.bytes().next()?.checked_sub(b'a')? as usize)?;
        let rest = &w[1..];
        let (shift, rest) = match rest.as_bytes().first() {
            Some(b'#') => (1, &rest[1..]),
            Some(b'b') => (11, &rest[1..]),
            _ => (0, rest),
        };
        let next = words.get(k + 1).copied().unwrap_or_default();
        let kind = if rest.is_empty() { next } else { rest };
        let minor = match kind {
            "minor" | "min" | "menor" => true,
            "major" | "maj" | "maior" => false,
            // "am" is also a word.
            "m" if !rest.is_empty() && (digits || *w != "am") => true,
            _ => return None,
        };
        Some(Tonality { key: ((base + shift) % 12) as u8, scale: minor as usize })
    })
}
// The key of the song: from the name of the beat, the written notes or the sound.
pub fn key(p: &Project, plans: &[Plan], take: &Take) -> Option<Tonality> {
    let of = |role: Role| plans.iter().filter(move |q| q.role == role);
    if let Some(k) = of(Backing).find_map(|q| named(&p.tracks[q.i].name)) {
        return Some(k);
    }
    let music = |q: &&Plan| matches!(q.role, Bass | Lead | Chords | Backing | Other);
    if !plans.iter().filter(music).any(|q| recorded(&p.tracks[q.i])) {
        if let Some((key, scale)) = crate::ideas::find_key(p) {
            return Some(Tonality { key, scale });
        }
    }
    let mut sum = [0f32; 12];
    let mut add = |q: &Plan, weight: f32| {
        let tones = &take.tones[q.i];
        let all: f32 = tones.iter().sum();
        if all > 0. {
            sum.iter_mut().zip(tones).for_each(|(a, b)| *a += b / all * weight);
        }
    };
    plans.iter().filter(music).for_each(|q| add(q, take.tracks[q.i].active));
    let played = plans.iter().any(|q| music(&q));
    of(Vocal).for_each(|q| add(q, if played { 0.25 } else { 1. }));
    fit(&sum)
}
