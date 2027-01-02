#![windows_subsystem = "windows"]
mod arrange;
mod ask;
mod badge;
mod question;
mod setup;
mod bounce;
mod backdrop;
mod auto;
mod rack;
mod rate;
mod roll;
mod automation;
mod binds;
mod clips;
mod lang;
mod launch;
mod looks;
mod catalog;
mod console;
mod crab;
mod delay;
mod demo;
mod dialogs;
mod driver;
mod dsp;
mod editors;
mod engine;
mod flp;
mod host;
mod ideas;
mod inserts;
mod keys;
mod legacy;
mod library;
mod mcp;
mod midi;
mod online;
mod knife;
mod moves;
mod native;
mod notes;
mod export;
mod panels;
mod navigation;
mod pitch;
mod pool;
mod preset;
mod project;
mod shelves;
mod render;
mod splash;
mod co;
mod guard;
mod sung;
mod wave;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod shake;
mod ui;
mod update;
mod video;
mod workspace;
use eframe::egui::{self, ViewportBuilder};
use engine::*;
use project::*;
use ask::FileDialog;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{atomic::Ordering::Relaxed, mpsc::*},
    time::{Duration, Instant},
};
use update::home;
#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
struct Prefs {
    ffmpeg: PathBuf,
    compensation: f32,
    // What was measured, for each pair of output and microphone.
    delays: Vec<(String, f32)>,
    // How far the buffer had to grow, for each driver and output.
    steps: Vec<(String, usize)>,
    // My recording channels in the songs of friends, by the numbers of their tracks.
    armed: Vec<u64>,
    light: bool,
    theme: usize,
    scale: f32,
    floating: [bool; 4],
    reverse: bool,
    // The Piano Roll does not show what the other channels play.
    lonely: bool,
    above: bool,
    input: String,
    output: String,
    driver: usize,
    buf: u32,
    monitor: bool,
    stereo: bool,
    wet: bool,
    print: bool,
    folder: PathBuf,
    manual: bool,
    roots: Vec<PathBuf>,
    // Presets that the user saved in the built-in effects.
    sounds: Vec<panels::Saved>,
    recent: Vec<PathBuf>,
    faces: Vec<launch::Face>,
    desk: launch::Desk,
    accent: usize,
    // Main color of their own choice.
    tint: [u8; 3],
    // What the record button takes: 0 microphone, 1 MIDI notes, 2 both.
    rec_mode: usize,
    click: bool,
    // Recordings go inside the selected track instead of on one of their own.
    nested: bool,
    octave: i32,
    touch: usize,
    fix_timing: usize,
    quiet_plugins: bool,
    skip_updates: bool,
    // Language of the interface. Empty stands for English.
    language: String,
    // AI apps cannot connect.
    no_ai: bool,
    // The name that friends see in co-op, and whether co-op is off.
    nick: String,
    no_coop: bool,
    // 0 full animations, 1 quick, 2 none.
    motion: usize,
    // Shortcuts that differ from the original ones.
    keys: binds::Binds,
    skin: backdrop::Skin,
    looks: Vec<backdrop::Look>,
}
impl Prefs {
    // Silent playback lasts for one session. Remembered, it looks like broken sound.
    fn wake(&mut self) {
        if self.driver == 4 {
            self.driver = 0;
            self.buf = 0;
            self.output.clear();
            self.input.clear();
        }
    }
}
// The only folder that plug-ins are started from.
pub const PLUGINS: &str = r"C:\Program Files\Common Files\VST3";
// Starts the plug-ins of a file that was just read. Returns the names of those that failed.
fn revive(p: &mut Project, hz: u32, note: &dyn Fn(String)) -> Vec<String> {
    let mut failed = vec![];
    let total = p
        .tracks
        .iter()
        .chain(std::iter::once(&p.bus))
        .flat_map(|t| t.instrument.iter().chain(&t.inserts))
        .filter(|s| !s.path.as_os_str().is_empty())
        .count();
    let mut current = 0;
    for (instrument, slot) in p
        .tracks
        .iter_mut()
        .chain(std::iter::once(&mut p.bus))
        .flat_map(|t| {
            t.instrument
                .iter_mut()
                .map(|s| (true, s))
                .chain(t.inserts.iter_mut().map(|s| (false, s)))
        })
    {
        if slot.path.as_os_str().is_empty() {
            continue;
        }
        if let Some(kind) = slot.native() {
            slot.scope = kind.insert().scope;
            continue;
        }
        current += 1;
        note(format!("{current}/{total}   ·   {}", slot.name));
        let Some(path) = catalog::here(&slot.path, true) else {
            failed.push(slot.name.clone());
            continue;
        };
        // Some plug-ins fail the first time after they were installed, while they set up.
        let load = || host::Insert::load_role(&path, hz, &slot.data, instrument);
        match load().or_else(|_| load()) {
            Ok(mut loaded) => {
                loaded.enabled = slot.enabled;
                loaded.wet = slot.wet;
                loaded.curves = std::mem::take(&mut slot.curves);
                *slot = loaded;
            }
            Err(_) => failed.push(slot.name.clone()),
        }
    }
    failed
}
struct Studio {
    // The command whose new shortcut is about to be typed.
    rebind: Option<&'static str>,
    pitch_editor: Option<pitch::Pitch>,
    video: Option<video::Screen>,
    preparing: Option<(PathBuf, Receiver<project::Result<PathBuf>>)>,
    demo: bool,
    notes: notes::Book,
    notepad: bool,
    last_sync: Instant,
    opening: Option<(
        Receiver<Result<(Project, PathBuf, Vec<String>)>>,
        Receiver<String>,
        String,
    )>,

