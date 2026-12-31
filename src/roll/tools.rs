// The tools of the Piano Roll that rewrite several notes at once.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    StrumDown,
    StrumUp,
    ArpUp,
    ArpDown,
    ArpBoth,
    Chop,
    Glue,
    Humanize,
    FlipTime,
    FlipKeys,
    Double,
    Half,
}
pub const TOOLS: [(&str, &[(Tool, &str, &str)]); 4] = [
    (
        "Chords",
        &[
            (Tool::StrumDown, "Strum down", "Chords start with their highest note"),
            (Tool::StrumUp, "Strum up", "Chords start with their lowest note"),
            (Tool::ArpUp, "Arpeggio up", "One note after the other, on the grid"),
            (Tool::ArpDown, "Arpeggio down", "From the highest note to the lowest"),
            (Tool::ArpBoth, "Arpeggio up and down", "Up, then back down"),
        ],
    ),
    (
        "Notes",
        &[
            (Tool::Chop, "Chop", "Cut notes at every line of the grid"),
            (Tool::Glue, "Glue", "Join notes of the same key that touch"),
            (Tool::Humanize, "Humanize", "Small random changes of time and velocity"),
        ],
    ),
    (
        "Flip",
        &[
            (Tool::FlipTime, "Flip in time", "The last note comes first"),
            (Tool::FlipKeys, "Flip keys", "High notes become low ones"),
        ],
    ),
    (
        "Speed",
        &[
            (Tool::Double, "Twice as fast", "Half the distance and half the length"),
            (Tool::Half, "Half as fast", "Twice the distance and twice the length"),
        ],
    ),
];
// Notes that sound together, sorted from low to high.
fn chords(notes: &[Note]) -> Vec<Vec<Note>> {
    let mut list = notes.to_vec();
    list.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.key.cmp(&b.key)));
    let mut out: Vec<Vec<Note>> = vec![];
    for n in list {
        match out.last_mut().filter(|c| (c[0].at - n.at).abs() < 0.13) {
            Some(c) => c.push(n),
            None => out.push(vec![n]),
        }
    }
    for c in &mut out {
        c.sort_by_key(|n| n.key);
    }
    out
}
// What becomes of some notes. `seed` changes from one use to the next.
pub fn work(tool: Tool, notes: &[Note], grid: f32, seed: u32) -> Vec<Note> {
    let grid = grid.max(0.25);
    let first = notes.iter().map(|n| n.at).fold(f32::MAX, f32::min);
    let last = notes.iter().map(|n| n.at + n.len).fold(0., f32::max);
    let low = notes.iter().map(|n| n.key).min().unwrap_or(0);
    let high = notes.iter().map(|n| n.key).max().unwrap_or(0);
    let mut x = seed.wrapping_mul(747796405) | 1;
    let mut random = || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x as f32 / u32::MAX as f32 * 2. - 1.
    };
    let each = |f: &dyn Fn(Note) -> Note| notes.iter().map(|n| f(*n)).collect();
    match tool {
        Tool::StrumDown | Tool::StrumUp => {
            let mut out = vec![];
            for mut c in chords(notes) {
                if tool == Tool::StrumDown {
                    c.reverse();
                }
                // A third of a step between strings, and never past half of the chord.
                let len = c.iter().map(|n| n.len).fold(f32::MAX, f32::min);
                let gap = 0.34f32.min(len * 0.5 / c.len() as f32);
                for (k, n) in c.iter_mut().enumerate() {
                    n.at += gap * k as f32;
                    n.len -= gap * k as f32;
                    n.vel = (n.vel * (1. - 0.04 * k as f32)).max(0.01);
                }
                out.extend(c);
            }
            out
        }
        Tool::ArpUp | Tool::ArpDown | Tool::ArpBoth => {
            let mut out = vec![];
            for c in chords(notes) {
                if c.len() < 2 {
                    out.extend(c);
                    continue;
                }
                let mut order = c.clone();
                match tool {
                    Tool::ArpDown => order.reverse(),
                    Tool::ArpBoth => order.extend(c[1..c.len() - 1].iter().rev()),
                    _ => {}
                }
                let start = c.iter().map(|n| n.at).fold(f32::MAX, f32::min);
                let end = c.iter().map(|n| n.at + n.len).fold(0., f32::max);
                let count = ((end - start) / grid - 0.001).ceil().clamp(1., 2048.) as usize;
                for k in 0..count {
                    let at = start + k as f32 * grid;
                    out.push(Note { at, len: grid.min(end - at), ..order[k % order.len()] });
                }
            }
            out
        }
        Tool::Chop => {
            let mut out = vec![];
            for n in notes {
                let (mut at, end) = (n.at, n.at + n.len);
                while at < end - 0.01 {
                    let next = (((at + 0.01) / grid).floor() * grid + grid).min(end);
                    out.push(Note { at, len: next - at, ..*n });
                    at = next;
                }
            }
            out
        }
        Tool::Glue => {
            let mut list = notes.to_vec();
            list.sort_by(|a, b| a.key.cmp(&b.key).then(a.at.total_cmp(&b.at)));
            let mut out: Vec<Note> = vec![];
            for n in list {
                match out.last_mut().filter(|l| l.key == n.key && l.at + l.len > n.at - 0.13) {
                    Some(l) => l.len = l.len.max(n.at + n.len - l.at),
                    None => out.push(n),
                }
            }
            out
        }
        Tool::Humanize => notes
            .iter()
            .map(|n| Note {
                at: (n.at + random() * 0.09).max(0.),
                vel: (n.vel + random() * 0.09).clamp(0.05, 1.),
                ..*n
            })
            .collect(),
        Tool::FlipTime => each(&|n| Note { at: first + last - n.at - n.len, ..n }),
        Tool::FlipKeys => each(&|n| Note { key: low + (high - n.key), ..n }),
        Tool::Double | Tool::Half => {
            let k = if tool == Tool::Double { 0.5 } else { 2. };
            each(&|n| Note { at: first + (n.at - first) * k, len: (n.len * k).max(0.0625), ..n })
        }
    }
}

