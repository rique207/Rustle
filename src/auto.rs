// Auto Mix and Auto Master. Both render the busiest part of the song in the background,
// measure it and answer with ordinary fader positions and built-in effects.
use super::*;
use crate::host::{Insert, N};
use crate::native::{self, eq, shape::multi, Kind};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{
    atomic::{AtomicBool, AtomicU32},
    Arc, Mutex,
};
pub mod meter;
mod outside;
mod returns;
mod tempo;
mod reuse;
mod voices;
mod window;
use meter::*;
use reuse::{foreign, place, stirred, take_back, theirs};
pub use outside::tell as retell;
pub use window::Auto;

// Who made an effect, without the notes that are kept beside it.
pub fn maker(slot: &Insert) -> &str {
    let own = slot.vendor.split(DOT).find_map(|w| w.strip_prefix("maker "));
    own.unwrap_or_else(|| slot.vendor.split(DOT).next().unwrap_or_default())
}

// Projects store the maker of every effect, so this is how a later run finds what an
// earlier one added, even after saving. A word after the mark tells what else it changed.
const MIX: &str = "Rustle Auto Mix";
const MASTER: &str = "Rustle Auto Master";
const DOT: &str = "  ·  ";
const HEADROOM: f32 = -6.;
const LISTEN: f32 = 30.;

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Role {
    Kick,
    Snare,
    Hats,
    Percussion,
    Drums,
    Bass,
    Vocal,
    Harmony,
    Adlib,
    Lead,
    Chords,
    Effects,
    Backing,
    Other,
}
use Role::*;
pub const ROLES: [Role; 14] = [
    Kick, Snare, Hats, Percussion, Drums, Bass, Vocal, Harmony, Adlib, Lead, Chords, Effects, Backing, Other,
];
impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Kick => "Kick",
            Snare => "Snare, clap",
            Hats => "Hats, cymbals",
            Percussion => "Percussion",
            Drums => "Drum kit",
            Bass => "Bass",
            Vocal => "Lead vocal",
            Harmony => "Double, harmony",
            Adlib => "Ad-lib",
            Lead => "Lead",
            Chords => "Chords, pad",
            Effects => "Sound effect",
            Backing => "Beat",
            Other => "Other",
        }
    }
    // Loudness next to the lead vocal, in LU.
    fn place(self) -> f32 {
        match self {
            Vocal => 0.,
            Harmony => -7.,
            Adlib => -6.,
            Backing => -1.5,
            Drums => -2.,
            Kick => -3.5,
            Bass => -4.,
            Snare => -4.5,
            Lead => -4.,
            Chords => -7.5,
            Other => -8.,
            Percussion => -10.,
            Hats => -12.,
            Effects => -12.5,
        }
    }
    fn cut(self) -> f32 {
        match self {
            Kick => 28.,
            Bass | Drums => 30.,
            Vocal => 90.,
            Harmony => 130.,
            Adlib => 150.,
            Snare => 100.,
            Lead | Chords => 120.,
            Percussion | Effects => 130.,
            Hats => 260.,
            Backing | Other => 25.,
        }
    }
}

// Progress of the work in the background.
#[derive(Default)]
pub struct Job {
    done: AtomicU32,
    // Where the work itself begins.
    base: AtomicU32,
    stop: AtomicBool,
    step: Mutex<String>,
    // The plug-ins of the song are played by the one who listens, until this is set.
    heard: AtomicBool,
}
const STOPPED: &str = "Stopped";
impl Job {
    fn at(&self, u: f32) -> Result<()> {
        if self.stop.load(Relaxed) {
            return Err(STOPPED.into());
        }
        let base = f32::from_bits(self.base.load(Relaxed));
        self.done.store((base + (1. - base) * u.clamp(0., 1.)).to_bits(), Relaxed);
        Ok(())
    }
    // Starting the plug-ins of a big song is a good part of the way.
    fn loaded(&self, u: f32) -> Result<()> {
        self.base.store((0.4 * u).to_bits(), Relaxed);
        self.at(0.)
    }
    fn say(&self, text: impl Into<String>) {
        if let Ok(mut step) = self.step.lock() {
            *step = text.into();
        }
    }
}

// Plain words from the name of a track, a preset or a plug-in.
fn by_name(name: &str) -> Option<Role> {
    let plain: String = name
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect();
    let words: Vec<&str> =
        plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if words.windows(2).any(|w| w == ["bass", "drum"]) {
        return Some(Kick);
    }
    if words.windows(2).any(|w| w == ["hi", "hat"]) {
        return Some(Hats);
    }
    // Doubles and ad-libs first, because their names often hold the word voice too.
    let pair = |a: &[&str], b: &[&str]| words.windows(2).any(|w| a.contains(&w[0]) && b.contains(&w[1]));
    let any = |list: &[&str]| words.iter().any(|w| list.contains(w));
    let sings = ["vocal", "vocals", "vocais", "voice", "voices", "voz", "vozes", "vox"];
    if any(&["adlib", "adlibs"]) || pair(&["ad"], &["lib", "libs"]) {
        return Some(Adlib);
    }
    let behind = ["back", "backs", "backing", "second", "segunda", "secundaria", "secundarias", "double", "dub"];
    if any(&["dobra", "dobras", "bv", "bvs", "bgv", "bgvs", "harmony", "harmonies", "harmonia", "harmonias"])
        || any(&behind) && any(&sings)
        || any(&["double", "doubles", "backs"]) && !any(&["bass", "kick"])
    {
        return Some(Harmony);
    }
    // Whole words first, then parts that are long enough not to hide in another word.
    const LIST: [(Role, &str, &str); 11] = [
        (Vocal, "vox voz vozes vocais voices verse verso versos refrao ponte rap singer cantor cantora", "vocal voice"),
        (Backing, "instrumental playback backing karaoke beat", "instrumental playback"),
        (Kick, "bd bumbo bombo kik", "kick"),
        (Snare, "sd clp rim rimshot snap snaps caixa palma palmas", "snare clap"),
        (Percussion, "perc percs tom toms conga bongo shaker tambourine cowbell pandeiro timpani", "percuss"),
        (Hats, "hat hats hh ride crash chimbal prato pratos openhat", "hihat cymbal"),
        (Drums, "drum drums kit break breakbeat", "drums bateria"),
        (Bass, "bass sub reese 808 baixo", "bass baixo"),
        (
            Effects,
            "fx sfx rise riser sweep impact noise whoosh transition reverse efeito efeitos drone",
            "riser lifter ambien atmos",
        ),
        (
            Lead,
            "lead melody arp pluck bell bells solo hook flute sax violin whistle marimba kalimba oboe clarinet trombone horn",
            "melod pluck glocken trumpet",
        ),
        (
            Chords,
            "pad pads keys key piano organ string strings gtr harp brass choir stab stabs violao \
             guitarra teclado cordas orgao acoustic rhodes epiano",
            "chord acorde guitar piano synthpad",
        ),
    ];
    LIST.iter()
        .find(|(_, whole, parts)| {
            whole.split_whitespace().any(|w| words.contains(&w))
                || parts.split_whitespace().any(|w| plain.contains(w))
        })
        .map(|l| l.0)
}
fn by_instrument(t: &Track) -> Option<Role> {
    let slot = t.instrument.as_ref()?;
    let set = |group: &str, name: &str| match group {
        "Bass" => Some(Bass),
        "Lead" | "Pluck" | "Bell" | "Mallets" => Some(Lead),
        "Keys" | "Pad" | "Piano" | "Guitar and harp" | "Voices" | "Organ and reeds" => Some(Chords),
        "Drums" => Some(Drums),
        _ => by_name(name),
    };
    match slot.native() {
        Some(Kind::Flux) => {
            let v = Kind::Flux.values(&slot.data);
            native::PRESETS.get(v[25] as usize).and_then(|p| set(p.group, p.name))
        }
        Some(Kind::Vault) => match native::vault::patch(&slot.data) {
            Some(own) => by_name(&own.name),
            None => {
                let v = Kind::Vault.values(&slot.data);
                let at = Kind::Vault.params().iter().position(|p| p.name == "Instrument")?;
                native::shelf::SHELF.get(v[at] as usize).and_then(|m| set(m.group, m.name))
            }
        },
        _ => by_name(&slot.name),
    }
}
// How many notes usually sound together, and their average key.
fn notes(t: &Track) -> Option<(f32, f32)> {
    let mut at: Vec<f32> = vec![];
    let (mut keys, mut n) = (0., 0.);
    let used: BTreeSet<usize> =
        t.clips.iter().filter(|c| c.source.is_none()).map(|c| c.pat).collect();
    for (k, note) in used.iter().flat_map(|p| t.patterns[*p].iter().map(move |n| (*p, n))) {
        at.push(k as f32 * 4096. + (note.at * 2.).round());
        keys += note.key as f32;
        n += 1.;
    }
    at.sort_by(f32::total_cmp);
    at.dedup();
    (n > 0.).then(|| (n / at.len() as f32, keys / n))
}
fn guess(p: &Project, i: usize, sound: Option<&Reading>) -> Role {
    let t = &p.tracks[i];
    let named = by_name(&t.name)
        .or_else(|| by_instrument(t))
        .or_else(|| t.routing.parent.and_then(|j| by_name(&p.tracks[j].name)));
    let sings = |s: &Reading| {
        s.side < -20. && s.below(90.) < 0.1 && s.sharp > s.usual - 26. && s.active < 0.97
    };
    if let Some(role) = named {
        // A recording called "Hook" can be the chorus.
        let hook = role == Lead && voices::recorded(t) && sound.is_some_and(|s| sings(s) && s.hits < 3.);
        return if hook { Vocal } else { role };
    }
    if t.instrument.is_none() && t.is_channel() {
        match t.sound {
            Sound::Kick => return Kick,
            Sound::Clap => return Snare,
            Sound::Hat => return Hats,
            Sound::Bass => return Bass,
            Sound::Pluck => return Lead,
            _ => {}
        }
    }
    let Some(s) = sound.filter(|s| !s.silent()) else {
        return Other;
    };
    let low = s.below(150.);
    let bright = 1. - s.below(4000.);
    if let (Some((together, key)), true) = (notes(t), t.is_channel()) {
        return if low > 0.6 && key < 52. {
            Bass
        } else if together > 1.8 {
            Chords
        } else {
            Lead
        };
    }
    if voices::beat(p, i, s) {
        return Backing;
    }
    let hit = s.crest > 14. && s.hits > 0.4;
    if hit && low > 0.6 {
        Kick
    } else if hit && bright > 0.6 {
        Hats
    } else if hit {
        if s.hits > 3. { Percussion } else { Snare }
    } else if low > 0.7 {
        Bass
    } else if low > 0.12 && bright > 0.01 && s.side > -22. && s.seconds * s.active > 5. {
        Backing
    } else if sings(s) {
        Vocal
    } else {
        Other
    }
}

// How much each bar holds of one track, from its notes and its audio.
fn activity(p: &Project, i: usize) -> Vec<f32> {
    let t = &p.tracks[i];
    let mut bars = vec![0f32; p.bars];
    for c in t.clips.iter().filter(|c| !c.muted && c.gain > 0.) {
        let src = c.source.as_deref().unwrap_or(t);
        let audio = src.sound == Sound::Sample
            && !src.audio.is_empty()
            && (c.source.is_some() || t.instrument.is_none());
        for n in &t.patterns[c.pat] {
            let from = (c.at + n.at - c.offset).max(c.at).max(0.);
            let to = (c.at + n.at - c.offset + n.len).min(c.at + c.len);
            let mut b = (from / 16.) as usize;
            while b < p.bars && (b as f32) * 16. < to {
                let (l, r) = (from.max(b as f32 * 16.), to.min((b + 1) as f32 * 16.));
                let mut v = n.vel * c.gain * t.gain(l);
                if audio {
                    // Quiet stretches of a long recording count for less.
                    let hz = src.hz as f32 * 15. / p.bpm;
                    let at = |x: f32| {
                        let k = ((x - (c.at + n.at - c.offset)) * hz) as usize;
                        k.min(src.audio.len())
                    };
                    let [lo, hi] = if at(r) > at(l) { src.range(at(l), at(r)) } else { [0.; 2] };
                    v *= (hi.max(-lo) * 2.).min(1.);
                    bars[b] += v * (r - l) / 16.;
                } else {
                    // A short hit still fills its beat.
                    bars[b] += v * (r - l).max(2.) / 16.;
                }
                b += 1;
            }
        }
    }
    bars.iter_mut().for_each(|b| *b = b.min(1.).sqrt());
    bars
}
fn heard(p: &Project, i: usize) -> bool {
    let t = &p.tracks[i];
    !t.mute && t.routing.parent.is_none_or(|j| !p.tracks[j].mute)
}
// Start and end in sixteenths of the fullest stretch of about this many seconds.
fn busiest(p: &Project, score: &[f32], seconds: f32) -> Option<(f32, f32)> {
    let last = score.iter().rposition(|v| *v > 0.)? + 1;
    let first = score.iter().position(|v| *v > 0.)?;
    let want = ((seconds * p.bpm / 240.).round() as usize).clamp(1, last - first);
    let sum = |b: usize| score[b..b + want].iter().sum::<f32>();
    let mut best = first;
    for b in first..=last - want {
        if sum(b) > sum(best) + 0.01 {
            best = b;
        }
    }
    Some((best as f32 * 16., (best + want) as f32 * 16.))
}
fn part(p: &Project, seconds: f32) -> Option<(f32, f32)> {
    let mut score = vec![0f32; p.bars];
    for i in (0..p.tracks.len()).filter(|&i| heard(p, i)) {
        for (a, b) in score.iter_mut().zip(activity(p, i)) {
            *a += b;
        }
    }
    busiest(p, &score, seconds)
}

