use crate::project::{err, Frame, Result};
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicU32, Ordering::Relaxed},
    Arc, Mutex,
};
use vst3_host::AudioBuffers;
mod editor_timer;
pub use editor_timer::run_helper;
mod isolated;
pub use isolated::Control;
pub use isolated::Live;
use isolated::Processor;
pub const N: usize = 256;
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Insert {
    #[serde(skip)]
    pub curves: Curves,
    #[serde(skip)]
    pub baseline: std::collections::HashMap<u32, f32>,
    pub path: std::path::PathBuf,
    pub name: String,
    pub vendor: String,
    pub wet: f32,
    pub enabled: bool,
    pub data: Vec<u8>,
    #[serde(skip)]
    pub live: Option<Arc<Live>>,
    #[serde(skip)]
    pub errors: Arc<AtomicU32>,
    #[serde(skip)]
    pub glide: Arc<AtomicU32>,
    #[serde(skip)]
    pub offline: Arc<std::sync::atomic::AtomicBool>,
    // Keeps the recordings of an instrument in memory until the engine has them too.
    #[serde(skip)]
    pub samples: Option<Arc<crate::native::vault::Slot>>,
    // Blocks in a row in which nothing came in and nothing went out.
    #[serde(skip)]
    pub rest: Arc<AtomicU32>,
    #[serde(skip)]
    pub latency: u32,
    #[serde(skip)]
    pub scope: Arc<crate::native::Scope>,
}
// The library only notices a crashed helper at the next command, so ask Windows.
fn running(pid: u32) -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn WaitForSingleObject(handle: isize, ms: u32) -> u32;
        fn CloseHandle(handle: isize) -> i32;
    }
    const SYNCHRONIZE: u32 = 0x100000;
    unsafe {
        let handle = OpenProcess(SYNCHRONIZE, 0, pid);
        if handle == 0 {
            return false;
        }
        let ended = WaitForSingleObject(handle, 0) == 0;
        CloseHandle(handle);
        !ended
    }
}
impl Insert {
    pub fn native(&self) -> Option<crate::native::Kind> {
        crate::native::Kind::of(&self.path)
    }
    // Built-in effects run in the engine and never need an external process.
    pub fn loaded(&self) -> bool {
        self.live.is_some() || self.native().is_some()
    }
    // The automation of the mix knob, or where the knob is.
    pub fn mix(&self, pos: f32) -> f32 {
        let lane = self.curves.iter().find(|l| l.0 == crate::automation::MIX && !l.2.is_empty());
        let Some((_, _, points)) = lane.filter(|l| !crate::project::outside_clip(&l.2, pos)) else {
            return self.wet;
        };
        let k = points.partition_point(|p| p[0] <= pos);
        let a = points[k.saturating_sub(1)];
        let b = points[k.min(points.len() - 1)];
        let u = if a[0] >= b[0] { 0. } else { (pos - a[0]) / (b[0] - a[0]) };
        (a[1] + (b[1] - a[1]) * u).clamp(0., 1.)
    }
    // Nothing of this effect can be heard anywhere in the song.
    pub fn idle(&self) -> bool {
        let moves = || self.curves.iter().any(|l| l.0 == crate::automation::MIX && l.2.iter().any(|p| p[1] > 0.));
        !self.enabled || self.wet <= 0. && !moves()
    }
    pub fn lag(&self, hz: u32) -> usize {
        if self.idle() {
            0
        } else if let Some(kind) = self.native() {
            kind.latency(hz)
        } else if self.live.is_some() {
            self.latency as usize
        } else {
            0
        }
    }
    pub fn load(path: &std::path::Path, hz: u32, data: &[u8]) -> Result<Self> {
        Self::load_role(path, hz, data, false)
    }
    pub fn load_role(
        path: &std::path::Path,
        hz: u32,
        data: &[u8],
        instrument: bool,
    ) -> Result<Self> {
        if let Some(kind) = crate::native::Kind::of(path) {
            return Ok(kind.restore(data));
        }
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("vst3"))
        {
            return Err("Select a VST3 effect".into());
        }
        let live = Arc::new(Live::load(path, hz)?);
        let mut plug = live.control.lock().map_err(err)?;
        if plug.isolation_pid().is_none() {
            return Err("No helper process".into());
        }
        if instrument {
            // Some synthesizers also take audio, for a sidechain or as an oscillator.
            let declared = plug.info.audio_inputs == 0
                || plug.info.category.contains("Instrument")
                || crate::catalog::is_instrument(path);
            if !declared || plug.info.audio_outputs < 1 || !plug.info.has_midi_input {
                return Err(
                    "This plugin is an effect, not an instrument. Add it in the mixer.".into(),
                );
            }
        } else if plug.info.audio_inputs == 0 || plug.info.audio_outputs < 1 {
            return Err("Choose an effect with an audio input".into());
        }
        let mut fallback = None;
        if let Some(bytes) = data.strip_prefix(b"RSV3PAR1") {
            let (state, params): (Vec<u8>, Vec<(u32, f64)>) =
                bincode::deserialize(bytes).map_err(err)?;
            if !params.is_empty() {
                fallback = Some(params);
            } else if !state.is_empty() {
                plug.load_state(&state).map_err(err)?;
            } else {
                return Err("No restorable plugin settings".into());
            }
        } else if !data.is_empty() {
            plug.load_state(data).map_err(err)?;
        }
        plug.start_processing().map_err(err)?;
        if let Some(params) = fallback {
            // Let WaveShell complete its initial program load before sending control changes.
            let mut silent = AudioBuffers::new(2, 2, N, hz as f64);
            drop(plug);
            live.audio.lock().map_err(err)?.process_audio(&mut silent)?;
            plug = live.control.lock().map_err(err)?;

            for (id, value) in params {
                // The WaveShell program selector resets the individual controls.
                if id != 10000002 && (0.0..=1.).contains(&value) {
                    plug.set_parameter(id, value).map_err(err)?;
                }
            }
        }
        let latency = plug.latency_samples()?;
        let name = plug.info.name.clone();
        let vendor = plug.info.vendor.clone();
        let state = snapshot(&mut plug, path).unwrap_or_else(|_| data.to_vec());
        if plug.isolation_pid().is_none() {
            return Err(
                "Plugin stopped during initialization. Try loading it with playback stopped."
                    .into(),
            );
        }
        let baseline = plug
            .get_parameters()
            .unwrap_or_default()
            .into_iter()
            .filter(|p| !p.is_read_only)
            .map(|p| (p.id, p.value as f32))
            .collect();
        drop(plug);
        live.warm_up(hz);
        Ok(Self {
            baseline,
            curves: vec![],
            path: path.to_owned(),
            name,
            vendor,
            wet: 1.,
            glide: Arc::default(),
            rest: Arc::default(),
            samples: None,
            enabled: true,
            offline: live.offline.clone(),
            live: Some(live),
            errors: Arc::default(),
            data: state,
            latency,
            scope: Arc::default(),
        })
    }
    // The settings of a friend, for a plug-in that runs here already. Starting it anew for each
    // knob that is turned costs seconds of work.
    pub fn take_on(mut self, data: &[u8]) -> Result<Self> {
        let live = self.live.clone().ok_or("Not running")?;
        let mut plug = live.control.lock().map_err(err)?;
        if self.offline.load(Relaxed) || plug.isolation_pid().is_none() {
            return Err("No helper process".into());
        }
        match data.strip_prefix(b"RSV3PAR1") {
            Some(bytes) => {
                let (state, params): (Vec<u8>, Vec<(u32, f64)>) = bincode::deserialize(bytes).map_err(err)?;
                if params.is_empty() {
                    plug.load_state(&state)?;
                } else {
                    let now: std::collections::HashMap<u32, f64> = plug.get_parameters()?.into_iter().map(|p| (p.id, p.value)).collect();
                    let other = |id: &u32, v: &f64| now.get(id).is_none_or(|n| (n - v).abs() > 1e-9);
                    for (id, v) in params.into_iter().filter(|(id, v)| *id != 10000002 && (0.0..=1.).contains(v) && other(id, v)) {
                        plug.set_parameter(id, v)?;
                    }
                }
            }
            None => plug.load_state(data)?,
        }
        self.latency = plug.latency_samples()?;
        let all = plug.get_parameters().unwrap_or_default();
        self.baseline = all.into_iter().filter(|p| !p.is_read_only).map(|p| (p.id, p.value as f32)).collect();
        if plug.isolation_pid().is_none() {
            return Err("No helper process".into());
        }
        drop(plug);
        self.data = data.to_vec();
        Ok(self)
    }
    // The same plug-in in another engine, while the first one rests.
    pub fn beside(&mut self) {
        (self.errors, self.glide, self.rest) = Default::default();
    }
    // A copy that is used beside the first one. A running plug-in belongs to one place only.
    pub fn part(&mut self) {
        self.live = None;
        (self.errors, self.glide, self.offline, self.rest) = Default::default();
        self.scope = self.native().map_or_else(Arc::default, |k| k.insert().scope);
    }
    pub fn disconnected(&self) -> bool {
        if self.native().is_some() {
            return false;
        }
        if self.offline.load(Relaxed) {
            return true;
        }
        self.live
            .as_ref()
            .is_none_or(|live| match live.control.try_lock() {
                Ok(p) => !p.isolation_pid().is_some_and(running),
                Err(std::sync::TryLockError::Poisoned(_)) => true,
                Err(_) => false,
            })
    }
    pub fn capture(&mut self) -> Result<()> {
        if let Some(p) = &self.live {
            // One that fails here is reported where it is played.
            let _ = p.settle();
            let mut plug = p.control.lock().map_err(err)?;
            if self.offline.load(Relaxed) || plug.isolation_pid().is_none() {
                return Ok(());
            }
            match snapshot(&mut plug, &self.path) {
                Ok(data) => self.data = data,
                Err(_) if plug.isolation_pid().is_none() => self.offline.store(true, Relaxed),
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
    pub fn process(&self, frames: &mut [Frame; N], buf: &mut AudioBuffers, pos: f32) {
        if self.offline.load(Relaxed) || self.idle() {
            return;
        }
        let Some(live) = &self.live else { return };
        // After four seconds without a sound going in or coming out even a long echo is over. The plug-in wakes up
        // with the first sound that comes in.
        let silent = frames.iter().flatten().all(|v| v.abs() < 1e-7);
        if !silent {
            self.rest.store(0, Relaxed);
        } else if self.rest.load(Relaxed) as usize * N > 4 * 48000 {
            return;
        }
        // A second renderer must never block the device callback.
        let Ok(mut plug) = live.audio.try_lock() else {
            self.errors.fetch_add(1, Relaxed);
            return;
        };
        self.automate(&mut plug, pos);
        for k in 0..2 {
            for i in 0..N {
                buf.inputs[k][i] = frames[i][k];
                buf.outputs[k][i] = 0.;
            }
        }
        if plug.process_audio(buf).is_err() {
            self.errors.fetch_add(1, Relaxed);
            return;
        }
        // Every block glides on from the last one. Zero stands for no block yet.
        let to = self.mix(pos);
        let from = match self.glide.swap(to.to_bits() + 1, Relaxed) {
            0 => to,
            v => f32::from_bits(v - 1),
        };
        if silent {
            let over = buf.outputs.iter().flatten().all(|v| v.abs() < 1e-6);
            self.rest.store(if over { self.rest.load(Relaxed) + 1 } else { 0 }, Relaxed);
        }
        for i in 0..N {
            let wet = from + (to - from) * (i + 1) as f32 / N as f32;
            for k in 0..2 {
                let v = buf.outputs[k][i];
                if v.is_finite() {
                    frames[i][k] += (v - frames[i][k]) * wet
                }
            }
        }
    }
    // Send the automation value at this position to the plugin.
    pub fn automate(&self, plug: &mut Processor, pos: f32) {
        for (id, _, points) in &self.curves {
            if points.is_empty() || *id == crate::automation::MIX {
                continue;
            }
            let k = points.partition_point(|p| p[0] <= pos);
            let a = points[k.saturating_sub(1)];
            let b = points[k.min(points.len() - 1)];
            let v = if crate::project::outside_clip(points, pos) {
                let Some(&v) = self.baseline.get(id) else {
                    continue;
                };
                v
            } else if a[0] >= b[0] {
                a[1]
            } else {
                a[1] + (b[1] - a[1]) * (pos - a[0]) / (b[0] - a[0])
            };
            if plug
                .set_parameter_at(*id, v.clamp(0., 1.) as f64, 0)
                .is_err()
            {
                self.errors.fetch_add(1, Relaxed);
            }
        }
    }
}
// How many plug-ins start at the same time. Each is a program of its own that mostly waits for
// the disk and for itself, but all of them at once would take the computer away.
fn starters() -> usize {
    #[cfg(test)]
    if let Some(n) = std::env::var("RUSTLE_TEST_WORKERS").ok().and_then(|n| n.parse().ok()) {
        return n;
    }
    std::thread::available_parallelism().map_or(2, |n| n.get() * 3 / 4).clamp(2, 10)
}
// Starts many plug-ins side by side. `told` hears about each one that is ready, and ends the
// whole thing with false. Returns the name and the trouble of those that did not start.
pub fn start_many(
    slots: Vec<(bool, &mut Insert)>,
    start: &(dyn Fn(bool, &mut Insert) -> Result<()> + Sync),
    told: &dyn Fn(usize, usize, &str) -> bool,
) -> Vec<(String, String)> {
    let total = slots.len();
    let queue = Mutex::new(slots.into_iter().enumerate());
    let left = Mutex::new(vec![]);
    let (tx, rx) = std::sync::mpsc::channel();
    let mut on = true;
    std::thread::scope(|s| {
        for _ in 0..starters().min(total) {
            let (queue, left, tx) = (&queue, &left, tx.clone());
            s.spawn(move || loop {
                let next = queue.lock().ok().and_then(|mut q| q.next());
                let Some((k, (instrument, slot))) = next else { break };
                let done = start(instrument, slot);
                let _ = tx.send(slot.name.clone());
                if let (Err(_), Ok(mut left)) = (done, left.lock()) {
                    left.push((k, instrument, slot));
                }
            });
        }
        drop(tx);
        for (k, name) in rx.iter().enumerate() {
            on = on && told(k + 1, total, &name);
            if !on {
                // Nobody waits any more, so no other one begins.
                if let Ok(mut q) = queue.lock() {
                    q.by_ref().for_each(drop);
                }
            }
        }
    });
    if !on {
        return vec![];
    }
    // Some plug-ins fail the first time after they were installed, while they set up, and some
    // do not like company. They get another try, one by one.
    let mut left = left.into_inner().unwrap_or_default();
    left.sort_by_key(|l| l.0);
    left.into_iter().filter_map(|(_, role, slot)| start(role, slot).err().map(|e| (slot.name.clone(), e))).collect()
}
pub fn check(path: &std::path::Path) -> Result<String> {
    let mut fx = Insert::load(path, 48000, &[])?;
    let mut buf = AudioBuffers::new(2, 2, N, 48000.);
    let mut energy = 0.;
    let mut diff = 0.;
    for j in 0..60 {
        let mut f = std::array::from_fn(|i| {
            [if j < 10 {
                ((i + j * N) as f32 * 0.0576).sin() * 0.55
            } else {
                0.
            }; 2]
        });
        let orig = f;
        fx.process(&mut f, &mut buf, 0.);
        for i in 0..N {
            energy += f[i][0] * f[i][0];
            diff += (orig[i][0] - f[i][0]).powi(2);
        }
    }
    fx.capture()?;
    let mut pl = fx.live.as_ref().unwrap().control.lock().map_err(err)?;
    let params = pl.get_parameters().map_err(err)?;
    Ok(format!("{} / {} · {} params · {} state bytes · latency {} · energy {} diff {} errors {} · editor {}",fx.vendor,fx.name,params.len(),fx.data.len(),fx.latency,energy,diff,fx.errors.load(Relaxed),pl.info.has_gui))
}

fn block_limit() -> std::time::Duration {
    #[cfg(test)]
    if let Ok(us) = std::env::var("RUSTLE_TEST_LIMIT") {
        return std::time::Duration::from_micros(us.parse().unwrap());
    }
    std::time::Duration::from_millis(500)
}

// ServiceHostRequests delivers the bounded IConnectionPoint message queue on
// the helper's UI thread. Its own window pump and TakeParameterEdits do not.
// A visible editor must keep receiving these calls even if egui loses focus.
#[derive(Default)]
pub struct EditorChanges {
    pub edit: Option<(u32, String, f32)>,
    pub latency: Option<u32>,
}

// Keeps the window of a plug-in over the program, without being a part of it: a plug-in that
// hangs would take the program along. Over other programs it does not stay.
struct Above {
    owner: isize,
    window: isize,
    last: isize,
    // Where it was before the program was minimized.
    place: Option<[i32; 2]>,
}
impl Above {
    fn tend(&mut self) {
        const ON_TOP: isize = -1;
        const NOT_ON_TOP: isize = -2;
        // Neither size nor focus, and without waiting for the plug-in.
        const CALM: u32 = 0x4011;
        const STAY: u32 = CALM | 2;
        if self.window == 0 {
            return;
        }
        unsafe {
            if self.owner != 0 && IsIconic(self.owner) != 0 {
                let mut r = [0; 4];
                if self.place.is_none() && GetWindowRect(self.window, &mut r) != 0 {
                    self.place = Some([r[0], r[1]]);
                    SetWindowPos(self.window, 0, -32000, -32000, 0, 0, CALM | 4);
                }
                return;
            }
            if let Some([x, y]) = self.place.take() {
                SetWindowPos(self.window, 0, x, y, 0, 0, CALM | 4);
            }
            let front = GetForegroundWindow();
            if front == 0 {
                return;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(front, &mut pid);
            let ours = front == self.window || pid == std::process::id() && class_of(front) != "#32770";
            let want = if ours { ON_TOP } else { front };
            if want != self.last {
                self.last = want;
                const TOPMOST: isize = 8;
                let after = if !ours && GetWindowLongPtrW(front, -20) & TOPMOST != 0 { NOT_ON_TOP } else { want };
                SetWindowPos(self.window, after, 0, 0, 0, 0, STAY);
            }
        }
    }
}
fn class_of(hwnd: isize) -> String {
    let mut class = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    String::from_utf16_lossy(&class[..n.max(0) as usize])
}

struct EditorService {
    changes: Arc<Mutex<EditorChanges>>,
    stop: Option<std::sync::mpsc::Sender<()>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl EditorService {
    fn start(live: &Arc<Live>, hwnd: isize, owner: isize) -> Result<Self> {
        use std::sync::mpsc::{channel, RecvTimeoutError};
        use std::time::{Duration, Instant};
        const TICK: Duration = Duration::from_millis(15);
        const EDIT: Duration = Duration::from_millis(100);
        // Steinberg::Vst::RestartFlags (raw bits on the isolation protocol).
        const IO_CHANGED: i32 = 2;
        const LATENCY_CHANGED: i32 = 8;
        const PARAM_TITLES_CHANGED: i32 = 16;

        let (stop, rx) = channel();
        let changes = Arc::new(Mutex::new(EditorChanges::default()));
        let latest = changes.clone();
        let live = live.clone();
        let worker = std::thread::Builder::new()
            .name("vst3-editor".into())
            .spawn(move || {
                let mut last_edit = Instant::now();
                let mut names = std::collections::HashMap::new();
                let mut above = Above { owner, window: hwnd, last: 0, place: None };
                while !live.offline.load(Relaxed) {
                    let start = Instant::now();
                    if hwnd != 0 && unsafe { IsWindow(hwnd) == 0 } {
                        break;
                    }
                    above.tend();
                    let hidden =
                        hwnd != 0 && unsafe { IsIconic(hwnd) != 0 || IsWindowVisible(hwnd) == 0 };
                    if let Ok(mut control) = live.control.try_lock() {
                        let flags = match control.service() {
                            Ok(flags) => flags,
                            Err(_) if control.isolation_pid().is_none() => break,
                            Err(_) => 0,
                        };
                        if flags & (IO_CHANGED | LATENCY_CHANGED) != 0 {
                            if let Ok(samples) = control.latency_samples() {
                                latest.lock().unwrap().latency = Some(samples);
                            }
                        }
                        if flags & PARAM_TITLES_CHANGED != 0 {
                            names.clear();
                        }
                        if last_edit.elapsed() >= EDIT {
                            last_edit = start;
                            if let Some((id, value)) = control.last_edit() {
                                if names.is_empty() {
                                    if let Ok(params) = control.get_parameters() {
                                        names.extend(
                                            params
                                                .into_iter()
                                                .filter(|p| !p.is_read_only)
                                                .map(|p| (p.id, p.name)),
                                        );
                                    }
                                }
                                if let Some(name) = names.get(&id) {
                                    latest.lock().unwrap().edit = Some((id, name.clone(), value));
                                }
                            }
                        }
                    }
                    // Never accumulate overdue ticks during a modal dialog or expensive repaint.
                    let period = if hidden { EDIT } else { TICK };
                    let wait = period
                        .saturating_sub(start.elapsed())
                        .max(Duration::from_millis(1));
                    if rx.recv_timeout(wait) != Err(RecvTimeoutError::Timeout) {
                        break;
                    }
                }
            })
            .map_err(err)?;
        Ok(Self {
            changes,
            stop: Some(stop),
            worker: Some(worker),
        })
    }

    fn stop(&mut self) {
        self.stop.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub struct Editor(pub Arc<Live>, EditorFocus, EditorService);
struct EditorFocus {
    owner: isize,
    window: isize,
    active: bool,
}
impl EditorFocus {
    fn poll(&mut self) {
        if self.window == 0 {
            return;
        }
        unsafe {
            let front = GetForegroundWindow();
            if IsWindow(self.window) != 0 && IsWindowVisible(self.window) != 0 {
                self.active = front == self.window;
                return;
            }
            // Windows also hides owned dialogs when the user minimizes the DAW.
            if IsWindow(self.window) != 0 && IsIconic(self.owner) != 0 {
                return;
            }
            self.window = 0;
            if self.active && IsWindow(self.owner) != 0 {
                if IsIconic(self.owner) != 0 {
                    ShowWindow(self.owner, 9);
                }
                SetForegroundWindow(self.owner);
            }
        }
    }
}
impl Editor {
    #[cfg(test)]
    pub fn open(live: Arc<Live>) -> Result<Self> {
        Self::open_over(live, active_window())
    }
    // Takes as long as the plug-in needs to draw itself, so not on the thread of the window.
    pub fn open_over(live: Arc<Live>, owner: isize) -> Result<Self> {
        let mut focus = EditorFocus {
            owner,
            window: 0,
            active: true,
        };
        {
            let mut p = live.control.lock().map_err(err)?;
            if p.isolation_pid().is_none() {
                return Err("Editor requires an isolated process".into());
            }
            p.open_editor()?;
            if let Some(pid) = p.isolation_pid() {
                focus.window = editor_window(pid);
                if focus.window != 0 {
                    present(focus.window, owner);
                }
            }
        }
        let service = match EditorService::start(&live, focus.window, owner) {
            Ok(service) => service,
            Err(e) => {
                if let Ok(mut p) = live.control.lock() {
                    let _ = p.close_editor();
                }
                return Err(e);
            }
        };
        Ok(Self(live, focus, service))
    }
    pub fn raise(&self, live: &Arc<Live>) -> bool {
        if !Arc::ptr_eq(&self.0, live) || self.1.window == 0 {
            return false;
        }
        let h = self.1.window;
        if unsafe { IsWindowVisible(h) } == 0 {
            return false;
        }
        unsafe {
            if IsIconic(h) != 0 {
                ShowWindowAsync(h, 9);
            }
            SetForegroundWindow(h);
        }
        true
    }
    pub fn poll(&mut self) {
        self.1.poll();
        if self.1.window == 0 {
            self.2.stop();
        }
    }
    pub fn changes(&self) -> EditorChanges {
        self.2
            .changes
            .try_lock()
            .map(|mut c| std::mem::take(&mut *c))
            .unwrap_or_default()
    }
}
impl Drop for Editor {
    fn drop(&mut self) {
        self.2.stop();
        if let Ok(mut p) = self.0.control.lock() {
            let _ = p.close_editor();
            self.1.poll();
        }
    }
}

pub type Curves = Vec<(u32, String, Vec<[f32; 2]>)>;

pub fn shell_class(path: &std::path::Path) -> Option<(&std::path::Path, &str)> {
    let parent = path.parent()?;
    let id = parent.file_name()?.to_str()?;
    let shell = parent.parent()?;
    (id.len() == 32
        && id.bytes().all(|b| b.is_ascii_hexdigit())
        && shell.extension()?.eq_ignore_ascii_case("vst3"))
    .then_some((shell, id))
}

#[link(name = "user32")]
extern "system" {
    fn ShowWindowAsync(hwnd: isize, cmd: i32) -> i32;
    fn IsZoomed(hwnd: isize) -> i32;
    fn GetWindowLongPtrW(hwnd: isize, what: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: isize, what: i32, v: isize) -> isize;
    fn GetClassNameW(hwnd: isize, out: *mut u16, n: i32) -> i32;
    fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    fn IsWindow(hwnd: isize) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
    fn GetForegroundWindow() -> isize;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
    fn GetActiveWindow() -> isize;
    fn EnumWindows(callback: unsafe extern "system" fn(isize, isize) -> i32, data: isize) -> i32;
    fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    fn IsWindowVisible(hwnd: isize) -> i32;

    fn GetWindowRect(hwnd: isize, rect: *mut [i32; 4]) -> i32;
}
// Plug-ins are not made for the whole screen. Their windows can be sized by hand, but the
// button for it is gone, and with it the double click on the title and the edge of the screen.
fn never_whole(h: isize) {
    const STYLE: i32 = -16;
    const WHOLE_BUTTON: isize = 0x10000;
    unsafe {
        let style = GetWindowLongPtrW(h, STYLE);
        if style & WHOLE_BUTTON != 0 {
            SetWindowLongPtrW(h, STYLE, style & !WHOLE_BUTTON);
            // Draws the frame again, and nothing else.
            SetWindowPos(h, 0, 0, 0, 0, 0, 0x4037);
        }
        if IsZoomed(h) != 0 {
            ShowWindowAsync(h, 9);
        }
    }
}
// In front, and in the middle of the program.
fn present(h: isize, owner: isize) {
    never_whole(h);
    unsafe {
        if IsIconic(h) != 0 || IsWindowVisible(h) == 0 {
            ShowWindowAsync(h, 9);
        }
        let mut r = [0; 4];
        let mut o = [0; 4];
        if owner != 0
            && GetWindowRect(owner, &mut o) != 0
            && GetWindowRect(h, &mut r) != 0
        {
            let x = o[0] + ((o[2] - o[0] - r[2] + r[0]) / 2).max(0);
            let y = o[1] + ((o[3] - o[1] - r[3] + r[1]) / 2).max(0);
            SetWindowPos(h, 0, x, y, 0, 0, 0x4001);
        }
        SetForegroundWindow(h);
    }
}
fn is_editor_window(hwnd: isize) -> bool {
    class_of(hwnd) == "VST3PluginWindow"
}
pub fn active_window() -> isize {
    unsafe { GetActiveWindow() }
}
fn editor_window(pid: u32) -> isize {
    struct Pair {
        pid: u32,
        window: isize,
        area: i64,
    }
    unsafe extern "system" fn find(hwnd: isize, data: isize) -> i32 {
        let pair = &mut *(data as *mut Pair);
        let mut p = 0;
        GetWindowThreadProcessId(hwnd, &mut p);
        if p == pair.pid {
            if !is_editor_window(hwnd) {
                return 1;
            }
            let mut r = [0; 4];
            if GetWindowRect(hwnd, &mut r) != 0 {
                let area = (r[2] - r[0]) as i64 * (r[3] - r[1]) as i64;
                if area > pair.area {
                    pair.area = area;
                    pair.window = hwnd;
                }
            }
        }
        1
    }
    let mut pair = Pair {
        pid,
        window: 0,
        area: 8000,
    };
    // EnumWindows calls back synchronously. Keep the helper's editor on its own UI thread.
    unsafe {
        EnumWindows(find, &mut pair as *mut Pair as isize);
    }
    pair.window
}

pub fn snapshot(plug: &mut Control, path: &std::path::Path) -> Result<Vec<u8>> {
    if shell_class(path).is_none() {
        return plug.save_state().map_err(err);
    }
    let state = plug.save_state().unwrap_or_default();
    let params = plug
        .get_parameters()
        .map_err(err)?
        .into_iter()
        .filter(|v| !v.is_read_only && v.value.is_finite())
        .map(|v| (v.id, v.value))
        .collect::<Vec<_>>();
    let mut out = b"RSV3PAR1".to_vec();
    bincode::serialize_into(&mut out, &(state, params)).map_err(err)?;
    Ok(out)
}

// RUSTLE_TEST_EXE is the program itself, and RUSTLE_TEST_PLUGINS are plug-ins, divided by |.
#[test]
#[ignore]
fn a_running_plugin_takes_the_settings_of_another() {
    for path in std::env::var("RUSTLE_TEST_PLUGINS").unwrap().split('|').map(std::path::PathBuf::from) {
        let mut a = Insert::load(&path, 48000, &[]).unwrap();
        let b = Insert::load(&path, 48000, &[]).unwrap();
        let pid = |s: &Insert| s.live.as_ref().unwrap().control.lock().unwrap().isolation_pid();
        let all = |s: &Insert| s.live.as_ref().unwrap().control.lock().unwrap().get_parameters().unwrap();
        let before = all(&a);
        let some: Vec<u32> = before.iter().filter(|p| !p.is_read_only && p.id != 10000002 && p.step_count == 0).map(|p| p.id).take(6).collect();
        for id in &some {
            a.live.as_ref().unwrap().control.lock().unwrap().set_parameter(*id, 0.31).unwrap();
        }
        a.capture().unwrap();
        let (first, t) = (pid(&b), std::time::Instant::now());
        let b = b.take_on(&a.data).unwrap();
        let took = t.elapsed();
        b.live.as_ref().unwrap().settle().unwrap();
        assert_eq!(pid(&b), first);
        let (x, y) = (all(&a), all(&b));
        let far = x.iter().zip(&y).filter(|(p, q)| !p.is_read_only && (p.value - q.value).abs() > 0.002).count();
        let turned = x.iter().zip(&before).filter(|(p, q)| (p.value - q.value).abs() > 0.002).count();
        let t = std::time::Instant::now();
        drop((a, b));
        println!("{}: {} knobs, {turned} turned, {far} differ, taken on in {took:?}, closed in {:?}", path.display(), x.len(), t.elapsed());
        assert!(turned > 0 && far == 0 && t.elapsed().as_millis() < 100);
    }
}
#[test]
fn many_start_side_by_side() {
    use std::sync::atomic::AtomicUsize;
    let (now, most, calls) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0));
    let mut all: Vec<Insert> = (0..12).map(|k| Insert { name: k.to_string(), ..Default::default() }).collect();
    let start = |_: bool, s: &mut Insert| {
        most.fetch_max(now.fetch_add(1, Relaxed) + 1, Relaxed);
        calls.fetch_add(1, Relaxed);
        std::thread::sleep(std::time::Duration::from_millis(20));
        now.fetch_sub(1, Relaxed);
        // One fails once, and one always.
        let again = std::mem::replace(&mut s.wet, 0.5) == 0.5;
        if s.name == "5" || s.name == "7" && !again { Err("no".to_string()) } else { Ok(()) }
    };
    let seen = Mutex::new(vec![]);
    let failed = start_many(all.iter_mut().map(|s| (false, s)).collect(), &start, &|k, n, _| {
        seen.lock().unwrap().push((k, n));
        true
    });
    assert_eq!(failed, [("5".to_string(), "no".to_string())]);
    assert_eq!(*seen.lock().unwrap(), (1..=12).map(|k| (k, 12)).collect::<Vec<_>>());
    assert!(most.load(Relaxed) > 1 && calls.load(Relaxed) == 14);
    // Whoever gives up does not wait for all of them.
    calls.store(0, Relaxed);
    let many: Vec<_> = all.iter_mut().map(|s| (false, s)).collect();
    assert!(start_many(many, &start, &|_, _, _| false).is_empty());
    assert!(calls.load(Relaxed) < 12 || starters() * 2 >= 12);
}
#[test]
fn the_window_of_a_plugin_goes_with_the_program() {
    #[link(name = "user32")]
    extern "system" {
        fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: isize, menu: isize, instance: isize, param: isize) -> isize;
        fn DestroyWindow(w: isize) -> i32;
    }
    unsafe {
        let class = "STATIC\0".encode_utf16().collect::<Vec<_>>();
        let make = |x| CreateWindowExW(0x80, class.as_ptr(), std::ptr::null(), 0x80000000, x, -3000, 40, 40, 0, 0, 0, 0);
        let (owner, window) = (make(-3000), make(-3100));
        ShowWindow(owner, 4);
        ShowWindow(window, 4);
        let at = || {
            let mut r = [0; 4];
            GetWindowRect(window, &mut r);
            [r[0], r[1]]
        };
        let mut above = Above { owner, window, last: 0, place: None };
        above.tend();
        assert_eq!(at(), [-3100, -3000]);
        ShowWindow(owner, 6);
        above.tend();
        above.tend();
        assert_eq!(at(), [-32000, -32000]);
        ShowWindow(owner, 9);
        above.tend();
        assert_eq!(at(), [-3100, -3000]);
        // Another program in front is not covered.
        let front = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(front, &mut pid);
        if front != 0 && pid != std::process::id() {
            assert_eq!(GetWindowLongPtrW(window, -20) & 8, 0);
        }
        DestroyWindow(window);
        DestroyWindow(owner);
    }
}
#[test]
fn closing_editor_restores_minimized_owner_once() {
    #[link(name = "user32")]
    extern "system" {
        fn CreateWindowExW(
            ex: u32,
            class: *const u16,
            name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: isize,
            menu: isize,
            instance: isize,
            param: isize,
        ) -> isize;
        fn DestroyWindow(w: isize) -> i32;
        fn ShowWindow(w: isize, cmd: i32) -> i32;
    }
    unsafe {
        let class = "STATIC\0".encode_utf16().collect::<Vec<_>>();
        let make = |parent| {
            CreateWindowExW(
                0x80,
                class.as_ptr(),
                std::ptr::null(),
                0x80000000,
                -3000,
                -3000,
                40,
                40,
                parent,
                0,
                0,
                0,
            )
        };
        let owner = make(0);
        let window = make(owner);
        assert!(window != 0 && owner != 0);
        ShowWindow(owner, 4);
        ShowWindow(window, 4);
        SetWindowLongPtrW(window, -16, GetWindowLongPtrW(window, -16) | 0x70000);
        never_whole(window);
        assert_eq!(GetWindowLongPtrW(window, -16) & 0x70000, 0x60000);
        let mut focus = EditorFocus {
            owner,
            window,
            active: true,
        };
        ShowWindow(owner, 6);
        focus.poll();
        assert_ne!(IsIconic(owner), 0);
        DestroyWindow(window);
        focus.poll();
        assert_eq!(focus.window, 0);
        assert_eq!(IsIconic(owner), 0);
        ShowWindow(owner, 6);
        focus.poll();
        assert_ne!(IsIconic(owner), 0);
        DestroyWindow(owner);
    }
}

#[test]
#[ignore]
fn reopen_real() {
    #[link(name = "user32")]
    extern "system" {
        fn PostMessageW(h: isize, m: u32, w: usize, l: isize) -> i32;
    }
    let path = std::env::var("RUSTLE_TEST_FX").unwrap();
    let fx = Insert::load(std::path::Path::new(&path), 48000, &[]).unwrap();
    let live = fx.live.unwrap();
    let pid = live.control.lock().unwrap().isolation_pid().unwrap();
    for i in 0..3 {
        println!("opening {i}");
        let mut ed = Editor::open(live.clone()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(650));
        let h = editor_window(pid);
        assert_eq!(ed.1.window, h);
        assert_ne!(unsafe { IsWindowVisible(h) }, 0);
        println!("window {h}");
        assert_ne!(h, 0);
        unsafe {
            PostMessageW(h, 16, 0, 0);
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
        ed.poll();
        assert_eq!(unsafe { IsWindowVisible(h) }, 0);
        drop(ed);
    }
}

// Turns the wheel all over the window of a real plug-in while it plays, and then ends its
// process. Whatever happens there, this side has to go on.
#[test]
#[ignore = "VST3 local"]
fn the_wheel_on_a_real_plugin() {
    #[link(name = "user32")]
    extern "system" {
        fn PostMessageW(h: isize, m: u32, w: usize, l: isize) -> i32;
        fn EnumChildWindows(h: isize, f: unsafe extern "system" fn(isize, isize) -> i32, data: isize) -> i32;
    }
    unsafe extern "system" fn child(h: isize, all: isize) -> i32 {
        (*(all as *mut Vec<isize>)).push(h);
        1
    }
    let path = std::env::var("RUSTLE_TEST_FX").unwrap();
    let fx = Insert::load(std::path::Path::new(&path), 48000, &[]).unwrap();
    let live = fx.live.clone().unwrap();
    let mut ed = Editor::open(live.clone()).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1200));
    let pid = live.control.lock().unwrap().isolation_pid().unwrap();
    let top = editor_window(pid);
    assert_ne!(top, 0);
    let mut all = vec![top];
    let mut r = [0i32; 4];
    unsafe {
        EnumChildWindows(top, child, &mut all as *mut _ as isize);
        GetWindowRect(top, &mut r);
    }
    let mut buf = AudioBuffers::new(2, 2, N, 48000.);
    let mut play = |blocks: usize| {
        for n in 0..blocks {
            let mut f = std::array::from_fn(|i| [((n * N + i) as f32 * 0.05).sin() * 0.3; 2]);
            fx.process(&mut f, &mut buf, 0.);
            assert!(f.iter().flatten().all(|v| v.is_finite()));
        }
    };
    let mut sent = 0;
    for y in 1..12 {
        for x in 1..16 {
            let (dx, dy) = ((r[2] - r[0]) * x / 16, (r[3] - r[1]) * y / 12);
            let at = |x: i32, y: i32| ((y as u16 as isize) << 16) | x as u16 as isize;
            for (k, h) in all.iter().enumerate() {
                let turn = if (x + y) as usize % 2 == k % 2 { 120i16 } else { -120 };
                unsafe {
                    PostMessageW(*h, 0x0200, 0, at(dx, dy));
                    PostMessageW(*h, 0x020A, (turn as u16 as usize) << 16, at(r[0] + dx, r[1] + dy));
                }
                sent += 1;
            }
            play(3);
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        ed.poll();
        let _ = ed.changes();
    }
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert!(!fx.disconnected(), "the plug-in did not survive the wheel");
    let still = std::time::Instant::now();
    live.control.lock().unwrap().get_editor_size().unwrap();
    println!("{}: {sent} turns, answers after {:?}", fx.name, still.elapsed());
    let end = std::process::Command::new("taskkill").args(["/F", "/PID", &pid.to_string()]).output().unwrap();
    assert!(end.status.success());
    std::thread::sleep(std::time::Duration::from_millis(200));
    let start = std::time::Instant::now();
    play(20);
    ed.poll();
    let _ = ed.changes();
    assert!(fx.disconnected());
    drop(ed);
    println!("{}: went on {:?} after its process ended", fx.name, start.elapsed());
    assert!(start.elapsed().as_secs() < 3);
}

// Plays into a real plug-in with its window open, for measuring how the window moves.
#[test]
#[ignore = "VST3 local"]
fn window_moves() {
    let path = std::env::var("RUSTLE_TEST_FX").unwrap();
    let instrument = std::env::var_os("RUSTLE_TEST_INSTRUMENT").is_some();
    let seconds = std::env::var("RUSTLE_TEST_SECONDS")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(14.)
        .clamp(2., 120.);
    let fx = Insert::load_role(std::path::Path::new(&path), 48000, &[], instrument).unwrap();
    let live = fx.live.clone().unwrap();
    live.control
        .lock()
        .unwrap()
        .set_transport_state(
            vst3_host::transport::TransportState::default()
                .with_playing(true)
                .with_tempo(Some(120.)),
        )
        .unwrap();
    let _ed = Editor::open(live.clone()).unwrap();
    let pid = live.control.lock().unwrap().isolation_pid().unwrap();
    println!("window {}", editor_window(pid));
    let mut buf = AudioBuffers::new(2, 2, N, 48000.);
    let start = std::time::Instant::now();
    let mut n = 0usize;
    let mut energy = 0f64;
    let mut times = Vec::new();
    let (mut a, mut seed) = (0f32, 1u32);
    while start.elapsed().as_secs_f32() < seconds {
        if instrument && n % 64 == 0 {
            use vst3_host::midi::MidiChannel::Ch1;
            let mut audio = live.audio.lock().unwrap();
            let key = |n: usize| 48 + ((n / 64 * 5) % 24) as u8;
            if n > 0 {
                audio.send_midi_note_off(key(n - 64), Ch1).unwrap();
            }
            audio.send_midi_note(key(n), 100, Ch1).unwrap();
        }
        let mut f = std::array::from_fn(|i| {
            let t = (n * N + i) as f32 / 48000.;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            a += std::f32::consts::TAU * (200. + 3000. * (t * 2.).sin().abs()) / 48000.;
            [a.sin() * 0.3 * (t * 6.).sin().abs() + (seed >> 16) as f32 / 65536. * 0.02; 2]
        });
        if instrument {
            f.fill([0.; 2]);
        }
        let t = std::time::Instant::now();
        fx.process(&mut f, &mut buf, 0.);
        times.push(t.elapsed().as_micros());
        energy += f.iter().flatten().map(|x| (*x as f64).powi(2)).sum::<f64>();
        n += 1;
        let due = std::time::Duration::from_secs_f64((n * N) as f64 / 48000.);
        std::thread::sleep(due.saturating_sub(start.elapsed()));
    }
    times.sort_unstable();
    let late = times
        .iter()
        .filter(|&&us| us > (N as u128 * 1_000_000) / 48000)
        .count();
    let errors = fx.errors.load(Relaxed);
    println!("{} blocks {n} errors {errors} median {} us p99 {} us worst {} us late {late} energy {energy:.3}",
        fx.name, times[n/2], times[n*99/100], times[n-1]);
    assert_eq!(errors, 0);
    assert!(energy.is_finite() && energy > 0.);
    assert!(!fx.disconnected());
}

#[test]
#[ignore = "VST3 local"]
fn audio_runs_while_editor_control_is_busy() {
    let path = std::env::var("RUSTLE_TEST_FX").unwrap();
    let fx = Insert::load(std::path::Path::new(&path), 48000, &[]).unwrap();
    let _held = fx.live.as_ref().unwrap().control.lock().unwrap();
    let mut buf = AudioBuffers::new(2, 2, N, 48000.);
    for _ in 0..64 {
        let mut block = [[0.1; 2]; N];
        fx.process(&mut block, &mut buf, 0.);
    }
    assert_eq!(fx.errors.load(Relaxed), 0);
}
// Every control of a plug-in with what it shows, to learn how to set it.
#[test]
#[ignore]
fn list_controls() {
    let path = std::env::var("RUSTLE_TEST_FX").unwrap();
    let fx = Insert::load(path.as_ref(), 48000, &[]).unwrap();
    let mut plug = fx.live.as_ref().unwrap().control.lock().unwrap();
    println!("== {} / {}", plug.info.vendor, plug.info.name);
    for p in plug.get_parameters().unwrap().iter().take(140) {
        let texts: Vec<_> = [0., 0.3, 0.5, 0.7, 1.].iter().map(|v| plug.format_parameter(p.id, *v).unwrap_or_default()).collect();
        println!("{} | {} | {:.3} | {} {} | {}", p.id, p.name, p.value, p.unit, p.step_count, texts.join(" ; "));
    }
}
// What a knob is set to has to be in the saved state at once, also while nothing plays.
#[cfg(test)]
pub fn kept(path: &std::path::Path, name: &str, to: f64) -> (f64, f64, f64) {
    let mut fx = Insert::load(path, 48000, &[]).unwrap();
    let knob = |fx: &Insert| {
        let live = fx.live.clone().unwrap();
        let all = live.control.lock().unwrap().get_parameters().unwrap();
        all.iter().find(|p| p.name == name).map(|p| (p.id, p.value)).unwrap()
    };
    let hear = |fx: &Insert| {
        let (mut buf, mut top) = (AudioBuffers::new(2, 2, N, 48000.), 0f32);
        for b in 0..300 {
            let mut block: [Frame; N] = std::array::from_fn(|i| [0.05 * (((b * N + i) as f32) * 0.06).sin(); 2]);
            fx.process(&mut block, &mut buf, 0.);
            if b > 200 {
                top = block.iter().fold(top, |a, f| a.max(f[0].abs()));
            }
        }
        top as f64
    };
    let (id, _) = knob(&fx);
    let live = fx.live.clone().unwrap();
    live.control.lock().unwrap().set_parameter(id, to).unwrap();
    fx.capture().unwrap();
    let again = Insert::load(path, 48000, &fx.data).unwrap();
    (knob(&again).1, hear(&again), hear(&fx))
}
#[test]
#[ignore]
fn a_knob_is_kept_while_nothing_plays() {
    let (v, a, b) = kept(std::env::var("RUSTLE_TEST_FX").unwrap().as_ref(), &std::env::var("RUSTLE_TEST_KNOB").unwrap(), 0.3);
    println!("knob {v:.3} copy {a:.4} original {b:.4}");
    // Echoes that move on by themselves never come out quite the same.
    assert!((v - 0.3).abs() < 0.02 && (a / b - 1.).abs() < 0.1, "knob {v:.3} copy {a:.4} original {b:.4}");
}
