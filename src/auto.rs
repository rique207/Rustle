// Auto Mix and Auto Master. Both render the busiest part of the song in the background,
// measure it and answer with ordinary fader positions and built-in effects.
use super::*;
use crate::host::{Insert, N};
use crate::native::{self, eq, Kind};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{
    atomic::{AtomicBool, AtomicU32},
    Arc, Mutex,
};
mod meter;
mod window;
use meter::*;
pub use window::Auto;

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
    Lead,
    Chords,
    Effects,
    Backing,
    Other,
}
use Role::*;
pub const ROLES: [Role; 12] = [
    Kick, Snare, Hats, Percussion, Drums, Bass, Vocal, Lead, Chords, Effects, Backing, Other,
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
            Vocal => "Vocal",
            Lead => "Lead",
            Chords => "Chords, pad",
            Effects => "Sound effect",
            Backing => "Backing track",
            Other => "Other",
        }
    }
    // Loudness next to the lead vocal, in LU.
    fn place(self) -> f32 {
        match self {
            Vocal => 0.,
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
    stop: AtomicBool,
    step: Mutex<String>,
}
const STOPPED: &str = "Stopped";
impl Job {
    fn at(&self, u: f32) -> Result<()> {
        if self.stop.load(Relaxed) {
            return Err(STOPPED.into());
        }
        self.done.store(u.clamp(0., 1.).to_bits(), Relaxed);
        Ok(())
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
    // Whole words first, then parts that are long enough not to hide in another word.
    const LIST: [(Role, &str, &str); 11] = [
        (Vocal, "vox voz voices verse adlib adlibs bv bvs rap singer dobra", "vocal voice"),
        (Backing, "instrumental playback backing karaoke beat", "instrumental playback"),
        (Kick, "bd bumbo bombo kik", "kick"),
        (Snare, "sd clp rim rimshot snap snaps caixa palma palmas", "snare clap"),
        (Percussion, "perc percs tom toms conga bongo shaker tambourine cowbell pandeiro", "percuss"),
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
            "lead melody arp pluck bell bells solo hook flute sax violin whistle marimba kalimba",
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
        "Keys" | "Pad" | "Piano" | "Guitar and harp" | "Voices" => Some(Chords),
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
    if let Some(role) = named {
        return role;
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
    } else if s.side < -20. && s.below(90.) < 0.1 && s.sharp > s.usual - 26. && s.active < 0.97 {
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

struct Take {
    tracks: Vec<Reading>,
    // What reaches a track from others, only for those that have subtracks.
    fed: BTreeMap<usize, Reading>,
    mix: Reading,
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
        // Echoes and compressors settle before anything counts.
        let mut i = start - start.min(hz as u64 * 3 / 2);
        let mut turn = 0;
        while i < end + lag {
            e.frame(i, false);
            if i >= start && i < end {
                for (k, m) in tracks.iter_mut().enumerate() {
                    m.add(e.heard(k).0);
                }
                for (k, m) in &mut fed {
                    m.add(e.heard(*k).1);
                }
                done += N as u64;
            }
            if i >= start + lag {
                mix.add(e.mixed().0);
            }
            i += N as u64;
            turn += 1;
            if turn % 24 == 0 {
                let u = done as f32 / total.max(1) as f32;
                job.at(range[0] + (range[1] - range[0]) * u)?;
            }
        }
        let tracks: Vec<_> = tracks.into_iter().map(Meter::finish).collect();
        match &mut out {
            None => {
                out = Some(Take {
                    tracks,
                    fed: fed.into_iter().map(|(i, m)| (i, m.finish())).collect(),
                    mix: mix.finish(),
                })
            }
            // The other parts are there for tracks that rest in the first one.
            Some(all) => {
                for (old, new) in all.tracks.iter_mut().zip(tracks) {
                    if old.silent() {
                        *old = new;
                    }
                }
            }
        }
    }
    out.ok_or_else(|| EMPTY.into())
}
const EMPTY: &str = "Nothing plays in this song yet. Add some notes or audio first.";

fn ours(slot: &Insert, mark: &str) -> bool {
    slot.vendor.starts_with(mark)
}
fn remark<'a>(slot: &'a Insert, word: &str) -> Option<&'a str> {
    slot.vendor.strip_prefix(MIX)?.strip_prefix(DOT)?.strip_prefix(word)?.strip_prefix(' ')
}
fn follows(slot: &Insert) -> bool {
    slot.native()
        .and_then(|k| Some(k.values(&slot.data)[k.sidechain()?] > 0.5))
        .unwrap_or(false)
}
// Takes back what an earlier run added to a track. The fader needs no memory, because
// every run sets it to a loudness and not by an amount.
fn strip(p: &mut Project, i: usize) {
    let t = &mut p.tracks[i];
    let pan = t.inserts.iter().find_map(|s| remark(s, "pan")?.parse::<f32>().ok());
    if pan.is_some_and(|v| (v - t.pan).abs() < 0.002) {
        t.pan = 0.;
    }
    let keys: Vec<String> =
        t.inserts.iter().filter_map(|s| Some(remark(s, "key")?.to_owned())).collect();
    t.inserts.retain(|s| !ours(s, MIX));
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
fn place(slots: &mut Vec<Insert>, new: Vec<Insert>) {
    let at = slots.iter().rposition(|s| !s.path.as_os_str().is_empty()).map_or(0, |k| k + 1);
    slots.splice(at..at, new);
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
    slots: Vec<Insert>,
    // The track that ducks this one.
    key: Option<usize>,
}
impl Edit {
    fn apply(&self, p: &mut Project) {
        strip(p, self.track);
        let t = &mut p.tracks[self.track];
        t.level = self.level;
        t.pan = self.pan;
        place(&mut t.inserts, self.slots.clone());
        if let Some(key) = self.key {
            p.route(key, self.track, 3);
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
    part: (f32, f32),
    before: [f32; 2],
    after: [f32; 2],
    rows: Vec<Row>,
    edits: Vec<Edit>,
    master: Option<Vec<Insert>>,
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
    style: usize,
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
            let same = own.is_some()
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
fn offline(p: &Project, hz: u32) -> Result<Project> {
    let mut p = p.clone();
    for t in p.tracks.iter_mut().chain([&mut p.bus]) {
        t.solo = false;
        for s in t.instrument.iter_mut().chain(&mut t.inserts) {
            s.scope = Default::default();
        }
    }
    p.offline(hz)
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
    text: Vec<String>,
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
            s.enabled && ["verb", "hall", "plate", "space", "valhalla"].iter().any(|w| name.contains(w))
        })
}
// Effects whose sound depends on how hard they are driven.
fn driven(t: &Track) -> bool {
    use Kind::*;
    let even = [Eq, Reverb, Delay, Chorus, Width, Phaser, Warp, Tune];
    t.inserts.iter().any(|s| {
        let on = s.enabled && s.wet > 0. && !s.path.as_os_str().is_empty() && !ours(s, MIX);
        on && !s.native().is_some_and(|k| even.contains(&k))
    })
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
                behind: driven(t) || moving(t, "Volume"),
                pan: None,
                eq: Kind::Eq.values(&[]),
                tone: 0.,
                squeeze: None,
                soften: false,
                duck: None,
                echo: 0.,
                room: None,
                text: vec![],
            }
        })
        .collect();
    set_goals(&mut plans, take);
    if !wishes.keep_pan {
        set_pans(&mut plans, p, take);
    }
    if !wishes.keep_tone {
        set_tone(&mut plans, take);
        set_dynamics(&mut plans, p, take);
    }
    if !wishes.keep_space {
        set_space(&mut plans, p);
    }
    for q in plans.iter_mut().filter(|q| p.tracks[q.i].bypass) {
        // With the effects switched off nothing but the fader and the pan would be heard.
        q.eq = Kind::Eq.values(&[]);
        (q.tone, q.squeeze, q.soften, q.duck) = (0., None, false, None);
        (q.echo, q.room, q.behind) = (0., None, false);
        q.text = vec!["its effects are switched off".into()];
        q.text.extend(q.pan.map(|v| format!("panned {:.0}%", v.abs() * 100.)));
    }
    plans
}
fn set_goals(plans: &mut [Plan], take: &Take) {
    let count = |role: Role| plans.iter().filter(|q| q.role == role).count() as f32;
    let weight = |q: &Plan| take.tracks[q.i].lufs + 10. * take.tracks[q.i].active.max(0.01).log10();
    // The voice that sings most is the lead, the others stand behind it.
    let front = plans
        .iter()
        .filter(|q| q.role == Vocal)
        .max_by(|a, b| weight(a).total_cmp(&weight(b)))
        .map(|q| q.i);
    let crowd: BTreeMap<Role, f32> = ROLES
        .iter()
        .map(|r| (*r, 7. * count(*r).max(1.).log10()))
        .collect();
    for q in plans {
        match q.role {
            Vocal if front != Some(q.i) => q.goal -= 5.,
            Vocal | Backing => {}
            role => q.goal -= crowd[&role],
        }
        if q.role == Lead && front.is_none() {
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
        _ => 0.,
    };
    let melodic = |role: Role| matches!(role, Chords | Lead | Other);
    let partners = plans.iter().filter(|q| melodic(q.role) && free(q) && amount(q.role) > 0.).count();
    // Loud ones choose first, and each goes to the lighter side.
    let mut order: Vec<usize> = (0..plans.len()).collect();
    order.sort_by(|a, b| plans[*b].goal.total_cmp(&plans[*a].goal));
    let mut lean = 0f64;
    for k in order {
        let (role, goal) = (plans[k].role, plans[k].goal);
        let far = amount(role);
        // A single chord part has nothing to balance it on the other side.
        if far == 0. || !free(&plans[k]) || melodic(role) && partners < 2 {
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
        let heavy = matches!(role, Chords | Other | Lead | Backing | Vocal);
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
            let cover = matches!(role, Chords | Other | Backing | Lead | Percussion);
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
        if matches!(role, Vocal | Lead | Snare | Hats | Percussion) && edge > 4. {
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
    for q in plans {
        let s = &take.tracks[q.i];
        // How far the peaks stand out, and how uneven the loudness is.
        let (kind, cut) = match q.role {
            Vocal => (Kind::Opto, 1.5 + (s.range - 3.).max(0.) * 0.5 + (s.crest - 14.).max(0.) * 0.4),
            Bass => (Kind::Compressor, (s.range - 2.).max(0.) * 0.7 + (s.crest - 10.).max(0.) * 0.6),
            Lead => (Kind::Compressor, (s.range - 7.).max(0.) * 0.4 + (s.crest - 16.).max(0.) * 0.5),
            Snare | Kick => (Kind::Compressor, (s.crest - 19.).max(0.) * 0.5),
            Percussion => (Kind::Compressor, (s.crest - 18.).max(0.) * 0.5),
            Drums => (Kind::Glue, 1. + (s.crest - 14.).max(0.) * 0.3),
            Chords => (Kind::Glue, (s.crest - 14.).max(0.) * 0.4),
            _ => (Kind::Glue, 0.),
        };
        let taken = p.tracks[q.i].inserts.iter().any(|x| {
            use Kind::*;
            x.enabled && x.native().is_some_and(|k| matches!(k, Compressor | Opto | Fet | Glue))
        });
        if cut > 1. && !taken {
            let cut = cut.min(if q.role == Vocal { 6. } else { 4. });
            q.squeeze = Some((kind, cut));
            q.text.push(format!("evened out by about {cut:.0} dB"));
        }
        if q.role == Vocal && s.sharp > s.usual - 17. {
            q.soften = true;
            q.text.push("softer S sounds".into());
        }
        let Some(d) = drum.filter(|_| q.role == Bass) else {
            continue;
        };
        // A sidechain that is already there has its reasons.
        let keyed = p.tracks.iter().any(|t| t.routing.sends.iter().any(|e| e.0 == q.i && e.2));
        if !keyed && take.tracks[d].hits > 0.2 && p.clone().route(d, q.i, 3) {
            q.duck = Some((d, 4.));
            q.text.push(format!("steps back 4 dB under {}", p.tracks[d].name));
        }
    }
}
fn set_space(plans: &mut [Plan], p: &Project) {
    let front = plans.iter().any(|q| q.role == Vocal);
    for q in plans {
        let t = &p.tracks[q.i];
        if wet(t) {
            continue;
        }
        // Kind of room, seconds and amount.
        q.room = match q.role {
            Vocal => Some([2., 1.5, 0.13]),
            Snare => Some([0., 0.7, 0.1]),
            Percussion => Some([0., 0.8, 0.09]),
            Lead => Some([2., 1.8, 0.13]),
            Chords => Some([3., 2.2, 0.12]),
            _ => None,
        };
        let echoes = t.echo > 0.
            || t.inserts.iter().any(|s| s.enabled && s.native() == Some(Kind::Delay));
        if !echoes && (q.role == Vocal || q.role == Lead && !front) {
            q.echo = 0.08;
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
    let hot = s.usual + change;

    let mut slots = vec![];
    let mut v = q.eq.clone();
    v[28] = trim;
    let mark = match q.pan {
        Some(pan) => format!("{MIX}{DOT}pan {pan:.3}"),
        None => MIX.into(),
    };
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
        let release = (7000. / p.bpm).clamp(50., 130.);
        let set = [(0, threshold), (1, 4.), (2, 3.), (3, release), (6, 1.)];
        let mark = format!("{MIX}{DOT}key {}", p.tracks[d].name);
        slots.push(slot(Kind::Compressor, &mark, &set));
    }
    if q.echo > 0. {
        let set = [(0, 7.), (1, 0.25), (3, 350.), (4, 4500.), (6, q.echo), (15, 0.6)];
        slots.push(slot(Kind::Delay, MIX, &set));
    }
    if let Some([mode, decay, amount]) = q.room {
        let set = [(7, mode), (0, 0.6), (1, decay), (2, 20.), (3, 7500.), (4, 260.), (6, amount)];
        slots.push(slot(Kind::Reverb, MIX, &set));
    }
    Edit {
        track: q.i,
        level,
        pan: q.pan.unwrap_or(t.pan),
        slots,
        key: q.duck.map(|d| d.0),
    }
}

fn mix(p: &Project, wishes: &Wishes, hz: u32, seconds: f32, job: &Job) -> Result<Outcome> {
    let mut song = p.clone();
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
    let mut work = offline(&song, hz)?;
    work.bus.bypass = true;
    job.say("Measuring every track");
    const PASSES: f32 = 4.;
    let pass = |n: usize| [(n as f32 + 0.03) / PASSES, (n + 1) as f32 / PASSES];
    let take = listen(&work, hz, &parts, job, pass(0))?;
    if take.mix.silent() {
        return Err(EMPTY.into());
    }
    let mut plans = plan(&song, &take, &kinds, wishes);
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
        last = listen(&trial, hz, &parts, job, pass(round))?;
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
    let mut rows = vec![];
    for (i, t) in song.tracks.iter().enumerate() {
        let mut row = Row {
            track: i,
            name: t.name.clone(),
            role: Other,
            before: take.tracks[i].lufs,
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
                let behind = e.slots.first().map_or(0., |s| match s.native() {
                    Some(Kind::Eq) => Kind::Eq.values(&s.data)[28],
                    _ => 0.,
                });
                let mut words = vec![];
                if fader.abs() >= 0.05 {
                    words.push(format!("Fader {fader:+.1} dB"));
                }
                if behind != 0. {
                    words.push(format!("{behind:+.1} dB after the effects"));
                }
                words.extend(q.text.iter().cloned());
                if words.is_empty() {
                    words.push("Already fits".into());
                }
                let text = words.join(", ");
                text[..1].to_uppercase() + &text[1..]
            };
        } else if kinds[i] == Unit::Inside {
            continue;
        } else if !heard(&song, i) {
            row.text = "Muted".into();
        } else if kinds[i] == Unit::Group {
            row.text = "Only collects other tracks, stays as it is".into();
            if p.tracks[i].inserts.iter().any(|s| ours(s, MIX)) {
                edits.push(Edit { track: i, level: t.level, pan: t.pan, slots: vec![], key: None });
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
        part: main,
        before: [take.mix.lufs, take.mix.peak],
        after: [last.mix.lufs, last.mix.peak],
        rows,
        edits,
        master: None,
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
fn rig(p: &Project, sound: &Arc<Vec<Frame>>, hz: u32, from: f32, slots: Vec<Insert>) -> Project {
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
    place(&mut q.bus.inserts, slots);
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
    let mut song = p.clone();
    song.bus.inserts.retain(|s| !ours(s, MASTER));
    if song.bus.bypass {
        return Err("The effects of the master are switched off. Turn on FX there first.".into());
    }
    let part = part(&song, seconds).ok_or(EMPTY)?;
    job.say("Loading instruments and effects");
    job.at(0.)?;
    let mut work = offline(&song, hz)?;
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
        Arc::new(frames)
    };
    work.bus.bypass = bypass;
    let runs = std::cell::Cell::new(0);
    let hear = |slots: Vec<Insert>| -> Result<Reading> {
        runs.set(runs.get() + 1);
        job.at(0.7 + 0.3 * (runs.get() as f32 / 9.))?;
        Ok(polish(&rig(&work, &sound, hz, part.0, slots), hz, part))
    };
    job.say("Shaping the tone");
    let base = hear(vec![])?;
    if base.silent() {
        return Err(EMPTY.into());
    }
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

    let shaped = hear(chain.clone())?;
    if shaped.crest > 9. {
        let set = [(0, shaped.usual - style.glue * 2.), (2, 5.), (3, 4.), (5, 90.)];
        chain.push(slot(Kind::Glue, MASTER, &set));
        lines.push(format!("Glue: about {:.0} dB on the loud moments", style.glue.max(1.)));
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
    let (_, done, push, ceiling) = best.unwrap();
    chain.push(slot(Kind::Limiter, MASTER, &[(0, push), (1, ceiling), (2, 110.)]));
    lines.push(format!("Limiter: {push:+.1} dB of gain, ceiling {ceiling:.1} dB"));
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
    job.at(1.)?;
    let shown = 20. * song.master.max(1e-6).log10();
    Ok(Outcome {
        part,
        before: [base.lufs + shown, base.peak + shown],
        after: [done.lufs, done.peak],
        rows: vec![],
        edits: vec![],
        master: Some(chain),
        lines,
        warn,
    })
}
impl Outcome {
    fn apply(&self, p: &mut Project, skip: &BTreeSet<usize>) {
        for e in self.edits.iter().filter(|e| !skip.contains(&e.track)) {
            e.apply(p);
        }
        if let Some(slots) = &self.master {
            p.bus.inserts.retain(|s| !ours(s, MASTER));
            place(&mut p.bus.inserts, slots.clone());
            p.master = 1.;
        }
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
        p.tracks[5].inserts.push(Kind::Fet.insert());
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
}
