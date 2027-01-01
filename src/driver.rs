//! Windows audio backends. CPAL handles WASAPI. Optional local PortAudio
//! provides native ASIO, DirectSound and Windows MME (waveOut/waveIn).
use crate::project::{err, Result};
use std::{
    ffi::{c_char, c_void, CStr},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    thread,
};
pub const NAMES: [&str; 5] = ["WASAPI", "ASIO", "DirectSound", "WaveOut", "Dummy Audio"];
type Render = Box<dyn FnMut(&mut [f32]) + Send>;
type Capture = Box<dyn FnMut(&[f32]) + Send>;
// What Automatic tries, from the shortest delay up. Zero is the least the device offers.
// Windows never goes below about 20 ms on its own outputs, so smaller steps would do nothing.
pub fn sizes(driver: usize) -> [u32; 5] {
    if driver == 1 { [0, 256, 512, 1024, 2048] } else { [0, 2048, 3072, 4096, 6144] }
}
type Input = Arc<Mutex<Option<Capture>>>;
#[repr(C)]
struct Device {
    version: i32,
    name: *const c_char,
    host: i32,
    inputs: i32,
    outputs: i32,
    low_in: f64,
    low_out: f64,
    high_in: f64,
    high_out: f64,
    rate: f64,
}
#[repr(C)]
struct Host {
    version: i32,
    kind: i32,
    name: *const c_char,
    count: i32,
    input: i32,
    output: i32,
}
#[repr(C)]
struct Params {
    index: i32,
    channels: i32,
    format: u32,
    latency: f64,
    extra: *mut c_void,
}
type Callback =
    unsafe extern "C" fn(*const f32, *mut f32, u32, *const c_void, u32, *mut c_void) -> i32;
type Action = unsafe extern "C" fn(*mut c_void) -> i32;
struct Api {
    _lib: libloading::Library,
    count: unsafe extern "C" fn() -> i32,
    device: unsafe extern "C" fn(i32) -> *const Device,
    host: unsafe extern "C" fn(i32) -> *const Host,
    error: unsafe extern "C" fn(i32) -> *const c_char,
    open: unsafe extern "C" fn(
        *mut *mut c_void,
        *const Params,
        *const Params,
        f64,
        u32,
        u32,
        Callback,
        *mut c_void,
    ) -> i32,
    start: Action,
    stop: Action,
    close: Action,
}
fn portaudio_path(has_asio: bool, asio: std::path::PathBuf) -> (std::path::PathBuf, &'static str) {
    if has_asio {
        (
            asio,
            "E38618A0CB83A0287BEE3B8BD68A710AE0D34178217EF4FA21ED56F765111943",
        )
    } else {
        (
            asio.with_file_name("libportaudio64bit.dll"),
            "EC080194F01E4095C7FB43DBD7ED05AF922C5B34295056A9FF56782741D65481",
        )
    }
}

