// Ideas: writes melodies, chords, basses and drums from rules and tables, offline.
// The same settings and the same number always give the same notes.
use super::*;
mod feel;
mod styles;
mod window;
mod vary;
use feel::{Feel, FEELS};
use styles::{Look, GROUPS, LOOKS};
pub use window::{entry, Panel};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Melody,
    Chords,
    Bass,
    Drums,
    Arp,
}
pub const PARTS: [(Part, &str); 5] = [
    (Part::Melody, "Melody"),
    (Part::Chords, "Chords"),
    (Part::Bass, "Bass"),
    (Part::Drums, "Drums"),
    (Part::Arp, "Arpeggio"),
];
// The last two take their chords from the full major or minor scale.
pub const SCALES: [(&str, &[u8]); 8] = [
    ("Major", &[0, 2, 4, 5, 7, 9, 11]),
    ("Minor", &[0, 2, 3, 5, 7, 8, 10]),
    ("Harmonic minor", &[0, 2, 3, 5, 7, 8, 11]),
    ("Dorian", &[0, 2, 3, 5, 7, 9, 10]),
    ("Phrygian", &[0, 1, 3, 5, 7, 8, 10]),
    ("Mixolydian", &[0, 2, 4, 5, 7, 9, 10]),
    ("Major pentatonic", &[0, 2, 4, 7, 9]),
    ("Minor pentatonic", &[0, 3, 5, 7, 10]),
];
const PENTA: usize = 6;

#[derive(Clone, PartialEq, Debug)]
pub struct Setup {
    pub part: Part,
    // Index in LOOKS and in SCALES. The key counts up from C.
    pub style: usize,
    pub key: u8,
    pub scale: usize,
    // Index in FEELS.
    pub feel: usize,
    pub bars: usize,
    pub density: f32,
    pub variation: f32,
    pub octave: i32,
    pub swing: f32,
    pub human: f32,
    pub seed: u32,
    // Numbers that stay while the other half changes.
    pub rhythm: Option<u32>,
    pub notes: Option<u32>,
}
impl Default for Setup {
    fn default() -> Self {
        Self {
            part: Part::Melody,
            style: 0,
            key: 9,
            scale: 1,
            feel: 0,
            bars: 4,
            density: 0.5,
            variation: 0.4,
            octave: 0,
            swing: 0.,
            human: 0.3,
            seed: 1,
            rhythm: None,
            notes: None,
        }
    }
}
#[derive(Clone, PartialEq, Debug)]
pub struct Chord {
    pub at: f32,
    pub len: f32,
    // Pitch classes, root first.
    pub tones: Vec<u8>,
}
// What the song already plays in the bars that get the idea.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Around {
    pub chords: Vec<Chord>,
    pub kicks: Vec<usize>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum View {
    Song(f32),
    Pattern(usize),
}

