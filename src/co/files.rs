// What belongs to a song and lies beside it: the samples that Vault plays from the disk, and
// the notes. Both travel in the same list as everything else, each under names of its own.
use super::{
    doc::{self, Edit, Hash, Key},
    net::{Msg, Net},
    Doc, Person,
};
use crate::{
    native::{vault, Kind},
    project::Project,
    Studio,
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{channel, Receiver, TryRecvError},
    time::Instant,
};

pub const KINDS: [&str; 7] = ["wav", "mp3", "ogg", "flac", "aif", "aiff", "m4a"];
const LARGEST: u64 = 200 << 20;
// Few at once, so that the computers and the line stay free for the song.
const ABREAST: usize = 3;
const FILE: &str = "file/";
pub const NOTES: &str = "notes";
pub const NOTE: &str = "note/";

pub fn beside(k: &Key) -> bool {
    matches!(k, Key::Song(k) if k == NOTES || k.starts_with(NOTE) || k.starts_with(FILE))
}
fn kind(path: &Path) -> Option<usize> {
    let e = path.extension()?.to_str()?;
    KINDS.iter().position(|k| e.eq_ignore_ascii_case(k))
}
fn sum(data: &[u8]) -> Hash {
    use sha2::Digest;
    sha2::Sha256::digest(data).into()
}

// A file of a friend is kept under its sum, and nothing of its own name counts.
fn room() -> Option<PathBuf> {
    #[cfg(test)]
    return Some(std::env::temp_dir().join(format!("rustle-co-files-{}", std::process::id())));
    #[cfg(not(test))]
    super::store::dir()
}
fn place(h: Hash, kind: usize) -> Option<PathBuf> {
    let name: String = h.iter().map(|b| format!("{b:02x}")).collect();
    Some(room()?.join(format!("{name}.{}", KINDS[kind])))
}
const RAW: u8 = 254;
pub fn is_raw(load: &[u8]) -> bool {
    load.first() == Some(&RAW)
}
pub fn load(h: Hash, path: &Path) -> Option<Vec<u8>> {
    let k = kind(path)?;
    if fs::metadata(path).ok()?.len() > LARGEST {
        return None;
    }
    let data = fs::read(path).ok().filter(|d| sum(d) == h)?;
    Some([&[RAW, k as u8][..], &data].concat())
}
pub fn store(h: Hash, load: &[u8]) -> Option<PathBuf> {
    let k = *load.get(1)? as usize;
    let data = &load[2..];
    if k >= KINDS.len() || sum(data) != h {
        return None;
    }
    let to = place(h, k)?;
    super::store::write(&room()?, &to, data).then_some(to)
}

fn samples(p: &Project) -> HashSet<String> {
    let vaults = p.tracks.iter().filter_map(|t| t.instrument.as_ref()).filter(|s| s.native() == Some(Kind::Vault));
    vaults.filter_map(|s| vault::patch(&s.data)).flat_map(|p| p.zones).map(|z| z.file).collect()
}

type Summed = Vec<(String, Hash, u64)>;
#[derive(Default)]
pub struct Files {
    // The parts of the list that do not come from the song itself.
    pub list: Doc,
    // The instruments have changed.
    pub look: bool,
    noted: Option<Instant>,
    told: bool,
    // Names that came from a friend. Files of this computer with such a name are never read
    // for them: otherwise a friend could ask for any file by writing its name into a song.
    theirs: HashSet<String>,
    // Files of this computer were looked at once.
    pub tried: HashSet<String>,
    summing: Option<Receiver<Summed>>,
    pub here: HashMap<Hash, PathBuf>,
    want: Vec<(String, Hash)>,
    asked: HashMap<Hash, (Instant, u8)>,
    came: Vec<(String, PathBuf)>,
    done: HashSet<String>,
}
impl Files {
    pub fn alive(&mut self, h: Hash) -> bool {
        self.asked.get_mut(&h).map(|a| a.0 = Instant::now()).is_some()
    }
    // The connection is new, so nothing is on its way.
    pub fn anew(&mut self) {
        self.asked.clear();
    }
    fn ask(&mut self, net: &Net, guest: bool, people: &[Person]) {
        let mut busy = self.asked.values().filter(|a| a.0.elapsed().as_secs() < 20).count();
        for (_, h) in &self.want {
            if busy >= ABREAST {
                break;
            }
            let a = self.asked.get(h).copied();
            if a.is_some_and(|a| a.0.elapsed().as_secs() < 60 || a.1 > 4) {
                continue;
            }
            self.asked.insert(*h, (Instant::now(), a.map_or(0, |a| a.1 + 1)));
            busy += 1;
            if guest {
                net.send(0, &Msg::Need(*h));
            } else {
                people.iter().filter(|p| p.id != 0).for_each(|p| net.send(p.id, &Msg::Need(*h)));
            }
        }
    }
}

