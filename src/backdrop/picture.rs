// Reads pictures with the codecs of Windows: jpg, png, bmp, webp, gif, tiff and more.
use super::{folder, luma, Canvas};
use eframe::egui::epaint::Hsva;
use std::{ffi::c_void, fs, os::windows::ffi::OsStrExt, path::Path, ptr::null_mut};

pub const KINDS: [&str; 5] = ["jpg", "jpeg", "png", "bmp", "webp"];
pub const UNREADABLE: &str = "This file cannot be read as a picture.";
const MISSING: &str = "The picture is missing. Choose it again.";

type Com = *mut c_void;
#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
// 24 bits per pixel, red first.
const RGB: Guid = Guid(0x6fddc324, 0x4e03, 0x4bfe, [0xb1, 0x85, 0x3d, 0x77, 0x76, 0x8d, 0xc9, 0x0d]);
#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: Com, model: u32) -> i32;
    fn CoCreateInstance(class: *const Guid, outer: Com, context: u32, id: *const Guid, out: *mut Com) -> i32;
}
// Method number `n` of a COM object.
macro_rules! call {
    ($o:expr, $n:expr, ($($t:ty),*), $($a:expr),*) => {{
        let table = *($o.0 as *const *const Com);
        let f: unsafe extern "system" fn(Com $(, $t)*) -> i32 = std::mem::transmute(*table.add($n));
        f($o.0 $(, $a)*)
    }};
}
struct Object(Com);
impl Drop for Object {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { call!(self, 2, (), ) };
        }
    }
}
fn ok(code: i32) -> Option<()> {
    (code >= 0).then_some(())
}
unsafe fn read(path: &Path, longest: usize) -> Option<Canvas> {
    let class = Guid(0xcacaf262, 0x9370, 0x4615, [0xa1, 0x3b, 0x9f, 0x55, 0x39, 0xda, 0x4c, 0x0a]);
    let id = Guid(0xec5ec8a9, 0xc395, 0x4314, [0x9c, 0x77, 0x54, 0xd7, 0xa9, 0x35, 0xff, 0x70]);
    // Fails harmlessly where the thread is already set up in another way.
    CoInitializeEx(null_mut(), 0);
    let mut factory = Object(null_mut());
    ok(CoCreateInstance(&class, null_mut(), 1, &id, &mut factory.0))?;
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut decoder = Object(null_mut());
    ok(call!(factory, 3, (*const u16, Com, u32, u32, *mut Com), name.as_ptr(), null_mut(), 0x8000_0000, 0, &mut decoder.0))?;
    let mut frame = Object(null_mut());
    ok(call!(decoder, 13, (u32, *mut Com), 0, &mut frame.0))?;
    let (mut w, mut h) = (0u32, 0u32);
    ok(call!(frame, 3, (*mut u32, *mut u32), &mut w, &mut h))?;
    if w == 0 || h == 0 || w as u64 * h as u64 > 400_000_000 {
        return None;
    }
    let turn = turned(&frame);
    let k = (longest as f32 / w.max(h) as f32).min(1.);
    let (sw, sh) = (((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1));
    let mut scaler = Object(null_mut());
    ok(call!(factory, 11, (*mut Com), &mut scaler.0))?;
    // 3 averages all pixels that become one.
    ok(call!(scaler, 8, (Com, u32, u32, u32), frame.0, sw, sh, 3))?;
    let mut plain = Object(null_mut());
    ok(call!(factory, 10, (*mut Com), &mut plain.0))?;
    ok(call!(plain, 8, (Com, *const Guid, u32, Com, f64, u32), scaler.0, &RGB, 0, null_mut(), 0., 0))?;
    let mut data = vec![0u8; sw as usize * sh as usize * 3];
    ok(call!(plain, 7, (Com, u32, u32, *mut u8), null_mut(), sw * 3, data.len() as u32, data.as_mut_ptr()))?;
    let (w, h) = (sw as usize, sh as usize);
    let get = |x: usize, y: usize| {
        let p = &data[(y * w + x) * 3..][..3];
        [p[0], p[1], p[2]].map(|v| v as f32 / 255.)
    };
    Some(match turn {
        3 => Canvas::draw(w, h, |x, y| get(w - 1 - x, h - 1 - y)),
        6 => Canvas::draw(h, w, |x, y| get(y, h - 1 - x)),
        8 => Canvas::draw(h, w, |x, y| get(w - 1 - y, x)),
        _ => Canvas::draw(w, h, get),
    })
}
// Phones store photos lying on their side and note how to hold them.
unsafe fn turned(frame: &Object) -> u16 {
    let mut notes = Object(null_mut());
    if call!(frame, 8, (*mut Com), &mut notes.0) < 0 {
        return 1;
    }
    for at in ["/app1/ifd/{ushort=274}\0", "/ifd/{ushort=274}\0"] {
        let at: Vec<u16> = at.encode_utf16().collect();
        // A PROPVARIANT: its type (18 is a 16 bit number) and, 8 bytes later, the value.
        let mut value = [0u64; 3];
        if call!(notes, 5, (*const u16, *mut u64), at.as_ptr(), value.as_mut_ptr()) >= 0 && value[0] as u16 == 18 {
            return value[1] as u16;
        }
    }
    1
}
pub fn load(path: &Path, longest: usize) -> Result<Canvas, String> {
    if !path.is_file() {
        return Err(MISSING.into());
    }
    unsafe { read(path, longest) }.ok_or_else(|| UNREADABLE.into())
}
pub fn is_picture(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| KINDS.contains(&e.to_lowercase().as_str()))
}
// What a small version of a picture tells about it.
pub struct Facts {
    pub light: f32,
    // Share of strong edges: 0 is a clear sky, 1 is a wall of leaves.
    pub busy: f32,
    pub mean: [u8; 3],
    // The strongest color in it, unless it is grey.
    pub accent: Option<[u8; 3]>,
}
pub fn facts(c: &Canvas) -> Facts {
    let n = c.px.len() as f32;
    let (mut mean, mut light, mut busy) = ([0f32; 3], 0., 0.);
    let mut hues = [[0f32; 4]; 18];
    for y in 0..c.h {
        for x in 0..c.w {
            let p = c.px[y * c.w + x];
            (0..3).for_each(|k| mean[k] += p[k] / n);
            let l = luma(p).powf(1. / 2.2);
            light += l / n;
            let near = |x: usize, y: usize| (luma(c.px[y.min(c.h - 1) * c.w + x.min(c.w - 1)]).powf(1. / 2.2) - l).abs();
            busy += (near(x + 1, y) + near(x, y + 1)) / n;
            let h = Hsva::from_rgb(p);
            if h.s > 0.3 && h.v > 0.25 {
                let k = h.s * h.s * h.v;
                let b = &mut hues[(h.h * 18.) as usize % 18];
                (0..3).for_each(|i| b[i] += p[i] * k);
                b[3] += k;
            }
        }
    }
    let best = hues.into_iter().max_by(|a, b| a[3].total_cmp(&b[3])).unwrap();
    let to = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    Facts {
        light,
        busy: (busy * 6.).min(1.),
        mean: mean.map(to),
        accent: (best[3] > n * 0.004).then(|| [0, 1, 2].map(|i| to(best[i] / best[3]))),
    }
}
// Keeps a copy, so that the background survives when the original is moved. Returns its name.
pub fn adopt(path: &Path) -> Result<String, String> {
    load(path, 64)?;
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let sum = bytes.iter().fold(0xcbf29ce484222325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3));
    let kind = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let name = format!("{sum:016x}.{kind}");
    fs::create_dir_all(folder()).map_err(|e| e.to_string())?;
    let to = folder().join(&name);
    if to != path {
        fs::write(to, bytes).map_err(|e| format!("The picture could not be stored: {e}"))?;
    }
    Ok(name)
}
