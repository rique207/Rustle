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
    fn DwmFlush() -> i32;
    fn DwmSetWindowAttribute(h: isize, what: u32, value: *const i32, size: u32) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThreadId() -> u32;
}
#[link(name = "winmm")]
extern "system" {
    fn PlaySoundW(data: *const u8, module: isize, flags: u32) -> i32;
}
use std::{
    f32::consts::{PI, TAU},
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Arc,
    },
    time::{Duration, Instant},
};
type Color = [f32; 3];
const RUST: Color = [1., 0.565, 0.376];
const SHADE: Color = [0.87, 0.39, 0.25];
const GLOW: Color = [1., 0.74, 0.52];
const CREAM: Color = [1., 0.91, 0.773];
const INK: Color = [0.086, 0.102, 0.133];
const NIGHT: Color = [0.055, 0.066, 0.09];

// Side of the picture before the scale of the screen.
const SIDE: f32 = 340.;
// The moments of the picture. startup.wav has a note at each of them.
const LAND: f32 = 0.36;
const PHONES: f32 = 0.62;
const LEFT: f32 = 0.86;
const RIGHT: f32 = 1.04;
const CHORD: f32 = 1.28;
// The studio may appear from here on. If it is still loading, the crab keeps dancing.
const END: f32 = 2.45;
const LEAVE: f32 = 0.34;

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn mix(a: Color, b: Color, t: f32) -> Color {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
// 0 to 1 with a small overshoot, like something soft on a spring.
fn spring(t: f32) -> f32 {
    if t <= 0. {
        0.
    } else {
        1. - (-7.5 * t).exp() * (13. * t).cos()
    }
}
// A hit that rings out.
fn ring(t: f32, fall: f32) -> f32 {
    if t < 0. {
        0.
    } else {
        (-t / fall).exp()
    }
}
// Moves, turns and stretches shapes on their way to the pixels.
#[derive(Clone, Copy)]
struct Map {
    at: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}
impl Map {
    fn new(x: f32, y: f32, scale: f32) -> Self {
        Self { at: [x, y], x: [scale, 0.], y: [0., scale] }
    }
    fn to(&self, x: f32, y: f32) -> [f32; 2] {
        std::array::from_fn(|i| self.at[i] + self.x[i] * x + self.y[i] * y)
    }
    fn then(&self, x: f32, y: f32, turn: f32, w: f32, h: f32) -> Self {
        let (s, c) = turn.sin_cos();
        let axis = |a: f32, b: f32| std::array::from_fn(|i| self.x[i] * a + self.y[i] * b);
        Self { at: self.to(x, y), x: axis(c * w, s * w), y: axis(-s * h, c * h) }
    }
}
// Much faster than f32::hypot, which guards against sizes that never occur here.
fn far(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}
fn disc(x: f32, y: f32, r: f32) -> f32 {
    far(x, y) - r
}
fn rod(x: f32, y: f32, a: [f32; 2], b: [f32; 2], r: f32) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let t = (((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0., 1.);
    far(x - a[0] - dx * t, y - a[1] - dy * t) - r
}
fn oval(x: f32, y: f32, a: f32, b: f32) -> f32 {
    let k = far(x / a, y / b);
    let g = far(x / (a * a), y / (b * b));
    if g < 1e-6 {
        -a.min(b)
    } else {
        k * (k - 1.) / g
    }
}
// Premultiplied picture, or the rows of it from `top` on.
struct Canvas {
    n: usize,
    top: usize,
    rows: usize,
    px: Vec<[f32; 4]>,
}
impl Canvas {
    fn new(n: usize) -> Self {
        Self::band(n, 0, n)
    }
    fn band(n: usize, top: usize, rows: usize) -> Self {
        Self { n, top, rows, px: vec![[0.; 4]; n * rows] }
    }
    fn put(&mut self, i: usize, c: Color, a: f32) {
        let p = &mut self.px[i];
        for k in 0..3 {
            p[k] = c[k] * a + p[k] * (1. - a);
        }
        p[3] = a + p[3] * (1. - a);
    }
    // Fills where the distance is below zero. `reach` is a circle around the origin of
    // the map that holds the whole shape; `soft` blurs its edge.
    fn fill(
        &mut self,
        m: &Map,
        reach: f32,
        soft: f32,
        alpha: f32,
        color: impl Fn(f32, f32) -> Color,
        dist: impl Fn(f32, f32) -> f32,
    ) {
        let det = m.x[0] * m.y[1] - m.x[1] * m.y[0];
        if det.abs() < 1e-4 || alpha <= 0.002 {
            return;
        }
        let unit = det.abs().sqrt();
        let half = [0, 1].map(|i| m.x[i].hypot(m.y[i]) * (reach + soft) + 1.);
        let span = |i: usize, from: usize, to: usize| {
            let lo = (m.at[i] - half[i]).floor().clamp(from as f32, to as f32) as usize;
            lo..(m.at[i] + half[i]).ceil().clamp(from as f32, to as f32) as usize
        };
        let across = span(0, 0, self.n);
        let down = span(1, self.top, self.top + self.rows);
        for py in down {
            for px in across.clone() {
                let (dx, dy) = (px as f32 + 0.5 - m.at[0], py as f32 + 0.5 - m.at[1]);
                let x = (dx * m.y[1] - dy * m.y[0]) / det;
                let y = (dy * m.x[0] - dx * m.x[1]) / det;
                let d = dist(x, y);
                let a = if soft > 0. {
                    smooth(0.5 - d / soft * 0.5)
                } else {
                    (0.5 - d * unit).clamp(0., 1.)
                } * alpha;
                if a > 0.002 {
                    self.put((py - self.top) * self.n + px, color(x, y), a);
                }
            }
        }
    }
}
struct Pose {
    // Turn of each arm, 0 down and 1 up, and how far its claw is open.
    arms: [f32; 2],
    open: [f32; 2],
    // 0 above the picture, 1 on the head.
    phones: f32,
    eyes: f32,
    look: f32,
    smile: f32,
    step: f32,
}
const RESTING: Pose = Pose {
    arms: [0.25; 2],
    open: [0.42; 2],
    phones: 1.,
    eyes: 1.,
    look: 0.,
    smile: 1.,
    step: 0.,
};
// The crab of the icon, in the units of the icon with its middle at 0, 0.
fn draw_crab(c: &mut Canvas, m: &Map, pose: &Pose) {
    let skin = |_: f32, y: f32| mix(GLOW, mix(RUST, SHADE, smooth(y / 14.)), smooth((y + 14.) / 13.));
    for (i, side) in [-1f32, 1.].into_iter().enumerate() {
        for (k, x) in [5f32, 9.5].into_iter().enumerate() {
            let lift = (pose.step * PI + (i + k) as f32 * PI).sin().max(0.) * 1.6;
            let foot = [side * (x + 1.4), 20.5 - k as f32 * 1.6 - lift];
            let hip = m.then(side * x, 10., 0., 1., 1.);
            let foot = [foot[0] - side * x, foot[1] - 10.];
            c.fill(&hip, 13., 0., 1., |_, _| SHADE, |px, py| {
                rod(px, py, [0.; 2], foot, 1.55)
            });
        }
    }
    for side in [-1f32, 1.] {
        let bump = m.then(side * 8., -6., 0., 1., 1.);
        c.fill(&bump, 5.4, 0., 1., |x, y| skin(x, y - 6.), |x, y| disc(x, y, 5.3));
    }
    c.fill(m, 17., 0., 1., skin, |x, y| oval(x, y - 4., 14.8, 10.));
    // Light on the shell.
    c.fill(m, 17., 3., 0.28, |_, _| [1.; 3], |x, y| oval(x + 3., y + 0.6, 7., 2.));
    for side in [-1f32, 1.] {
        let eye = m.then(side * 8. + pose.look * 0.7, -6., 0., 1., pose.eyes.max(0.12));
        c.fill(&eye, 3.2, 0., 1., |_, _| INK, |x, y| disc(x, y, 3.));
        let shine = 1. - (1. - pose.eyes) * 1.6;
        c.fill(&eye, 3.2, 0., shine, |_, _| [1.; 3], |x, y| disc(x + 0.9, y + 1.1, 0.95));
        c.fill(m, 17., 2., 0.35, |_, _| [1., 0.36, 0.3], |x, y| {
            oval(x - side * 10.2, y - 3.6, 1.9, 1.2)
        });
    }
    // A line that bends into a smile, or a mouth wide open.
    let wide = smooth((pose.smile - 1.) / 0.6);
    if wide > 0. {
        let tall = 1.2 + 4.2 * wide;
        let half = |x: f32, y: f32| {
            let (a, b) = (oval(x, y, 4.2, tall), -y);
            // Rounds the corners where the two edges meet.
            a.max(b).min(0.) + far(a.max(0.), b.max(0.)) - 0.6
        };
        let mouth = m.then(0., 4.3, 0., 1., 1.);
        c.fill(&mouth, 7., 0., 1., |_, _| INK, half);
        c.fill(&mouth, 7., 0., 1., |_, _| [0.93, 0.36, 0.33], |x, y| {
            (half(x, y) + 0.7).max(oval(x, y - tall, 3.2, tall * 0.5))
        });
    } else {
        let deep = 0.8 + pose.smile * 1.7;
        c.fill(m, 12., 0., 1., |_, _| INK, |x, y| {
            let side = x.abs();
            let slope = -2. * deep * x.clamp(-4.2, 4.2) / (4.2 * 4.2);
            let bend = 3.9 + deep * (1. - (x / 4.2).powi(2));
            let line = (y - bend).abs() / (1. + slope * slope).sqrt();
            let line = if side > 4.2 { far(side - 4.2, y - 3.9) } else { line };
            line - 0.7
        });
    }
    if pose.phones > 0. {
        let drop = (1. - pose.phones) * -30.;
        let m = &m.then(0., drop, 0., 1., 1.);
        let seen = smooth(pose.phones * 2.5);
        c.fill(m, 23.5, 0., seen, |_, y| mix(CREAM, [0.93, 0.76, 0.6], smooth(y / 14. + 0.5)), |x, y| {
            let band = ((far(x, y + 3.) - 18.2).abs() - 1.5).max(y + 2.);
            let cup = rod(x.abs(), y, [18., -3.6], [18., 2.2], 3.3);
            band.min(cup)
        });
        c.fill(m, 23.5, 0., seen, |_, _| RUST, |x, y| {
            rod(x.abs(), y, [19.5, -2.6], [19.5, 1.2], 0.95)
        });
    }
    for (i, side) in [-1f32, 1.].into_iter().enumerate() {
        // The claw follows a circle around the shoulder.
        let turn = 0.95 - pose.arms[i] * 1.6;
        let long = 9.5 + 7. * pose.arms[i];
        let hand = [side * (11.5 + long * turn.cos()), 5.5 + long * turn.sin()];
        let arm = m.then(side * 11., 6., 0., 1., 1.);
        let palm = [hand[0] - side * 11., hand[1] - 6.];
        c.fill(&arm, long + 4., 0., 1., |_, _| SHADE, |px, py| {
            rod(px, py, [0.; 2], palm, 1.9)
        });
        let aim = turn - 0.55 * pose.arms[i];
        let claw = m.then(hand[0], hand[1], if side > 0. { aim } else { PI - aim }, 1., side);
        let gape = 0.05 + pose.open[i] * 0.75;
        let (s, k) = gape.sin_cos();
        c.fill(&claw, 9., 0., 1., |_, y| mix(GLOW, RUST, smooth((y + 7.) / 8.)), |x, y| {
            let body = oval(x - 1.6, y, 6.7, 5.7);
            let bite = (y + 0.5).abs() * k - (x - 0.4) * s;
            body.max(-bite)
        });
    }
}
// The crab as a picture with straight alpha, for the windows of the studio.
pub const MARK: usize = 256;
pub fn crab() -> Vec<u8> {
    let mut c = Canvas::new(MARK);
    let m = MARK as f32;
    draw_crab(&mut c, &Map::new(m * 0.5, m * 0.52, m / 64.), &RESTING);
    c.px.iter()
        .flat_map(|p| {
            let a = p[3].max(1e-5);
            [p[0] / a, p[1] / a, p[2] / a, p[3]].map(|v| (v * 255. + 0.5) as u8)
        })
        .collect()
}
// The name of the program: how much each pixel is covered, and where letters start.
struct Word {
    w: usize,
    h: usize,
    ink: Vec<f32>,
    cuts: Vec<usize>,
}
impl Word {
    fn new(scale: f32) -> Self {
        let text: Vec<u16> = "Rustle".encode_utf16().collect();
        let face: Vec<u16> = "Segoe UI Semibold\0".encode_utf16().collect();
        unsafe {
            let dc = CreateCompatibleDC(0);
            let font = CreateFontW(
                -(31. * scale) as i32, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 4, 0, face.as_ptr(),
            );
            let old = SelectObject(dc, font);
            let mut cuts = vec![];
            let mut size = [0i32; 2];
            for n in 0..=text.len() {
                size[0] = 0;
                GetTextExtentPoint32W(dc, text.as_ptr(), n as i32, size.as_mut_ptr());
                cuts.push(size[0].max(0) as usize);
            }
            let (w, h) = (size[0].max(1) + 4, size[1].max(1));
            let info = [40, w as u32, -h as u32, 0x200001, 0, 0, 0, 0, 0, 0];
            let mut bits = std::ptr::null_mut();
            let map = CreateDIBSection(dc, info.as_ptr(), 0, &mut bits, 0, 0);
            let mut ink = vec![0.; (w * h) as usize];
            if map != 0 && !bits.is_null() {
                let was = SelectObject(dc, map);
                FillRect(dc, [0, 0, w, h].as_ptr(), GetStockObject(4));
                SetTextColor(dc, 0xffffff);
                SetBkMode(dc, 1);
                TextOutW(dc, 0, 0, text.as_ptr(), text.len() as i32);
                let raw = std::slice::from_raw_parts(bits, ink.len() * 4);
                for (v, p) in ink.iter_mut().zip(raw.chunks_exact(4)) {
                    *v = p[1] as f32 / 255.;
                }
                SelectObject(dc, was);
                DeleteObject(map);
            }
            SelectObject(dc, old);
            DeleteObject(font);
            DeleteDC(dc);
            Self { w: w as usize, h: h as usize, ink, cuts }
        }
    }
    fn draw(&self, c: &mut Canvas, x: f32, y: f32, t: f32, scale: f32) {
        let left = (x - *self.cuts.last().unwrap() as f32 / 2.).round();
        for k in 0..self.cuts.len() - 1 {
            let age = t - k as f32 * 0.045;
            let alpha = smooth(age / 0.16);
            if alpha <= 0. {
                continue;
            }
            let top = y + (1. - spring(age * 1.1)) * 16. * scale;
            let last = if k + 2 == self.cuts.len() { self.w } else { self.cuts[k + 1] };
            for row in 0..self.h + 1 {
                let py = top.floor() + row as f32;
                let part = top - top.floor();
                for col in self.cuts[k]..last {
                    let at = |r: usize| if r < self.h { self.ink[r * self.w + col] } else { 0. };
                    let above = if row > 0 { at(row - 1) } else { 0. };
                    let a = (at(row) * (1. - part) + above * part) * alpha;
                    let px = left + col as f32;
                    let row = py - c.top as f32;
                    let inside = |v: f32, n: usize| v >= 0. && v < n as f32;
                    if a > 0.002 && inside(px, c.n) && inside(row, c.rows) {
                        c.put(row as usize * c.n + px as usize, CREAM, a);
                    }
                }
            }
        }
    }
}
// One picture of the opening. `gone` runs from 0 to 1 while it leaves.
fn frame(t: f32, gone: f32, scale: f32, word: &Word) -> Canvas {
    let n = (SIDE * scale).round() as usize;
    let mut whole = Canvas::band(n, 0, 0);
    std::thread::scope(|s| {
        // The crab fills the middle, so the bands there are thinner.
        let cuts = [0., 0.3, 0.42, 0.56, 1.].map(|v| (v * n as f32) as usize);
        let bands: Vec<_> = cuts
            .windows(2)
            .map(|w| {
                let mut c = Canvas::band(n, w[0], w[1] - w[0]);
                s.spawn(move || {
                    paint(&mut c, t, gone, scale, word);
                    c.px
                })
            })
            .collect();
        for band in bands {
            whole.px.extend(band.join().unwrap());
        }
    });
    whole.rows = n;
    whole
}
fn paint(c: &mut Canvas, t: f32, gone: f32, scale: f32, word: &Word) {
    let n = c.n;
    let zoom = scale * (1. + 0.07 * smooth(gone));
    let all = Map::new(n as f32 / 2., n as f32 / 2., zoom);
    let show = 1. - smooth(gone);
    let grown = (1. - (-9. * t).exp() * (9. * t).cos()) * 112.;
    let boom = ring(t - CHORD, 0.5);
    let beat = ring(t - LAND, 0.1) * 0.5 + ring(t - LEFT, 0.12) * 0.5 + ring(t - RIGHT, 0.12) * 0.5;
    // Sound around the disc: a ring of bars that the chord throws outwards.
    let bars = 72;
    let out = spring((t - CHORD) * 1.3);
    if t > CHORD {
        for k in 0..bars {
            let a = k as f32 / bars as f32 * TAU - PI / 2.;
            let wave = 0.5 + 0.5 * (a * 5. + t * 3.1).sin() * (a * 3. - t * 2.3).cos();
            let long = 3. + (6. + 25. * boom) * wave * out;
            let bar = all.then(0., 0., a, 1., 1.);
            let near = grown + 5.;
            let c1 = mix(RUST, CREAM, wave * 0.6);
            // A map of its own keeps the painted square small.
            let bar = bar.then(near + long / 2., 0., 0., 1., 1.);
            c.fill(&bar, long / 2. + 2., 0., smooth((t - CHORD) / 0.08) * 0.95, |_, _| c1, |x, y| {
                rod(x, y, [-long / 2., 0.], [long / 2., 0.], 1.5)
            });
        }
    }
    // Shadow and disc.
    c.fill(&all.then(0., 5., 0., 1., 1.), grown, 16., 0.4, |_, _| [0.; 3], |x, y| disc(x, y, grown - 4.));
    c.fill(&all, grown.max(0.) + 1., 0., 1., |x, y| {
        let light = 1. - smooth(far(x, y + 22.) / 118.);
        let base = mix(NIGHT, [0.15, 0.165, 0.21], light);
        mix(base, RUST, light * (0.10 * beat + 0.26 * boom))
    }, |x, y| disc(x, y, grown));
    c.fill(&all, grown.max(0.) + 2., 0., 0.35 + 0.5 * boom, |_, _| RUST, |x, y| {
        (disc(x, y, grown - 0.9)).abs() - 0.7
    });
    // A wave runs through the disc for each claw and for the landing.
    for (at, x, y) in [(LAND, 0., 38.), (LEFT, -52., -30.), (RIGHT, 52., -30.), (CHORD, 0., -12.)] {
        let age = t - at;
        if age > 0. && age < 0.6 {
            let r = 14. + 150. * (1. - (1. - age / 0.6).powi(2));
            let light = (1. - age / 0.6).powi(2) * 0.35;
            c.fill(&all, grown - 1.6, 0., light, |_, _| GLOW, |px, py| {
                ((disc(px - x, py - y, r)).abs() - 1.4).max(disc(px, py, grown - 1.6))
            });
        }
    }
    // The crab jumps in from below and lands; later hits make it bounce.
    let rise = smooth(t / 0.2);
    let air = (t / LAND).clamp(0., 1.);
    let jump = if t < LAND { (1. - air).powi(2) * 46. - (air * PI).sin() * 30. } else { 0. };
    let up = smooth((t - CHORD) / 0.3);
    let hop = if t > CHORD { ((t - CHORD) / 0.34).min(1.) } else { 0. };
    let hop = (hop * PI).sin() * 9.;
    let dance = (t - END + 0.6).max(0.);
    let sway = (dance * 5.2).sin() * smooth(dance * 2.);
    let press = |at: f32, deep: f32| {
        let age = t - at;
        if age > 0. { (-age * 8.).exp() * (age * 21.).cos() * deep } else { 0. }
    };
    let squash = press(LAND, 0.17) + press(PHONES, 0.12) + press(CHORD + 0.34, 0.12)
        - if t < LAND { (air * PI).sin() * 0.12 } else { 0. };
    let size = 2.55 * rise;
    let floor = 36. - 20. * up;
    let m = all
        .then(0., floor + jump - hop, sway * 0.05, size * (1. + squash * 0.7), size * (1. - squash))
        .then(0., -21., 0., 1., 1.);
    let shade = (1. - (jump - hop).abs() / 60.).clamp(0., 1.) * rise;
    c.fill(&all.then(0., floor + 1., 0., 1., 1.), 46., 9., 0.45 * shade, |_, _| [0.; 3], |x, y| {
        oval(x, y, 34. * shade.max(0.1), 3.5)
    });
    let snap = |at: f32| {
        // Opens wide, then shuts on the note and rests half open.
        let before = smooth((t - at + 0.17) / 0.12);
        if t < at { 0.3 + 0.7 * before } else { smooth((t - at - 0.05) / 0.22) * 0.42 }
    };
    let raise = |at: f32| spring((t - at + 0.17) * 1.6) * 0.62 + 0.38 * up;
    let blink = |at: f32| 1. - (1. - ((t - at) / 0.075).abs()).clamp(0., 1.);
    let again = CHORD + 0.75 + ((t - CHORD - 0.75) / 2.2).max(0.).round() * 2.2;
    let look = -ring(t - LEFT + 0.1, 0.2) + ring(t - RIGHT + 0.1, 0.2) * 1.6;
    let pose = Pose {
        arms: [raise(LEFT) + sway * 0.1, raise(RIGHT) - sway * 0.1],
        open: [
            if t > RIGHT { snap(CHORD) } else { snap(LEFT) },
            if t > RIGHT + 0.07 { snap(CHORD) } else { snap(RIGHT) },
        ],
        phones: {
            let age = (t - PHONES + 0.2) / 0.2;
            if age < 1. { age.max(0.).powi(2) } else { 1. }
        },
        eyes: blink(PHONES + 0.03).min(blink(again)),
        look: look.clamp(-1.4, 1.4),
        smile: 0.4 + 1.3 * smooth((t - CHORD) / 0.12),
        step: if t < LAND { t * 9. } else { dance * 1.66 },
    };
    draw_crab(c, &m, &pose);
    word.draw(c, n as f32 / 2., n as f32 / 2. + 45. * scale, t - CHORD - 0.06, scale);
    if show < 1. {
        for p in &mut c.px {
            for v in p {
                *v *= show;
            }
        }
    }
}
pub struct Splash {
    start: Instant,
    done: Option<Arc<AtomicBool>>,
}
impl Splash {
    // Plays on a thread of its own, so the studio loads meanwhile.
    pub fn start() -> Self {
        let start = Instant::now();
        if cfg!(any(test, feature = "png")) {
            return Self { start, done: None };
        }
        // Without this Windows would blow up a small picture on dense screens.
        unsafe { SetProcessDpiAwarenessContext(-4) };
        let done = Arc::new(AtomicBool::new(false));
        let flag = done.clone();
        let play = std::thread::Builder::new().name("opening".into());
        let ok = play.spawn(move || unsafe { show(start, &flag) }).is_ok();
        Self { start, done: ok.then_some(done) }
    }
}
unsafe fn show(start: Instant, done: &AtomicBool) {
    let room = GetSystemMetrics(0).min(GetSystemMetrics(1)) as f32 * 0.8 / SIDE;
    let scale = (GetDpiForSystem() as f32 / 96. * 1.12).clamp(0.75, 3.).min(room.max(0.5));
    let d = (SIDE * scale).round() as i32;
    let at = [(GetSystemMetrics(0) - d) / 2, (GetSystemMetrics(1) - d) / 2];
    let class = "STATIC\0".encode_utf16().collect::<Vec<_>>();
    // Layered, above other windows, never in the taskbar, never takes clicks or focus.
    let h = CreateWindowExW(
        0x080800a8, class.as_ptr(), std::ptr::null(), 0x80000000, at[0], at[1], d, d, 0, 0, 0, 0,
    );
    if h == 0 {
        return;
    }
    let dc = CreateCompatibleDC(0);
    let info = [40, d as u32, -d as u32, 0x200001, 0, 0, 0, 0, 0, 0];
    let mut ptr = std::ptr::null_mut();
    let bitmap = CreateDIBSection(dc, info.as_ptr(), 0, &mut ptr, 0, 0);
    if bitmap != 0 && !ptr.is_null() {
        let pixels = std::slice::from_raw_parts_mut(ptr, (d * d * 4) as usize);
        let prev = SelectObject(dc, bitmap);
        let word = Word::new(scale);
        PlaySoundW(include_bytes!("../startup.wav").as_ptr(), 0, 0x0007);
        // The picture starts with the sound.
        let late = start.elapsed().as_secs_f32();
        let mut leaving = None;
        loop {
            let begun = Instant::now();
            let t = start.elapsed().as_secs_f32() - late;
            if leaving.is_none() && t >= END && done.load(SeqCst) {
                leaving = Some(t);
            }
            let gone = leaving.map_or(0., |s| (t - s) / LEAVE);
            if gone >= 1. {
                break;
            }
            let c = frame(t, gone, scale, &word);
            for (to, p) in pixels.chunks_exact_mut(4).zip(&c.px) {
                to.copy_from_slice(&[p[2], p[1], p[0], p[3]].map(|v| (v * 255. + 0.5) as u8));
            }
            UpdateLayeredWindow(
                h,
                0,
                at.as_ptr(),
                [d, d].as_ptr(),
                dc,
                [0, 0].as_ptr(),
                0,
                [0, 0, 255, 1].as_ptr(),
                2,
            );
            ShowWindow(h, 8);
            let mut msg = [0u64; 8];
            while PeekMessageW(msg.as_mut_ptr(), 0, 0, 0, 1) != 0 {
                DispatchMessageW(msg.as_ptr());
            }
            // One picture per refresh, and at most about 90 a second.
            if DwmFlush() != 0 {
                std::thread::sleep(Duration::from_millis(12));
            }
            if let Some(rest) = Duration::from_millis(10).checked_sub(begun.elapsed()) {
                std::thread::sleep(rest);
            }
        }
        SelectObject(dc, prev);
        DeleteObject(bitmap);
    }
    DeleteDC(dc);
    DestroyWindow(h);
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
// The studio is ready. Lets the opening come to its end, which then fades over it.
impl Drop for Splash {
    fn drop(&mut self) {
        if let Some(done) = &self.done {
            done.store(true, SeqCst);
            let end = Duration::from_secs_f32(END);
            std::thread::sleep(end.saturating_sub(self.start.elapsed()));
        }
    }
}
#[cfg(test)]
mod checks {
    use super::*;
    #[test]
    fn the_opening_draws_cleanly() {
        let word = Word::new(1.);
        assert!(word.ink.iter().sum::<f32>() > 200.);
        let mut worst = 0f32;
        let mut old: Option<Canvas> = None;
        for k in 0..170 {
            let t = k as f32 / 60.;
            let begun = Instant::now();
            let c = frame(t, 0., 1., &word);
            worst = worst.max(begun.elapsed().as_secs_f32());
            let n = c.n;
            for i in 0..n {
                for e in [i, (n - 1) * n + i, i * n, i * n + n - 1] {
                    assert!(c.px[e][3] < 0.02, "cut off at {t:.2}");
                }
            }
            assert!(c.px.iter().flatten().all(|v| (-0.001..=1.001).contains(v)), "{t}");
            if let Some(old) = old {
                // Nothing jumps from one picture to the next.
                let moved = c.px.iter().zip(&old.px).map(|(a, b)| (a[3] - b[3]).abs()).sum::<f32>();
                assert!(moved / ((n * n) as f32) < 0.12, "jump at {t:.2}: {moved}");
            }
            old = Some(c);
        }
        println!("slowest picture {:.1} ms", worst * 1000.);
        for scale in [1.12, 2.] {
            let word = Word::new(scale);
            let begun = Instant::now();
            for k in 0..30 {
                frame(k as f32 * 0.09, 0., scale, &word);
            }
            println!("scale {scale}: {:.1} ms", begun.elapsed().as_secs_f32() / 30. * 1000.);
        }
        assert!(frame(3., 1., 1., &word).px.iter().all(|p| p[3] < 0.001));
        // Pictures for people to look at.
        if let Some(dir) = std::env::var_os("RUSTLE_OPENING") {
            let word = Word::new(1.);
            let (cols, rows) = (6, 4);
            let n = SIDE as usize;
            let mut sheet = vec![0u8; n * cols * n * rows * 3];
            for k in 0..cols * rows {
                let c = frame(0.06 + k as f32 * 0.105, 0., 1., &word);
                for (i, p) in c.px.iter().enumerate() {
                    let x = (k % cols) * n + i % n;
                    let y = (k / cols) * n + i / n;
                    for j in 0..3 {
                        let back = if k / cols % 2 == 0 { 0.92 } else { 0.25 };
                        sheet[(y * n * cols + x) * 3 + j] =
                            ((p[j] + back * (1. - p[3])) * 255.) as u8;
                    }
                }
            }
            let file = std::fs::File::create(std::path::Path::new(&dir).join("opening.png")).unwrap();
            let mut png = png::Encoder::new(file, (n * cols) as u32, (n * rows) as u32);
            png.set_color(png::ColorType::Rgb);
            png.write_header().unwrap().write_image_data(&sheet).unwrap();
        }
    }
}