#[derive(Clone)]
struct Take {
    tracks: Vec<Reading>,
    // What reaches a track from others, only for those that have subtracks.
    fed: BTreeMap<usize, Reading>,
    mix: Reading,
    // The same behind the effects and the fader of the master.
    out: Reading,
    tones: Vec<[f32; 12]>,
}
fn spot(p: &Project, hz: u32, x: f32) -> u64 {
    (x as f64 * 15. * hz as f64 / p.bpm as f64) as u64
}
// One render measures every track at once, with its routing and sidechains in place.
fn listen(
    p: &Project,
    hz: u32,
    parts: &[(f32, f32)],
    job: &Job,
    range: [f32; 2],
) -> Result<Take> {
    let total: u64 = parts.iter().map(|w| spot(p, hz, w.1) - spot(p, hz, w.0)).sum();
    let mut done = 0;
    let mut out: Option<Take> = None;
    for &(a, b) in parts {
        let mut e = Engine::new(p, hz);
        e.listen_in();
        let (start, end, lag) = (spot(p, hz, a), spot(p, hz, b), e.latency as u64);
        let mut tracks: Vec<_> = p.tracks.iter().map(|_| Meter::new(hz, false)).collect();
        let mut fed: BTreeMap<_, _> = (0..p.tracks.len())
            .filter(|&i| p.has_children(i))
            .map(|i| (i, Meter::new(hz, false)))
            .collect();
        let mut mix = Meter::new(hz, true);
        let mut whole = Meter::new(hz, true);
        let mut tones: Vec<_> = p.tracks.iter().map(|_| Tones::new(hz)).collect();
        // Echoes and compressors settle before anything counts.
        let mut i = start - start.min(hz as u64 * 3 / 2);
        let mut turn = 0;
        while i < end + lag {
            let first = e.frame(i, false);
            if i >= start && i < end {
                for (k, m) in tracks.iter_mut().enumerate() {
                    m.add(e.heard(k).0);
                    tones[k].add(e.heard(k).0);
                }
                for (k, m) in &mut fed {
                    m.add(e.heard(*k).1);
                }
                done += N as u64;
            }
            if i >= start + lag {
                mix.add(e.mixed().0);
                let mut now = [first; N];
                for (k, f) in now.iter_mut().enumerate().skip(1) {
                    *f = e.frame(i + k as u64, false);
                }
                whole.add(&now);
            }
            i += N as u64;
            turn += 1;
            if turn % 24 == 0 {
                let u = done as f32 / total.max(1) as f32;
                job.at(range[0] + (range[1] - range[0]) * u)?;
            }
        }
        let tracks: Vec<_> = tracks.into_iter().map(Meter::finish).collect();
        let tones: Vec<_> = tones.into_iter().map(Tones::finish).collect();
        match &mut out {
            None => {
                out = Some(Take {
                    tracks,
                    fed: fed.into_iter().map(|(i, m)| (i, m.finish())).collect(),
                    mix: mix.finish(),
                    out: whole.finish(),
                    tones,
                })
            }
            // The other parts are there for tracks that rest in the first one.
            Some(all) => {
                for (old, new) in all.tracks.iter_mut().zip(tracks) {
                    if old.silent() {
                        *old = new;
                    }
                }
                for (old, new) in all.tones.iter_mut().flatten().zip(tones.iter().flatten()) {
                    *old += new;
                }
            }
        }
    }
    out.ok_or_else(|| EMPTY.into())
}
// What can be read off a part of the song, for someone who cannot hear it.
pub fn inspect(p: &Project, span: Option<(f32, f32)>, every: bool) -> Result<serde_json::Value> {
    use serde_json::{json, Value};
    let (a, b) = span.or_else(|| part(p, LISTEN)).ok_or(EMPTY)?;
    let mut work = p.clone();
    // Solo belongs to what is heard here.
    let solo: Vec<bool> = work.tracks.iter().map(|t| t.solo).collect();
    work = offline_for(&work, 48000, false, &|_| Ok(()))?;
    for (t, on) in work.tracks.iter_mut().zip(solo) {
        t.solo = on;
    }
    let take = listen(&work, 48000, &[(a, b)], &Job::default(), [0., 1.])?;
    let one = |v: f32| (v as f64 * 10.).round() / 10.;
    let read = |r: &Reading| {
        if r.silent() {
            return json!("silent");
        }
        // Next to the loudest range, which is zero.
        const PARTS: [(&str, f32, f32); 7] = [
            ("sub 20-60", 20., 60.), ("bass 60-150", 60., 150.), ("low mids 150-400", 150., 400.), ("mids 400-1500", 400., 1500.),
            ("presence 1.5-5k", 1500., 5000.), ("highs 5-10k", 5000., 10000.), ("air 10-20k", 10000., 20000.),
        ];
        let sums = PARTS.map(|(_, lo, hi)| {
            let inside = (0..BANDS).filter(|k| (lo..hi).contains(&center(*k)));
            10. * inside.map(|k| 10f64.powf(r.bands[k] as f64 / 10.)).sum::<f64>().max(1e-20).log10()
        });
        let top = sums.iter().fold(-200f64, |a, b| a.max(*b));
        let tone: serde_json::Map<String, Value> =
            PARTS.iter().zip(sums).map(|(p, v)| (p.0.into(), one((v - top) as f32).into())).collect();
        json!({
            "lufs": one(r.lufs), "peak_db": one(r.peak), "crest_db": one(r.crest), "loudness_range": one(r.range),
            "stereo_match": (r.match_lr as f64 * 100.).round() / 100., "side_to_mid_db": one(r.side), "tone_db": tone,
        })
    };
    let mut out = json!({"from": a, "to": b, "seconds": one((b - a) * 15. / p.bpm), "mix": read(&take.out)});
    if take.out.peak > 0. {
        out["warning"] = "The mix goes over 0 dB and will distort. Lower the master or the tracks.".into();
    }
    if every {
        let list = take.tracks.iter().enumerate().map(|(i, r)| {
            let mut r = r.clone();
            // Tracks that only collect others are measured by what comes in.
            if let Some(f) = take.fed.get(&i).filter(|_| r.silent()) {
                r = f.clone();
            }
            json!({"number": i + 1, "name": p.tracks[i].name, "sound": read(&r)})
        });
        out["tracks"] = list.collect();
    }
    Ok(out)
}
const EMPTY: &str = "Nothing plays in this song yet. Add some notes or audio first.";

fn ours(slot: &Insert, mark: &str) -> bool {
    slot.vendor.starts_with(mark)
}
fn remark<'a>(slot: &'a Insert, word: &str) -> Option<&'a str> {
    let rest = slot.vendor.strip_prefix(MIX)?;
    rest.split(DOT).find_map(|w| w.strip_prefix(word)?.strip_prefix(' '))
}
fn follows(slot: &Insert) -> bool {
    slot.native()
        .and_then(|k| Some(k.values(&slot.data)[k.sidechain()?] > 0.5))
        .unwrap_or(false)
}
// Takes back what an earlier run added to a track. The fader needs no memory, because
// every run sets it to a loudness and not by an amount.
fn strip(p: &mut Project, i: usize) {
    if returns::is(&p.tracks[i]) {
        return;
    }
    returns::cut(p, i);
    let t = &mut p.tracks[i];
    let pan = t.inserts.iter().find_map(|s| remark(s, "pan")?.parse::<f32>().ok());
    if pan.is_some_and(|v| (v - t.pan).abs() < 0.002) {
        t.pan = 0.;
    }
    let keys: Vec<String> =
        t.inserts.iter().filter_map(|s| Some(remark(s, "key")?.to_owned())).collect();
    take_back(&mut t.inserts, MIX);
    // An effect of the user may follow the same track.
    if keys.is_empty() || t.inserts.iter().any(follows) {
        return;
    }
    let drives = |t: &Track| t.routing.sends.iter().any(|e| e.0 == i && e.2);
    let known = p.tracks.iter().any(|t| drives(t) && keys.contains(&t.name));
    for t in &mut p.tracks {
        if !known || keys.contains(&t.name) {
            t.routing.sends.retain(|e| e.0 != i || !e.2);
        }
    }
}
fn slot(kind: Kind, mark: &str, set: &[(usize, f32)]) -> Insert {
    let mut v = kind.values(&[]);
    for &(i, x) in set {
        let p = &kind.params()[i];
        v[i] = x.clamp(p.min, p.max);
    }
    finished(kind, mark, &v)
}
fn finished(kind: Kind, mark: &str, v: &[f32]) -> Insert {
    let mut slot = kind.insert();
    slot.data = native::encode(v);
    slot.vendor = mark.into();
    slot
}
fn gain(db: f32) -> f32 {
    10f32.powf(db * 0.05)
}

// What happens to one track.
#[derive(Clone)]
struct Edit {
    track: usize,
    level: f32,
    pan: f32,
    // How far the fader went, in dB.
    moved: f32,
    slots: Vec<Insert>,
    // The track that ducks this one.
    key: Option<usize>,
    // Spaces that hear this track, and how much of it.
    sends: Vec<(usize, f32)>,
    // Settings of plug-ins of other makers, once they are found.
    made: Option<Vec<outside::Made>>,
}
impl Edit {
    fn apply(&self, p: &mut Project) {
        strip(p, self.track);
        let t = &mut p.tracks[self.track];
        t.level = self.level;
        t.pan = self.pan;
        place(&mut t.inserts, self.slots.clone(), self.moved, self.made.as_deref());
        if let Some(key) = self.key {
            p.route(key, self.track, 3);
        }
        for &(k, amount) in &self.sends {
            returns::send(p, self.track, k, amount);
        }
    }
}
#[derive(Clone)]
struct Row {
    track: usize,
    name: String,
    role: Role,
    before: f32,
    after: f32,
    text: String,
    // Tracks that only collect others, or that never play, are shown but not changed.
    idle: bool,
}
struct Outcome {
    tempo: tempo::Tempo,
    part: (f32, f32),
    before: [f32; 2],
    after: [f32; 2],
    rows: Vec<Row>,
    edits: Vec<Edit>,
    master: Option<Vec<Insert>>,
    made: Vec<outside::Made>,
    // Plug-ins of the user that take over from built-in effects.
    swaps: Vec<outside::Swap>,
    lines: Vec<String>,
    warn: Option<String>,
}

#[derive(Clone, Default)]
struct Wishes {
    roles: BTreeMap<usize, Role>,
    skip: BTreeSet<usize>,
    keep_pan: bool,
    keep_tone: bool,
    keep_space: bool,
    keep_tune: bool,
    keep_tempo: bool,
    // Half or double of what was found, when chosen by hand.
    bpm: Option<f32>,
    // Chosen by hand. Otherwise it is found by listening.
    key: Option<voices::Tonality>,
    style: usize,
    // Effects of other makers on this computer, when they come before the built-in ones.
    plugs: Vec<std::path::PathBuf>,
    // Play the tracks through the plug-ins that run already.
    lend: bool,
    keep_plain: bool,
    // The rate of the song outside of this run. Zero is the same.
    rate: u32,
}

#[derive(PartialEq, Clone, Copy)]
enum Unit {
    Alone,
    // Handled as one sound together with its subtracks.
    Whole,
    // Only collects tracks that are handled one by one.
    Group,
    Inside,
}
fn units(p: &Project) -> Vec<Unit> {
    let mut out = vec![Unit::Alone; p.tracks.len()];
    for (i, t) in p.tracks.iter().enumerate() {
        let own = by_name(&t.name);
        let mut inside = (0..p.tracks.len()).filter(|&c| p.tracks[c].routing.parent == Some(i));
        if p.has_children(i) {
            // Takes of one voice belong together. Kick and snare in a folder do not.
            // Voices in a folder are told apart one by one.
            let many = own == Some(Vocal) && t.clips.is_empty();
            let same = own.is_some()
                && !many
                && inside.all(|c| by_name(&p.tracks[c].name).is_none_or(|r| Some(r) == own));
            out[i] = if same { Unit::Whole } else { Unit::Group };
        } else if t.clips.is_empty()
            && p.tracks.iter().any(|o| o.routing.sends.iter().any(|e| e.0 == i && !e.2))
        {
            out[i] = Unit::Group;
        }
    }
    for (i, t) in p.tracks.iter().enumerate() {
        if t.routing.parent.is_some_and(|j| out[j] == Unit::Whole) {
            out[i] = Unit::Inside;
        }
    }
    out
}
// Copy for the background: no solo, no master effects and no link to the open editors.
#[cfg(test)]
fn offline(p: &Project, hz: u32) -> Result<Project> {
    offline_for(p, hz, false, &|_| Ok(()))
}
fn offline_for(p: &Project, hz: u32, lend: bool, told: &dyn Fn(f32) -> Result<()>) -> Result<Project> {
    let mut p = p.clone();
    for t in p.tracks.iter_mut().chain([&mut p.bus]) {
        t.solo = false;
        for s in t.instrument.iter_mut().chain(&mut t.inserts) {
            s.scope = Default::default();
        }
    }
    p.offline_told(hz, lend, told)
}

struct Plan {
    i: usize,
    role: Role,
    fixed: bool,
    // Loudness wanted next to the others, and the change that gets there.
    goal: f32,
    gain: f32,
    // Change on the way through a folder.
    way: f32,
    // The fader stays and the level is set behind the effects of the user.
    behind: bool,
    pan: Option<f32>,
    eq: Vec<f32>,
    // How much the equalizer changes the level by itself.
    tone: f32,
    squeeze: Option<(Kind, f32)>,
    soften: bool,
    duck: Option<(usize, f32)>,
    echo: f32,
    room: Option<[f32; 3]>,
    tune: Option<voices::Tonality>,
    text: Vec<String>,
}
impl Plan {
    // The compressor and de-esser of the user that get new settings.
    fn set(&self, t: &Track) -> Vec<usize> {
        let level = self.squeeze.is_some() || self.duck.is_some();
        [(level, reuse::Job::Level), (self.soften, reuse::Job::Sibilance)]
            .into_iter()
            .filter(|u| u.0)
            .filter_map(|u| theirs(&t.inserts, u.1))
            .collect()
    }
}
fn bell(v: &mut [f32], band: usize, shape: f32, hz: f32, gain: f32, q: f32) {
    let c = eq::core(band);
    v[c..c + 4].copy_from_slice(&[shape, hz, gain, q]);
}
fn hertz(hz: f32) -> String {
    if hz >= 1000. {
        format!("{:.1} kHz", hz / 1000.)
    } else {
        format!("{hz:.0} Hz")
    }
}
fn wet(t: &Track) -> bool {
    let synth = t.instrument.as_ref().is_some_and(|s| match s.native() {
        Some(k @ (Kind::Flux | Kind::Vault)) => {
            let at = k.params().iter().position(|p| p.name == "Reverb");
            at.is_some_and(|at| k.values(&s.data)[at] > 0.15)
        }
        _ => false,
    });
    synth
        || t.room > 0.
        || t.inserts.iter().any(|s| {
            let name = s.name.to_lowercase();
            // The reverb of Rustle can be set up, others are left alone.
            s.enabled
                && s.native() != Some(Kind::Reverb)
                && outside::job(s).is_none()
                && ["verb", "hall", "plate", "space", "valhalla"].iter().any(|w| name.contains(w))
        })
}
// Effects whose sound depends on how hard they are driven.
fn reacts(s: &Insert) -> bool {
    use Kind::*;
    use reuse::Job;
    if let Some(Job::Tone | Job::Room | Job::Echo | Job::Tune) = outside::job(s) {
        return false;
    }
    let even = [Eq, Reverb, Delay, Chorus, Width, Phaser, Warp, Tune];
    let on = s.enabled && s.wet > 0. && !s.path.as_os_str().is_empty() && !ours(s, MIX);
    on && !s.native().is_some_and(|k| even.contains(&k))
}
fn moving(t: &Track, lane: &str) -> bool {
    t.native.lanes.iter().any(|l| l.0 == lane && !l.3.is_empty())
}