// Random numbers that belong to a place, not to the order in which they are asked for.
// A change in one bar then leaves the others alone.
fn unit(seed: u32, salt: u32, i: usize) -> f32 {
    let mut x = seed
        .wrapping_mul(0x9E37_79B1)
        .wrapping_add(salt.wrapping_mul(0x85EB_CA77))
        .wrapping_add((i as u32).wrapping_mul(0xC2B2_AE3D));
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x >> 8) as f32 / 16777216.
}
fn choose<T>(list: &[T], seed: u32, salt: u32) -> &T {
    &list[(unit(seed, salt, 0) * list.len() as f32) as usize]
}
// A number nobody had before: the system draws it, out of four billion.
pub fn fresh() -> u32 {
    use std::hash::{BuildHasher, Hasher};
    (std::collections::hash_map::RandomState::new().build_hasher().finish() as u32).max(1)
}
// A new row of rhythm that speaks the language of the style: every beat is taken from
// another row, and then its light steps move, leave and join. Strong steps hold the style together.
fn grow(rows: &[&str], seed: u32, salt: u32, free: bool) -> Vec<u8> {
    let salt = 7000 + salt * 40;
    let pick = |k: u32| rows[(unit(seed, salt, k as usize) * rows.len() as f32) as usize].as_bytes();
    let base = pick(0);
    let same: Vec<&[u8]> = rows.iter().map(|r| r.as_bytes()).filter(|r| r.len() == base.len()).collect();
    let mut row = base.to_vec();
    for b in 0..base.len() / 4 {
        if unit(seed, salt + 1, b) < 0.6 {
            let from = same[(unit(seed, salt + 2, b) * same.len() as f32) as usize];
            row[b * 4..b * 4 + 4].copy_from_slice(&from[b * 4..b * 4 + 4]);
        }
    }
    row[0] = base[0];
    let n = row.len();
    for s in 1..n {
        let c = row[s];
        let u = unit(seed, salt + 3, s);
        if c.is_ascii_digit() && c < b'9' || free && c == b'9' && s % 8 != 0 && u < 0.3 {
            // To the step beside it, when nobody is there.
            let to = if unit(seed, salt + 4, s) < 0.5 { s - 1 } else { s + 1 };
            if u < 0.3 && to > 0 && to < n && row[to] == b'.' {
                row.swap(s, to);
            } else if c < b'9' {
                let d = c - b'0';
                row[s] = b'0' + (d as i32 + [-1, 0, 1][(u * 3.) as usize % 3]).clamp(2, 8) as u8;
            }
        } else if free && c == b'.' && u < 0.16 && same.iter().any(|r| r[s] != b'.') {
            row[s] = b'3' + (unit(seed, salt + 5, s) * 5.) as u8;
        } else if !free && c == b'.' && s % 2 == 0 && u < 0.05 {
            // A light stroke of its own.
            row[s] = b'3' + (unit(seed, salt + 5, s) * 3.) as u8;
        }
    }
    if free {
        // Full rows breathe in other places every time.
        for s in (1..n).filter(|s| s % 4 != 0) {
            if row[s] != b'.' && unit(seed, salt + 8, s) < 0.14 {
                row[s] = b'2' + (unit(seed, salt + 9, s) * 4.) as u8;
            }
        }
        // Something always plays, and something is left to join when it gets busier.
        for k in 0..12 {
            if (0..n).filter(|s| s % 4 != 0 && (b'2'..b'6').contains(&row[*s])).count() >= 3 {
                break;
            }
            let s = 2 + 2 * (unit(seed, salt + 6, k) * (n / 2 - 1) as f32) as usize;
            if row[s] == b'.' {
                row[s] = b'3' + (unit(seed, salt + 7, k) * 3.) as u8;
            } else if row[s] >= b'6' && s % 4 != 0 {
                row[s] = b'4';
            }
        }
        if !row.contains(&b'9') {
            let at = row.iter().position(|c| *c != b'.').unwrap_or(0);
            row[at] = b'9';
        }
    }
    row
}
// Four chords that were not written down anywhere: each one follows from the one before, as
// chords do in this style and, now and then, as they do in music at large.
fn turns(list: &[[u8; 4]], seed: u32, minor: bool, flat: bool) -> [u8; 4] {
    let ways: [&[u8]; 7] = if minor {
        [&[5, 3, 6, 2], &[4, 0], &[5, 6, 3], &[0, 4, 6, 5], &[0, 5], &[2, 6, 3, 4], &[0, 2, 5]]
    } else {
        [&[3, 4, 5, 1], &[4, 3], &[5, 3], &[0, 4, 1], &[0, 5, 3], &[3, 1, 4, 2], &[0, 3]]
    };
    let still = |t: &[u8; 4]| t.iter().all(|d| *d == t[0]);
    let kinds = |t: &[u8; 4]| (0..4).filter(|&i| !t[..i].contains(&t[i])).count();
    let model = choose(list, seed, 11);
    if still(model) {
        return *model;
    }
    for round in 0..8 {
        let salt = 1100 + round * 10;
        let mut out = [choose(list, seed, salt)[0]; 4];
        for i in 1..4 {
            let mut odds = [0f32; 7];
            for t in list {
                for j in (0..4).filter(|&j| t[j] == out[i - 1]) {
                    odds[t[(j + 1) % 4] as usize] += if j + 1 == i { 1.6 } else { 0.8 };
                }
            }
            if !flat {
                for (k, d) in ways[out[i - 1] as usize].iter().enumerate() {
                    odds[*d as usize] += 0.4 / (k + 1) as f32;
                }
            }
            out[i] = draw(&odds, unit(seed, salt + 1, i)) as u8;
        }
        // Without its home chord, nobody hears which key it is.
        if !still(&out) && (out.contains(&0) || !model.contains(&0)) && kinds(&out) >= kinds(model) {
            return out;
        }
    }
    *model
}
// The place of a weight picked by u from 0 to 1.
fn draw(weights: &[f32], u: f32) -> usize {
    let mut left = u * weights.iter().sum::<f32>();
    for (i, w) in weights.iter().enumerate() {
        left -= w;
        if left < 0. {
            return i;
        }
    }
    weights.iter().rposition(|w| *w > 0.).unwrap_or(0)
}
// Density at which a digit starts to play.
fn need(digit: u8, u: f32) -> f32 {
    if digit >= 9 {
        0.
    } else {
        (9 - digit) as f32 * 0.115 + (u - 0.5) * 0.06
    }
}
fn weight(slot: usize) -> f32 {
    match slot % 16 {
        0 => 1.,
        8 => 0.85,
        4 | 12 => 0.7,
        s if s % 2 == 0 => 0.4,
        _ => 0.2,
    }
}
fn has(tones: &[u8], key: u8) -> bool {
    tones.contains(&(key % 12))
}
impl Setup {
    pub fn look(&self) -> &'static Look {
        &LOOKS[self.style.min(LOOKS.len() - 1)]
    }
    pub fn feel(&self) -> &'static Feel {
        &FEELS[if self.part == Part::Drums { 0 } else { self.feel.min(FEELS.len() - 1) }]
    }
    // Density with the feeling in it.
    fn busy(&self) -> f32 {
        (self.density + self.feel().density * (1. - (self.density * 2. - 1.).abs())).clamp(0., 1.)
    }
    // The same number is a different idea in every style.
    fn beat_seed(&self) -> u32 {
        self.rhythm.unwrap_or(self.seed).wrapping_add(self.style as u32 * 10007)
    }
    fn note_seed(&self) -> u32 {
        self.notes.unwrap_or(self.seed).wrapping_add(self.style as u32 * 10007)
    }
    // What the rhythm and the notes come from right now.
    fn numbers(&self) -> (u32, u32) {
        (self.rhythm.unwrap_or(self.seed), self.notes.unwrap_or(self.seed))
    }
    fn steps(&self) -> usize {
        self.bars * 16
    }
    // The scale that chords are built from always has seven notes.
    fn parent(&self) -> &'static [u8] {
        SCALES[if self.scale >= PENTA { self.scale - PENTA } else { self.scale }].1
    }
    pub fn fits(&self, key: u8) -> bool {
        SCALES[self.scale].1.contains(&((key + 12 - self.key) % 12))
    }
    // Lowest and highest key that a part may use.
    pub fn range(&self) -> (u8, u8) {
        let (lo, hi) = match self.part {
            Part::Melody => (60, 88),
            Part::Chords => (48, 81),
            Part::Bass => (28, 52),
            Part::Arp => (57, 88),
            Part::Drums => return (35, 58),
        };
        let shift = self.octave * 12;
        ((lo + shift).clamp(0, 127) as u8, (hi + shift).clamp(0, 127) as u8)
    }
    fn triad(&self, degree: usize) -> Vec<u8> {
        let s = self.parent();
        (0..3).map(|k| (self.key + s[(degree + 2 * k) % 7]) % 12).collect()
    }
    // Chords of the style, for songs that have none yet.
    pub fn progression(&self) -> Vec<Chord> {
        let l = self.look();
        let seed = self.note_seed();
        let s = self.parent();
        let minor = s[2] == 3;
        let f = self.feel();
        let own = if minor { f.minor } else { f.major };
        let list = if !own.is_empty() { own } else if minor { l.minor } else { l.major };
        let seed = seed.wrapping_add(self.feel as u32 * 7877);
        let home = turns(list, seed, minor, l.flat);
        // The second round of a long idea may go somewhere else.
        let mut away = home;
        if !l.flat && unit(seed, 12, 0) < 0.2 + 0.5 * self.variation {
            let other = turns(list, seed ^ 0x5bd1_e995, minor, l.flat);
            away[2..].copy_from_slice(&other[2..]);
        }
        let turns = home;
        let solid = |d: usize| {
            let t = self.triad(d);
            (t[2] + 12 - t[0]) % 12 == 7
        };
        // Diminished and augmented chords are swapped for a relative with the same role.
        let degree = |d: u8| {
            let d = d as usize;
            [d, d + 2, d + 5, d + 4, 0].into_iter().map(|x| x % 7).find(|&x| solid(x)).unwrap_or(0)
        };
        let order: Vec<(u8, usize)> = match self.bars {
            1 => vec![(turns[0], 8), (turns[if turns[2] != turns[0] { 2 } else { 3 }], 8)],
            2 => vec![(turns[0], 16), (turns[if turns[1] != turns[0] { 1 } else { 2 }], 16)],
            n => (0..n)
                .map(|b| {
                    (if b < 4 { turns[b] } else { away[b % 4] }, 16)
                })
                .collect(),
        };
        let mut at = 0.;
        let mut out: Vec<Chord> = vec![];
        for (d, len) in order {
            let tones = self.triad(degree(d));
            let len = len as f32;
            match out.last_mut().filter(|c| c.tones == tones) {
                Some(c) => c.len += len,
                None => out.push(Chord { at, len, tones }),
            }
            at += len;
        }
        out
    }
    pub fn harmony(&self, around: &Around) -> Vec<Chord> {
        if around.chords.is_empty() {
            return self.progression();
        }
        let mut chords = around.chords.clone();
        for c in chords.iter_mut().filter(|c| c.tones.len() < 3) {
            // Only the root is known, from a bass line. The scale has the rest.
            let root = c.tones[0];
            let place = self.parent().iter().position(|s| (s + self.key) % 12 == root);
            c.tones = place.map_or(vec![root, (root + 7) % 12], |d| self.triad(d));
        }
        chords
    }
    // Steps where chords and basses play at any density. Independent of the chosen chords,
    // so that a rhythm can be kept while they change.
    fn opens(&self, chords: &[Chord], at: usize) -> bool {
        at % 16 == 0 || self.bars == 1 && at == 8 || chords.iter().any(|c| c.at as usize == at)
    }
}
fn chord_at(chords: &[Chord], step: usize) -> &Chord {
    let at = step as f32 + 0.5;
    chords
        .iter()
        .rev()
        .find(|c| c.at <= at)
        .unwrap_or(&chords[0])
}

