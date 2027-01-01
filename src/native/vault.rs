// Vault: a sampler that plays whole instruments made of many samples. Zones tell which
// sample answers to which keys and velocities. Instruments come from the shelf, from a
// folder of samples or from an SFZ file.
use crate::native::Cut;
use super::{param, shelf, snap, Param, Scale::*};
use crate::project::{err, Frame, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    f32::consts::TAU,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering::Relaxed},
        Arc, Mutex, OnceLock, Weak,
    },
};
pub const ATTACK: usize = 0;
pub const DECAY: usize = 1;
pub const SUSTAIN: usize = 2;
pub const RELEASE: usize = 3;
pub const CUTOFF: usize = 4;
pub const RESONANCE: usize = 5;
pub const SWEEP: usize = 6;
pub const SWEEP_TIME: usize = 7;
pub const VELOCITY: usize = 8;
pub const TOUCH: usize = 9;
pub const TUNE: usize = 10;
pub const FINE: usize = 11;
pub const PLAY: usize = 12;
pub const GLIDE: usize = 13;
pub const VIBRATO: usize = 14;
pub const RATE: usize = 15;
pub const START: usize = 16;
pub const REVERSE: usize = 17;
pub const HUMAN: usize = 18;
pub const DRIVE: usize = 19;
pub const CHORUS: usize = 20;
pub const DELAY: usize = 21;
pub const REVERB: usize = 22;
pub const SPACE: usize = 23;
pub const WIDTH: usize = 24;
pub const VOLUME: usize = 25;
pub const INSTRUMENT: usize = 26;
pub const TREMOLO: usize = 27;
// The instrument number that stands for samples of the user.
pub const OWN: usize = 255;
pub static PARAMS: &[Param] = &[
    param("Attack", 0.001, 8., 0.001, Seconds),
    param("Decay", 0.01, 10., 2., Seconds),
    param("Sustain", 0., 1., 1., Percent),
    param("Release", 0.01, 10., 0.35, Seconds),
    param("Cutoff", 40., 20000., 20000., Hz),
    param("Resonance", 0., 1., 0., Percent),
    param("Filter env", 0., 1., 0., Percent),
    param("Filter decay", 0.01, 8., 0.5, Seconds),
    param("Velocity", 0., 1., 0.75, Percent),
    param("Touch", 0., 1., 0.35, Percent),
    param("Tune", -24., 24., 0., Semitones),
    param("Fine tune", -100., 100., 0., Count),
    param("Play mode", 0., 2., 0., Choice(&["Poly", "Mono", "Legato"])),
    param("Glide", 0.001, 2., 0.001, Seconds),
    param("Vibrato", 0., 1., 0., Percent),
    param("Vibrato rate", 0.1, 12., 5.2, Hz),
    param("Sample start", 0., 0.9, 0., Percent),
    param("Direction", 0., 1., 0., Choice(&["Forward", "Reverse"])),
    param("Human", 0., 1., 0.12, Percent),
    param("Drive", 0., 1., 0., Percent),
    param("Chorus", 0., 1., 0., Percent),
    param("Delay", 0., 1., 0., Percent),
    param("Reverb", 0., 1., 0.15, Percent),
    param("Space", 0., 3., 1., Choice(&["Room", "Plate", "Hall", "Cathedral"])),
    param("Width", 0., 2., 1., Percent),
    param("Volume", 0., 1., 0.7, Percent),
    param("Instrument", 0., 255., 0., Count),
    param("Tremolo", 0., 1., 0., Percent),
];
pub struct Sample {
    pub frames: Vec<Frame>,
    pub hz: f32,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Zone {
    pub file: String,
    pub root: u8,
    pub lo: u8,
    pub hi: u8,
    pub vlo: u8,
    pub vhi: u8,
    // Cents and decibels.
    pub tune: f32,
    pub gain: f32,
    pub pan: f32,
    pub looped: Option<[u32; 2]>,
    // Place in a rotation of samples that take turns.
    pub turn: u8,
    pub turns: u8,
    // Plays to its end even when the key is let go.
    pub once: bool,
    // Zones with the same number silence each other.
    pub choke: u8,
    // The number that silences this zone when it is another one. 255 is none.
    pub by: u8,
}
impl Default for Zone {
    fn default() -> Self {
        Self {
            file: String::new(), root: 60, lo: 0, hi: 127, vlo: 0, vhi: 127, tune: 0., gain: 0.,
            pan: 0., looped: None, turn: 0, turns: 1, once: false, choke: 0, by: 0,
        }
    }
}
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
pub struct Patch {
    pub name: String,
    pub zones: Vec<Zone>,
}
pub struct Bank {
    pub zones: Vec<(Zone, Arc<Sample>)>,
    pub missing: Vec<String>,
    // Some samples did not fit in the room for one instrument.
    pub full: bool,
}

// The samples of the user follow the settings in the data of a slot:
// settings, JSON, length of the JSON, mark.
const MARK: &[u8; 4] = b"VLT1";
pub fn split(data: &[u8]) -> (&[u8], Option<&str>) {
    let found = || {
        let rest = data.strip_suffix(MARK)?;
        let (rest, n) = rest.split_at_checked(rest.len().checked_sub(4)?)?;
        let n = u32::from_le_bytes(n.try_into().ok()?) as usize;
        let (v, text) = rest.split_at_checked(rest.len().checked_sub(n)?)?;
        Some((v, std::str::from_utf8(text).ok()?))
    };
    found().map_or((data, None), |(v, t)| (v, Some(t)))
}
pub fn join(values: &[f32], text: Option<&str>) -> Vec<u8> {
    let mut data = super::encode(values);
    if let Some(t) = text {
        data.extend(t.as_bytes());
        data.extend((t.len() as u32).to_le_bytes());
        data.extend(MARK);
    }
    data
}
pub fn patch(data: &[u8]) -> Option<Patch> {
    serde_json::from_str(split(data).1?).ok()
}
// Settings that go with an instrument of the shelf.
pub fn ready(i: usize) -> Vec<f32> {
    let mut v: Vec<f32> = PARAMS.iter().map(|p| p.default).collect();
    if let Some(m) = shelf::SHELF.get(i) {
        for &(k, x) in m.set {
            v[k] = x;
        }
    }
    v[INSTRUMENT] = i as f32;
    v
}

// Instruments are shared by everything that plays them and are built away from the
// audio thread.
#[derive(Default)]
pub struct Slot {
    bank: OnceLock<Arc<Bank>>,
    step: AtomicU32,
}
impl Slot {
    pub fn bank(&self) -> Option<&Arc<Bank>> {
        self.bank.get()
    }
    pub fn progress(&self) -> f32 {
        f32::from_bits(self.step.load(Relaxed))
    }
    pub fn wait(&self) -> &Arc<Bank> {
        loop {
            if let Some(b) = self.bank.get() {
                return b;
            }
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
    }
}
static OPEN: Mutex<Option<HashMap<String, Arc<Slot>>>> = Mutex::new(None);
static FILES: Mutex<Option<HashMap<String, Weak<Sample>>>> = Mutex::new(None);
// Samples of friends, which lie somewhere else here. The song keeps the names they have there.
static REAL: Mutex<Option<HashMap<String, PathBuf>>> = Mutex::new(None);
// How many are still on their way.
pub static AWAITED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub fn real(file: &str) -> PathBuf {
    let list = REAL.lock().unwrap_or_else(|e| e.into_inner());
    list.as_ref().and_then(|l| l.get(file).cloned()).unwrap_or_else(|| file.into())
}
pub fn stand_in(list: Vec<(String, PathBuf)>) {
    let names: std::collections::HashSet<String> = list.iter().map(|x| x.0.clone()).collect();
    REAL.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).extend(list);
    if let Some(f) = FILES.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        f.retain(|k, _| !names.contains(k));
    }
    // Instruments that were opened without them are opened again.
    if let Some(o) = OPEN.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        o.retain(|k, _| !serde_json::from_str::<Patch>(k).is_ok_and(|p| p.zones.iter().any(|z| names.contains(&z.file))));
    }
}
pub fn fetch(data: &[u8]) -> Arc<Slot> {
    let v = super::Kind::Vault.values(data);
    let own = v[INSTRUMENT] as usize >= shelf::SHELF.len();
    let broken = || Bank { zones: vec![], missing: vec!["Damaged instrument".into()], full: false };
    let key = if own {
        split(data).1.unwrap_or("").to_owned()
    } else {
        format!("#{}", v[INSTRUMENT] as usize)
    };
    let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    let open = open.get_or_insert_with(Default::default);
    if let Some(slot) = open.get(&key) {
        return slot.clone();
    }
    // Every change to the zones of the user makes a new entry. Drop the ones out of use.
    // A few of the shelf stay for the way back.
    let mut spare = 0;
    open.retain(|k, s| {
        let used = Arc::strong_count(s) > 1;
        spare += (!used && k.starts_with('#')) as u8;
        used || k.starts_with('#') && spare <= 3
    });
    let slot = Arc::new(Slot::default());
    open.insert(key.clone(), slot.clone());
    let job = slot.clone();
    let made = std::thread::Builder::new().name("vault".into()).spawn(move || {
        // A song opens many of these at once, and it may already be playing.
        crate::pool::calm();
        let step = |u: f32| job.step.store(u.to_bits(), Relaxed);
        let make = || {
            if own {
                gather(&serde_json::from_str(&key).unwrap_or_default(), &step)
            } else {
                shelf::build(v[INSTRUMENT] as usize, &step)
            }
        };
        let bank = std::panic::catch_unwind(std::panic::AssertUnwindSafe(make))
            .unwrap_or_else(|_| broken());
        let _ = job.bank.set(Arc::new(bank));
    });
    if made.is_err() {
        let _ = slot.bank.set(Arc::new(broken()));
    }
    slot
}
// Half an hour of stereo sound. More would not fit in the memory of many computers.
const ROOM: usize = 44100 * 60 * 30;
fn gather(patch: &Patch, step: &dyn Fn(f32)) -> Bank {
    let mut bank = Bank { zones: vec![], missing: vec![], full: false };
    let mut total = 0;
    let mut mine: HashMap<&str, Arc<Sample>> = HashMap::new();
    for (i, z) in patch.zones.iter().enumerate() {
        step(i as f32 / patch.zones.len() as f32);
        let held = mine.get(z.file.as_str()).cloned().or_else(|| {
            let files = FILES.lock().unwrap_or_else(|e| e.into_inner());
            files.as_ref()?.get(&z.file)?.upgrade()
        });
        let sample = match held {
            Some(s) => s,
            None if total > ROOM => {
                bank.full = true;
                continue;
            }
            None => match crate::library::decode(&real(&z.file), 120., 0.) {
                Ok(t) => {
                    let s = Arc::new(Sample { frames: t.audio.to_vec(), hz: t.hz as f32 });
                    let mut files = FILES.lock().unwrap_or_else(|e| e.into_inner());
                    let files = files.get_or_insert_with(Default::default);
                    files.retain(|_, s| s.strong_count() > 0);
                    files.insert(z.file.clone(), Arc::downgrade(&s));
                    s
                }
                Err(_) => {
                    bank.missing.push(z.file.clone());
                    continue;
                }
            },
        };
        if mine.insert(&z.file, sample.clone()).is_none() {
            total += sample.frames.len();
        }
        bank.zones.push((z.clone(), sample));
    }
    bank
}

