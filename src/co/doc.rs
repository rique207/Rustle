// A song as a flat list of small values, each with a name that is the same for everybody.
// Two people who change different things never disturb each other, and for the same thing
// the last one wins. The host puts all changes in one order, so everybody gets the same song.
use crate::{
    host::Insert,
    native::Kind,
    project::{Clip, Frame, Note, Project, Routing, Track},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering::Relaxed},
        Arc, OnceLock,
    },
};

pub type Hash = [u8; 32];
pub type Doc = BTreeMap<Key, Vec<u8>>;
pub type Edit = Vec<(Key, Option<Vec<u8>>)>;
pub type Audio = Arc<crate::wave::Wave>;
// The master has the same name in every song.
pub const BUS: u64 = 1;
// No recording is longer than this, and nobody can claim so to fill the memory.
pub const LONGEST: usize = 100_000_000;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
pub enum Key {
    Song(String),
    Track(u64, String),
    Pattern(u64, u64),
    Slot(u64, u64, u8),
    Note(u64, u64, u64),
    Clip(u64, u64),
}
impl Key {
    pub fn track(&self) -> Option<u64> {
        match self {
            Key::Song(_) => None,
            Key::Track(t, _) | Key::Pattern(t, _) | Key::Slot(t, ..) | Key::Note(t, ..) | Key::Clip(t, _) => Some(*t),
        }
    }
}
// Listening to one track alone is up to everybody.
pub const MUTE: &str = "mute";
const OWN: [&str; 5] = ["patterns", "clips", "audio", "inserts", "solo"];
const SLOT: [u8; 5] = [0, 1, 2, 3, 4];
// An instrument is the slot with this number.
pub const SYNTH: u64 = 0;