// The notes of an idea, starting at step 0.
#[cfg(test)]
pub fn beat_for_tests(k: usize) -> Project {
    let mut p = Project::blank();
    for part in [Part::Drums, Part::Bass, Part::Chords, Part::Melody] {
        let set = Setup { part, style: k % LOOKS.len(), seed: k as u32 + 1, bars: 8, ..Default::default() };
        let notes = generate(&set, &Around::default());
        place(&mut p, &set, &notes, Target::New, (0, 0), 0.);
    }
    for t in &mut p.tracks {
        let clips = t.clips.clone();
        for n in 1..4 {
            t.clips.extend(clips.iter().cloned().map(|mut c| {
                c.at += n as f32 * 128.;
                c
            }));
        }
    }
    p.bars = 32;
    p
}
pub fn generate(set: &Setup, around: &Around) -> Vec<Note> {
    let chords = set.harmony(around);
    let mut notes = match set.part {
        Part::Melody => melody(set, &chords),
        Part::Chords => comping(set, &chords),
        Part::Bass => bass(set, &chords, &around.kicks),
        Part::Drums => drums(set),
        Part::Arp => arpeggio(set, &chords),
    };
    finish(set, &mut notes);
    notes
}
// Swing, small human errors, and no key that starts again before it has ended.
fn finish(set: &Setup, notes: &mut Vec<Note>) {
    let seed = set.beat_seed();
    let end = set.steps() as f32;
    let drums = set.part == Part::Drums;
    for (i, n) in notes.iter_mut().enumerate() {
        let slot = n.at as usize;
        let stop = n.at + n.len;
        let u = unit(seed, 900, slot * 128 + n.key as usize);
        let mut late = if slot % 2 == 1 { set.swing * 0.5 } else { 0. };
        // Steps are never early: the engine reads the swing of a song from the step number.
        late += set.human * 0.09 * if drums { u * 0.7 } else { u };
        n.at += late;
        if drums {
            // A drum rings by itself. Its length only shows in the piano roll.
            n.len = n.len.min(end - n.at).max(0.05);
        } else {
            n.len = (stop - n.at).max(0.12);
        }
        let v = unit(seed, 901, i * 16 + slot % 16) - 0.5;
        n.vel = (n.vel * set.feel().loud * (1. + v * set.human * 0.35)).clamp(0.08, 1.);
    }
    notes.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.key.cmp(&b.key)));
    let mut next = [end; 128];
    for n in notes.iter_mut().rev() {
        let k = n.key as usize;
        n.len = n.len.min(next[k] - n.at);
        next[k] = n.at;
    }
    notes.retain(|n| n.len > 0.02 && n.at < end);
}

