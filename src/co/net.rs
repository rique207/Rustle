// The way between the computers. It goes straight from one to the other, and through a
// public relay only where a router allows nothing else. Everything is encrypted between them.
use super::doc::{Audio, Doc, Edit, Hash, LONGEST};
use super::store;
use iroh::{
    endpoint::{presets, ConnectOptions, Connection, RecvStream, SendStream},
    Endpoint, EndpointId, SecretKey,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{
        mpsc::{Receiver, Sender},
        Arc, Mutex,
    },
    time::Duration,
};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

// The newest one that both sides know is taken. Since the second, sounds travel as the file
// they came from, and say how long they are.
const ALPN: &[u8] = b"rustle/co-op/2";
const OLD: &[u8] = b"rustle/co-op/1";
// People in one song, with the host.
pub const SEATS: usize = 4;
// Calls at once, also of those who still wait at the door.
const ROOM: usize = 12;
const BIGGEST: usize = 512 << 20;

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Person {
    pub id: u32,
    pub name: String,
    pub color: u8,
}
// Where somebody is, in places of the song and not of the screen.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
pub struct Place {
    // 0 elsewhere, 1 Playlist, 2 track list, 3 Piano Roll, 4 Mixer.
    pub view: u8,
    pub track: u64,
    pub sheet: u64,
    pub x: f32,
    pub y: f32,
    // Where the box being drawn around things began: a track, and a place like x and y.
    pub corner: Option<(u64, f32, f32)>,
    pub chosen: u64,
    pub clips: Vec<(u64, u64)>,
    pub notes: Vec<u64>,
    pub recording: bool,
    pub playing: bool,
}
#[derive(Serialize, Deserialize)]
pub enum Msg {
    Hello { token: [u8; 16], name: String },
    // The host is being asked.
    Wait,
    No,
    Welcome { doc: Doc, title: String, you: u32, run: u64, seen: u64, people: Vec<Person> },
    Edit { seq: u64, edit: Edit },
    Done { who: u32, seq: u64, edit: Edit },
    People(Vec<Person>),
    At { who: u32, at: Place },
    Need(Hash),
    Check(Hash),
    Again,
    Name(String),
    // All seats are taken.
    Full,
    Tape { who: u32, piece: super::tape::Piece },
}
pub enum In {
    Online,
    // How much of something long is here, and how long it is.
    Coming(usize, usize),
    Trouble(String),
    // Somebody came in, with the lasting name of their computer.
    Came(u32, [u8; 32]),
    Got(u32, Msg),
    Audio(Hash, Audio),
    // How many bytes of a sound are here, and of how many. Older friends do not tell, which is 0.
    Part(Hash, usize, usize),
    // A file of an instrument.
    File(Hash, std::path::PathBuf),
    // A sound did not get here.
    Lost(Hash),
    Left(u32),
}
enum Out {
    Send(Option<u32>, Arc<Vec<u8>>),
    Audio(u32, Hash, Audio),
    File(u32, Hash, std::path::PathBuf),
    Look(Hash),
    Trust(u32),
    Drop(u32),
}
pub struct Net {
    out: UnboundedSender<Out>,
    pub inbox: Receiver<In>,
}
type Fault = Box<dyn std::error::Error + Send + Sync>;
struct Peer {
    out: UnboundedSender<Arc<Vec<u8>>>,
    link: Connection,
    // Before the host agreed, only a greeting is read.
    trusted: Arc<std::sync::atomic::AtomicBool>,
}
struct Shared {
    peers: Mutex<HashMap<u32, Peer>>,
    inbox: Sender<In>,
    wake: Box<dyn Fn() + Send + Sync>,
}
impl Shared {
    fn tell(&self, m: In) {
        let _ = self.inbox.send(m);
        (self.wake)();
    }
}

