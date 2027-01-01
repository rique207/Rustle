// Changes a tune that is already there. Most of it stays, so it is still the same tune.
use super::*;

// How a pattern is played decides what may change in it.
#[derive(Clone, Default)]
pub struct Own {
    pub notes: Vec<Note>,
    pub steps: f32,
    // Keys choose a drum here, not a pitch.
    pub fixed: bool,
}
// `variation` is the share that changes. `density` adds notes above the middle and takes
// some away below it. A kept half of the setup is not touched.
pub fn vary(own: &Own, set: &Setup, around: &Around, keep: [bool; 2]) -> Vec<Note> {
    let (beat, tune) = set.numbers();
    for turn in 0..24 {
        let out = once(own, set, around, keep, [beat + turn * 7919, tune + turn * 7919]);
        // Few notes can all escape the dice. Something has to change unless nothing may.
        let same = out.len() == own.notes.len()
            && out.iter().zip(&own.notes).all(|(a, b)| (a.at, a.len, a.key) == (b.at, b.len, b.key));
        if !same || set.feel > 0 || set.variation < 0.02 && (set.density - 0.5).abs() < 0.02 {
            return out;
        }
    }
    own.notes.clone()
}
fn once(own: &Own, set: &Setup, around: &Around, keep: [bool; 2], [beat, tune]: [u32; 2]) -> Vec<Note> {
    let mut notes = own.notes.clone();
    notes.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.key.cmp(&b.key)));
    let share = set.variation;
    let f = set.feel();
    if set.feel > 0 && !own.fixed {
        if !keep[1] {
            // The same step of the scale, but of the scale that carries the feeling.
            let down = set.parent()[2] == 3;
            for n in &mut notes {
                n.key = (0..12u8)
                    .flat_map(|d| {
                        let (a, b) = (n.key.saturating_sub(d), n.key.saturating_add(d).min(127));
                        if down { [a, b] } else { [b, a] }
                    })
                    .find(|k| set.fits(*k))
                    .unwrap_or(n.key);
            }
            notes.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.key.cmp(&b.key)));
            notes.dedup_by(|b, a| a.at == b.at && a.key == b.key);
        }
        for i in 0..notes.len() {
            let n = notes[i];
            let next = notes.iter().filter(|o| o.key == n.key && o.at > n.at).map(|o| o.at).fold(own.steps.max(n.at + n.len), f32::min);
            let n = &mut notes[i];
            n.vel = (n.vel * f.loud).clamp(0.05, 1.);
            if !keep[0] {
                n.len = (n.len * f.legato).min(next - n.at).max(0.1);
            }
        }
    }
    let good = |k: u8| set.fits(k);
    let tones = |at: f32| -> &[u8] {
        if around.chords.is_empty() { &[] } else { &chord_at(&around.chords, at.max(0.) as usize).tones }
    };
    let busy = |list: &[Note], skip: usize, key: u8, at: f32, end: f32| {
        list.iter().enumerate().any(|(j, n)| j != skip && n.key == key && n.at < end - 0.01 && n.at + n.len > at + 0.01)
    };
    if !keep[1] && !own.fixed {
        for i in 0..notes.len() {
            let n = notes[i];
            // The beginning and the long notes carry the tune.
            let calm = if i == 0 { 0.25 } else if n.len >= 6. { 0.6 } else { 1. };
            if unit(tune, 701, i) >= share * calm || !good(n.key) {
                continue;
            }
            let near: Vec<u8> = (n.key.saturating_sub(5)..=n.key.saturating_add(5).min(127))
                .filter(|&k| k != n.key && good(k) && !busy(&notes, i, k, n.at, n.at + n.len))
                .collect();
            let chord = tones(n.at);
            let weights: Vec<f32> = near
                .iter()
                .map(|k| {
                    let w = 1. / (k.abs_diff(n.key) as f32 + 1.);
                    let rests = n.len >= 2. || n.at % 4. < 0.3;
                    if has(chord, *k) { w * 2. } else if rests && !chord.is_empty() { w * 0.15 } else { w }
                })
                .collect();
            if !near.is_empty() {
                notes[i].key = near[draw(&weights, unit(tune, 702, i))];
            }
        }
    }
    if keep[0] {
        return notes;
    }
    // Small moves in time, into free space only.
    for i in 1..notes.len() {
        let n = notes[i];
        let chord = notes.iter().filter(|o| (o.at - n.at).abs() < 0.3).count() > 1;
        let strong = n.at % 8. < 0.1;
        if chord && !own.fixed || unit(beat, 711, i) >= share * if strong { 0.15 } else { 0.5 } {
            continue;
        }
        let by = if unit(beat, 712, i) < 0.5 { -1. } else { 1. };
        let at = n.at + by;
        let end = at + n.len;
        let over = notes.iter().enumerate().any(|(j, o)| {
            j != i && (o.at - at).abs() < 0.5 || j < i && o.at >= at || j > i && o.at <= at
        });
        if at >= 0. && end <= own.steps && !over && !busy(&notes, i, n.key, at, end) {
            notes[i].at = at;
        }
    }
    let less = (0.5 - set.density).max(0.) * 2.;
    if less > 0.02 {
        let mut i = 0;
        notes.retain(|n| {
            i += 1;
            i == 1 || unit(beat, 721, i) >= less * 0.85 * (1.1 - weight(n.at as usize))
        });
    }
    let more = (set.density - 0.5).max(0.) * 2. + share * 0.12;
    let old = notes.clone();
    for (i, n) in old.iter().enumerate() {
        let next = old.iter().map(|o| o.at).filter(|a| *a > n.at + 0.4).fold(own.steps, f32::min);
        if next - n.at < 1.9 || unit(beat, 731, i) >= more * 0.7 {
            continue;
        }
        // An answer halfway to the next note, one step of the scale away from this one.
        let at = n.at + ((next - n.at) / 2.).floor().max(1.);
        let up = unit(tune, 732, i) < 0.5;
        let key = if own.fixed || keep[1] {
            n.key
        } else {
            let steps = |d: u8| if up { n.key.saturating_add(d).min(127) } else { n.key.saturating_sub(d) };
            (1..=4).map(steps).find(|k| good(*k)).unwrap_or(n.key)
        };
        let len = (next - at).min(n.len).clamp(0.25, 2.);
        if let Some(first) = notes.iter_mut().find(|o| o.at == n.at && o.key == n.key) {
            if key == first.key {
                first.len = first.len.min(at - first.at);
            }
        }
        if !busy(&notes, usize::MAX, key, at, at + len) {
            notes.push(Note { at, len, key, vel: n.vel * 0.85, repeat: 1, ..*n });
        }
    }
    notes.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.key.cmp(&b.key)));
    notes
}