// One bar of rhythm: the steps that play at this density.
fn cell(set: &Setup, letter: u8, seed: u32) -> Vec<usize> {
    let cells = set.look().melody;
    let first = grow(cells, seed, 0, true);
    // Later bars usually start like the first and end in another way, as answers do.
    let row: Vec<u8> = match letter {
        b'A' => first.to_vec(),
        c => {
            let tail = grow(cells, seed, c as u32, true);
            let joined = c == b'C' || unit(seed, 23, c as usize) < 0.6;
            if joined {
                [&first[..8], &tail[8..]].concat()
            } else {
                tail
            }
        }
    };
    let salt = 24 + letter as u32;
    let mut on: Vec<usize> = (0..16)
        .filter(|&s| row[s].is_ascii_digit())
        .filter(|&s| need(row[s] - b'0', unit(seed, salt, s)) <= set.busy())
        .collect();
    // Quick notes next to a main one.
    let extra: Vec<usize> = on
        .iter()
        .copied()
        .filter(|&s| s % 4 != 3 && s + 1 < 15 && unit(seed, salt + 40, s) < (set.variation - 0.35) * 0.4)
        .map(|s| s + 1)
        .collect();
    on.extend(extra);
    on.sort();
    on.dedup();
    on
}
// The form of the tune. Small letters are the same bar with another ending.
fn form(set: &Setup) -> &'static [u8] {
    let list: &[&str] = match set.bars {
        1 => &["A"],
        2 => &["Aa", "AB", "AC"],
        4 => &["AaAB", "ABAC", "AAaB", "ABaC", "ABAb"],
        _ => &["ABACABaD", "AaBCAaBD", "AAaBAACD", "ABABCCAD"],
    };
    let list = if set.variation < 0.15 && set.bars > 1 {
        if set.bars == 2 { &list[..1] } else { &list[..2] }
    } else {
        list
    };
    choose(list, set.beat_seed(), 31).as_bytes()
}
struct Walker<'a> {
    set: &'a Setup,
    // Every key the tune may use, from low to high.
    pool: Vec<u8>,
    // Degrees that sound settled anywhere in the scale.
    calm: Vec<bool>,
    home: f32,
}
impl Walker<'_> {
    fn strong(slot: usize, gap: usize) -> bool {
        slot % 4 == 0 || gap >= 4
    }
    // Picks places in the pool for the steps of a bar, starting from `last`.
    fn walk(&self, slots: &[usize], tones: impl Fn(usize) -> Vec<u8>, last: &mut Vec<usize>, salt: u32, lift: f32) -> Vec<usize> {
        let set = self.set;
        let l = set.look();
        let seed = set.note_seed();
        let f = set.feel();
        let shape = match f.shapes {
            [] => (unit(seed, salt, 500) * 6.) as usize,
            list => *choose(list, seed, salt + 5000),
        };
        let reach = (2.2 + 1.6 * set.variation) * f.reach;
        let mut out = vec![];
        for (i, &s) in slots.iter().enumerate() {
            let gap = slots.get(i + 1).map_or(16, |n| *n) - s;
            let strong = Self::strong(s, gap);
            let tones = tones(s);
            let t = s as f32 / 16.;
            let contour = match shape {
                0 => (t * std::f32::consts::PI).sin() * 1.6 - 0.5,
                1 => 1. - 1.8 * t,
                2 => 1.6 * t - 0.7,
                3 => 0.8 - (t * std::f32::consts::PI).sin() * 1.5,
                4 => (t * std::f32::consts::TAU).sin(),
                _ => 0.,
            };
            let goal = self.home + lift + f.lift + contour * reach;
            let weights: Vec<f32> = (0..self.pool.len())
                .map(|c| {
                    let key = self.pool[c];
                    let chord = has(&tones, key);
                    let away = (c as f32 - goal) / 2.4;
                    let mut w = (-away * away * 0.5).exp() + 0.0005;
                    let Some(&p) = last.last() else {
                        return if chord { w * w } else { 0. };
                    };
                    let step = c as i32 - p as i32;
                    let semis = (key as i32 - self.pool[p] as i32).abs();
                    w *= match step.abs() {
                        0 => l.repeat * f.repeat,
                        1 => 1.,
                        2 => 0.6,
                        3 => 0.28,
                        4 => 0.18,
                        7 => 0.05,
                        5 | 6 => 0.05,
                        _ => 0.003,
                    };
                    if matches!(semis, 6 | 10 | 11) || semis > 12 {
                        w *= 0.05;
                    }
                    if let [.., q, _] = last[..] {
                        let before = p as i32 - q as i32;
                        if before == 0 && step == 0 {
                            w *= if l.flat { 0.35 } else { 0.08 };
                        }
                        // A leap is answered by a step back.
                        if before.abs() >= 3 {
                            w *= if step * before < 0 && step.abs() <= 2 {
                                2.5
                            } else if step * before > 0 {
                                0.12
                            } else {
                                0.6
                            };
                        }
                        if last.len() > 3 && last[last.len() - 3] == p && step == q as i32 - p as i32 {
                            w *= 0.35;
                        }
                    }
                    let loose = !has(&tones, self.pool[p]) && i > 0;
                    if loose {
                        // Tension moves on by step.
                        w *= if step.abs() == 1 { 2. } else if step == 0 { 0.3 } else { 0.06 };
                    }
                    if chord {
                        w
                    } else if strong {
                        w * 0.015
                    } else {
                        let passing = if step.abs() <= 1 { 0.5 + 0.4 * set.variation } else { 0.07 };
                        w * passing * if self.calm[c] { 1. } else { 0.45 }
                    }
                })
                .collect();
            let c = draw(&weights, unit(seed, salt, s));
            last.push(c);
            out.push(c);
        }
        out
    }
    // The nearest place that belongs to the chord.
    fn settle(&self, c: usize, tones: &[u8]) -> usize {
        (0..self.pool.len())
            .filter(|&k| has(tones, self.pool[k]))
            .min_by_key(|&k| (k.abs_diff(c), k > c))
            .unwrap_or(c)
    }
}
fn melody(set: &Setup, chords: &[Chord]) -> Vec<Note> {
    let l = set.look();
    let (beat, seed) = (set.beat_seed(), set.note_seed());
    let form = form(set);
    let (lo, hi) = set.range();
    let tonic = (lo + 5..).find(|k| k % 12 == set.key).unwrap();
    let top = (tonic as u32 + if set.variation > 0.45 { 12 } else { 9 }).min(hi as u32) as u8;
    let pool: Vec<u8> = (tonic - 5..=top).filter(|k| set.fits(*k)).collect();
    let home = pool.iter().position(|k| *k == tonic).unwrap() as f32
        + if unit(seed, 41, 0) < 0.6 { 1.5 } else { 3.5 };
    // The fourth in major and the sixth in minor pull hard: they pass, they do not sit.
    let minor = set.parent()[2] == 3;
    let calm = pool
        .iter()
        .map(|k| {
            let d = (k + 12 - set.key) % 12;
            !matches!((d, minor), (5 | 11, false) | (8 | 1 | 2, true))
        })
        .collect();
    let w = Walker { set, pool, calm, home };
    let bars = set.bars;
    // Steps of every bar and the place in the pool for each of them.
    let mut lines: Vec<(Vec<usize>, Vec<usize>)> = vec![];
    let mut last = vec![];
    for (b, &letter) in form.iter().enumerate().take(bars) {
        let tones = |s: usize| {
            let all = &chord_at(chords, b * 16 + s).tones;
            // A song may use chords from outside the scale. The tune keeps to what both share.
            let fit: Vec<u8> = all.iter().copied().filter(|t| set.fits(*t)).collect();
            if fit.is_empty() { SCALES[set.scale].1.iter().map(|s| (s + set.key) % 12).collect() } else { fit }
        };
        let base = letter.to_ascii_uppercase();
        let slots = cell(set, base, beat);
        let salt = 60 + base as u32 * 3;
        let lift = match base {
            b'B' if bars > 2 => 1.5,
            b'C' if bars > 4 => 2.,
            _ => 0.,
        };
        let earlier = form[..b].iter().position(|x| x.to_ascii_uppercase() == base);
        let mut line = match earlier {
            None => w.walk(&slots, tones, &mut last, salt, lift),
            Some(e) => {
                let mut line: Vec<usize> = lines[e].1.clone();
                line.truncate(slots.len());
                if letter.is_ascii_lowercase() {
                    // Same opening, new ending.
                    let keep = slots.iter().filter(|s| **s < 8).count().max(slots.len().div_ceil(2));
                    line.truncate(keep);
                    let mut from = line.clone();
                    let tail = w.walk(&slots[keep..], tones, &mut from, salt + 1, lift);
                    line.extend(tail);
                }
                for (i, c) in line.iter_mut().enumerate() {
                    let gap = slots.get(i + 1).copied().unwrap_or(16) - slots[i];
                    if Walker::strong(slots[i], gap) {
                        *c = w.settle(*c, &tones(slots[i]));
                    }
                }
                last.extend(&line);
                line
            }
        };
        let mut slots = slots;
        let close = b + 1 == bars;
        let ask = bars >= 4 && b + 1 == bars / 2;
        if close && bars > 1 && !(l.flat && unit(beat, 42, 0) < 0.6) {
            // The last phrase comes to rest and leaves room before the loop starts again.
            let rest = if unit(beat, 43, 0) < 0.5 { 8 } else { 12 };
            let keep = slots.iter().filter(|s| **s < rest).count();
            slots.truncate(keep);
            line.truncate(keep);
            slots.push(rest);
            let from = line.last().copied().unwrap_or(w.home as usize);
            let t = tones(rest);
            let end = if t.contains(&set.key) { vec![set.key] } else { t };
            let near = w.settle(from, &end);
            line.push(if near.abs_diff(from) > 4 { w.settle(from, &tones(rest)) } else { near });
        } else if let Some(c) = line.last_mut().filter(|_| close || ask) {
            let t = tones(*slots.last().unwrap());
            let open: Vec<u8> = t.iter().copied().filter(|x| *x != set.key).collect();
            *c = w.settle(*c, if ask && !open.is_empty() { &open } else { &t });
        }
        if let (Some(n), Some(c)) = (last.last_mut(), line.last()) {
            *n = *c;
        }
        lines.push((slots, line));
    }
    let mut all: Vec<(usize, u8)> = lines
        .iter()
        .enumerate()
        .flat_map(|(b, (slots, line))| slots.iter().zip(line).map(move |(s, c)| (b * 16 + s, *c)))
        .map(|(at, c)| (at, w.pool[c]))
        .collect();
    // A tune that got stuck on two notes moves its light ones to the step beside them.
    let few = all.iter().map(|n| n.1).collect::<std::collections::BTreeSet<_>>();
    if few.len() < 3 && all.len() > 4 {
        let end = all.len() - 1;
        for (i, n) in all[..end].iter_mut().enumerate().filter(|(i, n)| *i > 0 && n.0 % 8 != 0) {
            let c = w.pool.iter().position(|k| *k == n.1).unwrap_or(0);
            let to = if unit(seed, 47, i) < 0.5 { c.saturating_sub(1) } else { c + 1 };
            n.1 = w.pool[to.min(w.pool.len() - 1)];
        }
    }
    let total = set.steps();
    all.iter()
        .enumerate()
        .map(|(i, &(at, key))| {
            let next = all.get(i + 1).map_or(total, |n| n.0);
            let gap = (next - at) as f32;
            let mut n = Note::new(at as f32, key);
            let short = unit(beat, 44, at % 16) < 0.25;
            n.len = (gap * (l.legato * set.feel().legato).min(l.legato.max(1.)) * if short { 0.6 } else { 1. }).clamp(0.4, 10.);
            let phrase = ((at % 32) as f32 / 32. * std::f32::consts::PI).sin();
            n.vel = 0.56 + 0.2 * weight(at) + 0.1 * phrase + 0.06 * (unit(beat, 45, at % 16) - 0.5);
            if l.rolls > 0.8 && gap >= 2. && at % 4 == 2 && unit(beat, 46, at) < (set.variation - 0.5) * 0.4 {
                n.len = 2.;
                n.repeat = 3;
            }
            n
        })
        .collect()
}
// Places the tones close to the last chord, so that every voice moves as little as it can.
fn voicing(tones: &[u8], last: &[u8], (lo, hi): (u8, u8), u: f32) -> Vec<u8> {
    let mid = (lo as f32 + hi as f32) / 2. - 1.5;
    let mut best: (f32, Vec<u8>) = (f32::MAX, vec![]);
    for turn in 0..tones.len() {
        for base in lo..=lo + 23 {
            if base % 12 != tones[turn] {
                continue;
            }
            let mut v = vec![base];
            for k in 1..tones.len() {
                let t = tones[(turn + k) % tones.len()];
                let from = *v.last().unwrap();
                v.push(from + (t + 12 - from % 12) % 12);
            }
            v.sort();
            v.dedup();
            if *v.last().unwrap() > hi {
                continue;
            }
            // Four voices open up when the second from the top drops an octave.
            let mut drop = v.clone();
            let k = drop.len().saturating_sub(2);
            if drop.len() > 3 && drop[k] >= lo + 12 {
                drop[k] -= 12;
                drop.sort();
            }
            for v in [v, drop] {
                let mean = v.iter().map(|k| *k as f32).sum::<f32>() / v.len() as f32;
                let mut cost = (mean - mid).abs() * 0.7;
                for p in v.windows(2) {
                    let gap = p[1] - p[0];
                    // Close intervals turn to mud down low, and seconds on top bite.
                    if gap < 5 && p[0] < 50 {
                        cost += 3.;
                    }
                    if gap == 1 {
                        cost += if p[1] == *v.last().unwrap() { 5. } else { 1.5 };
                    }
                }
                if last.is_empty() {
                    cost += ((v[0] % 12) as f32 * 7.3 + u * 97.).sin() * 2.5;
                    cost += if v[0] % 12 == tones[0] { 0. } else { 1. };
                } else {
                    let near = |k: u8, o: &[u8]| o.iter().map(|x| x.abs_diff(k)).min().unwrap_or(0) as f32;
                    cost += v.iter().map(|k| near(*k, last)).sum::<f32>();
                    cost += v.last().unwrap().abs_diff(*last.last().unwrap()) as f32 * 0.6;
                }
                if cost < best.0 {
                    best = (cost, v);
                }
            }
        }
    }
    best.1
}
fn comping(set: &Setup, chords: &[Chord]) -> Vec<Note> {
    let l = set.look();
    let (beat, seed) = (set.beat_seed(), set.note_seed());
    let s = set.parent();
    let seventh = |root: u8, up: usize| {
        let i = s.iter().position(|x| (x + set.key) % 12 == root)?;
        Some((s[(i + up) % 7] + set.key) % 12)
    };
    let rich = (l.color + set.feel().color).max(0.) * (0.55 + 0.9 * set.variation);
    let wants = [unit(seed, 71, 0) < rich, unit(seed, 72, 0) < rich - 0.55];
    let mut shapes: Vec<Vec<u8>> = vec![];
    for c in chords {
        let mut tones = c.tones.clone();
        let third = tones.get(1).map_or(4, |t| (t + 12 - tones[0]) % 12);
        for (want, up) in [(wants[0], 6), (wants[1], 8)] {
            let Some(t) = seventh(tones[0], up % 7).filter(|_| want) else {
                continue;
            };
            let d = (t + 12 - tones[0]) % 12;
            // A minor ninth sounds like a mistake, and a dominant ninth needs its third.
            if d != 1 && !tones.contains(&t) && !(up == 8 && third == 5) {
                tones.push(t);
            }
        }
        let last = shapes.last().cloned().unwrap_or_default();
        shapes.push(voicing(&tones, &last, set.range(), unit(seed, 73, 0)));
    }
    let own = [grow(l.chords, beat, 1, true), grow(l.chords, beat, 2, true)];
    let mut hits = vec![];
    for b in 0..set.bars {
        // Every other bar may answer with a different pattern.
        let turn = b % 2 == 1 && unit(beat, 75, 0) < set.variation * 0.7;
        let row = &own[turn as usize];
        for (s, &d) in row.iter().enumerate() {
            let at = b * 16 + s;
            let start = set.opens(chords, at);
            if start || d.is_ascii_digit() && need(d - b'0', unit(beat, 76, s)) <= set.busy() {
                hits.push(at);
            }
        }
    }
    let total = set.steps();
    let mut out = vec![];
    for (i, &at) in hits.iter().enumerate() {
        let next = hits.get(i + 1).copied().unwrap_or(total);
        let k = chords.iter().rposition(|c| c.at <= at as f32 + 0.5).unwrap_or(0);
        let shape = &shapes[k];
        let gap = (next - at) as f32;
        let len = (gap * 0.97).min(l.hold).max(0.5);
        let loose = set.human * if l.hold > 4. && l.color > 0.5 { 0.16 } else { 0.05 };
        for (v, &key) in shape.iter().enumerate() {
            let mut n = Note::new(at as f32 + v as f32 * loose, key);
            n.len = (len - v as f32 * loose).max(0.3);
            let top = v + 1 == shape.len();
            n.vel = 0.5 + 0.16 * weight(at) + if top { 0.08 } else { 0. };
            out.push(n);
        }
    }
    out
}
// The kick of the style as steps with the density they need.
fn kicks(set: &Setup) -> Vec<(usize, f32)> {
    let row = grow(set.look().kicks, set.beat_seed(), 3, false);
    (0..set.steps())
        .filter_map(|at| match row[at % row.len()] {
            b'X' | b'x' => Some((at, 0.)),
            d if d.is_ascii_digit() => Some((at, need(d - b'0', unit(set.beat_seed(), 82, at % row.len())))),
            _ => None,
        })
        .collect()
}
fn bass(set: &Setup, chords: &[Chord], heard: &[usize]) -> Vec<Note> {
    let l = set.look();
    let (beat, seed) = (set.beat_seed(), set.note_seed());
    let total = set.steps();
    let kicks = if heard.is_empty() {
        kicks(set)
    } else {
        heard.iter().filter(|at| **at < total).map(|&at| (at, 0.)).collect()
    };
    let row = grow(l.bass, beat, 4, true);
    let mut hits: Vec<(usize, f32)> = vec![];
    for at in 0..total {
        let s = at % 16;
        let kick = kicks.iter().find(|k| k.0 == at).map(|k| k.1);
        let own = row[s].is_ascii_digit().then(|| need(row[s] - b'0', unit(beat, 84, s)));
        let start = set.opens(chords, at);
        let n = if l.locked {
            // Loud steps of the kick come first; busier settings follow all of it.
            kick.map(|k| k.max(match s {
                0 => 0.,
                _ if s % 2 == 0 => 0.12 + 0.3 * unit(beat, 85, s),
                _ => 0.2 + 0.35 * unit(beat, 85, s),
            }))
            .or(own.map(|n| n + 0.55))
        } else {
            own.map(|n| if kick.is_some() { n - 0.2 } else { n })
        };
        // Offbeat basses leave the first beat to the kick.
        let first = start && (l.locked || row[0] == b'9');
        if first || n.is_some_and(|n| n <= set.busy()) {
            hits.push((at, unit(seed, 86, at)));
        }
    }
    let (lo, hi) = set.range();
    let root = |t: u8| (lo..).find(|k| k % 12 == t).unwrap();
    let mut out: Vec<Note> = vec![];
    for (i, &(at, u)) in hits.iter().enumerate() {
        let c = chord_at(chords, at);
        let next = hits.get(i + 1).map_or(total, |n| n.0);
        let gap = (next - at) as f32;
        let low = root(c.tones[0]);
        let opens = i == 0 || !std::ptr::eq(chord_at(chords, hits[i - 1].0), c) || at % 16 == 0;
        let after = chord_at(chords, next % total);
        let leads = !std::ptr::eq(after, c) || next == total;
        let [fifth, octave, walk] = l.moves;
        let push = 0.5 + set.variation;
        let mut key = low;
        if !opens {
            // The same step of every second bar moves alike, which makes the line a riff.
            let u = if unit(seed, 87, at % 16) < 0.75 { unit(seed, 88, at % 16) } else { u };
            let goal = root(after.tones[0]);
            if leads && gap <= 4. && goal != low && u < walk * push {
                // One scale step away from the next root, on the side it comes from.
                let side = if low < goal { -1 } else { 1 };
                key = (1..=2)
                    .map(|d| (goal as i32 + side * d) as u8)
                    .find(|k| set.fits(*k) && (lo..=hi).contains(k))
                    .unwrap_or(low);
            } else if u > 1. - octave * push && low + 12 <= hi {
                key = low + 12;
            } else if u > 1. - (octave + fifth) * push {
                let t = c.tones.get(2).copied().unwrap_or(c.tones[0]);
                key = (low..).find(|k| k % 12 == t).unwrap();
            }
        }
        let mut n = Note::new(at as f32, key.min(hi));
        // A held note would clash once the chord has moved on.
        let left = match chord_at(chords, (at + gap as usize).min(total - 1)) {
            x if std::ptr::eq(x, c) => gap,
            _ => (c.at + c.len) as f32 - at as f32,
        };
        n.len = (gap.min(left) * 0.96).min(l.bass_len).max(0.4);
        n.vel = 0.72 + 0.16 * weight(at) + if key > low + 7 { -0.06 } else { 0. };
        // The slide of an 808: the old note still sounds while the next one, higher, starts.
        let slides = l.locked && l.bass_len > 7. && i > 0 && (at / 16) % 2 == 1 && at % 16 >= 8;
        if slides && gap <= 6. && unit(beat, 89, at) < set.variation * 0.7 {
            n.key = if low + 12 <= hi { low + 12 } else { low };
            if let Some(p) = out.last_mut().filter(|p| p.key != n.key) {
                p.len = at as f32 - p.at + 0.6;
            }
        }
        out.push(n);
    }
    out
}
fn arpeggio(set: &Setup, chords: &[Chord]) -> Vec<Note> {
    let l = set.look();
    let (beat, seed) = (set.beat_seed(), set.note_seed());
    let row = grow(l.arp, beat, 5, true);
    let (lo, hi) = set.range();
    let order = (unit(seed, 92, 0) * 5.) as usize;
    let wide = 4 + (unit(seed, 93, 0) * (2.5 + 2. * set.variation)) as usize;
    let base = lo + 3 + (unit(seed, 94, 0) * 5.) as u8;
    // A run of an odd length over even bars keeps turning.
    let turn = if unit(beat, 95, 0) < set.variation - 0.35 { 12 } else { 16 };
    let mut out: Vec<Note> = vec![];
    let mut k = 0;
    for at in 0..set.steps() {
        let s = at % 16;
        if at % 16 == 0 || turn == 12 && at % 12 == 0 {
            k = 0;
        }
        let d = row[s];
        if !d.is_ascii_digit() || need(d - b'0', unit(beat, 96, s)) > set.busy() {
            continue;
        }
        let c = chord_at(chords, at);
        let fit: Vec<u8> = c.tones.iter().copied().filter(|t| set.fits(*t)).collect();
        let fit = if fit.is_empty() { &c.tones } else { &fit };
        let ladder: Vec<u8> = (base..=hi).filter(|k| has(fit, *k)).take(wide).collect();
        let n = ladder.len();
        let i = match order {
            0 => k % n,
            1 => n - 1 - k % n,
            2 => {
                let p = k % (2 * n - 2).max(1);
                p.min(2 * n - 2 - p.min(2 * n - 2)).min(n - 1)
            }
            3 => [0, 2, 1, 3, 2, 4, 3, 1][k % 8] % n,
            _ => (unit(seed, 97, k % 8) * n as f32) as usize,
        };
        k += 1;
        let mut note = Note::new(at as f32, ladder[i]);
        note.vel = 0.52 + 0.2 * weight(at);
        out.push(note);
    }
    let total = set.steps() as f32;
    for i in 0..out.len() {
        let next = out.get(i + 1).map_or(total, |n| n.at);
        out[i].len = ((next - out[i].at) * (0.35 + 0.6 * (l.legato * set.feel().legato).min(1.1))).min(4.);
    }
    out
}
fn drums(set: &Setup) -> Vec<Note> {
    let l = set.look();
    let seed = set.beat_seed();
    let total = set.steps();
    let mut out: Vec<Note> = vec![];
    let kick = grow(l.kicks, seed, 3, false);
    let last = total - 16;
    // The colors of the kit are the "notes" of a beat; its kick and its backbeat are the rhythm.
    let color = set.note_seed();
    let end = (set.bars > 1 && (set.bars > 2 || set.variation > 0.3)).then(|| choose(l.fills, color, 101));
    let ghosts = |key: u8| matches!(key, 38 | 39 | 40);
    let made = |lanes: styles::Lanes, seed: u32, salt: u32| -> Vec<(u8, Vec<u8>)> {
        lanes.iter().enumerate().map(|(i, r)| (r.0, grow(&[r.1], seed, salt + i as u32, false))).collect()
    };
    let hats = made(choose(l.hats, color, 103), color, 10);
    let (back, extra) = (made(choose(l.backs, seed, 102), seed, 20), made(choose(l.extras, color, 104), color, 30));
    let kick_lane = [(l.kick, kick)];
    let lanes = kick_lane.iter().chain(&back).chain(&hats).chain(&extra);
    for (n, (key, row)) in lanes.enumerate() {
        let key = *key;
        let hat = matches!(key, 42 | 44 | 46 | 51 | 58);
        for at in 0..total {
            let s = at % 16;
            let mut c = row[at % row.len()];
            // Hats and shakers fill their own gaps when a beat gets busy.
            if c == b'.' && hats.first().is_some_and(|h| h.0 == key && hat) && hats.iter().all(|h| h.1[at % h.1.len()] == b'.') {
                c = if s % 2 == 0 { b'2' } else { b'1' };
            }
            if !hat && end.is_some_and(|f| at >= last + f.from) {
                continue;
            }
            let u = unit(seed, 110 + n as u32, at % row.len());
            let vel = match c {
                b'X' => 0.95,
                b'x' => 0.78,
                b'g' => 0.34,
                d if d.is_ascii_digit() && need(d - b'0', u) <= set.density => {
                    if ghosts(key) {
                        0.32
                    } else if key == l.kick {
                        0.74
                    } else {
                        0.5
                    }
                }
                _ => continue,
            };
            let beat = match s % 4 {
                0 => 1.,
                2 => 0.84,
                _ => 0.64,
            };
            let vel = if hat && key != 46 { vel * beat } else { vel };
            // Small, repeatable differences between the bars.
            let drop = c.is_ascii_digit() && unit(seed, 130 + n as u32, at) < set.variation * 0.25;
            if drop {
                continue;
            }
            let mut note = Note::new(at as f32, key);
            note.vel = vel;
            out.push(note);
        }
    }
    if let Some(f) = end {
        for &(key, row) in f.lanes {
            for (s, c) in row.bytes().enumerate().filter(|x| x.1 != b'.') {
                let mut n = Note::new((last + s) as f32, key);
                n.vel = match c {
                    b'X' => 0.95,
                    b'x' => 0.78,
                    _ => 0.36,
                };
                out.push(n);
            }
        }
    }
    if l.rolls > 0. {
        rolls(set, &mut out);
    }
    out
}
// Hat rolls: a few steps break into quick strokes, mostly just before a strong beat.
fn rolls(set: &Setup, out: &mut Vec<Note>) {
    let seed = set.note_seed();
    let chance = set.look().rolls * (0.05 + 0.38 * set.variation);
    let spots: Vec<usize> = out
        .iter()
        .filter(|n| n.key == 42 && n.at as usize % 2 == 0)
        .map(|n| n.at as usize)
        .filter(|&at| {
            let place = match at % 16 {
                14 | 6 => 1.,
                10 | 4 => 0.6,
                0 => 0.1,
                _ => 0.35,
            };
            // The first bar states the beat plainly.
            unit(seed, 140, at) < chance * place * if at < 16 { 0.35 } else { 1. }
        })
        .collect();
    for at in spots {
        let u = unit(seed, 141, at);
        let i = out.iter().position(|n| n.key == 42 && n.at as usize == at).unwrap();
        out.retain(|n| !(matches!(n.key, 42 | 46) && n.at as usize == at + 1));
        let i = i.min(out.iter().rposition(|n| n.key == 42 && n.at as usize == at).unwrap());
        if u < 0.4 {
            // Rising thirty-seconds.
            out.remove(i);
            for k in 0..4 {
                let mut n = Note::new(at as f32 + k as f32 * 0.5, 42);
                n.len = 0.45;
                n.vel = 0.38 + 0.13 * k as f32;
                out.push(n);
            }
        } else {
            let n = &mut out[i];
            n.len = 2.;
            n.repeat = if u < 0.7 { 3 } else if u < 0.9 { 4 } else { 6 };
            n.vel *= 0.8;
        }
    }
}