    recording_lane: usize,
    // The recording channel used last, by the name it has in a shared song.
    rec_home: u64,
    opening_name: String,
    arrive: Option<launch::Arrive>,
    record_peaks: Vec<[f32; 2]>,
    zone: Option<(f32, f32)>,
    bounce: Option<bounce::Bounce>,
    #[cfg(feature = "png")]
    hold: Option<knife::Mark>,
    saving: Option<Receiver<Result<()>>>,
    drag_panel: Option<usize>,
    midi: keys::Inputs,
    browser: library::Browser,
    config_tab: usize,
    audio_draft: (usize, String, String, u32),
    audio_error: Option<String>,
    auto_size: dialogs::AutoSize,
    pulse: dialogs::Pulse,
    delay: Option<delay::Test>,
    delay_said: String,
    notice: Option<String>,
    question: Option<question::Question>,
    outcome: Option<Result<String>>,
    export_path: PathBuf,
    landing: bool,
    p: Project,
    path: Option<PathBuf>,
    prev: Project,
    undo: Vec<Project>,
    redo: Vec<Project>,
    changed: bool,
    dirty: bool,
    sync: bool,
    history: bool,
    prefs: Prefs,
    a: Option<Audio>,
    sel: usize,
    pat: usize,
    clip: Option<usize>,
    note: Option<usize>,
    tab: usize,
    tool: usize,
    pattern_mode: bool,
    expanded: bool,
    settings: bool,
    plugins: bool,
    export: bool,
    library: bool,
    inspect: bool,
    status: String,
    query: String,
    files: Vec<PathBuf>,
    inputs: Vec<String>,
    outputs: Vec<String>,
    bits: u16,
    format: usize,
    quality: usize,
    hz: u32,
    mono: bool,
    norm: bool,
    tail: bool,
    stems: bool,
    // Exports leave out the effects of the mixer and of the master.
    dry: [bool; 2],
    // The notes were taken out to a window of Windows itself.
    notes_out: bool,
    zoom: f32,
    grid: f32,
    key: i32,
    cell: f32,
    vel: f32,
    head: f32,
    meter: f32,
    peaks: Vec<f32>,
    lastsave: Instant,
    // Plug-ins that were open tell their settings.
    asking: Option<project::Asked>,
    // When the window was drawn last.
    drawn: Instant,
    // Where the playhead was shown last, in seconds of the song.
    shown: (f64, Instant),
    // The last automatic save went wrong.
    save_failed: bool,
    // Changed since the last copy of a song that has no file.
    unkept: bool,
    check: Instant,
    up: Option<Receiver<Result<Option<update::Ready>>>>,
    ready: Option<update::Ready>,
    upmsg: String,
    uperr: Option<String>,
    updates: bool,
    job: Option<Receiver<Result<String>>>,
    exit: bool,
    nav: navigation::Navigation,
    fx: inserts::Rack,
    ideas: ideas::Panel,
    auto: auto::Auto,
    ai: mcp::Desk,
    co: co::Desk,
}
// The sound comes in blocks of about 20 ms, which do not fit to the pictures of a screen: the
// playhead would stand still in one and jump in the next. It runs by the clock, and is drawn
// gently to where the sound is. After a jump in the song it is there at once.
fn glide(last: f64, passed: f64, real: f64) -> f64 {
    let guess = last + passed;
    let off = real - guess;
    if off.abs() > 0.09 { real } else { (guess + off * (passed * 5.).min(1.)).max(last) }
}
#[test]
fn the_playhead_moves_evenly() {
    // Blocks of 20 ms and pictures of 16.7 ms.
    let real = |t: f64| (t / 0.02).floor() * 0.02;
    let dt = 1. / 60.;
    let (mut at, mut steps) = (0., vec![]);
    for k in 1..600 {
        let t = k as f64 * dt;
        let new = glide(at, dt, real(t));
        assert!((new - t).abs() < 0.025, "{new} at {t}");
        steps.push(new - at);
        at = new;
    }
    let (least, most) = steps[120..].iter().fold((1f64, 0f64), |m, s| (m.0.min(*s), m.1.max(*s)));
    assert!(least > dt * 0.85 && most < dt * 1.15, "{least} {most}");
    // To another place, and back in a loop.
    assert_eq!(glide(at, dt, 60.), 60.);
    assert_eq!(glide(60., dt, 2.), 2.);
}
fn open_dialog() -> FileDialog {
    FileDialog::new().add_filter("Rustle and FL Studio projects", &["rustle", "flp"])
}
fn dialog() -> FileDialog {
    FileDialog::new().add_filter("Rustle", &["rustle"])
}
impl Studio {
    fn new(path: Option<PathBuf>) -> Self {
        let mut prefs: Prefs = fs::read(home().join("prefs.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        prefs.wake();
        if cfg!(test) || cfg!(feature = "png") {
            prefs.driver = 4;
            prefs.input.clear();
            prefs.output.clear();
        }
        if prefs.scale == 0. || prefs.scale == 0.75 {
            prefs.scale = 0.9;
        }
        let mut status = "Ready".to_string();
        let initial = path;
        let path: Option<PathBuf> = None;
        let p = Project::blank();
        prefs.driver = prefs.driver.min(driver::NAMES.len() - 1);
        let a = Audio::configured(&p, prefs.driver, &prefs.output, &prefs.input, dialogs::AutoSize::recall(&prefs).of(prefs.driver, prefs.buf))
            .or_else(|e| {
                status = format!(
                    "{} unavailable ({e}). Using WASAPI.",
                    driver::NAMES[prefs.driver]
                );
                prefs.driver = 0;
                prefs.output.clear();
                prefs.input.clear();
                prefs.buf = 0;
                Audio::open(&p, "", 0)
            })
            .map_err(|e| status = e)
            .ok();
        let backend = prefs.driver;
        let mut s = Self {
            pitch_editor: None,
            rebind: None,
            video: None,
            preparing: None,
            demo: false,
            notes: Default::default(),
            notepad: false,
            last_sync: Instant::now(),
            opening: None,
            recording_lane: 0,
            rec_home: 0,
            opening_name: String::new(),
            arrive: None,
            record_peaks: vec![],
            zone: None,
            bounce: None,
            #[cfg(feature = "png")]
            hold: None,
            landing: path.is_none() && !cfg!(any(test, feature = "png")),
            saving: None,
            drag_panel: None,
            midi: keys::Inputs::default(),
            browser: Default::default(),
            config_tab: 0,
            audio_error: None,
            auto_size: dialogs::AutoSize::recall(&prefs),
            pulse: Default::default(),
            delay: None,
            delay_said: String::new(),
            audio_draft: (
                prefs.driver,
                prefs.output.clone(),
                prefs.input.clone(),
                prefs.buf,
            ),
            notice: None,
            question: None,
            outcome: None,
            export_path: PathBuf::new(),
            prev: p.clone(),
            p,
            path,
            prefs,
            a,
            undo: vec![],
            redo: vec![],
            changed: false,
            dirty: false,
            sync: false,
            history: false,
            sel: 0,
            pat: 0,
            clip: None,
            note: None,
            tab: 2,
            tool: 0,
            pattern_mode: false,
            expanded: false,
            settings: false,
            plugins: false,
            export: false,
            library: true,
            inspect: false,
            status,
            query: String::new(),
            files: vec![],
            inputs: driver::devices(backend, true).unwrap_or_default(),
            outputs: driver::devices(backend, false).unwrap_or_default(),
            bits: 24,
            format: 0,
            quality: 2,
            hz: 48000,
            mono: false,
            norm: false,
            tail: true,
            stems: false,
            dry: [false; 2],
            notes_out: false,
            zoom: 1.,
            grid: 1.,
            key: 60,
            cell: 19.,
            vel: 0.85,
            head: 0.,
            meter: 0.,
            peaks: vec![],
            lastsave: Instant::now(),
            drawn: Instant::now(),
            shown: (0., Instant::now()),
            asking: None,
            save_failed: false,
            unkept: false,
            check: Instant::now(),
            up: None,
            ready: None,
            upmsg: String::new(),
            uperr: None,
            updates: false,
            job: None,
            exit: false,
            nav: Default::default(),
            fx: Default::default(),
            ideas: Default::default(),
            ai: Default::default(),
            co: Default::default(),
            auto: Default::default(),

        };
        if let Some(x) = initial {
            s.open_async(x);
        }
        s.remember();
        s.refresh();
        if !cfg!(test) {
            if !s.prefs.skip_updates {
                s.check_update();
            }
            if !home().join("inventory").exists() || !home().join("instruments").exists() {
                catalog::launch();
            }
        }
        s
    }
    fn check_update(&mut self) {
        if self.up.is_some() {
            return;
        }
        self.uperr = None;
        if update::VERSION.contains('-') {
            self.upmsg = "Preview builds are installed manually.".into();
            self.check = Instant::now();
            return;
        }
        let (tx, rx) = channel();
        self.up = Some(rx);
        self.check = Instant::now();
        self.upmsg = "Checking GitHub…".into();
        std::thread::spawn(move || {
            let _ = tx.send(update::check());
        });
    }
    fn refresh(&mut self) {
        self.files = fs::read_dir(&self.prefs.folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|x| x.path())
            .filter(|p| {
                p.is_dir()
                    || matches!(
                        p.extension()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_lowercase()
                            .as_str(),
                        "wav" | "flac"
                            | "mp3"
                            | "ogg"
                            | "mid"
                            | "midi"
                            | "rustle"
                            | "flp"
                            | "rst"
                    )
            })
            .collect();
        self.files
            .sort_by_cached_key(|p| (!p.is_dir(), p.to_string_lossy().to_lowercase()))
    }
    fn select(&mut self, i: usize) {
        self.nav.track_focus = false;
        self.nav.selected.clear();
        self.nav.note_ids.clear();
        self.nav.note_box = None;
        self.nav.moving = None;
        self.nav.marquee = None;

        self.fx.master = false;
        if self.pattern_mode {
            self.sync = true;
        }
        self.sel = i;
        self.clip = None;
        self.pat = 0;
        self.note = None;
        self.key = self.p.tracks.get(i).map_or(60, |t| t.key() as i32);
        if self.p.tracks.is_empty() {
            self.fx.master = true;
            self.pattern_mode = false;
        }
    }
    fn push(&mut self, t: Track) {
        self.p.bars = self
            .p
            .bars
            .max((t.clips.iter().map(|c| c.at + c.len).fold(0., f32::max) / 16.).ceil() as usize)
            .min(4096);
        self.p.tracks.push(t);
        self.select(self.p.tracks.len().saturating_sub(1));
        self.changed = true
    }
    fn playing(&self) -> bool {
        self.a.as_ref().is_some_and(|a| a.state.run.load(Relaxed))
    }
    fn recording(&self) -> bool {
        self.midi.live || self.taping()
    }
    // Audio is being recorded, as opposed to only notes.
    fn taping(&self) -> bool {
        self.a.as_ref().is_some_and(|a| a.rec.is_some())
    }
    fn pause_for_edit(&self) {
        if !self.recording() && self.playing() {
            if let Some(a) = &self.a {
                a.state.run.store(false, Relaxed);
            }
            self.tell_plugins(false);
        }
    }
    // Move the playhead by hand. A playing song goes silent and carries on from the new
    // place when the mouse button is let go.
    fn scrub(&self, x: f32) {
        self.seek(x);
        if let Some(a) = self.a.as_ref().filter(|_| self.playing()) {
            a.state.hold.store(true, Relaxed);
            a.state.origin.store(a.state.seek.load(Relaxed).max(1) - 1, Relaxed);
        }
    }
    fn end_scrub(&self) {
        if let Some(a) = &self.a {
            if a.state.hold.swap(false, Relaxed) && self.playing() {
                self.tell_plugins(true);
            }
        }
    }
    fn seek(&self, x: f32) {
        if let Some(a) = &self.a {
            a.state
                .seek
                .store(1 + (x * 15. * a.hz as f32 / self.p.bpm) as u64, Relaxed)
        }
    }
    fn tell_plugins(&self, playing: bool) {
        let Some(a) = &self.a else {
            return;
        };
        let mut state = vst3_host::transport::TransportState::default()
            .with_playing(playing)
            .with_tempo(Some(self.p.bpm as f64));
        state.project_time_samples = a.state.pos.load(Relaxed) as i64;
        state.project_time_music = Some(self.head as f64 / 4.);
        // Each one answers from its own process, and a large song has dozens. One thread tells them
        // in the right order, and the window goes on.
        type Word = (Vec<std::sync::Arc<host::Live>>, vst3_host::transport::TransportState);
        static WORDS: std::sync::OnceLock<std::sync::mpsc::Sender<Word>> = std::sync::OnceLock::new();
        let words = WORDS.get_or_init(|| {
            let (tx, rx) = channel::<Word>();
            std::thread::spawn(move || {
                for (all, state) in rx {
                    for live in all {
                        if let Ok(mut plug) = live.control.lock() {
                            let _ = plug.set_transport_state(state);
                        }
                    }
                }
            });
            tx
        });
        let all = self.p.tracks.iter().chain([&self.p.bus]).flat_map(|t| t.instrument.iter().chain(&t.inserts));
        let all: Vec<_> = all.filter_map(|s| s.live.clone()).collect();
        if !all.is_empty() {
            let _ = words.send((all, state));
        }
    }
    fn play(&mut self) {
        if let Some(p) = &mut self.pitch_editor {
            p.silence();
        }
        if self.recording() {
            self.stop();
            return;
        }
        if let Some(a) = &self.a {
            let state = &a.state;
            if state.run.load(Relaxed) {
                self.stop();
                return;
            }
            // A sound from the browser that still plays would be heard twice, slightly apart.
            a.hear(None);
            let pending = state.seek.load(Relaxed);
            let start = if pending > 0 {
                pending - 1
            } else {
                state.pos.load(Relaxed)
            };
            state.origin.store(start, Relaxed);
            if let Some((l, r)) = self.zone.filter(|_| !self.pattern_mode) {
                let step = 15. * a.hz as f32 / self.p.bpm;
                if (start as f32) < l * step || start as f32 >= r * step {
                    self.seek(l);
                }
            }
            self.tell_plugins(true);
            state.run.store(true, Relaxed);
        } else {
            self.settings = true
        }
    }
    fn stop(&mut self) {
        self.end_notes();
        if let Some(p) = &mut self.pitch_editor {
            p.silence();
        }
        if self.playing() {
            self.tell_plugins(false);
        }
        let late = if self.recording() { self.take_delay() } else { 0. };
        if let Some(a) = &mut self.a {
            a.state.run.store(false, Relaxed);
            a.state.endless.store(false, Relaxed);
            a.state
                .seek
                .store(a.state.origin.load(Relaxed) + 1, Relaxed);
            a.drain();
            if let Some((st, mut rx, mut v, at)) = a.rec.take() {
                drop(st);
                // Even an empty take is a change: its unused track is cleaned up.
                self.changed = true;
                while let Ok(f) = rx.pop() {
                    v.push(f)
                }
                let advance = (late * a.hz as f32 / 1000.) as usize;
                if advance > 0 && advance < v.len() {
                    v.drain(..advance);
                } else if late < 0. && !v.is_empty() {
                    let gap = (-late * a.hz as f32 / 1000.) as usize;
                    v.splice(0..0, std::iter::repeat_n([0f32; 2], gap));
                }
                if !v.is_empty() {
                    let t = Track::sample(
                        self.p
                            .tracks
                            .get(self.recording_lane)
                            .map(|t| t.name.clone())
                            .unwrap_or("Take".into()),
                        v,
                        a.hz,
                        self.p.bpm,
                        at,
                    );
                    let parent = self
                        .p
                        .tracks
                        .get(self.recording_lane)
                        .and_then(|t| t.routing.parent);
                    self.put_audio(t, Some(self.recording_lane));
                    if let Some(i) = parent {
                        self.select(i);
                    }
                    self.record_peaks.clear();
                    self.dirty = true;
                    if self.path.is_none() {
                        // A guest may hold a song of hundreds of megabytes. The window does not
                        // wait for it.
                        if !self.demo {
                            let p = self.p.clone();
                            std::thread::spawn(move || p.save(&home().join("Autosave.rustle")));
                        }
                    } else {
                        // A take is saved at once.
                        let now = Instant::now();
                        self.lastsave = now.checked_sub(self.p.patience()).unwrap_or(now);
                    }
                }
            }
        }
    }
    fn record(&mut self) {
        if let Some(p) = &mut self.pitch_editor {
            p.silence();
        }
        if self.recording() {
            self.stop();
            return;
        }
        if self.measures_delay() {
            return;
        }
        if self.a.is_none() {
            self.settings = true;
            self.config_tab = 0;
            return;
        }
        let notes = self.prefs.rec_mode > 0;
        if self.prefs.rec_mode == 1 {
            self.begin_notes();
            return;
        }
        if self.pattern_mode {
            self.pattern_mode = false;
            self.sync = true;
        }
        let home = self.rec_channel();
        if let Some(a) = &mut self.a {
            a.state.origin.store(a.state.pos.load(Relaxed), Relaxed);
            if !a.state.run.load(Relaxed) {
                self.sync = !a.sync(&self.p);
            }
            a.state.range_end.store(0, Relaxed);
            a.state.looping.store(false, Relaxed);
            a.state.monitor.store(self.prefs.monitor, Relaxed);
            if let Err(e) = a.record(
                &self.prefs.input,
                !self.prefs.stereo,
                self.head,
                self.p.tracks.get(home.unwrap_or(self.sel)).unwrap_or(&self.p.bus),
                self.p.bpm,
                self.prefs.wet,
                self.prefs.print,
            ) {
                self.status = format!("Recording did not start: {e}");
                self.audio_error = Some(self.status.clone());
                self.config_tab = 0;
                self.settings = true
            } else {
                a.state.endless.store(true, Relaxed);
                self.audio_error = None;
                self.record_peaks.clear();
                if self.p.tracks.is_empty() && self.prefs.nested {
                    let mut lane = Track::new(Sound::Keys, 0);
                    lane.name = "Vocal 1".into();
                    lane.clips.clear();
                    lane.level = 1.;
                    self.push(lane);
                }
                // Adding a take moves nothing, so the keyboard keeps its channel.
                self.new_take();
                self.begin_click();
                self.midi.live = notes && self.midi_track().is_some();
            }
        }
    }
    fn new_take(&mut self) {
        // Recording on a subtrack adds a take next to it, never inside it.
        let home = self.rec_channel();
        if let Some(i) = home {
            self.rec_home = self.p.tracks[i].id;
        }
        let parent = home.or_else(|| self.prefs.nested.then(|| self.p.root(self.sel)));
        let color = match parent {
            Some(i) => self.p.tracks[i].color,
            None => self.p.tracks.len() % ui::PAL.len(),
        };
        let word = if parent.is_some() { "Take" } else { "Recording" };
        let mut lane = Track::new(Sound::Keys, color);
        lane.used = true;
        lane.routing.parent = parent;
        let mut number = 1;
        loop {
            lane.name = format!("{word} {number:02}");
            if !self
                .p
                .tracks
                .iter()
                .any(|t| t.routing.parent == parent && t.name == lane.name)
            {
                break;
            }
            number += 1;
        }
        lane.clips.clear();
        lane.level = 1.;
        if let Some(i) = parent {
            self.nav.folded.remove(&i);
        }
        self.recording_lane = self.p.tracks.len();
        self.p.tracks.push(lane);
        self.changed = true;
    }
    fn backup(&self) {
        if self.demo {
            return;
        }
        let _ = self.p.save(&home().join("Autosave.rustle"));
    }
    fn remember(&mut self) {
        if let Some(path) = &self.path {
            self.prefs.recent.retain(|p| p != path);
            self.prefs.recent.insert(0, path.clone());
            self.prefs.recent.truncate(60);
            self.note_face();
            if !cfg!(test) {
                self.persist();
            }
        }
    }
    fn finish_write(&mut self) {
        if let Some(rx) = self.saving.take() {
            if !matches!(rx.recv(), Ok(Ok(()))) {
                self.dirty = true;
            }
        }
    }
    fn save(&mut self, ask: bool) -> bool {
        self.finish_write();
        if self.demo {
            self.dirty = false;
            return true;
        }
        let path = if ask { None } else { self.path.clone() }.or_else(|| {
            dialog()
                .set_file_name(format!("{}.rustle", self.p.title))
                .save_file()
        });
        if let Some(x) = path {
            match self
                .p
                .capture()
                .and_then(|_| self.p.archive(&x))
                .and_then(|_| self.p.save(&x))
            {
                Ok(_) => {
                    self.co_saved(&x);
                    self.path = Some(x);
                    self.write_notes();
                    self.remember();
                    self.status = "Project saved".into();
                    self.dirty = false;
                    return true;
                }
                Err(e) => self.status = e,
            }
        }
        false
    }
    fn replace(&mut self, p: Project, path: Option<PathBuf>) {
        if self.recording() {
            return;
        }
        self.finish_write();
        if (self.dirty || self.changed || self.fx.window.is_some()) && !self.save(false) {
            return;
        }
        if self.notes.changed.is_some() {
            self.write_notes();
        }
        self.stop();
        self.pattern_mode = false;
        self.zone = None;
        self.seek(0.);
        self.landing = false;
        self.midi.notes.clear();
        self.browser = Default::default();
        self.p = p;
        co::name(&mut self.p);
        self.co.moved = true;
        self.nav = Default::default();
        self.fx = Default::default();
        self.ideas = Default::default();
        self.auto = Default::default();
        self.pitch_editor = None;
        self.video = None;
        self.preparing = None;
        self.demo = false;
        self.path = path;
        self.notes = self
            .path
            .as_ref()
            .and_then(|x| fs::read_to_string(x.with_extension("rustle.notes.txt")).ok())
            .map(|x| notes::Book::parse(&x))
            .unwrap_or_default();
        if let Some(stem) = self
            .path
            .as_ref()
            .and_then(|x| x.parent())
            .and_then(|x| x.file_name())
        {
            self.p.title = stem.to_string_lossy().into_owned();
        }

        self.remember();

        if let Some(a) = &self.a {
            a.hear(None);
        }
        self.history = false;
        self.select(0);
        self.prev = self.p.clone();
        self.undo.clear();
        self.redo.clear();
        self.sync = true;
        self.changed = false;
        self.dirty = self.path.is_none();
        self.zoom = 1.;
        self.status = if self.dirty { "Recovered" } else { "Ready" }.into();
    }
    fn put_audio(&mut self, mut t: Track, dst: Option<usize>) {
        if let Some(i) = dst.filter(|&i| i < self.p.tracks.len()) {
            let dest = &mut self.p.tracks[i];
            let mut clip = t.clips.remove(0);
            clip.source = Some(t.sample_source(0));
            clip.pat = dest.patterns.len();
            dest.patterns.push(t.patterns.remove(0));
            self.p.bars = self
                .p
                .bars
                .max(((clip.at + clip.len) / 16.).ceil() as usize)
                .min(4096);
            dest.clips.push(clip);
            let j = dest.clips.len() - 1;
            self.select(i);
            self.clip = Some(j);
            self.pat = self.p.tracks[i].clips[j].pat;
            self.changed = true;
        } else {
            self.push(t)
        }
    }
    // Audio gets a track of its own. A preset goes to the selected one.
    fn import(&mut self, x: PathBuf, at: f32) {
        let dst = (preset::is_preset(&x) && !self.p.tracks.is_empty()).then_some(self.sel);
        self.import_at(x, at, dst);
    }
    // One sound can join the track it is dropped on. Several become a track each, because
    // in one track they would lie on top of each other.
    fn import_all(&mut self, files: Vec<PathBuf>, at: f32, dst: Option<usize>) {
        let several = files.len() > 1;
        for x in files {
            let own = several && !preset::is_preset(&x);
            self.import_at(x, at, dst.filter(|_| !own));
        }
    }
    fn import_at(&mut self, x: PathBuf, at: f32, dst: Option<usize>) {
        if online::waits(&x) {
            self.status = "Downloading the sound".into();
            self.browser.loader.later(x, at, dst);
            return;
        }
        let x = online::settle(&x);
        if x.is_dir() {
            self.prefs.folder = x;
            self.refresh();
            return;
        }
        let r = match x
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
            .as_str()
        {
            "rst" => {
                self.load_preset(x, dst);
                return;
            }
            "flp" => self.import_flp(&x),
            "rustle" | "bak" => {
                self.open_async(x.clone());
                Ok(())
            }
            "wav" | "mp3" | "flac" | "ogg" => library::decode(&x, self.p.bpm, at).map(|t| {
                self.put_audio(t, dst);
            }),
            "mid" | "midi" => midi::read(&x).and_then(|tracks| {
                if let Some(path) = &self.path {
                    workspace::copy_midi(path, &x)?;
                }
                for mut t in tracks {
                    t.clips[0].at = at;
                    self.push(t)
                }
                Ok(())
            }),
            _ => Err("Choose audio, MIDI, FLP or a Rustle project".into()),
        };
        if let Err(e) = r {
            self.notice = Some(e.clone());
            self.status = e
        }
    }
    fn browse(&mut self) {
        if let Some(x) = FileDialog::new()
            .add_filter(
                "Audio and MIDI",
                &["wav", "mp3", "ogg", "flac", "mid", "midi"],
            )
            .pick_files()
        {
            self.import_all(x, 0., None)
        }
    }
    // A plug-in that was deleted or replaced runs on for two more steps, for a quick Ctrl Z.
    // After that only its settings are kept, and undo starts it again with them.
    fn rest_old(&mut self) {
        fn slots(p: &mut Project) -> impl Iterator<Item = &mut host::Insert> {
            p.tracks.iter_mut().chain([&mut p.bus]).flat_map(|t| t.instrument.iter_mut().chain(&mut t.inserts))
        }
        let before = self.undo.len().saturating_sub(2);
        let (old, new) = self.undo.split_at_mut(before);
        if old.is_empty() {
            return;
        }
        let mut used = std::collections::HashSet::new();
        for p in new.iter_mut().chain([&mut self.p, &mut self.prev]) {
            used.extend(slots(p).filter_map(|s| s.live.as_ref()).map(|l| std::sync::Arc::as_ptr(l) as usize));
        }
        let mut told: std::collections::HashMap<usize, Vec<u8>> = Default::default();
        for s in old.iter_mut().rev().flat_map(slots) {
            let Some(at) = s.live.as_ref().map(|l| std::sync::Arc::as_ptr(l) as usize).filter(|a| !used.contains(a)) else { continue };
            s.data = told.entry(at).or_insert_with(|| { let _ = s.capture(); s.data.clone() }).clone();
            s.live = None;
        }
    }
    fn undo(&mut self, redo: bool) {
        if self.co.live() {
            return self.co_undo(redo);
        }
        let (src, dst) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(p) = src.pop() {
            dst.push(std::mem::replace(&mut self.p, p));
            auto::retell(&dst[dst.len() - 1], &self.p);
            self.pitch_editor = None;
            self.fx.editing = None;
            self.fx.wake = true;
            self.auto.touched();
            self.nav.auto = None;
            self.history = false;
            self.changed = false;
            self.select(self.sel.min(self.p.tracks.len().saturating_sub(1)));
            self.prev = self.p.clone();
            self.dirty = true;
            self.sync = true
        }
    }
    fn render(&mut self) {
        if let Err(e) = self.p.capture() {
            self.notice = Some(e);
            return;
        }
        let (label, ext, _) = video::FORMATS[self.format];
        let Some(mut path) = FileDialog::new()
            .add_filter(label, &[ext])
            .set_file_name(format!("{}.{ext}", self.p.title))
            .save_file()
        else {
            return;
        };
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case(ext))
        {
            let mut filename = path.into_os_string();
            filename.push(format!(".{ext}"));
            path = PathBuf::from(filename);
            if path.exists() {
                return self.ask("Replace the existing export?".into(), "Replace", None, question::Then::Export(path, 0));
            }
        }
        self.render_to(path, 0);
    }
    fn render_to(&mut self, path: PathBuf, agreed: u8) {
        let (kind, quality) = (self.format, self.quality);
        let encoder = self.prefs.ffmpeg.clone();
        let source = self.video.as_ref().map(|v| v.file.clone());
        if kind == 10 && (source.is_none() || self.zone.is_some()) {
            return;
        }
        if kind != 0
            && !encoder.is_file()
            && !video::backend().is_file()
            && agreed < 1
        {
            let text = "Download and verify FFmpeg for this format? The download is about 39 MB.";
            return self.ask(text.into(), "Download", None, question::Then::Export(path, 1));
        }

        let mut p = self.p.clone();
        p.bars = self.export_bars();
        render::dry(&mut p, self.dry[0], self.dry[1]);
        if p.tracks
            .iter()
            .chain(std::iter::once(&p.bus))
            .filter(|t| !t.bypass)
            .flat_map(|t| &t.inserts)
            .any(|s| s.enabled && !s.path.as_os_str().is_empty() && !s.loaded())
            && agreed < 2
        {
            let text = "Some effects are inactive. Export without them?";
            return self.ask(text.into(), "Export anyway", None, question::Then::Export(path, 2));
        }
        let (hz, bits, mono, norm, tail, stems) = (
            self.hz,
            self.bits,
            self.mono,
            self.norm,
            self.tail,
            self.stems,
        );
        let (tx, rx) = channel();
        let zone = self.zone;
        let video = self
            .video
            .as_ref()
            .filter(|v| v.mux && zone.is_none())
            .map(|v| (self.prefs.ffmpeg.clone(), v.file.clone()));
        self.job = Some(rx);
        self.outcome = None;
        self.export_path = path.clone();
        self.status = "Exporting…".into();
        render::begin(if kind == 0 && stems {
            render::chosen(&p).len() + 1
        } else {
            1
        });
        std::thread::spawn(move || {
            let _ = tx.send((|| {
                if kind != 0 {
                    let bin = if encoder.is_file() && encoder != video::backend() {
                        encoder
                    } else {
                        video::prepare()?
                    };
                    let tmp = path.with_extension(format!("{}.render.wav", std::process::id()));
                    if tmp.exists() {
                        return Err(
                            "Temporary render already exists. Choose a different name.".into()
                        );
                    }
                    let rate = if matches!(kind, 3 | 7 | 8 | 9) {
                        hz
                    } else {
                        48000
                    };
                    let result = render::section(&p, &tmp, rate, 24, mono, norm, tail, zone)?;
                    if result.starts_with("Destination busy") {
                        return Err(result);
                    }
                    let result = video::encode(&bin, &tmp, &path, source.as_ref(), kind, quality);
                    let _ = fs::remove_file(tmp);
                    return result;
                }
                let msg = render::section(&p, &path, hz, bits, mono, norm, tail, zone)?;
                if stems {
                    render::stems(p, &path, hz, bits, mono, tail, zone)?;
                }
                if let Some((bin, src)) = video {
                    if msg.starts_with("Destination busy") {
                        return Err(msg);
                    }
                    return video::mux(&bin, &src, &path);
                }
                Ok(msg)
            })());
        });
    }
    fn update_zone(&self) {
        if let Some(a) = &self.a {
            let step = 15. * a.hz as f64 / self.p.bpm as f64;
            let (l, r) = self
                .idea_range()
                .or(self.zone.filter(|_| !self.pattern_mode))
                .filter(|_| a.rec.is_none())
                .unwrap_or_default();
            a.state
                .range_start
                .store((l as f64 * step).round() as u64, Relaxed);
            a.state
                .range_end
                .store((r as f64 * step).round() as u64, Relaxed);
        }
    }
    fn open_async(&mut self, path: PathBuf) {
        if self.recording() || self.opening.is_some() {
            return;
        }
        self.finish_write();
        if (self.dirty || self.changed || self.fx.window.is_some()) && !self.save(false) {
            return;
        }
        self.stop();
        let hz = self.a.as_ref().map_or(48000, |a| a.hz);
        let (send, rx) = channel();
        let (progress, steps) = channel();
        self.opening_name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        self.opening = Some((rx, steps, "Reading project and audio".into()));
        std::thread::spawn(move || {
            let result = (|| -> Result<_> {
                let mut p = Project::load(&path)?;
                let mut failed = p.find_samples(&path);
                failed.extend(revive(&mut p, hz, &|text| {
                    let _ = progress.send(text);
                }));
                Ok((p, path, failed))
            })();
            let _ = send.send(result);
        });
    }
    fn loading(&mut self, ctx: &egui::Context) -> bool {
        let Some((rx, steps, msg)) = &mut self.opening else {
            return false;
        };
        for m in steps.try_iter() {
            *msg = m;
        }
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Disconnected) => Err("Project loading interrupted".into()),
            Err(_) => {
                let msg = msg.clone();
                self.wait_screen(ctx, &msg);
                ctx.request_repaint_after(Duration::from_millis(32));
                return true;
            }
        };
        self.opening = None;
        match result {
            Ok((p, path, failed)) => {
                let recovery = path == home().join("Autosave.rustle")
                    || path.extension().is_some_and(|x| x == "bak");
                self.replace(p, (!recovery).then_some(path));
                let name = self.opening_name.clone();
                self.arrive = Some(launch::Arrive::new(&self.p, name, "Ready", false));
                if !failed.is_empty() {
                    self.notice = Some(format!("These could not be opened: {}", failed.join(", ")));
                }
            }
            Err(e) => {
                self.notice = Some(e);
                if self.path.is_none() {
                    self.landing = true;
                }
            }
        }
        false
    }
    fn tick(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.pointer.primary_down()) {
            self.end_scrub();
        }
        if self
            .a
            .as_ref()
            .is_some_and(|a| a.state.faulted.load(Relaxed))
        {
            if self.recording() {
                self.stop();
            }
            self.status = "Audio stopped. Reopen the device in Settings > Audio.".into();
        }
        self.revive_audio(Instant::now());
        self.tend_delay(ctx);
        if let Some(a) = &mut self.a {
            a.drain();
            if let Some((_, _, frames, _)) = &a.rec {
                let start = self.record_peaks.len().saturating_sub(1);
                self.record_peaks.truncate(start);
                for chunk in frames[start * 64..].chunks(64) {
                    self.record_peaks.push(chunk.iter().fold([0f32; 2], |q, f| {
                        [q[0].min(f[0]).min(f[1]), q[1].max(f[0]).max(f[1])]
                    }));
                }
            }
            let real = a.state.pos.load(Relaxed) as f64 / a.hz as f64;
            let now = Instant::now();
            let at = if a.state.run.load(Relaxed) { glide(self.shown.0, (now - self.shown.1).as_secs_f64(), real) } else { real };
            self.shown = (at, now);
            self.head = (at * self.p.bpm as f64 / 15.) as f32;
            self.meter = (self.meter * 0.9).max(f32::from_bits(a.state.peak.swap(0, Relaxed)));
            self.peaks.resize(a.meters.len(), 0.);
            for (v, m) in self.peaks.iter_mut().zip(&a.meters) {
                *v = (*v * 0.89).max(f32::from_bits(m.swap(0, Relaxed)))
            }
            if (a.rec.is_some() || self.midi.live) && (!a.state.run.load(Relaxed) || self.head >= 65520.) {
                self.stop()
            }
        }
        self.tend_audio(Instant::now());
        self.poll_bounce(ctx);
        if let Some(r) = self.job.as_ref().and_then(|rx| match rx.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Disconnected) => Some(Err("Export interrupted".into())),
            _ => None,
        }) {
            self.status = match &r {
                Ok(text) => text.clone(),
                Err(e) if e == "Export cancelled" => e.clone(),
                Err(e) => format!("Export failed · {e}"),
            };
            self.job = None;
            // Going back to the options is the useful answer to a cancelled export.
            self.outcome = Some(r).filter(|_| self.status != "Export cancelled");
            self.export = true;
        }
        if let Some(r) = self.up.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.up = None;
            match r {
                Ok(None) => self.upmsg = "You have the latest version.".into(),
                Ok(Some(x)) => {
                    self.ready = Some(x);
                    // Offer it once. After that the button at the top keeps it available.
                    self.updates |= !self.playing() && !self.recording();
                }
                Err(e) => self.uperr = Some(e),
            }
        }
        if self.check.elapsed().as_secs() > 300 && self.ready.is_none() && !self.prefs.skip_updates {
            self.check_update()
        }
        if let Some(rx) = self.saving.take() {
            match rx.try_recv() {
                Ok(Ok(())) => self.save_failed = false,
                Err(TryRecvError::Empty) => self.saving = Some(rx),
                other => {
                    (self.dirty, self.save_failed) = (true, true);
                    self.notice = Some(format!("Autosave failed · {other:?}"));
                }
            }
        }
        if let Some(Ok(answers)) = self.asking.as_ref().map(|rx| rx.try_recv()) {
            self.asking = None;
            if self.p.told(answers).0 {
                // Saved with the next picture.
                self.dirty = true;
                self.lastsave = Instant::now().checked_sub(self.p.patience()).unwrap_or(self.lastsave);
            }
        }
        if !self.recording()
            && self.saving.is_none()
            && self.path.is_some()
            && self.lastsave.elapsed() >= self.p.patience()
            && !ctx.input(|i| i.pointer.any_down())
        {
            self.lastsave = Instant::now();
            if !self.playing()
                && self.fx.window.is_some()
            {
                let mut opened = std::mem::take(&mut self.fx.opened);
                if self.asking.is_none() {
                    self.asking = self.p.ask_some(&opened);
                }
                // The one that is open may still be changed.
                opened.retain(|l| self.fx.window.as_ref().is_some_and(|w| std::sync::Arc::ptr_eq(l, &w.0)));
                opened.truncate(1);
                self.fx.opened = opened;
            }
            if self.dirty {
                let path = self.path.clone().unwrap();
                let p = self.p.clone();
                let (tx, rx) = channel();
                self.saving = Some(rx);
                self.dirty = false;
                std::thread::spawn(move || {
                    let _ = tx.send(p.archive(&path).and_then(|_| p.save(&path)));
                });
            }
        }
        // A song of a friend, or one that was recovered, has no file to be saved to.
        if self.path.is_none()
            && self.unkept
            && self.dirty
            && !(self.demo || self.landing || cfg!(test))
            && !self.recording()
            && self.saving.is_none()
            && self.lastsave.elapsed().as_secs() >= 60
            && !ctx.input(|i| i.pointer.any_down())
        {
            (self.lastsave, self.unkept) = (Instant::now(), false);
            let p = self.p.clone();
            std::thread::spawn(move || p.save(&home().join("Autosave.rustle")));
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.exit {
            self.finish_write();
            if self.recording() {
                self.stop();
                self.dirty = true
            }
            if self.fx.window.is_some() && self.p.capture_changes().unwrap_or(true) {
                self.dirty = true;
            }
            if self.job.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose)
            } else if self.dirty && !self.save(false) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                let text = "Save failed. Close with only a recovery copy?";
                self.ask(text.into(), "Close anyway", None, question::Then::Quit);
            } else if self.dirty {
                self.backup()
            }
        }
    }
    fn persist(&self) {
        let _ = update::put(&home().join("prefs.json"), &serde_json::to_vec(&self.prefs).unwrap());
    }
}
pub fn fonts(language: &str) -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts.font_data.insert("Segoe".into(), egui::FontData::from_owned(bytes).into());
        fonts.families.get_mut(&egui::FontFamily::Proportional).unwrap().insert(0, "Segoe".into());
    }
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    let more = lang::letters(language).iter().find_map(|f| fs::read(PathBuf::from(r"C:\Windows\Fonts").join(f)).ok());
    if let Some(bytes) = more {
        fonts.font_data.insert("Letters".into(), egui::FontData::from_owned(bytes).into());
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts.families.get_mut(&family).unwrap().push("Letters".into());
        }
    }
    fonts
}
fn main() -> eframe::Result<()> {
    if std::env::args_os().nth(1).as_deref()
        == Some(std::ffi::OsStr::new(
            vst3_host::process_isolation::DEFAULT_SELF_HOSTED_HELPER_ARG,
        ))
    {
        #[link(name = "user32")]
        extern "system" {
            fn SetProcessDpiAwarenessContext(ctx: isize) -> i32;
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentProcess() -> isize;
            fn SetPriorityClass(process: isize, class: u32) -> i32;
        }
        const HIGH: u32 = 0x80;
        unsafe {
            SetProcessDpiAwarenessContext(-4);
            // The sound waits for the plug-in, so other programs must not push it aside.
            SetPriorityClass(GetCurrentProcess(), HIGH);
        }
        host::run_helper();
        return Ok(());
    }
    if std::env::args().nth(1).as_deref() == Some("--check-fx") {
        if let Some(path) = std::env::args_os().nth(2) {
            let result = host::check(&PathBuf::from(path));
            let _ = fs::write("diagnostic.txt", format!("{result:?}"));
        }
        return Ok(());
    }
    if std::env::args().nth(1).as_deref() == Some("--setup") {
        return setup::run(std::env::args_os().nth(2).unwrap_or_default().into());
    }
    let _ = fs::create_dir_all(home());
    if std::env::args().nth(1).as_deref() == Some("--mcp") {
        mcp::run();
        return Ok(());
    }
    // What went wrong and where, for the next time somebody asks.
    let tell = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |e| {
        let trace = std::backtrace::Backtrace::force_capture();
        let _ = fs::write(home().join("crash.txt"), format!("Rustle {}\n{e}\n{trace}", update::VERSION));
        tell(e)
    }));
    let arg = std::env::args_os().nth(1);
    if arg.as_deref() == Some(std::ffi::OsStr::new("--classes")) {
        if let Some(path) = std::env::args().nth(2) {
            catalog::probe(path);
        }
        return Ok(());
    }
    if arg.as_deref() == Some(std::ffi::OsStr::new("--kind")) {
        let path = std::env::args().nth(2).unwrap_or_default();
        std::process::exit(catalog::kind(&path));
    }
    if arg.as_deref() == Some(std::ffi::OsStr::new("--scan")) {
        catalog::scan();
        return Ok(());
    }
    if arg.as_deref() == Some(std::ffi::OsStr::new("--demo")) {
        let _ = demo::song().save(&std::path::PathBuf::from("Paper Lanterns.rustle"));
        return Ok(());
    }
    // Windows ties the button on the taskbar to the path of the program, exactly like the
    // shortcuts do. An identity of its own would split the two into separate icons.
    if arg.is_none() && splash::raise_running() {
        return Ok(());
    }
    // Without animations in the settings the opening is a still picture.
    let calm = fs::read(home().join("prefs.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Prefs>(&b).ok())
        .is_some_and(|p| p.motion == 2);
    let splash = splash::Splash::start(calm);
    let options = eframe::NativeOptions {
        viewport: outside(ViewportBuilder::default())
            .with_min_inner_size([800., 540.])
            .with_icon(egui::IconData {
                rgba: crab::icon(64),
                width: 64,
                height: 64,
            }),
        ..Default::default()
    };
    eframe::run_native(
        "Rustle",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(fonts(""));
            // Colors belong to one of two styles of egui, and windows of their own may start in the other.
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            let app = Studio::new(arg.map(PathBuf::from));
            #[cfg(not(feature = "png"))]
            splash::maximize();
            app.speak(&cc.egui_ctx);
            drop(splash);
            if app.prefs.scale > 0. {
                cc.egui_ctx
                    .set_zoom_factor(app.prefs.scale.clamp(0.6, 1.9))
            }
            Ok(Box::new(app))
        }),
    )
}
// Pictures are taken beside the screen, where they disturb nobody.
fn outside(v: ViewportBuilder) -> ViewportBuilder {
    if cfg!(feature = "png") {
        v.with_position([-6000., 100.]).with_inner_size([1920., 1030.]).with_active(false).with_taskbar(false)
    } else {
        v
    }
}
