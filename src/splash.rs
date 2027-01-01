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
    fn ShowWindowAsync(h: isize, cmd: i32) -> i32;
    fn GetWindowTextW(h: isize, text: *mut u16, n: i32) -> i32;
    fn PeekMessageW(msg: *mut u64, h: isize, from: u32, to: u32, remove: u32) -> i32;
    fn DispatchMessageW(msg: *const u64) -> isize;
    fn SetProcessDpiAwarenessContext(ctx: isize) -> i32;
    fn GetDpiForSystem() -> u32;
    fn EnumThreadWindows(
        thread: u32,
        each: unsafe extern "system" fn(isize, isize) -> i32,
        param: isize,
    ) -> i32;
    fn GetWindowTextLengthW(h: isize) -> i32;
    fn EnumWindows(each: unsafe extern "system" fn(isize, isize) -> i32, param: isize) -> i32;
    fn GetWindowThreadProcessId(h: isize, pid: *mut u32) -> u32;
    fn IsWindowVisible(h: isize) -> i32;
    fn IsIconic(h: isize) -> i32;
    fn SetForegroundWindow(h: isize) -> i32;
    fn GetWindowLongW(h: isize, i: i32) -> i32;
    fn FillRect(dc: isize, rect: *const i32, brush: isize) -> i32;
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
    fn CreateFontW(
        h: i32,
        w: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        out: u32,
        clip: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> isize;
    fn SetTextColor(dc: isize, c: u32) -> u32;
    fn SetBkMode(dc: isize, mode: i32) -> i32;
    fn TextOutW(dc: isize, x: i32, y: i32, text: *const u16, n: i32) -> i32;
    fn GetTextExtentPoint32W(dc: isize, text: *const u16, n: i32, size: *mut i32) -> i32;
    fn GetStockObject(i: i32) -> isize;
}
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(h: isize, what: u32, value: *const i32, size: u32) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
    fn CloseHandle(h: isize) -> i32;
    fn QueryFullProcessImageNameW(h: isize, flags: u32, name: *mut u16, size: *mut u32) -> i32;
    fn CreateMutexW(security: isize, owner: i32, name: *const u16) -> isize;
    fn GetLastError() -> u32;
    fn GetCurrentThreadId() -> u32;
}
#[link(name = "winmm")]
extern "system" {
    fn PlaySoundW(data: *const u8, module: isize, flags: u32) -> i32;
}
use crate::crab::{self, Claw, Color, Map, Pen, Pose, Pt, Sheet, BONE, CARD, INK};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Arc,
    },
    time::{Duration, Instant},
};

// The card before the scale of the screen, the top of its piano keys and one of them.
const WIDE: f32 = 440.;
const HIGH: f32 = 264.;
const GROUND: f32 = 200.;
const KEY: f32 = 40.;
const FIRST: f32 = -3.;
const SINK: f32 = 5.;
// Where the crab comes to stand, and the size of one of its units.
const STAND: f32 = 270.;
const UNIT: f32 = 3.;
// Drawings in a second, as in film. startup.wav is made for these moments: feet land on
// every second drawing up to STOP, and the claw strikes at TAP.
const RATE: f32 = 24.;
const STOP: i32 = 16;
const TAP: i32 = 26;
// The studio may take over from here on.
const END: i32 = 38;

fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
// Values that glide from one drawing to the next one that is named.
fn track<const N: usize>(f: f32, keys: &[(f32, [f32; N])]) -> [f32; N] {
    let i = keys.partition_point(|k| k.0 <= f);
    if i == 0 || i == keys.len() {
        return keys[i.saturating_sub(1)].1;
    }
    let ((a, from), (b, to)) = (keys[i - 1], keys[i]);
    let t = ease((f - a) / (b - a));
    std::array::from_fn(|k| from[k] + (to[k] - from[k]) * t)
}
// The middle of the crab while it runs in from the left. It cannot stop at once.
fn run(f: f32) -> f32 {
    if f < 13. {
        -118. + 8. * f
    } else if f < 17. {
        2.5 - 16.5 * (1. - (f - 13.) / 4.).powi(2)
    } else {
        2.5 * (1. - ease((f - 17.) / 5.))
    }
}
// What hangs loose stays behind, and swings on when the crab stops.
fn loose(f: f32) -> f32 {
    let (mut at, mut speed) = (-2., 0.);
    let steps = 6;
    for k in 0..(f * steps as f32) as i32 {
        let t = k as f32 / steps as f32;
        let v = (run(t + 0.5) - run(t - 0.5), run(t + 1.) - 2. * run(t) + run(t - 1.));
        speed += (-0.9 * v.1 - 0.5 * (at + 0.25 * v.0) - 0.5 * speed) / steps as f32;
        at += speed / steps as f32;
    }
    at
}
// A foot of one of the two groups that take turns: where it is, how high, and since when
// it stands there.
fn step(f: f32, group: i32) -> (f32, f32, f32) {
    let (first, last) = (group * 2, STOP + group * 2);
    let land = (f as i32 - first).div_euclid(4).min((last - first) / 4) * 4 + first;
    let place = |t: i32| if t >= STOP { 0. } else { run(t as f32 + 1.) };
    let since = f - land as f32;
    if since < 2. || land >= last {
        return (place(land), 0., since);
    }
    let (a, b, t) = (place(land), place(land + 4), (since - 2.) / 2.);
    let far = ((b - a) / 12.).min(1.);
    (a + (b - a) * ease(t), (t * std::f32::consts::PI).sin() * 5. * far, since)
}
// The drawing for a moment. Fast moves get a new one each time, calm ones last twice as long.
fn drawing(t: f32) -> i32 {
    let f = (t * RATE) as i32;
    if (STOP..24).contains(&f) || f > 28 { f & !1 } else { f }
}
struct Act {
    x: f32,
    pose: Pose,
    // Which white keys are down.
    down: [f32; 12],
}
fn act(frame: i32, stand: f32) -> Act {
    let f = frame as f32;
    let still = (frame - 48).max(0) as f32;
    let running = 1. - ease((f - 13.) / 3.);
    let hop = if frame % 2 == 0 { 0.8 } else { -0.9 } * running;
    let lag = loose(f);
    let breath = (still * 0.13).sin() * 0.45;
    let [dx, dy, tilt, tall] = track(f, &[
        (12., [0., 0., 0.06, 0.]),
        (16., [0., 1., 0.12, -0.05]),
        (19., [0., -0.5, -0.02, 0.03]),
        (22., [-2.2, 1.6, -0.09, -0.05]),
        (24., [-2.6, 1.3, -0.1, -0.03]),
        (25., [0., -1.2, 0., 0.05]),
        (26., [2.4, 1.6, 0.1, -0.07]),
        (28., [2.2, 2.2, 0.085, -0.08]),
        (32., [1.7, 0.4, 0.06, 0.]),
        (42., [1.6, 0.4, 0.055, 0.]),
        (50., [0., 0., 0., 0.]),
    ]);
    let [bx, by, aim, open] = track(f, &[
        (17., [21.5, -2.5, -1.05, 0.5]),
        (22., [18.6, -9.6, -1.62, 0.85]),
        (24., [18., -10., -1.72, 0.9]),
        (25., [24.5, -11., -0.2, 0.5]),
        (26., [24.4, -8.2, 0.98, 0.1]),
        (28., [24.4, -8.4, 1., 0.06]),
        (32., [24.6, -6.6, 1.02, 0.06]),
        (42., [24.6, -6.6, 1.02, 0.06]),
        (50., [21.5, -2.5, -1.05, 0.5]),
    ]);
    let [sx, sy, turn, gape] = track(f, &[
        (17., [21., -3.5, -1.25, 0.35]),
        (23., [20.5, 0.5, -1., 0.2]),
        (25., [20.5, 0.5, -1., 0.2]),
        (28., [20.5, -7., -1.55, 0.7]),
        (36., [21., -4., -1.3, 0.4]),
    ]);
    // It looks where it goes, then at the key, and at last at you.
    let [lx, ly, lids] = track(f, &[
        (16., [1.1, 0.1, 1.]),
        (18., [1.2, 0.9, 1.]),
        (28., [1.2, 1., 1.]),
        (30., [1., 0.8, 0.45]),
        (32., [0.6, 0.5, 0.]),
        (34., [0.2, 0.2, 0.]),
        (36., [0., 0., 0.55]),
        (38., [0., 0., 1.]),
    ]);
    // The stroke shakes them.
    let [jolt] = track(f, &[(25., [-0.6]), (26., [1.7]), (28., [-0.9]), (30., [0.4]), (32., [0.])]);
    let jolt = if frame < 25 { 0. } else { jolt };
    let blink = still > 0. && (still as i32 % 64) / 2 == 20;
    let glance = if still as i32 % 160 > 100 { 1. } else { 0. };
    let mut down = [0.; 12];
    let mut press = |x: f32, how: f32| {
        let k = ((x - FIRST) / KEY).floor();
        if (0. ..12.).contains(&k) {
            down[k as usize] = how.max(down[k as usize]);
        }
    };
    let mut feet = crab::FEET;
    for (i, foot) in feet.iter_mut().enumerate() {
        let (x, lift, since) = step(f, [0, 1, 0, 1, 0, 1][i]);
        foot[0] += x;
        foot[1] -= lift;
        if frame <= STOP && since < 2. {
            press(stand + foot[0] * UNIT, 1.);
            foot[1] += SINK / UNIT;
        }
    }
    let struck = if frame >= TAP { 1. - ease((f - 42.) / 3.) } else { 0. };
    press(if stand == STAND { FIRST + 9.5 * KEY } else { stand + 29. * UNIT }, struck);
    let x = run(f) + dx;
    // Feet are placed on the ground, the shell moves above them.
    for foot in &mut feet {
        foot[0] -= x;
    }
    Act {
        x,
        pose: Pose {
            body: [0., dy + hop + breath - crab::HEIGHT],
            tilt: tilt + lag * 0.006,
            tall: tall - hop * 0.02,
            feet,
            claws: [
                Claw { hand: [sx - lag * 0.4, sy + hop], aim: turn - lag * 0.05, open: gape },
                Claw { hand: [bx + lag * 0.4, by - hop], aim: aim + lag * 0.05, open },
            ],
            trail: [lag, lag.abs() * 0.12 + jolt],
            look: [lx - glance * 1.1, ly],
            lids: if blink { 0. } else { lids },
            phones: (loose(f - 1.) * 0.35).clamp(-1.5, 1.5),
        },
        down,
    }
}
// The name of the program as it is covered by ink. Drawn large and made smaller, so that
// its letters keep their shape at any size.
struct Word {
    w: usize,
    ink: Vec<f32>,
}
impl Word {
    fn new(text: &str, face: &str, size: f32) -> Self {
        const FINE: usize = 6;
        let text: Vec<u16> = text.encode_utf16().collect();
        let face: Vec<u16> = face.encode_utf16().chain([0]).collect();
        unsafe {
            let dc = CreateCompatibleDC(0);
            let font = CreateFontW(
                -(size * FINE as f32) as i32, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 4, 0, face.as_ptr(),
            );
            let old = SelectObject(dc, font);
            let mut size = [0i32; 2];
            GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, size.as_mut_ptr());
            let w = (size[0].max(1) as usize).div_ceil(FINE) + 1;
            let h = (size[1].max(1) as usize).div_ceil(FINE);
            let (fw, fh) = (w * FINE, h * FINE);
            let info = [40, fw as u32, -(fh as i32) as u32, 0x200001, 0, 0, 0, 0, 0, 0];
            let mut bits = std::ptr::null_mut();
            let map = CreateDIBSection(dc, info.as_ptr(), 0, &mut bits, 0, 0);
            let mut ink = vec![0.; w * h];
            if map != 0 && !bits.is_null() {
                let was = SelectObject(dc, map);
                FillRect(dc, [0, 0, fw as i32, fh as i32].as_ptr(), GetStockObject(4));
                SetTextColor(dc, 0xffffff);
                SetBkMode(dc, 1);
                TextOutW(dc, 0, 0, text.as_ptr(), text.len() as i32);
                let raw = std::slice::from_raw_parts(bits, fw * fh * 4);
                for (i, p) in raw.chunks_exact(4).enumerate() {
                    let at = i / fw / FINE * w + i % fw / FINE;
                    ink[at] += p[1] as f32 / (255 * FINE * FINE) as f32;
                }
                SelectObject(dc, was);
                DeleteObject(map);
            }
            SelectObject(dc, old);
            DeleteObject(font);
            DeleteDC(dc);
            Self { w, ink }
        }
    }
    fn draw(&self, s: &mut Sheet, x: usize, y: usize) {
        for (i, a) in self.ink.iter().enumerate() {
            let (px, py) = (x + i % self.w, y + i / self.w);
            if px < s.w && py < s.h {
                crab::lay(&mut s.px[py * s.w + px], crab::solid(INK), *a);
            }
        }
    }
}
// The points are given in units of the card.
fn ink(s: &mut Sheet, scale: f32, line: &[Pt], wide: f32) {
    let line: Vec<Pt> = line.iter().map(|p| p.map(|v| v * scale)).collect();
    s.brush(&line, |i| wide * scale * [1., 1.14, 0.9][i % 3], false);
    s.fill(INK);
}
fn slab(s: &mut Sheet, scale: f32, x: [f32; 2], y: [f32; 2], c: Color) {
    let [x, y] = [x, y].map(|v| v.map(|v| v * scale));
    s.add(&[[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]]);
    s.fill(c);
}
fn left(k: usize) -> f32 {
    FIRST + k as f32 * KEY
}
fn white(s: &mut Sheet, scale: f32, k: usize, sunk: f32, c: Color) {
    let (top, low) = (GROUND + sunk * SINK, HIGH);
    if sunk > 0. {
        slab(s, scale, [left(k), left(k + 1)], [GROUND - 2., top], CARD);
    }
    slab(s, scale, [left(k), left(k + 1)], [top, low], c);
    ink(s, scale, &[[left(k), top], [left(k) + 21., top + 0.3], [left(k + 1), top]], 1.9);
}
// What stands left of a white key: a line, ruled by hand, and often a black key.
fn black(s: &mut Sheet, scale: f32, k: usize) {
    let x = left(k) + [0.3, -0.4, 0.1, 0.5, -0.2][k % 5];
    ink(s, scale, &[[x, GROUND], [x + 0.3, GROUND + 40.], [x - 0.3, HIGH]], 1.8);
    if ![0, 3].contains(&((k + 4) % 7)) {
        slab(s, scale, [x - 11.5, x + 11.], [GROUND - 0.6, GROUND + 38.], INK);
    }
}
// The card with everything that does not move.
fn card(scale: f32, close: bool) -> Sheet {
    let [w, h] = [WIDE, HIGH].map(|v| (v * scale).round() as usize);
    let mut s = Sheet::new(w, h);
    s.px.fill(crab::solid(CARD));
    let name = Word::new("Rustle", "Bahnschrift SemiBold", 21. * scale);
    let at = |v: f32| (v * scale) as usize;
    name.draw(&mut s, at(20.), at(15.));
    if let Some(v) = option_env!("CARGO_PKG_VERSION") {
        let v = Word::new(v, "Bahnschrift", 13. * scale);
        // The installer has its cross in that corner.
        let x = if close { at(20.) + name.w + at(7.) } else { w - at(20.) - v.w };
        v.draw(&mut s, x, at(21.5));
    }
    (0..12).for_each(|k| white(&mut s, scale, k, 0., BONE));
    (0..12).for_each(|k| black(&mut s, scale, k));
    s
}
fn paint(s: &mut Sheet, back: &Sheet, frame: i32, scale: f32) {
    scene(s, back, frame, scale, STAND, 0);
}
// Keys that are `done` stay down, in the color of the crab.
fn scene(s: &mut Sheet, back: &Sheet, frame: i32, scale: f32, stand: f32, done: usize) {
    s.px.copy_from_slice(&back.px);
    let mut act = act(frame, stand);
    act.down[..done.min(12)].fill(1.);
    for (k, &sunk) in act.down.iter().enumerate().filter(|d| *d.1 > 0.) {
        white(s, scale, k, sunk, if k < done { [0.94, 0.62, 0.43] } else { BONE });
        black(s, scale, k);
        black(s, scale, k + 1);
    }
    let ground = Map::new((stand + act.x * UNIT) * scale, GROUND * scale, UNIT * scale);
    let seed = (frame / 3 % 4) as u32 * 977;
    crab::draw(s, &ground, &act.pose, &Pen { seed, weight: 1., tiny: false });
    let b = 0.9;
    let [w, h] = [WIDE - b, HIGH - b];
    for line in [[[b, b], [w, b]], [[w, b], [w, h]], [[w, h], [b, h]], [[b, h], [b, b]]] {
        ink(s, scale, &line, 1.8);
    }
}
// The same card for the installer, with more room for words.
pub struct Stage {
    back: Sheet,
    page: Sheet,
    scale: f32,
}
impl Stage {
    pub const SIZE: [f32; 2] = [WIDE, HIGH];
    // Where the piano starts, and when the crab has arrived.
    pub const FLOOR: f32 = GROUND;
    pub const HERE: i32 = STOP;
    pub fn new(scale: f32) -> Self {
        let back = card(scale, true);
        Self { page: Sheet::new(back.w, back.h), back, scale }
    }
    pub fn scale(&self) -> f32 {
        self.scale
    }
    pub fn drawing(t: f32) -> i32 {
        drawing(t)
    }
    pub fn draw(&mut self, frame: i32, done: usize) -> ([usize; 2], Vec<u8>) {
        scene(&mut self.page, &self.back, frame, self.scale, 300., done);
        ([self.page.w, self.page.h], self.page.px.iter().flatten().copied().collect())
    }
    // A button, cut out of paper and outlined by hand.
    pub fn button(size: [f32; 2], scale: f32, hot: bool, seed: u32) -> ([usize; 2], Vec<u8>) {
        let [w, h] = size.map(|v| (v * scale).round() as usize);
        let mut s = Sheet::new(w, h);
        // The pen works in units of the crab.
        let m = Map::new(w as f32 / 2., h as f32 / 2., UNIT * scale);
        let [x, y] = [size[0] / UNIT / 2. - 1.2, size[1] / UNIT / 2. - 1.2];
        let edge = [
            [-x, -y + 0.3, 1.], [-x * 0.3, -y - 0.1, 0.], [x * 0.4, -y + 0.2, 0.], [x, -y, 1.], [x + 0.2, 0., 0.],
            [x - 0.1, y, 1.], [x * 0.2, y + 0.2, 0.], [-x * 0.5, y - 0.1, 0.], [-x + 0.2, y + 0.1, 1.], [-x - 0.1, 0., 0.],
        ];
        let c = if hot { [0.94, 0.47, 0.3] } else { crab::RUST };
        Pen { seed, weight: 1., tiny: false }.shape(&mut s, &m, &edge, Some(c), 90);
        ([w, h], s.px.iter().flatten().copied().collect())
    }
}
pub struct Splash(Option<Arc<AtomicBool>>);
impl Splash {
    // Plays on a thread of its own, so the studio loads meanwhile. Calm means a still
    // picture without a sound.
    pub fn start(calm: bool) -> Self {
        if cfg!(any(test, feature = "png")) {
            return Self(None);
        }
        // Without this Windows would blow up a small picture on dense screens.
        unsafe { SetProcessDpiAwarenessContext(-4) };
        let done = Arc::new(AtomicBool::new(false));
        let flag = done.clone();
        let play = std::thread::Builder::new().name("opening".into());
        let ok = play.spawn(move || unsafe { show(calm, &flag) }).is_ok();
        Self(ok.then_some(done))
    }
}
unsafe fn show(calm: bool, done: &AtomicBool) {
    let screen = [GetSystemMetrics(0), GetSystemMetrics(1)];
    let room = (screen[0] as f32 / WIDE).min(screen[1] as f32 / HIGH) * 0.7;
    let scale = (GetDpiForSystem() as f32 / 96. * 1.15).clamp(0.75, 4.).min(room.max(0.5));
    let back = card(scale, false);
    let mut page = back.clone();
    let size = [back.w as i32, back.h as i32];
    let at = [(screen[0] - size[0]) / 2, (screen[1] - size[1]) / 2];
    let class = "STATIC\0".encode_utf16().collect::<Vec<_>>();
    // Layered, above other windows, never in the taskbar, never takes clicks or focus.
    let h = CreateWindowExW(
        0x080800a8, class.as_ptr(), std::ptr::null(), 0x80000000, at[0], at[1], size[0], size[1],
        0, 0, 0, 0,
    );
    if h == 0 {
        return;
    }
    let dc = CreateCompatibleDC(0);
    let info = [40, size[0] as u32, -size[1] as u32, 0x200001, 0, 0, 0, 0, 0, 0];
    let mut ptr = std::ptr::null_mut();
    let bitmap = CreateDIBSection(dc, info.as_ptr(), 0, &mut ptr, 0, 0);
    if bitmap != 0 && !ptr.is_null() {
        let pixels = std::slice::from_raw_parts_mut(ptr, back.px.len() * 4);
        let prev = SelectObject(dc, bitmap);
        let mut start = Instant::now();
        let mut shown = -1;
        let mut ready: Option<Instant> = None;
        loop {
            let t = start.elapsed().as_secs_f32();
            let frame = if calm { END } else { drawing(t) };
            if frame != shown {
                paint(&mut page, &back, frame, scale);
                for (to, p) in pixels.chunks_exact_mut(4).zip(&page.px) {
                    to.copy_from_slice(&[p[2], p[1], p[0], p[3]]);
                }
                UpdateLayeredWindow(
                    h,
                    0,
                    at.as_ptr(),
                    size.as_ptr(),
                    dc,
                    [0, 0].as_ptr(),
                    0,
                    [0, 0, 255, 1].as_ptr(),
                    2,
                );
                if shown < 0 {
                    ShowWindow(h, 8);
                    // Quiet for measurements on a computer that somebody uses.
                    if !calm && std::env::var_os("RUSTLE_QUIET").is_none() {
                        PlaySoundW(include_bytes!("../startup.wav").as_ptr(), 0, 0x0007);
                    }
                    start = Instant::now();
                }
                shown = frame;
            }
            let mut msg = [0u64; 8];
            while PeekMessageW(msg.as_mut_ptr(), 0, 0, 0, 1) != 0 {
                DispatchMessageW(msg.as_ptr());
            }
            // The studio is not held up: it may already work behind the last drawings.
            if done.load(SeqCst) && (calm || frame >= END) {
                let since = ready.get_or_insert_with(Instant::now).elapsed();
                if studio_shows() || since > Duration::from_secs(3) {
                    std::thread::sleep(Duration::from_millis(40));
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        SelectObject(dc, prev);
        DeleteObject(bitmap);
    }
    DeleteDC(dc);
    DestroyWindow(h);
}
// The window of the studio stays hidden until its first picture is painted.
unsafe fn studio_shows() -> bool {
    unsafe extern "system" fn each(h: isize, found: isize) -> i32 {
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == std::process::id()
            && IsWindowVisible(h) != 0
            && GetWindowTextLengthW(h) > 0
            && GetWindowLongW(h, -16) & 0x40000 != 0
        {
            *(found as *mut bool) = true;
            return 0;
        }
        1
    }
    let mut found = false;
    EnumWindows(each, &mut found as *mut bool as isize);
    found
}
// Opening Rustle again brings the window that is already open to the front. Only the same
// installed file counts, so a preview or a portable copy still runs beside it.
pub fn raise_running() -> bool {
    struct Look {
        exe: Vec<u16>,
        found: isize,
        studio: bool,
    }
    unsafe extern "system" fn each(h: isize, look: isize) -> i32 {
        let look = &mut *(look as *mut Look);
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == std::process::id()
            || IsWindowVisible(h) == 0
            || GetWindowTextLengthW(h) == 0
            || GetWindowLongW(h, -16) & 0x40000 == 0
        {
            return 1;
        }
        let process = OpenProcess(0x1000, 0, pid);
        if process == 0 {
            return 1;
        }
        let (mut name, mut n) = ([0u16; 1024], 1024);
        let ok = QueryFullProcessImageNameW(process, 0, name.as_mut_ptr(), &mut n) != 0;
        CloseHandle(process);
        let low = |s: &[u16]| String::from_utf16_lossy(s).to_lowercase();
        if ok && low(&name[..n as usize]) == low(&look.exe) {
            // Notes, Video and loose panels have titles of their own.
            let mut text = [0u16; 8];
            let n = GetWindowTextW(h, text.as_mut_ptr(), 8) as usize;
            let studio = String::from_utf16_lossy(&text[..n]) == "Rustle";
            if studio || look.found == 0 {
                (look.found, look.studio) = (h, studio);
            }
            return !studio as i32;
        }
        1
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let exe: Vec<u16> = exe.to_string_lossy().encode_utf16().collect();
    // The mutex tells whether a first copy exists that may still be opening.
    let hash = exe.iter().fold(0xcbf29ce484222325u64, |h, c| {
        (h ^ (*c as u8).to_ascii_lowercase() as u64).wrapping_mul(0x100000001b3)
    });
    let name: Vec<u16> = format!("Rustle-{hash:x}\0").encode_utf16().collect();
    let mut look = Look { exe, found: 0, studio: false };
    unsafe {
        // Taken anew each time, so that it also tells when the first copy has closed.
        for _ in 0..60 {
            let mutex = CreateMutexW(0, 0, name.as_ptr());
            let first = mutex == 0 || GetLastError() != 183;
            EnumWindows(each, &mut look as *mut Look as isize);
            if look.found != 0 {
                if IsIconic(look.found) != 0 {
                    ShowWindowAsync(look.found, 9);
                }
                SetForegroundWindow(look.found);
                return true;
            }
            if first {
                return false;
            }
            CloseHandle(mutex);
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    false
}
// Maximizes the hidden window of the studio. Windows can only do that by showing it, so
// it is cloaked meanwhile. Asking winit for it flashes an empty window over the desktop.
pub fn maximize() {
    unsafe extern "system" fn each(h: isize, _: isize) -> i32 {
        // The one with a title and a sizing border; winit has a helper window without them.
        if GetWindowTextLengthW(h) > 0 && GetWindowLongW(h, -16) & 0x40000 != 0 {
            let cloak = |on: i32| DwmSetWindowAttribute(h, 13, &on, 4);
            cloak(1);
            ShowWindow(h, 3);
            ShowWindow(h, 0);
            cloak(0);
            return 0;
        }
        1
    }
    unsafe { EnumThreadWindows(GetCurrentThreadId(), each, 0) };
}
// The studio is ready to show itself.
impl Drop for Splash {
    fn drop(&mut self) {
        if let Some(done) = &self.0 {
            done.store(true, SeqCst);
        }
    }
}
#[cfg(test)]
mod checks {
    use super::*;
    #[test]
    fn the_opening_draws_cleanly() {
        let word = Word::new("Rustle", "Bahnschrift SemiBold", 21.);
        assert!(word.ink.iter().sum::<f32>() > 100.);
        for scale in [1.15, 2.3] {
            let back = card(scale, false);
            let mut page = back.clone();
            let mut took = vec![];
            let mut old: Option<Sheet> = None;
            for f in 0..END * 2 {
                let begun = Instant::now();
                paint(&mut page, &back, f, scale);
                took.push(begun.elapsed().as_secs_f32() * 1000.);
                // The card is whole and nothing on it jumps.
                assert!(page.px.iter().all(|p| p[3] == 255), "{f}");
                if let Some(old) = &old {
                    let moved = page.px.iter().zip(&old.px).filter(|(a, b)| a != b).count();
                    assert!(moved * 100 / page.px.len() < 30, "jump at {f}: {moved}");
                }
                old = Some(page.clone());
            }
            took.sort_by(f32::total_cmp);
            let worst = took.last().unwrap();
            println!("scale {scale}: {:.2} ms, at worst {worst:.2}", took[took.len() / 2]);
        }
        // The claw is on its key when the chord sounds, and not a moment before.
        let key = |f| act(f, STAND).down[9];
        assert!(key(TAP - 1) == 0. && key(TAP) == 1. && key(END) == 1.);
        assert!(act(200, STAND).x.abs() < 0.1);
        for f in 0..200 {
            let k = drawing((f as f32 + 0.01) / RATE);
            assert!(k == f || k == f - 1);
        }
        // Pictures for people to look at.
        if let Some(dir) = std::env::var_os("RUSTLE_OPENING") {
            let back = card(1., false);
            let (cols, rows) = (5, 8);
            let (w, h) = (back.w + 8, back.h + 8);
            let mut sheet = vec![60u8; w * cols * h * rows * 3];
            let mut page = back.clone();
            for k in 0..cols * rows {
                paint(&mut page, &back, k as i32, 1.);
                for (i, p) in page.px.iter().enumerate() {
                    let x = k % cols * w + i % back.w + 4;
                    let y = k / cols * h + i / back.w + 4;
                    let at = (y * w * cols + x) * 3;
                    sheet[at..at + 3].copy_from_slice(&p[..3]);
                }
            }
            let file = std::fs::File::create(std::path::Path::new(&dir).join("opening.png")).unwrap();
            let mut png = png::Encoder::new(file, (w * cols) as u32, (h * rows) as u32);
            png.set_color(png::ColorType::Rgb);
            png.write_header().unwrap().write_image_data(&sheet).unwrap();
        }
    }
}