fn named(name: &str, words: &[&str]) -> bool {
    let name = name.to_lowercase();
    words.iter().any(|w| name.contains(w))
}
fn kit(t: &Track) -> bool {
    use crate::native::{shelf::SHELF, vault, Kind};
    t.instrument.as_ref().is_some_and(|s| match s.native() {
        Some(Kind::Vault) => {
            let i = Kind::Vault.values(&s.data)[vault::INSTRUMENT] as usize;
            SHELF.get(i).is_some_and(|m| m.group == "Drums")
        }
        _ => false,
    })
}
// The drum that a channel of its own plays, as a key of the kits.
fn drum(t: &Track) -> Option<u8> {
    if kit(t) || t.is_audio() {
        return None;
    }
    if t.instrument.is_none() {
        match t.sound {
            Sound::Kick => return Some(36),
            Sound::Clap => return Some(39),
            Sound::Hat if named(&t.name, &["open"]) => return Some(46),
            Sound::Hat => return Some(42),
            Sound::Sample => {}
            _ => return None,
        }
    }
    [
        (36, &["kick", "bumbo"][..]),
        (38, &["snare", "caixa"]),
        (39, &["clap", "palma"]),
        (46, &["open hat", "openhat", "open hh"]),
        (42, &["hat", "chimbal"]),
        (58, &["shaker"]),
        (54, &["tamb"]),
        (56, &["cowbell"]),
        (37, &["rim", "stick"]),
        (48, &["tom", "conga", "perc"]),
        (51, &["ride"]),
        (49, &["crash"]),
    ]
    .into_iter()
    .find(|d| named(&t.name, d.1))
    .map(|d| d.0)
}
fn rhythmic(t: &Track) -> bool {
    let sampler = t.sound == Sound::Sample && t.instrument.is_none();
    kit(t) || drum(t).is_some() || sampler && {
        let mut keys = t.patterns.iter().flatten().map(|n| n.key);
        let first = keys.next();
        keys.all(|k| Some(k) == first)
    }
}
// Notes that sound in the bars of the idea, with their place counted from its start.
fn heard<'a>(p: &'a Project, view: View, len: usize, skip: Option<usize>) -> impl Iterator<Item = (&'a Track, f32, Note)> {
    let len = len as f32;
    p.tracks
        .iter()
        .enumerate()
        .filter(move |(i, t)| Some(*i) != skip && !t.mute && !t.is_audio())
        .flat_map(move |(_, t)| {
            // Where a pattern is laid, from which step of it, and for how long.
            let spans: Vec<(f32, f32, f32, usize)> = match view {
                View::Song(at) => t
                    .clips
                    .iter()
                    .filter(|c| c.source.is_none() && !c.muted && c.at < at + len && c.at + c.len > at)
                    .map(|c| (c.at - at, c.offset, c.len, c.pat))
                    .collect(),
                View::Pattern(pat) if t.is_channel() && pat < t.patterns.len() => {
                    let size = t.size.max(1.);
                    (0..(len / size).ceil() as usize).map(|k| (k as f32 * size, 0., size, pat)).collect()
                }
                _ => vec![],
            };
            spans.into_iter().flat_map(move |(at, offset, span, pat)| {
                t.patterns[pat].iter().filter_map(move |n| {
                    let from = at + n.at - offset;
                    let to = (from + n.len).min(at + span).min(len);
                    let start = from.max(at).max(0.);
                    // A note that began before is still part of the chord, but not a new hit.
                    (to > start).then(|| (t, from, Note { at: start, len: to - start, ..*n }))
                })
            })
        })
}
// The key of everything written so far, from how often each tone sounds.
pub fn find_key(p: &Project) -> Option<(u8, usize)> {
    let mut sum = [0f32; 12];
    for t in p.tracks.iter().filter(|t| !t.is_audio() && !rhythmic(t)) {
        for n in t.patterns.iter().flatten() {
            let low = if n.key < 52 { 1.5 } else { 1. };
            sum[n.key as usize % 12] += n.len.min(16.).sqrt() * n.vel * low;
        }
    }
    let total: f32 = sum.iter().sum();
    if sum.iter().filter(|v| **v > 0.).count() < 3 {
        return None;
    }
    const MAJOR: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MINOR: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.6, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let fit = |key: usize, shape: &[f32; 12]| {
        let mean = shape.iter().sum::<f32>() / 12.;
        let size = shape.iter().map(|v| (v - mean).powi(2)).sum::<f32>().sqrt();
        (0..12).map(|i| (shape[i] - mean) * sum[(i + key) % 12]).sum::<f32>() / size
    };
    let (key, minor, _) = (0..12)
        .flat_map(|k| [(k, false, fit(k, &MAJOR)), (k, true, fit(k, &MINOR))])
        .max_by(|a, b| a.2.total_cmp(&b.2))?;
    let share = |d: usize| sum[(key + d) % 12] / total;
    // One tone tells the relatives of a scale apart, as long as its rival stays away.
    let swaps = |new: usize, old: usize| share(new) > 0.025 && share(new) > share(old) * 2.;
    let scale = if minor {
        if swaps(11, 10) {
            2
        } else if swaps(9, 8) {
            3
        } else if swaps(1, 2) {
            4
        } else {
            1
        }
    } else if swaps(10, 11) {
        5
    } else {
        0
    };
    Some((key as u8, scale))
}
fn name_chord(sum: &[f32; 12], lowest: u8) -> Option<Vec<u8>> {
    const SHAPES: [&[u8]; 10] = [
        &[0, 4, 7], &[0, 3, 7], &[0, 3, 6], &[0, 5, 7], &[0, 2, 7], &[0, 4, 7, 11], &[0, 3, 7, 10], &[0, 4, 7, 10],
        &[0, 3, 6, 10], &[0, 4, 8],
    ];
    let total: f32 = sum.iter().sum();
    let real = sum.iter().filter(|v| **v > total * 0.07).count();
    if total > 0. && real >= 3 {
        let (score, tones) = (0..12u8)
            .flat_map(|root| SHAPES.iter().map(move |s| (root, *s)))
            .filter(|(root, shape)| {
                // Nothing is suspended while a third sounds.
                let third = |d: u8| sum[((root + d) % 12) as usize] > total * 0.06;
                !matches!(shape[1], 2 | 5) || !third(3) && !third(4)
            })
            .map(|(root, shape)| {
                let tones: Vec<u8> = shape.iter().map(|d| (root + d) % 12).collect();
                let inside: f32 = tones.iter().map(|t| sum[*t as usize]).sum::<f32>() / total;
                let missing = tones.iter().filter(|t| sum[**t as usize] < total * 0.04).count() as f32;
                let mut score = inside - 0.7 * (1. - inside) - missing * 0.25 - (shape.len() - 3) as f32 * 0.03;
                if root == lowest % 12 {
                    score += 0.18;
                }
                if shape[1] == 5 || shape[1] == 2 || shape[2] != 7 {
                    score -= 0.06;
                }
                (score, tones)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))?;
        if score > 0.5 {
            return Some(tones);
        }
    }
    (total > 0. && lowest < 52).then(|| vec![lowest % 12])
}
// Reads chords and kicks from the bars that will get the idea. Skips the channel
// that it replaces.
pub fn around(p: &Project, view: View, steps: usize, skip: Option<usize>) -> Around {
    const HALF: usize = 8;
    let mut parts = vec![([0f32; 12], 127u8); steps.div_ceil(HALF)];
    let mut kicks = vec![];
    for (t, from, n) in heard(p, view, steps, skip) {
        if kit(t) || drum(t).is_some() {
            if from >= -0.5 && (kit(t) && matches!(n.key, 35 | 36) || drum(t) == Some(36)) {
                kicks.push(n.at.round() as usize);
            }
            continue;
        }
        if rhythmic(t) {
            continue;
        }
        for (i, (sum, lowest)) in parts.iter_mut().enumerate() {
            let a = (i * HALF) as f32;
            let part = (n.at + n.len).min(a + HALF as f32) - n.at.max(a);
            if part > 0. {
                sum[n.key as usize % 12] += part.min(HALF as f32).sqrt() * (0.4 + n.vel) * if n.key < 52 { 1.4 } else { 1. };
                // A tail that hangs over from the last chord is not the bass of this one.
                if part > 0.75 {
                    *lowest = (*lowest).min(n.key);
                }
            }
        }
    }
    kicks.sort();
    kicks.dedup();
    let found: Vec<Option<Vec<u8>>> = parts.iter().map(|(sum, low)| name_chord(sum, *low)).collect();
    let mut chords: Vec<Chord> = vec![];
    if found.iter().flatten().count() * 2 >= found.len() {
        let mut now = found.iter().flatten().next().cloned().unwrap_or_default();
        for (i, f) in found.into_iter().enumerate() {
            let tones = f.unwrap_or_else(|| now.clone());
            // A melody that rests on the root alone does not cancel the chord under it.
            let tones = if tones.len() == 1 && now.first() == tones.first() { now.clone() } else { tones };
            now = tones.clone();
            match chords.last_mut().filter(|c| c.tones == tones) {
                Some(c) => c.len += HALF as f32,
                None => chords.push(Chord { at: (i * HALF) as f32, len: HALF as f32, tones }),
            }
        }
    }
    Around { chords, kicks }
}
pub fn chord_name(c: &Chord) -> String {
    let root = c.tones[0];
    let shape: Vec<u8> = c.tones.iter().map(|t| (t + 12 - root) % 12).collect();
    let kind = match shape[..] {
        [0, 4, 7] => "",
        [0, 3, 7] => "m",
        [0, 3, 6] => "dim",
        [0, 4, 8] => "aug",
        [0, 5, 7] => "sus4",
        [0, 2, 7] => "sus2",
        [0, 4, 7, 11] => "maj7",
        [0, 3, 7, 10] => "m7",
        [0, 4, 7, 10] => "7",
        [0, 3, 6, 10] => "m7b5",
        _ => "5",
    };
    format!("{}{kind}", crate::native::KEYS[root as usize % 12])
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Target {
    New,
    // The channel and the pattern that are open.
    Here,
    // Every drum on the channel that has its sound.
    Spread,
    // The notes that are there, partly changed.
    Mine,
}
// What can be chosen, by name.
pub fn lists() -> (Vec<&'static str>, Vec<&'static str>) {
    (LOOKS.iter().map(|l| l.name).collect(), FEELS.iter().map(|f| f.name).collect())
}
pub fn names() -> serde_json::Value {
    let styles: Vec<_> = LOOKS.iter().map(|l| format!("{} ({} bpm)", l.name, l.bpm)).collect();
    serde_json::json!({"styles": styles, "feelings": lists().1, "scales": SCALES.map(|s| s.0)})
}
pub fn scale_of(style: usize) -> Option<usize> {
    LOOKS[style].scale
}
pub fn tempo_of(style: usize) -> u32 {
    LOOKS[style].bpm
}
// A native instrument by the name of its preset.
pub fn instrument(name: &str) -> Option<crate::host::Insert> {
    use crate::native::{encode, preset, shelf::SHELF, vault, Kind, PRESETS};
    let (kind, data) = match SHELF.iter().position(|m| m.name == name) {
        Some(i) => (Kind::Vault, encode(&vault::ready(i))),
        None => (Kind::Flux, encode(&preset(PRESETS.iter().position(|p| p.name == name)?))),
    };
    let mut slot = kind.insert();
    slot.data = data;
    Some(slot)
}
impl Setup {
    pub fn voice(&self) -> &'static str {
        let l = self.look();
        match self.part {
            Part::Melody => l.play[0],
            Part::Chords => l.play[1],
            Part::Bass => l.play[2],
            Part::Arp => l.play[3],
            Part::Drums => l.kit,
        }
    }
}
fn lay(t: &mut Track, notes: &[Note], steps: f32, pat: usize, at: f32) {
    if t.patterns.len() <= pat {
        t.patterns.resize_with(pat + 1, Vec::new);
    }
    let old = t.size;
    t.size = old.max(steps);
    // A longer pattern gets the idea more than once.
    t.patterns[pat] = (0..(t.size / steps).ceil() as usize)
        .flat_map(|k| notes.iter().map(move |n| Note { at: n.at + k as f32 * steps, ..*n }))
        .filter(|n| n.at < t.size)
        .collect();
    let starts: Vec<f32> = t.clips.iter().map(|c| c.at).collect();
    let size = t.size;
    for c in t.clips.iter_mut().filter(|c| c.pat == pat && c.source.is_none()) {
        if c.offset == 0. && c.len == old {
            let next = starts.iter().copied().filter(|x| *x > c.at).fold(f32::MAX, f32::min);
            c.len = size.min(next - c.at).max(c.len);
        }
    }
    let free = !t.clips.iter().any(|c| c.at < at + size && c.at + c.len > at);
    if !t.clips.iter().any(|c| c.pat == pat) && free {
        t.clips.push(Clip::new(at, size, pat));
    }
}
// Writes the idea into a project. Returns the tracks that got notes, or None when there
// is nowhere to put them.
pub fn place(p: &mut Project, set: &Setup, notes: &[Note], target: Target, (sel, pat): (usize, usize), at: f32) -> Option<Vec<usize>> {
    let steps = set.steps() as f32;
    let touched = match target {
        Target::New => {
            let mix = set.look().mix;
            let (name, color, level) = match set.part {
                Part::Melody => ("Melody", 4, mix[0]),
                Part::Chords => ("Chords", 3, mix[1]),
                Part::Bass => ("Bass", 2, mix[2]),
                Part::Drums => ("Drums", 0, 0.6),
                Part::Arp => ("Arpeggio", 5, mix[3]),
            };
            let mut t = Track::new(Sound::Keys, color);
            let taken = |n: &str| p.tracks.iter().any(|t| t.name == n);
            t.name = std::iter::once(name.to_string())
                .chain((2..).map(|k| format!("{name} {k}")))
                .find(|n| !taken(n))?;
            t.instrument = Some(instrument(set.voice())?);
            t.level = level;
            t.clips.clear();
            lay(&mut t, notes, steps, pat, at);
            p.tracks.push(t);
            vec![p.tracks.len() - 1]
        }
        Target::Here => {
            let t = p.tracks.get_mut(sel).filter(|t| !t.is_audio())?;
            lay(t, notes, steps, pat, at);
            vec![sel]
        }
        Target::Mine => {
            let t = p.tracks.get_mut(sel).filter(|t| !t.is_audio())?;
            *t.patterns.get_mut(pat)? = notes.to_vec();
            vec![sel]
        }
        Target::Spread => {
            let found: Vec<(usize, u8)> = p.tracks.iter().enumerate().filter_map(|(i, t)| Some((i, drum(t)?))).collect();
            let mut lists: std::collections::BTreeMap<usize, Vec<Note>> = Default::default();
            for n in notes {
                // Without a channel of its own, a drum goes to its closest relative.
                let kin: &[u8] = match n.key {
                    35 | 36 => &[36],
                    38 | 40 => &[38, 39],
                    39 => &[39, 38],
                    42 | 44 => &[42],
                    46 => &[46, 42],
                    58 => &[58, 54, 42],
                    51 => &[51, 42],
                    54 => &[54, 58],
                    k => &[k, 48][..if k == 48 { 1 } else { 2 }],
                };
                if let Some((i, _)) = kin.iter().find_map(|k| found.iter().find(|f| f.1 == *k)) {
                    let t = &p.tracks[*i];
                    let mut n = *n;
                    n.key = t.key();
                    n.len = if n.repeat > 1 { n.len } else { t.step_len(p.bpm) };
                    let list = lists.entry(*i).or_default();
                    if !list.iter().any(|o| (o.at - n.at).abs() < 0.2) {
                        list.push(n);
                    }
                }
            }
            for (i, list) in &lists {
                lay(&mut p.tracks[*i], list, steps, pat, at);
            }
            lists.into_keys().collect()
        }
    };
    if touched.is_empty() {
        return None;
    }
    let end = touched
        .iter()
        .flat_map(|i| p.tracks[*i].clips.iter())
        .map(|c| c.at + c.len)
        .fold(0., f32::max);
    p.bars = p.bars.max((end / 16.).ceil() as usize).min(4096);
    Some(touched)
}
#[cfg(test)]
mod tests;
