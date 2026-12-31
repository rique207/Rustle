// "Paper Lanterns": the song that opens as the demo. Everything in it is made with the
// instruments and effects that come with Rustle, and every part stays editable.
use crate::{
    native::{encode, preset, shelf::SHELF, vault, Kind, PRESETS},
    project::*,
};
type Set<'a> = &'a [(usize, f32)];
const BARS: usize = 80;
// Bass note and four voices for the main loop, one chord in each bar.
const MAIN: [(u8, [u8; 4]); 4] = [
    (29, [56, 60, 63, 67]), // Fm9
    (25, [53, 56, 60, 63]), // Dbmaj9
    (32, [55, 58, 60, 63]), // Abmaj9
    (27, [55, 58, 61, 65]), // Eb9
];
// The break looks up from another place.
const LIFT: [(u8, [u8; 4]); 4] = [
    (34, [56, 60, 61, 65]), // Bbm9
    (36, [55, 58, 60, 63]), // Cm7
    (25, [53, 56, 60, 63]), // Dbmaj9
    (27, [56, 58, 61, 65]), // Eb9sus
];
// Step in eight bars, length, key.
const HOOK: [(f32, f32, u8); 34] = [
    (0., 3., 72), (3., 3., 75), (6., 6., 79), (12., 2., 77), (14., 2., 75),
    (16., 5., 77), (22., 2., 75), (24., 6., 72), (30., 2., 68),
    (32., 3., 70), (35., 3., 72), (38., 7., 75), (46., 2., 72),
    (48., 7., 70), (56., 2., 68), (58., 2., 70), (60., 4., 72),
    (64., 3., 72), (67., 3., 75), (70., 4., 79), (74., 4., 80), (78., 2., 79),
    (80., 5., 77), (86., 2., 80), (88., 6., 84), (94., 2., 80),
    (96., 3., 79), (99., 3., 77), (102., 6., 75), (108., 4., 72),
    (112., 3., 70), (115., 3., 72), (118., 8., 67), (126., 2., 70),
];
fn note(at: f32, len: f32, key: u8, vel: f32) -> Note {
    Note { len, vel, ..Note::new(at, key) }
}
// Small differences that a hand would make, the same every time.
fn hand(i: usize) -> f32 {
    ((i as f32 * 12.9898).sin() * 43758.547).fract() * 0.05
}
fn fx(kind: Kind, set: Set) -> crate::host::Insert {
    let mut v = kind.values(&[]);
    for &(i, x) in set {
        v[i] = x;
    }
    let mut slot = kind.insert();
    slot.data = encode(&v);
    slot
}
// A ready setting of an effect, by the name it has in the menu.
fn ready(kind: Kind, name: &str, more: Set) -> crate::host::Insert {
    let all = crate::native::starts(kind).iter().find(|s| s.0 == name).unwrap();
    fx(kind, &[all.1, more].concat())
}
fn track(name: &str, color: usize, level: f32) -> Track {
    let mut t = Track::new(Sound::Keys, color);
    t.name = name.into();
    t.level = level;
    t.clips.clear();
    t.patterns.clear();
    t
}
fn sampled(name: &str, of: &str, color: usize, level: f32, set: Set) -> Track {
    let mut t = track(name, color, level);
    let mut v = vault::ready(SHELF.iter().position(|m| m.name == of).unwrap());
    set.iter().for_each(|&(i, x)| v[i] = x);
    let mut slot = Kind::Vault.insert();
    slot.data = encode(&v);
    t.instrument = Some(slot);
    t
}
fn synth(name: &str, of: &str, color: usize, level: f32, set: Set) -> Track {
    let mut t = track(name, color, level);
    let mut v = preset(PRESETS.iter().position(|p| p.name == of).unwrap());
    set.iter().for_each(|&(i, x)| v[i] = x);
    let mut slot = Kind::Flux.insert();
    slot.data = encode(&v);
    t.instrument = Some(slot);
    t
}
// Adds a pattern and places it at the given bars.
fn lay(t: &mut Track, notes: Vec<Note>, bars: usize, at: &[usize]) {
    t.size = t.size.max(bars as f32 * 16.);
    let pat = t.patterns.len();
    t.patterns.push(notes);
    for b in at {
        t.clips.push(Clip::new(*b as f32 * 16., bars as f32 * 16., pat));
    }
}
// Bars and settings, as an automation clip understands them.
fn curve(kind: Kind, id: usize, points: &[(f32, f32)]) -> (u32, String, Vec<[f32; 2]>) {
    let p = &kind.params()[id];
    (id as u32, p.name.into(), points.iter().map(|(b, v)| [b * 16., p.normal(*v)]).collect())
}

