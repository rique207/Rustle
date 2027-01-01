use super::*;

const NOTES: [Part; 4] = [Part::Melody, Part::Chords, Part::Bass, Part::Arp];
fn setup(part: Part, style: &str, seed: u32) -> Setup {
    let style = LOOKS.iter().position(|l| l.name == style).unwrap();
    Setup { part, style, seed, ..Default::default() }
}
fn alone(set: &Setup) -> Vec<Note> {
    generate(set, &Around::default())
}
fn bits(notes: &[Note]) -> Vec<[u32; 5]> {
    notes
        .iter()
        .map(|n| [n.at.to_bits(), n.len.to_bits(), n.key as u32, n.vel.to_bits(), n.repeat as u32])
        .collect()
}
// Every part in every style, with the keys, scales and lengths spread over the seeds.
fn many(parts: &[Part], seeds: u32, mut f: impl FnMut(Setup)) {
    for &part in parts {
        for style in 0..LOOKS.len() {
            for seed in 1..=seeds {
                let i = seed as usize;
                f(Setup {
                    part,
                    style,
                    seed,
                    key: ((i * 5 + style) % 12) as u8,
                    scale: (i + style) % SCALES.len(),
                    bars: [1, 2, 4, 8][i % 4],
                    density: (i % 5) as f32 / 4.,
                    variation: (i % 7) as f32 / 6.,
                    octave: [0, 0, 1, -1][i / 4 % 4],
                    swing: (i % 3) as f32 / 2.,
                    human: (i % 4) as f32 / 3.,
                    ..Default::default()
                });
            }
        }
    }
}
fn picture(notes: &[Note], bars: usize) -> String {
    let mut keys: Vec<u8> = notes.iter().map(|n| n.key).collect();
    keys.sort();
    keys.dedup();
    let mut out = String::new();
    for &k in keys.iter().rev() {
        let mut row = vec!['.'; bars * 16];
        for n in notes.iter().filter(|n| n.key == k) {
            let a = n.at as usize;
            for c in row.iter_mut().take((n.at + n.len).ceil() as usize).skip(a + 1) {
                if *c == '.' {
                    *c = '-';
                }
            }
            row[a] = if n.repeat > 1 {
                (b'0' + n.repeat) as char
            } else if n.vel > 0.7 {
                'O'
            } else if n.vel > 0.45 {
                'o'
            } else {
                ','
            };
        }
        let row: Vec<String> = row.chunks(16).map(|c| c.iter().collect()).collect();
        out += &format!("{:>4} {}\n", crate::roll::key_name(k as i32), row.join("|"));
    }
    out
}
#[test]
#[ignore = "Prints ideas to be judged by eye"]
fn examples() {
    let pick = std::env::var("PART").unwrap_or_default();
    for (part, name) in PARTS.into_iter().filter(|p| pick.is_empty() || p.1 == pick) {
        for l in &LOOKS {
            for seed in 1..=3 {
                let set = Setup { swing: 0., human: 0., ..setup(part, l.name, seed) };
                let chords: Vec<String> =
                    set.progression().iter().map(|c| format!("{}x{}", chord_name(c), c.len / 16.)).collect();
                println!("{name} {} {seed}   {}", l.name, chords.join(" "));
                println!("{}", picture(&alone(&set), set.bars));
            }
        }
    }
}
#[test]
fn notes_stay_in_scale_range_and_length() {
    let all = PARTS.map(|p| p.0);
    many(&all, 64, |set| {
        let notes = alone(&set);
        let (lo, hi) = set.range();
        let end = set.bars as f32 * 16.;
        assert!(!notes.is_empty(), "{set:?}");
        for n in &notes {
            assert!((lo..=hi).contains(&n.key), "{} {set:?}", n.key);
            assert!(n.at >= 0. && n.len > 0. && n.at + n.len <= end + 0.001, "{n:?} {set:?}");
            assert!(n.vel > 0. && n.vel <= 1. && n.repeat > 0, "{n:?}");
            // Pentatonic scales take their chords from the full scale.
            let full = Setup { scale: set.scale % PENTA, ..set.clone() };
            let fits = set.fits(n.key) || set.scale >= PENTA && set.part != Part::Melody && full.fits(n.key);
            assert!(set.part == Part::Drums || fits, "{} {set:?}", n.key);
        }
        for (i, a) in notes.iter().enumerate() {
            for b in notes[i + 1..].iter().filter(|b| b.key == a.key) {
                assert!(a.at + a.len <= b.at + 0.001, "{a:?} {b:?} {set:?}");
            }
        }
        // The same settings give the same notes, down to the last bit.
        assert_eq!(bits(&notes), bits(&alone(&set)));
    });
}
#[test]
fn strong_beats_land_on_the_chord() {
    for part in [Part::Melody, Part::Bass, Part::Arp] {
        for style in 0..LOOKS.len() {
            let (mut good, mut all) = (0, 0);
            many(&[part], 48, |set| {
                if set.style != style {
                    return;
                }
                let chords = set.progression();
                for n in alone(&set).iter().filter(|n| n.at as usize % 4 == 0) {
                    all += 1;
                    good += has(&chord_at(&chords, n.at as usize).tones, n.key) as usize;
                }
            });
            assert!(good * 100 >= all * 85, "{part:?} {} {good}/{all}", LOOKS[style].name);
        }
    }
}
#[test]
fn a_bass_leaves_with_its_chord() {
    many(&[Part::Bass], 200, |set| {
        // Trap and Drill slide from one root into the next on purpose.
        if set.look().locked {
            return;
        }
        let set = Setup { human: 0., swing: 0., ..set };
        let chords = set.progression();
        for n in alone(&set) {
            let c = chord_at(&chords, n.at as usize);
            let end = (c.at + c.len) as f32;
            assert!(n.at + n.len <= end + 0.01 || has(&chord_at(&chords, end as usize % set.steps()).tones, n.key), "{n:?} {set:?}");
        }
    });
}
#[test]
fn tunes_have_phrases() {
    let (mut leaps, mut moves, mut answered, mut big) = (0, 0, 0, 0);
    let mut ends = 0;
    for style in 0..LOOKS.len() {
        for seed in 1..=40 {
            let set = Setup { style, seed, human: 0., ..Default::default() };
            let notes = alone(&set);
            let bar = |b: usize| -> Vec<(usize, u8)> {
                let inside = notes.iter().filter(|n| n.at as usize / 16 == b);
                inside.map(|n| (n.at as usize % 16, n.key)).collect()
            };
            // The form says which bars belong together. Those share their opening.
            let form = form(&set);
            let mut pairs = 0;
            for a in 0..4 {
                for b in a + 1..4 {
                    if form[a].to_ascii_uppercase() != form[b].to_ascii_uppercase() || b == 3 {
                        continue;
                    }
                    let (x, y) = (bar(a), bar(b));
                    assert_eq!(x.len(), y.len(), "{set:?}");
                    assert!(x.iter().zip(&y).all(|(p, q)| p.0 == q.0), "{set:?}");
                    let near = x.iter().zip(&y).filter(|(p, q)| p.1.abs_diff(q.1) <= 4).count();
                    assert!(near * 2 >= x.len(), "{x:?} {y:?} {set:?}");
                    pairs += 1;
                }
            }
            let twin = form.iter().enumerate().any(|(i, c)| form[..i].iter().any(|d| d.eq_ignore_ascii_case(c)));
            assert!(pairs > 0 || twin);
            let steps: Vec<i32> = notes.windows(2).map(|w| w[1].key as i32 - w[0].key as i32).collect();
            for (i, d) in steps.iter().enumerate() {
                moves += 1;
                assert!(d.abs() <= 16, "{d} {set:?}");
                if d.abs() >= 7 {
                    leaps += 1;
                    if let Some(next) = steps.get(i + 1) {
                        big += 1;
                        answered += (next * d <= 0) as usize;
                    }
                }
            }
            let last = notes.last().unwrap();
            let c = set.progression();
            assert!(has(&chord_at(&c, last.at as usize).tones, last.key), "{set:?}");
            ends += (last.at + last.len <= 63.) as usize;
            // Neither one note over and over nor a run without rest.
            let mut keys: Vec<u8> = notes.iter().map(|n| n.key).collect();
            keys.sort();
            keys.dedup();
            assert!(keys.len() >= 3 || keys.len() == 2 && notes.len() <= 12, "{set:?}");
        }
    }
    println!("leaps {leaps}/{moves}, answered {answered}/{big}, rests at the end {ends}/400");
    assert!(leaps * 100 < moves * 22);
    assert!(answered * 100 >= big * 65);
}
#[test]
fn seeds_differ() {
    for (part, name) in PARTS {
        for (style, look) in LOOKS.iter().enumerate() {
            let mut seen = std::collections::HashSet::new();
            let mut plain = std::collections::HashSet::new();
            for seed in 1..=40 {
                let set = Setup { part, style, seed, ..Default::default() };
                seen.insert(bits(&alone(&set)));
                let quiet = Setup { human: 0., ..set };
                plain.insert(alone(&quiet).iter().map(|n| (n.at as usize, n.key)).collect::<Vec<_>>());
            }
            println!("{name} {}: {} of 40", look.name, plain.len());
            assert!(seen.len() >= 38 && plain.len() >= 20, "{name} {}", look.name);
        }
    }
}
// Ideas come out of numbers, not out of a list: two people do not get the same one.
#[test]
fn ideas_do_not_repeat() {
    for (part, name) in PARTS {
        let (mut worst, mut rhythms) = ((usize::MAX, ""), (usize::MAX, ""));
        for (style, look) in LOOKS.iter().enumerate() {
            let mut seen = std::collections::HashSet::new();
            let mut beats = std::collections::HashSet::new();
            for k in 0..1500u32 {
                let set = Setup { part, style, seed: k.wrapping_mul(2_654_435_761) | 1, human: 0., ..Default::default() };
                let notes = alone(&set);
                seen.insert(notes.iter().map(|n| (n.at as usize, n.key, n.repeat)).collect::<Vec<_>>());
                beats.insert(notes.iter().map(|n| n.at as usize).collect::<Vec<_>>());
            }
            worst = worst.min((seen.len(), look.name));
            rhythms = rhythms.min((beats.len(), look.name));
        }
        println!("{name}: fewest different ideas in 1500 {worst:?}, rhythms {rhythms:?}");
        if part == Part::Melody {
            assert!(worst.0 >= 1495, "{worst:?}");
        }
        assert!(worst.0 >= 400, "{name} {worst:?}");
    }
    let drawn: std::collections::HashSet<u32> = (0..1000).map(|_| fresh()).collect();
    assert!(drawn.len() >= 999);
}
#[test]
fn every_style_is_in_the_menu_once() {
    let menu: Vec<&str> = GROUPS.iter().flat_map(|g| g.1).copied().collect();
    assert_eq!(menu.len(), LOOKS.len());
    for l in &LOOKS {
        assert_eq!(menu.iter().filter(|n| **n == l.name).count(), 1, "{}", l.name);
    }
    // Every drum kit has a style of its own to play in.
    for m in crate::native::shelf::SHELF.iter().filter(|m| m.group == "Drums") {
        assert!(LOOKS.iter().any(|l| l.kit == m.name), "{}", m.name);
    }
}
#[test]
fn density_only_adds() {
    many(&PARTS.map(|p| p.0), 24, |set| {
        let mut last = 0;
        let mut counts = vec![];
        for k in 0..=10 {
            let n = alone(&Setup { density: k as f32 / 10., ..set.clone() }).len();
            assert!(n >= last, "{counts:?} {n} {set:?}");
            counts.push(n);
            last = n;
        }
        // A beat that is full already has no place for more.
        let full = set.part == Part::Drums && counts[0] >= 20 * set.bars;
        assert!(set.bars == 1 || full || counts[10] > counts[0], "{counts:?} {set:?}");
    });
}
#[test]
fn locks_keep_their_half() {
    for (style, look) in LOOKS.iter().enumerate() {
        for part in NOTES {
            let mut moved = [0; 2];
            for seed in 1..=12 {
                let a = Setup { part, style, seed, ..Default::default() };
                let beat = Setup { seed: seed + 50, rhythm: Some(seed), ..a.clone() };
                let (x, y) = (alone(&a), alone(&beat));
                let onsets = |v: &[Note]| {
                    let mut o: Vec<usize> = v.iter().map(|n| n.at as usize).collect();
                    o.dedup();
                    o
                };
                assert_eq!(onsets(&x), onsets(&y), "{part:?} {}", look.name);
                moved[0] += (x.iter().map(|n| n.key).ne(y.iter().map(|n| n.key))) as usize;
                let tune = Setup { seed: seed + 50, notes: Some(seed), ..a.clone() };
                assert_eq!(tune.progression(), a.progression());
                moved[1] += (onsets(&alone(&tune)) != onsets(&x)) as usize;
            }
            assert!(moved[0] >= 6 && moved[1] >= 4, "{part:?} {} {moved:?}", look.name);
        }
        let a = Setup { part: Part::Drums, style, ..Default::default() };
        let b = Setup { seed: 60, rhythm: Some(1), ..a.clone() };
        let kick = |s: &Setup| -> Vec<usize> {
            alone(s).iter().filter(|n| n.key == look.kick && n.at < 48.).map(|n| n.at as usize).collect()
        };
        assert_eq!(kick(&a), kick(&b));
    }
}
#[test]
fn beats_sound_like_their_style() {
    for (style, look) in LOOKS.iter().enumerate() {
        for seed in 1..=60 {
            for density in [0., 0.5, 1.] {
                let set = Setup { part: Part::Drums, style, seed, density, ..Default::default() };
                let notes = alone(&set);
                let hit = |keys: &[u8], at: usize| {
                    let mut list = notes.iter().filter(|n| keys.contains(&n.key) && n.vel > 0.45);
                    list.any(|n| n.at as usize == at)
                };
                let back = |at: usize| hit(&[37, 38, 39, 40], at);
                assert!(notes.iter().all(|n| crate::native::shelf::PADS.iter().any(|p| p.0 == n.key)));
                let down = look.name == "Reggae" && hit(&[look.kick], 8);
                assert!(down || hit(&[look.kick], 0), "{set:?}");
                let hats = notes.iter().filter(|n| matches!(n.key, 42 | 46 | 51 | 58)).count();
                assert!(hats >= 12, "{set:?}");
                // The last bar may end in a fill.
                for b in 0..3 {
                    let at = b * 16;
                    let ok = match look.name {
                        "Trap" => back(at + 8),
                        "Drill" => back(at + if b % 2 == 0 { 8 } else { 12 }),
                        "Funk" => [3, 6, 12].iter().all(|s| back(at + s)),
                        "Reggaeton" => [3, 6, 11, 14].iter().all(|s| back(at + s)),
                        "Techno" => back(at + 12),
                        _ if style < 10 => back(at + 4) && back(at + 12),
                        _ => true,
                    };
                    assert!(ok, "{set:?}");
                    if matches!(look.name, "House" | "Techno" | "Reggaeton") {
                        assert!([0, 4, 8, 12].iter().all(|s| hit(&[look.kick], at + s)), "{set:?}");
                    }
                }
            }
        }
        let count = |bars: usize| {
            let set = Setup { part: Part::Drums, style, bars, ..Default::default() };
            alone(&set).iter().map(|n| n.repeat as usize).sum::<usize>()
        };
        assert!(count(8) > count(1) * 5);
    }
}
fn block(roots: &[(f32, f32, &[u8])]) -> Track {
    let mut t = Track::new(Sound::Keys, 0);
    t.size = 64.;
    t.clips = vec![Clip::new(0., 64., 0)];
    for (at, len, keys) in roots {
        for k in *keys {
            let mut n = Note::new(*at, *k);
            n.len = *len;
            t.patterns[0].push(n);
        }
    }
    t
}
#[test]
fn existing_chords_are_found_and_followed() {
    let mut p = Project::blank();
    // Dm7, G7, Cmaj7 for one and a half bars, and an A minor push at the end.
    p.tracks.push(block(&[
        (0., 16., &[50, 57, 60, 65]),
        (16., 16., &[43, 59, 62, 65]),
        (32., 24., &[48, 59, 64, 67]),
        (56., 8., &[45, 60, 64, 69]),
    ]));
    let mut tune = Track::new(Sound::Pluck, 1);
    tune.patterns[0] = vec![Note::new(2., 77), Note::new(6., 74)];
    p.tracks.push(tune);
    let mut kick = Track::new(Sound::Kick, 2);
    kick.patterns[0] = [0., 6., 10.].map(|a| Note::new(a, 60)).to_vec();
    kick.clips = (0..4).map(|b| Clip::new(b as f32 * 16., 16., 0)).collect();
    p.tracks.push(kick);
    let found = around(&p, View::Song(0.), 64, None);
    let names: Vec<_> = found.chords.iter().map(|c| (chord_name(c), c.at)).collect();
    let (key, scale) = find_key(&p).unwrap();
    println!("{names:?} {key} {scale}");
    assert_eq!(found.chords.iter().map(|c| c.tones[0]).collect::<Vec<_>>(), [2, 7, 0, 9]);
    assert_eq!(found.chords.iter().map(|c| c.at).collect::<Vec<_>>(), [0., 16., 32., 56.]);
    assert_eq!(found.kicks[..4], [0, 6, 10, 16]);
    // C major and its relatives share these notes. The melody works in any of them.
    let set = Setup { key, scale, ..Default::default() };
    assert!([0u8, 2, 4, 5, 7, 9, 11].iter().all(|k| set.fits(*k)), "{key} {scale}");
    // The second bar on its own starts with its own chord.
    assert_eq!(around(&p, View::Song(16.), 16, None).chords[0].tones[0], 7);
    // The channel that gets the idea does not count.
    assert!(around(&p, View::Song(0.), 64, Some(0)).chords.is_empty());
    let (mut good, mut all) = (0, 0);
    for style in 0..LOOKS.len() {
        for seed in 1..30 {
            for part in [Part::Melody, Part::Bass, Part::Chords, Part::Arp] {
                let set = Setup { part, style, seed, key, scale, ..Default::default() };
                let notes = generate(&set, &found);
                for n in notes.iter().filter(|n| n.at as usize % 4 == 0) {
                    all += 1;
                    let c = chord_at(&found.chords, n.at as usize);
                    let seventh = part == Part::Chords && set.fits(n.key);
                    good += (has(&c.tones, n.key) || seventh) as usize;
                }
                if part == Part::Bass && LOOKS[style].locked {
                    // With the kick, except where a chord starts without one.
                    let steps = notes.iter().map(|n| n.at as usize);
                    assert!(steps.clone().filter(|s| found.kicks.contains(s) || *s == 56).count() * 10 >= steps.count() * 7);
                }
            }
        }
    }
    println!("{good}/{all}");
    assert!(good * 100 >= all * 85);
}
#[test]
fn a_bass_line_gives_the_chords() {
    let mut p = Project::blank();
    p.tracks.push(block(&[(0., 14., &[33]), (16., 14., &[41]), (32., 14., &[36]), (48., 14., &[43])]));
    let found = around(&p, View::Song(0.), 64, None);
    let set = Setup { key: 9, scale: 1, ..Default::default() };
    let names: Vec<_> = set.harmony(&found).iter().map(chord_name).collect();
    assert_eq!(names, ["Am", "F", "C", "G"]);
    // A tune without chords below says nothing certain.
    p.tracks[0] = block(&[(0., 2., &[76]), (4., 2., &[72]), (20., 2., &[77]), (40., 1., &[79])]);
    assert!(around(&p, View::Song(0.), 64, None).chords.is_empty());
}
#[test]
fn keys_are_found_in_ideas() {
    let mut good = 0;
    for seed in 1..=60 {
        let mut p = Project::blank();
        let set = Setup { seed, key: (seed % 12) as u8, scale: (seed % 2) as usize, ..setup(Part::Chords, "Pop", seed) };
        for part in [Part::Chords, Part::Bass] {
            let set = Setup { part, ..set.clone() };
            place(&mut p, &set, &alone(&set), Target::New, (0, 0), 0.).unwrap();
        }
        let (key, scale) = find_key(&p).unwrap();
        let home = Setup { key, scale, ..Default::default() };
        // The relative key has the same notes, so it counts as well.
        good += SCALES[set.scale].1.iter().all(|s| home.fits((s + set.key) % 12)) as usize;
    }
    println!("{good}/60");
    assert!(good >= 54);
}
fn studio() -> Studio {
    let mut s = Studio::new(None);
    s.a = None;
    s
}
// What a frame of the window does with a change.
fn commit(s: &mut Studio) {
    assert!(std::mem::take(&mut s.changed));
    s.undo.push(s.prev.clone());
    s.prev = s.p.clone();
}
#[test]
fn inserting_is_one_undo_step() {
    let saved = |p: &Project| bincode::serialize(p).unwrap();
    let mut s = studio();
    s.p = Project::demo();
    s.prev = s.p.clone();
    let before = saved(&s.p);
    for (part, target, tracks) in [
        (Part::Melody, Target::New, 7),
        (Part::Drums, Target::New, 7),
        (Part::Bass, Target::Here, 6),
        (Part::Drums, Target::Spread, 6),
    ] {
        s.select(3);
        s.pat = 1;
        s.tab = 1;
        s.ideas.set = Setup { part, ..Default::default() };
        s.ideas.target = target;
        s.ideas.bar = 2;
        s.refresh_idea();
        s.insert_idea();
        assert_eq!(s.p.tracks.len(), tracks, "{part:?} {target:?}");
        s.p.validate().unwrap();
        let t = &s.p.tracks[s.sel];
        assert!(!t.patterns[s.pat].is_empty());
        if target == Target::New {
            assert!(t.instrument.is_some());
            assert_eq!((t.clips[0].at, t.clips[0].len, t.clips[0].pat), (32., 64., s.pat));
        }
        if target == Target::Here {
            assert_eq!((s.sel, s.pat), (3, 1));
        }
        commit(&mut s);
        s.undo(false);
        assert_eq!(saved(&s.p), before, "{part:?} {target:?}");
    }
    assert!(s.undo.is_empty());
}
#[test]
fn an_idea_grows_a_pattern_and_fills_a_long_one() {
    let set = Setup { bars: 2, ..Default::default() };
    let notes = alone(&set);
    let mut p = Project::blank();
    let mut t = Track::new(Sound::Keys, 0);
    t.clips.push(Clip::new(16., 16., 0));
    t.clips.push(Clip::new(48., 16., 0));
    p.tracks.push(t);
    place(&mut p, &set, &notes, Target::Here, (0, 0), 0.).unwrap();
    assert_eq!(p.tracks[0].size, 32.);
    // Clips grow into free space, never over the next one.
    assert_eq!(p.tracks[0].clips.iter().map(|c| c.len).collect::<Vec<_>>(), [16., 32., 32.]);
    p.tracks[0].size = 64.;
    place(&mut p, &set, &notes, Target::Here, (0, 0), 0.).unwrap();
    assert_eq!(p.tracks[0].patterns[0].len(), notes.len() * 2);
    p.validate().unwrap();
}
#[test]
fn every_style_has_its_instruments() {
    use crate::native::{shelf::SHELF, vault, Kind};
    for l in &LOOKS {
        for (part, _) in PARTS {
            let set = setup(part, l.name, 1);
            let slot = instrument(set.voice()).unwrap_or_else(|| panic!("{}", set.voice()));
            if slot.native() == Some(Kind::Vault) {
                let i = Kind::Vault.values(&slot.data)[vault::INSTRUMENT] as usize;
                let (lo, hi) = SHELF[i].keys;
                let wide = set.range();
                assert!(part == Part::Drums || lo <= wide.0 + 1 && hi + 6 >= wide.1, "{} {part:?}", l.name);
            }
        }
    }
}
#[test]
fn the_window_fits_and_works() {
    use eframe::egui::*;
    let mut s = studio();
    s.p = Project::demo();
    s.prev = s.p.clone();
    for (part, _) in PARTS {
        for blank in [false, true] {
            if blank {
                s.p = Project::blank();
            }
            s.select(0);
            let ctx = Context::default();
            s.open_ideas();
            s.ideas.set.part = part;
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(888., 600.));
            for _ in 0..4 {
                let out = ctx.run(RawInput { screen_rect: Some(screen), ..Default::default() }, |ctx| s.dialogs(ctx));
                assert!(!out.shapes.is_empty());
            }
            let r = ctx.memory(|m| m.area_rect(Id::new("ideas"))).unwrap();
            assert!(screen.contains_rect(r), "{part:?} {r:?}");
            assert!(s.ideas.open && !s.ideas.notes.is_empty() && !s.changed);
            s.p = Project::demo();
        }
    }
    s.refresh_idea();
    let first = bits(&s.ideas.notes);
    s.ideas.another();
    s.refresh_idea();
    let second = bits(&s.ideas.notes);
    assert_ne!(first, second);
    s.ideas.back();
    s.refresh_idea();
    assert_eq!(first, bits(&s.ideas.notes));
}
// Every frame asks again. Moving the mouse must not bring another idea.
#[test]
fn an_idea_stays_until_another_is_wanted() {
    let mut s = studio();
    for mine in [false, true] {
        s.p = Project::demo();
        let i = (0..s.p.tracks.len()).find(|&i| !s.p.tracks[i].is_audio() && !s.p.tracks[i].patterns[0].is_empty()).unwrap();
        s.select(i);
        (s.pat, s.tab, s.fx.master) = (0, if mine { 1 } else { 2 }, !mine);
        for (part, ..) in PARTS {
            s.open_ideas();
            if !mine {
                s.ideas.set.part = part;
            }
            for _ in 0..3 {
                s.refresh_idea();
                let (notes, seed) = (bits(&s.ideas.notes), s.ideas.set.seed);
                for _ in 0..30 {
                    s.refresh_idea();
                    assert!(notes == bits(&s.ideas.notes) && seed == s.ideas.set.seed, "{part:?} {mine}");
                }
                s.ideas.another();
                s.refresh_idea();
                assert_ne!(notes, bits(&s.ideas.notes), "{part:?} {mine}");
            }
        }
    }
}
// Opened on a tune, it changes that tune and makes no channel.
#[test]
fn opened_on_notes_it_changes_them() {
    let mut s = studio();
    s.p = Project::demo();
    s.prev = s.p.clone();
    let saved = |p: &Project| bincode::serialize(p).unwrap();
    let (before, count) = (saved(&s.p), s.p.tracks.len());
    let i = (0..count).find(|&i| {
        let t = &s.p.tracks[i];
        !t.is_audio() && !rhythmic(t) && !t.patterns[0].is_empty()
    });
    s.select(i.unwrap());
    (s.pat, s.tab) = (0, 1);
    // Left over from the Mixer.
    s.fx.master = true;
    let old = s.p.tracks[s.sel].patterns[0].clone();
    s.open_ideas();
    assert_eq!(s.idea_target(), Target::Mine);
    s.refresh_idea();
    let first = bits(&s.ideas.notes);
    assert_ne!(first, bits(&old));
    s.ideas.another();
    s.refresh_idea();
    assert_ne!(first, bits(&s.ideas.notes));
    s.insert_idea();
    assert_eq!(s.p.tracks.len(), count);
    assert_eq!(bits(&s.p.tracks[s.sel].patterns[0]), bits(&s.ideas.notes));
    s.p.validate().unwrap();
    commit(&mut s);
    s.undo(false);
    assert_eq!(saved(&s.p), before);
    // New ideas keep their own settings.
    s.open_ideas();
    let bars = s.ideas.set.bars;
    s.ideas.aim(Target::New);
    assert_eq!(s.ideas.set.density, Setup::default().density);
    s.ideas.set.bars = 2;
    s.ideas.aim(Target::Mine);
    assert_eq!(s.ideas.set.bars, bars);
    s.ideas.aim(Target::New);
    assert_eq!(s.ideas.set.bars, 2);
}
#[test]
fn listening_leaves_the_project_alone() {
    let mut s = Studio::new(None);
    if s.a.is_none() {
        eprintln!("no audio output, listening not tested");
        return;
    }
    s.p = Project::demo();
    let count = s.p.tracks.len();
    let ctx = eframe::egui::Context::default();
    let frame = |s: &mut Studio| {
        let _ = ctx.run(Default::default(), |ctx| s.ideas_window(ctx));
    };
    s.open_ideas();
    s.ideas.set.bars = 2;
    s.ideas.bar = 3;
    s.ideas.target = Target::New;
    frame(&mut s);
    s.hear_idea(true);
    assert!(s.playing() && s.ideas.listening());
    assert_eq!(s.idea_range(), Some((48., 80.)));
    let p = s.idea_project().unwrap();
    assert_eq!((p.tracks.len(), s.p.tracks.len()), (count + 1, count));
    assert!(!p.tracks[count].solo);
    s.ideas.with_song = false;
    assert!(s.idea_project().unwrap().tracks[count].solo);
    let a = s.a.as_ref().unwrap();
    assert!(a.state.range_end.load(Relaxed) > a.state.range_start.load(Relaxed));
    // Stop from the main window ends it as well.
    s.stop();
    frame(&mut s);
    assert!(!s.ideas.listening() && s.sync && s.idea_project().is_none());
    s.hear_idea(true);
    s.ideas.open = false;
    s.hear_idea(false);
    assert!(!s.playing() && !s.changed);
}
#[test]
fn feelings_change_the_tune() {
    let mean = |f: usize, part: Part| {
        let (mut key, mut vel, mut len, mut count) = (0., 0., 0., 0.);
        for style in 0..LOOKS.len() {
            for seed in 1..=12 {
                let scale = FEELS[f].scale.unwrap_or(0);
                let set = Setup { part, style, seed, scale, feel: f, key: (seed % 12) as u8, ..Default::default() };
                let (lo, hi) = set.range();
                let notes = alone(&set);
                assert!(!notes.is_empty(), "{set:?}");
                for n in &notes {
                    assert!((lo..=hi).contains(&n.key) && n.at < 64. && n.at + n.len <= 64.01, "{set:?} {n:?}");
                    if matches!(part, Part::Melody | Part::Arp) {
                        assert!(set.fits(n.key), "{set:?} {n:?}");
                    }
                    key += n.key as f32 - set.key as f32;
                    vel += n.vel;
                    len += n.len;
                    count += 1.;
                }
                // Beats on one chord have nothing to change in it.
                if f > 0 && !(part == Part::Chords && set.progression().len() == 1) {
                    assert_ne!(bits(&notes), bits(&alone(&Setup { feel: 0, ..set.clone() })), "{set:?}");
                }
            }
        }
        [key / count, vel / count, len / count, count]
    };
    for f in 0..FEELS.len() {
        for part in [Part::Melody, Part::Chords, Part::Bass, Part::Arp] {
            let m = mean(f, part);
            if part == Part::Melody {
                println!("{:8} key {:.1} force {:.2} length {:.2} notes {}", FEELS[f].name, m[0], m[1], m[2], m[3]);
            }
        }
    }
    let [happy, sad, dark] = ["Happy", "Sad", "Dark"].map(|n| mean(FEELS.iter().position(|f| f.name == n).unwrap(), Part::Melody));
    assert!(happy[0] > sad[0] + 1. && happy[1] > sad[1] && happy[2] < sad[2] && happy[3] > sad[3]);
    assert!(dark[0] < happy[0] - 2.);
    // A tune in C major turns into one in C minor.
    let notes: Vec<Note> = [60, 64, 67, 69].iter().enumerate().map(|(i, k)| Note { len: 2., ..Note::new(i as f32 * 4., *k) }).collect();
    let own = vary::Own { notes, steps: 16., fixed: false };
    let set = Setup { key: 0, scale: 1, feel: 2, variation: 0., ..Default::default() };
    let sad = vary::vary(&own, &set, &Around::default(), [false; 2]);
    assert_eq!(sad.iter().map(|n| n.key).collect::<Vec<_>>(), [60, 63, 67, 68]);
}
#[test]
fn every_state_of_the_window_fits() {
    use eframe::egui::*;
    let mut s = studio();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(888., 600.));
    let mut none = Project::blank();
    none.tracks.clear();
    let mut long = Project::demo();
    for t in &mut long.tracks {
        t.name = "A channel with a very long name that never ends".into();
    }
    for p in [none, Project::blank(), Project::demo(), long] {
        for theme in 0..crate::looks::THEMES.len() {
            s.prefs.wear(theme);
            s.p = p.clone();
            s.prev = p.clone();
            s.pat = 0;
            s.sel = theme.min(p.tracks.len().saturating_sub(1));
            for (part, _) in PARTS {
                for (k, target) in [Target::New, Target::Here, Target::Spread, Target::Mine].into_iter().enumerate() {
                    s.open_ideas();
                    s.ideas.set = Setup { part, bars: [1, 2, 8, 4][k], style: theme % LOOKS.len(), feel: (theme + k) % FEELS.len(), density: (k as f32 / 2.).min(1.), variation: 1., human: 1., swing: 1., ..Default::default() };
                    s.ideas.target = target;
                    s.ideas.keep = [k == 2; 2];
                    s.ideas.bar = 5000 * (k == 0) as usize;
                    let ctx = Context::default();
                    for _ in 0..3 {
                        let _ = ctx.run(RawInput { screen_rect: Some(screen), ..Default::default() }, |ctx| {
                            ctx.set_visuals(s.prefs.visuals());
                            s.dialogs(ctx);
                        });
                    }
                    let r = ctx.memory(|m| m.area_rect(Id::new("ideas"))).unwrap();
                    assert!(screen.contains_rect(r) && r.width() < 660., "{part:?} {target:?} {r:?}");
                    assert!(s.ideas.open && !s.changed);
                    assert!(s.ideas.bar < 4096);
                }
            }
        }
    }
}
// Channel volumes for the styles: as loud against their own drums as in the first ten.
#[test]
#[ignore = "Prints levels to be written into the styles"]
fn levels() {
    use crate::{auto::meter::Meter, engine::Engine};
    const HZ: u32 = 48000;
    let loud = |part, style: usize| -> f32 {
        (1..=2)
            .map(|seed| {
                let set = Setup { part, style, seed, density: 0.6, ..Default::default() };
                let mut p = Project::demo();
                p.tracks.clear();
                p.bus.bypass = true;
                p.bpm = LOOKS[style].bpm as _;
                place(&mut p, &set, &alone(&set), Target::New, (0, 0), 0.).unwrap();
                p.tracks[0].level = 0.25;
                let mut e = Engine::new(&p.offline(HZ).unwrap(), HZ);
                let out: Vec<_> = (0..HZ as u64 * 7).map(|i| e.frame(i, false)).collect();
                let mut m = Meter::new(HZ, true);
                out.chunks(128).for_each(|b| m.add(b));
                m.finish().lufs / 2.
            })
            .sum()
    };
    let rows: Vec<[f32; 5]> = std::thread::scope(|s| {
        let jobs: Vec<_> = (0..4)
            .map(|k| {
                let loud = &loud;
                s.spawn(move || (k..LOOKS.len()).step_by(4).map(|i| (i, PARTS.map(|p| loud(p.0, i)))).collect::<Vec<_>>())
            })
            .collect();
        let mut all: Vec<_> = jobs.into_iter().flat_map(|j| j.join().unwrap()).collect();
        all.sort_by_key(|r| r.0);
        all.into_iter().map(|r| r.1).collect()
    });
    for (i, r) in rows.iter().enumerate() {
        println!("LEVEL {i}|{}|{:?}|{:?}|{:?}", LOOKS[i].name, PARTS.map(|p| p.1), r, LOOKS[i].mix);
    }
}