fn plan(p: &Project, take: &Take, kinds: &[Unit], wishes: &Wishes) -> Vec<Plan> {
    let mut plans: Vec<Plan> = (0..p.tracks.len())
        .filter(|&i| matches!(kinds[i], Unit::Alone | Unit::Whole))
        .filter(|&i| heard(p, i) && !take.tracks[i].silent())
        .map(|i| {
            let s = &take.tracks[i];
            let role = wishes.roles.get(&i).copied().unwrap_or_else(|| guess(p, i, Some(s)));
            let t = &p.tracks[i];
            let way = t.routing.parent.map_or(0., |j| match take.fed.get(&j) {
                Some(fed) if p.tracks[j].clips.is_empty() && !fed.silent() => {
                    (take.tracks[j].lufs - fed.lufs).clamp(-24., 24.)
                }
                _ => 20. * p.tracks[j].level.max(1e-3).log10(),
            });
            Plan {
                i,
                role,
                fixed: wishes.skip.contains(&i),
                goal: role.place(),
                gain: 0.,
                way,
                behind: false,
                pan: None,
                eq: Kind::Eq.values(&[]),
                tone: 0.,
                squeeze: None,
                soften: false,
                duck: None,
                echo: 0.,
                room: None,
                tune: None,
                text: vec![],
            }
        })
        .collect();
    set_voices(&mut plans, p, take, wishes);
    set_goals(&mut plans);
    if !wishes.keep_tune {
        set_tune(&mut plans, p, take, wishes);
    }
    if !wishes.keep_pan {
        set_pans(&mut plans, p, take);
    }
    if !wishes.keep_tone {
        set_tone(&mut plans, take);
        set_dynamics(&mut plans, p, take);
    }
    for q in &mut plans {
        // What is set up here follows the fader. Everything else must not notice it.
        let t = &p.tracks[q.i];
        q.behind = stirred(&t.inserts, 0, &q.set(t)) || moving(t, "Volume");
    }
    if !wishes.keep_space {
        set_space(&mut plans, p);
    }
    for q in plans.iter_mut().filter(|q| p.tracks[q.i].bypass) {
        // With the effects switched off nothing but the fader and the pan would be heard.
        q.eq = Kind::Eq.values(&[]);
        (q.tone, q.squeeze, q.soften, q.duck) = (0., None, false, None);
        (q.echo, q.room, q.behind, q.tune) = (0., None, false, None);
        q.text = vec!["its effects are switched off".into()];
        q.text.extend(q.pan.map(|v| format!("panned {:.0}%", v.abs() * 100.)));
    }
    plans
}
// Roles of the voices next to each other. What the user or the name says stays.
fn set_voices(plans: &mut [Plan], p: &Project, take: &Take, wishes: &Wishes) {
    let voice = |q: &&Plan| matches!(q.role, Vocal | Harmony | Adlib);
    let front = ["lead", "main", "principal", "lider"];
    let known = plans
        .iter()
        .filter(voice)
        .filter(|q| {
            let name = p.tracks[q.i].name.to_lowercase();
            wishes.roles.contains_key(&q.i)
                || q.role != Vocal
                || name.split(|c: char| !c.is_alphanumeric()).any(|w| front.contains(&w))
        })
        .map(|q| (q.i, q.role))
        .collect();
    let all: Vec<_> = plans.iter().filter(voice).map(|q| (q.i, take.tracks[q.i].lufs)).collect();
    let found = voices::sort(p, &all, &known);
    for q in plans {
        if let Some(role) = found.get(&q.i) {
            (q.role, q.goal) = (*role, role.place());
        }
    }
}
fn set_tune(plans: &mut [Plan], p: &Project, take: &Take, wishes: &Wishes) {
    let fits = |q: &Plan| {
        // Two voices at once cannot be tuned together.
        let t = &p.tracks[q.i];
        matches!(q.role, Vocal | Harmony | Adlib) && voices::recorded(t) && !p.has_children(q.i)
            && !foreign(&t.inserts, reuse::Job::Tune)
    };
    if !plans.iter().any(|q| fits(q)) {
        return;
    }
    let key = wishes.key.or_else(|| voices::key(p, plans, take));
    for q in plans.iter_mut().filter(|q| fits(q)) {
        q.tune = key;
        q.text.push(match key {
            Some(k) => format!("autotune in {}", k.name()),
            None => "no autotune, the key is not clear".into(),
        });
    }
}
fn set_goals(plans: &mut [Plan]) {
    let count = |role: Role| plans.iter().filter(|q| q.role == role).count() as f32;
    let front = plans.iter().any(|q| q.role == Vocal);
    let crowd: BTreeMap<Role, f32> = ROLES
        .iter()
        .map(|r| (*r, 7. * count(*r).max(1.).log10()))
        .collect();
    for q in plans {
        match q.role {
            Vocal | Backing => {}
            role => q.goal -= crowd[&role],
        }
        if q.role == Lead && !front {
            q.goal += 1.5;
        }
    }
}
fn set_pans(plans: &mut [Plan], p: &Project, take: &Take) {
    let front = plans.iter().any(|q| q.role == Vocal);
    let free = |q: &Plan| {
        let t = &p.tracks[q.i];
        // Turning a wide sound to one side would only lose the other side.
        !q.fixed && t.pan.abs() < 0.01 && !moving(t, "Pan") && take.tracks[q.i].match_lr > 0.8
    };
    let amount = |role: Role| match role {
        Hats => 0.2,
        Percussion => 0.3,
        Chords => 0.22,
        Lead if front => 0.12,
        Other | Effects => 0.18,
        Harmony => 0.35,
        Adlib => 0.25,
        _ => 0.,
    };
    let melodic = |role: Role| matches!(role, Chords | Lead | Other);
    let partners = plans.iter().filter(|q| melodic(q.role) && free(q) && amount(q.role) > 0.).count();
    let doubles = plans.iter().filter(|q| q.role == Harmony && free(q)).count();
    // Loud ones choose first, and each goes to the lighter side.
    let mut order: Vec<usize> = (0..plans.len()).collect();
    order.sort_by(|a, b| plans[*b].goal.total_cmp(&plans[*a].goal));
    let mut lean = 0f64;
    for k in order {
        let (role, goal) = (plans[k].role, plans[k].goal);
        let far = amount(role);
        // A single chord part has nothing to balance it on the other side.
        let alone = melodic(role) && partners < 2 || role == Harmony && doubles < 2;
        if far == 0. || !free(&plans[k]) || alone {
            continue;
        }
        let side = if lean > 0. { -1. } else { 1. };
        lean += side as f64 * power(goal) * far as f64;
        plans[k].pan = Some(side * far);
        plans[k].text.push(format!(
            "panned {:.0}% {}",
            far * 100.,
            if side < 0. { "left" } else { "right" }
        ));
    }
}
fn set_tone(plans: &mut [Plan], take: &Take) {
    // Spectrum of every track at the level it is going to have.
    let mut bands: Vec<[f32; BANDS]> = plans
        .iter()
        .map(|q| {
            let s = &take.tracks[q.i];
            s.bands.map(|b| b + q.goal - s.lufs - q.way)
        })
        .collect();
    let find = |role: Role| {
        (0..plans.len())
            .filter(|&k| plans[k].role == role)
            .max_by(|a, b| plans[*a].goal.total_cmp(&plans[*b].goal))
    };
    let (kick, bass) = (find(Kick).or(find(Drums)), find(Bass));
    let focus = find(Vocal).or(find(Lead));
    let front = focus.map(|k| (plans[k].i, bands[k]));

    // Low mids of the whole mix next to what is around them.
    let sum: [f32; BANDS] =
        std::array::from_fn(|b| decibels(bands.iter().map(|v| power(v[b])).sum()));
    let around = (near(&sum, 80., 125.) + near(&sum, 800., 1600.)) * 0.5;
    let mud = near(&sum, 250., 400.) - around;
    let thick = (12..16).map(|b| (b, sum[b])).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0;

    for k in 0..plans.len() {
        let role = plans[k].role;
        let s = &take.tracks[plans[k].i];
        let mut v = plans[k].eq.clone();
        let mut text = vec![];

        // Never cut into what the sound is made of, unless something else owns the lows.
        let low = role.cut();
        let owned = bass.is_some_and(|b| b != k) || kick.is_some_and(|b| b != k);
        let share = match role {
            Chords | Lead | Other if owned => 0.2,
            Backing => 0.,
            _ => 0.04,
        };
        let safe = (0..BANDS).map(center).take_while(|hz| s.below(*hz * 1.12) <= share).last();
        let low = low.min(safe.unwrap_or(0.) * 0.9);
        if low >= 24. {
            bell(&mut v, 0, 3., low, 0., 0.7);
            if low >= 45. {
                text.push(format!("low cut at {}", hertz(low)));
            }
        }
        let heavy = matches!(role, Chords | Other | Lead | Backing | Vocal | Harmony | Adlib);
        if mud > 1. && heavy && bands[k][thick] > sum[thick] - 7. {
            let cut = (mud * 0.6).clamp(1., 3.) * if role == Vocal { 0.6 } else { 1. };
            bell(&mut v, 2, 0., center(thick), -cut, 1.);
            text.push(format!("{cut:.1} dB less at {} to clear the low mids", hertz(center(thick))));
        } else if role == Kick {
            let body = s.bands[s.loudest(40., 125.)];
            if near(&s.bands, 250., 500.) > body - 11. {
                bell(&mut v, 2, 0., 340., -2.5, 1.);
                text.push("2.5 dB less at 340 Hz, where it sounds like a box".into());
            }
        }
        if let (Bass, Some(b)) = (role, kick) {
            let drum = &take.tracks[plans[b].i];
            let at = drum.loudest(40., 110.);
            let own = s.loudest(30., 160.);
            if at.abs_diff(own) > 1 && s.bands[at] > s.bands[own] - 12. {
                bell(&mut v, 3, 0., center(at), -2., 1.4);
                text.push(format!("2.0 dB less at {} for the kick", hertz(center(at))));
            }
        }
        if let Some((i, lead)) = front.filter(|f| f.0 != plans[k].i) {
            let cover = matches!(role, Chords | Other | Backing | Lead | Percussion | Harmony);
            let over = |b: usize| (bands[k][b] - lead[b] + 4.).min(12.);
            let worst = (17..25)
                .filter(|&b| lead[b] > near(&lead, 300., 4000.) - 12.)
                .max_by(|a, b| over(*a).total_cmp(&over(*b)));
            if let Some(b) = worst.filter(|&b| cover && over(b) > 0.) {
                let cut = (1. + over(b) * 0.3).min(3.);
                bell(&mut v, 4, 0., center(b), -cut, 0.9);
                let name = plans.iter().find(|q| q.i == i).map_or("", |q| q.role.name());
                text.push(format!(
                    "{cut:.1} dB less at {} to leave room for the {}",
                    hertz(center(b)),
                    name.to_lowercase()
                ));
            }
        }
        let edge = near(&s.bands, 2500., 4000.)
            - decibels((power(near(&s.bands, 1000., 1600.)) + power(near(&s.bands, 6300., 8000.))) * 0.5);
        if matches!(role, Vocal | Harmony | Adlib | Lead | Snare | Hats | Percussion) && edge > 4. {
            let cut = (1. + (edge - 4.) * 0.4).min(3.);
            bell(&mut v, 5, 0., 3200., -cut, 1.2);
            text.push(format!("{cut:.1} dB less at 3.2 kHz, it was harsh"));
        }
        if role == Vocal {
            let air = near(&s.bands, 8000., 12500.) - near(&s.bands, 1000., 3000.);
            if (-42. ..-20.).contains(&air) {
                bell(&mut v, 6, 2., 10000., 2., 0.7);
                text.push("2.0 dB more air".into());
            }
        }
        let shaped = std::array::from_fn(|b| {
            s.bands[b] + eq::curve(&v, &[0.; eq::BANDS], center(b), 48000.)
        });
        let all = |v: &[f32; BANDS]| decibels(v.iter().map(|b| power(*b)).sum());
        plans[k].tone = all(&shaped) - all(&s.bands);
        bands[k] = shaped;
        plans[k].eq = v;
        plans[k].text.extend(text);
    }
}
fn set_dynamics(plans: &mut [Plan], p: &Project, take: &Take) {
    let drum = plans
        .iter()
        .filter(|q| q.role == Kick)
        .max_by(|a, b| a.goal.total_cmp(&b.goal))
        .map(|q| q.i);
    let sung = |q: &&Plan| take.tracks[q.i].active * take.tracks[q.i].seconds;
    let voice = plans
        .iter()
        .filter(|q| q.role == Vocal)
        .max_by(|a, b| sung(a).total_cmp(&sung(b)))
        .map(|q| q.i);
    for q in plans {
        let s = &take.tracks[q.i];
        // How far the peaks stand out, and how uneven the loudness is.
        let (kind, cut) = match q.role {
            Harmony | Adlib => (Kind::Opto, 2.5 + (s.range - 3.).max(0.) * 0.5),
            Vocal => (Kind::Opto, 1.5 + (s.range - 3.).max(0.) * 0.5 + (s.crest - 14.).max(0.) * 0.4),
            Bass => (Kind::Compressor, (s.range - 2.).max(0.) * 0.7 + (s.crest - 10.).max(0.) * 0.6),
            Lead => (Kind::Compressor, (s.range - 7.).max(0.) * 0.4 + (s.crest - 16.).max(0.) * 0.5),
            Snare | Kick => (Kind::Compressor, (s.crest - 19.).max(0.) * 0.5),
            Percussion => (Kind::Compressor, (s.crest - 18.).max(0.) * 0.5),
            Drums => (Kind::Glue, 1. + (s.crest - 14.).max(0.) * 0.3),
            Chords => (Kind::Glue, (s.crest - 14.).max(0.) * 0.4),
            _ => (Kind::Glue, 0.),
        };
        let slots = &p.tracks[q.i].inserts;
        let own = theirs(slots, reuse::Job::Level);
        let kind = own.and_then(|k| slots[k].native()).unwrap_or(kind);
        let taken = own.is_none()
            && (foreign(slots, reuse::Job::Level)
                || slots.iter().any(|x| {
                    x.enabled && x.native().and_then(reuse::job) == Some(reuse::Job::Level)
                }));
        if cut > 1. && !taken {
            let cut = cut.min(if matches!(q.role, Vocal | Harmony | Adlib) { 6. } else { 4. });
            q.squeeze = Some((kind, cut));
            q.text.push(format!("evened out by about {cut:.0} dB"));
        }
        if matches!(q.role, Vocal | Harmony | Adlib) && s.sharp > s.usual - 17. && !foreign(slots, reuse::Job::Sibilance) {
            q.soften = true;
            q.text.push("softer S sounds".into());
        }
        // The bass makes way for the kick, a finished beat for the voice.
        let front = match q.role {
            Bass => drum,
            Backing => voice,
            _ => None,
        };
        let Some(d) = front else {
            continue;
        };
        let depth = if q.role == Bass { 4. } else { 2. };
        // A sidechain that is already there has its reasons.
        let keyed = p.tracks.iter().any(|t| t.routing.sends.iter().any(|e| e.0 == q.i && e.2));
        // One compressor of the user does one of the two jobs, and never gets company.
        let free = match own {
            Some(k) => q.squeeze.is_none() && slots[k].native() == Some(Kind::Compressor),
            None => !taken,
        };
        if free && !keyed && (q.role == Backing || take.tracks[d].hits > 0.2) && p.clone().route(d, q.i, 3) {
            q.duck = Some((d, depth));
            q.text.push(format!("steps back {depth:.0} dB under {}", p.tracks[d].name));
        }
    }
}
fn set_space(plans: &mut [Plan], p: &Project) {
    let front = plans.iter().any(|q| q.role == Vocal);
    for q in plans {
        let t = &p.tracks[q.i];
        if wet(t) || returns::wet(p, q.i) {
            continue;
        }
        // Kind of room, seconds and amount.
        q.room = match q.role {
            Vocal => Some([2., 1.5, 0.13]),
            Harmony => Some([2., 1.8, 0.18]),
            Adlib => Some([2., 2.2, 0.2]),
            Snare => Some([0., 0.7, 0.1]),
            Percussion => Some([0., 0.8, 0.09]),
            Lead => Some([2., 1.8, 0.13]),
            Chords => Some([3., 2.2, 0.12]),
            _ => None,
        };
        let echoes = t.echo > 0. || foreign(&t.inserts, reuse::Job::Echo);
        if !echoes && (q.role == Vocal || q.role == Lead && !front) {
            q.echo = 0.08;
        }
        if !echoes && q.role == Adlib {
            q.echo = 0.14;
        }
        if let Some([_, _, amount]) = q.room {
            q.text.push(format!(
                "{:.0}% reverb{}",
                amount * 100.,
                if q.echo > 0. { " and a quiet echo" } else { "" }
            ));
        }
    }
}
fn edit(q: &Plan, plans: &[Plan], p: &Project, take: &Take) -> Edit {
    let t = &p.tracks[q.i];
    let level = if q.behind { t.level } else { (t.level * gain(q.gain)).clamp(0.002, 1.5) };
    let moved = 20. * (level / t.level.max(1e-6)).log10();
    // What the fader cannot do is done behind it.
    let trim = (q.gain - moved).clamp(-18., 18.);
    let trim = if trim.abs() < 0.05 { 0. } else { trim };
    let change = moved + trim + q.tone;
    let s = &take.tracks[q.i];
    // A compressor in front of the trim hears the level without it.
    let set = q.set(t);
    let tone = theirs(&t.inserts, reuse::Job::Tone).filter(|&k| !stirred(&t.inserts, k + 1, &set));
    let first = set.iter().min().is_some_and(|&c| tone.is_none_or(|k| k > c));
    let change = if first { change - trim } else { change };
    let hot = s.usual + change;

    let mut slots = vec![];
    let mut v = q.eq.clone();
    v[28] = trim;
    let mark = match q.pan {
        Some(pan) => format!("{MIX}{DOT}pan {pan:.3}"),
        None => MIX.into(),
    };
    if let Some(key) = q.tune {
        let mut set = key.set();
        set.push((native::tune::RETUNE, if q.role == Vocal { 25. } else { 15. }));
        slots.push(slot(Kind::Tune, MIX, &set));
    }
    if v != Kind::Eq.values(&[]) || q.pan.is_some() {
        slots.push(finished(Kind::Eq, &mark, &v));
    }
    if q.soften {
        let threshold = s.sharp + change - 4.;
        slots.push(slot(Kind::Deess, MIX, &[(0, 6000.), (1, threshold), (2, 6.)]));
    }
    match q.squeeze {
        Some((Kind::Opto, cut)) => {
            let threshold = hot - cut * 1.5 - 2.;
            slots.push(slot(Kind::Opto, MIX, &[(0, (-4. - threshold) / 38.), (1, 0.), (3, 0.15)]));
        }
        Some((Kind::Glue, cut)) => {
            slots.push(slot(Kind::Glue, MIX, &[(0, hot - cut * 2.), (2, 5.), (3, 4.)]));
        }
        // Its threshold is fixed, so the input decides and the output takes it back.
        Some((Kind::Fet, cut)) => {
            let push = (cut / 0.75 - 18. - hot).clamp(-12., 36.);
            slots.push(slot(Kind::Fet, MIX, &[(0, push), (1, -push), (2, 0.8), (3, 200.)]));
        }
        Some((_, cut)) => {
            let [ratio, attack, release] = match q.role {
                Bass => [4., 12., 140.],
                Kick | Snare | Percussion => [3., 20., 90.],
                _ => [2.5, 15., 160.],
            };
            let threshold = hot - cut / (1. - 1. / ratio);
            let set = [(0, threshold), (1, ratio), (2, attack), (3, release)];
            slots.push(slot(Kind::Compressor, MIX, &set));
        }
        None => {}
    }
    if let Some((d, depth)) = q.duck {
        let drum = plans.iter().find(|o| o.i == d);
        let shift = drum.map_or(0., |o| {
            if o.fixed { 0. } else { o.gain + o.tone - o.squeeze.map_or(0., |s| s.1) }
        });
        let threshold = take.tracks[d].usual + shift - depth / 0.75;
        let beat = (7000. / p.bpm).clamp(50., 130.);
        // Under a voice it has to be smooth enough not to be noticed.
        let [attack, release] = if q.role == Bass { [3., beat] } else { [20., 220.] };
        let set = [(0, threshold), (1, 4.), (2, attack), (3, release), (6, 1.)];
        let mark = format!("{MIX}{DOT}key {}", p.tracks[d].name);
        slots.push(slot(Kind::Compressor, &mark, &set));
    }
    let has = |j| theirs(&t.inserts, j).is_some();
    let sung = matches!(q.role, Vocal | Harmony | Adlib);
    let mut sends = vec![];
    if q.echo > 0. && !has(reuse::Job::Echo) {
        sends.push((2, q.echo));
    } else if q.echo > 0. {
        let set = [(0, 7.), (1, 0.25), (3, 350.), (4, 4500.), (6, q.echo), (15, 0.6)];
        slots.push(slot(Kind::Delay, MIX, &set));
    }
    if let Some([_, _, amount]) = q.room.filter(|_| !has(reuse::Job::Room)) {
        sends.push((if sung { 0 } else { 1 }, amount));
    } else if let Some([mode, decay, amount]) = q.room {
        let set = [(7, mode), (0, 0.6), (1, decay), (2, 20.), (3, 7500.), (4, 260.), (6, amount)];
        slots.push(slot(Kind::Reverb, MIX, &set));
    }
    Edit {
        track: q.i,
        level,
        moved: if q.behind { 0. } else { moved },
        pan: q.pan.unwrap_or(t.pan),
        slots,
        key: q.duck.map(|d| d.0),
        sends,
        made: None,
    }
}