pub fn song() -> Project {
    let mut p = Project::blank();
    p.title = "Paper Lanterns".into();
    p.bpm = 120.;
    p.bars = BARS;
    p.swing = 0.1;

    let mut drums = track("Drums", 7, 0.8);
    drums.inserts = vec![
        fx(Kind::Eq, &[(0, 3.), (1, 28.), (3, 0.7), (9, 380.), (10, -2.)]),
        ready(Kind::Glue, "Drums", &[(0, -14.), (3, 1.)]),
    ];

    let mut kick = sampled("Kick", "Studio Kit", 7, 0.66, &[(vault::REVERB, 0.), (vault::HUMAN, 0.05)]);
    let four = |last: &[f32]| {
        let mut n: Vec<Note> = (0..16).map(|k| note(k as f32 * 4., 2., 36, if k % 4 == 0 { 1. } else { 0.94 })).collect();
        n.retain(|n| n.at < 60. || last.is_empty());
        n.extend(last.iter().map(|s| note(*s, 2., 36, 0.9)));
        n
    };
    lay(&mut kick, four(&[]), 4, &[8, 12, 16, 32, 36, 40, 56, 60, 64, 68]);
    lay(&mut kick, four(&[60., 63.]), 4, &[20, 24, 44, 72]);
    kick.inserts = vec![fx(Kind::Eq, &[(5, 58.), (6, 2.5), (7, 1.1), (9, 330.), (10, -3.5), (21, 3800.), (22, 2.)])];

    let mut clap = sampled("Clap and snare", "Tape Kit", 5, 0.85, &[(vault::REVERB, 0.12), (vault::CUTOFF, 14000.)]);
    let back = |ghosts: bool| {
        let mut n = vec![];
        for b in 0..4 {
            for s in [4., 12.] {
                n.push(note(b as f32 * 16. + s, 1., 39, 0.86));
                n.push(note(b as f32 * 16. + s, 1., 38, 0.62));
            }
            if ghosts {
                n.push(note(b as f32 * 16. + 7., 1., 40, 0.22));
                n.push(note(b as f32 * 16. + 14.5, 1., 40, if b % 2 == 1 { 0.34 } else { 0.18 }));
            }
        }
        n
    };
    lay(&mut clap, back(false), 4, &[16, 20]);
    lay(&mut clap, back(true), 4, &[32, 36, 40, 44, 56, 60, 64, 68, 72]);
    clap.inserts = vec![fx(Kind::Eq, &[(0, 3.), (1, 110.), (3, 0.7), (25, 7000.), (26, 4.)])];
    // The roll into the drop gets denser and louder.
    let mut roll = vec![];
    for (from, to, step) in [(0., 32., 4.), (32., 48., 2.), (48., 58., 1.)] {
        let mut s = from;
        while s < to {
            roll.push(note(s, 1., 40, 0.25 + 0.6 * s / 58.));
            s += step;
        }
    }
    lay(&mut clap, roll, 4, &[28, 52]);

    let mut hats = sampled("Hats", "Studio Kit", 4, 1.35, &[(vault::REVERB, 0.05), (vault::HUMAN, 0.5), (vault::TOUCH, 0.5)]);
    let tops = |full: bool| {
        let mut n = vec![];
        for k in 0..32usize {
            let (s, beat) = (k as f32 * 2., k % 2);
            if beat == 1 {
                n.push(note(s, 1.5, 46, 0.62 + hand(k)));
            } else if full {
                n.push(note(s, 1., 42, 0.4 + hand(k)));
            }
        }
        if full {
            for k in 0..64usize {
                let v = [0.42, 0.2, 0.32, 0.24][k % 4] + hand(k + 9);
                n.push(note(k as f32, 0.8, 58, v));
            }
            n.push(Note { repeat: 3, ..note(61., 1.5, 42, 0.36) });
        }
        n
    };
    lay(&mut hats, tops(false), 4, &[12, 16]);
    lay(&mut hats, tops(true), 4, &[20, 24, 32, 36, 40, 44, 56, 60, 64, 68]);
    hats.inserts = vec![fx(Kind::Eq, &[(0, 3.), (1, 420.), (3, 0.7), (25, 11000.), (26, -1.5)])];
    hats.pan = 0.12;

    let mut perc = sampled("Percussion", "Studio Kit", 1, 1.15, &[(vault::REVERB, 0.22), (vault::SPACE, 1.), (vault::HUMAN, 0.4)]);
    let mut shuffle = vec![];
    for b in 0..4usize {
        for (k, s) in [3., 6., 11., 14.].into_iter().enumerate() {
            shuffle.push(note(b as f32 * 16. + s, 1., 37, [0.5, 0.34, 0.56, 0.3][k] + hand(b * 4 + k)));
        }
    }
    lay(&mut perc, shuffle, 4, &[20, 24, 32, 36, 40, 44, 56, 60, 64, 68, 72]);
    let mut fills = sampled("Crash and fills", "Studio Kit", 1, 1.15, &[(vault::REVERB, 0.22), (vault::SPACE, 1.), (vault::HUMAN, 0.4)]);
    lay(&mut fills, vec![note(0., 8., 49, 0.8)], 2, &[16, 32, 40, 56, 64, 72]);
    let fill = [(8., 48, 0.6), (9.5, 48, 0.5), (11., 45, 0.68), (12., 45, 0.55), (13., 41, 0.75), (14.5, 41, 0.85)];
    lay(&mut fills, fill.iter().map(|f| note(f.0, 1.5, f.1, f.2)).collect(), 1, &[15, 39, 63, 71]);
    perc.pan = -0.18;

    let mut bass = synth("Bass", "Rubber Bass", 0, 1.7, &[(6, 0.55), (9, 300.), (14, 0.9), (15, 0.5), (23, 0.18)]);
    let line = |busy: bool| {
        let mut n = vec![];
        for (b, (root, _)) in MAIN.iter().enumerate() {
            let calm: &[(f32, f32, u8, f32)] = &[(2., 2., 0, 0.85), (6., 1.6, 0, 0.8), (10., 2., 0, 0.85), (14., 1.6, 0, 0.75)];
            let run: &[(f32, f32, u8, f32)] =
                &[(0., 1.4, 0, 0.8), (3., 1.6, 0, 0.9), (6., 1.6, 0, 0.8), (9., 0.8, 12, 0.7), (10., 1.8, 0, 0.9), (13., 0.8, 7, 0.65), (14., 1.6, 12, 0.72)];
            for &(s, l, up, v) in if busy { run } else { calm } {
                n.push(note(b as f32 * 16. + s, l, root + up, v));
            }
        }
        n
    };
    lay(&mut bass, line(false), 4, &[8, 12, 16, 20, 24]);
    lay(&mut bass, line(true), 4, &[32, 36, 40, 44, 56, 60, 64, 68]);
    lay(&mut bass, MAIN.iter().enumerate().map(|(b, c)| note(b as f32 * 16., 15., c.0, 0.7)).collect(), 4, &[72]);
    bass.inserts = vec![
        fx(Kind::Eq, &[(0, 3.), (1, 30.), (3, 0.7), (9, 260.), (10, -1.5), (13, 900.), (14, 1.5)]),
        fx(Kind::Compressor, &[(0, -20.), (1, 2.5), (2, 0.5), (3, 80.), (4, 6.), (6, 1.)]),
    ];

    let mut keys = sampled("Tine chords", "Tine Piano", 2, 1.2, &[(vault::REVERB, 0.16), (vault::CHORUS, 0.45), (vault::HUMAN, 0.3)]);
    let stabs = |chords: &[(u8, [u8; 4]); 4], long: bool| {
        let mut n = vec![];
        for (b, (_, c)) in chords.iter().enumerate() {
            let hits: &[(f32, f32, f32)] = if long { &[(0., 14., 0.5)] } else { &[(0., 3.5, 0.6), (3., 2., 0.42), (6., 3.5, 0.55), (11., 4., 0.5)] };
            for (h, &(s, l, v)) in hits.iter().enumerate() {
                for (k, key) in c.iter().enumerate() {
                    n.push(note(b as f32 * 16. + s + k as f32 * 0.04, l, *key, v + hand(b * 16 + h * 4 + k)));
                }
            }
        }
        n
    };
    lay(&mut keys, stabs(&MAIN, false), 4, &[8, 12, 16, 20, 24, 32, 36, 40, 44, 56, 60, 64, 68]);
    lay(&mut keys, stabs(&MAIN, true), 4, &[28, 72, 76]);
    keys.inserts = vec![
        fx(Kind::Eq, &[(0, 3.), (1, 150.), (3, 0.7), (9, 420.), (10, -2.), (17, 2400.), (18, 1.5)]),
        fx(Kind::Limiter, &[(1, 0.), (2, 160.), (3, 1.), (4, -34.), (5, 5.)]),
    ];

    let mut piano = sampled("Felt piano", "Felt Piano", 1, 0.62, &[(vault::REVERB, 0.26), (vault::SPACE, 2.), (vault::HUMAN, 0.35)]);
    let ballad = |chords: &[(u8, [u8; 4]); 4], tune: &[(f32, f32, u8)], from: f32| {
        let mut n = vec![];
        for (b, (root, c)) in chords.iter().enumerate() {
            let at = b as f32 * 16.;
            n.push(note(at, 15., root + 12, 0.55));
            for (k, s) in [2., 4., 6., 10.].into_iter().enumerate() {
                n.push(note(at + s, 15. - s, c[k], 0.36 + hand(b * 7 + k)));
            }
        }
        for (k, &(s, l, key)) in tune.iter().filter(|t| (from..from + 64.).contains(&t.0)).enumerate() {
            n.push(note(s - from, l + 1., key, 0.62 + hand(k)));
        }
        n
    };
    lay(&mut piano, ballad(&MAIN, &HOOK, 0.), 4, &[0]);
    lay(&mut piano, ballad(&MAIN, &HOOK, 64.), 4, &[4]);
    let rise = [
        (0., 6., 77), (6., 2., 75), (8., 8., 72), (16., 6., 75), (22., 2., 77), (24., 8., 79),
        (32., 6., 80), (38., 2., 79), (40., 8., 77), (48., 6., 77), (54., 2., 80), (56., 8., 82),
    ];
    lay(&mut piano, ballad(&LIFT, &rise, 0.), 4, &[48]);
    lay(&mut piano, ballad(&MAIN, &[(0., 6., 72), (6., 8., 79), (16., 14., 77), (32., 14., 75), (48., 15., 70)], 0.), 4, &[76]);
    piano.inserts = vec![fx(Kind::Eq, &[(0, 3.), (1, 70.), (3, 0.7), (9, 300.), (10, -1.5), (17, 3000.), (18, 1.5)])];

    let mut guitar = sampled("Nylon guitar", "Nylon Guitar", 0, 0.5, &[(vault::REVERB, 0.18), (vault::HUMAN, 0.5)]);
    let mut picks = vec![];
    for (b, (_, c)) in MAIN.iter().enumerate() {
        for (k, (s, i, up)) in [(0., 0, 0), (2., 2, 0), (3., 3, 0), (6., 1, 12), (8., 2, 0), (10., 3, 0), (11., 1, 12), (14., 2, 0)].into_iter().enumerate() {
            picks.push(note(b as f32 * 16. + s, 4., c[i] + up, 0.55 + hand(b * 8 + k) * 2.));
        }
    }
    lay(&mut guitar, picks, 4, &[8, 12, 16, 20, 40, 44, 72]);
    guitar.pan = -0.35;
    guitar.inserts = vec![
        fx(Kind::Eq, &[(0, 3.), (1, 170.), (3, 0.7), (17, 3400.), (18, 2.)]),
        ready(Kind::Opto, "Soft vocal", &[]),
    ];

    let mut arp = synth("Glass arp", "Bright Pluck", 4, 0.95, &[(9, 420.), (21, 0.), (22, 0.12), (16, 0.2)]);
    let mut run = vec![];
    for (b, (_, c)) in MAIN.iter().enumerate() {
        for k in 0..16usize {
            let i = [0, 2, 1, 3, 2, 0, 3, 1][k % 8];
            let up = if k % 8 >= 5 { 24 } else { 12 };
            let v = [0.8, 0.5, 0.62, 0.48][k % 4] + hand(b * 16 + k);
            run.push(note((b * 16 + k) as f32, 0.8, c[i] + up, v));
        }
    }
    lay(&mut arp, run, 4, &[16, 20, 24, 28, 32, 36, 40, 44, 56, 60, 64, 68]);
    arp.pan = 0.25;
    arp.inserts = vec![
        fx(Kind::Eq, &[(0, 3.), (1, 320.), (3, 0.7), (17, 3200.), (18, -1.)]),
        ready(Kind::Delay, "Vocal eighths", &[(6, 0.34), (1, 0.42)]),
        fx(Kind::Limiter, &[(1, 0.), (2, 140.), (3, 1.), (4, -34.), (5, 7.)]),
    ];
    // The filter opens over sixteen bars and falls back after the drop.
    if let Some(s) = &mut arp.instrument {
        s.curves.push(curve(Kind::Flux, 9, &[(16., 260.), (24., 700.), (31.5, 3200.), (32., 1100.), (48., 1700.), (56., 1100.), (72., 2600.)]));
    }

    let mut strings = sampled("Strings", "String Ensemble", 3, 0.5, &[(vault::ATTACK, 0.35), (vault::RELEASE, 1.2)]);
    let long = |chords: &[(u8, [u8; 4]); 4], low: bool| {
        let mut n = vec![];
        for (b, (root, c)) in chords.iter().enumerate() {
            let at = b as f32 * 16.;
            if low {
                n.push(note(at, 16., root + 12, 0.6));
            }
            n.extend([c[0] + 12, c[2] + 12, c[3] + 12].iter().map(|k| note(at, 16., *k, 0.62)));
        }
        n
    };
    lay(&mut strings, long(&MAIN, false), 4, &[24, 28, 40, 44, 56, 60, 64, 68, 72]);
    lay(&mut strings, long(&LIFT, true), 4, &[48, 52]);
    strings.auto = [(0., 1.), (24., 0.25), (31.5, 1.), (40., 0.7), (48., 0.55), (55.5, 1.), (56., 0.72), (72., 0.8), (76., 0.)]
        .map(|(b, v): (f32, f32)| [b * 16., v]).to_vec();
    strings.inserts = vec![
        fx(Kind::Eq, &[(0, 3.), (1, 190.), (3, 0.7), (13, 1200.), (14, -1.5), (26, 2.)]),
        fx(Kind::Limiter, &[(1, 0.), (2, 180.), (3, 1.), (4, -34.), (5, 5.)]),
    ];

    let mut choir = sampled("Choir", "Choir Ooh", 5, 0.4, &[(vault::ATTACK, 0.6), (vault::RELEASE, 1.8)]);
    lay(&mut choir, long(&MAIN, false), 4, &[4, 28, 64, 68, 76]);
    lay(&mut choir, long(&LIFT, false), 4, &[48, 52]);
    choir.inserts = vec![
        fx(Kind::Eq, &[(0, 3.), (1, 240.), (3, 0.7), (9, 500.), (10, -2.)]),
        fx(Kind::Width, &[]),
    ];

    let mut lead = synth("Lead", "Neon Lead", 6, 0.62, &[(9, 3400.), (13, 0.012), (21, 0.), (22, 0.), (17, 0.18)]);
    let sung = |up: u8, v: f32| HOOK.iter().enumerate().map(|(k, n)| note(n.0, n.1 * 0.94, n.2 + up, v + hand(k))).collect::<Vec<_>>();
    lay(&mut lead, sung(0, 0.8), 8, &[32, 40, 56, 64]);
    lead.inserts = vec![
        fx(Kind::Eq, &[(0, 3.), (1, 240.), (3, 0.7), (13, 800.), (14, -1.5), (17, 2800.), (18, 1.5)]),
        ready(Kind::Compressor, "Voice", &[(0, -20.), (5, 2.)]),
        ready(Kind::Delay, "Tape dub", &[(6, 0.22), (1, 0.4), (15, 0.5)]),
    ];

    let mut bells = sampled("Bells", "Glockenspiel", 6, 0.6, &[(vault::REVERB, 0.4)]);
    lay(&mut bells, sung(12, 0.5), 8, &[40, 64]);
    lay(&mut bells, HOOK[..5].iter().map(|n| note(n.0, n.1, n.2 + 12, 0.42)).collect(), 2, &[20, 24, 72, 76]);
    bells.pan = 0.3;

    let mut air = synth("Riser", "Wind Riser", 3, 0.22, &[(13, 6.)]);
    lay(&mut air, vec![note(0., 62., 65, 0.8)], 4, &[28, 52]);
    air.inserts = vec![fx(Kind::Eq, &[(0, 3.), (1, 300.), (3, 0.7)])];

    let mut space = track("Shared hall", 3, 0.55);
    space.inserts = vec![
        ready(Kind::Reverb, "Concert hall", &[(6, 1.), (4, 280.), (16, 0.35)]),
        fx(Kind::Limiter, &[(1, 0.), (2, 200.), (3, 1.), (4, -34.), (5, 6.)]),
    ];

    // Folders and returns hold no notes, but every track owns at least one pattern.
    for t in [&mut drums, &mut space] {
        t.patterns.push(vec![]);
    }
    p.tracks = vec![
        drums, kick, clap, hats, perc, fills, bass, keys, piano, guitar, arp, strings, choir, lead, bells, air, space,
    ];
    let at = |name: &str| p.tracks.iter().position(|t| t.name == name).unwrap();
    let (hall, kick) = (at("Shared hall"), at("Kick"));
    let sends = [("Clap and snare", 0.12), ("Lead", 0.3), ("Felt piano", 0.16), ("Nylon guitar", 0.14), ("Bells", 0.25), ("Glass arp", 0.12)]
        .map(|(n, g)| (at(n), g));
    let ducked = ["Bass", "Tine chords", "Glass arp", "Strings", "Shared hall"].map(at);
    for i in 1..6 {
        p.tracks[i].routing.parent = Some(0);
    }
    for (i, g) in sends {
        p.tracks[i].routing.sends.push((hall, g, false));
    }
    for i in ducked {
        p.tracks[kick].routing.sends.push((i, 1., true));
    }
    p.bus.inserts = vec![
        fx(Kind::Eq, &[(0, 3.), (1, 24.), (3, 0.7), (9, 300.), (10, -1.), (25, 8000.), (26, 3.)]),
        ready(Kind::Glue, "Mix", &[]),
        ready(Kind::Tape, "Mix", &[(2, 0.), (3, 0.)]),
        fx(Kind::Limiter, &[(0, 3.), (1, -1.), (2, 120.)]),
    ];
    p
}

