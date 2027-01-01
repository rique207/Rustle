// An effect that is already on a track is set up instead of adding a second one like it.
// What it was before rides along in the maker text, so a later run can put it back.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    Tone,
    Level,
    Sibilance,
    Echo,
    Room,
    Stereo,
    Tape,
    Clip,
    Limit,
    Tune,
    Bands,
}
pub fn job(kind: Kind) -> Option<Job> {
    use Kind::*;
    Some(match kind {
        Eq => Job::Tone,
        Compressor | Opto | Fet | Glue => Job::Level,
        Deess => Job::Sibilance,
        Delay => Job::Echo,
        Reverb => Job::Room,
        Width => Job::Stereo,
        Tape => Job::Tape,
        Clip => Job::Clip,
        Limiter => Job::Limit,
        Tune => Job::Tune,
        Multi => Job::Bands,
        _ => return None,
    })
}
fn marked(slot: &Insert) -> bool {
    ours(slot, MIX) || ours(slot, MASTER)
}
// Plug-ins of other makers cannot be set up from here, but they are not doubled either.
pub fn foreign(slots: &[Insert], want: Job) -> bool {
    let words: &[&str] = match want {
        Job::Level => &["compress", "1176", "la-2a", "la2a", "la-3a"],
        Job::Sibilance => &["de-ess", "deess", "sibil"],
        Job::Tune => &["auto-tune", "autotune", "auto tune", "melodyne", "metatune", "graillon", "waves tune"],
        Job::Bands => &["multiband", "pro-mb", "multipressor"],
        Job::Echo => &["delay", "echo", "timeless"],
        _ => return false,
    };
    slots.iter().filter(|s| s.enabled && s.native().is_none() && outside::job(s).is_none()).any(|s| {
        let name = s.name.to_lowercase();
        words.iter().any(|w| name.contains(w))
    })
}
// The effect of the user that does this job. One that follows another track has its own
// reasons, and several compressors in a row are a choice: those are left alone.
pub fn theirs(slots: &[Insert], want: Job) -> Option<usize> {
    let fits = |s: &Insert| !marked(s) && s.native().and_then(job).or(outside::job(s)) == Some(want);
    let all: Vec<usize> = (0..slots.len()).filter(|&k| fits(&slots[k])).collect();
    if want == Job::Level && (all.len() > 1 || foreign(slots, want)) {
        return None;
    }
    let free = |k: &&usize| !follows(&slots[**k]);
    let on = all.iter().filter(free).rfind(|k| slots[**k].enabled);
    on.or(all.iter().filter(free).next_back()).copied()
}
// Something between here and the end reacts to the level and is not set up by this run.
pub fn stirred(slots: &[Insert], from: usize, set: &[usize]) -> bool {
    slots.iter().enumerate().skip(from).any(|(k, s)| !set.contains(&k) && reacts(s) && !follower(s))
}
// Effects whose threshold can move along with the level, so that they sound the same.
fn follower(s: &Insert) -> bool {
    use Kind::*;
    matches!(s.native(), Some(Compressor | Glue | Opto | Fet | Deess))
}
fn shift(s: &mut Insert, by: f32, mark: &str) {
    let Some(kind) = s.native().filter(|_| follower(s) && reacts(s) && by.abs() > 0.05) else {
        return;
    };
    let mut v = kind.values(&s.data);
    match kind {
        Kind::Compressor | Kind::Glue => v[0] += by,
        Kind::Deess => v[1] += by,
        Kind::Opto => v[0] -= by / 38.,
        _ => (v[0], v[1]) = (v[0] - by, v[1] + by),
    }
    v.iter_mut().zip(kind.params()).for_each(|(v, p)| *v = v.clamp(p.min, p.max));
    write(s, &v, mark);
}

