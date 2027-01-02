// Backgrounds, transparent surfaces and glass. Nothing outside has to know about them: whatever
// is filled with exactly `panel_fill`, `extreme_bg_color` or `window_fill` of the visuals gets
// its glass at the end of the frame. Such a surface is opaque (the picture behind it is part of
// its texture), so fills on top of each other never add up.
use super::*;
use egui::{epaint::RectShape, *};
use std::sync::{
    atomic::{AtomicU32, Ordering},
    Arc, Mutex,
};

mod glass;
mod page;
#[cfg(feature = "png")]
pub use page::scene;
mod picture;
mod scenes;

pub const NONE: usize = 0;
pub const PLAIN: usize = 1;
pub const SCENE: usize = 2;
pub const PICTURE: usize = 3;
// Most that panels, work areas and windows let through. Text and notes come first.
pub const CLEAREST: [f32; 3] = [0.5, 0.4, 0.45];
// Contrast that text keeps on every surface, whatever the picture and the sliders say.
const CONTRAST: f32 = 7.;
// How much fine detail of the picture may differ from its surroundings, from 0 to 1.
const DETAIL: [f32; 3] = [0.05, 0.03, 0.05];

#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Skin {
    pub source: usize,
    pub scene: usize,
    pub plain: [u8; 3],
    // Name of the copy in `folder()`.
    pub image: String,
    // Fill, fit, tile, centre.
    pub fit: usize,
    pub at: [f32; 2],
    pub dim: f32,
    pub color: f32,
    pub blur: f32,
    // Transparency of panels, work areas and windows.
    pub clear: [f32; 3],
    // Blur of the glass of panels and windows, on top of the one of the background.
    pub frost: f32,
    pub rim: f32,
    pub corners: usize,
    pub density: usize,
    pub vivid: f32,
    pub grid: f32,
    pub wash: [u8; 3],
    pub washed: f32,
}
impl Default for Skin {
    fn default() -> Self {
        Self {
            source: NONE,
            scene: 0,
            plain: [70, 82, 92],
            image: String::new(),
            fit: 0,
            at: [0.5; 2],
            dim: 0.1,
            color: 1.,
            blur: 0.,
            clear: [0.3, 0.25, 0.],
            frost: 20.,
            rim: 0.,
            corners: 1,
            density: 1,
            vivid: 1.,
            grid: 1.,
            wash: [70, 96, 120],
            washed: 0.,
        }
    }
}
impl Skin {
    // Files can be edited by hand, so nothing in them is taken for granted.
    pub fn safe(&self) -> Self {
        let d = Self::default();
        let f = |v: f32, d: f32, max: f32| if v.is_finite() { v.clamp(0., max) } else { d };
        let mut s = self.clone();
        s.source = s.source.min(PICTURE);
        s.scene = s.scene.min(scenes::NAMES.len() - 1);
        s.fit = s.fit.min(3);
        s.corners = s.corners.min(2);
        s.density = s.density.min(2);
        s.at = s.at.map(|v| f(v, 0.5, 1.));
        s.dim = f(s.dim, d.dim, 0.9);
        s.color = f(s.color, 1., 2.);
        s.blur = f(s.blur, 0., 60.);
        s.clear = std::array::from_fn(|k| f(s.clear[k], 0., CLEAREST[k]));
        s.frost = f(s.frost, d.frost, 60.);
        s.rim = f(s.rim, 0., 1.);
        s.vivid = f(s.vivid, 1., 1.6);
        s.grid = f(s.grid, 1., 2.);
        s.washed = f(s.washed, 0., 1.);
        // Only a plain file name, never a way out of the folder.
        if Path::new(&s.image).file_name().is_none_or(|n| n != s.image.as_str()) {
            s.image.clear();
        }
        s
    }
}
// Everything on the Appearance page, under a name.
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Look {
    pub name: String,
    pub theme: usize,
    pub accent: usize,
    pub tint: [u8; 3],
    pub skin: Skin,
}
// Milliseconds that the glass takes in each picture: graphics card and processor.
#[cfg(feature = "png")]
pub fn glass_cost(pictures: f32) -> [f32; 2] {
    let all = std::mem::take(&mut *glass::COST.lock().unwrap());
    [0, 1].map(|k| all.iter().map(|c| c[k]).sum::<f32>() / pictures)
}
pub fn folder() -> PathBuf {
    home().join("backgrounds")
}

