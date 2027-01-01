// Lets an AI work in Rustle through the Model Context Protocol. `Rustle.exe --mcp` is the
// server that the AI app starts: it speaks JSON-RPC over its standard input and output and
// passes every tool on to the Rustle that is open, or opens it first.
//
// The open Rustle listens on this computer only, and only to those who know the random word
// that it keeps in the folder of the user. Without it, any web page could reach the port.
use super::*;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::os::windows::process::CommandExt;
use std::sync::atomic::AtomicU8;
use std::sync::{Arc, Mutex};
mod app;
pub mod connect;
mod read;
mod sound;
mod tools;
mod write;

const OLDEST: &str = "2024-11-05";
const PROTOCOLS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", OLDEST];
const LONGEST: u64 = 16 << 20;
const HINTS: &str = "Rustle is a music studio (DAW) on this computer, and these tools work in the song that is open, where the user sees and hears every change.
Places and lengths are in sixteenth notes: 16 is one bar, 4 is one beat, 0 is the start of the song. Tracks, patterns, clips and effects count from 1, and tracks also answer to their name. 'master' is the master channel. Volumes are in dB. Keys are MIDI numbers or names (60 = C4).
A track has an instrument and patterns with notes. Patterns are only heard where clips place them in the song, and a clip does not repeat its pattern by itself.
A good order: get_song, set_song for the tempo, find_sounds, add_track, write_notes with play_at, measure, then effects or auto_mix. You cannot hear, so call measure to check levels and tone. What has no tool of its own is reached with look, which shows the window, and use_app, which clicks and types in it: together they cover everything Rustle can do. Every change is one undo step. Use do_all to send many small steps at once.";

fn folder() -> PathBuf {
    home().join("ai")
}

// ---- The side of Rustle ----

