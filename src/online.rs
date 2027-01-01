// Online sounds, loaded ahead: the sounds of a list arrive before anyone clicks on them, and
// one that is still on its way already plays from what is there.
use super::*;
use crate::project::Frame;
use egui::Context;
use std::collections::HashMap;
use std::io::BufRead;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub url: String,
    pub creator: Option<String>,
    pub license: String,
    pub foreign_landing_url: String,
}
// Sounds that were played stay. The others make room after a week.
fn kept() -> PathBuf {
    home().join("Openverse")
}
pub fn lists() -> PathBuf {
    kept().join("Lists")
}
fn ready() -> PathBuf {
    kept().join("Ready")
}
impl Item {
    // Its place on this computer, also when it is not there yet.
    pub fn path(&self) -> PathBuf {
        let file = format!("{}.mp3", self.id);
        let path = kept().join(&file);
        if path.exists() { path } else { ready().join(file) }
    }
    pub fn good(&self) -> bool {
        self.license == "cc0"
            && self.url.starts_with("https://cdn.freesound.org/previews/")
            && self.url.ends_with(".mp3")
            && !self.url.contains(|c: char| c.is_whitespace() || c.is_control() || "[]{}".contains(c))
            && self.id.len() == 36
            && self.id.bytes().all(|v| v == b'-' || v.is_ascii_hexdigit())
    }
}
static NAMES: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
fn id(path: &Path) -> Option<&str> {
    path.starts_with(kept()).then(|| path.file_stem()?.to_str()).flatten()
}
// The title of an online sound, whose file only has a number.
pub fn title(path: &Path) -> Option<String> {
    NAMES.lock().ok()?.as_ref()?.get(id(path)?).cloned()
}
// A sound may have moved from the waiting ones to the kept ones since its path was taken.
pub fn settle(path: &Path) -> PathBuf {
    if path.exists() || id(path).is_none() {
        return path.into();
    }
    let other = kept().join(path.file_name().unwrap_or_default());
    if other.exists() { other } else { path.into() }
}
// A short wait for a sound that is dropped before it has arrived.
pub fn wait(path: &Path) -> PathBuf {
    let start = Instant::now();
    loop {
        let now = settle(path);
        if now.exists() || id(path).is_none() || start.elapsed().as_secs() >= 4 {
            return now;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
fn part(id: &str, first: bool) -> PathBuf {
    ready().join(format!("{id}.{}{}.part", std::process::id(), if first { "a" } else { "b" }))
}
// One program brings all of them, six at a time, and keeps its connections open.
fn fetch(items: &[Item], first: bool) -> Option<Child> {
    fs::create_dir_all(ready()).ok()?;
    let curl = PathBuf::from(std::env::var_os("SystemRoot")?).join("System32/curl.exe");
    let mut c = Command::new(curl);
    c.creation_flags(0x08000000).args([
        "-q", "--proto", "=https", "-fs", "--max-filesize", "12582912", "--connect-timeout", "8",
        "--max-time", "60", "--parallel", "--parallel-max", "6",
        "-w", "%{stderr}%{exitcode} %{filename_effective}\\n",
    ]);
    for item in items {
        c.arg("-o").arg(part(&item.id, first)).arg(&item.url);
    }
    let mut job = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().ok()?;
    let lines = std::io::BufReader::new(job.stderr.take()?);
    std::thread::spawn(move || {
        for line in lines.lines().map_while(std::result::Result::ok) {
            let Some((code, path)) = line.split_once(' ') else {
                continue;
            };
            let from = PathBuf::from(path);
            let name = from.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let to = ready().join(format!("{}.mp3", name.split('.').next().unwrap_or_default()));
            if code != "0" {
                let _ = fs::remove_file(&from);
                continue;
            }
            // Someone may be reading the beginning of it.
            for _ in 0..50 {
                if to.exists() {
                    let _ = fs::remove_file(&from);
                    break;
                }
                if fs::rename(&from, &to).is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    });
    Some(job)
}
struct Wanted {
    item: Item,
    since: Instant,
    // Bytes that were played so far. The sound goes on when more has arrived.
    heard: usize,
    job: Option<Child>,
}
#[derive(Default)]
pub struct Loader {
    ahead: Vec<Child>,
    wanted: Option<Wanted>,
    // Sounds that were dropped before they arrived: place in the song and track.
    dropped: Vec<(PathBuf, f32, Option<usize>, Instant)>,
}
impl Drop for Loader {
    fn drop(&mut self) {
        self.stop();
    }
}
impl Loader {
    pub fn stop(&mut self) {
        for mut job in self.ahead.drain(..) {
            let _ = job.kill();
            let _ = job.wait();
        }
    }
    // Brings the sounds of a list in the background, in the order in which they are shown.
    pub fn ahead(&mut self, items: &[Item]) {
        if let Ok(mut names) = NAMES.lock() {
            let names = names.get_or_insert_default();
            names.extend(items.iter().map(|i| (i.id.clone(), i.title.clone())));
        }
        self.ahead.retain_mut(|j| matches!(j.try_wait(), Ok(None)));
        let missing: Vec<Item> = items.iter().filter(|i| !i.path().exists()).cloned().collect();
        if !missing.is_empty() {
            self.ahead.extend(fetch(&missing, true));
        }
    }
    pub fn busy(&self) -> bool {
        self.wanted.is_some() || !self.dropped.is_empty()
    }
    // A sound that is needed now does not wait for its turn.
    fn hurry(item: &Item) -> Option<Child> {
        let there = item.path().exists() || part(&item.id, true).exists();
        (!there).then(|| fetch(std::slice::from_ref(item), false)).flatten()
    }
    pub fn play(&mut self, item: Item) {
        let job = Self::hurry(&item);
        self.wanted = Some(Wanted { item, since: Instant::now(), heard: 0, job });
    }
    pub fn later(&mut self, path: PathBuf, at: f32, dst: Option<usize>) {
        self.dropped.push((path, at, dst, Instant::now()));
    }
}
pub fn waits(path: &Path) -> bool {
    id(path).is_some() && !settle(path).exists()
}
impl Studio {
    // Plays and places what has arrived. Runs in every frame, also with the browser closed.
    pub fn online_sounds(&mut self, ctx: &Context) {
        if !self.browser.loader.busy() {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(8));
        let list = std::mem::take(&mut self.browser.loader.dropped);
        for (path, at, dst, since) in list {
            if !waits(&path) {
                self.import_at(settle(&path), at, dst);
            } else if since.elapsed().as_secs() < 20 {
                self.browser.loader.dropped.push((path, at, dst, since));
            } else {
                self.notice = Some("That sound could not be downloaded.".into());
            }
        }
        let Some(mut w) = self.browser.loader.wanted.take() else {
            return;
        };
        let path = w.item.path();
        if path.exists() {
            // Kept from now on, because it was chosen.
            let own = kept().join(path.file_name().unwrap_or_default());
            let path = if fs::rename(&path, &own).is_ok() { own } else { path };
            self.browser.selected = Some(path.clone());
            match fs::read(&path).map_err(err).and_then(|b| library::decode_bytes(b, false)) {
                Ok((frames, hz)) => self.sound_on(frames, hz, w.heard > 0),
                Err(e) => {
                    // A damaged file would fail on every click.
                    let _ = fs::remove_file(&path);
                    self.browser.message = e;
                }
            }
            return;
        }
        let early = [true, false]
            .into_iter()
            .filter_map(|first| fs::read(part(&w.item.id, first)).ok())
            .max_by_key(Vec::len)
            .unwrap_or_default();
        // About a second of sound to begin with, then in growing steps.
        if early.len() > (w.heard * 3 / 2).max(24_000) {
            let n = early.len();
            if let Ok((frames, hz)) = library::decode_bytes(early, true) {
                self.sound_on(frames, hz, w.heard > 0);
                w.heard = n;
            }
        }
        let over = w.job.as_mut().is_some_and(|j| matches!(j.try_wait(), Ok(Some(_))));
        if w.since.elapsed().as_secs() > 20 || over && w.since.elapsed().as_secs() > 2 {
            self.browser.message = "This sound could not be downloaded.".into();
            return;
        }
        if w.job.is_none() && !part(&w.item.id, true).exists() && !w.item.path().exists() {
            w.job = Loader::hurry(&w.item);
        }
        self.browser.loader.wanted = Some(w);
    }
    // `on` goes on from where the preview is.
    fn sound_on(&mut self, frames: Vec<Frame>, hz: u32, on: bool) {
        let place = || self.a.as_ref()?.audition.lock().ok()?.as_ref().map(|a| a.1);
        let at = on.then(place).flatten();
        if on && at.is_none() {
            return;
        }
        self.audition(Track::sample("Preview".into(), frames, hz, self.p.bpm, 0.));
        if let (Some(at), Some(a)) = (at, &self.a) {
            if let Ok(mut now) = a.audition.lock() {
                if let Some(now) = now.as_mut() {
                    now.1 = at.min(now.0.len());
                }
            }
        }
    }
}
// The list of the last time, so the tab opens with sounds that are already here.
pub fn remembered() -> Vec<Item> {
    let list = fs::read(kept().join("last.json")).ok();
    let list: Vec<Item> = list.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    list.into_iter().filter(|i| i.good() && i.path().exists()).collect()
}
pub fn remember(items: &[Item]) {
    let _ = fs::create_dir_all(kept());
    if let Ok(b) = serde_json::to_vec(&items[..items.len().min(20)]) {
        let _ = fs::write(kept().join("last.json"), b);
    }
}
// Sounds that nobody played and that are a week old.
pub fn tidy() {
    for f in fs::read_dir(ready()).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        let age = f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        let days = if name.ends_with(".part") { 1 } else { 7 };
        if (name.ends_with(".mp3") || name.ends_with(".part"))
            && age.is_some_and(|a| a.as_secs() > days * 86400)
        {
            let _ = fs::remove_file(f.path());
        }
    }
}

#[test]
fn online_sounds_are_checked_and_found() {
    let id = "0123abcd-0000-1111-2222-333344445555";
    let item = |url: &str| Item {
        id: id.into(),
        title: "Kick".into(),
        url: url.into(),
        creator: None,
        license: "cc0".into(),
        foreign_landing_url: String::new(),
    };
    let good = item("https://cdn.freesound.org/previews/1/1_1-hq.mp3");
    assert!(good.good());
    assert!(!item("https://cdn.freesound.org/previews/1 -o x.mp3").good());
    assert!(!item("http://elsewhere.org/a.mp3").good());
    Loader::default().ahead(&[]);
    NAMES.lock().unwrap().get_or_insert_default().insert(id.into(), "Kick".into());
    assert_eq!(title(&good.path()).as_deref(), Some("Kick"));
    assert!(waits(&good.path()));
    // A file of the user is never waited for.
    let other = Path::new("C:/nothing/here.wav");
    assert!(!waits(other) && wait(other) == other && title(other).is_none());
}
#[test]
#[ignore = "Live: brings a list and measures the wait after a click"]
fn online_sounds_are_quick() {
    let mut s = Studio::new(None);
    let ctx = Context::default();
    let word = ["door", "glass", "thunder", "bell", "snare", "crowd"]
        [std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() as usize % 6];
    let list = library::found(word);
    let click = |s: &mut Studio, item: &Item| {
        if let Some(a) = &s.a {
            *a.audition.lock().unwrap() = None;
        }
        let start = Instant::now();
        s.browser.loader.play(item.clone());
        loop {
            s.online_sounds(&ctx);
            let heard = s.a.as_ref().is_some_and(|a| a.audition.lock().unwrap().is_some());
            if heard || start.elapsed().as_secs() > 10 {
                return start.elapsed();
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    };
    println!("{word}: {} sounds", list.len());
    println!("cold click {:?}", click(&mut s, &list[list.len() - 1]));
    let start = Instant::now();
    s.browser.loader.ahead(&list);
    std::thread::sleep(Duration::from_millis(700));
    println!("click 0.7 s after the list {:?}", click(&mut s, &list[0]));
    while list.iter().any(|i| !i.path().exists()) && start.elapsed().as_secs() < 40 {
        std::thread::sleep(Duration::from_millis(50));
    }
    let here = list.iter().filter(|i| i.path().exists()).count();
    println!("{here} of {} here after {:?}", list.len(), start.elapsed());
    for i in &list[1..6] {
        println!("click {:?}", click(&mut s, i));
    }
    s.import_at(list[3].path(), 0., None);
    assert_eq!(s.p.tracks.last().unwrap().name, list[3].title);
}