// Colors --------------------------------------------------------------------------------------

pub fn luma(c: [f32; 3]) -> f32 {
    // A blur may leave a hair less than nothing, which has no power.
    let [r, g, b] = c.map(|v| v.max(0.).powf(2.2));
    0.2126 * r + 0.7152 * g + 0.0722 * b
}
fn floats(c: Color32) -> [f32; 3] {
    [c.r(), c.g(), c.b()].map(|v| v as f32 / 255.)
}
fn bytes(c: [f32; 3]) -> Color32 {
    let [r, g, b] = c.map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
    Color32::from_rgb(r, g, b)
}
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luma(floats(a)), luma(floats(b)));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
// Darkest and brightest luminance that a surface may have under this ink.
pub fn limits(ink: Color32) -> [f32; 2] {
    let l = luma(floats(ink)) + 0.05;
    // A little more than asked for, because colors are rounded on their way to the screen.
    let t = CONTRAST * 1.04;
    if l > 0.3 {
        [0., (l / t - 0.05).max(0.002)]
    } else {
        [(l * t - 0.05).min(0.98), 1.]
    }
}
// Brings a color inside the limits. The glass shader does exactly the same.
pub fn keep(c: [f32; 3], [low, high]: [f32; 2]) -> [f32; 3] {
    let l = luma(c);
    if l > high {
        c.map(|v| v * (high / l).powf(1. / 2.2))
    } else if l < low {
        let k = (low - l) / (1. - l);
        c.map(|v| (v.powf(2.2) * (1. - k) + k).powf(1. / 2.2))
    } else {
        c
    }
}
// The same lightness in another color, so that text reads as before.
fn washed(c: Color32, wash: [u8; 3], amount: f32, ink: Color32) -> Color32 {
    let from = floats(c);
    let goal = luma(from);
    let w = wash.map(|v| v as f32 / 255.);
    let end = if luma(w) > goal { [0.; 3] } else { [1.; 3] };
    let (mut a, mut b) = (0., 1.);
    for _ in 0..14 {
        let m = (a + b) / 2.;
        if (luma(mix(w, end, m)) > goal) == (luma(w) > goal) {
            a = m
        } else {
            b = m
        }
    }
    let to = mix(w, end, b);
    let least = contrast(ink, c).min(7.);
    let mut t = amount;
    loop {
        let out = bytes(mix(from, to, t));
        if t < 0.05 || contrast(ink, out) >= least {
            return out;
        }
        t -= 0.05;
    }
}
pub fn dress_theme(skin: &Skin, t: &looks::Theme) -> looks::Theme {
    let f = |c| {
        if skin.washed > 0. {
            washed(c, skin.wash, skin.washed, t.ink)
        } else {
            c
        }
    };
    looks::Theme { panel: f(t.panel), back: f(t.back), button: f(t.button), ..*t }
}

// Drawing code asks for these without having the settings at hand.
static VIVID: AtomicU32 = AtomicU32::new(0x3f800000);
static GRID: AtomicU32 = AtomicU32::new(0x3f800000);
static SEEN: AtomicU32 = AtomicU32::new(0);

// Color of a track, as strong as the settings want it.
pub fn hue(i: usize) -> Color32 {
    vivid(ui::PAL[i % 8], f32::from_bits(VIVID.load(Ordering::Relaxed)))
}
fn vivid(c: Color32, k: f32) -> Color32 {
    if k == 1. {
        return c;
    }
    let c = floats(c);
    let l = luma(c).powf(1. / 2.2);
    bytes(c.map(|v| l + (v - l) * k))
}
// Strength of a grid line.
pub fn grid(alpha: f32) -> f32 {
    (alpha * f32::from_bits(GRID.load(Ordering::Relaxed))).min(1.)
}
// Quiet text needs more ink on a picture than on a flat panel.
pub fn quiet(c: Color32, ink: Color32) -> Color32 {
    if SEEN.load(Ordering::Relaxed) == 0 {
        c
    } else {
        c.lerp_to_gamma(ink, 0.5)
    }
}

// Pictures of the surfaces ----------------------------------------------------------------------