// What the name of a file says: note, velocity and turn.
#[derive(Default, Debug, PartialEq)]
struct Clue {
    key: Option<u8>,
    number: Option<u8>,
    vel: Option<u8>,
    turn: Option<u8>,
}
fn note_of(s: &str) -> Option<u8> {
    let b = s.as_bytes();
    let base = match b.first()?.to_ascii_uppercase() {
        b'C' => 0, b'D' => 2, b'E' => 4, b'F' => 5, b'G' => 7, b'A' => 9, b'B' => 11,
        _ => return None,
    };
    let (shift, rest) = match b.get(1) {
        Some(b'#') | Some(b's') => (1, &s[2..]),
        Some(b'b') => (-1, &s[2..]),
        _ => (0, s.get(1..)?),
    };
    let octave: i32 = rest.parse().ok().filter(|o| (-2..=9).contains(o))?;
    u8::try_from(base + shift + (octave + 1) * 12).ok().filter(|k| *k < 128)
}
fn clue(name: &str) -> Clue {
    let mut c = Clue::default();
    let words = name.split(|x: char| !x.is_ascii_alphanumeric() && x != '#' && x != '-');
    for w in words.flat_map(|w| if note_of(w).is_some() { vec![w] } else { w.split('-').collect() }) {
        let low = w.to_ascii_lowercase();
        let after = |p: &str| low.strip_prefix(p).and_then(|r| r.parse::<u16>().ok());
        if let Some(k) = note_of(w) {
            c.key = Some(k);
        } else if let Some(n) = after("rr").or_else(|| after("robin")) {
            c.turn = Some(n.min(99) as u8);
        } else if let Some(n) = after("vel").or_else(|| after("v")).or_else(|| after("layer")) {
            c.vel = Some(n.min(127) as u8);
        } else if let Some(k) = ["ppp", "pp", "p", "mp", "mf", "f", "ff", "fff"].iter().position(|m| *m == low) {
            c.vel = Some(16 * k as u8 + 15);
        } else if let Ok(n) = low.parse::<u8>() {
            c.number = Some(n);
        }
    }
    c
}
pub fn title(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into()
}
// Spreads files over the keyboard by their names. Files without a note become pads.
pub fn arrange(name: String, mut files: Vec<PathBuf>) -> Patch {
    files.sort_by_key(|f| title(f).to_lowercase());
    let clues: Vec<Clue> = files.iter().map(|f| clue(&title(f))).collect();
    let named = clues.iter().filter(|c| c.key.is_some()).count() * 2 > files.len();
    // Plain numbers count as notes only when they differ from file to file.
    let numbers: std::collections::BTreeSet<_> = clues.iter().filter_map(|c| c.number).collect();
    // A list that is only counted, like Kick 01 to Kick 40, is a set of pads.
    let notes = clues.iter().all(|c| c.number.is_some_and(|n| (12..=120).contains(&n)));
    let numbered = !named && notes && files.len() > 2 && numbers.len() * 2 > files.len();
    let key = |c: &Clue| if named { c.key } else if numbered { c.number } else { None };
    let mut patch = Patch { name, zones: vec![] };
    let roots: Vec<u8> = {
        let set: std::collections::BTreeSet<u8> = clues.iter().filter_map(key).collect();
        set.into_iter().collect()
    };
    for (n, &root) in roots.iter().enumerate() {
        let lo = if n == 0 { 0 } else { ((roots[n - 1] as u16 + root as u16) / 2 + 1) as u8 };
        let hi = roots.get(n + 1).map_or(127, |r| ((root as u16 + *r as u16) / 2) as u8);
        let here: Vec<usize> = (0..files.len()).filter(|i| key(&clues[*i]) == Some(root)).collect();
        let layers: std::collections::BTreeSet<u8> = here.iter().map(|i| clues[*i].vel.unwrap_or(127)).collect();
        let layers: Vec<u8> = layers.into_iter().collect();
        // Small numbers are the count of a layer and not a velocity.
        let counted = layers.last().is_some_and(|l| *l <= 16);
        for (l, vel) in layers.iter().enumerate() {
            let top = |l: usize| {
                if l + 1 == layers.len() {
                    127
                } else if counted {
                    (127 * (l + 1) / layers.len()) as u8
                } else {
                    layers[l]
                }
            };
            let same: Vec<usize> = here.iter().copied().filter(|i| clues[*i].vel.unwrap_or(127) == *vel).collect();
            for (turn, i) in same.iter().enumerate() {
                patch.zones.push(Zone {
                    file: files[*i].display().to_string(),
                    root,
                    lo,
                    hi,
                    vlo: if l == 0 { 0 } else { top(l - 1) + 1 },
                    vhi: top(l),
                    turn: turn as u8,
                    turns: same.len().min(255) as u8,
                    ..Default::default()
                });
            }
        }
    }
    let pad = |i: usize, k: u8| Zone {
        file: files[i].display().to_string(),
        root: k,
        lo: k,
        hi: k,
        once: true,
        ..Default::default()
    };
    let loose = (0..files.len()).filter(|i| key(&clues[*i]).is_none());
    if roots.is_empty() && files.len() == 1 {
        // A single sound is played over the whole keyboard.
        patch.zones.push(Zone { file: files[0].display().to_string(), ..Default::default() });
    } else if roots.is_empty() {
        for (n, i) in loose.take(92).enumerate() {
            patch.zones.push(pad(i, 36 + n as u8));
        }
    } else {
        // Sounds without a note go to the keys outside the range of the others.
        let (low, high) = (roots[0] as usize, roots[roots.len() - 1] as usize);
        let free = (high + 7..128).chain((0..low.saturating_sub(6)).rev());
        let pads: Vec<Zone> = loose.zip(free).map(|(i, k)| pad(i, k as u8)).collect();
        for p in &pads {
            for z in &mut patch.zones {
                if p.root > z.root {
                    z.hi = z.hi.min(p.root - 1);
                } else {
                    z.lo = z.lo.max(p.root + 1);
                }
            }
        }
        patch.zones.extend(pads);
    }
    if patch.zones.len() < files.len() {
        patch.name += &format!(" ({} of {} samples)", patch.zones.len(), files.len());
    }
    patch
}
pub fn folder(dir: &Path) -> Result<Patch> {
    let mut files = vec![];
    fn visit(dir: &Path, files: &mut Vec<PathBuf>, depth: u8) {
        for item in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = item.path();
            let ext = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
            if crate::rack::AUDIO.contains(&ext.as_str()) && files.len() < 2000 {
                files.push(path);
            } else if depth < 3 && item.file_type().is_ok_and(|t| t.is_dir()) {
                visit(&path, files, depth + 1);
            }
        }
    }
    visit(dir, &mut files, 0);
    if files.is_empty() {
        return Err("No samples in that folder. Vault opens WAV, FLAC, OGG and MP3.".into());
    }
    let name = dir.file_name().unwrap_or_default().to_string_lossy().into();
    Ok(arrange(name, files))
}
// Reads the common part of the open SFZ format.
pub fn sfz(path: &Path) -> Result<Patch> {
    let text = String::from_utf8_lossy(&std::fs::read(path).map_err(err)?).into_owned();
    let patch = Patch { name: title(path), zones: regions(&text, path.parent().unwrap_or(Path::new(""))) };
    if patch.zones.is_empty() {
        return Err("This SFZ file has no regions that Vault can play.".into());
    }
    Ok(patch)
}
fn regions(text: &str, dir: &Path) -> Vec<Zone> {
    type Set = HashMap<String, String>;
    let mut scopes: [Set; 4] = Default::default();
    let mut at = 0;
    let mut zones = vec![];
    let mut root = String::new();
    let mut finish = |scopes: &[Set; 4], root: &str| {
        let get = |k: &str| scopes.iter().rev().find_map(|s| s.get(k)).map(|s| s.as_str());
        let num = |k: &str| get(k).and_then(|v| v.parse::<f32>().ok());
        let key = |k: &str| get(k).and_then(|v| v.parse::<u8>().ok().or_else(|| note_of(v)));
        let Some(file) = get("sample").filter(|f| !f.starts_with('*')) else {
            return;
        };
        if get("trigger").is_some_and(|t| t != "attack" && t != "first") {
            return;
        }
        let one = key("key");
        let number = |k: &str| num(k).map(|n| ((n as i64).rem_euclid(254) + 1) as u8);
        let pair = |a: &str, b: &str| Some([num(a)? as u32, num(b)? as u32]).filter(|l| l[1] > l[0]);
        let mode = get("loop_mode").unwrap_or("");
        zones.push(Zone {
            file: dir.join(format!("{root}{file}").replace('\\', "/")).display().to_string(),
            root: key("pitch_keycenter").or(one).unwrap_or(60),
            lo: key("lokey").or(one).unwrap_or(0),
            hi: key("hikey").or(one).unwrap_or(127),
            vlo: num("lovel").unwrap_or(0.) as u8,
            vhi: num("hivel").unwrap_or(127.) as u8,
            tune: num("tune").unwrap_or(0.) + num("transpose").unwrap_or(0.) * 100.,
            gain: num("volume").unwrap_or(0.).clamp(-60., 24.),
            pan: (num("pan").unwrap_or(0.) / 100.).clamp(-1., 1.),
            looped: pair("loop_start", "loop_end").filter(|_| mode.starts_with("loop")),
            turn: (num("seq_position").unwrap_or(1.) as u8).max(1) - 1,
            turns: (num("seq_length").unwrap_or(1.) as u8).max(1),
            once: mode == "one_shot",
            choke: number("group").unwrap_or(0),
            by: number("off_by").unwrap_or(255),
        });
    };
    for line in text.lines() {
        let line = line.split("//").next().unwrap_or("");
        let mut rest = line.trim();
        while !rest.is_empty() {
            if let Some(tag) = rest.strip_prefix('<') {
                let Some((name, after)) = tag.split_once('>') else {
                    break;
                };
                if at == 3 {
                    finish(&scopes, &root);
                }
                at = match name {
                    "global" => 0,
                    "master" => 1,
                    "group" => 2,
                    "region" => 3,
                    _ => 9,
                };
                scopes.iter_mut().skip(at).for_each(|s| s.clear());
                rest = after.trim_start();
                if name == "control" {
                    at = 8;
                }
                continue;
            }
            let Some((k, after)) = rest.split_once('=') else {
                break;
            };
            // A value may hold spaces. It ends before the next name or header.
            let mut end = after.len();
            if let Some(p) = after.find('<') {
                end = p;
            }
            if let Some(next) = after[..end].find('=') {
                end = after[..next].rfind(char::is_whitespace).unwrap_or(next);
            }
            let (k, v) = (k.trim().to_lowercase(), after[..end].trim().to_owned());
            if at == 8 && k == "default_path" {
                root = v;
            } else if at < 4 {
                scopes[at].insert(if k == "loopmode" { "loop_mode".into() } else { k }, v);
            }
            rest = after[end..].trim_start();
        }
    }
    if at == 3 {
        finish(&scopes, &root);
    }
    zones
}