pub fn fresh() -> u64 {
    use std::hash::{BuildHasher, RandomState};
    static SEED: OnceLock<u64> = OnceLock::new();
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let seed = *SEED.get_or_init(|| RandomState::new().hash_one(std::process::id()));
    let mut z = seed.wrapping_add(NEXT.fetch_add(1, Relaxed).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (z ^ (z >> 31)).max(2)
}
// Every track gets a name of its own. A copy of a track is a new one.
pub fn name_tracks(p: &mut Project) {
    let mut seen = HashSet::new();
    for t in &mut p.tracks {
        if t.id <= BUS || !seen.insert(t.id) {
            t.id = fresh();
            seen.insert(t.id);
        }
    }
    p.bus.id = BUS;
}

// Names of everything inside the tracks, in the order of the song in memory.
#[derive(Default, Clone)]
pub struct Names(pub HashMap<u64, Inner>);
#[derive(Default, Clone)]
pub struct Inner {
    pub patterns: Vec<(u64, Vec<u64>)>,
    pub clips: Vec<u64>,
    pub slots: Vec<u64>,
}
// What is still the same keeps its name. What was changed in place keeps it as well.
fn follow(names: &[u64], old: impl Fn(u64) -> Option<Vec<u8>>, new: &[Vec<u8>]) -> Vec<u64> {
    let was: Vec<_> = names.iter().map(|n| old(*n)).collect();
    let mut out = vec![0; new.len()];
    let mut used = vec![false; names.len()];
    for (k, v) in new.iter().enumerate() {
        if was.get(k).is_some_and(|w| w.as_ref() == Some(v)) {
            (out[k], used[k]) = (names[k], true);
        }
    }
    if out.contains(&0) {
        let mut rest: HashMap<&[u8], Vec<usize>> = HashMap::new();
        for (k, w) in was.iter().enumerate().rev().filter(|(k, _)| !used[*k]) {
            if let Some(w) = w {
                rest.entry(w).or_default().push(k);
            }
        }
        for (k, v) in new.iter().enumerate().filter(|(k, _)| out[*k] == 0).collect::<Vec<_>>() {
            if let Some(j) = rest.get_mut(&v[..]).and_then(Vec::pop) {
                (out[k], used[j]) = (names[j], true);
            }
        }
        // As many as there were: they were changed, one by one. Otherwise only the count tells.
        let mut left = (0..names.len()).filter(|k| !used[*k]).collect::<Vec<_>>().into_iter();
        for o in out.iter_mut().filter(|o| **o == 0) {
            *o = left.next().map_or_else(fresh, |j| names[j]);
        }
    }
    out
}
pub fn json(v: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(v).unwrap_or_default()
}
fn pack(v: &impl Serialize) -> Vec<u8> {
    bincode::serialize(v).unwrap_or_default()
}
pub fn read<'a, T: Deserialize<'a>>(v: &'a [u8]) -> Option<T> {
    serde_json::from_slice(v).ok()
}
fn unpack<T: serde::de::DeserializeOwned>(v: &[u8]) -> Option<T> {
    use bincode::Options;
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(v.len() as u64)
        .deserialize(v)
        .ok()
}
// A sound that a clip carries along, without its audio.
#[derive(Serialize, Deserialize)]
struct Carried {
    look: Track,
    native: crate::project::Native,
    audio: (Hash, usize),
}
#[derive(Serialize, Deserialize)]
struct Placed {
    clip: Clip,
    pattern: u64,
    carried: Option<Vec<u8>>,
}
fn bare(t: &Track) -> Track {
    Track { audio: Arc::default(), ..t.clone() }
}

pub type Sums<'a> = &'a dyn Fn(&Audio) -> Option<Hash>;
// None while the sum of some audio is not known yet.
pub fn of(p: &Project, names: &mut Names, old: &Doc, sums: Sums) -> Option<Doc> {
    let mut doc = Doc::new();
    let mut song = |k: &str, v: Vec<u8>| doc.insert(Key::Song(k.into()), v);
    song("bpm", json(&p.bpm));
    song("bars", json(&p.bars));
    song("master", json(&p.master));
    song("swing", json(&p.swing));
    song("order", json(&p.tracks.iter().map(|t| t.id).collect::<Vec<_>>()));
    let ids: Vec<u64> = p.tracks.iter().map(|t| t.id).collect();
    let mut carried: HashMap<*const Track, Vec<u8>> = HashMap::new();
    for t in p.tracks.iter().chain([&p.bus]) {
        let id = t.id;
        let was = names.0.remove(&id).unwrap_or_default();
        let mut now = Inner::default();
        let light = Track { patterns: vec![], clips: vec![], inserts: vec![], audio: Arc::default(), ..t.clone() };
        let Ok(Value::Object(fields)) = serde_json::to_value(&light) else { return None };
        for (k, v) in fields.iter().filter(|(k, _)| !OWN.contains(&k.as_str())) {
            let k = Key::Track(id, k.clone());
            // Everybody mutes for themselves. The list keeps how it was in the beginning, for
            // those who come in later.
            let first = old.get(&k).filter(|_| matches!(&k, Key::Track(_, k) if k == MUTE)).cloned();
            doc.insert(k, first.unwrap_or_else(|| json(v)));
        }
        let mut field = |k: &str, v: Vec<u8>| doc.insert(Key::Track(id, k.into()), v);
        if !t.audio.is_empty() {
            field("audio", json(&(sums(&t.audio)?, t.audio.len())));
        }
        let to = |j: usize| ids.get(j).copied();
        let sends: Vec<_> = t.routing.sends.iter().filter_map(|s| Some((to(s.0)?, s.1, s.2))).collect();
        field("routing", json(&(t.routing.parent.and_then(to), sends, t.routing.cut)));
        field("bus", json(&t.bus));
        field("icon", json(&crate::badge::name(t.icon)));
        field("bands", json(&(t.native.bands, t.native.pulse)));
        let mut lanes: HashMap<&str, usize> = HashMap::new();
        for l in &t.native.lanes {
            let n = lanes.entry(&l.0).or_default();
            field(&format!("lane{n}/{}", l.0), json(l));
            *n += 1;
        }
        // Everybody has recording channels of their own. Version 1.6.6 shared them, and what it
        // sent stays in the list as it is.
        if let Some((k, v)) = old.get_key_value(&Key::Track(id, format!("lane0/{}", crate::project::REC))) {
            doc.insert(k.clone(), v.clone());
        }
        for (k, notes) in t.patterns.iter().enumerate() {
            let (name, notes_were) = was.patterns.get(k).cloned().unwrap_or_else(|| (fresh(), vec![]));
            let values: Vec<_> = notes.iter().map(pack).collect();
            let list = follow(&notes_were, |n| old.get(&Key::Note(id, name, n)).cloned(), &values);
            doc.insert(Key::Pattern(id, name), vec![]);
            doc.extend(list.iter().zip(values).map(|(n, v)| (Key::Note(id, name, *n), v)));
            now.patterns.push((name, list));
        }
        doc.insert(Key::Track(id, "sheets".into()), json(&now.patterns.iter().map(|x| x.0).collect::<Vec<_>>()));
        let mut clips = vec![];
        for c in &t.clips {
            let source = match &c.source {
                None => None,
                Some(s) => Some(match carried.get(&Arc::as_ptr(s)) {
                    Some(v) => v.clone(),
                    None => {
                        let v = pack(&Carried { look: bare(s), native: s.native.clone(), audio: (sums(&s.audio)?, s.audio.len()) });
                        carried.insert(Arc::as_ptr(s), v.clone());
                        v
                    }
                }),
            };
            clips.push(pack(&Placed { clip: c.clone(), pattern: now.patterns.get(c.pat)?.0, carried: source }));
        }
        now.clips = follow(&was.clips, |n| old.get(&Key::Clip(id, n)).cloned(), &clips);
        doc.extend(now.clips.iter().zip(clips).map(|(n, v)| (Key::Clip(id, *n), v)));
        // Effects are told apart by what they are first, and then by their order.
        let face = |s: &Insert| json(&(&s.path, &s.name, &s.vendor));
        let faces: Vec<_> = t.inserts.iter().map(|s| [face(s), s.data.clone()].concat()).collect();
        let whole = |n: u64| Some([old.get(&Key::Slot(id, n, 0))?.clone(), old.get(&Key::Slot(id, n, 3))?.clone()].concat());
        let mut slots = follow(&was.slots, whole, &faces);
        for (n, s) in slots.iter_mut().zip(&t.inserts) {
            if old.get(&Key::Slot(id, *n, 0)).is_some_and(|f| *f != face(s)) {
                *n = fresh();
            }
        }
        for (n, s) in slots.iter().copied().zip(&t.inserts).chain(t.instrument.iter().map(|s| (SYNTH, s))) {
            let mut part = |k: u8, v: Vec<u8>| doc.insert(Key::Slot(id, n, k), v);
            part(0, face(s));
            part(1, json(&s.wet));
            part(2, json(&s.enabled));
            part(3, s.data.clone());
            part(4, json(&s.curves));
        }
        doc.insert(Key::Track(id, "rack".into()), json(&slots));
        now.slots = slots;
        names.0.insert(id, now);
    }
    names.0.retain(|t, _| *t == BUS || ids.contains(t));
    Some(doc)
}

pub fn diff(old: &Doc, new: &Doc) -> Edit {
    let mut out: Edit = old.keys().filter(|k| !new.contains_key(k)).map(|k| (k.clone(), None)).collect();
    out.extend(new.iter().filter(|(k, v)| old.get(k) != Some(v)).map(|(k, v)| (k.clone(), Some(v.clone()))));
    out
}
// Everybody runs this in the same order and ends up with the same list.
pub fn apply(doc: &mut Doc, edit: &Edit) {
    let head = |k: &Key| matches!(k, Key::Track(_, f) if f == "name");
    for (k, v) in edit.iter().filter(|(k, _)| head(k)) {
        match v {
            Some(v) => drop(doc.insert(k.clone(), v.clone())),
            None => {
                // With the track goes what others put into it in the meantime.
                let t = k.track();
                doc.retain(|k, _| k.track() != t);
            }
        }
    }
    let mut gone = HashSet::new();
    for pass in 0..2 {
        for (k, v) in edit.iter().filter(|(k, _)| !head(k) && matches!(k, Key::Note(..)) == (pass == 1)) {
            let Some(v) = v else {
                doc.remove(k);
                if let Key::Pattern(t, p) = k {
                    gone.insert((*t, *p));
                }
                continue;
            };
            let home = match k {
                Key::Song(_) => true,
                Key::Note(t, p, _) => doc.contains_key(&Key::Pattern(*t, *p)),
                _ => doc.contains_key(&Key::Track(k.track().unwrap_or(0), "name".into())),
            };
            if home {
                doc.insert(k.clone(), v.clone());
            }
        }
    }
    if !gone.is_empty() {
        doc.retain(|k, _| !matches!(k, Key::Note(t, p, _) if gone.contains(&(*t, *p))));
    }
}
pub fn sum(doc: &Doc) -> Hash {
    use sha2::Digest;
    let mut h = sha2::Sha256::new();
    for (k, v) in doc {
        let k = pack(k);
        h.update((k.len() as u32).to_le_bytes());
        h.update(k);
        h.update((v.len() as u32).to_le_bytes());
        h.update(v);
    }
    h.finalize().into()
}
pub fn audio_sum(a: &[Frame]) -> Hash {
    use sha2::Digest;
    let mut h = sha2::Sha256::new();
    let mut bytes = Vec::with_capacity(8192 * 8);
    for part in a.chunks(8192) {
        bytes.clear();
        part.iter().flatten().for_each(|x| bytes.extend(x.to_le_bytes()));
        h.update(&bytes);
    }
    h.finalize().into()
}

// Only the folder of this computer for plug-ins, whatever the other one wrote. A path can
// lead to a server of a stranger and is never opened for that reason.
fn home_path(p: PathBuf) -> PathBuf {
    if Kind::of(&p).is_some() || p.as_os_str().is_empty() {
        return p;
    }
    let root = Path::new(crate::PLUGINS);
    let plain = p.components().all(|c| !matches!(c, std::path::Component::ParentDir));
    if plain && p.starts_with(root) {
        p
    } else {
        root.join(p.file_name().unwrap_or_default())
    }
}
// The same for the samples of an instrument.
fn home_data(path: &Path, data: Vec<u8>) -> Vec<u8> {
    use crate::native::vault;
    if Kind::of(path) != Some(Kind::Vault) {
        return data;
    }
    let far = |f: &str| f.starts_with(['\\', '/']);
    match vault::patch(&data) {
        Some(mut p) if p.zones.iter().any(|z| far(&z.file)) => {
            p.zones.retain(|z| !far(&z.file));
            [vault::split(&data).0, &vault::join(&[], serde_json::to_string(&p).ok().as_deref())].concat()
        }
        _ => data,
    }
}

// Gives out audio by its sum: the real one, or silence of the same length until it is here.
pub type Find<'a> = &'a mut dyn FnMut(Hash, usize) -> Option<Audio>;

// Brings the song in memory to what the list says. Only the given tracks are built anew.
pub fn render(doc: &Doc, p: &mut Project, names: &mut Names, only: Option<&HashSet<u64>>, find: Find) {
    let song = |k: &str| doc.get(&Key::Song(k.into()));
    if let Some(v) = song("bpm").and_then(|v| read::<f32>(v)).filter(|v| (20. ..=400.).contains(v)) {
        p.bpm = v;
    }
    if let Some(v) = song("bars").and_then(|v| read(v)).filter(|v| (1..=4096).contains(v)) {
        p.bars = v;
    }
    for (k, to) in [("master", &mut p.master), ("swing", &mut p.swing)] {
        if let Some(v) = song(k).and_then(|v| read::<f32>(v)).filter(|v| v.is_finite()) {
            *to = v;
        }
    }
    let mut have: HashMap<u64, Track> = p.tracks.drain(..).map(|t| (t.id, t)).collect();
    let mut order: Vec<u64> = song("order").and_then(|v| read(v)).unwrap_or_default();
    let mut seen = HashSet::new();
    order.retain(|t| seen.insert(*t));
    order.extend(doc.keys().filter_map(|k| match k {
        Key::Track(t, f) if f == "name" && !seen.contains(t) => Some(*t),
        _ => None,
    }));
    order.retain(|t| *t > BUS && doc.contains_key(&Key::Track(*t, "name".into())));
    // Clips that share a sound keep sharing it.
    let mut pool: HashMap<Vec<u8>, Arc<Track>> = HashMap::new();
    let mut make = |id: u64, old: Option<Track>, names: &mut Names| {
        if only.is_some_and(|o| !o.contains(&id)) {
            if let Some(t) = old {
                return Some(t);
            }
        }
        let inner = names.0.get(&id).cloned().unwrap_or_default();
        match build(doc, id, old.as_ref(), &inner, find, &mut pool) {
            Some((t, now)) => {
                names.0.insert(id, now);
                Some(t)
            }
            None => old,
        }
    };
    for id in &order {
        p.tracks.extend(make(*id, have.remove(id), names));
    }
    if let Some(b) = make(BUS, Some(p.bus.clone()), names) {
        p.bus = b;
    }
    // Ways between the tracks. Two people can close a circle together, so each way is checked.
    let at: HashMap<u64, usize> = p.tracks.iter().enumerate().map(|(i, t)| (t.id, i)).collect();
    for t in &mut p.tracks {
        t.routing = Routing::default();
    }
    for i in 0..p.tracks.len() {
        let Some((parent, sends, cut)) = doc
            .get(&Key::Track(p.tracks[i].id, "routing".into()))
            .and_then(|v| read::<(Option<u64>, Vec<(u64, f32, bool)>, bool)>(v))
        else {
            continue;
        };
        p.tracks[i].routing.cut = cut;
        if let Some(j) = parent.and_then(|t| at.get(&t)).copied().filter(|j| *j != i) {
            p.tracks[i].routing.parent = Some(j);
            if p.order().is_none() {
                p.tracks[i].routing.parent = None;
            }
        }
        for (t, g, side) in sends {
            let Some(j) = at.get(&t).copied().filter(|j| *j != i) else { continue };
            p.tracks[i].routing.sends.push((j, g, side));
            if p.order().is_none() {
                p.tracks[i].routing.sends.pop();
            }
        }
    }
    // A subtrack never holds another one.
    for i in 0..p.tracks.len() {
        if p.tracks[i].routing.parent.is_some_and(|j| p.tracks[j].routing.parent.is_some()) {
            p.tracks[i].routing.parent = None;
        }
    }
}
// Names that are still there in their old order, then the new ones.
fn settle(old: &[u64], now: impl Iterator<Item = u64>) -> Vec<u64> {
    let now: Vec<u64> = now.collect();
    let set: HashSet<u64> = now.iter().copied().collect();
    let was: HashSet<u64> = old.iter().copied().collect();
    old.iter().copied().filter(|n| set.contains(n)).chain(now.into_iter().filter(|n| !was.contains(n))).collect()
}
fn build(
    doc: &Doc,
    id: u64,
    old: Option<&Track>,
    was: &Inner,
    find: Find,
    pool: &mut HashMap<Vec<u8>, Arc<Track>>,
) -> Option<(Track, Inner)> {
    let mut fields = serde_json::Map::new();
    let mut lanes = vec![];
    for (k, v) in doc.range(Key::Track(id, String::new())..).take_while(|(k, _)| matches!(k, Key::Track(t, _) if *t == id)) {
        let Key::Track(_, k) = k else { continue };
        match k.as_str() {
            "audio" | "routing" | "bus" | "icon" | "bands" | "sheets" | "rack" => {}
            k if k.starts_with("lane") => lanes.extend(read::<(String, f32, f32, Vec<[f32; 2]>)>(v)),
            k => drop(fields.insert(k.into(), read(v)?)),
        }
    }
    for k in ["patterns", "clips", "audio", "inserts"] {
        fields.insert(k.into(), Value::Array(vec![]));
    }
    if let Some(t) = old {
        fields.insert(MUTE.into(), t.mute.into());
    }
    fields.insert("solo".into(), old.is_some_and(|t| t.solo).into());
    let mut t: Track = serde_json::from_value(Value::Object(fields)).ok()?;
    let field = |k: &str| doc.get(&Key::Track(id, k.into()));
    t.id = id;
    t.used = old.is_some_and(|t| t.used);
    t.bus = field("bus").and_then(|v| read(v)).unwrap_or_default();
    t.icon = field("icon").and_then(|v| read::<String>(v)).map_or(0, |n| crate::badge::find(&n));
    if let Some((bands, pulse)) = field("bands").and_then(|v| read(v)) {
        (t.native.bands, t.native.pulse) = (bands, pulse);
    }
    lanes.retain(|l| l.0 != crate::project::REC);
    t.rec = old.is_some_and(|t| t.rec);
    // In the order they had.
    if let Some(old) = old {
        let place = |n: &str| old.native.lanes.iter().position(|l| l.0 == n).unwrap_or(usize::MAX);
        lanes.sort_by_key(|l| place(&l.0));
    }
    t.native.lanes = lanes;
    if let Some((h, n)) = field("audio").and_then(|v| read::<(Hash, usize)>(v)) {
        t.audio = find(h, n)?;
        if let Some(old) = old.filter(|o| Arc::ptr_eq(&o.audio, &t.audio)) {
            (t.peaks, t.voice) = (old.peaks.clone(), old.voice.clone());
        }
    }
    let mut now = Inner::default();
    let sheets: Vec<u64> = field("sheets").and_then(|v| read(v)).unwrap_or_default();
    let there = doc.range(Key::Pattern(id, 0)..).map_while(|(k, _)| match k {
        Key::Pattern(t, p) if *t == id => Some(*p),
        _ => None,
    });
    for name in settle(&sheets, there) {
        let notes = was.patterns.iter().find(|x| x.0 == name).map_or(&[][..], |x| &x.1);
        let list = settle(notes, doc.range(Key::Note(id, name, 0)..).map_while(|(k, _)| match k {
            Key::Note(t, p, n) if (*t, *p) == (id, name) => Some(*n),
            _ => None,
        }));
        let (names, notes): (Vec<_>, Vec<_>) = list
            .into_iter()
            .filter_map(|n| Some((n, unpack::<Note>(doc.get(&Key::Note(id, name, n))?)?)))
            .unzip();
        t.patterns.push(notes);
        now.patterns.push((name, names));
    }
    if t.patterns.is_empty() {
        t.patterns.push(vec![]);
        now.patterns.push((fresh(), vec![]));
    }
    // A sound that is already in memory stays the same one.
    for (n, c) in was.clips.iter().zip(old.iter().flat_map(|t| &t.clips)) {
        let bytes = doc.get(&Key::Clip(id, *n)).and_then(|v| unpack::<Placed>(v)).and_then(|v| v.carried);
        if let (Some(b), Some(s)) = (bytes, &c.source) {
            let Some(k) = unpack::<Carried>(&b).filter(|_| !pool.contains_key(&b)) else { continue };
            let here = find(k.audio.0, k.audio.1).is_some_and(|a| Arc::ptr_eq(&a, &s.audio));
            if here && pack(&Carried { look: bare(s), native: s.native.clone(), audio: k.audio }) == b {
                pool.insert(b, s.clone());
            }
        }
    }
    let clips = settle(&was.clips, doc.range(Key::Clip(id, 0)..).map_while(|(k, _)| match k {
        Key::Clip(t, n) if *t == id => Some(*n),
        _ => None,
    }));
    for n in clips {
        let Some(placed) = doc.get(&Key::Clip(id, n)).and_then(|v| unpack::<Placed>(v)) else { continue };
        let Some(pat) = now.patterns.iter().position(|x| x.0 == placed.pattern) else { continue };
        let mut c = placed.clip;
        c.pat = pat;
        if let Some(b) = placed.carried {
            if !pool.contains_key(&b) {
                let Some(s) = unpack::<Carried>(&b) else { continue };
                let Some(audio) = find(s.audio.0, s.audio.1) else { continue };
                let whole = Track { native: s.native, audio, ..s.look };
                if !whole.sound_to_carry() {
                    continue;
                }
                pool.insert(b.clone(), Arc::new(whole));
            }
            c.source = pool.get(&b).cloned();
        }
        t.clips.push(c);
        now.clips.push(n);
    }
    let rack: Vec<u64> = field("rack").and_then(|v| read(v)).unwrap_or_default();
    let mut there: Vec<u64> = doc
        .range(Key::Slot(id, 0, 0)..)
        .map_while(|(k, _)| matches!(k, Key::Slot(t, ..) if *t == id).then_some(k))
        .filter_map(|k| if let Key::Slot(_, n, 0) = k { Some(*n) } else { None })
        .collect();
    there.retain(|n| *n != SYNTH);
    let plug = |n: u64, old: Option<&Insert>| -> Option<Insert> {
        let part = |k: usize| doc.get(&Key::Slot(id, n, SLOT[k]));
        let (path, name, vendor): (PathBuf, String, String) = read(part(0)?)?;
        let path = home_path(path);
        let data = home_data(&path, part(3).cloned().unwrap_or_default());
        let mut s = match old.filter(|o| o.path == path) {
            Some(o) if o.data == data => o.clone(),
            // Settings of a plug-in with a process of its own are loaded there, later.
            o => match Kind::of(&path) {
                Some(kind) => {
                    let mut s = kind.restore(&data);
                    if let Some(o) = o {
                        (s.scope, s.glide, s.baseline) = (o.scope.clone(), o.glide.clone(), o.baseline.clone());
                    }
                    s
                }
                None => Insert { path, live: o.and_then(|o| o.live.clone()), offline: o.map(|o| o.offline.clone()).unwrap_or_default(), ..Default::default() },
            },
        };
        s.data = data;
        (s.name, s.vendor) = (name, vendor);
        s.wet = part(1).and_then(|v| read(v)).unwrap_or(1.);
        s.enabled = part(2).and_then(|v| read(v)).unwrap_or(true);
        s.curves = part(4).and_then(|v| read(v)).unwrap_or_default();
        Some(s)
    };
    for n in settle(&rack, there.into_iter()) {
        let at = was.slots.iter().position(|x| *x == n);
        if let Some(s) = plug(n, at.and_then(|k| old?.inserts.get(k))) {
            t.inserts.push(s);
            now.slots.push(n);
        }
    }
    t.instrument = plug(SYNTH, old.and_then(|t| t.instrument.as_ref()));
    t.valid_session_track().then_some((t, now))
}