// Adds the bands of `new` to an equalizer without touching the bands in use.
fn join(old: &[f32], new: &[f32]) -> Vec<f32> {
    let mut v = old.to_vec();
    for b in (0..7).filter(|&b| eq::active(new, b)) {
        let c = eq::core(b);
        let low = new[c] == 3.;
        // One low cut is enough: the higher of the two.
        if let Some(k) = (0..eq::BANDS).find(|&k| low && eq::active(&v, k) && v[eq::core(k)] == 3.) {
            let hz = &mut v[eq::core(k) + 1];
            *hz = hz.max(new[c + 1]);
            continue;
        }
        let empty = |v: &[f32], k: usize| {
            !eq::active(v, k) && (!eq::advanced(v) || v[eq::more(k) + eq::ON] < 0.5 || v[eq::core(k) + 2] == 0.)
        };
        let most = if eq::advanced(&v) { eq::BANDS } else { 7 };
        let spot = [b].into_iter().chain(0..most).find(|&k| empty(&v, k));
        let spot = spot.or_else(|| {
            if eq::advanced(&v) {
                return None;
            }
            // The basic side is full. The advanced side has more bands and sounds the same.
            v[eq::MODE] = 1.;
            for k in 0..eq::BANDS {
                let m = eq::more(k);
                v[m + eq::ON] = (k < 7) as u8 as f32;
                (v[m + eq::SLOPE], v[m + eq::PLACE], v[m + eq::RANGE]) = (0., 0., 0.);
            }
            Some(7)
        });
        let Some(k) = spot else { break };
        let to = eq::core(k);
        v[to..to + 4].copy_from_slice(&new[c..c + 4]);
        if eq::advanced(&v) {
            let m = eq::more(k);
            v[m + eq::ON] = 1.;
            (v[m + eq::SLOPE], v[m + eq::PLACE], v[m + eq::RANGE]) = (0., 0., 0.);
        }
    }
    v[28] = (v[28] + new[28]).clamp(-18., 18.);
    v
}
pub fn print(data: &[u8]) -> u32 {
    data.iter().fold(0x811c9dc5, |h, b| (h ^ *b as u32).wrapping_mul(0x01000193))
}
// The settings of `new` move into the effect of the user.
fn adopt(slot: &mut Insert, new: &Insert) {
    let (Some(kind), Some(from)) = (slot.native(), new.native()) else {
        return;
    };
    let old = kind.values(&slot.data);
    let set = from.values(&new.data);
    let v = match kind {
        Kind::Eq => join(&old, &set),
        Kind::Tune => {
            let mut v = old.clone();
            let keys = [native::tune::KEY, native::tune::SCALE];
            keys.into_iter().chain((0..12).map(|k| native::tune::NOTES + k)).for_each(|i| v[i] = set[i]);
            v
        }
        // The character stays, only what decides size and amount changes.
        Kind::Delay | Kind::Reverb => {
            let parts: &[usize] =
                if kind == Kind::Delay { &[0, 1, 3, 4, 6, 8, 15, 16] } else { &[0, 1, 2, 3, 4, 6, 7, 17] };
            let mut v = old.clone();
            parts.iter().for_each(|&i| v[i] = set[i]);
            v
        }
        _ => set,
    };
    write(slot, &v, &new.vendor);
}
fn write(slot: &mut Insert, v: &[f32], mark: &str) {
    let Some(kind) = slot.native() else { return };
    let old = kind.values(&slot.data);
    slot.data = native::encode(v);
    let kept: Vec<String> = (0..old.len())
        .filter(|&i| old[i].to_bits() != v[i].to_bits())
        .map(|i| format!("{i}={}", old[i]))
        .collect();
    slot.vendor = format!(
        "{}{DOT}was {} {} {} {}",
        mark,
        slot.enabled as u8,
        slot.wet,
        print(&slot.data),
        kept.join(";")
    );
    (slot.enabled, slot.wet) = (true, 1.);
}
// The output of the last effect that reacts to the level can do the trim as well.
fn lift(slots: &mut [Insert], set: &[usize], trim: f32, mark: &str) -> Option<usize> {
    let Some(k) = (0..slots.len()).rfind(|k| !set.contains(k) && reacts(&slots[*k]) && !follower(&slots[*k])) else {
        return None;
    };
    let s = &mut slots[k];
    let Some(kind) = s.native().filter(|_| s.wet == 1.) else {
        return None;
    };
    let post = |name: &str| matches!(name, "Output" | "Makeup");
    let Some(i) = kind.params().iter().position(|p| post(p.name)) else {
        return None;
    };
    let mut v = kind.values(&s.data);
    v[i] += trim;
    let fits = (kind.params()[i].min..=kind.params()[i].max).contains(&v[i]);
    if fits {
        write(s, &v, mark);
    }
    fits.then_some(k)
}
// Removes what an earlier run added and puts back what it only set up. An effect that was
// edited by hand since then stays the way it is now.
pub fn take_back(slots: &mut Vec<Insert>, mark: &str) {
    slots.retain_mut(|s| {
        if !ours(s, mark) {
            return true;
        }
        if s.native().is_none() {
            return outside::take_back(s);
        }
        let Some((Some(kind), was)) =
            s.vendor.split(DOT).find_map(|w| w.strip_prefix("was ")).map(|w| (s.native(), w.to_owned()))
        else {
            return false;
        };
        s.vendor = kind.insert().vendor;
        let mut words = was.split(' ');
        let mut next = || words.next().unwrap_or_default();
        let (on, wet, sum, kept) = (next(), next(), next(), next());
        if sum.parse() == Ok(print(&s.data)) {
            let mut v = kind.values(&s.data);
            for (i, x) in kept.split(';').filter_map(|e| e.split_once('=')) {
                if let (Ok(i), Ok(x)) = (i.parse::<usize>(), x.parse()) {
                    if let Some(to) = v.get_mut(i) {
                        *to = x;
                    }
                }
            }
            s.data = native::encode(&v);
            s.enabled = s.enabled && on != "0";
            if s.wet == 1. {
                s.wet = wet.parse().unwrap_or(1.);
            }
        }
        true
    });
}
// Settings go into the effects that are there. Only what is missing is added. `moved` is
// how far the fader in front of them went.
pub fn place(slots: &mut Vec<Insert>, new: Vec<Insert>, moved: f32, made: Option<&[outside::Made]>) {
    let filled = |slots: &[Insert]| {
        slots.iter().rposition(|s| !s.path.as_os_str().is_empty()).map_or(0, |k| k + 1)
    };
    let mut homes: Vec<Option<usize>> = vec![];
    for n in &new {
        let own = n.native().and_then(job).and_then(|j| theirs(slots, j));
        homes.push(own.filter(|k| !homes.contains(&Some(*k))));
    }
    let set: Vec<usize> = homes.iter().flatten().copied().collect();
    let mut late = vec![];
    let mut trimmed = (usize::MAX, 0.);
    for (n, home) in new.iter().zip(&mut homes) {
        let Some(k) = *home else { continue };
        let mut n = n.clone();
        if n.native() == Some(Kind::Eq) {
            trimmed = (k, Kind::Eq.values(&n.data)[28]);
        }
        if n.native() == Some(Kind::Eq) && stirred(slots, k + 1, &set) {
            // The level has to change behind everything that reacts to it.
            let mut v = Kind::Eq.values(&n.data);
            let trim = std::mem::take(&mut v[28]);
            n.data = native::encode(&v);
            let mark = if ours(&n, MASTER) { MASTER } else { MIX };
            let done = if trim != 0. { lift(slots, &set, trim, mark) } else { None };
            trimmed = (done.unwrap_or(usize::MAX), trim);
            if trim != 0. && done.is_none() {
                let mut level = finished(Kind::Width, mark, &{
                    let mut w = Kind::Width.values(&[]);
                    (w[0], w[1], w[3]) = (1., 20., trim.clamp(-18., 12.));
                    w
                });
                level.name = "Level".into();
                late.push(level);
            }
        }
        if slots[k].native().is_some() {
            adopt(&mut slots[k], &n);
        } else if !outside::adopt(&mut slots[k], &n, made) {
            // It did not understand. One of ours does the work.
            *home = None;
        }
    }
    for (k, s) in slots.iter_mut().enumerate().filter(|(k, s)| !set.contains(k) && !marked(s)) {
        shift(s, moved + if k > trimmed.0 { trimmed.1 } else { 0. }, MIX);
    }
    // New effects keep the usual order around those that were there.
    let end = filled(slots);
    let mut adds: Vec<(usize, Insert)> = vec![];
    for (i, n) in new.iter().enumerate().filter(|(i, _)| homes[*i].is_none()) {
        let trims = n.native() == Some(Kind::Eq) && Kind::Eq.values(&n.data)[28] != 0.;
        let after = homes[i + 1..].iter().flatten().min().copied();
        let first = n.native() == Some(Kind::Tune);
        let after = after.filter(|_| !first).or(first.then_some(0));
        let at = after.filter(|&k| first || !trims && !stirred(slots, k, &set)).unwrap_or(end);
        adds.push((at, n.clone()));
    }
    adds.extend(late.into_iter().map(|n| (end, n)));
    adds.sort_by_key(|a| a.0);
    for (n, (at, slot)) in adds.into_iter().enumerate() {
        slots.insert(at + n, slot);
    }
    // Nothing may come behind the limiter of a master.
    let last = slots.iter().position(|s| ours(s, MASTER) && s.native() == Some(Kind::Limiter));
    if let Some(k) = last {
        let slot = slots.remove(k);
        slots.insert(filled(slots), slot);
    }
}