impl Studio {
    // Notes and samples that were changed here go to the others.
    pub(super) fn co_beside(&mut self) {
        if !self.co.live {
            return;
        }
        let f = &mut self.co.files;
        let mut new: Option<Doc> = None;
        let fresh = self.notes.changed.is_some() && self.notes.changed != f.noted;
        // A guest waits for the notes of the host.
        if fresh || !f.told && !self.co.guest {
            (f.noted, f.told) = (self.notes.changed, true);
            let mut d = f.list.clone();
            d.retain(|k, _| matches!(k, Key::Song(k) if k.starts_with(FILE)));
            d.extend(self.notes.share().into_iter().map(|(k, v)| (Key::Song(k), v)));
            new = Some(d);
        }
        match f.summing.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(list)) => {
                f.summing = None;
                let d = new.get_or_insert_with(|| f.list.clone());
                for (name, h, n) in list {
                    f.here.insert(h, PathBuf::from(&name));
                    d.entry(Key::Song(format!("{FILE}{name}"))).or_insert_with(|| doc::json(&(h, n)));
                }
            }
            Some(Err(TryRecvError::Disconnected)) => f.summing = None,
            _ => {}
        }
        if let Some(new) = new {
            let edit: Edit = doc::diff(&f.list, &new);
            f.list = new;
            if !edit.is_empty() {
                doc::apply(&mut self.co.mirror, &edit);
                self.co.commit(edit);
            }
        }
        let f = &mut self.co.files;
        let mut kept = vec![];
        if f.look && f.summing.is_none() {
            f.look = false;
            let mut mine = vec![];
            for name in samples(&self.p) {
                let Some(k) = kind(Path::new(&name)) else { continue };
                if !f.theirs.contains(&name) {
                    if f.tried.insert(name.clone()) {
                        mine.push(name);
                    }
                    continue;
                }
                let Some((h, n)) = f.list.get(&Key::Song(format!("{FILE}{name}"))).and_then(|v| doc::read::<(Hash, u64)>(v)) else { continue };
                if n <= LARGEST && !f.done.contains(&name) && !f.want.iter().any(|w| w.0 == name) {
                    // It may still be here from the last time.
                    kept.extend(place(h, k).filter(|p| p.is_file()).map(|p| (h, p)));
                    f.want.push((name, h));
                }
            }
            if !mine.is_empty() {
                let (tx, rx) = channel();
                f.summing = Some(rx);
                std::thread::spawn(move || {
                    crate::pool::calm();
                    let one = |name: String| {
                        let n = fs::metadata(&name).ok().map(|m| m.len()).filter(|n| *n <= LARGEST)?;
                        let h = sum(&fs::read(&name).ok()?);
                        Some((name, h, n))
                    };
                    let _ = tx.send(mine.into_iter().filter_map(one).collect());
                });
            }
        }
        // Nobody has it. The others do not wait for it.
        let asked = &f.asked;
        let had = f.want.len();
        f.want.retain(|w| !asked.get(&w.1).is_some_and(|a| a.1 > 4 && a.0.elapsed().as_secs() >= 60));
        if f.want.len() != had {
            self.co_built();
        }
        for (h, path) in kept {
            self.co_file(h, path);
        }
        if let Some(n) = self.co.net.as_ref().filter(|_| !self.co.files.want.is_empty()) {
            self.co.files.ask(n, self.co.guest, &self.co.people);
        }
        vault::AWAITED.store(self.co.files.want.len(), std::sync::atomic::Ordering::Relaxed);
    }
    // A file is here.
    pub(super) fn co_file(&mut self, h: Hash, path: PathBuf) {
        let f = &mut self.co.files;
        f.asked.remove(&h);
        f.here.insert(h, path.clone());
        for (name, ..) in f.want.extract_if(.., |w| w.1 == h) {
            f.done.insert(name.clone());
            f.came.push((name, path.clone()));
        }
        self.co_built();
        for (_, who) in self.co.owed.extract_if(.., |x| x.0 == h).collect::<Vec<_>>() {
            self.co_need(who, h);
        }
    }
    // An instrument of many samples is built once and not for each of them.
    fn co_built(&mut self) {
        let f = &mut self.co.files;
        if f.want.is_empty() && !f.came.is_empty() {
            vault::stand_in(std::mem::take(&mut f.came));
            (self.sync, self.dirty, self.unkept) = (true, true, true);
        }
    }
    pub(super) fn co_samples(&self, news: &Edit) -> Option<HashSet<String>> {
        news.iter().any(|(k, _)| is_vault(k)).then(|| samples(&self.p))
    }
    // After changes of the others: what was not here before is theirs.
    pub(super) fn co_besides(&mut self, news: &Edit, view: &Doc, before: Option<HashSet<String>>) {
        if let Some(before) = before {
            let f = &mut self.co.files;
            f.theirs.extend(samples(&self.p).into_iter().filter(|n| !before.contains(n) && !f.tried.contains(n)));
            f.look = true;
        }
        if !news.iter().any(|(k, _)| beside(k)) {
            return;
        }
        let f = &mut self.co.files;
        f.look = true;
        f.list = view.iter().filter(|(k, _)| beside(k)).map(|(k, v)| (k.clone(), v.clone())).collect();
        if news.iter().any(|(k, _)| matches!(k, Key::Song(k) if k == NOTES || k.starts_with(NOTE))) {
            let get = |k: &str| view.get(&Key::Song(k.into())).map(|v| &v[..]);
            let all = view.keys().filter_map(|k| match k {
                Key::Song(k) => k.strip_prefix(NOTE)?.parse().ok(),
                _ => None,
            });
            if self.notes.take(&get, all.collect()) {
                // It is written to the disk, and not sent back.
                self.notes.changed = Some(Instant::now());
                (f.noted, f.told) = (self.notes.changed, true);
            }
        }
    }
}
pub fn is_vault(k: &Key) -> bool {
    matches!(k, Key::Slot(_, doc::SYNTH, 3))
}