// Parts that a picture is worked on at once.
const THREADS: usize = 6;
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[f32; 3]>,
}
impl Canvas {
    // Every row on its own, spread over some threads.
    pub fn draw(w: usize, h: usize, f: impl Fn(usize, usize) -> [f32; 3] + Sync) -> Self {
        let mut px = vec![[0f32; 3]; w * h];
        let part = h.div_ceil(THREADS).max(1);
        std::thread::scope(|s| {
            for (k, rows) in px.chunks_mut(part * w).enumerate() {
                let f = &f;
                s.spawn(move || {
                    for (i, p) in rows.iter_mut().enumerate() {
                        *p = f(i % w, k * part + i / w);
                    }
                });
            }
        });
        Self { w, h, px }
    }
    fn at(&self, x: isize, y: isize) -> [f32; 3] {
        let x = x.clamp(0, self.w as isize - 1) as usize;
        let y = y.clamp(0, self.h as isize - 1) as usize;
        self.px[y * self.w + x]
    }
    fn sample(&self, x: f32, y: f32) -> [f32; 3] {
        let (x, y) = (x - 0.5, y - 0.5);
        let (i, j) = (x.floor(), y.floor());
        let (u, v) = (x - i, y - j);
        let (i, j) = (i as isize, j as isize);
        mix(
            mix(self.at(i, j), self.at(i + 1, j), u),
            mix(self.at(i, j + 1), self.at(i + 1, j + 1), u),
            v,
        )
    }
    // Average of every texel that falls on the new one.
    fn shrink(&self, w: usize, h: usize) -> Self {
        let (w, h) = (w.clamp(1, self.w), h.clamp(1, self.h));
        if (w, h) == (self.w, self.h) {
            return Self { w, h, px: self.px.clone() };
        }
        Self::draw(w, h, |x, y| {
            let xs = x * self.w / w..((x + 1) * self.w / w).max(x * self.w / w + 1);
            let ys = y * self.h / h..((y + 1) * self.h / h).max(y * self.h / h + 1);
            let n = (xs.len() * ys.len()) as f32;
            let mut sum = [0f32; 3];
            for j in ys {
                for p in &self.px[j * self.w..][xs.clone()] {
                    for k in 0..3 {
                        sum[k] += p[k];
                    }
                }
            }
            sum.map(|v| v / n)
        })
    }
    // Three box passes each way come close to a round lens. Edges repeat, never darken.
    fn soften(&mut self, sigma: f32) {
        if sigma < 0.3 {
            return;
        }
        let mut other = vec![[0f32; 3]; self.px.len()];
        for _ in 0..3 {
            // Turned after each pass, so that the same code does rows and columns.
            for _ in 0..2 {
                boxes(&self.px, &mut other, self.w, self.h, sigma);
                std::mem::swap(&mut self.px, &mut other);
                std::mem::swap(&mut self.w, &mut self.h);
            }
        }
    }
}
fn boxes(from: &[[f32; 3]], to: &mut [[f32; 3]], w: usize, h: usize, sigma: f32) {
    // Half width of a box whose three passes have this deviation. The ends count in part.
    let half = ((12. * sigma * sigma / 3. + 1.).sqrt() - 1.) / 2.;
    let (n, part) = (half as usize, half.fract());
    let total = 1. / (1. + 2. * half);
    for y in 0..h {
        let row = &from[y * w..][..w];
        let get = |i: isize| row[i.clamp(0, w as isize - 1) as usize];
        let mut sum = [0f32; 3];
        for i in -(n as isize)..=n as isize {
            let p = get(i);
            (0..3).for_each(|k| sum[k] += p[k]);
        }
        for x in 0..w {
            let (i, m) = (x as isize, n as isize);
            let (a, b) = (get(i - m - 1), get(i + m + 1));
            to[x * h + y] = std::array::from_fn(|k| (sum[k] + part * (a[k] + b[k])) * total);
            let out = get(i - m);
            (0..3).for_each(|k| sum[k] += b[k] - out[k]);
        }
    }
}