fn mix(p: &Project, wishes: &Wishes, hz: u32, seconds: f32, job: &Job) -> Result<Outcome> {
    job.say("Finding the tempo");
    let mut song = p.clone();
    let tempo = tempo::set(&mut song, wishes);
    // A track that is left out keeps what an earlier run gave it.
    for i in (0..song.tracks.len()).filter(|i| !wishes.skip.contains(i)) {
        strip(&mut song, i);
    }
    let main = part(&song, seconds).ok_or(EMPTY)?;
    let kinds = units(&song);
    // Tracks that rest in the main part get a few seconds of their own.
    let mut parts = vec![main];
    let bars = |w: (f32, f32)| (w.0 / 16.) as usize..(w.1 / 16.) as usize;
    for i in (0..song.tracks.len()).filter(|&i| heard(&song, i)) {
        let own = activity(&song, i);
        let sounds = |w: &(f32, f32)| own[bars(*w)].iter().any(|v| *v > 0.05);
        if parts.len() < 5 && !parts.iter().any(sounds) {
            parts.extend(busiest(&song, &own, 8.));
        }
    }
    job.say("Loading instruments and effects");
    job.at(0.)?;
    let mut work = song.clone();
    let off = outside::wake(&mut work);
    let mut work = offline_for(&work, hz, false, &|u| job.loaded(u))?;
    for (i, k) in off {
        if let Some(t) = work.tracks.get_mut(i) {
            t.inserts[k].enabled = false;
        }
    }
    work.bus.bypass = true;
    job.say("Measuring every track");
    // Compressors that may get new settings are measured without their old ones.
    let mut rest = vec![];
    for i in (0..song.tracks.len()).filter(|i| !wishes.skip.contains(i) && !wishes.keep_tone) {
        let slots = &song.tracks[i].inserts;
        if matches!(kinds[i], Unit::Alone | Unit::Whole) && !song.tracks[i].bypass {
            // Echoes and rooms blur who sings when, so they stay out as well.
            let own = [reuse::Job::Level, reuse::Job::Sibilance, reuse::Job::Room, reuse::Job::Echo]
                .map(|j| theirs(slots, j));
            rest.extend(own.into_iter().flatten().filter(|&k| slots[k].enabled).map(|k| (i, k)));
        }
    }
    let extra = !rest.is_empty() as usize;
    let more = if wishes.plugs.is_empty() { 0 } else { 2 };
    let passes = (4 + extra + more) as f32;
    let pass = |n: usize| [(n as f32 + 0.03) / passes, (n + 1) as f32 / passes];
    let now = listen(&work, hz, &parts, job, pass(0))?;
    if now.mix.silent() {
        return Err(EMPTY.into());
    }
    let mut take = now.clone();
    if extra > 0 {
        for &(i, k) in &rest {
            work.tracks[i].inserts[k].enabled = false;
        }
        take = listen(&work, hz, &parts, job, pass(1))?;
    }
    let mut plans = plan(&song, &take, &kinds, wishes);
    for &(i, k) in &rest {
        // Whatever gets no new settings goes on as it was.
        if !plans.iter().any(|q| q.i == i && q.set(&song.tracks[i]).contains(&k)) {
            work.tracks[i].inserts[k].enabled = true;
        }
    }
    for i in 0..song.tracks.len() {
        let same = |r: &&(usize, usize)| r.0 == i && !work.tracks[i].inserts[r.1].enabled;
        if !rest.iter().any(|r| same(&r)) {
            take.tracks[i] = now.tracks[i].clone();
        }
    }
    if plans.is_empty() {
        return Err("Every track is a folder or a return. There is nothing to balance.".into());
    }
    if plans.iter().all(|q| q.fixed) {
        return Err("Every track is left out. Choose at least one.".into());
    }
    let place_of = |take: &Take, q: &Plan| take.tracks[q.i].lufs + q.way;
    let still: f64 = plans.iter().filter(|q| q.fixed).map(|q| power(place_of(&take, q))).sum();
    let meant: f64 = plans.iter().filter(|q| q.fixed).map(|q| power(q.goal)).sum();
    let mut shift = if still > 0. {
        // Fit in with the tracks that were left out.
        decibels(still) - decibels(meant)
    } else {
        -19. - decibels(plans.iter().map(|q| power(q.goal)).sum())
    };
    let anchored = still > 0.;
    for q in &mut plans {
        q.gain = q.goal + shift - place_of(&take, q);
    }
    let edits = |plans: &[Plan]| -> Vec<Edit> {
        plans.iter().filter(|q| !q.fixed).map(|q| edit(q, plans, &song, &take)).collect()
    };
    let mut last;
    let mut round = 1;
    loop {
        job.say(if round == 1 { "Setting levels" } else { "Checking the balance" });
        let mut trial = work.clone();
        for e in edits(&plans) {
            e.apply(&mut trial);
        }
        last = listen(&trial, hz, &parts, job, pass(round + extra))?;
        let off = plans
            .iter()
            .filter(|q| !q.fixed)
            .map(|q| (q.goal + shift - place_of(&last, q)).abs())
            .fold(0., f32::max);
        let room = (HEADROOM - last.mix.peak).clamp(-20., 20.);
        // Next to tracks that must stay, the others only ever go down to make room.
        let up = if anchored { room.min(0.) } else { room };
        let done = off < 0.6 && (!anchored || up > -0.5) || round == 3;
        for q in plans.iter_mut().filter(|q| !q.fixed) {
            let miss = q.goal + shift - place_of(&last, q);
            // Everything follows the level, so moving all tracks together changes
            // nothing else and needs no other pass.
            q.gain += up + if done { 0. } else { miss };
        }
        if done {
            for q in plans.iter().filter(|q| !q.fixed) {
                last.tracks[q.i].lufs += up;
            }
            last.mix.lufs += up;
            last.mix.peak += up;
            break;
        }
        shift += up;
        round += 1;
    }
    let mut edits = edits(&plans);
    {
        let mut trial = work.clone();
        for e in &mut edits {
            e.apply(&mut trial);
            e.made = Some(outside::made(&trial.tracks[e.track].inserts));
        }
    }
    let mut swaps = vec![];
    if more > 0 {
        job.say("Loading your own plug-ins");
        let dressed = |edits: &[Edit], swaps: &[outside::Swap]| {
            let mut trial = work.clone();
            edits.iter().for_each(|e| e.apply(&mut trial));
            outside::swap(&mut trial, swaps);
            trial
        };
        swaps = outside::gather(&dressed(&edits, &[]), &wishes.plugs, hz, job)?;
        if !swaps.is_empty() {
            use outside::Spot;
            job.say("Checking your own plug-ins");
            let real = listen(&dressed(&edits, &swaps), hz, &parts, job, pass(4 + extra))?;
            // One that is silent, or far away from what was asked for, does not stay.
            let miss = |i: usize| match (real.tracks.get(i), last.tracks.get(i)) {
                (Some(a), Some(b)) if !b.silent() => if a.silent() { -99. } else { a.lufs - b.lufs },
                _ => 0.,
            };
            let trial = dressed(&edits, &[]);
            let space = |k: &str| trial.tracks.iter().position(|t| t.inserts.iter().any(|s| remark(s, "return") == Some(k)));
            let behind = |i: usize| plans.iter().any(|q| q.i == i && q.behind);
            swaps.retain(|s| match &s.spot {
                Spot::Track(i) => miss(*i).abs() < if behind(*i) { 2. } else { 6. },
                Spot::Space(k) => space(k).is_some_and(|i| miss(i).abs() < 15.),
                Spot::Bus => false,
            });
            for e in &mut edits {
                if swaps.iter().any(|s| s.spot == Spot::Track(e.track)) && !behind(e.track) {
                    e.level *= gain(-miss(e.track));
                }
                for (k, amount) in &mut e.sends {
                    let name = k.to_string();
                    if swaps.iter().any(|s| s.spot == Spot::Space(name.clone())) {
                        *amount = (*amount * gain(-space(&name).map_or(0., miss))).clamp(0., 1.);
                    }
                }
            }
            let real = listen(&dressed(&edits, &swaps), hz, &parts, job, pass(5 + extra))?;
            if real.mix.peak < -1. {
                last = real;
            } else {
                return mix(p, &Wishes { plugs: vec![], ..wishes.clone() }, hz, seconds, job);
            }
            swaps = outside::renew(&swaps, if wishes.rate > 0 { wishes.rate } else { hz });
        }
    }
    let mut rows = vec![];
    for (i, t) in song.tracks.iter().enumerate() {
        let mut row = Row {
            track: i,
            name: t.name.clone(),
            role: Other,
            before: now.tracks[i].lufs,
            after: last.tracks[i].lufs,
            text: String::new(),
            idle: true,
        };
        if let Some(q) = plans.iter().find(|q| q.i == i) {
            row.role = q.role;
            row.idle = false;
            row.text = if q.fixed {
                "Left out".into()
            } else {
                let e = edits.iter().find(|e| e.track == i).unwrap();
                let fader = 20. * (e.level / t.level.max(1e-6)).log10();
                let behind = e
                    .slots
                    .iter()
                    .find(|s| s.native() == Some(Kind::Eq))
                    .map_or(0., |s| Kind::Eq.values(&s.data)[28]);
                let mut words = vec![];
                if fader.abs() >= 0.05 {
                    words.push(format!("Fader {fader:+.1} dB"));
                }
                if behind != 0. {
                    words.push(format!("{behind:+.1} dB after the effects"));
                }
                words.extend(q.text.iter().cloned());
                let had: Vec<&str> = (e.slots.iter())
                    .filter(|s| s.native() != Some(Kind::Eq) || s.data != Kind::Eq.insert().data)
                    .filter_map(|s| theirs(&t.inserts, reuse::job(s.native()?)?))
                    .map(|k| t.inserts[k].name.as_str())
                    .collect();
                if !had.is_empty() {
                    words.push(format!("set on your own {}", had.join(" and ")));
                }
                let with = outside::named(&swaps, &outside::Spot::Track(i));
                if !with.is_empty() {
                    words.push(format!("with {with}"));
                }
                if words.is_empty() {
                    words.push("Already fits".into());
                }
                let text = words.join(", ");
                text[..1].to_uppercase() + &text[1..]
            };
        } else if kinds[i] == Unit::Inside {
            continue;
        } else if returns::is(&p.tracks[i]) {
            row.text = "Shared by the whole song".into();
        } else if !heard(&song, i) {
            row.text = "Muted".into();
        } else if kinds[i] == Unit::Group {
            row.text = "Only collects other tracks, stays as it is".into();
            if p.tracks[i].inserts.iter().any(|s| ours(s, MIX)) {
                edits.push(Edit { track: i, level: t.level, pan: t.pan, moved: 0., slots: vec![], key: None, sends: vec![], made: None });
            }
        } else {
            row.text = "Does not play, stays as it is".into();
        }
        rows.push(row);
    }
    let warn = if last.mix.peak > -1. {
        Some("The mix is still too loud because of the tracks you left out.".into())
    } else if p.bus.inserts.iter().any(|s| ours(s, MASTER)) {
        Some("The master was set for the old mix. Run Auto Master again.".into())
    } else {
        None
    };
    job.at(1.)?;
    Ok(Outcome {
        tempo,
        part: main,
        before: [now.mix.lufs, now.mix.peak],
        after: [last.mix.lufs, last.mix.peak],
        rows,
        edits,
        master: None,
        made: vec![],
        swaps,
        lines: vec![],
        warn,
    })
}