impl Api {
    fn check(&self, code: i32) -> Result<()> {
        if code < 0 {
            Err(unsafe { CStr::from_ptr((self.error)(code)) }
                .to_string_lossy()
                .into_owned())
        } else {
            Ok(())
        }
    }
    fn get() -> Result<&'static Api> {
        static API: OnceLock<Result<Api>> = OnceLock::new();
        API.get_or_init(|| unsafe {
            let asio = std::env::current_exe()
                .map_err(err)?
                .with_file_name("libportaudio64bit-asio.dll");
            // Only fall back on absence. A replaced or unreadable ASIO DLL must fail closed.
            let (path, expected) = portaudio_path(asio.try_exists().map_err(err)?, asio);
            use sha2::{Digest, Sha256};
            let digest = format!("{:X}", Sha256::digest(std::fs::read(&path).map_err(err)?));
            if digest != expected {
                return Err("Unrecognized PortAudio library".into());
            }
            let lib = libloading::Library::new(path)
                .map_err(|e| format!("PortAudio unavailable: {e}"))?;
            let init = *lib
                .get::<unsafe extern "C" fn() -> i32>(b"Pa_Initialize")
                .map_err(err)?;
            let api = Api {
                count: *lib.get(b"Pa_GetDeviceCount").map_err(err)?,
                device: *lib.get(b"Pa_GetDeviceInfo").map_err(err)?,
                host: *lib.get(b"Pa_GetHostApiInfo").map_err(err)?,
                error: *lib.get(b"Pa_GetErrorText").map_err(err)?,
                open: *lib.get(b"Pa_OpenStream").map_err(err)?,
                start: *lib.get(b"Pa_StartStream").map_err(err)?,
                stop: *lib.get(b"Pa_StopStream").map_err(err)?,
                close: *lib.get(b"Pa_CloseStream").map_err(err)?,
                _lib: lib,
            };
            api.check(init())?;
            Ok(api)
        })
        .as_ref()
        .map_err(Clone::clone)
    }
}
fn list(driver: usize, input: bool) -> Result<Vec<(i32, String, &'static Device)>> {
    let kind = match driver {
        1 => 3,
        2 => 1,
        3 => 2,
        _ => return Ok(vec![]),
    };
    let api = Api::get()?;
    let mut result = vec![];
    unsafe {
        let n = (api.count)();
        api.check(n)?;
        for i in 0..n {
            let Some(d) = (api.device)(i).as_ref() else {
                continue;
            };
            let Some(h) = (api.host)(d.host).as_ref() else {
                continue;
            };
            if h.kind != kind || (if input { d.inputs } else { d.outputs }) < 1 {
                continue;
            }
            let name = CStr::from_ptr(d.name).to_string_lossy().into_owned();
            let default = if input { h.input } else { h.output };
            result.insert(if i == default { 0 } else { result.len() }, (i, name, d));
        }
    }
    Ok(result)
}
pub fn devices(driver: usize, input: bool) -> Result<Vec<String>> {
    if driver == 0 {
        let mut names = crate::engine::devices(input);
        if input {
            for d in crate::engine::devices(false) {
                if !names.contains(&d) {
                    names.push(d)
                }
            }
        }
        return Ok(names);
    }
    Ok(list(driver, input)?.into_iter().map(|d| d.1).collect())
}
pub struct Plan {
    pub hz: u32,
    pub ch: usize,
    pub name: String,
    out: Option<Params>,
    input: Option<Params>,
    asio: bool,
}
impl Plan {
    pub fn new(driver: usize, name: &str, input: &str) -> Result<Self> {
        if driver == 4 {
            return Ok(Self {
                hz: 48000,
                ch: 2,
                name: "Dummy Audio".into(),
                out: None,
                input: None,
                asio: false,
            });
        }
        let (i, name, d) = list(driver, false)?
            .into_iter()
            .find(|x| name.is_empty() || x.1 == name)
            .ok_or("Output unavailable")?;
        let ch = d.outputs.min(2);
        let out = Params {
            index: i,
            channels: ch,
            format: 1,
            latency: d.low_out,
            extra: std::ptr::null_mut(),
        };
        let input = if input.is_empty() {
            None
        } else {
            let (j, _, dev) = list(driver, true)?
                .into_iter()
                .find(|x| x.1 == input)
                .ok_or("Input unavailable")?;
            if driver == 1 && i != j {
                return Err("ASIO needs the same device for input and output".into());
            }
            Some(Params {
                index: j,
                channels: dev.inputs.min(2),
                format: 1,
                latency: dev.low_in,
                extra: std::ptr::null_mut(),
            })
        };
        Ok(Self {
            hz: d.rate as u32,
            ch: ch as usize,
            name,
            out: Some(out),
            input,
            asio: driver == 1,
        })
    }
    pub fn start(
        self,
        buf: u32,
        mut render: Render,
        health: Arc<crate::engine::State>,
    ) -> Result<Output> {
        let Some(mut out) = self.out else {
            let stop = Arc::new(AtomicBool::new(false));
            let quit = stop.clone();
            let handle = thread::Builder::new()
                .name("Dummy audio".into())
                .spawn(move || {
                    let n = if buf == 0 {
                        256
                    } else {
                        buf.clamp(32, 8192) as usize
                    };
                    let mut data = vec![0.; n * 2];
                    let period = std::time::Duration::from_secs_f64(n as f64 / 48000.);
                    let mut next = std::time::Instant::now();
                    while !quit.load(Ordering::Acquire) {
                        render(&mut data);
                        next += period;
                        thread::sleep(next.saturating_duration_since(std::time::Instant::now()));
                        if next.elapsed() > period {
                            next = std::time::Instant::now()
                        }
                    }
                })
                .map_err(err)?;
            return Ok(Output::Dummy(stop, Some(handle)));
        };
        // Room for two blocks, or a larger buffer would change nothing.
        out.latency = out.latency.max(buf as f64 * 2. / self.hz as f64);
        let api = Api::get()?;
        let mut state = Box::new(State {
            render,
            ch: self.ch,
            inputs: self.input.as_ref().map_or(0, |p| p.channels as usize),
            capture: Default::default(),
            health,
        });
        let mut handle = std::ptr::null_mut();
        unsafe {
            api.check((api.open)(
                &mut handle,
                self.input.as_ref().map_or(std::ptr::null(), |p| p),
                &out,
                self.hz as f64,
                buf,
                0,
                callback,
                (&mut *state as *mut State).cast(),
            ))?;
            let stream = Output::Native(Native {
                api,
                handle,
                inputs: state.inputs,
                asio: self.asio,
                capture: state.capture.clone(),
                _state: state,
            });
            api.check((api.start)(handle))?;
            Ok(stream)
        }
    }
}
struct State {
    health: Arc<crate::engine::State>,
    render: Render,
    ch: usize,
    inputs: usize,
    capture: Input,
}
unsafe extern "C" fn callback(
    input: *const f32,
    out: *mut f32,
    n: u32,
    _time: *const c_void,
    flags: u32,
    data: *mut c_void,
) -> i32 {
    // PortAudio serializes callbacks for each stream. CloseStream joins the callback.
    let Some(state) = data.cast::<State>().as_mut() else {
        return 2;
    };
    // paInputUnderflow, paInputOverflow, paOutputUnderflow, paOutputOverflow.
    // paPrimingOutput (0x10) by itself is normal.
    if flags & 0x0f != 0 {
        state.health.xruns.fetch_add(1, Ordering::Relaxed);
        state.health.errors.fetch_add(1, Ordering::Relaxed);
    }
    if out.is_null() {
        state.health.fault();
        return 2;
    }
    let output = std::slice::from_raw_parts_mut(out, n as usize * state.ch);
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if !input.is_null() && state.inputs > 0 {
            if let Ok(mut guard) = state.capture.try_lock() {
                if let Some(record) = guard.as_mut() {
                    record(std::slice::from_raw_parts(input, n as usize * state.inputs))
                }
            }
        }
        (state.render)(output);
    }))
    .map_or_else(
        |_| {
            state.health.fault();
            output.fill(0.);
            2
        },
        |_| 0,
    )
}
pub struct Native {
    api: &'static Api,
    handle: *mut c_void,
    inputs: usize,
    asio: bool,
    capture: Input,
    _state: Box<State>,
}
impl Drop for Native {
    fn drop(&mut self) {
        unsafe {
            (self.api.stop)(self.handle);
            (self.api.close)(self.handle);
        }
    }
}
#[allow(dead_code)]
pub enum Output {
    Wasapi(cpal::Stream),
    Native(Native),
    Dummy(Arc<AtomicBool>, Option<thread::JoinHandle<()>>),
}
impl Drop for Output {
    fn drop(&mut self) {
        if let Self::Dummy(stop, h) = self {
            stop.store(true, Ordering::Release);
            if let Some(h) = h.take() {
                let _ = h.join();
            }
        }
    }
}
#[allow(dead_code)]
pub enum Recording {
    Wasapi(cpal::Stream),
    Native(Input),
}
impl Drop for Recording {
    fn drop(&mut self) {
        if let Self::Native(slot) = self {
            if let Ok(mut s) = slot.lock() {
                *s = None
            }
        }
    }
}
impl Output {
    pub fn input(&self) -> Result<Option<(usize, Input)>> {
        match self {
            Self::Wasapi(_) => Ok(None),
            Self::Dummy(..) => Err("Dummy Audio has no recording input".into()),
            Self::Native(s) if s.inputs > 0 => Ok(Some((s.inputs, s.capture.clone()))),
            // No microphone was chosen: the one of Windows does.
            Self::Native(s) if !s.asio => Ok(None),
            _ => Err("Choose an input in Audio settings and apply it before recording".into()),
        }
    }
}