// All that decides how the textures look. The same order is never drawn twice.
#[derive(Clone, PartialEq)]
struct Recipe {
    skin: Skin,
    dark: bool,
    ink: Color32,
    tint: [Color32; 3],
    // Pixels of the window, and how many of them make a point.
    size: [usize; 2],
    ppp: f32,
}
impl Recipe {
    // What has to be the same for a picture that was already prepared.
    fn base(&self) -> (usize, usize, [u8; 3], String, usize, [u32; 2], [usize; 2], bool) {
        let s = &self.skin;
        let at = if s.source == PICTURE { s.at.map(f32::to_bits) } else { [0; 2] };
        (s.source, s.scene, s.plain, s.image.clone(), s.fit, at, self.size, self.dark)
    }
}
#[derive(Default)]
struct Baked {
    // Panels, work areas, windows and the bare background.
    images: [Option<ColorImage>; 4],
    // Darkest and brightest luminance of each surface.
    range: [[f32; 2]; 3],
    trouble: Option<String>,
}
#[derive(Default)]
struct Bench {
    source: Option<(String, Arc<Canvas>)>,
    placed: Option<(Recipe, Arc<Canvas>)>,
}
impl Bench {
    fn place(&mut self, o: &Recipe) -> std::result::Result<Arc<Canvas>, String> {
        if let Some((old, c)) = &self.placed {
            if old.base() == o.base() {
                return Ok(c.clone());
            }
        }
        let [w, h] = o.size;
        let s = &o.skin;
        let c = Arc::new(match s.source {
            SCENE => scenes::draw(s.scene, w, h, !o.dark),
            PICTURE => {
                if self.source.as_ref().is_none_or(|x| x.0 != s.image) {
                    let c = picture::load(&folder().join(&s.image), 2560)?;
                    self.source = Some((s.image.clone(), Arc::new(c)));
                }
                put(&self.source.as_ref().unwrap().1, o)
            }
            _ => Canvas { w: 8, h: 8, px: vec![s.plain.map(|v| v as f32 / 255.); 64] },
        });
        self.placed = Some((o.clone(), c.clone()));
        Ok(c)
    }
    fn bake(&mut self, o: &Recipe) -> Baked {
        let base = match self.place(o) {
            Ok(c) => c,
            Err(e) => return Baked { trouble: Some(e), ..Default::default() },
        };
        let mut out = Baked::default();
        let mut soft: Option<(f32, Canvas)> = None;
                for k in [3, 1, 0, 2] {
            let clear = if k < 3 { o.skin.clear[k] } else { 1. };
            if clear < 0.01 {
                continue;
            }
            // Hard edges right behind text and notes would compete with them.
            let frost = match k {
                0 => o.skin.frost.max(5.),
                1 => 4.,
                2 => o.skin.frost.max(20.),
                _ => 0.,
            };
            let blur = o.skin.blur.hypot(frost) * 0.6 * o.ppp;
            if soft.as_ref().is_none_or(|s| s.0 != blur) {
                soft = Some((blur, develop(&base, o, blur)));
            }
            let pic = &soft.as_ref().unwrap().1;
            if k == 3 {
                out.images[3] = Some(image(pic, |c| c));
                continue;
            }
            let img = surface(pic, o.tint[k], o.ink, clear, DETAIL[k]);
            out.range[k] = img.pixels.iter().fold([1., 0.], |[a, b]: [f32; 2], c| {
                let l = luma(floats(*c));
                [a.min(l), b.max(l)]
            });
            out.images[k] = Some(img);
        }
        out
    }
}
// Blurred, with its own saturation and dimmed. A blurred picture needs few texels.
fn develop(base: &Canvas, o: &Recipe, blur: f32) -> Canvas {
    let blur = blur * base.w as f32 / o.size[0] as f32;
    let scale = if blur < 2. || base.w < 64 { 1. } else { (3. / blur).clamp(120. / base.w as f32, 1.) };
    let mut c = base.shrink((base.w as f32 * scale) as usize, (base.h as f32 * scale) as usize);
    c.soften(blur * c.w as f32 / base.w as f32);
    let (end, dim, color) = (if o.dark { 0. } else { 1. }, o.skin.dim, o.skin.color);
    let part = c.px.len().div_ceil(THREADS).max(1);
    std::thread::scope(|s| {
        for some in c.px.chunks_mut(part) {
            s.spawn(move || {
                for p in some {
                    // Only a change of color needs the slow way over the lightness.
                    let l = if color == 1. { 0. } else { luma(*p).powf(1. / 2.2) };
                    *p = p.map(|v| ((l + (v - l) * color).clamp(0., 1.)) * (1. - dim) + end * dim);
                }
            });
        }
    });
    c
}
// The theme color over the picture: as clear as asked for, but never harder to read.
fn surface(pic: &Canvas, tint: Color32, ink: Color32, clear: f32, detail: f32) -> ColorImage {
    let lim = limits(ink);
    let tint = floats(tint);
    let mut a = 1. - clear;
    // What a wide blur takes away is detail. A busy picture gets more of the theme color.
    let small = pic.shrink(pic.w.min(480), pic.h * pic.w.min(480) / pic.w);
    let mut soft = Canvas { w: small.w, h: small.h, px: small.px.clone() };
    soft.soften(small.w as f32 / 60.);
    let grey = |c: &[f32; 3]| luma(*c).powf(1. / 2.2);
    let mut edges: Vec<f32> = small.px.iter().zip(&soft.px).map(|(a, b)| (grey(a) - grey(b)).abs()).collect();
    edges.sort_unstable_by(f32::total_cmp);
    // Few hard lines may stand out more than detail that is everywhere.
    for (part, most) in [(0.9, detail), (0.985, detail * 2.5)] {
        let edge = edges[(edges.len() as f32 * part) as usize];
        if edge * (1. - a) > most {
            a = 1. - most / edge;
        }
    }
    // Raised until most of the picture fits. What is left (small lights) is held back alone.
    while a < 1. {
        let bad = small.px.iter().filter(|c| {
            let l = luma(mix(**c, tint, a));
            l < lim[0] || l > lim[1]
        });
        if bad.count() * 12 <= small.px.len() {
            break;
        }
        a += 0.02;
    }
    image(pic, |c| keep(mix(c, tint, a.min(1.)), lim))
}
fn image(c: &Canvas, f: impl Fn([f32; 3]) -> [f32; 3] + Sync) -> ColorImage {
    let mut pixels = vec![Color32::BLACK; c.px.len()];
    let part = pixels.len().div_ceil(THREADS).max(1);
    std::thread::scope(|s| {
        for (k, some) in pixels.chunks_mut(part).enumerate() {
            let f = &f;
            s.spawn(move || {
                for (j, to) in some.iter_mut().enumerate() {
                    let i = k * part + j;
                    // Less than one step of noise hides the bands of soft gradients.
                    let n = (((i as u32).wrapping_mul(0x9E37_79B1) >> 16) & 255) as f32 / 255. - 0.5;
                    *to = bytes(f(c.px[i]).map(|v| v + n * 0.9 / 255.));
                }
            });
        }
    });
    ColorImage { size: [c.w, c.h], pixels }
}
// The user's picture on a window of this size.
fn put(src: &Canvas, o: &Recipe) -> Canvas {
    let ([w, h], s) = (o.size, &o.skin);
    let (fw, fh) = (w as f32, h as f32);
    let (sw, sh) = (src.w as f32, src.h as f32);
    let k = match s.fit {
        0 => (fw / sw).max(fh / sh),
        1 => (fw / sw).min(fh / sh),
        // At most half of the window, so that a photo still shows as tiles.
        2 => (o.ppp / 1.5).min(fw / sw / 2.),
        _ => 1f32.min(fw / sw).min(fh / sh),
    };
    let small;
    let src = if k < 0.99 {
        small = src.shrink((sw * k).round() as usize, (sh * k).round() as usize);
        &small
    } else {
        src
    };
    let k = [sw * k / src.w as f32, sh * k / src.h as f32];
    let size = [src.w as f32 * k[0], src.h as f32 * k[1]];
    let from = [(fw - size[0]) * s.at[0], (fh - size[1]) * s.at[1]];
    let rest = floats(o.tint[1]);
    Canvas::draw(w, h, |x, y| {
        let mut p = [x as f32 + 0.5 - from[0], y as f32 + 0.5 - from[1]];
        if s.fit == 2 {
            p = [p[0].rem_euclid(size[0]), p[1].rem_euclid(size[1])];
        } else if s.fit != 0 && (p[0] < 0. || p[1] < 0. || p[0] > size[0] || p[1] > size[1]) {
            return rest;
        }
        src.sample(p[0] / k[0], p[1] / k[1])
    })
}

