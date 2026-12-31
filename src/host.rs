use crate::project::{err, Frame, Result};
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicU32, Ordering::Relaxed},
    Arc, Mutex,
};
use vst3_host::{AudioBuffers, Plugin, Vst3Host};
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
    pub live: Option<Arc<Mutex<Plugin>>>,
    #[serde(skip)]
    pub errors: Arc<AtomicU32>,
    #[serde(skip)]
    pub offline: Arc<std::sync::atomic::AtomicBool>,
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
    pub fn lag(&self, hz: u32) -> usize {
        if !self.enabled || self.wet <= 0. {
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
        let builder = Vst3Host::builder()
            .sample_rate(hz as f64)
            .block_size(N)
            .with_process_isolation(true)
            .self_hosted_helper();
        #[cfg(test)]
        let builder = builder.self_hosted_helper_executable(
            std::env::var("RUSTLE_TEST_EXE").unwrap(),
            [vst3_host::process_isolation::DEFAULT_SELF_HOSTED_HELPER_ARG],
        );
        let mut host = builder
            .with_realtime_ipc(true)
            // One late block is only a click, but passing this limit ends the plugin's process.
            // Large synthesizers need far more than one block when they load a sound.
            .realtime_ipc_deadline(block_limit())
            .response_timeout(std::time::Duration::from_secs(20))
            .slow_command_timeout(std::time::Duration::from_secs(60))
            .build()
            .map_err(err)?;
        let mut plug = if let Some((shell, id)) = shell_class(path) {
            host.load_plugin_class(shell, id)
        } else {
            host.load_plugin(path)
        }
        .map_err(err)?;
        if plug.isolation_pid().is_none() {
            return Err("No helper process".into());
        }
        if instrument {
            // Some synthesizers also take audio, for a sidechain or as an oscillator.
            let declared = plug.info().audio_inputs == 0
                || plug.info().category.contains("Instrument")
                || crate::catalog::is_instrument(path);
            if !declared
                || plug.info().audio_outputs < 1
                || plug
                    .event_bus_layout()
                    .map_err(err)?
                    .active_inputs()
                    .next()
                    .is_none()
            {
                return Err(
                    "This plugin is an effect, not an instrument. Add it in the mixer.".into(),
                );
            }
        } else if plug.info().audio_inputs == 0 || plug.info().audio_outputs < 1 {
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
            plug.process_audio(&mut silent).map_err(err)?;

            for (id, value) in params {
                // The WaveShell program selector resets the individual controls.
                if id != 10000002 && (0.0..=1.).contains(&value) {
                    plug.set_parameter(id, value).map_err(err)?;
                }
            }
        }
        let latency = plug.latency_samples();
        let name = plug.info().name.clone();
        let vendor = plug.info().vendor.clone();
        let state = snapshot(&mut plug, path).unwrap_or_else(|_| data.to_vec());
        if plug.isolation_pid().is_none() {
            return Err(
                "Plugin stopped during initialization. Try loading it with playback stopped."
                    .into(),
            );
        }
        Ok(Self {
            baseline: plug
                .get_parameters()
                .unwrap_or_default()
                .into_iter()
                .filter(|p| !p.is_read_only)
                .map(|p| (p.id, p.value as f32))
                .collect(),
            curves: vec![],
            path: path.to_owned(),
            name,
            vendor,
            wet: 1.,
            enabled: true,
            live: Some(Arc::new(Mutex::new(plug))),
            errors: Arc::default(),
            offline: Arc::default(),
            data: state,
            latency,
            scope: Arc::default(),
        })
    }
    pub fn disconnected(&self) -> bool {
        if self.native().is_some() {
            return false;
        }
        if self.offline.load(Relaxed) {
            return true;
        }
        self.live.as_ref().is_none_or(|live| match live.try_lock() {
            Ok(p) => !p.isolation_pid().is_some_and(running),
            Err(std::sync::TryLockError::Poisoned(_)) => true,
            Err(_) => false,
        })
    }
    pub fn capture(&mut self) -> Result<()> {
        if let Some(p) = &self.live {
            let mut plug = p.lock().map_err(err)?;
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
        if self.offline.load(Relaxed) || !self.enabled || self.wet == 0. {
            return;
        }
        let Some(live) = &self.live else { return };
        // The window reads a plugin for a moment at a time. Wait that out instead of
        // dropping the block, but never long enough to miss the deadline.
        let start = std::time::Instant::now();
        let mut plug = loop {
            match live.try_lock() {
                Ok(plug) => break plug,
                Err(_) if start.elapsed().as_micros() < 1500 => std::thread::yield_now(),
                Err(_) => {
                    self.errors.fetch_add(1, Relaxed);
                    return;
                }
            }
        };
        self.automate(&mut plug, pos);
        for k in 0..2 {
            for i in 0..N {
                buf.inputs[k][i] = frames[i][k];
                buf.outputs[k][i] = 0.;
            }
        }
        if plug.process_audio(buf).is_err() {
            if plug.isolation_pid().is_none() {
                self.offline.store(true, Relaxed);
            }
            self.errors.fetch_add(1, Relaxed);
            return;
        }
        for i in 0..N {
            for k in 0..2 {
                let v = buf.outputs[k][i];
                if v.is_finite() {
                    frames[i][k] += (v - frames[i][k]) * self.wet
                }
            }
        }
    }
    // Send the automation value at this position to the plugin.
    pub fn automate(&self, plug: &mut Plugin, pos: f32) {
        for (id, _, points) in &self.curves {
            if points.is_empty() {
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
    let pl = fx.live.as_ref().unwrap().lock().map_err(err)?;
    let params = pl.get_parameters().map_err(err)?;
    Ok(format!("{} / {} · {} params · {} state bytes · latency {} · energy {} diff {} errors {} · editor {}",fx.vendor,fx.name,params.len(),fx.data.len(),fx.latency,energy,diff,fx.errors.load(Relaxed),pl.has_editor()))
}

fn block_limit() -> std::time::Duration {
    #[cfg(test)]
    if let Ok(us) = std::env::var("RUSTLE_TEST_LIMIT") {
        return std::time::Duration::from_micros(us.parse().unwrap());
    }
    std::time::Duration::from_millis(500)
}

pub struct Editor(pub Arc<Mutex<Plugin>>, EditorFocus);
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
    pub fn open(live: Arc<Mutex<Plugin>>) -> Result<Self> {
        #[link(name = "user32")]
        extern "system" {
            fn GetDesktopWindow() -> *mut std::ffi::c_void;
        }
        let owner = unsafe { GetActiveWindow() };
        let mut focus = EditorFocus {
            owner,
            window: 0,
            active: true,
        };
        {
            let mut p = live.lock().map_err(err)?;
            if p.isolation_pid().is_none() {
                return Err("Editor requires an isolated process".into());
            }
            // The helper creates its own HWND and ignores the parent. Never create a second host window.
            let parent = unsafe { vst3_host::WindowHandle::from_raw(GetDesktopWindow()) };

            p.open_editor(parent).map_err(err)?;
            if let Some(pid) = p.isolation_pid() {
                let fab = p.info().vendor.to_ascii_lowercase().contains("fabfilter")
                    || p.info().name.to_ascii_lowercase().contains("fabfilter");
                focus.window = editor_window(pid);
                if focus.window != 0 {
                    present(focus.window, owner, fab);
                }
            }
        }
        Ok(Self(live, focus))
    }
    pub fn raise(&self, live: &Arc<Mutex<Plugin>>) -> bool {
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
    }
}
impl Drop for Editor {
    fn drop(&mut self) {
        if let Ok(mut p) = self.0.lock() {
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
    fn GetClassNameW(hwnd: isize, out: *mut u16, n: i32) -> i32;
    fn MonitorFromWindow(hwnd: isize, flags: u32) -> isize;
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
fn present(h: isize, owner: isize, fab: bool) {
    unsafe {
        if IsIconic(h) != 0 || IsWindowVisible(h) == 0 {
            ShowWindowAsync(h, 9);
        }
        let mut r = [0; 4];
        let mut o = [0; 4];
        if owner != 0
            && GetWindowRect(owner, &mut o) != 0
            && GetWindowRect(h, &mut r) != 0
            && (fab || MonitorFromWindow(h, 0) == 0)
        {
            let x = o[0] + ((o[2] - o[0] - r[2] + r[0]) / 2).max(0);
            let y = o[1] + ((o[3] - o[1] - r[3] + r[1]) / 2).max(0);
            SetWindowPos(h, 0, x, y, 0, 0, 0x4001);
        }
        SetForegroundWindow(h);
    }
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
            let mut class = [0u16; 64];
            let n = GetClassNameW(hwnd, class.as_mut_ptr(), 64);
            if !class[..n.max(0) as usize]
                .iter()
                .copied()
                .eq("VST3PluginWindow".encode_utf16())
            {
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

pub fn snapshot(plug: &mut Plugin, path: &std::path::Path) -> Result<Vec<u8>> {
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
    let pid = live.lock().unwrap().isolation_pid().unwrap();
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

// Plays into a real plug-in with its window open, for measuring how the window moves.
#[test]
#[ignore = "VST3 local"]
fn window_moves() {
    let path = std::env::var("RUSTLE_TEST_FX").unwrap();
    let fx = Insert::load(std::path::Path::new(&path), 48000, &[]).unwrap();
    let live = fx.live.clone().unwrap();
    let _ed = Editor::open(live.clone()).unwrap();
    let pid = live.lock().unwrap().isolation_pid().unwrap();
    println!("window {}", editor_window(pid));
    let mut buf = AudioBuffers::new(2, 2, N, 48000.);
    let start = std::time::Instant::now();
    let (mut n, mut worst) = (0usize, 0.);
    let (mut a, mut seed) = (0f32, 1u32);
    while start.elapsed().as_secs_f32() < 14. {
        let mut f = std::array::from_fn(|i| {
            let t = (n * N + i) as f32 / 48000.;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            a += std::f32::consts::TAU * (200. + 3000. * (t * 2.).sin().abs()) / 48000.;
            [a.sin() * 0.3 * (t * 6.).sin().abs() + (seed >> 16) as f32 / 65536. * 0.02; 2]
        });
        let t = std::time::Instant::now();
        fx.process(&mut f, &mut buf, 0.);
        worst = f32::max(worst, t.elapsed().as_secs_f32() * 1000.);
        n += 1;
        let due = std::time::Duration::from_secs_f64((n * N) as f64 / 48000.);
        std::thread::sleep(due.saturating_sub(start.elapsed()));
    }
    println!("blocks {n} errors {} worst {worst:.2} ms", fx.errors.load(Relaxed));
}