const WAITING: u8 = 0;
const TAKEN: u8 = 1;
const GONE: u8 = 2;
struct Ask {
    tool: String,
    args: Value,
    state: Arc<AtomicU8>,
    reply: Sender<Result<Value>>,
}
pub type Later = Box<dyn FnMut(&mut Studio) -> Option<Result<Value>>>;
// A tool is done at once, or looks in every frame whether its work has ended.
pub enum Step {
    Done(Value),
    Later(Later),
}
#[derive(Default)]
pub struct Desk {
    asks: Option<Receiver<Ask>>,
    on: Arc<std::sync::atomic::AtomicBool>,
    file: Option<PathBuf>,
    work: Option<(Later, Sender<Result<Value>>)>,
    // What was found online, so that a tool can name it by its number.
    found: Vec<crate::online::Item>,
    pub hands: app::Hands,
    pub last: Option<Instant>,
    // A friend in the song gave the tracks other numbers since the AI last saw them.
    pub moved: std::cell::Cell<bool>,
    // Tracks in which a friend did the same to clips or patterns.
    pub stale: std::cell::RefCell<std::collections::HashSet<u64>>,
    // The track that a longer piece of work is about.
    pub held: Option<usize>,
}
impl Drop for Desk {
    fn drop(&mut self) {
        self.close();
    }
}
impl Desk {
    fn close(&mut self) {
        self.on.store(false, Relaxed);
        self.asks = None;
        if let Some(file) = self.file.take() {
            let _ = fs::remove_file(file);
        }
    }
    fn open(&mut self, ctx: &egui::Context) -> std::io::Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let word = word();
        let (tx, rx) = channel();
        fs::create_dir_all(folder())?;
        let file = folder().join(format!("{}.json", std::process::id()));
        let note = json!({"port": listener.local_addr()?.port(), "word": word});
        fs::write(&file, note.to_string())?;
        (self.asks, self.file) = (Some(rx), Some(file));
        self.on = Arc::new(true.into());
        let (on, ctx) = (self.on.clone(), ctx.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if !on.load(Relaxed) {
                    return;
                }
                let Ok(stream) = stream else { continue };
                let (word, on, tx, ctx) = (word.clone(), on.clone(), tx.clone(), ctx.clone());
                std::thread::spawn(move || serve(stream, &word, &on, &tx, &ctx));
            }
        });
        Ok(())
    }
}
fn word() -> String {
    #[link(name = "advapi32")]
    extern "system" {
        #[link_name = "SystemFunction036"]
        fn random(data: *mut u8, n: u32) -> u8;
    }
    let mut b = [0u8; 24];
    assert!(unsafe { random(b.as_mut_ptr(), 24) } != 0, "No random numbers");
    b.iter().map(|v| format!("{v:02x}")).collect()
}
// One line, with an end to how long it may be.
fn line(from: &mut impl BufRead) -> Option<String> {
    let mut text = vec![];
    let n = std::io::Read::take(from, LONGEST).read_until(b'\n', &mut text).ok()?;
    (n > 0 && text.ends_with(b"\n")).then(|| String::from_utf8(text).ok()).flatten()
}
fn serve(
    stream: TcpStream,
    word: &str,
    on: &std::sync::atomic::AtomicBool,
    tx: &Sender<Ask>,
    ctx: &egui::Context,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let Ok(mut out) = stream.try_clone() else { return };
    let mut lines = BufReader::new(stream);
    if line(&mut lines).is_none_or(|l| l.trim() != word) {
        return;
    }
    let _ = out.set_read_timeout(None);
    while let Some(text) = line(&mut lines) {
        if !on.load(Relaxed) {
            return;
        }
        let Ok(mut v) = serde_json::from_str::<Value>(&text) else { return };
        let tool = v["tool"].as_str().unwrap_or_default().to_owned();
        let answer = if tool == "ping" {
            Ok(Value::Null)
        } else {
            hand_over(tool, v["args"].take(), tx, ctx)
        };
        let answer = match answer {
            Ok(v) => json!({"ok": v}),
            Err(e) => json!({"error": e}),
        };
        if out.write_all(format!("{answer}\n").as_bytes()).is_err() {
            return;
        }
    }
}
fn hand_over(tool: String, args: Value, tx: &Sender<Ask>, ctx: &egui::Context) -> Result<Value> {
    let (reply, rx) = channel();
    let state = Arc::new(AtomicU8::new(WAITING));
    let closed = || "Rustle is closing.".to_string();
    tx.send(Ask { tool, args, state: state.clone(), reply }).map_err(|_| closed())?;
    let start = Instant::now();
    loop {
        ctx.request_repaint();
        match rx.recv_timeout(Duration::from_millis(400)) {
            Ok(r) => return r,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Err(closed()),
            _ => {}
        }
        if start.elapsed().as_secs() > 40
            && state.compare_exchange(WAITING, GONE, Relaxed, Relaxed).is_ok()
        {
            return Err("Rustle did not answer. A window there is probably waiting for the user.".into());
        }
    }
}
impl Studio {
    // Runs in every frame. One tool at a time, and never in the middle of a drag.
    pub fn ai_tick(&mut self, ctx: &egui::Context) {
        if cfg!(test) {
            return;
        }
        self.ai.hands.watch(ctx);
        if self.prefs.no_ai {
            if self.ai.asks.is_some() {
                self.ai.close();
            }
            return;
        }
        if self.ai.asks.is_none() && self.ai.file.is_none() {
            if let Err(e) = self.ai.open(ctx) {
                self.status = format!("AI apps cannot connect: {e}");
                // Not again in every frame.
                self.ai.file = Some(PathBuf::new());
            }
        }
        if self.opening.is_some() || self.changed || self.history || ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        if let Some((mut work, reply)) = self.ai.work.take() {
            ctx.request_repaint_after(Duration::from_millis(30));
            match work(self) {
                Some(r) => {
                    let _ = reply.send(r);
                }
                None => self.ai.work = Some((work, reply)),
            }
            return;
        }
        let Some(ask) = self.ai.asks.as_ref().and_then(|rx| rx.try_recv().ok()) else {
            return;
        };
        if ask.state.compare_exchange(WAITING, TAKEN, Relaxed, Relaxed).is_err() {
            return;
        }
        ctx.request_repaint();
        self.ai.last = Some(Instant::now());
        match self.ai_call(&ask.tool, &ask.args) {
            Ok(Step::Later(work)) => self.ai.work = Some((work, ask.reply)),
            Ok(Step::Done(v)) => {
                let _ = ask.reply.send(Ok(v));
            }
            Err(e) => {
                let _ = ask.reply.send(Err(e));
            }
        }
    }
    // A tool that fails half way leaves the song as it was.
    pub fn ai_call(&mut self, tool: &str, args: &Value) -> Result<Step> {
        let info = tools::find(tool).ok_or_else(|| format!("There is no tool named {tool}."))?;
        if info.edits && self.recording() {
            return Err("The user is recording right now. Try again when it has ended.".into());
        }
        let before = info.edits.then(|| (self.p.clone(), self.changed));
        let result = (info.run)(self, tools::Args(args)).and_then(|s| {
            if info.edits {
                self.p.validate().map_err(|e| format!("{e}. Nothing was changed."))?;
            }
            Ok(s)
        });
        match (&result, before) {
            (Ok(_), _) if info.edits => {
                self.status = format!("AI  ·  {}", info.title);
                self.landing = false;
            }
            (Err(_), Some((p, changed))) => {
                (self.p, self.changed) = (p, changed);
                // What is selected may be something that is not there any more.
                let t = self.p.tracks.get(self.sel);
                if t.is_none_or(|t| self.pat >= t.patterns.len() || self.clip.is_some_and(|j| j >= t.clips.len())) {
                    self.select(if t.is_some() { self.sel } else { 0 });
                }
            }
            _ => {}
        }
        result
    }
}