pub struct Style {
    pub name: &'static str,
    pub hint: &'static str,
    pub target: f32,
    // How far the limiter and the compressor may go, in dB.
    limit: f32,
    glue: f32,
    lows: f32,
    highs: f32,
}
pub const STYLES: [Style; 3] = [
    Style {
        name: "Streaming",
        hint: "-14 LUFS, for Spotify, YouTube and Apple Music",
        target: -14.,
        limit: 5.,
        glue: 1.2,
        lows: 0.,
        highs: 0.,
    },
    Style {
        name: "Loud",
        hint: "-9.5 LUFS, for clubs and modern rap or pop",
        target: -9.5,
        limit: 7.,
        glue: 2.,
        lows: 0.4,
        highs: 0.4,
    },
    Style {
        name: "Soft",
        hint: "-16 LUFS, keeps more dynamics and adds a little tape",
        target: -16.,
        limit: 3.5,
        glue: 1.5,
        lows: 0.8,
        highs: -1.2,
    },
];
const CEILING: f32 = -1.;
// Third-octave spectrum of a balanced record: two decibels less for each octave.
fn usual(hz: f32) -> f32 {
    const LINE: [(f32, f32); 11] = [
        (20., -14.),
        (31., -6.),
        (50., -1.),
        (80., 0.),
        (125., -1.5),
        (250., -3.5),
        (1000., -6.5),
        (4000., -11.),
        (8000., -14.),
        (12500., -18.),
        (20000., -28.),
    ];
    let k = LINE.partition_point(|p| p.0 <= hz).clamp(1, LINE.len() - 1);
    let (a, b) = (LINE[k - 1], LINE[k]);
    a.1 + (b.1 - a.1) * ((hz / a.0).ln() / (b.0 / a.0).ln()).clamp(0., 1.)
}
// The recorded mix as a song of its own, with only the master of the real one.
fn rig(p: &Project, sound: &Arc<crate::wave::Wave>, hz: u32, from: f32, slots: Vec<Insert>) -> Project {
    let mut t = Track::new(Sound::Sample, 0);
    t.size = sound.len() as f32 / hz as f32 * p.bpm / 15.;
    t.audio = sound.clone();
    t.hz = hz;
    t.level = 1.;
    t.clips = vec![Clip::new(from, t.size, 0)];
    let mut n = Note::new(0., 60);
    (n.len, n.vel) = (t.size, 1.);
    t.patterns = vec![vec![n]];
    let mut q = Project::blank();
    (q.bpm, q.bars, q.master) = (p.bpm, p.bars, 1.);
    q.bus = p.bus.clone();
    place(&mut q.bus.inserts, slots, 0., None);
    q.tracks = vec![t];
    q
}
fn polish(q: &Project, hz: u32, part: (f32, f32)) -> Reading {
    let mut e = Engine::new(q, hz);
    e.listen_in();
    let start = spot(q, hz, part.0);
    let from = start + e.latency as u64;
    let end = spot(q, hz, part.1) + e.latency as u64;
    // The first second plays twice, so that compressors and tape have settled.
    for i in (start..end.min(start + hz as u64)).step_by(N) {
        e.frame(i, false);
    }
    let mut meter = Meter::new(hz, true);
    let mut i = start;
    while i < end {
        e.frame(i, false);
        let skip = (from.saturating_sub(i) as usize).min(N);
        meter.add(&e.mixed().1[skip..]);
        i += N as u64;
    }
    meter.finish()
}
fn master(
    p: &Project,
    wishes: &Wishes,
    hz: u32,
    seconds: f32,
    job: &Job,
) -> Result<Outcome> {
    let style = &STYLES[wishes.style.min(STYLES.len() - 1)];
    job.say("Finding the tempo");
    let mut song = p.clone();
    let tempo = tempo::set(&mut song, wishes);
    take_back(&mut song.bus.inserts, MASTER);
    if song.bus.bypass {
        return Err("The effects of the master are switched off. Turn on FX there first.".into());
    }
    let part = part(&song, seconds).ok_or(EMPTY)?;
    job.say("Loading instruments and effects");
    job.at(0.)?;
    let mut work = song.clone();
    let off = outside::wake(&mut work);
    let mut work = offline_for(&work, hz, wishes.lend, &|u| job.loaded(u))?;
    for (i, k) in off {
        let t = if i < work.tracks.len() { &mut work.tracks[i] } else { &mut work.bus };
        t.inserts[k].enabled = false;
    }
    let bypass = std::mem::replace(&mut work.bus.bypass, true);
    job.say("Listening to the mix");
    // The tracks are rendered once. After that only the master runs again.
    let sound = {
        let mut e = Engine::new(&work, hz);
        e.listen_in();
        let (start, end) = (spot(&work, hz, part.0), spot(&work, hz, part.1));
        let from = start + e.latency as u64;
        let mut i = from - from.min(hz as u64 * 3 / 2);
        let mut frames = Vec::with_capacity((end - start) as usize + N);
        while i < end + e.latency as u64 {
            e.frame(i, false);
            if i + N as u64 > from {
                frames.extend(&e.mixed().0[(from.saturating_sub(i)) as usize..]);
            }
            i += N as u64;
            if i / N as u64 % 32 == 0 {
                let u = i.saturating_sub(from) as f32 / (end - start).max(1) as f32;
                job.at(0.02 + 0.68 * u)?;
            }
        }
        Arc::new(frames.into())
    };
    work.bus.bypass = bypass;
    job.heard.store(true, Relaxed);
    let runs = std::cell::Cell::new(0);
    // What gets new settings further down is heard without its old ones until then.
    let mut rest = work.clone();
    let mut kinds = vec![reuse::Job::Level, reuse::Job::Stereo, reuse::Job::Limit, reuse::Job::Bands];
    match style.name {
        "Soft" => kinds.push(reuse::Job::Tape),
        "Loud" => kinds.push(reuse::Job::Clip),
        _ => {}
    }
    let own: Vec<_> = kinds.iter().filter_map(|j| theirs(&work.bus.inserts, *j)).collect();
    let own: Vec<_> = own.into_iter().filter(|&k| work.bus.inserts[k].enabled).collect();
    for &k in &own {
        rest.bus.inserts[k].enabled = false;
    }
    let rest = std::cell::RefCell::new(rest);
    let hear = |slots: Vec<Insert>| -> Result<Reading> {
        runs.set(runs.get() + 1);
        job.at(0.7 + 0.3 * (runs.get() as f32 / 11.).min(1.))?;
        Ok(polish(&rig(&rest.borrow(), &sound, hz, part.0, slots), hz, part))
    };
    job.say("Shaping the tone");
    let base = hear(vec![])?;
    if base.silent() {
        return Err(EMPTY.into());
    }
    let before = if own.is_empty() {
        base.clone()
    } else {
        polish(&rig(&work, &sound, hz, part.0, vec![]), hz, part)
    };
    let mut lines = vec![];

    // Broad moves only, half of the way to the usual balance.
    let zones = [(50., 125.), (200., 500.), (630., 1600.), (2000., 5000.), (8000., 12500.)];
    let off = zones.map(|(a, b)| {
        let want: Vec<f32> =
            (0..BANDS).map(center).filter(|c| (a..=b).contains(c)).map(usual).collect();
        base.near(a, b) - want.iter().sum::<f32>() / want.len() as f32
    });
    let level = off[..4].iter().sum::<f32>() / 4.;
    let step = |k: usize, extra: f32| {
        let miss = level - off[k];
        // Nothing useful is hidden in highs that are almost not there.
        let most = if miss > 18. { 1.5 } else { 3. };
        let v = if miss.abs() < 1. { 0. } else { miss * 0.5 };
        let v = (v.clamp(-3., most) + extra).clamp(-3., 3.);
        if v.abs() < 0.3 { 0. } else { v }
    };
    let moves = [
        (1, 1., 95., step(0, style.lows), 0.7, "lows"),
        (2, 0., 320., step(1, 0.), 0.8, "low mids"),
        (4, 0., 3100., step(3, 0.), 0.7, "presence"),
        (6, 2., 9000., step(4, style.highs), 0.7, "air"),
    ];
    let mut v = Kind::Eq.values(&[]);
    bell(&mut v, 0, 3., 25., 0., 0.7);
    let mut text = vec![];
    for (band, shape, hz, gain, q, name) in moves {
        bell(&mut v, band, shape, hz, gain, q);
        if gain != 0. {
            text.push(format!("{name} {gain:+.1} dB"));
        }
    }
    lines.push(if text.is_empty() {
        "Tone: already balanced".into()
    } else {
        format!("Tone: {}", text.join(", "))
    });
    let mut chain = vec![finished(Kind::Eq, MASTER, &v)];

    // Each part of the spectrum is held on its own, so a boomy note does not pull the
    // whole song down.
    if !foreign(&song.bus.inserts, reuse::Job::Bands) {
        let first = hear(chain.clone())?;
        let all: f64 = first.bands.iter().map(|b| power(*b)).sum();
        let mut set = vec![(0, 140.), (1, 4200.), (multi::LIFT, 0.), (multi::CEILING, 0.)];
        for (b, (lo, hi)) in [(0., 140.), (140., 4200.), (4200., 30000.)].into_iter().enumerate() {
            let part: f64 = (0..BANDS)
                .filter(|k| (lo..hi).contains(&center(*k)))
                .map(|k| power(first.bands[k]))
                .sum();
            let share = decibels(part / all.max(1e-12)).max(-40.);
            let at = multi::band(b);
            let [attack, release] = [[30., 180.], [18., 130.], [6., 80.]][b];
            set.extend([
                (at + multi::THRESHOLD, first.usual + share - 2.),
                (at + multi::RATIO, 1.7),
                (at + multi::ATTACK, attack),
                (at + multi::RELEASE, release),
            ]);
        }
        chain.push(slot(Kind::Multi, MASTER, &set));
        lines.push("Multiband: lows, mids and highs are held on their own".into());
    }
    let shaped = hear(chain.clone())?;
    if shaped.crest > 9. {
        let slots = &song.bus.inserts;
        let there = theirs(slots, reuse::Job::Level);
        let own = there.and_then(|k| slots[k].native());
        let cut = style.glue.max(1.);
        let hot = shaped.usual;
        let push = (cut / 0.75 - 18. - hot).clamp(-12., 36.);
        let taken = there.is_none()
            && (foreign(slots, reuse::Job::Level)
                || slots.iter().any(|s| {
                    s.enabled && s.native().and_then(reuse::job) == Some(reuse::Job::Level)
                }));
        match own {
            _ if taken => {}
            Some(Kind::Compressor) => chain.push(slot(
                Kind::Compressor,
                MASTER,
                &[(0, hot - cut * 2.), (1, 2.), (2, 30.), (3, 200.)],
            )),
            Some(Kind::Opto) => chain.push(slot(
                Kind::Opto,
                MASTER,
                &[(0, (-4. - (hot - cut * 1.5 - 2.)) / 38.), (1, 0.)],
            )),
            Some(Kind::Fet) => chain.push(slot(
                Kind::Fet,
                MASTER,
                &[(0, push), (1, -push), (2, 0.8), (3, 400.)],
            )),
            _ => chain.push(slot(
                Kind::Glue,
                MASTER,
                &[(0, hot - style.glue * 2.), (2, 5.), (3, 4.), (5, 90.)],
            )),
        }
        lines.push(if taken {
            "Glue: your own compressors stay as they are".into()
        } else {
            format!("Glue: about {cut:.0} dB on the loud moments")
        });
    } else if let Some(k) = theirs(&work.bus.inserts, reuse::Job::Level) {
        rest.borrow_mut().bus.inserts[k].enabled = work.bus.inserts[k].enabled;
    }
    if style.name == "Soft" {
        // The drive follows the level, so that the color is the same for every song.
        let drive = (-2. - shaped.usual).clamp(0., 14.);
        let set = [(0, drive), (1, 2.), (2, 0.), (3, 0.), (4, -0.3 * drive)];
        chain.push(slot(Kind::Tape, MASTER, &set));
        lines.push("Tape: light warmth".into());
    }
    let width = if base.side < -13. && base.side > -40. {
        1.2
    } else if base.match_lr < 0.15 {
        0.85
    } else {
        1.
    };
    chain.push(slot(Kind::Width, MASTER, &[(0, width), (1, 110.)]));
    lines.push(match width {
        w if w > 1. => "Stereo: 20% wider, mono below 110 Hz".into(),
        w if w < 1. => "Stereo: a little narrower to hold up in mono, mono below 110 Hz".into(),
        _ => "Stereo: mono below 110 Hz".to_string(),
    });
    if style.name == "Loud" {
        let ready = hear(chain.clone())?;
        let drive = (1.5 - ready.dense).clamp(0., 24.);
        chain.push(slot(Kind::Clip, MASTER, &[(0, drive), (1, 0.5)]));
        lines.push("Soft clip: rounds the highest peaks before the limiter".into());
    }
    job.say(format!("Finding {:.1} LUFS", style.target));
    let ready = hear(chain.clone())?;
    let most = style.limit + CEILING - ready.dense;
    let mut push = (style.target - ready.lufs).min(most);
    let mut ceiling = CEILING - 0.1;
    let mut best: Option<(f32, Reading, f32, f32)> = None;
    for _ in 0..5 {
        push = push.clamp(-12., 24.);
        let mut all = chain.clone();
        all.push(slot(Kind::Limiter, MASTER, &[(0, push), (1, ceiling), (2, 110.)]));
        let s = hear(all)?;
        let miss = style.target - s.lufs;
        let over = s.peak - CEILING;
        let stuck = miss > 0. && push >= most - 0.01;
        let good = over <= 0. && (miss.abs() < 0.2 || stuck);
        let score = miss.abs() + if over > 0. { 100. + over } else { 0. };
        if best.as_ref().is_none_or(|b| score < b.0) {
            best = Some((score, s, push, ceiling));
        }
        if good {
            break;
        }
        // Peaks between the samples can stand a little above the ceiling.
        if over > 0. {
            ceiling -= over + 0.05;
        }
        push = (push + miss * 1.15).min(most);
    }
    let (_, mut done, mut push, mut ceiling) = best.unwrap();
    let limiter = |push, ceiling| slot(Kind::Limiter, MASTER, &[(0, push), (1, ceiling), (2, 110.)]);
    chain.push(limiter(push, ceiling));
    let mut swaps = vec![];
    if !wishes.plugs.is_empty() {
        job.say("Loading your own plug-ins");
        let q = rig(&rest.borrow(), &sound, hz, part.0, chain.clone());
        swaps = outside::gather(&q, &wishes.plugs, hz, job)?;
        swaps.retain(|s| s.spot == outside::Spot::Bus);
        job.say("Checking your own plug-ins");
        let mut best: Option<(f32, Reading, f32, f32, Vec<outside::Swap>)> = None;
        let (mut go, mut top) = (push, ceiling);
        for _ in 0..if swaps.is_empty() { 0 } else { 5 } {
            go = go.clamp(-12., 24.);
            *chain.last_mut().unwrap() = limiter(go, top);
            let last = chain.last().unwrap();
            if swaps.iter_mut().filter(|s| s.kind == Kind::Limiter).any(|s| s.set(last).is_err()) {
                break;
            }
            let mut q = rig(&rest.borrow(), &sound, hz, part.0, chain.clone());
            outside::swap(&mut q, &swaps);
            job.at(0.97)?;
            let s = polish(&q, hz, part);
            let miss = done.lufs - s.lufs;
            let over = s.peak - CEILING;
            if s.silent() {
                break;
            }
            let score = miss.abs() + if over > 0. { 100. + over } else { 0. };
            if best.as_ref().is_none_or(|b| score < b.0) {
                best = Some((score, s, go, top, swaps.clone()));
            }
            if score < 0.2 {
                break;
            }
            if over > 0. {
                top -= over + 0.05;
            }
            go += miss * 1.1;
        }
        // Otherwise the built-in ones stay, which reached the goal.
        swaps = match best {
            Some(b) if b.0 < 1. => {
                (done, push, ceiling) = (b.1, b.2, b.3);
                outside::renew(&b.4, if wishes.rate > 0 { wishes.rate } else { hz })
            }
            _ => vec![],
        };
        *chain.last_mut().unwrap() = limiter(push, ceiling);
        if !swaps.is_empty() {
            lines.push(format!("With your own {}", outside::named(&swaps, &outside::Spot::Bus)));
        }
    }
    lines.push(format!("Limiter: {push:+.1} dB of gain, ceiling {ceiling:.1} dB"));
    let had: Vec<&str> = (chain.iter())
        .filter_map(|s| theirs(&song.bus.inserts, reuse::job(s.native()?)?))
        .map(|k| song.bus.inserts[k].name.as_str())
        .collect();
    if !had.is_empty() {
        lines.push(format!("Set on your own {}", had.join(", ")));
    }
    if song.master != 1. {
        lines.push("Master fader: moved to 0 dB, the limiter sets the level now".into());
    }
    let short = style.target - done.lufs;
    let warn = if short > 0.7 {
        Some(format!(
            "Stopped at {:.1} LUFS. Going to {:.1} would flatten the peaks. Lower the loudest \
             drum in the mix and try again.",
            done.lufs, style.target
        ))
    } else if moving(&song.bus, "Volume") {
        Some("The master volume is automated, so the real loudness follows it.".into())
    } else {
        None
    };
    let made = {
        let mut slots = work.bus.inserts.clone();
        place(&mut slots, chain.clone(), 0., None);
        outside::made(&slots)
    };
    job.at(1.)?;
    let shown = 20. * song.master.max(1e-6).log10();
    Ok(Outcome {
        part,
        before: [before.lufs + shown, before.peak + shown],
        after: [done.lufs, done.peak],
        rows: vec![],
        edits: vec![],
        master: Some(chain),
        tempo,
        made,
        swaps,
        lines,
        warn,
    })
}
impl Outcome {
    fn apply(&self, p: &mut Project, skip: &BTreeSet<usize>) {
        if let tempo::Tempo::Found(v) = self.tempo {
            tempo::retime(p, v);
        }
        for e in self.edits.iter().filter(|e| !skip.contains(&e.track)) {
            e.apply(p);
        }
        if let Some(slots) = &self.master {
            take_back(&mut p.bus.inserts, MASTER);
            place(&mut p.bus.inserts, slots.clone(), 0., Some(&self.made));
            p.master = 1.;
        }
        outside::swap(p, &self.swaps);
    }
}