#[test]
fn a_changed_tune_is_still_the_same_tune() {
    let tune: Vec<Note> = [(0., 69, 2.), (2., 72, 2.), (4., 76, 3.), (8., 74, 2.), (10., 72, 2.), (12., 71, 4.), (16., 69, 2.), (20., 64, 4.), (24., 65, 2.), (28., 67, 4.)]
        .map(|(at, key, len)| Note { len, ..Note::new(at, key) })
        .to_vec();
    let own = Own { notes: tune.clone(), steps: 32., fixed: false };
    let key = |n: &Note| (n.at.to_bits(), n.len.to_bits(), n.key);
    let list = |v: &[Note]| v.iter().map(key).collect::<Vec<_>>();
    let set = |variation, density, seed| Setup { variation, density, seed, bars: 2, ..Default::default() };
    let none = Around::default();
    assert_eq!(list(&vary(&own, &set(0., 0.5, 3), &none, [false; 2])), list(&tune));
    let mut seen = std::collections::BTreeSet::new();
    let (mut kept, mut all) = (0, 0);
    for seed in 1..=300 {
        let out = vary(&own, &set(0.4, 0.5, seed), &none, [false; 2]);
        assert_ne!(list(&out), list(&tune), "{seed}");
        kept += out.iter().filter(|n| tune.iter().any(|t| key(t) == key(n))).count();
        all += tune.len();
        seen.insert(list(&out));
        for d in [0., 0.5, 1.] {
            for v in [0.1, 1.] {
                let s = set(v, d, seed);
                let out = vary(&own, &s, &none, [false; 2]);
                assert!(!out.is_empty() && out.iter().all(|n| s.fits(n.key) && n.at >= 0. && n.at + n.len <= 32. && n.len > 0.));
                for (i, a) in out.iter().enumerate() {
                    assert!(!out[i + 1..].iter().any(|b| a.key == b.key && b.at < a.at + a.len - 0.01), "{seed} {d} {v}");
                }
            }
        }
        // Each half can stay.
        let out = vary(&own, &set(0.6, 0.5, seed), &none, [true, false]);
        assert!(out.len() == tune.len() && out.iter().zip(&tune).all(|(a, b)| (a.at, a.len) == (b.at, b.len)));
        let out = vary(&own, &set(0.6, 0.5, seed), &none, [false, true]);
        assert!(out.iter().all(|n| tune.iter().any(|t| t.key == n.key)));
        // A drum pattern keeps its drums.
        let kit = Own { fixed: true, ..own.clone() };
        let out = vary(&kit, &set(1., 1., seed), &none, [false; 2]);
        assert!(out.iter().all(|n| tune.iter().any(|t| t.key == n.key)));
    }
    let share = kept as f32 / all as f32;
    println!("{:.0}% of the notes stay, {} of 300 differ", share * 100., seen.len());
    assert!((0.45..0.85).contains(&share) && seen.len() > 250);
    let len = |d| (1..50).map(|s| vary(&own, &set(0.2, d, s), &none, [false; 2]).len()).sum::<usize>();
    assert!(len(0.) < len(0.5) && len(0.5) < len(1.));
}