const VOICES: usize = 48;
struct Voice {
    key: u8,
    held: bool,
    age: u64,
    sample: Arc<Sample>,
    pos: f64,
    rate: f64,
    // Pitch that still has to glide away, in semitones.
    slide: f32,
    span: Option<(f64, f64)>,
    once: bool,
    choke: u8,
    gain: Frame,
    open: f32,
    amp: f32,
    rising: bool,
    sweep: f32,
    // Falls to zero when the voice has to make room.
    leave: f32,
    going: bool,
    z: [[f32; 2]; 2],
    cut: Cut,
}
#[derive(Default, Clone, Copy)]
struct Coeff {
    attack: f32,
    decay: f32,
    release: f32,
    sweep: f32,
    glide: f32,
    quick: f32,
    tune: f64,
}
pub struct Vault {
    slot: Arc<Slot>,
    voices: Vec<Voice>,
    pub queue: Vec<(usize, u8, f32)>,
    clock: u64,
    turns: [u32; 128],
    lfo: f32,
    dice: u32,
    last: Option<u8>,
    held: [bool; 128],
    c: Coeff,
    chorus: super::Ensemble,
    echo: Box<super::space::Repeats>,
    hall: Box<super::space::Hall>,
    hall_v: Vec<f32>,
    echo_v: Vec<f32>,
}
impl Vault {
    pub fn new(data: &[u8], sr: f32, bpm: f32) -> Self {
        let list = |p: &[Param]| p.iter().map(|p| p.default).collect::<Vec<_>>();
        let (mut hall_v, mut echo_v) = (list(super::space::REVERB), list(super::space::DELAY));
        use super::space::{echo, hall};
        hall_v[hall::MIX] = 1.;
        hall_v[hall::LOW] = 200.;
        echo_v[echo::MIX] = 1.;
        echo_v[echo::PONG] = 1.;
        echo_v[echo::TIME] = 6.;
        echo_v[echo::FEEDBACK] = 0.4;
        echo_v[echo::LOW] = 260.;
        echo_v[echo::HIGH] = 5200.;
        let mut s = Self {
            slot: fetch(data),
            voices: Vec::with_capacity(VOICES + 16),
            queue: Vec::with_capacity(128),
            clock: 0,
            turns: [0; 128],
            lfo: 0.,
            dice: 0x1234567,
            last: None,
            held: [false; 128],
            c: Coeff::default(),
            chorus: super::Ensemble::new(sr),
            echo: Box::new(super::space::Repeats::new(sr, bpm)),
            hall: Box::new(super::space::Hall::new(sr)),
            hall_v,
            echo_v,
        };
        s.echo.set(&s.echo_v, sr * 15. / bpm, sr);
        s
    }
    // Keeps what is ringing when only the settings of the instrument changed.
    pub fn follow(&mut self, new: &Self) {
        self.slot = new.slot.clone();
    }
    pub fn busy(&self) -> bool {
        !self.voices.is_empty()
    }
    pub fn release(&mut self) {
        self.queue.clear();
        self.held = [false; 128];
        for v in &mut self.voices {
            v.held = false;
            v.going |= v.once;
        }
    }
    pub fn set(&mut self, v: &[f32], sr: f32) {
        self.c = Coeff {
            attack: 1. / (v[ATTACK] * sr),
            decay: 1. - (-3. / (v[DECAY] * sr)).exp(),
            release: 1. - (-5. / (v[RELEASE] * sr)).exp(),
            sweep: 1. - (-3. / (v[SWEEP_TIME] * sr)).exp(),
            glide: 1. - (-4. / (v[GLIDE] * sr)).exp(),
            quick: 1. / (0.006 * sr),
            tune: ((v[TUNE] + v[FINE] * 0.01) as f64 / 12.).exp2(),
        };
        use super::space::hall;
        let (mode, decay, size) =
            [(0., 0.6, 0.6), (2., 1.7, 0.7), (3., 2.8, 0.85), (4., 5.5, 1.)][(v[SPACE] as usize).min(3)];
        let next = [(hall::MODE, mode), (hall::DECAY, decay), (hall::SIZE, size)];
        if next.iter().any(|(k, x)| self.hall_v[*k] != *x) || self.clock == 0 {
            next.iter().for_each(|(k, x)| self.hall_v[*k] = *x);
            self.hall.set(&self.hall_v, sr);
        }
    }
    fn roll(&mut self) -> f32 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 17;
        self.dice ^= self.dice << 5;
        self.dice as i32 as f32 / 2147483648.
    }
    pub fn on(&mut self, key: u8, vel: f32, v: &[f32], sr: f32) {
        let slot = self.slot.clone();
        let Some(bank) = slot.bank() else {
            return;
        };
        self.clock += 1;
        self.held[key as usize & 127] = true;
        let from = self.last.replace(key).filter(|_| v[GLIDE] > 0.002);
        let single = v[PLAY] > 0.5;
        if v[PLAY] > 1.5 {
            // Legato: a sounding note only moves to its new pitch when the sample allows it.
            // All layers of the note move together.
            let near = |o: &Voice| o.held && !o.going && o.key.abs_diff(key) <= 7;
            if self.voices.iter().any(near) {
                for o in self.voices.iter_mut().filter(|o| near(o)) {
                    o.rate *= ((key as f64 - o.key as f64) / 12.).exp2();
                    o.slide = if v[GLIDE] > 0.002 { o.key as f32 - key as f32 + o.slide } else { 0. };
                    o.key = key;
                }
                return;
            }
        }
        for o in &mut self.voices {
            if single {
                o.going = true;
            } else if o.key == key {
                o.held = false;
            }
        }
        let velocity = (vel * 127.).round().clamp(1., 127.) as u8;
        // Every key takes its own turns.
        let turn = self.turns[key as usize & 127];
        self.turns[key as usize & 127] = turn.wrapping_add(1);
        let human = v[HUMAN];
        for (z, s) in &bank.zones {
            if !(z.lo..=z.hi).contains(&key)
                || !(z.vlo..=z.vhi).contains(&velocity)
                || z.turns > 1 && turn % z.turns as u32 != z.turn as u32
                || s.frames.len() < 8
            {
                continue;
            }
            if z.choke > 0 {
                let choke = z.choke;
                // Layers of the same stroke leave each other alone.
                let now = self.clock;
                let hit = self.voices.iter_mut().filter(|o| o.choke == choke && o.age != now);
                hit.for_each(|o| o.going = true);
            }
            if self.voices.iter().filter(|o| !o.going).count() >= VOICES {
                let oldest = self.voices.iter_mut().filter(|o| !o.going).min_by_key(|o| (o.held, o.age));
                if let Some(o) = oldest {
                    o.going = true;
                }
            }
            if self.voices.len() == self.voices.capacity() {
                break;
            }
            let cents = z.tune + self.roll() * human * 7.;
            let level = 10f32.powf((z.gain + self.roll() * human * 2.5) * 0.05);
            // Quiet notes sit about 30 dB below loud ones at full sensitivity.
            let vel_gain = 1. - v[VELOCITY] + v[VELOCITY] * vel.powf(1.7);
            let g = level * vel_gain * 0.9;
            let semis = key as f32 - z.root as f32 + cents * 0.01;
            let back = v[REVERSE] > 0.5;
            let start = v[START] as f64 * s.frames.len() as f64;
            self.voices.push(Voice {
                key,
                held: true,
                age: self.clock,
                sample: s.clone(),
                pos: start,
                rate: (semis as f64 / 12.).exp2() * s.hz as f64 / sr as f64,
                slide: from.map_or(0., |f| f as f32 - key as f32),
                span: z.looped.filter(|_| !back && !z.once).and_then(|[a, b]| {
                    let b = b.min(s.frames.len() as u32);
                    (b > a + 16).then_some((a as f64, b as f64))
                }),
                once: z.once,
                choke: match z.by {
                    0 => z.choke,
                    255 => 0,
                    by => by,
                },
                gain: [g * (1. - z.pan).min(1.), g * (1. + z.pan).min(1.)],
                // Soft notes are darker.
                open: (-(1. - vel) * v[TOUCH] * 5.).exp2(),
                amp: 0.,
                rising: true,
                sweep: 1.,
                leave: 1.,
                going: false,
                z: [[0.; 2]; 2],
                cut: Default::default(),
            });
        }
    }
    pub fn off(&mut self, key: u8, v: &[f32]) {
        self.held[key as usize & 127] = false;
        if v[PLAY] > 0.5 {
            // Letting go of the last key returns to one that is still down.
            if self.voices.iter().any(|o| o.key == key && o.held && !o.going) {
                if let Some(k) = (0..128u8).rev().find(|k| self.held[*k as usize]) {
                    for o in self.voices.iter_mut().filter(|o| o.key == key && o.held && !o.going) {
                        o.rate *= ((k as f64 - key as f64) / 12.).exp2();
                        o.slide = if v[GLIDE] > 0.002 { key as f32 - k as f32 } else { 0. };
                        o.key = k;
                    }
                    self.last = Some(k);
                    return;
                }
            }
        }
        self.voices.iter_mut().filter(|o| o.key == key).for_each(|o| o.held = false);
    }
    pub fn run(&mut self, v: &[f32], sr: f32) -> Frame {
        let c = self.c;
        self.lfo = (self.lfo + v[RATE] / sr).fract();
        let lfo = (TAU * self.lfo).sin();
        let bend = c.tune * (1. + (lfo * v[VIBRATO] * 0.03) as f64);
        let back = v[REVERSE] > 0.5;
        let filtered = v[CUTOFF] < 19000. || v[TOUCH] > 0. || v[SWEEP] > 0.;
        let k = 1.414 - 1.33 * v[RESONANCE];
        let mut mix = [0f32; 2];
        for o in &mut self.voices {
            if o.held || o.once {
                if o.rising {
                    o.amp += c.attack;
                    if o.amp >= 1. {
                        o.amp = 1.;
                        o.rising = false;
                    }
                } else {
                    o.amp += (v[SUSTAIN] - o.amp) * c.decay;
                }
            } else {
                o.amp -= o.amp * c.release;
            }
            if o.going {
                o.leave -= c.quick;
            }
            let data = &o.sample.frames;
            let (i, u) = (o.pos as usize, o.pos.fract() as f32);
            let inside = !back && i > 0 && o.span.is_none_or(|(_, b)| i + 2 < b as usize);
            let at = |i: usize| -> Frame {
                if back {
                    data.len().checked_sub(i + 1).map_or([0.; 2], |i| data[i])
                } else {
                    data.get(i).copied().unwrap_or([0.; 2])
                }
            };
            let after = |i: usize| match o.span {
                Some((a, b)) if i >= b as usize => at(i - (b - a) as usize),
                _ => at(i),
            };
            // Almost always the four samples stand side by side.
            let (p0, p1, p2, p3) = match data.get(i.wrapping_sub(1)..i + 3) {
                Some(&[a, b, c, d]) if inside => (a, b, c, d),
                _ => (at(i.saturating_sub(1)), at(i), after(i + 1), after(i + 2)),
            };
            let mut y = [0f32; 2];
            for ch in 0..2 {
                let (a, b, d, e) = (p0[ch], p1[ch], p2[ch], p3[ch]);
                let c1 = 0.5 * (d - a);
                let c2 = a - 2.5 * b + 2. * d - 0.5 * e;
                let c3 = 0.5 * (e - a) + 1.5 * (b - d);
                y[ch] = ((c3 * u + c2) * u + c1) * u + b;
            }
            let mut rate = o.rate * bend;
            if o.slide != 0. {
                rate *= (o.slide as f64 / 12.).exp2();
                o.slide = if o.slide.abs() < 0.002 { 0. } else { o.slide - o.slide * c.glide };
            }
            o.pos += rate;
            if let Some((a, b)) = o.span {
                while o.pos >= b {
                    o.pos -= b - a;
                }
            }
            if filtered {
                o.sweep -= o.sweep * c.sweep;
                let up = if v[SWEEP] > 0. { (v[SWEEP] * o.sweep * 6.).exp2() } else { 1. };
                let g = o.cut.at((v[CUTOFF] * o.open * up).clamp(30., sr * 0.42), sr);
                let a1 = 1. / (1. + g * (g + k));
                for ch in 0..2 {
                    let v3 = y[ch] - o.z[ch][1];
                    let v1 = a1 * o.z[ch][0] + a1 * g * v3;
                    let v2 = o.z[ch][1] + g * v1;
                    o.z[ch] = [snap(2. * v1 - o.z[ch][0]), snap(2. * v2 - o.z[ch][1])];
                    y[ch] = v2;
                }
            }
            let g = o.amp * o.leave.max(0.);
            mix[0] += y[0] * o.gain[0] * g;
            mix[1] += y[1] * o.gain[1] * g;
        }
        self.voices.retain(|o| {
            o.leave > 0.
                && (o.span.is_some() || o.pos < o.sample.frames.len() as f64)
                && (o.held || o.once || o.amp > 0.0001)
        });
        if v[DRIVE] > 0. {
            let g = 1. + v[DRIVE] * 11.;
            mix = mix.map(|x| (x * g).tanh() / g.powf(0.6));
        }
        if v[TREMOLO] > 0. {
            // From side to side, like the amplifier of a stage piano.
            mix[0] *= 1. - v[TREMOLO] * 0.5 * (1. + lfo) * 0.8;
            mix[1] *= 1. - v[TREMOLO] * 0.5 * (1. - lfo) * 0.8;
        }
        if v[CHORUS] > 0. {
            let wet = self.chorus.run(mix, 0.6, 0.5, 0., sr);
            for k in 0..2 {
                mix[k] += (wet[k] - mix[k]) * v[CHORUS] * 0.6;
            }
        }
        if v[WIDTH] != 1. {
            let (m, s) = ((mix[0] + mix[1]) * 0.5, (mix[0] - mix[1]) * 0.5 * v[WIDTH]);
            mix = [m + s, m - s];
        }
        let dry = mix;
        if v[DELAY] > 0. {
            let wet = self.echo.run(dry, &self.echo_v, sr);
            for k in 0..2 {
                mix[k] += wet[k] * v[DELAY] * 0.7;
            }
        }
        if v[REVERB] > 0. {
            let wet = self.hall.run(mix, &self.hall_v, sr);
            for k in 0..2 {
                mix[k] += wet[k] * v[REVERB] * 1.2;
            }
        }
        // Around the level of the other synthesizers at the default volume.
        mix.map(|x| x * v[VOLUME] * 1.6)
    }
    // One bit for every key that sounds, for the keyboard on screen.
    pub fn lit(&self) -> [u32; 4] {
        let mut bits = [0u32; 4];
        for o in self.voices.iter().filter(|o| (o.held || o.once && o.amp > 0.3) && !o.going) {
            bits[o.key as usize / 32 & 3] |= 1 << (o.key % 32);
        }
        bits
    }
}