#[cfg(test)]
mod checks {
    use super::*;
    const HZ: u32 = 24000;
    fn sine(hz: u32, tone: f64, phase: f64, amp: Frame) -> Vec<Frame> {
        (0..hz as usize * 3)
            .map(|i| {
                let v = (i as f64 * tone / hz as f64 + phase).mul_add(std::f64::consts::TAU, 0.);
                amp.map(|a| (v.sin() * a as f64) as f32)
            })
            .collect()
    }
    fn measure(hz: u32, x: &[Frame]) -> Reading {
        let mut m = Meter::new(hz, true);
        x.chunks(N).for_each(|b| m.add(b));
        m.finish()
    }
    fn show(out: &Outcome) {
        println!(
            "part {:?}  loudness {:.1} -> {:.1} LUFS  peak {:.1} -> {:.1} dB",
            out.part, out.before[0], out.after[0], out.before[1], out.after[1]
        );
        for r in &out.rows {
            println!("  {:14}{:16}{:6.1} -> {:6.1}  {}", r.name, r.role.name(), r.before, r.after, r.text);
        }
        for l in out.lines.iter().chain(&out.warn) {
            println!("  {l}");
        }
    }
    // What the finished song gives, through the same path as playback and export.
    fn output(p: &Project, part: (f32, f32)) -> Reading {
        let mut e = Engine::new(&p.offline(HZ).unwrap(), HZ);
        let (a, b) = (spot(p, HZ, part.0), spot(p, HZ, part.1));
        let lag = e.latency as u64;
        for i in a.saturating_sub(HZ as u64 * 2)..a + lag {
            e.frame(i, false);
        }
        measure(HZ, &(a + lag..b + lag).map(|i| e.frame(i, false)).collect::<Vec<_>>())
    }

    #[test]
    fn auto_loudness_follows_the_standard() {
        for hz in [24000, 44100, 48000, 96000] {
            let one = measure(hz, &sine(hz, 997., 0., [1., 0.]));
            let both = measure(hz, &sine(hz, 997., 0., [1., 1.]));
            println!("{hz} Hz: one side {:.3}, both {:.3} LUFS", one.lufs, both.lufs);
            assert!((one.lufs + 3.01).abs() < 0.05 && both.lufs.abs() < 0.05);
            assert!((both.crest - 3.01).abs() < 0.1 && both.match_lr > 0.999);
            // The band of the tone holds the energy.
            assert_eq!(both.loudest(20., 20000.), 17);
        }
        // Three seconds of tone and three of near silence: the gate leaves the pause out.
        let mut x = sine(48000, 997., 0., [0.1; 2]);
        x.extend(sine(48000, 997., 0., [0.001; 2]));
        assert!((measure(48000, &x).lufs + 20.).abs() < 0.3);
        // Samples that miss the top of the wave by three decibels.
        let peak = measure(48000, &sine(48000, 12000., 0.125, [1.; 2])).peak;
        println!("peak between samples {peak:.2} dB");
        assert!(peak.abs() < 0.3);
    }

    #[test]
    fn auto_roles_from_names() {
        for (name, role) in [
            ("Velvet Kick", Some(Kick)),
            ("BASS DRUM 2", Some(Kick)),
            ("808", Some(Bass)),
            ("Sub Bass", Some(Bass)),
            ("Hi-Hat", Some(Hats)),
            ("What a day", None),
            ("Voz principal", Some(Vocal)),
            ("Lead Vocal", Some(Vocal)),
            ("Lead guitar", Some(Lead)),
            ("Violão", Some(Chords)),
            ("Bateria", Some(Drums)),
            ("Air Clap", Some(Snare)),
            ("Rise", Some(Effects)),
            ("Instrumental", Some(Backing)),
            ("Take 01", None),
            ("Ad-libs 2", Some(Adlib)),
            ("Voz dobra L", Some(Harmony)),
            ("Backing Vocals", Some(Harmony)),
            ("Double Bass", Some(Bass)),
            ("Dark trap beat piano 140", Some(Backing)),
        ] {
            assert_eq!(by_name(name), role, "{name}");
        }
        // Without a name the sound itself decides.
        let mut p = Project::demo();
        p.tracks.iter_mut().for_each(|t| t.name = "x".into());
        let work = offline(&p, HZ).unwrap();
        let take = listen(&work, HZ, &[(32., 64.)], &Job::default(), [0., 1.]).unwrap();
        let found: Vec<_> = (0..6).map(|i| guess(&p, i, Some(&take.tracks[i]))).collect();
        assert_eq!(found, [Kick, Snare, Hats, Bass, Chords, Lead]);
    }