// The search for the network asks Windows through COM. That goes away with the last thread
// that set it up, also in the middle of the question, so it is held for as long as Rustle runs.
fn hold_com() {
    #[link(name = "ole32")]
    extern "system" {
        fn CoIncrementMTAUsage(cookie: *mut *mut std::ffi::c_void) -> i32;
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    #[cfg(test)]
    if std::env::var_os("RUSTLE_LOOSE_COM").is_some() {
        return;
    }
    ONCE.call_once(|| unsafe {
        CoIncrementMTAUsage(&mut std::ptr::null_mut());
    });
}

impl Net {
    // `to` is the computer to visit. Without it, others can come here.
    pub fn open(key: [u8; 32], to: Option<[u8; 32]>, wake: impl Fn() + Send + Sync + 'static) -> Self {
        hold_com();
        let (out, mut orders) = unbounded_channel();
        let (inbox_to, inbox) = std::sync::mpsc::channel();
        let s = Arc::new(Shared { peers: Default::default(), inbox: inbox_to, wake: Box::new(wake) });
        std::thread::Builder::new()
            .name("co-op".into())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() else {
                    return s.tell(In::Trouble("No connection".into()));
                };
                rt.block_on(async {
                    let job = tokio::spawn(keep(key, to, s.clone()));
                    // Ends when the song is closed.
                    while let Some(o) = orders.recv().await {
                        order(&s, o);
                    }
                    let peers: Vec<_> = s.peers.lock().unwrap().drain().collect();
                    if !peers.is_empty() {
                        // The last words should still arrive.
                        tokio::time::sleep(Duration::from_millis(250)).await;
                    }
                    for (_, p) in peers {
                        p.link.close(0u32.into(), b"");
                    }
                    // The goodbye is sent before the line is taken down.
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    job.abort();
                });
                rt.shutdown_timeout(Duration::from_millis(200));
            })
            .ok();
        Self { out, inbox }
    }
    pub fn send(&self, to: u32, m: &Msg) {
        let _ = self.out.send(Out::Send(Some(to), pack(m)));
    }
    pub fn everybody(&self, m: &Msg) {
        let _ = self.out.send(Out::Send(None, pack(m)));
    }
    pub fn audio(&self, to: u32, h: Hash, a: Audio) {
        let _ = self.out.send(Out::Audio(to, h, a));
    }
    pub fn file(&self, to: u32, h: Hash, path: std::path::PathBuf) {
        let _ = self.out.send(Out::File(to, h, path));
    }
    // Looks for a sound among the ones that were kept here.
    pub fn look(&self, h: Hash) {
        let _ = self.out.send(Out::Look(h));
    }
    pub fn trust(&self, who: u32) {
        let _ = self.out.send(Out::Trust(who));
    }
    pub fn drop(&self, who: u32) {
        let _ = self.out.send(Out::Drop(who));
    }
}
fn pack(m: &Msg) -> Arc<Vec<u8>> {
    Arc::new(bincode::serialize(m).unwrap_or_default())
}
fn order(s: &Arc<Shared>, o: Out) {
    use std::sync::atomic::Ordering::Relaxed;
    let mut peers = s.peers.lock().unwrap();
    match o {
        Out::Send(Some(to), m) => drop(peers.get(&to).map(|p| p.out.send(m))),
        Out::Send(None, m) => {
            for p in peers.values().filter(|p| p.trusted.load(Relaxed)) {
                let _ = p.out.send(m.clone());
            }
        }
        Out::Trust(who) => drop(peers.get(&who).map(|p| p.trusted.store(true, Relaxed))),
        Out::Drop(who) => {
            if let Some(p) = peers.remove(&who) {
                tokio::spawn(async move {
                    // So that the answer is still read.
                    tokio::time::sleep(Duration::from_millis(600)).await;
                    p.link.close(1u32.into(), b"");
                });
            }
        }
        Out::Look(h) => {
            let s = s.clone();
            tokio::task::spawn_blocking(move || match store::dir().and_then(|d| store::find(&d, h)) {
                Some(a) => s.tell(In::Audio(h, a)),
                None => {
                    store::forget(h);
                    s.tell(In::Lost(h));
                }
            });
        }
        Out::File(to, h, path) => {
            // Versions that do not know this never ask for it.
            let Some(link) = peers.get(&to).map(|p| p.link.clone()).filter(|l| l.alpn() == ALPN) else { return };
            tokio::spawn(async move {
                let Some(bytes) = tokio::task::spawn_blocking(move || super::files::load(h, &path)).await? else { return Ok(()) };
                let mut w = link.open_uni().await?;
                let _ = w.set_priority(-2);
                w.write_all(&h).await?;
                w.write_all(&(bytes.len() as u64).to_le_bytes()).await?;
                w.write_all(&bytes).await?;
                w.finish()?;
                let _ = w.stopped().await;
                Ok::<_, Fault>(())
            });
        }
        Out::Audio(to, h, a) => {
            let Some(link) = peers.get(&to).map(|p| p.link.clone()) else { return };
            tokio::spawn(async move {
                let new = link.alpn() == ALPN;
                let bytes = tokio::task::spawn_blocking(move || store::load(h, &a, new)).await?;
                let mut w = link.open_uni().await?;
                // What people do goes first, the audio fills the rest.
                let _ = w.set_priority(-1);
                w.write_all(&h).await?;
                if new {
                    w.write_all(&(bytes.len() as u64).to_le_bytes()).await?;
                }
                w.write_all(&bytes).await?;
                w.finish()?;
                let _ = w.stopped().await;
                Ok::<_, Fault>(())
            });
        }
    }
}
fn known() -> Vec<Vec<u8>> {
    #[cfg(test)]
    if std::env::var_os("RUSTLE_OLD_LINE").is_some() {
        return vec![OLD.to_vec()];
    }
    vec![ALPN.to_vec(), OLD.to_vec()]
}
async fn keep(key: [u8; 32], to: Option<[u8; 32]>, s: Arc<Shared>) {
    loop {
        let why = match session(key, to, &s).await {
            Ok(()) => return,
            Err(e) => e,
        };
        s.tell(In::Trouble(why.to_string()));
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}
async fn session(key: [u8; 32], to: Option<[u8; 32]>, s: &Arc<Shared>) -> Result<(), Fault> {
    let here = Endpoint::builder(presets::N0)
        .secret_key(SecretKey::from_bytes(&key))
        .alpns(known())
        .bind()
        .await?;
    if let Some(to) = to {
        let id = EndpointId::from_bytes(&to)?;
        // A call that gets lost is soon tried again. Who is far away gets more time.
        let mut patience = [6, 10, 20].into_iter().chain(std::iter::repeat(20));
        loop {
            let call = async {
                let both = ConnectOptions::new().with_additional_alpns(vec![OLD.to_vec()]);
                Ok::<_, Fault>(here.connect_with_opts(id, ALPN, both).await?.await?)
            };
            match tokio::time::timeout(Duration::from_secs(patience.next().unwrap_or(20)), call).await {
                Ok(Ok(link)) => {
                    let (w, r) = link.open_bi().await?;
                    s.tell(In::Online);
                    talk(s, 0, link, w, r, true).await;
                }
                Ok(Err(e)) => s.tell(In::Trouble(e.to_string())),
                Err(_) => s.tell(In::Trouble("No answer".into())),
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }
    let watch = {
        let (here, s) = (here.clone(), s.clone());
        tokio::spawn(async move {
            here.online().await;
            s.tell(In::Online);
        })
    };
    let mut next = 1;
    while let Some(call) = here.accept().await {
        if s.peers.lock().unwrap().len() >= ROOM {
            call.refuse();
            continue;
        }
        let (who, s) = (next, s.clone());
        next += 1;
        tokio::spawn(async move {
            let link = call.await?;
            let pair = tokio::time::timeout(Duration::from_secs(10), link.accept_bi()).await??;
            talk(&s, who, link, pair.0, pair.1, false).await;
            Ok::<_, Fault>(())
        });
    }
    watch.abort();
    Err("Offline".into())
}
async fn sound(s: &Shared, h: Hash, r: &mut RecvStream, new: bool) -> Result<Vec<u8>, Fault> {
    const MOST: usize = LONGEST * 8 + 64;
    let mut total = 0;
    if new {
        let mut n = [0; 8];
        r.read_exact(&mut n).await?;
        total = u64::from_le_bytes(n) as usize;
    }
    if total > MOST {
        return Err("Too long".into());
    }
    let (mut bytes, mut told) = (vec![], 0);
    while let Some(part) = r.read_chunk(1 << 16).await? {
        bytes.extend_from_slice(&part);
        if bytes.len() > if new { total } else { MOST } {
            return Err("Too long".into());
        }
        if bytes.len() - told > 1 << 18 {
            told = bytes.len();
            s.tell(In::Part(h, told, total));
        }
    }
    if new && bytes.len() != total {
        return Err("Cut off".into());
    }
    Ok(bytes)
}
// Everything with one other computer, until it leaves.
async fn talk(s: &Arc<Shared>, who: u32, link: Connection, mut w: SendStream, mut r: RecvStream, trusted: bool) {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    let (out, mut queue) = unbounded_channel::<Arc<Vec<u8>>>();
    let trusted = Arc::new(AtomicBool::new(trusted));
    s.peers.lock().unwrap().insert(who, Peer { out, link: link.clone(), trusted: trusted.clone() });
    s.tell(In::Came(who, *link.remote_id().as_bytes()));
    let writer = tokio::spawn(async move {
        while let Some(m) = queue.recv().await {
            w.write_all(&(m.len() as u32).to_le_bytes()).await?;
            w.write_all(&m).await?;
        }
        Ok::<_, Fault>(())
    });
    let sounds = {
        let (link, s, trusted) = (link.clone(), s.clone(), trusted.clone());
        tokio::spawn(async move {
            while let Ok(mut r) = link.accept_uni().await {
                if !trusted.load(Relaxed) {
                    continue;
                }
                let (s, new) = (s.clone(), link.alpn() == ALPN);
                tokio::spawn(async move {
                    let mut h = [0; 32];
                    r.read_exact(&mut h).await?;
                    let bytes = match sound(&s, h, &mut r, new).await {
                        Ok(b) => b,
                        Err(e) => {
                            s.tell(In::Lost(h));
                            return Err(e);
                        }
                    };
                    if super::files::is_raw(&bytes) {
                        let to = tokio::task::spawn_blocking(move || super::files::store(h, &bytes)).await;
                        s.tell(to.ok().flatten().map_or(In::Lost(h), |p| In::File(h, p)));
                        return Ok(());
                    }
                    let a = tokio::task::spawn_blocking(move || {
                        let (a, same) = store::open(h, &bytes)?;
                        if let Some(d) = store::dir().filter(|_| same) {
                            store::keep(&d, h, &bytes);
                        }
                        Some(a)
                    });
                    s.tell(match a.await {
                        Ok(Some(a)) => In::Audio(h, a),
                        _ => In::Lost(h),
                    });
                    Ok::<_, Fault>(())
                });
            }
        })
    };
    let _: Result<(), Fault> = async {
        loop {
            let mut n = [0; 4];
            r.read_exact(&mut n).await?;
            let n = u32::from_le_bytes(n) as usize;
            if n > if trusted.load(Relaxed) { BIGGEST } else { 1024 } {
                return Err("Too long".into());
            }
            // Room is made as the bytes come in, not for what was claimed.
            let mut bytes = vec![];
            while bytes.len() < n {
                let k = bytes.len();
                bytes.resize((k + (1 << 20)).min(n), 0);
                r.read_exact(&mut bytes[k..]).await?;
                if n > 1 << 20 {
                    s.tell(In::Coming(bytes.len(), n));
                }
            }
            use bincode::Options;
            let m = bincode::DefaultOptions::new().with_fixint_encoding().with_limit(n as u64).deserialize(&bytes)?;
            s.tell(In::Got(who, m));
        }
    }
    .await;
    writer.abort();
    sounds.abort();
    link.close(0u32.into(), b"");
    s.peers.lock().unwrap().remove(&who);
    s.tell(In::Left(who));
}

// Audio without loss in about half the room: each sample as the difference to what the two
// before it promised. Where samples are no whole numbers of 24 bits, they go as they are.
const PART: usize = 4096;
const FULL: f32 = 8388608.;
pub fn squeeze(a: &[[f32; 2]]) -> Vec<u8> {
    let mono = a.iter().all(|f| f[0].to_bits() == f[1].to_bits());
    let sides = if mono { 1 } else { 2 };
    // Whole numbers of 24 bits, and no negative zero.
    let whole = a.iter().flatten().all(|x| {
        let v = x * FULL;
        v.abs() <= FULL && v.fract() == 0. && (v != 0. || x.to_bits() == 0)
    });
    // Recordings of 16 bits leave the lowest ones empty.
    let spare = if whole { a.iter().flatten().fold(0, |o, x| o | (x * FULL) as i32).trailing_zeros().min(23) } else { 0 };
    let mut out = vec![if whole { spare as u8 + 1 } else { 0 }, sides as u8];
    out.extend((a.len() as u64).to_le_bytes());
    if !whole {
        a.iter().for_each(|f| f[..sides].iter().for_each(|x| out.extend(x.to_le_bytes())));
        return out;
    }
    let (mut acc, mut held) = (0u64, 0u32);
    let mut put = |out: &mut Vec<u8>, v: u64, n: u32| {
        acc |= v << held;
        held += n;
        while held >= 8 {
            out.push(acc as u8);
            acc >>= 8;
            held -= 8;
        }
    };
    let mut past = [[0i64; 2]; 2];
    for part in a.chunks(PART) {
        for side in 0..sides {
            let rest: Vec<u64> = part
                .iter()
                .map(|f| {
                    let v = (f[side] * FULL) as i64 >> spare;
                    let d = v - (2 * past[side][0] - past[side][1]);
                    past[side] = [v, past[side][0]];
                    ((d << 1) ^ (d >> 63)) as u64
                })
                .collect();
            let mean = rest.iter().sum::<u64>() / rest.len() as u64;
            let k = (64 - mean.leading_zeros()).min(28);
            put(&mut out, k as u64, 5);
            for v in rest {
                let high = v >> k;
                if high < 24 {
                    put(&mut out, (1 << high) - 1, high as u32 + 1);
                    put(&mut out, v & ((1 << k) - 1), k);
                } else {
                    put(&mut out, (1 << 24) - 1, 24);
                    put(&mut out, v, 30);
                }
            }
        }
    }
    put(&mut out, 0, 7);
    out
}
pub fn unfold(b: &[u8]) -> Option<Vec<[f32; 2]>> {
    let (kind, sides) = (*b.first()?, *b.get(1)? as usize);
    let (whole, full) = (kind > 0, FULL / (1u32 << kind.saturating_sub(1).min(23)) as f32);
    let n = u64::from_le_bytes(b.get(2..10)?.try_into().ok()?) as usize;
    let b = &b[10..];
    if !(1..=2).contains(&sides) || n > LONGEST || n > b.len().checked_mul(8)? {
        return None;
    }
    if !whole {
        let x: Vec<f32> = b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        return (x.len() == n * sides && x.iter().all(|x| x.is_finite())).then(|| x.chunks(sides).map(|f| [f[0], f[sides - 1]]).collect());
    }
    let (mut acc, mut held, mut at) = (0u64, 0u32, 0);
    let mut get = |n: u32| {
        while held < n {
            acc |= (*b.get(at)? as u64) << held;
            at += 1;
            held += 8;
        }
        let v = acc & ((1 << n) - 1);
        acc >>= n;
        held -= n;
        Some(v)
    };
    let mut out = vec![[0f32; 2]; n];
    let mut past = [[0i64; 2]; 2];
    for part in out.chunks_mut(PART) {
        for side in 0..sides {
            let k = get(5)? as u32;
            for f in part.iter_mut() {
                let mut high = 0;
                while high < 24 && get(1)? == 1 {
                    high += 1;
                }
                let v = if high < 24 { high << k | get(k)? } else { get(30)? };
                let d = (v >> 1) as i64 ^ -((v & 1) as i64);
                let v = (d + 2 * past[side][0] - past[side][1]).clamp(-(1 << 40), 1 << 40);
                past[side] = [v, past[side][0]];
                f[side] = v as f32 / full;
            }
        }
        if sides == 1 {
            part.iter_mut().for_each(|f| f[1] = f[0]);
        }
    }
    Some(out)
}

#[test]
fn audio_arrives_exactly() {
    let wave = |i: usize| (i as f32 * 0.05).sin() * 0.4 + (i as f32 * 0.31).sin() * 0.05;
    let whole = |x: f32| (x * 32768.).round() / 32768.;
    let voice: Vec<_> = (0..50000).map(|i| [whole(wave(i)); 2]).collect();
    let wide: Vec<_> = (0..9000).map(|i| [(wave(i) * FULL).round() / FULL, if i % 50 == 0 { -1. } else { 1. }]).collect();
    let fine: Vec<_> = (0..5000).map(|i| [wave(i), -wave(i)]).collect();
    for a in [voice.clone(), wide, fine, vec![[-0., 0.]; 3], vec![[0.; 2]; 4097], vec![]] {
        assert!(unfold(&squeeze(&a)).unwrap() == a);
    }
    assert!(squeeze(&voice).len() < voice.len() * 2);
    for cut in [0, 5, 11, 900] {
        assert!(unfold(&squeeze(&voice)[..cut]).is_none());
    }
}

#[cfg(test)]
pub static SENT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(test)]
pub static LOSE: Mutex<Option<Hash>> = Mutex::new(None);
// Computers on one desk, for tests: the first is the host.
#[cfg(test)]
pub fn desk(n: usize) -> Vec<Net> {
    let ends: Vec<_> = (0..n).map(|_| (unbounded_channel::<Out>(), std::sync::mpsc::channel::<In>())).collect();
    let inboxes: Vec<_> = ends.iter().map(|e| e.1 .0.clone()).collect();
    for k in 1..n {
        inboxes[0].send(In::Came(k as u32, [k as u8; 32])).unwrap();
        inboxes[k].send(In::Online).unwrap();
        inboxes[k].send(In::Came(0, [0; 32])).unwrap();
    }
    ends.into_iter()
        .enumerate()
        .map(|(me, ((out, mut orders), (_, inbox)))| {
            let to = inboxes.clone();
            std::thread::spawn(move || {
                let mut trusted = vec![];
                let got = |k: usize, m: &[u8]| drop(to.get(k).map(|t| t.send(In::Got(me as u32, bincode::deserialize(m).unwrap()))));
                while let Some(o) = orders.blocking_recv() {
                    match o {
                        Out::Send(Some(k), m) => got(k as usize, &m),
                        Out::Send(None, m) => trusted.iter().for_each(|k| got(*k, &m)),
                        Out::Look(_) => {}
                        Out::File(k, h, path) => {
                            let load = super::files::load(h, &path).unwrap();
                            let _ = to[k as usize].send(In::File(h, super::files::store(h, &load).unwrap()));
                        }
                        Out::Trust(k) => trusted.push(k as usize),
                        Out::Audio(k, h, a) => {
                            let load = store::load(h, &a, true);
                            SENT.fetch_add(load.len(), std::sync::atomic::Ordering::Relaxed);
                            // The first one is lost on the way.
                            let m = match LOSE.lock().unwrap().take_if(|x| *x == h).is_some() {
                                true => In::Lost(h),
                                false => In::Audio(h, store::open(h, &load).unwrap().0),
                            };
                            let _ = to[k as usize].send(m);
                        }
                        Out::Drop(k) => trusted.retain(|x| *x != k as usize),
                    }
                }
            });
            Net { out, inbox }
        })
        .collect()
}
// Two computers on the real line.
#[test]
#[ignore = "Network"]
fn sounds_cross_the_real_line() {
    let wait = |n: &Net, mut f: Box<dyn FnMut(In) -> bool>| {
        let t = std::time::Instant::now();
        loop {
            assert!(t.elapsed().as_secs() < 40);
            let Ok(m) = n.inbox.recv_timeout(Duration::from_secs(20)) else { panic!("silence") };
            if f(m) {
                break;
            }
        }
    };
    let (a, b) = (SecretKey::from_bytes(&[7; 32]), [9; 32]);
    let host = Net::open(a.to_bytes(), None, || {});
    wait(&host, Box::new(|m| matches!(m, In::Online)));
    let guest = Net::open(b, Some(*a.public().as_bytes()), || {});
    wait(&guest, Box::new(|m| matches!(m, In::Came(..))));
    // The first words open the line.
    guest.send(0, &Msg::Name("Ana".into()));
    wait(&host, Box::new(|m| matches!(m, In::Came(..))));
    host.trust(1);
    std::thread::sleep(Duration::from_millis(500));
    let wave: Vec<[f32; 2]> = (0..700000).map(|i| [(i as f32 * 0.013).sin() * 0.77, (i as f32 * 0.017).sin() * 0.31]).collect();
    let (h, clock) = (super::doc::audio_sum(&wave), std::time::Instant::now());
    guest.audio(0, h, Arc::new(wave.clone().into()));
    let parts = Arc::new(Mutex::new(0));
    let p = parts.clone();
    wait(&host, Box::new(move |m| match m {
        In::Part(x, got, n) => {
            // An older friend does not say how much it is.
            let old = std::env::var_os("RUSTLE_OLD_LINE").is_some();
            assert!(x == h && if old { n == 0 } else { got <= n && n > 5_000_000 });
            *p.lock().unwrap() += 1;
            false
        }
        In::Audio(x, got) => x == h && *got == wave,
        _ => false,
    }));
    assert!(*parts.lock().unwrap() > 5);
    println!("5.6 MB in {:?}", clock.elapsed());
    if std::env::var_os("RUSTLE_OLD_LINE").is_some() {
        return;
    }
    // A sample of an instrument goes as its file.
    use sha2::Digest;
    let data: Vec<u8> = (0..3_000_000u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
    let file = std::env::temp_dir().join(format!("rustle-line-{}.wav", std::process::id()));
    std::fs::write(&file, &data).unwrap();
    let h: Hash = sha2::Sha256::digest(&data).into();
    host.file(1, h, file.clone());
    wait(&guest, Box::new(move |m| matches!(m, In::File(x, to) if x == h && std::fs::read(&to).unwrap() == data)));
    std::fs::remove_file(file).unwrap();
    println!("sample arrived");
}