// ---- The side of the AI app ----

struct Link {
    out: TcpStream,
    lines: BufReader<TcpStream>,
}
impl Link {
    fn ask(&mut self, tool: &str, args: &Value) -> Option<Result<Value>> {
        let text = json!({"tool": tool, "args": args});
        self.out.write_all(format!("{text}\n").as_bytes()).ok()?;
        let mut v: Value = serde_json::from_str(&line(&mut self.lines)?).ok()?;
        Some(match v["error"].as_str() {
            Some(e) => Err(e.to_owned()),
            None => Ok(v["ok"].take()),
        })
    }
    // The Rustle that was opened last answers.
    fn find() -> Option<Self> {
        let mut files: Vec<_> = fs::read_dir(folder()).ok()?.flatten().collect();
        files.sort_by_key(|f| std::cmp::Reverse(f.metadata().and_then(|m| m.modified()).ok()));
        files.iter().find_map(|f| {
            let v: Value = serde_json::from_slice(&fs::read(f.path()).ok()?).ok()?;
            let at = std::net::SocketAddr::from(([127, 0, 0, 1], v["port"].as_u64()? as u16));
            let Ok(out) = TcpStream::connect_timeout(&at, Duration::from_secs(2)) else {
                // Left behind by one that did not close properly.
                let _ = fs::remove_file(f.path());
                return None;
            };
            let _ = out.set_nodelay(true);
            let mut link = Self { lines: BufReader::new(out.try_clone().ok()?), out };
            link.out.write_all(format!("{}\n", v["word"].as_str()?).as_bytes()).ok()?;
            link.ask("ping", &Value::Null)?.ok()?;
            Some(link)
        })
    }
    fn open() -> Result<Self> {
        let off = fs::read(home().join("prefs.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Prefs>(&b).ok())
            .is_some_and(|p| p.no_ai);
        if off {
            return Err("AI control is switched off in Rustle. The user can turn it on in Settings > AI.".into());
        }
        if let Some(link) = Self::find() {
            return Ok(link);
        }
        let exe = std::env::current_exe().map_err(crate::project::err)?;
        let null = std::process::Stdio::null;
        // On its own, so that it stays open when the AI app closes.
        std::process::Command::new(&exe)
            .current_dir(exe.parent().unwrap_or(std::path::Path::new(".")))
            .creation_flags(0x208)
            .stdin(null())
            .stdout(null())
            .stderr(null())
            .spawn()
            .map_err(|e| format!("Rustle could not be opened: {e}"))?;
        let start = Instant::now();
        while start.elapsed().as_secs() < 60 {
            std::thread::sleep(Duration::from_millis(250));
            if let Some(link) = Self::find() {
                return Ok(link);
            }
        }
        Err("Rustle did not open in time. Ask the user to open it, then try again.".into())
    }
}
fn relay(link: &Mutex<Option<Link>>, tool: &str, args: &Value) -> Result<Value> {
    let mut link = link.lock().map_err(crate::project::err)?;
    if link.as_mut().is_some_and(|l| l.ask("ping", &Value::Null).is_none()) {
        *link = None;
    }
    if link.is_none() {
        *link = Some(Link::open()?);
    }
    link.as_mut().unwrap().ask(tool, args).unwrap_or_else(|| {
        *link = None;
        Err("Rustle was closed in the meantime.".into())
    })
}
// What the AI app gets for one line. None for a notification, which has no answer.
fn respond(text: &str, call: &dyn Fn(&str, &Value) -> Result<Value>) -> Option<Value> {
    let fail = |id: &Value, code: i32, why: &str| {
        Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": why}}))
    };
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return fail(&Value::Null, -32700, "Not JSON");
    };
    let id = v.get("id")?;
    let Some(method) = v["method"].as_str() else {
        // The answer to something that was never asked.
        return v.get("result").or(v.get("error")).is_none().then(|| fail(id, -32600, "No method")).flatten();
    };
    let p = &v["params"];
    let result = match method {
        "initialize" => {
            let asked = p["protocolVersion"].as_str().unwrap_or(OLDEST);
            let version = PROTOCOLS.into_iter().find(|v| *v == asked).unwrap_or(PROTOCOLS[0]);
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "rustle", "title": "Rustle", "version": update::VERSION},
                "instructions": HINTS,
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools::list()}),
        "tools/call" => {
            let Some(name) = p["name"].as_str().filter(|n| tools::find(n).is_some()) else {
                return fail(id, -32602, "Unknown tool");
            };
            let empty = json!({});
            let (text, bad) = match call(name, p.get("arguments").filter(|a| a.is_object()).unwrap_or(&empty)) {
                Ok(v) if v["picture"].is_string() => {
                    return Some(json!({"jsonrpc": "2.0", "id": id, "result": {"content": [
                        {"type": "image", "data": v["picture"], "mimeType": "image/png"},
                        {"type": "text", "text": v["text"].to_string()},
                    ], "isError": false}}));
                }
                Ok(v) => (v.to_string(), false),
                Err(e) => (e, true),
            };
            json!({"content": [{"type": "text", "text": text}], "isError": bad})
        }
        _ => return fail(id, -32601, "Unknown method"),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}
pub fn run() {
    let link = Arc::new(Mutex::new(None));
    let mut jobs = vec![];
    let mut input = std::io::stdin().lock();
    while let Some(text) = line(&mut input) {
        if text.trim().is_empty() {
            continue;
        }
        let link = link.clone();
        // A long export does not keep the app from asking other things.
        jobs.push(std::thread::spawn(move || {
            if let Some(v) = respond(&text, &|tool, args| relay(&link, tool, args)) {
                let mut out = std::io::stdout().lock();
                let _ = out.write_all(format!("{v}\n").as_bytes()).and_then(|_| out.flush());
            }
        }));
        jobs.retain(|j| !j.is_finished());
    }
    for j in jobs {
        let _ = j.join();
    }
}
// What an AI app needs to know to start the server.
pub fn recipe() -> String {
    let exe = std::env::current_exe().unwrap_or_default();
    let v = json!({"mcpServers": {"rustle": {"command": exe, "args": ["--mcp"]}}});
    serde_json::to_string_pretty(&v).unwrap_or_default()
}
pub fn command() -> String {
    let exe = std::env::current_exe().unwrap_or_default();
    format!("claude mcp add --scope user rustle -- \"{}\" --mcp", exe.display())
}
#[cfg(test)]
mod tests;