    #[test]
    fn auto_mix_balances_and_does_not_stack() {
        let mut p = Project::arrangement();
        // A deliberately bad start.
        for (t, v) in p.tracks.iter_mut().zip([1.2, 0.2, 1.5, 0.3, 1.4, 1.6, 0.2, 0.9, 0.1]) {
            t.level = v;
        }
        let own = slot(Kind::Chorus, "Rustle", &[(3, 0.2)]);
        p.tracks[7].inserts.push(own.clone());
        let (wishes, job) = (Wishes::default(), Job::default());
        let start = Instant::now();
        let out = mix(&p, &wishes, HZ, 10., &job).unwrap();
        println!("took {:.1?}", start.elapsed());
        show(&out);
        let mut done = p.clone();
        out.apply(&mut done, &BTreeSet::new());
        done.validate().unwrap();

        // Measured again from the finished song, against the plan.
        let mut work = offline(&done, HZ).unwrap();
        work.bus.bypass = true;
        let real = listen(&work, HZ, &[out.part], &job, [0., 1.]).unwrap();
        println!("really {:.2} dB peak, {:.2} LUFS", real.mix.peak, real.mix.lufs);
        assert!((real.mix.peak - HEADROOM).abs() < 0.7);
        let rows: Vec<_> = out.rows.iter().filter(|r| !real.tracks[r.track].silent()).collect();
        let base = rows.iter().find(|r| r.role == Kick).unwrap();
        for r in &rows {
            let lufs = real.tracks[r.track].lufs;
            assert!((lufs - r.after).abs() < 0.7, "{} {lufs}", r.name);
            let miss = (lufs - real.tracks[base.track].lufs) - (r.role.place() - Kick.place());
            assert!(miss.abs() < 3., "{} {miss}", r.name);
        }
        let find = |p: &Project, name: &str| p.tracks.iter().position(|t| t.name == name).unwrap();
        let (kick, bass) = (find(&done, "Velvet Kick"), find(&done, "Sub Bass"));
        assert_eq!((done.tracks[kick].pan, done.tracks[bass].pan), (0., 0.));
        assert!(done.tracks[kick].routing.sends.iter().any(|e| e.0 == bass && e.2));
        assert!(done.tracks[bass].inserts.iter().any(follows));
        assert_eq!(done.tracks[7].inserts[0].data, own.data);

        // Saved, loaded and mixed again: the same slots, not twice as many.
        let file = std::env::temp_dir().join(format!("rustle-auto-{}.rustle", std::process::id()));
        done.save(&file).unwrap();
        let loaded = Project::load(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        let again = mix(&loaded, &wishes, HZ, 10., &job).unwrap();
        let mut twice = loaded.clone();
        again.apply(&mut twice, &BTreeSet::new());
        for (a, b) in done.tracks.iter().zip(&twice.tracks) {
            assert_eq!(a.inserts.len(), b.inserts.len(), "{}", a.name);
            assert_eq!((a.pan, a.routing.sends.len()), (b.pan, b.routing.sends.len()));
            let moved = 20. * (b.level / a.level).log10();
            assert!(moved.abs() < 1., "{} moved {moved:.2} dB", a.name);
        }
        // Taking everything back leaves only what the user had.
        for i in 0..twice.tracks.len() {
            strip(&mut twice, i);
        }
        for (a, b) in p.tracks.iter().zip(&twice.tracks) {
            assert_eq!(a.inserts.len(), b.inserts.len());
            assert_eq!((a.pan, a.routing.sends.len()), (b.pan, b.routing.sends.len()));
        }
    }

    #[test]
    fn auto_mix_respects_folders_and_choices() {
        let mut p = Project::demo();
        // Kick and clap in a folder, the bass muted, the keys left out by the user.
        let mut folder = Track::new(Sound::Keys, 0);
        folder.name = "Bus".into();
        folder.clips.clear();
        folder.level = 0.5;
        p.tracks.push(folder);
        assert!(p.route(0, 6, 1) && p.route(1, 6, 1));
        p.tracks[3].mute = true;
        p.tracks[4].solo = true;
        let mut wishes = Wishes { keep_space: true, keep_pan: true, ..Default::default() };
        wishes.skip.insert(4);
        wishes.roles.insert(5, Chords);
        let out = mix(&p, &wishes, HZ, 6., &Job::default()).unwrap();
        show(&out);
        let mut done = p.clone();
        out.apply(&mut done, &wishes.skip);
        for i in [3, 4, 6] {
            assert_eq!(done.tracks[i].level, p.tracks[i].level);
            assert!(done.tracks[i].inserts.is_empty());
        }
        assert!(done.tracks[4].solo && done.tracks[3].mute);
        assert!(done.tracks.iter().all(|t| t.pan == 0.));
        assert_eq!(out.rows[5].role, Chords);
        // The folder sits between both drums and the mix, and changes nothing between them.
        let work = offline(&done, HZ).unwrap();
        let real = listen(&work, HZ, &[out.part], &Job::default(), [0., 1.]).unwrap();
        let gap = real.tracks[0].lufs - real.tracks[1].lufs;
        println!("kick over clap {gap:.1} LU, peak {:.1} dB", real.mix.peak);
        assert!((gap - (Kick.place() - Snare.place())).abs() < 1.);
        // Room is made even though the loud keys may not be touched.
        assert!(real.mix.peak < -4.);
        // Stopping leaves at once and says so.
        let job = Job::default();
        job.stop.store(true, Relaxed);
        assert_eq!(mix(&p, &wishes, HZ, 6., &job).err().unwrap(), STOPPED);
    }

    #[test]
    fn auto_master_reaches_the_target() {
        let mut p = Project::arrangement();
        let own = slot(Kind::Chorus, "Rustle", &[(3, 0.)]);
        p.bus.inserts.push(own);
        let mut first = None;
        for style in 0..STYLES.len() {
            let wishes = Wishes { style, ..Default::default() };
            let start = Instant::now();
            let out = master(&p, &wishes, HZ, 10., &Job::default()).unwrap();
            println!("{} took {:.1?}", STYLES[style].name, start.elapsed());
            show(&out);
            // The next style replaces the one before.
            out.apply(&mut p, &BTreeSet::new());
            let real = output(&p, out.part);
            println!("  really {:.2} LUFS, peak {:.2} dB", real.lufs, real.peak);
            assert!((real.lufs - STYLES[style].target).abs() < 0.7 || out.warn.is_some());
            assert!((real.lufs - out.after[0]).abs() < 0.3);
            assert!(real.peak <= CEILING + 0.05);
            assert_eq!(p.bus.inserts.iter().filter(|s| !ours(s, MASTER)).count(), 1);
            let limiters =
                p.bus.inserts.iter().filter(|s| s.native() == Some(Kind::Limiter)).count();
            assert_eq!(limiters, 1);
            first.get_or_insert(out.after[0]);
        }
        assert!((first.unwrap() - STYLES[0].target).abs() < 0.7);
    }

    #[test]
    fn auto_mix_handles_unusual_tracks() {
        let job = Job::default();
        let mut p = Project::demo();
        // An automated fader, effects switched off and a compressor of the user.
        p.tracks[0].native.lanes.push(("Volume".into(), 0., 2., vec![[0., 0.4], [128., 0.4]]));
        p.tracks[1].bypass = true;
        p.tracks[5].inserts.push(Kind::Drive.insert());
        // The hats only play in the last bar, far from the part that is measured.
        p.bars = 40;
        p.tracks[2].clips = vec![Clip::new(39. * 16., 16., 0)];
        let out = mix(&p, &Wishes::default(), HZ, 6., &job).unwrap();
        show(&out);
        let mut done = p.clone();
        out.apply(&mut done, &BTreeSet::new());
        done.validate().unwrap();
        assert_eq!(done.tracks[0].level, p.tracks[0].level);
        assert_eq!(done.tracks[5].level, p.tracks[5].level);
        assert_eq!(done.tracks[5].inserts[0].name, p.tracks[5].inserts[0].name);
        assert!(!out.rows[2].idle && out.rows[2].before > -65.);
        assert!((out.after[1] - HEADROOM).abs() < 0.7);

        // One short track, very fast and very slow.
        for bpm in [20., 400.] {
            let mut p = Project::demo();
            p.bpm = bpm;
            p.tracks.truncate(1);
            p.tracks[0].clips.truncate(1);
            let out = mix(&p, &Wishes::default(), HZ, 3., &job).unwrap();
            assert!((out.after[1] - HEADROOM).abs() < 0.7, "{:?}", out.after);
            master(&p, &Wishes::default(), HZ, 3., &job).unwrap();
        }
        let all = Wishes { skip: (0..6).collect(), ..Default::default() };
        assert!(mix(&p, &all, HZ, 3., &job).err().unwrap().contains("left out"));
        p.bus.bypass = true;
        assert!(master(&p, &all, HZ, 3., &job).err().unwrap().contains("switched off"));
        // A plug-in that is not on this computer is named.
        let mut slot = Kind::Flux.insert();
        (slot.path, slot.name) = ("C:/gone.vst3".into(), "Gone".into());
        p.tracks[4].instrument = Some(slot);
        assert!(mix(&p, &Wishes::default(), HZ, 3., &job).err().unwrap().contains("Gone"));
    }

    #[test]
    fn auto_answers_empty_songs_kindly() {
        let (wishes, job) = (Wishes::default(), Job::default());
        let mut quiet = Project::demo();
        quiet.tracks.iter_mut().for_each(|t| t.level = 0.);
        let mut muted = Project::demo();
        muted.tracks.iter_mut().for_each(|t| t.mute = true);
        for p in [Project::blank(), quiet, muted] {
            assert_eq!(mix(&p, &wishes, HZ, 5., &job).err().unwrap(), EMPTY);
            assert_eq!(master(&p, &wishes, HZ, 5., &job).err().unwrap(), EMPTY);
        }
    }

    #[test]
    fn auto_mix_sets_the_effects_that_are_there() {
        let mut p = Project::arrangement();
        let at = |p: &Project, name: &str| p.tracks.iter().position(|t| t.name == name).unwrap();
        let bass = at(&p, "Sub Bass");
        // An equalizer with a move of the user, and one of everything else, on every track.
        let mut v = Kind::Eq.values(&[]);
        bell(&mut v, 2, 0., 700., 4., 2.);
        let mine = finished(Kind::Eq, "Rustle", &v);
        for (i, t) in p.tracks.iter_mut().enumerate() {
            let press = [Kind::Compressor, Kind::Opto, Kind::Fet, Kind::Glue][i % 4];
            let press = if i == bass { Kind::Compressor } else { press };
            t.inserts = vec![mine.clone(), press.insert(), Kind::Deess.insert()];
            t.inserts.extend([Kind::Delay.insert(), Kind::Reverb.insert()]);
        }
        let (wishes, job) = (Wishes::default(), Job::default());
        let out = mix(&p, &wishes, HZ, 8., &job).unwrap();
        show(&out);
        let mut done = p.clone();
        out.apply(&mut done, &BTreeSet::new());
        let kinds = |t: &Track| t.inserts.iter().map(|s| s.native()).collect::<Vec<_>>();
        let data = |p: &Project| -> Vec<_> {
            let all = p.tracks.iter().flat_map(|t| &t.inserts);
            all.map(|s| (s.data.clone(), s.vendor.clone(), s.enabled, s.wet)).collect()
        };
        for (a, b) in p.tracks.iter().zip(&done.tracks) {
            assert_eq!(kinds(a), kinds(b), "{}", a.name);
            // The band of the user is still there.
            let v = Kind::Eq.values(&b.inserts[0].data);
            assert!((0..eq::BANDS).any(|k| v[eq::core(k)..][..4] == [0., 700., 4., 2.]));
        }
        let set = done.tracks.iter().flat_map(|t| &t.inserts).filter(|s| ours(s, MIX)).count();
        println!("{set} effects set");
        assert!(set > p.tracks.len());
        assert!((out.after[1] - HEADROOM).abs() < 0.7);
        let mut work = offline(&done, HZ).unwrap();
        work.bus.bypass = true;
        let real = listen(&work, HZ, &[out.part], &job, [0., 1.]).unwrap();
        for r in out.rows.iter().filter(|r| !real.tracks[r.track].silent()) {
            let lufs = real.tracks[r.track].lufs;
            assert!((lufs - r.after).abs() < 1., "{} {lufs} {}", r.name, r.after);
        }
        // Saved and taken back: everything as the user had it.
        let file = std::env::temp_dir().join(format!("rustle-reuse-{}.rustle", std::process::id()));
        done.save(&file).unwrap();
        let mut back = Project::load(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        (0..back.tracks.len()).for_each(|i| strip(&mut back, i));
        assert!(data(&back) == data(&p));
        // Settings changed by hand after a run are not thrown away.
        let t = &mut done.tracks[bass];
        let mut v = Kind::Eq.values(&t.inserts[0].data);
        v[28] = 1.25;
        t.inserts[0].data = native::encode(&v);
        strip(&mut done, bass);
        assert_eq!(Kind::Eq.values(&done.tracks[bass].inserts[0].data), v);

        // The same for the master, where the limiter ends up last.
        let all = [Kind::Limiter, Kind::Eq, Kind::Compressor, Kind::Width, Kind::Tape, Kind::Clip, Kind::Multi];
        p.bus.inserts = all.map(Kind::insert).to_vec();
        let old = p.bus.inserts.clone();
        for style in 0..STYLES.len() {
            let wishes = Wishes { style, ..Default::default() };
            let out = master(&p, &wishes, HZ, 8., &job).unwrap();
            show(&out);
            out.apply(&mut p, &BTreeSet::new());
            assert_eq!(p.bus.inserts.len(), all.len());
            assert_eq!(p.bus.inserts.last().unwrap().native(), Some(Kind::Limiter));
            let real = output(&p, out.part);
            assert!((real.lufs - out.after[0]).abs() < 0.5 && real.peak <= CEILING + 0.1);
        }
        take_back(&mut p.bus.inserts, MASTER);
        for s in &old {
            assert!(p.bus.inserts.iter().any(|t| t.data == s.data && t.path == s.path));
        }
    }

    // Something like singing: a sawtooth with open and closed vowels and an S now and then.
    fn sung(seconds: f32, words: &[(f32, f32, f32)]) -> Vec<Frame> {
        let hz = 24000.;
        let (mut phase, mut low, mut seed) = (0f32, 0f32, 7u32);
        (0..(seconds * hz) as usize)
            .map(|i| {
                let x = i as f32 / hz;
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let noise = (seed >> 16) as f32 / 32768. - 1.;
                let Some(w) = words.iter().find(|w| x >= w.0 && x < w.0 + w.1) else {
                    return [0.; 2];
                };
                let u = (x - w.0) / w.1;
                phase = (phase + 440. * 2f32.powf((w.2 - 69.) / 12.) / hz).fract();
                low += 0.25 * (phase * 2. - 1. - low);
                let open = (u * std::f32::consts::PI).sin().sqrt();
                let s = if x - w.0 < 0.07 { noise * 0.25 } else { 0. };
                [low * open * 0.4 + s; 2]
            })
            .collect()
    }
    fn song(up: f32) -> Project {
        // Verses with words of different lengths, in A minor when nothing is moved.
        let tune = [57., 60., 64., 62., 60., 59., 57., 55., 57., 64., 65., 64.];
        let gaps = [0.5, 0.3, 0.7, 0.4, 0.35, 0.6, 0.45, 0.8];
        let (mut lead, mut guest, mut libs) = (vec![], vec![], vec![]);
        let (mut at, mut k) = (0.3, 0);
        while at < 31. {
            let len = gaps[k % 8];
            let list = if at < 20. { &mut lead } else { &mut guest };
            list.push((at, len - 0.04, tune[k % 12] + up));
            at += len + if k % 7 == 6 { 1.1 } else { 0. };
            if k % 7 == 6 {
                libs.push((at - 0.9, 0.5, 69. + up));
            }
            k += 1;
        }
        let high: Vec<_> = lead.iter().map(|w| (w.0 + 0.02, w.1, w.2 + 12.)).collect();
        let mut p = Project::blank();
        (p.bpm, p.bars) = (120., 16);
        // The beat: the demo song rendered without its voices, moved to the same key.
        let mut demo = Project::blank();
        (demo.bpm, demo.bars) = (120., 16);
        for (sound, name, notes) in [
            (Sound::Kick, "k", vec![(0., 36., 2.), (4., 36., 2.), (8., 36., 2.), (12., 36., 2.)]),
            (Sound::Keys, "c", vec![(0., 57., 8.), (0., 60., 8.), (0., 64., 8.), (8., 53., 8.), (8., 57., 8.), (8., 60., 8.)]),
            (Sound::Hat, "h", vec![(2., 42., 1.), (6., 42., 1.), (10., 42., 1.), (14., 42., 1.)]),
            (Sound::Bass, "b", vec![(0., 33., 6.), (8., 29., 4.), (12., 31., 4.)]),
        ] {
            let mut t = Track::new(sound, 0);
            t.name = name.into();
            t.used = true;
            t.clips = vec![Clip::new(0., 256., 0)];
            t.patterns = vec![(0..16)
                .flat_map(|b| {
                    notes.iter().map(move |n| {
                        let up = if matches!(sound, Sound::Kick | Sound::Hat) { 0. } else { up };
                        let mut note = Note::new(b as f32 * 16. + n.0, (n.1 + up) as u8);
                        note.len = n.2;
                        note
                    })
                })
                .collect()];
            demo.tracks.push(t);
        }
        let mut e = Engine::new(&demo.offline(24000).unwrap(), 24000);
        let beat: Vec<Frame> = (0..24000 * 31).map(|i| e.frame(i, false)).collect();
        for (k, x) in [beat, sung(31., &lead), sung(31., &high), sung(31., &libs), sung(31., &guest)].into_iter().enumerate() {
            p.tracks.push(Track::sample(format!("Audio {}", k + 1), x, 24000, 120., 0.));
        }
        p.bars = 16;
        p
    }

    #[test]
    fn auto_mix_tells_voices_apart_and_tunes_them() {
        let job = Job::default();
        for up in [0., 3., -4.] {
            let p = song(up);
            let out = mix(&p, &Wishes::default(), HZ, 20., &job).unwrap();
            show(&out);
            let roles: Vec<_> = out.rows.iter().map(|r| r.role).collect();
            assert_eq!(roles, [Backing, Vocal, Harmony, Adlib, Vocal]);
            let mut done = p.clone();
            out.apply(&mut done, &BTreeSet::new());
            done.validate().unwrap();
            assert!(!done.tracks[0].inserts.iter().any(|s| s.native() == Some(Kind::Tune)));
            assert_eq!(done.tracks.len(), 7, "a vocal reverb and an echo");
            assert!(returns::is(&done.tracks[5]) && returns::is(&done.tracks[6]));
            let reverb = |t: &Track| t.inserts.iter().any(|s| s.native() == Some(Kind::Reverb));
            assert!(!done.tracks[..5].iter().any(reverb));
            assert!(done.tracks[0].inserts.iter().any(follows), "the beat steps back");
            // Twice gives the same tracks, and taking it back leaves no sends.
            let again = mix(&done, &Wishes::default(), HZ, 20., &job).unwrap();
            let mut twice = done.clone();
            again.apply(&mut twice, &BTreeSet::new());
            for (a, b) in done.tracks.iter().zip(&twice.tracks) {
                assert_eq!((a.inserts.len(), a.routing.sends.len()), (b.inserts.len(), b.routing.sends.len()));
            }
            assert_eq!(twice.tracks.len(), 7);
            (0..7).for_each(|i| strip(&mut twice, i));
            assert!(twice.tracks.iter().all(|t| t.routing.sends.is_empty()));
            for t in &done.tracks[1..5] {
                assert_eq!(t.inserts[0].native(), Some(Kind::Tune));
                let v = Kind::Tune.values(&t.inserts[0].data);
                let open: Vec<i32> = (0..12).filter(|n| native::tune::allowed(&v, *n)).collect();
                let mut want: Vec<i32> =
                    [0, 2, 4, 5, 7, 9, 11].iter().map(|n| (n + up as i32).rem_euclid(12)).collect();
                want.sort();
                assert_eq!(open, want, "{up}");
            }
            // An autotune that is there keeps its speed and gets the key.
            if up == 3. {
                let mut p = p.clone();
                p.tracks[1].inserts.push(slot(Kind::Tune, "Rustle", &[(native::tune::RETUNE, 3.)]));
                let wishes = Wishes { key: Some(voices::Tonality { key: 7, scale: 0 }), ..Default::default() };
                let out = mix(&p, &wishes, HZ, 6., &job).unwrap();
                out.apply(&mut p, &BTreeSet::new());
                let all: Vec<_> = p.tracks[1].inserts.iter().filter(|s| s.native() == Some(Kind::Tune)).collect();
                let v = Kind::Tune.values(&all[0].data);
                assert_eq!((all.len(), v[native::tune::RETUNE], v[0], v[1]), (1, 3., 7., 1.));
            }
        }
        for (name, key) in [
            ("Dark beat 140bpm C#m", Some((1, 1))),
            ("beat_Gmin_150", Some((7, 1))),
            ("Summer Bb major", Some((10, 0))),
            ("I am a beat", None),
            ("Beat 140", None),
        ] {
            assert_eq!(voices::named(name).map(|k| (k.key, k.scale)), key, "{name}");
        }
    }

    // With everything that is installed here. RUSTLE_TEST_PLUGS names the list.
    // RUSTLE_TEST_SONG is a copy of a song with its plug-ins.
    #[test]
    #[ignore = "Needs a song and its plug-ins"]
    fn the_master_of_a_big_song_borrows() {
        use std::time::Instant;
        let mut p = crate::tests::some_of_a_song();
        crate::revive(&mut p, 48000, &|_| ());
        for lend in [true, false] {
            let (t, job) = (Instant::now(), Job::default());
            let out = master(&p, &Wishes { lend, keep_tempo: true, keep_plain: true, ..Default::default() }, 48000, 20., &job).unwrap();
            println!("lend {lend}: {:?}, before {:?}, after {:?}", t.elapsed(), out.before, out.after);
        }
    }
    #[test]
    #[ignore]
    fn own_plugins_come_first() {
        let list = std::fs::read_to_string(std::env::var("RUSTLE_TEST_PLUGS").unwrap()).unwrap();
        let wishes = Wishes { plugs: list.lines().map(Into::into).collect(), ..Default::default() };
        let job = Job::default();
        let mut p = song(0.);
        for (run, name) in [(mix as fn(&Project, &Wishes, u32, f32, &Job) -> Result<Outcome>, "mix"), (master, "master")] {
            let start = Instant::now();
            let out = run(&p, &wishes, 48000, 8., &job).unwrap();
            println!("{name} took {:.1?}", start.elapsed());
            show(&out);
            assert!(!out.swaps.is_empty());
            out.apply(&mut p, &BTreeSet::new());
            for t in p.tracks.iter().chain([&p.bus]) {
                let names: Vec<_> = t.inserts.iter().filter(|s| !s.path.as_os_str().is_empty()).map(|s| (&s.name, s.native().is_none())).collect();
                println!("  {} {:.2}: {names:?}", t.name, t.level);
            }
        }
        // A second run puts the same number there, and nothing of it is left behind.
        let count = |p: &Project| p.tracks.iter().map(|t| t.inserts.iter().filter(|s| !s.path.as_os_str().is_empty()).count()).collect::<Vec<_>>();
        let before = count(&p);
        mix(&p, &wishes, 48000, 8., &job).unwrap().apply(&mut p, &BTreeSet::new());
        assert_eq!(before, count(&p));
        (0..p.tracks.len()).for_each(|i| strip(&mut p, i));
        take_back(&mut p.bus.inserts, MASTER);
        assert!(p.bus.inserts.iter().all(|s| s.native().is_some() || s.path.as_os_str().is_empty()));
    }
    // What a plug-in calls its controls.
    #[test]
    #[ignore]
    fn plugin_controls() {
        for path in std::env::var("RUSTLE_TEST_FX").unwrap().split(';') {
            let fx = Insert::load(path.as_ref(), 48000, &[]).unwrap();
            let mut c = fx.live.as_ref().unwrap().control.lock().unwrap();
            println!("== {}", fx.name);
            for x in c.get_parameters().unwrap().into_iter().take(60) {
                if x.name.contains("Sync") || x.name.contains("LNote") {
                    for k in 0..=40 {
                        c.set_parameter(x.id, k as f64 / 40.).unwrap();
                        print!("{} ", c.format_parameter(x.id, k as f64 / 40.).unwrap());
                    }
                    println!();
                }
                println!("{} = {} ({}) {} .. {}", x.name, c.format_parameter(x.id, x.value).unwrap(), x.step_count, c.format_parameter(x.id, 0.).unwrap(), c.format_parameter(x.id, 1.).unwrap());
            }
        }
    }

    // With a plug-in from RUSTLE_TEST_FX on the lead voice, or on the master.
    #[test]
    #[ignore]
    fn outside_plugins_get_their_settings() {
        let path = std::env::var("RUSTLE_TEST_FX").unwrap();
        let fx = Insert::load(path.as_ref(), 48000, &[]).unwrap();
        let want = outside::job(&fx).expect("known");
        let (old, maker) = (fx.data.clone(), fx.vendor.clone());
        let job = Job::default();
        let mut p = song(0.);
        let bus = want == reuse::Job::Limit;
        let slots = |p: &Project| if bus { p.bus.inserts.clone() } else { p.tracks[1].inserts.clone() };
        if bus { &mut p.bus } else { &mut p.tracks[1] }.inserts.push(fx);
        let start = Instant::now();
        let run = if bus { master } else { mix };
        let out = run(&p, &Wishes::default(), 48000, 8., &job).unwrap();
        println!("took {:.1?}", start.elapsed());
        show(&out);
        let mut done = p.clone();
        let start = Instant::now();
        out.apply(&mut done, &BTreeSet::new());
        outside::tell(&p, &done);
        println!("applied in {:.1?}", start.elapsed());
        let same = |s: &&Insert| s.native().and_then(reuse::job).or(outside::job(s)) == Some(want);
        let all = slots(&done);
        assert_eq!(all.iter().filter(same).count(), 1, "{:?}", all.iter().map(|s| &s.name).collect::<Vec<_>>());
        let own = all.iter().find(|s| s.native().is_none()).unwrap();
        assert!(own.data != old && (ours(own, MIX) || ours(own, MASTER)));
        {
            let fresh = Insert::load(path.as_ref(), 48000, &old).unwrap();
            let mut a = fresh.live.as_ref().unwrap().control.lock().unwrap();
            let mut b = own.live.as_ref().unwrap().control.lock().unwrap();
            let before = a.get_parameters().unwrap();
            for (x, y) in before.iter().zip(b.get_parameters().unwrap()) {
                if (x.value - y.value).abs() > 1e-4 {
                    let show = |c: &mut crate::host::Control, v| c.format_parameter(y.id, v).unwrap();
                    println!("   {}: {} -> {}", y.name, show(&mut a, x.value), show(&mut b, y.value));
                }
            }
        }
        // What the song gives with the settings loaded again is what was promised.
        if bus {
            let mut e = Engine::new(&done.offline(48000).unwrap(), 48000);
            let (a, b) = (spot(&p, 48000, out.part.0), spot(&p, 48000, out.part.1));
            let lag = e.latency as u64;
            (a.saturating_sub(96000)..a + lag).for_each(|i| { e.frame(i, false); });
            let real = measure(48000, &(a + lag..b + lag).map(|i| e.frame(i, false)).collect::<Vec<_>>());
            println!("really {:.2} LUFS, {:.2} dB", real.lufs, real.peak);
            assert!((real.lufs - out.after[0]).abs() < 0.7);
            take_back(&mut done.bus.inserts, MASTER);
        } else {
            let work = offline(&done, 48000).unwrap();
            let real = listen(&work, 48000, &[out.part], &job, [0., 1.]).unwrap();
            println!("voice really {:.2} LUFS", real.tracks[1].lufs);
            assert!((real.tracks[1].lufs - out.rows[1].after).abs() < 1.);
            strip(&mut done, 1);
        }
        let back = slots(&done);
        assert_eq!(back.len(), 1);
        assert!(back[0].data == old && back[0].vendor == maker);
    }

    #[test]
    fn auto_mix_keeps_a_full_equalizer() {
        let mut v = Kind::Eq.values(&[]);
        (0..7).for_each(|b| bell(&mut v, b, if b == 0 { 3. } else { 0. }, 100. * (b + 1) as f32, 2., 1.));
        let mut n = Kind::Eq.values(&[]);
        bell(&mut n, 0, 3., 130., 0., 0.7);
        bell(&mut n, 4, 0., 2000., -3., 1.);
        let mut slots = vec![finished(Kind::Eq, "Rustle", &v)];
        place(&mut slots, vec![finished(Kind::Eq, MIX, &n)], 0., None);
        assert_eq!(slots.len(), 1);
        let got = Kind::Eq.values(&slots[0].data);
        let none = [0.; eq::BANDS];
        bell(&mut v, 0, 3., 130., 2., 1.);
        let mut only = Kind::Eq.values(&[]);
        bell(&mut only, 4, 0., 2000., -3., 1.);
        for hz in [60., 130., 500., 2000., 9000.] {
            let want = eq::curve(&v, &none, hz, 48000.) + eq::curve(&only, &none, hz, 48000.);
            let real = eq::curve(&got, &none, hz, 48000.);
            assert!((want - real).abs() < 0.05, "{hz} {want} {real}");
        }
    }
}