#[cfg(test)]
mod checks {
    use super::*;
    use crate::{native::{encode, Kind, Unit}, host::N};
    const HZ: f32 = 44100.;
    fn sine(key: f32, seconds: f32) -> Vec<Frame> {
        let f = 440. * ((key - 69.) / 12.).exp2();
        (0..(seconds * HZ) as usize)
            .map(|i| [(TAU * f * i as f32 / HZ).sin() * 0.5; 2])
            .collect()
    }
    fn write(path: &Path, x: &[Frame]) {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: HZ as u32,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        x.iter().flatten().for_each(|v| w.write_sample(*v).unwrap());
        w.finalize().unwrap();
    }
    // Plays one held note without effects and returns what comes out at 48 kHz.
    fn play(data: &[u8], key: u8, vel: f32, seconds: f32) -> Vec<Frame> {
        let kind = Kind::Vault;
        let mut v = kind.values(data);
        for i in [REVERB, DELAY, CHORUS, TREMOLO, DRIVE, HUMAN, TOUCH, VIBRATO] {
            v[i] = 0.;
        }
        v[ATTACK] = 0.001;
        let slot = kind.restore(&join(&v, split(data).1));
        fetch(&slot.data).wait();
        let mut u = Unit::new(&slot, 48000., 120.).unwrap();
        u.note(key, vel);
        let mut out = vec![];
        while out.len() < (seconds * 48000.) as usize {
            let mut x = [[0.; 2]; N];
            u.process(&slot, &mut x, 0.);
            out.extend(x);
        }
        out
    }
    // Pitch in cents away from a key, by the strongest match around it.
    fn cents_off(x: &[Frame], key: u8) -> f32 {
        let f = 440. * ((key as f32 - 69.) / 12.).exp2();
        let power = |cents: f32| {
            let w = TAU as f64 * (f * (cents / 1200.).exp2()) as f64 / 48000.;
            let n = x.len() as f64;
            let (mut a, mut b) = (0f64, 0f64);
            for (i, s) in x.iter().enumerate() {
                let hann = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
                let (sn, cs) = (w * i as f64).sin_cos();
                a += (s[0] + s[1]) as f64 * hann * cs;
                b += (s[0] + s[1]) as f64 * hann * sn;
            }
            a * a + b * b
        };
        (-30..=30).map(|c| c as f32 * 2.).map(|c| (power(c), c)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap().1
    }
    #[test]
    fn instruments_are_in_tune() {
        std::thread::scope(|s| {
            for (i, m) in shelf::SHELF.iter().enumerate().filter(|m| m.1.group != "Drums") {
                s.spawn(move || {
                    let mid = (m.keys.0 + m.keys.1) / 2;
                    // Keys between two samples are moved the furthest.
                    for key in [mid, mid + 1, mid + 2, m.keys.0 + 5, m.keys.1 - 6] {
                        let x = play(&encode(&ready(i)), key, 0.8, 1.1);
                        let off = cents_off(&x[9600.min(x.len() / 4)..], key);
                        assert!(off.abs() <= 14., "{} plays key {key} {off} cents off", m.name);
                    }
                });
            }
        });
    }
    #[test]
    fn held_notes_do_not_click_or_fade() {
        for name in ["String Ensemble", "Solo Cello", "Brass Section", "Flute", "Choir Aah", "Choir Ooh", "Solo Violin", "Trumpet", "Alto Sax", "Accordion", "Drawbar Organ", "Choir Mmm", "Erhu", "Shakuhachi", "Violin Section", "Crystal Glass"] {
            let i = shelf::SHELF.iter().position(|m| m.name == name).unwrap();
            let key = 65.clamp(shelf::SHELF[i].keys.0, shelf::SHELF[i].keys.1);
            let x = play(&encode(&ready(i)), key, 0.9, 13.);
            // The largest step between two samples stays where it is on both sides of the loop.
            let step = |a: usize, b: usize| {
                x[a * 48000..b * 48000].windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0f32, f32::max)
            };
            let level = |a: usize, b: usize| {
                let x = &x[a * 48000..b * 48000];
                (x.iter().map(|f| f[0] * f[0]).sum::<f32>() / x.len() as f32).sqrt()
            };
            assert!(step(4, 13) < step(1, 4) * 1.35, "{name} clicks: {} {}", step(1, 4), step(4, 13));
            let ratio = level(9, 13) / level(1, 4);
            assert!((0.7..1.4).contains(&ratio), "{name} changes its level by {ratio}");
        }
    }
    #[test]
    fn file_names_tell_the_notes() {
        assert_eq!([note_of("C3"), note_of("F#2"), note_of("Bb4"), note_of("A-1")], [Some(48), Some(42), Some(70), Some(9)]);
        assert_eq!([note_of("Kick"), note_of("C"), note_of("G12"), note_of("")], [None; 4]);
        let files = |l: &[&str]| l.iter().map(PathBuf::from).collect::<Vec<_>>();
        let p = arrange("x".into(), files(&["Piano C3 v1.wav", "Piano C3 v2.wav", "Piano C4 v1.wav", "Piano C4 v2.wav"]));
        assert_eq!(p.zones.len(), 4);
        for key in 0..128u8 {
            for vel in 1..128u8 {
                let n = p.zones.iter().filter(|z| (z.lo..=z.hi).contains(&key) && (z.vlo..=z.vhi).contains(&vel)).count();
                assert_eq!(n, 1, "key {key} velocity {vel}");
            }
        }
        let turns = arrange("x".into(), files(&["Snare D2 rr1.wav", "Snare D2 rr2.wav", "Snare D2 rr3.wav"]));
        assert_eq!(turns.zones.iter().map(|z| (z.turn, z.turns)).collect::<Vec<_>>(), [(0, 3), (1, 3), (2, 3)]);
        let kit = arrange("x".into(), files(&["Kick.wav", "Snare.wav", "Hat.wav"]));
        assert_eq!(kit.zones.iter().map(|z| z.root).collect::<Vec<_>>(), [36, 37, 38]);
        assert!(kit.zones.iter().all(|z| z.once));
        let one = arrange("x".into(), files(&["Rain.wav"]));
        assert_eq!((one.zones[0].lo, one.zones[0].hi), (0, 127));
        // Names in other alphabets must not stop the reading.
        arrange("x".into(), files(&["ação é.wav", "Dó 3.wav", "日本.wav", "É-C3.wav"]));
    }
    #[test]
    fn sfz_files_open() {
        let text = "// test\n<control> default_path=Samples/\n<global> ampeg_release=0.4\n<group> lovel=0 hivel=80 tune=5\n\
            <region> sample=soft one.wav key=60\n<group> lovel=81\n<region> sample=hard.wav lokey=c4 hikey=e4 pitch_keycenter=d4 loop_mode=loop_continuous loop_start=100 loop_end=900\n\
            <region> sample=off.wav trigger=release key=60\n<region> sample=*sine key=2";
        let z = regions(text, Path::new("dir"));
        assert_eq!(z.len(), 2);
        assert!(z[0].file.replace('\\', "/").ends_with("dir/Samples/soft one.wav"), "{}", z[0].file);
        assert_eq!((z[0].root, z[0].vhi, z[0].tune), (60, 80, 5.));
        assert_eq!((z[1].lo, z[1].root, z[1].hi, z[1].vlo, z[1].looped), (60, 62, 64, 81, Some([100, 900])));
        for bad in ["<region", "<region>", "<region> sample=", "=", "<region> sample=a key=999 seq_length=0", "<é> ç=ã <region>sample=ü.wav"] {
            regions(bad, Path::new(""));
        }
    }
    #[test]
    fn own_samples_survive_a_session() {
        let dir = std::env::temp_dir().join(format!("rustle-vault-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        write(&dir.join("Tone C4.wav"), &sine(60., 1.5));
        write(&dir.join("Tone C5.wav"), &sine(72., 1.5));
        let patch = folder(&dir).unwrap();
        assert_eq!(patch.zones.len(), 2);
        let mut v = ready(0);
        v[INSTRUMENT] = OWN as f32;
        let data = join(&v, Some(&serde_json::to_string(&patch).unwrap()));
        assert_eq!(self::patch(&Kind::Vault.restore(&data).data).unwrap(), patch);
        assert_eq!(Kind::Vault.values(&data)[INSTRUMENT] as usize, OWN);
        for key in [57, 60, 63, 70, 74] {
            let off = cents_off(&play(&data, key, 1., 0.6)[4800..], key);
            assert!(off.abs() <= 4., "key {key} is {off} cents off");
        }
        // Lost files are named and do not stop anything.
        let mut lost = patch.clone();
        lost.zones[0].file += ".gone";
        let slot = fetch(&join(&v, Some(&serde_json::to_string(&lost).unwrap())));
        assert_eq!(slot.wait().missing.len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
        for bad in [&b"VLT1"[..], b"\xff\xff\xff\xffVLT1", b"abc\x02\0\0\0VLT1"] {
            Kind::Vault.values(bad);
            self::patch(bad);
        }
    }
    #[test]
    fn many_notes_stay_cheap() {
        let mut slot = Kind::Vault.insert();
        slot.data = encode(&ready(0));
        fetch(&slot.data).wait();
        let mut u = Unit::new(&slot, 48000., 120.).unwrap();
        for k in 0..70 {
            u.note(30 + k, 0.9);
        }
        let from = std::time::Instant::now();
        let mut top = 0f32;
        for _ in 0..48000 / N {
            let mut x = [[0.; 2]; N];
            u.process(&slot, &mut x, 0.);
            top = x.iter().flatten().fold(top, |m, v| m.max(v.abs()));
        }
        println!("a second with every voice takes {:?}, peak {top}", from.elapsed());
        assert!(top.is_finite() && top < 30.);
    }
    fn rig(name: &str, zones: Vec<Zone>, set: &[(usize, f32)]) -> (Unit, crate::host::Insert) {
        let f = std::env::temp_dir().join(format!("rustle-rig-{}-{name}.wav", std::process::id()));
        write(&f, &sine(60., 8.));
        let zones = zones.into_iter().map(|z| Zone { file: f.display().to_string(), ..z }).collect();
        let mut v = ready(0);
        (v[INSTRUMENT], v[REVERB]) = (OWN as f32, 0.);
        set.iter().for_each(|(k, x)| v[*k] = *x);
        let patch = serde_json::to_string(&Patch { name: "x".into(), zones }).unwrap();
        let slot = Kind::Vault.restore(&join(&v, Some(&patch)));
        assert!(fetch(&slot.data).wait().missing.is_empty());
        std::fs::remove_file(f).unwrap();
        (Unit::new(&slot, 48000., 120.).unwrap(), slot)
    }
    // Loudest sample on each side in the last tenth of a second.
    fn level(u: &mut Unit, slot: &crate::host::Insert, seconds: f32) -> [f32; 2] {
        let n = (seconds * 48000.) as usize / N;
        let mut top = [0f32; 2];
        for k in 0..n {
            let mut x = [[0.; 2]; N];
            u.process(slot, &mut x, 0.);
            if k + 4800 / N >= n {
                x.iter().for_each(|f| (0..2).for_each(|c| top[c] = top[c].max(f[c].abs())));
            }
        }
        top
    }
    #[test]
    fn layers_move_and_stop_together() {
        for mode in [1., 2.] {
            let l = Zone { looped: Some([1000, 300000]), ..Default::default() };
            let pair = vec![Zone { pan: -1., ..l.clone() }, Zone { pan: 1., ..l }];
            let (mut u, s) = rig(&format!("mono{mode}"), pair, &[(PLAY, mode)]);
            for (key, vel) in [(60, 0.9), (62, 0.9), (62, 0.)] {
                u.note(key, vel);
                assert!(level(&mut u, &s, 0.3).iter().all(|v| *v > 0.1));
            }
            u.note(60, 0.);
            assert_eq!(level(&mut u, &s, 6.), [0.; 2]);
        }
    }
    #[test]
    fn stop_ends_samples_that_play_to_the_end() {
        for looped in [None, Some([1000, 300000])] {
            let zone = Zone { once: true, looped, ..Default::default() };
            let (mut u, s) = rig(&format!("once{}", looped.is_some()), vec![zone], &[]);
            u.note(60, 0.9);
            u.note(60, 0.);
            assert!(level(&mut u, &s, 0.5)[0] > 0.1);
            u.release();
            assert_eq!(level(&mut u, &s, 0.3), [0.; 2]);
            u.note(60, 0.9);
            assert_eq!(level(&mut u, &s, 9.), [0.; 2], "a sample that never ends");
        }
    }
    #[test]
    fn a_choke_spares_its_own_stroke() {
        let text = "<region> sample=l.wav key=46 pan=-100 group=2 off_by=1\n\
            <region> sample=r.wav key=46 pan=100 group=2 off_by=1\n<region> sample=c.wav key=42 group=1 volume=-60";
        let z = regions(text, Path::new(""));
        let (mut u, s) = rig("choke", z, &[]);
        u.note(46, 0.9);
        assert!(level(&mut u, &s, 0.3).iter().all(|v| *v > 0.1));
        u.note(42, 0.9);
        assert!(level(&mut u, &s, 0.3).iter().all(|v| *v < 0.01));
    }
    #[test]
    fn keys_take_their_own_turns() {
        let z = |turn, pan| Zone { lo: 36, hi: 36, turn, turns: 2, pan, once: true, ..Default::default() };
        let hat = Zone { lo: 42, hi: 42, gain: -60., once: true, ..Default::default() };
        let (mut u, s) = rig("turns", vec![z(0, -1.), z(1, 1.), hat], &[]);
        let crate::native::Dsp::Vault(v) = &mut u.dsp else { panic!() };
        let set = Kind::Vault.values(&s.data);
        for k in 0..6 {
            v.on(36, 0.9, &set, 48000.);
            let gain = v.voices.last().unwrap().gain;
            assert_eq!(gain[0] > gain[1], k % 2 == 0);
            v.on(42, 0.9, &set, 48000.);
        }
    }
    #[test]
    fn no_file_vanishes() {
        let list = (1..=40).map(|i| PathBuf::from(format!("Kick {i:02}.wav"))).collect();
        let p = arrange("Kicks".into(), list);
        assert!(p.zones.len() == 40 && p.zones.iter().all(|z| z.once && z.lo == z.hi));
        let mut list: Vec<PathBuf> = (1..6).map(|i| PathBuf::from(format!("Bass C{i}.wav"))).collect();
        list.extend(["Kick.wav", "Snare.wav", "Hat.wav"].map(PathBuf::from));
        let p = arrange("x".into(), list);
        assert_eq!(p.zones.len(), 8);
        for key in 0..128u8 {
            assert!(p.zones.iter().filter(|z| (z.lo..=z.hi).contains(&key)).count() <= 1, "key {key}");
        }
        let many = (0..100).map(|i| PathBuf::from(format!("Hit {}.wav", "x".repeat(i + 1)))).collect();
        assert_eq!(arrange("Hits".into(), many).name, "Hits (92 of 100 samples)");
    }
    #[test]
    fn a_silent_track_never_stops_an_export() {
        let mut p = crate::project::Project::blank();
        let mut t = crate::project::Track::new(crate::project::Sound::Keys, 0);
        let zone = Zone { file: "Z:/gone/x.wav".into(), ..Default::default() };
        let patch = serde_json::to_string(&Patch { name: "x".into(), zones: vec![zone] }).unwrap();
        let mut v = ready(0);
        v[INSTRUMENT] = OWN as f32;
        t.instrument = Some(Kind::Vault.restore(&join(&v, Some(&patch))));
        p.tracks = vec![t];
        assert!(p.offline(48000).is_err());
        p.tracks[0].mute = true;
        assert!(p.offline(48000).is_ok());
    }
}
