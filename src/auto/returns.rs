// Reverb and echo live on tracks of their own, and the others send a part of their sound
// there. The dry sound stays clear, one space holds the song together, and it steps back
// while somebody sings into it.
use super::*;

pub const NAMES: [&str; 3] = ["Vocal Reverb", "Room Reverb", "Echo"];

pub fn is(t: &Track) -> bool {
    t.clips.is_empty() && t.inserts.iter().any(|s| remark(s, "return").is_some())
}
// The track of this space, made when it is missing.
fn find(p: &mut Project, k: usize) -> usize {
    let which = k.to_string();
    let old = (0..p.tracks.len()).find(|&i| {
        let t = &p.tracks[i];
        t.clips.is_empty() && t.inserts.iter().any(|s| remark(s, "return") == Some(&which))
    });
    old.unwrap_or_else(|| {
        let mark = format!("{MIX}{DOT}return {k}");
        let mut t = Track::new(Sound::Keys, [5, 4, 6][k] % crate::ui::PAL.len());
        t.name = NAMES[k].into();
        t.clips.clear();
        t.level = 1.;
        t.bus = Some(true);
        t.inserts = vec![match k {
            // Size, decay, pre-delay, damping, low cut, mix, mode, high cut, duck.
            0 => slot(
                Kind::Reverb,
                &mark,
                &[(0, 0.6), (1, 1.7), (2, 32.), (3, 7500.), (4, 300.), (6, 1.), (7, 2.), (13, 9000.), (16, 0.5)],
            ),
            1 => slot(
                Kind::Reverb,
                &mark,
                &[(0, 0.5), (1, 1.1), (2, 14.), (3, 8000.), (4, 320.), (6, 1.), (7, 0.), (13, 10000.), (16, 0.15)],
            ),
            _ => slot(
                Kind::Delay,
                &mark,
                &[(0, 7.), (1, 0.28), (3, 350.), (4, 4500.), (6, 1.), (15, 0.6)],
            ),
        }];
        p.tracks.push(t);
        p.tracks.len() - 1
    })
}
pub fn send(p: &mut Project, from: usize, k: usize, amount: f32) {
    let to = find(p, k);
    if p.route(from, to, 2) {
        if let Some(e) = p.tracks[from].routing.sends.iter_mut().find(|e| e.0 == to && !e.2) {
            e.1 = amount;
        }
    }
}
// Takes back the sends of an earlier run. The tracks stay, silent, for the next one.
pub fn cut(p: &mut Project, i: usize) {
    let own: Vec<bool> = p.tracks.iter().map(is).collect();
    p.tracks[i].routing.sends.retain(|e| e.2 || !own.get(e.0).copied().unwrap_or(false));
}
// The user already sends this track to a space.
pub fn wet(p: &Project, i: usize) -> bool {
    p.tracks[i].routing.sends.iter().filter(|e| !e.2).any(|e| {
        let t = &p.tracks[e.0];
        !is(t) && t.inserts.iter().any(|s| {
            let name = s.name.to_lowercase();
            s.enabled && ["verb", "hall", "plate", "valhalla", "delay", "echo"].iter().any(|w| name.contains(w))
        })
    })
}