#[cfg(test)]
mod checks {
    use super::*;
    use crate::engine::Engine;
    const HZ: u32 = 32000;
    fn hear(p: &Project, from: usize, to: usize) -> Vec<Frame> {
        let mut e = Engine::new(&p.offline(HZ).unwrap(), HZ);
        let bar = HZ as u64 * 240 / p.bpm as u64;
        (from as u64 * bar..to as u64 * bar).map(|i| e.frame(i, false)).collect()
    }
    fn db(v: f32) -> f32 {
        20. * v.max(1e-9).log10()
    }
    fn rms(x: &[Frame]) -> f32 {
        (x.iter().flatten().map(|v| v * v).sum::<f32>() / x.len() as f32 / 2.).sqrt()
    }
    #[test]
    fn the_demo_holds_together() {
        let p = song();
        p.validate().unwrap();
        assert!(p.order().is_some());
        let key = [5, 7, 8, 10, 0, 1, 3];
        for t in p.tracks.iter().filter(|t| t.instrument.is_some()) {
            let drums = t.name != "Bass" && t.routing.parent.is_some();
            for n in t.patterns.iter().flatten() {
                assert!(drums || key.contains(&(n.key % 12)), "{} plays {}", t.name, n.key);
            }
            assert!(t.clips.iter().all(|c| c.at + c.len <= BARS as f32 * 16.), "{}", t.name);
        }
        let file = std::env::temp_dir().join(format!("rustle-demo-{}.rustle", std::process::id()));
        p.save(&file).unwrap();
        let q = Project::load(&file).unwrap();
        std::fs::remove_file(file).unwrap();
        assert_eq!(q.tracks.len(), p.tracks.len());
        assert_eq!(q.tracks[10].instrument.as_ref().unwrap().curves.len(), 1);
    }
    #[test]
    fn the_demo_is_mixed() {
        // Two pieces at a time keep this short.
        let p = song();
        let parts = [("intro", 4, 8), ("verse", 16, 20), ("drop", 40, 44), ("break", 48, 52)];
        let loud: Vec<_> = std::thread::scope(|s| {
            let jobs: Vec<_> = parts.iter().map(|(_, a, b)| s.spawn(|| hear(&p, *a, *b))).collect();
            jobs.into_iter().map(|j| j.join().unwrap()).collect()
        });
        for ((name, ..), x) in parts.iter().zip(&loud) {
            let top = x.iter().flatten().fold(0f32, |m, v| m.max(v.abs()));
            println!("{name}: {:.1} dB, peak {:.1}", db(rms(x)), db(top));
            assert!(top <= 0.9 && rms(x) > 0.02, "{name}");
        }
        assert!(db(rms(&loud[2])) > db(rms(&loud[0])) + 3.);
        if let Some(dir) = std::env::var_os("RUSTLE_DEMO") {
            let dir = std::path::Path::new(&dir);
            let write = |name: &str, x: &[Frame]| {
                let spec = hound::WavSpec { channels: 2, sample_rate: HZ, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
                let mut w = hound::WavWriter::create(dir.join(format!("{name}.wav")), spec).unwrap();
                x.iter().flatten().for_each(|v| w.write_sample(*v).unwrap());
                w.finalize().unwrap();
            };
            for ((name, ..), x) in parts.iter().zip(&loud) {
                write(&format!("part {name}"), x);
            }
            std::thread::scope(|s| {
                for (i, t) in p.tracks.iter().enumerate().filter(|t| t.1.instrument.is_some()) {
                    let (p, write) = (&p, &write);
                    s.spawn(move || {
                        let mut q = p.clone();
                        q.bus.bypass = true;
                        q.tracks[i].solo = true;
                        let from = t.clips.iter().map(|c| (c.at / 16.) as usize).filter(|b| *b >= 28).min().unwrap_or(0);
                        write(&format!("solo {}", t.name), &hear(&q, from, from + 4));
                    });
                }
            });
        }
    }
}