// The part that lives with a window system -------------------------------------------------------

struct Stage {
    orders: Option<Sender<Recipe>>,
    done: Option<Receiver<(Recipe, Baked)>>,
    // What was asked for last, and what is on the screen.
    asked: Option<Recipe>,
    shown: Option<Recipe>,
    tex: [Option<TextureHandle>; 4],
    range: [[f32; 2]; 3],
    // Which textures suit the ink of this moment.
    fits: [bool; 3],
    trouble: Option<String>,
    // Fills that turn into glass, or nothing while everything is solid.
    marks: Option<[Color32; 3]>,
    glass: Option<glass::Pane>,
    corners: usize,
    small: Vec<Option<TextureHandle>>,
    small_done: Option<Receiver<(usize, ColorImage)>>,
    small_light: bool,
}
type Shared = Arc<Mutex<Stage>>;
fn stage(ctx: &Context) -> Shared {
    let id = Id::new("backdrop");
    if let Some(s) = ctx.data(|d| d.get_temp::<Shared>(id)) {
        return s;
    }
    let s = Arc::new(Mutex::new(Stage {
        orders: None,
        done: None,
        asked: None,
        shown: None,
        tex: Default::default(),
        range: [[0.; 2]; 3],
        fits: [false; 3],
        trouble: None,
        marks: None,
        glass: None,
        corners: 1,
        small: vec![],
        small_done: None,
        small_light: false,
    }));
    ctx.data_mut(|d| d.insert_temp(id, s.clone()));
    ctx.on_end_pass("backdrop", Arc::new(finish));
    s
}
// Three colors that nothing else on the screen has.
fn marks(vis: &mut Visuals) -> [Color32; 3] {
    let mut used = vec![Color32::WHITE, Color32::BLACK, vis.widgets.inactive.weak_bg_fill, vis.widgets.inactive.bg_fill];
    let mut own = |c: Color32| {
        let mut c = c;
        let mut k = 0;
        while used.contains(&c) {
            k += 1;
            let step = |v: u8| if v > 127 { v - (k % 3) as u8 } else { v + 2 + (k % 3) as u8 };
            c = Color32::from_rgb(c.r(), if k > 2 { step(c.g()) } else { c.g() }, step(c.b()));
        }
        used.push(c);
        c
    };
    vis.panel_fill = own(vis.panel_fill);
    vis.extreme_bg_color = own(vis.extreme_bg_color);
    vis.window_fill = own(vis.window_fill);
    [vis.panel_fill, vis.extreme_bg_color, vis.window_fill]
}
// Called once per frame, before anything is drawn and after the theme was set.
pub fn dress(ctx: &Context, prefs: &Prefs) {
    let skin = prefs.skin.safe();
    VIVID.store(skin.vivid.to_bits(), Ordering::Relaxed);
    GRID.store(skin.grid.to_bits(), Ordering::Relaxed);
    if skin.density != 1 {
        ctx.style_mut(|s| {
            let k = [-1f32, 0., 1.][skin.density];
            s.spacing.item_spacing += vec2(k, k);
            s.spacing.button_padding += vec2(2. * k, k);
            s.spacing.interact_size.y += 2. * k;
        });
    }
    let shared = stage(ctx);
    let mut st = shared.lock().unwrap();
    st.corners = skin.corners;
    let look = dress_theme(&skin, &looks::THEMES[prefs.look()]);
    let mut vis = ctx.style().visuals.clone();
    let tint = [vis.panel_fill, vis.extreme_bg_color, vis.window_fill];
    let ink = vis.text_color();
    st.glass = (skin.clear[2] > 0.01 && !glass::broken()).then(|| glass::Pane {
        tint: tint[2],
        amount: 1. - skin.clear[2],
        limits: limits(ink),
        // Letters right behind a window would mix with its own.
        blur: skin.frost.max(20.) * 0.6,
        rim: skin.rim,
        dark: !look.light,
    });
    let px = ctx.pixels_per_point();
    let screen = ctx.screen_rect().size() * px;
    if skin.source != NONE && screen.min_elem() > 40. {
        // Never more than the largest picture that is read. Sizes in steps, because a window that is
        // being resized would ask for a new picture in every frame.
        let k = (2560. / screen.max_elem()).min(1.);
        let size = [screen.x, screen.y].map(|v| ((v * k / 16.).ceil() * 16.) as usize);
        let mut part = skin.clone();
        // These do not change the textures.
        (part.corners, part.density, part.vivid, part.grid) = (1, 1, 1., 1.);
        (part.rim, part.wash, part.washed) = (0., [0; 3], 0.);
        let order = Recipe { skin: part, dark: !look.light, ink, tint, size, ppp: px * k };
        st.order(ctx, order);
    } else {
        st.asked = None;
        st.shown = None;
        st.tex = Default::default();
        st.trouble = None;
    }
    // Until the pictures for another theme are there, only those that suit its ink are used.
    let l = luma(floats(ink));
    st.fits = std::array::from_fn(|k| {
        let [low, high] = st.range[k];
        let least = if look.light { (low + 0.05) / (l + 0.05) } else { (l + 0.05) / (high + 0.05) };
        st.tex[k].is_some() && least >= CONTRAST.min(contrast(ink, tint[k]) * 0.98)
    });
    let glassy = st.fits.contains(&true) || st.glass.is_some();
    st.marks = glassy.then(|| marks(&mut vis));
    if glassy {
        // Solid buttons would look like holes in the glass.
        vis.widgets.inactive.weak_bg_fill = vis.widgets.inactive.weak_bg_fill.gamma_multiply(0.62);
        ctx.set_visuals(vis);
    }
    SEEN.store(glassy as u32, Ordering::Relaxed);
}
impl Stage {
    fn order(&mut self, ctx: &Context, order: Recipe) {
        if let Some(done) = &self.done {
            // The tour of pictures waits, because its scenes are short.
            #[cfg(feature = "png")]
            let mut wait = self.asked.as_ref() != self.shown.as_ref();
            #[cfg(not(feature = "png"))]
            let mut wait = false;
            let mut all = vec![];
            while let Ok(one) = if std::mem::take(&mut wait) {
                done.recv_timeout(Duration::from_secs(20)).map_err(|_| TryRecvError::Empty)
            } else {
                done.try_recv()
            } {
                all.push(one);
            }
            for (order, baked) in all {
                self.hang(ctx, order, baked);
            }
        }
        if self.asked.as_ref().is_some_and(|a| *a == order) {
            return;
        }
        let (send, wake) = (self.orders.take(), ctx.clone());
        let send = send.unwrap_or_else(|| {
            let (tx, rx) = channel::<Recipe>();
            let (back, done) = channel();
            self.done = Some(done);
            std::thread::spawn(move || {
                let mut bench = Bench::default();
                while let Ok(mut o) = rx.recv() {
                    // Only the last wish of a slider that is being moved counts.
                    while let Ok(next) = rx.try_recv() {
                        o = next;
                    }
                    let start = Instant::now();
                    let baked = bench.bake(&o);
                    if cfg!(feature = "png") {
                        eprintln!("background {:?}", start.elapsed());
                    }
                    if back.send((o, baked)).is_err() {
                        break;
                    }
                    wake.request_repaint();
                }
            });
            tx
        });
        let _ = send.send(order.clone());
        self.orders = Some(send);
        self.asked = Some(order);
        // The first picture of the window waits for its background, still behind the opening.
        // Otherwise the plain theme would show first and change a moment later.
        if ctx.cumulative_pass_nr() < 3 {
            let first = self.done.as_ref().and_then(|d| d.recv_timeout(Duration::from_secs(4)).ok());
            if let Some((order, baked)) = first {
                self.hang(ctx, order, baked);
            }
        }
    }
    fn hang(&mut self, ctx: &Context, order: Recipe, baked: Baked) {
        let names = ["panel", "work", "window", "wall"];
        self.trouble = baked.trouble;
        self.range = baked.range;
        for (k, img) in baked.images.into_iter().enumerate() {
            self.tex[k] = img.map(|img| ctx.load_texture(names[k], img, TextureOptions::LINEAR));
        }
        self.shown = Some(order);
    }
}
// Where a rectangle of the screen is in a texture that covers the screen.
fn spot(rect: Rect, screen: Rect, tex: Vec2) -> Rect {
    let k = (screen.width() / tex.x).max(screen.height() / tex.y);
    let all = Rect::from_center_size(screen.center(), tex * k);
    let f = |p: Pos2| ((p - all.min) / all.size()).to_pos2();
    Rect::from_min_max(f(rect.min), f(rect.max))
}
// Glass of this frame, and the bright edges that still have to be drawn over the windows.
#[derive(Default)]
struct Panes {
    count: usize,
    lines: Vec<Shape>,
}
fn finish(ctx: &Context) {
    let shared = stage(ctx);
    let st = shared.lock().unwrap();
    if st.marks.is_none() && st.corners == 1 {
        return;
    }
    let screen = ctx.screen_rect();
    let mut layers = vec![LayerId::background()];
    layers.extend(ctx.memory(|m| m.layer_ids().filter(|l| *l != LayerId::background()).collect::<Vec<_>>()));
    let mut panes = Panes::default();
    ctx.graphics_mut(|g| {
        for layer in layers {
            let Some(list) = g.get_mut(layer) else { continue };
            let mut lines = vec![];
            for i in 0..list.next_idx().0 {
                list.mutate_shape(layers::ShapeIdx(i), |s| {
                    st.touch(&mut s.shape, layer.order, i, screen, &mut panes);
                    lines.extend(panes.lines.drain(..).map(|line| (s.clip_rect, line)));
                });
            }
            for (clip, line) in lines {
                list.add(clip, line);
            }
        }
    });
}
impl Stage {
    fn touch(&self, shape: &mut Shape, order: Order, i: usize, screen: Rect, panes: &mut Panes) {
        match shape {
            Shape::Vec(all) => {
                let shadow = all.len() == 2
                    && matches!(&all[0], Shape::Rect(r) if r.blur_width > 0.);
                let before = panes.count;
                all.iter_mut().for_each(|s| self.touch(s, order, i, screen, panes));
                // The picture is taken before the shadow falls on it.
                if shadow && panes.count > before {
                    if let Shape::Vec(pane) = &mut all[1] {
                        let grab = pane.remove(0);
                        all.insert(0, grab);
                    }
                }
            }
            Shape::Rect(r) => {
                let half = r.rect.width().min(r.rect.height()) / 2.;
                // Knobs of switches, pills and lamps stay round.
                let c = r.corner_radius;
                let most = c.nw.max(c.ne).max(c.sw).max(c.se) as f32;
                if self.corners != 1 && most > 0. && most < half * 0.9 {
                    r.corner_radius = if self.corners == 0 {
                        CornerRadius::ZERO
                    } else {
                        let f = |v: u8| (v as f32 * 2.).min(half).min(18.) as u8;
                        CornerRadius { nw: f(c.nw), ne: f(c.ne), sw: f(c.sw), se: f(c.se) }
                    };
                }
                let Some(marks) = &self.marks else { return };
                if r.brush.is_some() || r.blur_width > 0. {
                    return;
                }
                let mut alpha = 255;
                let kind = if order == Order::Background {
                    match marks.iter().position(|m| *m == r.fill) {
                        Some(k) => k,
                        None => return,
                    }
                } else {
                    // Windows fade in and out, so theirs may come with less of everything.
                    alpha = r.fill.a();
                    let same = r.fill == marks[2]
                        || i < 4 && alpha > 0 && alpha < 255 && half > 10. && {
                            let m = marks[2].gamma_multiply(alpha as f32 / 255.);
                            (0..3).all(|k| m[k].abs_diff(r.fill[k]) < 2)
                        };
                    if !same {
                        return;
                    }
                    2
                };
                if kind == 2 && order != Order::Background && half > 6. && panes.count < 12 {
                    if let Some(pane) = &self.glass {
                        panes.count += 1;
                        let corner = most_of(r.corner_radius);
                        let [grab, draw] = pane.shapes(r.rect, corner, alpha);
                        if pane.rim > 0. {
                            panes.lines.push(pane.line(r.rect, corner, alpha));
                        }
                        r.fill = Color32::TRANSPARENT;
                        if self.glass.as_ref().is_some_and(|g| g.rim > 0.) {
                            r.stroke = Stroke::NONE;
                        }
                        *shape = Shape::Vec(vec![grab, draw, shape.clone()]);
                        return;
                    }
                }
                if let Some(t) = self.tex[kind].as_ref().filter(|_| self.fits[kind]) {
                    let uv = spot(r.rect, screen, t.size_vec2());
                    r.fill = Color32::WHITE.gamma_multiply(alpha as f32 / 255.);
                    r.brush = Some(Arc::new(epaint::Brush { fill_texture_id: t.id(), uv }));
                    // One mesh has one texture, so the outline becomes a shape of its own.
                    if !r.stroke.is_empty() {
                        let line = RectShape { fill: Color32::TRANSPARENT, brush: None, ..r.clone() };
                        r.stroke = Stroke::NONE;
                        *shape = Shape::Vec(vec![shape.clone(), Shape::Rect(line)]);
                    }
                }
            }
            _ => {}
        }
    }
}
fn most_of(c: CornerRadius) -> f32 {
    c.nw.max(c.ne).max(c.sw).max(c.se) as f32
}
#[cfg(test)]
mod tests;