#[cfg(test)]
mod callback_tests {
    use super::*;

    #[test]
    fn fallback_stays_in_application_directory_and_changes_pin() {
        let asio = std::path::PathBuf::from("app/libportaudio64bit-asio.dll");
        let (preferred, a) = portaudio_path(true, asio.clone());
        let (fallback, b) = portaudio_path(false, asio.clone());
        assert_eq!(preferred, asio);
        assert_eq!(fallback, std::path::Path::new("app/libportaudio64bit.dll"));
        assert_ne!(a, b);
        assert_eq!((a.len(), b.len()), (64, 64));
    }

    #[test]
    fn synthetic_duplex_and_driver_flags() {
        let mut state = State {
            health: Default::default(),
            render: Box::new(|out| out.fill(0.25)),
            ch: 2,
            inputs: 1,
            capture: Default::default(),
        };
        let heard = Arc::new(AtomicBool::new(false));
        let result = heard.clone();
        *state.capture.lock().unwrap() = Some(Box::new(move |data| {
            result.store(data == [0.1, 0.2], Ordering::Relaxed);
        }));
        let mut out = [0.; 4];
        let input = [0.1, 0.2];
        for flags in [0x10, 0x02 | 0x04] {
            let code = unsafe {
                callback(
                    input.as_ptr(),
                    out.as_mut_ptr(),
                    2,
                    std::ptr::null(),
                    flags,
                    (&mut state as *mut State).cast(),
                )
            };
            assert_eq!(code, 0);
        }
        assert!(heard.load(Ordering::Relaxed));
        assert_eq!(out, [0.25; 4]);
        assert_eq!(state.health.xruns.load(Ordering::Relaxed), 1);
        assert_eq!(state.health.errors.load(Ordering::Relaxed), 1);
    }
}