#[test]
fn tools_rewrite_notes() {
    let note = |at, key, len| Note { len, ..Note::new(at, key) };
    let chord = [note(0., 60, 4.), note(0., 64, 4.), note(0., 67, 4.)];
    let short = |v: Vec<Note>| v.iter().map(|n| (n.at, n.key, n.len)).collect::<Vec<_>>();
    let arp = short(work(Tool::ArpBoth, &chord, 1., 1));
    assert_eq!(arp, [(0., 60, 1.), (1., 64, 1.), (2., 67, 1.), (3., 64, 1.)]);
    let strum = work(Tool::StrumDown, &chord, 1., 1);
    assert_eq!(strum[0].key, 67);
    assert!(strum[2].at > strum[1].at && strum.iter().all(|n| (n.at + n.len - 4.).abs() < 0.001));
    // Glue takes back what Chop did, also when a note starts off the grid.
    let odd = [note(0.5, 60, 2.75)];
    let cut = work(Tool::Chop, &odd, 1., 1);
    assert_eq!(short(cut.clone()), [(0.5, 60, 0.5), (1., 60, 1.), (2., 60, 1.), (3., 60, 0.25)]);
    assert_eq!(short(work(Tool::Glue, &cut, 1., 1)), short(odd.to_vec()));
    let line = [note(2., 60, 1.), note(3., 65, 2.)];
    assert_eq!(short(work(Tool::FlipTime, &line, 1., 1)), [(4., 60, 1.), (2., 65, 2.)]);
    assert_eq!(short(work(Tool::FlipKeys, &line, 1., 1)), [(2., 65, 1.), (3., 60, 2.)]);
    assert_eq!(short(work(Tool::Double, &line, 1., 1)), [(2., 60, 0.5), (2.5, 65, 1.)]);
    for (_, list) in TOOLS {
        for (tool, name, _) in list {
            assert!(work(*tool, &[], 1., 3).is_empty(), "{name}");
            let out = work(*tool, &line, 0.25, 9);
            assert!(out.iter().all(|n| n.at >= 0. && n.len > 0.), "{name}");
        }
    }
}
