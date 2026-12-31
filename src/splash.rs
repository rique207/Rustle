// Transparent, nonactivating startup window, destroyed by the UI thread.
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
    fn GetSystemMetrics(i: i32) -> i32;
    fn UpdateLayeredWindow(
        h: isize,
        dc: isize,
        at: *const i32,
        size: *const i32,
        src: isize,
        origin: *const i32,
        key: u32,
        blend: *const u8,
        flags: u32,
    ) -> i32;
    fn ShowWindow(h: isize, cmd: i32) -> i32;

    fn DestroyWindow(h: isize) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: isize) -> isize;
    fn CreateDIBSection(
        dc: isize,
        info: *const u32,
        usage: u32,
        bits: *mut *mut u8,
        section: isize,
        offset: u32,
    ) -> isize;
    fn SelectObject(dc: isize, obj: isize) -> isize;
    fn DeleteObject(obj: isize) -> i32;
    fn DeleteDC(dc: isize) -> i32;
}
#[link(name = "winmm")]
extern "system" {
    fn PlaySoundW(data: *const u8, module: isize, flags: u32) -> i32;
}
pub fn crab() -> Vec<u8> {
    let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/crab.png"));
    let mut decoder = png::Decoder::new(&bytes[..]).read_info().unwrap();
    let mut rgba = vec![0; 64 * 64 * 4];
    decoder.next_frame(&mut rgba).unwrap();
    rgba
}
pub struct Splash(isize);
impl Splash {
    pub fn start() -> Self {
        if cfg!(any(test, feature = "png")) {
            return Self(0);
        }
        unsafe {
            let class = "STATIC\0".encode_utf16().collect::<Vec<_>>();
            let d = 128;
            let at = [(GetSystemMetrics(0) - d) / 2, (GetSystemMetrics(1) - d) / 2];
            let h = CreateWindowExW(
                0x08080080,
                class.as_ptr(),
                std::ptr::null(),
                0x80000000,
                at[0],
                at[1],
                d,
                d,
                0,
                0,
                0,
                0,
            );
            if h == 0 {
                return Self(0);
            }
            let dc = CreateCompatibleDC(0);
            let info = [40, 128, 128, 0x200001, 0, 0, 0, 0, 0, 0];
            let mut ptr = std::ptr::null_mut();
            let bitmap = CreateDIBSection(dc, info.as_ptr(), 0, &mut ptr, 0, 0);
            if bitmap != 0 && !ptr.is_null() {
                let icon = crab();
                let pixels = std::slice::from_raw_parts_mut(ptr, 128 * 128 * 4);
                for (i, p) in pixels.chunks_exact_mut(4).enumerate() {
                    let j = ((63 - i / 256) * 64 + (i % 128) / 2) * 4;
                    p.copy_from_slice(&[icon[j + 2], icon[j + 1], icon[j], icon[j + 3]]);
                }
                let prev = SelectObject(dc, bitmap);
                let start = std::time::Instant::now();
                let mut played = false;
                loop {
                    let t = start.elapsed().as_secs_f32();
                    if t >= 3. {
                        break;
                    }
                    if !played && t >= 1.64 {
                        played = true;
                        PlaySoundW(include_bytes!("../startup.wav").as_ptr(), 0, 0x0007);
                    }
                    let alpha = (255. * (t / 0.18).min(1.).min((3. - t) / 0.24)) as u8;
                    let origin = [at[0], at[1] - (5. * (t * 4.4).sin()) as i32];
                    UpdateLayeredWindow(
                        h,
                        0,
                        origin.as_ptr(),
                        [d, d].as_ptr(),
                        dc,
                        [0, 0].as_ptr(),
                        0,
                        [0, 0, alpha, 1].as_ptr(),
                        2,
                    );
                    ShowWindow(h, 4);
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                SelectObject(dc, prev);
                DeleteObject(bitmap);
            }
            DeleteDC(dc);
            Self(h)
        }
    }
}
impl Drop for Splash {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                DestroyWindow(self.0);
            }
        }
    }
}
