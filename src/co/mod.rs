// Several people work on one song, each in their own Rustle. Whoever opened the song is the
// host: changes of the others pass through that computer, which decides their order. What is
// played, looked at and selected stays with each person, and only what is in the song is shared.
pub mod doc;
mod net;
pub mod files;
pub mod store;
mod tape;
mod view;
#[cfg(test)]
mod tests;

use crate::{host::Insert, project::Project, update::home, Studio};
use doc::{Audio, Doc, Edit, Hash, Key, Names};
use eframe::egui::Context;
use net::{In, Msg, Net, Person, Place};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::{
        mpsc::{channel, Receiver, TryRecvError},
        Arc,
    },
    time::Instant,
};
pub use doc::name_tracks as name;
pub use view::{Lanes, Sight};

// Many messages of friends are drawn at once. Each pointer that moves sends a lot of them.
const SOON: std::time::Duration = std::time::Duration::from_millis(15);
// What a step of undo takes back: each value before and after.
type Change = Vec<(Key, Option<Vec<u8>>, Option<Vec<u8>>)>;

// Invites last, so a friend can come back tomorrow with the same one.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Book {
    device: Option<[u8; 32]>,
    songs: HashMap<PathBuf, Invite>,
    // Seconds that getting online and finding a friend took the last time.
    took: [Option<f32>; 2],
    // Songs of friends, the last one first.
    shared: Vec<Shared>,
}
// A song of a friend that I was in. Its invite lets me come back with one click.
#[derive(Clone, Serialize, Deserialize)]
pub struct Shared {
    pub code: String,
    pub title: String,
    pub host: String,
    pub time: u64,
}
#[derive(Clone, Serialize, Deserialize)]
struct Invite {
    key: [u8; 32],
    token: [u8; 16],
    friends: Vec<[u8; 32]>,
}
fn secret() -> [u8; 32] {
    iroh::SecretKey::generate().to_bytes()
}
impl Invite {
    fn new() -> Self {
        let mut token = [0; 16];
        token.copy_from_slice(&secret()[..16]);
        Self { key: secret(), token, friends: vec![] }
    }
    fn code(&self) -> String {
        let id = iroh::SecretKey::from_bytes(&self.key).public();
        format!("rustle-{}", letters(&[&id.as_bytes()[..], &self.token].concat()))
    }
}
impl Book {
    fn file() -> PathBuf {
        home().join("co-op.json")
    }
    fn open() -> Self {
        if cfg!(test) {
            return Self::default();
        }
        fs::read(Self::file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    fn save(&self) {
        if !cfg!(test) {
            let _ = serde_json::to_vec(self).map(|b| crate::update::put(&Self::file(), &b));
        }
    }
}
// Small letters and digits survive every chat program.
const LETTERS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
fn letters(b: &[u8]) -> String {
    let bit = |i: usize| b.get(i / 8).map_or(0, |x| x >> (7 - i % 8) & 1);
    (0..(b.len() * 8).div_ceil(5)).map(|k| LETTERS[(0..5).fold(0, |a, j| a << 1 | bit(k * 5 + j)) as usize] as char).collect()
}
// Finds the invite in whatever was pasted, also in the middle of a message.
fn read_invite(text: &str) -> Option<([u8; 32], [u8; 16])> {
    let text = text.to_lowercase();
    let code = text.split("rustle-").skip(1).find_map(|t| {
        let v: Vec<u8> = t.bytes().map_while(|c| LETTERS.iter().position(|l| *l == c).map(|p| p as u8)).collect();
        (v.len() == 77).then_some(v)
    })?;
    let mut out = [0u8; 48];
    for i in 0..384 {
        out[i / 8] |= (code[i / 5] >> (4 - i % 5) & 1) << (7 - i % 8);
    }
    Some((out[..32].try_into().ok()?, out[32..].try_into().ok()?))
}

// How far the way into a song is.
pub struct Way {
    begun: Instant,
    // Seconds it takes, as far as anybody knows.
    usual: f32,
    there: bool,
    coming: Option<(Instant, usize, usize)>,
    best: f32,
}
impl Way {
    fn new(usual: f32) -> Self {
        Self { begun: Instant::now(), usual: usual.clamp(1., 25.), there: false, coming: None, best: 0. }
    }
    // From 0 to 1, and the seconds that are left where they can be told. Never goes back.
    fn look(&mut self, guest: bool) -> (f32, Option<f32>) {
        let t = self.begun.elapsed().as_secs_f32();
        let x = t / self.usual;
        // Once it takes longer than usual it slows down, and does not claim to be there.
        let x = if x < 1. { x * 0.85 } else { 1. - 0.15 / x };
        let all = if guest { 0.6 } else { 0.99 };
        let (now, left) = match self.coming {
            Some((since, got, n)) => {
                let (t, k) = (since.elapsed().as_secs_f32(), got as f32 / n.max(1) as f32);
                (0.7 + 0.29 * k, (t > 0.5 && k > 0.02).then(|| t / k * (1. - k)))
            }
            None if self.there => (0.7, None),
            None => (x * all, (t < self.usual).then(|| self.usual - t)),
        };
        self.best = self.best.max(now);
        (self.best, left)
    }
}

#[derive(Default)]
pub struct Desk {
    // Who of the others changed a track last, and when.
    pub busy: HashMap<u64, (u32, Instant)>,
    // The invite to follow once the song that is open was closed.
    pub wish: Option<String>,
    pub way: Option<Way>,
    pub open: bool,
    pub typed: String,
    // The settings of the last change of a plug-in window are still to be read.
    // When a knob of a plug-in was last turned, and of which ones.
    pub knob: Option<Instant>,
    pub turned: Vec<Arc<crate::host::Live>>,
    asking: Option<crate::project::Asked>,
    // The song was changed here.
    pub due: bool,
    // Another song was opened.
    pub moved: bool,
    pub places: HashMap<u32, view::Seen>,
    pub mine: Place,
    pub sight: Sight,
    sent: (Place, Option<Instant>),
    tapes: HashMap<u32, tape::Tape>,
    taped: tape::Sent,
    book: Option<Book>,
    // The invite that is being used, until the song is there.
    came: Option<String>,
    #[cfg(test)]
    pub tried: u32,
    invite: Option<Invite>,
    net: Option<Net>,
    pub guest: bool,
    pub online: bool,
    pub waiting: bool,
    pub trouble: String,
    pub people: Vec<Person>,
    me: u32,
    // Who would like to come in.
    pub knocking: Vec<(u32, String)>,
    // Knocked, and the connection was lost since. The question stays until it is answered.
    away: HashSet<u32>,
    // Let in, and waiting for the song.
    entering: Vec<(u32, String)>,
    peers: HashMap<u32, [u8; 32]>,
    token: [u8; 16],
    live: bool,
    run: u64,
    truth: Doc,
    mirror: Doc,
    names: Names,
    seq: u64,
    pending: VecDeque<(u64, Edit)>,
    seen: HashMap<[u8; 32], u64>,
    queue: VecDeque<(u32, Msg)>,
    undo: Vec<Change>,
    redo: Vec<Change>,
    audio: HashMap<Hash, Audio>,
    files: files::Files,
    // The place of a recording in memory stays taken for as long as its sum is known. A new
    // one that came to lie there would be given the sum of the old one.
    sums: HashMap<usize, (std::sync::Weak<crate::wave::Wave>, Hash)>,
    summing: Option<Receiver<Vec<(Audio, Hash, bool)>>>,
    // Silence stands in for these until they arrive.
    pub hollow: HashSet<Hash>,
    asked: HashMap<Hash, u32>,
    owed: Vec<(Hash, u32)>,
    // How much of a sound is here, and how often it was lost on the way.
    parts: HashMap<Hash, (usize, usize)>,
    lost: HashMap<Hash, u32>,
    again: Option<Instant>,
    plugs: HashMap<(u64, u64), Vec<u8>>,
    plug: Option<((u64, u64), Vec<u8>, String, Receiver<crate::Result<Insert>>)>,
    pub lacking: HashMap<(u64, u64), String>,
    checked: Option<Instant>,
    // Something moved in the drag that is going on.
    pub stirred: bool,
    // The song before that drag, when the others already saw some of it.
    base: Option<Doc>,
    // When the last part of it went out, and how long that took.
    flow: Option<(Instant, std::time::Duration)>,
}
impl Desk {
    pub fn live(&self) -> bool {
        self.live
    }
    fn full(&self) -> bool {
        self.people.len() + self.entering.len() >= net::SEATS
    }
    // A plug-in of a friend that this computer does not have.
    pub fn lacks(&self, track: u64, slot: usize) -> bool {
        !self.lacking.is_empty() && self.names.0.get(&track).and_then(|n| n.slots.get(slot)).is_some_and(|s| self.lacking.contains_key(&(track, *s)))
    }
    pub fn others(&self) -> impl Iterator<Item = &Person> {
        self.people.iter().filter(|p| p.id != self.me)
    }
    pub fn myself(&self) -> Option<&Person> {
        self.people.iter().find(|p| p.id == self.me)
    }
    pub fn code(&self) -> Option<String> {
        self.invite.as_ref().filter(|_| !self.guest).map(Invite::code)
    }
    fn keep(&mut self, a: &Audio, h: Hash) {
        self.sums.insert(Arc::as_ptr(a) as usize, (Arc::downgrade(a), h));
        self.audio.insert(h, a.clone());
    }
    fn sum(&self, a: &Audio) -> Option<Hash> {
        self.sums.get(&(Arc::as_ptr(a) as usize)).map(|s| s.1)
    }
    // The song as a list. None while some new audio is still being summed up.
    fn list(&mut self, p: &Project) -> Option<Doc> {
        let mut names = self.names.clone();
        let mut doc = doc::of(p, &mut names, &self.mirror, &|a| self.sum(a))?;
        doc.extend(self.files.list.iter().map(|(k, v)| (k.clone(), v.clone())));
        self.names = names;
        Some(doc)
    }
    fn truth_with_mine(&self) -> Doc {
        let mut d = self.truth.clone();
        self.pending.iter().for_each(|(_, e)| doc::apply(&mut d, e));
        d
    }
    // A change that was made here goes to everybody.
    fn commit(&mut self, edit: Edit) {
        self.seq += 1;
        let seq = self.seq;
        if self.guest {
            if let Some(n) = self.net.as_ref().filter(|_| self.online) {
                n.send(0, &Msg::Edit { seq, edit: edit.clone() });
            }
            self.pending.push_back((seq, edit));
        } else {
            doc::apply(&mut self.truth, &edit);
            if let Some(n) = &self.net {
                n.everybody(&Msg::Done { who: 0, seq, edit });
            }
        }
    }
    fn tell_people(&self) {
        if let Some(n) = self.net.as_ref().filter(|_| !self.guest) {
            n.everybody(&Msg::People(self.people.clone()));
        }
    }
    fn close(&mut self) {
        let (open, book) = (self.open, self.book.take());
        *self = Self { open, book, ..Default::default() };
    }
}
#[cfg(test)]
impl Desk {
    pub fn known_song(&mut self, code: &str, title: &str, host: &str) {
        let one = Shared { code: code.into(), title: title.into(), host: host.into(), time: 1_700_000_000 };
        self.book = Some(Book { shared: vec![one], ..Default::default() });
    }
}
#[cfg(feature = "png")]
impl Desk {
    pub fn pretend_shared(&mut self, n: usize, now: u64) {
        let all = [("geracao de ouro", "Mathias", 900), ("Night Bus", "Kinn", 90000), ("A Very Long Song Name That Does Not Fit On The Card", "Ana", 700000), ("Beat 4", "Mathias", 2000000)];
        let shared = all.iter().take(n).map(|s| Shared { code: s.0.into(), title: s.0.into(), host: s.1.into(), time: now - s.2 }).collect();
        self.book = Some(Book { shared, ..Default::default() });
    }
    pub fn waiting_to_enter(&mut self) {
        *self = Self { open: true, guest: true, way: Some(Way::new(25.)), ..Default::default() };
        self.way.as_mut().unwrap().begun -= std::time::Duration::from_secs(11);
    }
    pub fn pretend(&mut self, p: &mut Project, n: usize) {
        doc::name_tracks(p);
        p.tracks.iter().flat_map(|t| std::iter::once(&t.audio).chain(t.clips.iter().filter_map(|c| c.source.as_ref().map(|s| &s.audio)))).for_each(|a| drop(self.sums.insert(Arc::as_ptr(a) as usize, (Arc::downgrade(a), [0; 32]))));
        self.mirror = self.list(p).unwrap();
        self.truth = self.mirror.clone();
        (self.live, self.online, self.open) = (true, true, n == 1);
        self.invite = Some(Invite::new());
        self.people = ["Rik", "Ana", "Leo"].iter().enumerate().map(|(i, n)| Person { id: i as u32, name: n.to_string(), color: i as u8 }).collect();
        let at = |t: usize| (p.tracks[t].id, &self.names.0[&p.tracks[t].id]);
        let (a, b) = (at(1), at(2));
        let clips = |t: (u64, &doc::Inner)| t.1.clips.first().map(|c| (t.0, *c)).into_iter().collect::<Vec<_>>();
        let here = [
            Place { playing: true, view: 1, track: a.0, x: 21., y: 0.6, corner: (n == 0).then_some((b.0, 64., 0.8)), chosen: a.0, clips: clips(a), ..Default::default() },
            if n == 2 {
                let (sheet, notes) = &b.1.patterns[0];
                Place { view: 3, track: b.0, sheet: *sheet, x: 6., y: 62., corner: Some((b.0, 1., 68.)), chosen: b.0, notes: notes.iter().take(3).copied().collect(), ..Default::default() }
            } else {
                Place { view: 4, track: at(4).0, x: 0.6, y: 0.5, chosen: at(4).0, clips: clips(b), recording: true, ..Default::default() }
            },
        ];
        for (k, p) in here.into_iter().enumerate() {
            self.places.entry(k as u32 + 1).or_default().go(p);
        }
        if n == 0 {
            let loud = |k: usize| ((k as f32 * 0.021).sin().abs() * (0.6 + 0.4 * (k as f32 * 1.7).sin()) * 110.) as i8;
            self.tapes.insert(2, tape::Tape::of(p.tracks[3].id, 16., 0.07, (0..900).map(|k| [-loud(k), loud(k)]).collect()));
        }
        if n == 1 {
            self.knocking = vec![(9, "Bia".into())];
        }
    }
}
fn sounds(p: &Project) -> impl Iterator<Item = &Audio> {
    p.tracks
        .iter()
        .chain([&p.bus])
        .flat_map(|t| std::iter::once(&t.audio).chain(t.clips.iter().filter_map(|c| c.source.as_ref().map(|s| &s.audio))))
        .filter(|a| !a.is_empty())
}
fn change(old: &Doc, edit: &Edit, new: &Doc) -> Change {
    edit.iter().filter(|(k, _)| !files::beside(k)).map(|(k, _)| (k.clone(), old.get(k).cloned(), new.get(k).cloned())).filter(|c| c.1 != c.2).collect()
}
fn short(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(24).collect::<String>().trim().to_string()
}

impl Studio {
    // Runs on every frame, after the changes of this frame.
    pub fn co_step(&mut self, ctx: &Context) {
        if self.co.moved {
            self.co.close();
        }
        if self.co.net.is_none() && !self.co.guest && !self.landing && !self.demo && !self.prefs.no_coop && !cfg!(any(test, feature = "png")) {
            self.co_host(ctx);
        }
        if (self.landing || self.demo || self.prefs.no_coop) && !self.co.guest && self.co.net.is_some() {
            self.co.close();
        }
        let Some(net) = &self.co.net else { return };
        let news: Vec<In> = net.inbox.try_iter().collect();
        for m in news {
            self.co_hear(m);
        }
        self.co_remember();
        if let Some(rx) = &self.co.summing {
            match rx.try_recv() {
                Ok(list) => {
                    self.co.summing = None;
                    for (a, h, hollow) in list {
                        if !hollow {
                            self.co.keep(&a, h);
                            // It was added here in the meantime, and nobody has to send it.
                            if self.co.hollow.contains(&h) {
                                self.co_audio(h, a);
                            }
                            continue;
                        }
                        // A song that was closed before this sound had arrived.
                        match self.co.audio.get(&h).cloned().filter(|_| !self.co.hollow.contains(&h)) {
                            Some(real) => {
                                self.co.sums.insert(Arc::as_ptr(&a) as usize, (Arc::downgrade(&a), h));
                                self.co_fill(h, &real);
                            }
                            None => {
                                self.co.keep(&a, h);
                                self.co.hollow.insert(h);
                            }
                        }
                    }
                    if self.co.live {
                        self.co_ask();
                    }
                }
                Err(TryRecvError::Disconnected) => self.co.summing = None,
                Err(_) => ctx.request_repaint_after(std::time::Duration::from_millis(30)),
            }
        }
        // Nothing moves under the hand of somebody who is dragging it.
        if !self.history && !self.changed {
            self.co_enter();
            self.co_local();
            self.co_beside();
            if !self.co.due {
                self.co_take();
            }
            self.co_plugs();
        } else if self.history && !self.changed {
            self.co_flow();
        }
        if self.co.knob.is_some_and(|t| t.elapsed().as_millis() > 1200) && self.co.asking.is_none() {
            self.co.knob = None;
            let turned = std::mem::take(&mut self.co.turned);
            if self.co.live {
                self.co.asking = self.p.ask_some(&turned);
            }
        }
        match self.co.asking.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(answers)) => {
                self.co.asking = None;
                let (changed, again) = self.p.told(answers);
                self.changed |= changed;
                if !again.is_empty() {
                    self.co.knob = Some(Instant::now());
                    self.co.turned.extend(again);
                }
            }
            Some(Err(TryRecvError::Empty)) => ctx.request_repaint_after(std::time::Duration::from_millis(50)),
            Some(Err(TryRecvError::Disconnected)) => self.co.asking = None,
            None => {}
        }
        if self.co.again.is_some_and(|t| t.elapsed().as_secs() >= 2) {
            self.co.again = None;
            self.co_ask();
        } else if self.co.again.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        self.co_show();
        self.co_tape();
        if self.co.live && !self.co.guest && self.co.people.len() > 1 && self.co.checked.is_none_or(|t| t.elapsed().as_secs() > 15) {
            self.co.checked = Some(Instant::now());
            if let Some(n) = &self.co.net {
                n.everybody(&Msg::Check(doc::sum(&self.co.truth)));
            }
        }
    }
    // Who else is in the song right now.
    fn co_busy(&mut self, who: u32, edit: &Edit) {
        if who == self.co.me {
            return;
        }
        for (k, _) in edit {
            let Some(t) = k.track() else { continue };
            self.co.busy.insert(t, (who, Instant::now()));
            // Notes and clips are written as a whole, which would undo what a friend just did.
            if matches!(k, Key::Pattern(..) | Key::Note(..) | Key::Clip(..)) {
                self.ai.stale.borrow_mut().insert(t);
            }
        }
    }
    // The friend who changed this track last.
    pub fn co_author(&self, track: u64) -> Option<(String, u64)> {
        let (who, t) = self.co.busy.get(&track)?;
        let p = self.co.people.iter().find(|p| p.id == *who)?;
        Some((p.name.clone(), t.elapsed().as_secs()))
    }
    pub fn co_friends(&self) -> Vec<String> {
        if !self.co.live {
            return vec![];
        }
        self.co.people.iter().filter(|p| p.id != self.co.me).map(|p| p.name.clone()).collect()
    }
    // How many steps there are to take back and to do again, in a song with friends.
    pub fn co_steps(&self) -> Option<(usize, usize)> {
        self.co.live.then(|| (self.co.undo.len(), self.co.redo.len()))
    }
    fn co_name(&self) -> String {
        short(&self.prefs.nick)
    }
    fn co_host(&mut self, ctx: &Context) {
        let book = self.co.book.get_or_insert_with(Book::open);
        let invite = match &self.path {
            Some(x) => match book.songs.get(x) {
                Some(i) => i.clone(),
                None => {
                    let i = Invite::new();
                    book.songs.insert(x.clone(), i.clone());
                    book.save();
                    i
                }
            },
            None => self.co.invite.clone().unwrap_or_else(Invite::new),
        };
        let ctx = ctx.clone();
        self.co.way = Some(Way::new(book.took[0].unwrap_or(4.)));
        self.co.net = Some(Net::open(invite.key, None, move || ctx.request_repaint_after(SOON)));
        self.co.invite = Some(invite);
        self.co.people = vec![Person { id: 0, name: self.co_name(), color: 0 }];
    }
    // A new song was given a place on the disk. The invite goes along.
    pub fn co_saved(&mut self, path: &Path) {
        if self.co.guest {
            return;
        }
        if let (Some(i), Some(b)) = (&self.co.invite, &mut self.co.book) {
            if !b.songs.contains_key(path) {
                b.songs.insert(path.to_owned(), i.clone());
                b.save();
            }
        }
    }
    pub fn co_join(&mut self, text: &str, ctx: &Context) -> bool {
        #[cfg(test)]
        {
            self.co.tried += 1;
        }
        let Some((id, token)) = read_invite(text) else { return false };
        if self.co.code().is_some_and(|c| read_invite(&c).is_some_and(|c| c.0 == id)) {
            self.co.trouble = "This is your own invite. Send it to a friend.".into();
            return true;
        }
        if !self.landing {
            self.close_project();
            if !self.landing {
                self.co.wish = self.question.is_some().then(|| text.to_owned());
                return true;
            }
        }
        self.co.close();
        let book = self.co.book.get_or_insert_with(Book::open);
        let device = *book.device.get_or_insert_with(secret);
        let usual = book.took[1].unwrap_or(6.);
        book.save();
        self.co.way = Some(Way::new(usual));
        let ctx = ctx.clone();
        self.co.net = Some(Net::open(device, Some(id), move || ctx.request_repaint_after(SOON)));
        (self.co.guest, self.co.token, self.co.open) = (true, token, true);
        self.co.came = Some(text.trim().to_owned());
        true
    }
    pub fn co_shared(&mut self) -> Vec<Shared> {
        self.co.book.get_or_insert_with(Book::open).shared.clone()
    }
    pub fn co_forget(&mut self, code: &str) {
        let book = self.co.book.get_or_insert_with(Book::open);
        book.shared.retain(|s| s.code != code);
        book.save();
    }
    // I am in: the start page offers this song from now on.
    fn co_remember(&mut self) {
        if !self.co.live || !self.co.guest {
            return;
        }
        let Some(host) = self.co.people.iter().find(|p| p.id == 0).map(|p| p.name.clone()) else { return };
        let Some(code) = self.co.came.take() else { return };
        let (id, title) = (read_invite(&code), self.p.title.clone());
        let time = std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_secs());
        let book = self.co.book.get_or_insert_with(Book::open);
        book.shared.retain(|s| read_invite(&s.code) != id);
        book.shared.insert(0, Shared { code, title, host, time });
        book.shared.truncate(20);
        book.save();
    }
    pub fn co_leave(&mut self) {
        let guest = self.co.guest;
        self.co.close();
        if guest && !self.landing {
            self.status = "You left. This copy of the song stays with you.".into();
        }
    }
    // A new invite, and nobody can come in with the old one.
    pub fn co_renew(&mut self) {
        if let (Some(b), Some(x)) = (&mut self.co.book, &self.path) {
            b.songs.remove(x);
        }
        self.co.close();
    }
    pub fn co_answer(&mut self, who: u32, yes: bool) {
        let Some(k) = self.co.knocking.iter().position(|x| x.0 == who) else { return };
        let (_, name) = self.co.knocking.remove(k);
        if yes && self.co.full() {
            if self.co.away.remove(&who) {
                self.co.peers.remove(&who);
            }
            if let Some(n) = &self.co.net {
                n.send(who, &Msg::Full);
                n.drop(who);
            }
            self.status = "This song is full. Up to 4 people can be in it.".into();
            return;
        }
        if yes {
            if let (Some(i), Some(d)) = (&mut self.co.invite, self.co.peers.get(&who)) {
                if !i.friends.contains(d) {
                    i.friends.push(*d);
                }
                if let (Some(b), Some(x)) = (&mut self.co.book, &self.path) {
                    b.songs.insert(x.clone(), i.clone());
                    b.save();
                }
            }
            if self.co.away.remove(&who) {
                // Known from now on, so the next connection comes in by itself.
                self.co.peers.remove(&who);
                self.status = format!("{} enters as soon as the connection is back", crate::lang::about(if name.is_empty() { "Your friend" } else { &name }));
            } else {
                self.co.entering.push((who, name));
            }
        } else if self.co.away.remove(&who) {
            self.co.peers.remove(&who);
        } else if let Some(n) = &self.co.net {
            n.send(who, &Msg::No);
            n.drop(who);
        }
    }
    pub fn co_send_away(&mut self, who: u32) {
        if let (Some(i), Some(d)) = (&mut self.co.invite, self.co.peers.get(&who)) {
            i.friends.retain(|f| f != d);
            if let (Some(b), Some(x)) = (&mut self.co.book, &self.path) {
                b.songs.insert(x.clone(), i.clone());
                b.save();
            }
        }
        if let Some(n) = &self.co.net {
            n.send(who, &Msg::No);
            n.drop(who);
        }
    }
    pub fn co_rename(&mut self) {
        let name = self.co_name();
        if let Some(n) = self.co.net.as_ref().filter(|_| self.co.guest) {
            n.send(0, &Msg::Name(name));
        } else if let Some(p) = self.co.people.iter_mut().find(|p| p.id == 0) {
            p.name = name;
            self.co.tell_people();
        }
    }
    fn co_hear(&mut self, m: In) {
        match m {
            In::Online => {
                (self.co.online, self.co.trouble) = (true, String::new());
                if let (Some(w), Some(b)) = (self.co.way.as_mut().filter(|w| !w.there), &mut self.co.book) {
                    w.there = true;
                    b.took[self.co.guest as usize] = Some(w.begun.elapsed().as_secs_f32());
                    b.save();
                }
            }
            In::Coming(got, n) => {
                if let Some(w) = &mut self.co.way {
                    let since = w.coming.map_or_else(Instant::now, |c| c.0);
                    w.coming = Some((since, got, n));
                }
            }
            In::Trouble(why) => {
                self.co.online = false;
                self.co.trouble = why;
            }
            In::Came(who, device) => {
                self.co.peers.insert(who, device);
                if self.co.guest {
                    let hello = Msg::Hello { token: self.co.token, name: self.co_name() };
                    if let Some(n) = &self.co.net {
                        n.send(0, &hello);
                    }
                }
            }
            In::Left(who) => self.co_gone(who),
            In::Audio(h, a) => self.co_audio(h, a),
            In::File(h, path) => self.co_file(h, path),
            In::Part(h, ..) | In::Lost(h) if self.co.files.alive(h) => {}
            In::Part(h, got, n) => drop(self.co.parts.insert(h, (got, n))),
            In::Lost(h) => {
                self.co.parts.remove(&h);
                let n = self.co.lost.entry(h).or_default();
                *n += 1;
                if *n < 6 {
                    self.co.asked.remove(&h);
                    self.co.again = Some(Instant::now());
                }
            }
            In::Got(who, m) if self.co.guest => match m {
                Msg::Wait => self.co.waiting = true,
                Msg::No => {
                    self.co_leave();
                    self.co.trouble = "You were not let in".into();
                }
                Msg::Full => {
                    self.co_leave();
                    self.co.trouble = "This song is full. Up to 4 people can be in it.".into();
                }
                Msg::People(list) => {
                    self.co.places.retain(|k, _| list.iter().any(|p| p.id == *k));
                    self.co.tapes.retain(|k, _| list.iter().any(|p| p.id == *k));
                    // A welcome that still waits for its turn carries an older list.
                    for (_, m) in &mut self.co.queue {
                        if let Msg::Welcome { people, .. } = m {
                            *people = list.clone();
                        }
                    }
                    self.co.people = list;
                }
                Msg::At { who, at } => self.co_at(who, at),
                Msg::Tape { who, piece } => self.co_taped(who, piece),
                Msg::Need(h) => self.co_need(who, h),
                m => self.co.queue.push_back((who, m)),
            },
            In::Got(who, m) => {
                let inside = self.co.people.iter().any(|p| p.id == who);
                match m {
                    Msg::Hello { token, name } if !inside && !self.co.entering.iter().chain(&self.co.knocking).any(|x| x.0 == who) => {
                        let Some(i) = &self.co.invite else { return };
                        let n = self.co.net.as_ref();
                        if token != i.token {
                            if let Some(n) = n {
                                n.send(who, &Msg::No);
                                n.drop(who);
                            }
                            return;
                        }
                        let name = short(&name);
                        // Back after a lost connection: this takes the place of the old question.
                        let device = self.co.peers.get(&who).copied();
                        let old = self.co.away.iter().copied().find(|w| self.co.peers.get(w).copied() == device);
                        if let Some(w) = old {
                            self.co.away.remove(&w);
                            self.co.peers.remove(&w);
                            self.co.knocking.retain(|x| x.0 != w);
                        }
                        if self.co.full() {
                            if let Some(n) = n {
                                n.send(who, &Msg::Full);
                                n.drop(who);
                            }
                            return;
                        }
                        if self.co.peers.get(&who).is_some_and(|d| i.friends.contains(d)) {
                            self.co.entering.push((who, name));
                        } else {
                            if let Some(n) = n {
                                n.send(who, &Msg::Wait);
                            }
                            self.co.knocking.push((who, name));
                        }
                    }
                    _ if !inside => {}
                    Msg::At { at, .. } => {
                        if let Some(n) = &self.co.net {
                            n.everybody(&Msg::At { who, at: at.clone() });
                        }
                        self.co_at(who, at);
                    }
                    Msg::Tape { piece, .. } => {
                        if let Some(n) = &self.co.net {
                            n.everybody(&Msg::Tape { who, piece: piece.clone() });
                        }
                        self.co_taped(who, piece);
                    }
                    Msg::Need(h) => self.co_need(who, h),
                    Msg::Name(name) => {
                        if let Some(p) = self.co.people.iter_mut().find(|p| p.id == who) {
                            p.name = short(&name);
                        }
                        self.co.tell_people();
                    }
                    m => self.co.queue.push_back((who, m)),
                }
            }
        }
    }
    fn co_at(&mut self, who: u32, at: Place) {
        let corner = at.corner.map_or([0.; 2], |c| [c.1, c.2]);
        if who != self.co.me && [at.x, at.y].iter().chain(&corner).all(|v| v.is_finite()) {
            self.co.places.entry(who).or_default().go(at);
        }
    }
    fn co_gone(&mut self, who: u32) {
        if self.co.knocking.iter().any(|x| x.0 == who) {
            self.co.away.insert(who);
            return;
        }
        self.co.peers.remove(&who);
        self.co.entering.retain(|x| x.0 != who);
        self.co.owed.retain(|x| x.1 != who);
        // What it was going to send is asked for again.
        self.co.asked.retain(|_, w| *w != who);
        if self.co.guest {
            self.co.online = false;
            if self.co.live {
                self.status = "The owner of the song is gone. This is your own copy until they are back".into();
            }
            self.co.places.clear();
            self.co.tapes.clear();
            let me = self.co.me;
            self.co.people.retain(|p| p.id == me);
        } else if let Some(k) = self.co.people.iter().position(|p| p.id == who) {
            let p = self.co.people.remove(k);
            self.co.places.remove(&who);
            self.co.tapes.remove(&who);
            self.status = format!("{} left the song", crate::lang::about(&view::called(&p)));
            self.co.tell_people();
        }
    }
    fn co_need(&mut self, who: u32, h: Hash) {
        if let Some(path) = self.co.files.here.get(&h) {
            if let Some(n) = &self.co.net {
                n.file(who, h, path.clone());
            }
            return;
        }
        match self.co.audio.get(&h).filter(|_| !self.co.hollow.contains(&h)) {
            Some(a) => {
                if let Some(n) = &self.co.net {
                    n.audio(who, h, a.clone());
                }
            }
            None => self.co.owed.push((h, who)),
        }
    }
    // A recording is here and takes the place of its silence.
    fn co_audio(&mut self, h: Hash, a: Audio) {
        if self.co.audio.get(&h).is_none_or(|o| o.len() != a.len()) || !self.co.hollow.remove(&h) {
            return;
        }
        self.co.asked.remove(&h);
        self.co.parts.remove(&h);
        self.co.lost.remove(&h);
        self.co.keep(&a, h);
        self.co_fill(h, &a);
        if self.co.hollow.is_empty() {
            self.status = "All the sounds of your friends are here".into();
        }
        for (_, who) in self.co.owed.extract_if(.., |x| x.0 == h).collect::<Vec<_>>() {
            self.co_need(who, h);
        }
    }
    fn co_fill(&mut self, h: Hash, a: &Audio) {
        let co = &self.co;
        let old = |x: &Audio| !Arc::ptr_eq(x, a) && co.sum(x) == Some(h);
        for p in [&mut self.p, &mut self.prev] {
            let mut pool: HashMap<usize, Arc<crate::project::Track>> = HashMap::new();
            for t in &mut p.tracks {
                if old(&t.audio) {
                    (t.audio, t.peaks, t.voice) = (a.clone(), Default::default(), Default::default());
                }
                for s in t.clips.iter_mut().filter_map(|c| c.source.as_mut()).filter(|s| old(&s.audio)) {
                    *s = pool
                        .entry(Arc::as_ptr(s) as usize)
                        .or_insert_with(|| {
                            let mut t = (**s).clone();
                            (t.audio, t.peaks, t.voice) = (a.clone(), Default::default(), Default::default());
                            Arc::new(t)
                        })
                        .clone();
                }
            }
        }
        (self.sync, self.dirty, self.unkept) = (true, true, true);
    }
    // What to write on a clip whose sound is still on its way.
    pub fn co_arriving(&self, a: &Audio) -> Option<(String, Option<f32>)> {
        if self.co.hollow.is_empty() {
            return None;
        }
        let h = self.co.sum(a).filter(|h| self.co.hollow.contains(h))?;
        Some(match self.co.parts.get(&h) {
            Some((got, n)) if *n > 0 => (format!("Receiving… {}%", got * 100 / n), Some(*got as f32 / *n as f32)),
            Some((got, _)) => (format!("Receiving… {} MB", got >> 20), None),
            None => ("Waiting for the sound…".into(), None),
        })
    }
    // Sums up audio that has none yet, away from the window.
    fn co_sums(&mut self) -> bool {
        let mut list: HashMap<usize, Audio> = HashMap::new();
        for a in self.undo.iter().chain([&self.p]).flat_map(sounds) {
            if self.co.sum(a).is_none() {
                list.insert(Arc::as_ptr(a) as usize, a.clone());
            }
        }
        if list.is_empty() {
            return true;
        }
        if self.co.summing.is_none() {
            let (tx, rx) = channel();
            self.co.summing = Some(rx);
            std::thread::spawn(move || {
                let _ = tx.send(list.into_values().map(|a| {
                    let hollow = store::marked(&a);
                    (a.clone(), hollow.unwrap_or_else(|| doc::audio_sum(&a)), hollow.is_some())
                }).collect());
            });
        }
        false
    }
    fn co_enter(&mut self) {
        if self.co.entering.is_empty() || self.recording() || self.co.due || !self.co_sums() {
            return;
        }
        if !self.co.live {
            if let Err(e) = self.p.capture() {
                self.status = e;
            }
            doc::name_tracks(&mut self.p);
            self.prev = self.p.clone();
            // Steps of undo from before go on working.
            let past: Vec<Project> = self.undo.drain(..).collect();
            self.redo.clear();
            let mut steps = vec![];
            for p in past.iter().chain([&self.p.clone()]) {
                let Some(d) = self.co.list(p) else { return };
                let e = doc::diff(&self.co.mirror, &d);
                steps.push(change(&self.co.mirror, &e, &d));
                self.co.mirror = d;
            }
            self.co.undo = steps.into_iter().skip(1).filter(|c| !c.is_empty()).collect();
            self.co.truth = self.co.mirror.clone();
            (self.co.live, self.co.run, self.co.files.look) = (true, doc::fresh(), true);
        }
        for (who, name) in std::mem::take(&mut self.co.entering) {
            let color = (0..8).find(|c| !self.co.people.iter().any(|p| p.color == *c)).unwrap_or(who as u8 % 8);
            let p = Person { id: who, name, color };
            self.status = format!("{} is here", crate::lang::about(&view::called(&p)));
            self.co.people.push(p);
            if let Some(n) = &self.co.net {
                n.trust(who);
            }
            self.co_welcome(who);
            // Guests may still hold audio that never got here.
            let parts = &self.co.parts;
            self.co.asked.retain(|h, _| parts.contains_key(h));
            self.co.lost.clear();
        }
        self.co.tell_people();
        self.co_ask();
    }
    fn co_welcome(&self, who: u32) {
        let Some(n) = &self.co.net else { return };
        let seen = self.co.peers.get(&who).and_then(|d| self.co.seen.get(d)).copied().unwrap_or(0);
        n.send(who, &Msg::Welcome {
            doc: self.co.truth.clone(),
            title: self.p.title.clone(),
            you: who,
            run: self.co.run,
            seen,
            people: self.co.people.clone(),
        });
    }
    // A fade, a volume or a clip that is being dragged moves for the others too, and not only
    // when it is let go. For undo it stays one step.
    fn co_flow(&mut self) {
        if !self.co.live || !self.co.stirred || self.co.due || self.co.people.len() < 2 {
            return;
        }
        // In a large song it takes longer, and is done less often.
        if self.co.flow.is_some_and(|(t, cost)| t.elapsed() < cost * 8 + std::time::Duration::from_millis(50)) {
            return;
        }
        // New tracks have no name of their own before the end.
        let known = self.p.tracks.len() == self.prev.tracks.len() && self.p.tracks.iter().zip(&self.prev.tracks).all(|(a, b)| a.id == b.id && a.id > doc::BUS);
        if !known || !self.co_sums() {
            return;
        }
        let begun = Instant::now();
        self.co.stirred = false;
        let Some(new) = self.co.list(&self.p) else { return };
        let edit = doc::diff(&self.co.mirror, &new);
        if !edit.is_empty() {
            let old = std::mem::replace(&mut self.co.mirror, new);
            self.co.base.get_or_insert(old);
            self.co.commit(edit);
        }
        self.co.flow = Some((Instant::now(), begun.elapsed()));
    }
    fn co_local(&mut self) {
        if !self.co.live {
            self.co.due = false;
            return;
        }
        if !self.co.due || !self.co_sums() {
            return;
        }
        (self.co.due, self.co.stirred) = (false, false);
        let Some(new) = self.co.list(&self.p) else { return };
        let edit = doc::diff(&self.co.mirror, &new);
        let old = std::mem::replace(&mut self.co.mirror, new);
        let base = self.co.base.take();
        if edit.is_empty() && base.is_none() {
            return;
        }
        for (k, v) in &edit {
            if let (Key::Slot(t, n, 3), Some(v)) = (k, v) {
                self.co.plugs.insert((*t, *n), v.clone());
            }
            self.co.files.look |= files::is_vault(k);
        }
        let step = match base {
            Some(b) => change(&b, &doc::diff(&b, &self.co.mirror), &self.co.mirror),
            None => change(&old, &edit, &self.co.mirror),
        };
        // It was dragged back to where it began, so there is nothing to undo.
        if step.is_empty() {
            if !edit.is_empty() {
                self.co.commit(edit);
            }
            return;
        }
        self.co.undo.push(step);
        if self.co.undo.len() > 60 {
            self.co.undo.remove(0);
        }
        self.co.redo.clear();
        if !edit.is_empty() {
            self.co.commit(edit);
        }
    }
    // Takes back the last step of this person. What others changed since then stays.
    pub fn co_undo(&mut self, redo: bool) {
        if self.co.due || self.history {
            return;
        }
        let step = if redo { self.co.redo.pop() } else { self.co.undo.pop() };
        let Some(step) = step else { return };
        let edit: Edit = step.into_iter().filter(|(k, _, new)| self.co.mirror.get(k) == new.as_ref()).map(|(k, old, _)| (k, old)).collect();
        if edit.is_empty() {
            self.status = "Somebody else has changed this since".into();
            return;
        }
        let old = self.co.mirror.clone();
        let mut new = old.clone();
        doc::apply(&mut new, &edit);
        let edit = doc::diff(&old, &new);
        let back = change(&old, &edit, &new);
        if redo { &mut self.co.undo } else { &mut self.co.redo }.push(back);
        self.co.commit(edit);
        self.co_bring();
    }
    // Changes of the others.
    fn co_take(&mut self) {
        let mut news = false;
        while let Some((who, m)) = self.co.queue.pop_front() {
            match m {
                Msg::Edit { seq, edit } if !self.co.guest => {
                    let Some(d) = self.co.peers.get(&who).copied() else { continue };
                    let last = self.co.seen.entry(d).or_default();
                    if seq <= *last {
                        continue;
                    }
                    *last = seq;
                    self.co_busy(who, &edit);
                    doc::apply(&mut self.co.truth, &edit);
                    if let Some(n) = &self.co.net {
                        n.everybody(&Msg::Done { who, seq, edit });
                    }
                    news = true;
                }
                Msg::Again if !self.co.guest => self.co_welcome(who),
                Msg::Done { who, seq, edit } if self.co.guest && self.co.live => {
                    self.co_busy(who, &edit);
                    doc::apply(&mut self.co.truth, &edit);
                    if who == self.co.me {
                        self.co.pending.retain(|x| x.0 > seq);
                    }
                    news = true;
                }
                Msg::Check(h) if self.co.guest && self.co.live => {
                    if doc::sum(&self.co.truth) != h {
                        if let Some(n) = &self.co.net {
                            n.send(0, &Msg::Again);
                        }
                    }
                }
                Msg::Welcome { doc, title, you, run, seen, people } if self.co.guest => {
                    self.co_arrive(doc, title, run, seen);
                    (self.co.me, self.co.people, self.co.waiting) = (you, people, false);
                    (self.co.online, self.co.trouble) = (true, String::new());
                    self.co.files.anew();
                    self.co.asked.clear();
                    self.co.parts.clear();
                    self.co.lost.clear();
                    // What was done while the connection was gone.
                    if let Some(n) = &self.co.net {
                        for (seq, edit) in &self.co.pending {
                            n.send(0, &Msg::Edit { seq: *seq, edit: edit.clone() });
                        }
                    }
                    self.co.sent.1 = None;
                    news = true;
                }
                _ => {}
            }
        }
        if news {
            self.co_bring();
        }
    }
    fn co_arrive(&mut self, doc: Doc, title: String, run: u64, seen: u64) {
        if !self.co.live {
            self.replace(Project::blank(), None);
            self.co.moved = false;
            self.p.title = short(&title);
            self.p.tracks.clear();
            doc::name_tracks(&mut self.p);
            (self.landing, self.dirty, self.co.live) = (false, true, true);
            self.co.open = false;
            self.status = "You are in the song".into();
        } else if run != self.co.run {
            // The host opened the song anew, where nothing of the last hour may be known.
            if !self.co.pending.is_empty() {
                let dir = home().join("Co-op copies");
                let time = std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_secs());
                let plain: String = self.p.title.chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).collect();
                let file = dir.join(format!("{plain} {time}.rustle"));
                let done = fs::create_dir_all(&dir).map_err(crate::project::err).and_then(|_| self.p.save(&file));
                self.notice = Some(match done {
                    Ok(()) => format!("The song was opened anew by its owner. Your version is kept in {}", file.display()),
                    Err(e) => e,
                });
            }
            self.co.pending.clear();
            self.co.undo.clear();
            self.co.redo.clear();
        }
        self.co.run = run;
        self.co.pending.retain(|x| x.0 > seen);
        self.co.seq = self.co.seq.max(seen);
        self.co.truth = doc;
    }
    // Brings the song here to the state that everybody has, with what is not yet confirmed.
    fn co_bring(&mut self) {
        let view = if self.co.guest { self.co.truth_with_mine() } else { self.co.truth.clone() };
        let news = doc::diff(&self.co.mirror, &view);
        if news.is_empty() {
            return;
        }
        if news.iter().all(|(k, _)| files::beside(k)) {
            doc::apply(&mut self.co.mirror, &news);
            return self.co_besides(&news, &view, None);
        }
        let before = self.co_samples(&news);
        let touched: HashSet<u64> = news.iter().filter_map(|(k, _)| k.track()).collect();
        // What is selected here is held by name while the numbers change.
        let names = &self.co.names.0;
        let ids: Vec<u64> = self.p.tracks.iter().map(|t| t.id).collect();
        let inner = |i: usize| ids.get(i).and_then(|t| names.get(t));
        let clip = |i: usize, j: usize| inner(i).and_then(|n| n.clips.get(j).copied());
        let clips: Vec<(u64, u64)> = self.nav.selected.iter().filter_map(|&(i, j)| Some((ids[i], clip(i, j)?))).collect();
        let one = self.clip.and_then(|j| clip(self.sel, j));
        let sheet = inner(self.sel).and_then(|n| n.patterns.get(self.pat));
        let notes: Vec<u64> = self.nav.note_ids.iter().filter_map(|&k| sheet?.1.get(k).copied()).collect();
        let note = self.note.and_then(|k| sheet?.1.get(k).copied());
        let sheet = sheet.map(|s| s.0);
        let sel = ids.get(self.sel).copied();

        let rows = |n: &doc::Inner| (n.clips.clone(), n.patterns.iter().map(|p| p.0).collect::<Vec<_>>());
        let inside: Vec<_> = touched.iter().filter_map(|t| Some((*t, rows(names.get(t)?)))).collect();
        let mut names = std::mem::take(&mut self.co.names);
        let co = &mut self.co;
        let mut find = |h: Hash, n: usize| {
            if let Some(a) = co.audio.get(&h) {
                return Some(a.clone());
            }
            if n == 0 || n > doc::LONGEST {
                return None;
            }
            let a = store::hollow(h, n);
            co.keep(&a, h);
            co.hollow.insert(h);
            Some(a)
        };
        doc::render(&view, &mut self.p, &mut names, Some(&touched), &mut find);
        self.co.names = names;

        // My recording channels are known again after the connection was gone.
        for t in self.p.tracks.iter_mut().filter(|t| !ids.contains(&t.id)) {
            t.rec = self.prefs.armed.contains(&t.id);
        }
        let now: HashMap<u64, usize> = self.p.tracks.iter().enumerate().map(|(i, t)| (t.id, i)).collect();
        if ids.len() != self.p.tracks.len() || ids.iter().enumerate().any(|(i, t)| now.get(t) != Some(&i)) {
            let ways: Vec<_> = self.p.tracks.iter().map(|t| t.routing.clone()).collect();
            if ids.iter().enumerate().any(|(i, t)| now.get(t) != Some(&i)) {
                self.ai.moved.set(true);
            }
            // The master has no number that could change.
            self.remap_tracks(|i| if i < ids.len() { now.get(&ids[i]).copied() } else { (i > ids.len()).then_some(i) });
            self.p.tracks.iter_mut().zip(ways).for_each(|(t, w)| t.routing = w);
        }
        let names = &self.co.names.0;
        // An AI that knows the clips of a track by their numbers has to look again.
        for (t, old) in inside {
            let same = names.get(&t).map(rows).is_none_or(|new| new.0.starts_with(&old.0) && new.1.starts_with(&old.1));
            if !same {
                self.ai.stale.borrow_mut().insert(t);
            }
        }
        let place = |t: u64, c: u64| names.get(&t)?.clips.iter().position(|x| *x == c);
        self.nav.selected = clips.into_iter().filter_map(|(t, c)| Some((*now.get(&t)?, place(t, c)?))).collect();
        if let Some(t) = sel.filter(|t| now.contains_key(t)) {
            self.clip = one.and_then(|c| place(t, c));
            let sheets = names.get(&t).map_or(&[][..], |n| &n.patterns);
            self.pat = sheets.iter().position(|s| Some(s.0) == sheet).unwrap_or(0);
            let find = |n: &u64| sheets.get(self.pat)?.1.iter().position(|x| x == n);
            self.nav.note_ids = notes.iter().filter_map(find).collect();
            self.note = note.as_ref().and_then(find);
        } else if self.p.tracks.is_empty() {
            self.select(0);
        }
        let slots = |i: usize, j: usize| j == crate::panels::SYNTH || self.p.channel(i).is_some_and(|t| j < t.inserts.len());
        self.fx.panels.open.retain(|&(i, j)| slots(i, j));
        self.fx.editing = self.fx.editing.filter(|&(i, j)| slots(i, j));
        self.fx.replace = self.fx.replace.filter(|&(i, j)| slots(i, j));
        self.nav.gesture = None;
        self.nav.auto = None;
        self.auto.touched();
        doc::name_tracks(&mut self.p);
        self.prev = self.p.clone();
        // A friend with an older version still sends it. It changes nothing here.
        for (k, v) in &news {
            match (k, v) {
                (Key::Track(_, f), Some(v)) if f == doc::MUTE || f.ends_with(crate::project::REC) => {
                    self.co.mirror.insert(k.clone(), v.clone());
                }
                (Key::Track(_, f), None) if f.ends_with(crate::project::REC) => {
                    self.co.mirror.remove(k);
                }
                _ => {}
            }
        }
        self.co_besides(&news, &view, before);
        if let Some(d) = self.co.list(&self.p) {
            self.co.mirror = d;
        }
        (self.sync, self.dirty, self.unkept) = (true, true, true);
        self.co_ask();
    }
    // Asks for audio that is missing here: a guest asks the host, and the host whoever is there.
    fn co_ask(&mut self) {
        let Some(n) = &self.co.net else { return };
        for h in &self.co.hollow {
            if self.co.asked.contains_key(h) {
                continue;
            }
            if store::has(*h) {
                n.look(*h);
                self.co.asked.insert(*h, u32::MAX);
                continue;
            }
            if self.co.guest {
                n.send(0, &Msg::Need(*h));
                self.co.asked.insert(*h, 0);
            } else {
                for p in self.co.people.iter().filter(|p| p.id != 0) {
                    n.send(p.id, &Msg::Need(*h));
                    self.co.asked.insert(*h, p.id);
                }
            }
        }
    }
    // Starts plug-ins that the others added, one after the other.
    fn co_plugs(&mut self) {
        if !self.co.live {
            return;
        }
        if let Some((at, data, name, rx)) = self.co.plug.take() {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {
                    self.co.plug = Some((at, data, name, rx));
                    return;
                }
                Ok(Ok(new)) => {
                    let k = self.co.names.0.get(&at.0).and_then(|n| n.slots.iter().position(|s| *s == at.1));
                    let t = self.p.tracks.iter_mut().chain([&mut self.p.bus]).find(|t| t.id == at.0);
                    let slot = t.and_then(|t| if at.1 == 0 { t.instrument.as_mut() } else { t.inserts.get_mut(k?) });
                    if let Some(s) = slot.filter(|s| s.data == data) {
                        *s = Insert {
                            enabled: s.enabled,
                            wet: s.wet,
                            curves: std::mem::take(&mut s.curves),
                            name: s.name.clone(),
                            vendor: s.vendor.clone(),
                            path: s.path.clone(),
                            data: data.clone(),
                            ..new
                        };
                        self.co.plugs.insert(at, data);
                        self.prev = self.p.clone();
                        self.sync = true;
                    }
                }
                _ => drop(self.co.lacking.insert(at, name)),
            }
        }
        let mut next = None;
        for t in self.p.tracks.iter().chain([&self.p.bus]) {
            let Some(names) = self.co.names.0.get(&t.id) else { continue };
            for (n, s) in t.instrument.iter().map(|s| (0, s)).chain(names.slots.iter().copied().zip(&t.inserts)) {
                if s.native().is_some() || s.path.as_os_str().is_empty() {
                    continue;
                }
                let at = (t.id, n);
                if s.live.is_some() && !self.co.plugs.contains_key(&at) {
                    self.co.plugs.insert(at, s.data.clone());
                }
                let same = self.co.plugs.get(&at) == Some(&s.data);
                if next.is_none() && !(s.live.is_some() && same) && !self.co.lacking.contains_key(&at) {
                    next = Some((at, s.path.clone(), s.data.clone(), s.name.clone(), s.live.is_some().then(|| s.clone())));
                }
            }
        }
        let Some((at, path, data, name, runs)) = next else { return };
        let hz = self.a.as_ref().map_or(self.hz, |a| a.hz);
        let (tx, rx) = channel();
        self.co.plug = Some((at, data.clone(), name, rx));
        std::thread::spawn(move || {
            if let Some(s) = runs.and_then(|s| s.take_on(&data).ok()) {
                let _ = tx.send(Ok(s));
                return;
            }
            // The name in the song stays, also where the file has another one.
            let found = crate::catalog::here(&path, true).ok_or(String::new());
            let _ = tx.send(found.and_then(|p| Insert::load_role(&p, hz, &data, at.1 == 0)));
        });
    }
    // Where this person is, for the others.
    fn co_show(&mut self) {
        if !self.co.live {
            return;
        }
        let names = &self.co.names.0;
        let mut at = std::mem::take(&mut self.co.mine);
        if (at.view, at.x) == (0, 0.) {
            // The mouse is outside of the window, so the pointer stays where it was.
            at = Place { corner: None, ..self.co.sent.0.clone() };
        }
        let t = self.p.tracks.get(self.sel).filter(|_| !self.fx.master);
        at.chosen = t.map_or(if self.fx.master { doc::BUS } else { 0 }, |t| t.id);
        let clip = |i: usize, j: usize| {
            let t = self.p.tracks.get(i)?.id;
            Some((t, *names.get(&t)?.clips.get(j)?))
        };
        let one = self.clip.map(|j| (self.sel, j)).filter(|x| !self.nav.selected.contains(x));
        at.clips = self.nav.selected.iter().copied().chain(one).take(200).filter_map(|(i, j)| clip(i, j)).collect();
        let sheet = t.and_then(|t| names.get(&t.id)?.patterns.get(self.pat));
        at.notes = self.nav.note_ids.iter().take(200).filter_map(|k| sheet?.1.get(*k).copied()).collect();
        at.recording = self.recording();
        at.playing = self.playing();
        let late = self.co.sent.1.is_none_or(|t| t.elapsed().as_millis() >= 45);
        if late && at != self.co.sent.0 || self.co.sent.1.is_none() {
            if let Some(n) = self.co.net.as_ref().filter(|_| self.co.people.len() > 1) {
                let m = Msg::At { who: 0, at: at.clone() };
                if self.co.guest {
                    n.send(0, &m);
                } else {
                    n.everybody(&m);
                }
            }
            self.co.sent = (at, Some(Instant::now()));
        }
    }
    pub fn co_part(&mut self) {
        self.co_leave();
        self.co.invite = None;
    }
    pub fn co_ask_to_leave(&mut self) {
        let text = "Leave the song? Your copy stays open and is no longer updated.";
        self.ask(text.into(), "Leave", None, crate::question::Then::LeaveFriends);
    }
}
#[test]
fn invites_survive_a_chat() {
    let i = Invite::new();
    let code = i.code();
    let (id, token) = read_invite(&format!("Entra ai: {}\n valeu!", code.to_uppercase())).unwrap();
    assert_eq!((id, token), (*iroh::SecretKey::from_bytes(&i.key).public().as_bytes(), i.token));
    assert!(read_invite(&code[..60]).is_none() && read_invite("rustle-").is_none());
}
#[cfg(test)]
pub fn doc_sum(a: &[crate::project::Frame]) -> Hash {
    doc::audio_sum(a)
}
