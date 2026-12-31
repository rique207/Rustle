// Backgrounds that are drawn, not shipped. Matte and quiet: they sit behind text.
use super::{mix, Canvas};

pub const NAMES: [&str; 8] = [
    "Paper", "Brushed steel", "Linen", "Street at night", "Hills", "Contours", "Plaster", "Window light",
];

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}
fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let f = |v: f32| v * v * v * (v * (v * 6. - 15.) + 10.);
    let (u, v) = (f(x - i), f(y - j));
    let (i, j) = (i as i32, j as i32);
    let h = |a, b| hash(i + a, j + b, seed);
    let top = h(0, 0) + (h(1, 0) - h(0, 0)) * u;
    let low = h(0, 1) + (h(1, 1) - h(0, 1)) * u;
    top + (low - top) * v
}
// Layers of noise, each finer and weaker. The turn between them hides the lattice.
fn cloud(mut x: f32, mut y: f32, layers: usize, seed: u32) -> f32 {
    let (mut sum, mut k, mut all) = (0., 0.5, 0.);
    for n in 0..layers {
        sum += noise(x, y, seed + n as u32) * k;
        all += k;
        k *= 0.5;
        (x, y) = (x * 1.62 + y * 1.18 + 7.3, y * 1.62 - x * 1.18 + 3.1);
    }
    sum / all
}
fn smooth(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
const fn c(r: u8, g: u8, b: u8) -> [f32; 3] {
    [r as f32 / 255., g as f32 / 255., b as f32 / 255.]
}
fn lit(p: [f32; 3], k: f32) -> [f32; 3] {
    p.map(|v| (v * k).clamp(0., 1.))
}

struct Lamp {
    x: f32,
    y: f32,
    r: f32,
    color: [f32; 3],
}
// `x` and `y` count in heights of the picture, `fine` in points of a 900 point high screen.
pub fn draw(i: usize, w: usize, h: usize, light: bool) -> Canvas {
    let one = 1. / h as f32;
    let wide = w as f32 * one;
    let at = |x: usize, y: usize| ((x as f32 + 0.5) * one, (y as f32 + 0.5) * one);
    match i {
        0 => Canvas::draw(w, h, |x, y| {
            let (x, y) = at(x, y);
            let (fx, fy) = (x * 900., y * 900.);
            // Fibres are noise stretched along a slowly turning direction.
            let turn = cloud(x * 3., y * 3., 2, 9) * 6.3;
            let (s, k) = turn.sin_cos();
            let fibre = noise((fx * k + fy * s) * 0.05, (fy * k - fx * s) * 0.55, 4);
            let grain = cloud(fx * 0.5, fy * 0.5, 3, 1) - 0.5;
            let sheet = cloud(x * 1.3, y * 1.3, 3, 2) - 0.5;
            let base = if light { c(231, 224, 210) } else { c(92, 87, 80) };
            lit(base, 1. + grain * 0.17 + (smooth(0.66, 0.95, fibre) * 0.09) + sheet * 0.16 - (y - 0.4) * 0.1)
        }),
        1 => Canvas::draw(w, h, |x, y| {
            let (x, y) = at(x, y);
            let fy = y * 900.;
            let hair = 0.5 * noise(x * 7., fy * 1.1, 1) + 0.32 * noise(x * 22., fy * 0.8, 2) + 0.18 * noise(x * 2.4, fy * 0.33, 3);
            // Long soft reflections, as of two windows in a workshop.
            let u = x / wide;
            let shine = (-((u - 0.3) / 0.2).powi(2)).exp() * 0.62 + (-((u - 0.82) / 0.12).powi(2)).exp() * 0.36;
            let base = if light { c(188, 191, 193) } else { c(74, 78, 81) };
            lit(base, 0.78 + shine * (0.8 + 0.3 * cloud(x * 2., y * 0.7, 2, 5)) + (hair - 0.5) * 0.26 - y * 0.12)
        }),
        2 => Canvas::draw(w, h, |x, y| {
            let (x, y) = at(x, y);
            // Threads are never quite straight and never equally thick.
            let n = 210.;
            let (a, b) = (x * n + (noise(x * 3., y * 26., 1) - 0.5) * 0.9, y * n + (noise(x * 26., y * 3., 2) - 0.5) * 0.9);
            let (i, j) = (a.floor() as i32, b.floor() as i32);
            let over = (i + j).rem_euclid(2) == 0;
            let (across, along, id) = if over { (a, b, hash(i, 0, 3)) } else { (b, a, hash(0, j, 4)) };
            let bend = ((along.fract() - 0.5) * 3.1416).cos();
            let round = ((across.fract() - 0.5) * 3.1416).cos();
            let spun = noise(across * 5., along * 1.3, 6) - 0.5;
            let slub = noise(if over { a } else { b }, (if over { b } else { a }) * 0.03, 7) - 0.5;
            let fold = cloud(x * 1.6 + y * 0.6, y * 0.9, 3, 8) - 0.5;
            let base = if light { c(222, 214, 198) } else { c(88, 96, 98) };
            lit(base, 0.62 + 0.3 * round.powf(0.6) * (0.55 + 0.45 * bend) + (id - 0.5) * 0.12 + spun * 0.13 + slub * 0.14 + fold * 0.3)
        }),
        3 => {
            // Lamps along a street, far out of focus. Placed in depth: the near ones are larger.
            let lamps: Vec<Lamp> = (0..62)
                .map(|k| {
                    let h = |s| hash(k, s, 77);
                    let near = h(1).powf(1.8);
                    let low = k % 5 < 3;
                    let color = match (h(2) * 10.) as usize {
                        0..=4 => c(255, 178, 96),
                        5 | 6 => c(255, 222, 176),
                        7 => c(226, 78, 58),
                        8 => c(150, 196, 190),
                        _ => c(236, 236, 224),
                    };
                    Lamp {
                        x: h(3) * wide * 1.1 - 0.05 * wide,
                        y: if low { 0.62 + (h(4) - 0.5) * 0.24 } else { 0.18 + h(4) * 0.36 },
                        r: 0.018 + near * 0.062,
                        color: lit(color, (0.2 + h(5) * 0.55) * (1. - near * 0.5)),
                    }
                })
                .collect();
            let far = if light { [c(214, 213, 206), c(182, 180, 172)] } else { [c(22, 27, 31), c(33, 29, 27)] };
            Canvas::draw(w, h, |x, y| {
                let (x, y) = at(x, y);
                let mut p = mix(far[0], far[1], smooth(0.25, 0.75, y + (cloud(x * 1.4, y, 2, 1) - 0.5) * 0.3));
                p = lit(p, 1. - 0.5 * smooth(0.72, 1.05, y));
                for l in &lamps {
                    let (dx, dy) = (x - l.x, y - l.y);
                    let d = (dx * dx + dy * dy).sqrt() / l.r;
                    if d < 1.12 {
                        // A lens draws a disc that is a little brighter at its rim.
                        let k = smooth(1.1, 0.93, d) * (0.74 + 0.26 * d * d) * if light { 0.4 } else { 0.8 };
                        p = std::array::from_fn(|i| 1. - (1. - p[i]) * (1. - l.color[i] * k));
                    }
                }
                lit(p, 1. + (hash((x * 1200.) as i32, (y * 1200.) as i32, 5) - 0.5) * 0.05)
            })
        }
        4 => {
            let (high, low) = if light { (c(176, 194, 203), c(243, 226, 202)) } else { (c(47, 62, 74), c(196, 141, 98)) };
            let (haze, near) = if light { (c(214, 209, 198), c(112, 124, 122)) } else { (c(134, 106, 86), c(17, 23, 25)) };
            Canvas::draw(w, h, |x, y| {
                let (x, y) = at(x, y);
                let streak = cloud(x * 1.1, y * 9., 4, 3) - 0.5;
                let t = (y / 0.6).clamp(0., 1.);
                let mut p = mix(high, low, (t * t * 0.9 + streak * 0.22 * t).clamp(0., 1.));
                for k in 0..5 {
                    let f = k as f32 / 4.;
                    let ridge = 0.5 + f * 0.36
                        - (cloud(x * (1.3 + f * 1.4) + f * 31., 0.5, 5, 20 + k) - 0.45) * (0.2 + 0.14 * f)
                        - cloud(x * (9. + 20. * f), 1.5, 3, 40 + k) * 0.012;
                    let inside = smooth(ridge - one * 0.8, ridge + one * 0.8, y);
                    if inside > 0. {
                        // Mist gathers at the foot of each ridge.
                        let deep = ((y - ridge) * 3.2).clamp(0., 1.);
                        let hill = mix(mix(haze, near, 0.2 + 0.8 * f), haze, deep * 0.4 * (1. - f));
                        p = mix(p, hill, inside);
                    }
                }
                lit(p, 1. + (hash((x * 1100.) as i32, (y * 1100.) as i32, 8) - 0.5) * 0.045)
            })
        }
        5 => {
            let (paper, line) = if light { (c(229, 228, 218), c(150, 140, 120)) } else { (c(52, 60, 58), c(132, 138, 124)) };
            let land = |x: f32, y: f32| cloud(x * 1.05 + 4., y * 1.05, 4, 12) * 21.;
            Canvas::draw(w, h, |x, y| {
                let (x, y) = at(x, y);
                let v = land(x, y);
                let e = one * 0.7;
                let slope = ((land(x + e, y) - v).hypot(land(x, y + e) - v) / 0.7).max(1e-5);
                // Same width on steep and flat ground, every fifth line stronger.
                let d = (v - v.round()).abs() / slope;
                let strong = (v.round() as i32).rem_euclid(5) == 0;
                let size = h as f32 / 900.;
                let k = smooth(if strong { 1.5 } else { 1. } * size.max(0.7) + 0.4, 0.2, d) * if strong { 0.75 } else { 0.42 };
                let p = mix(paper, line, k);
                lit(p, 1. + (v / 21. - 0.5) * 0.35 + (cloud(x * 420., y * 420., 2, 3) - 0.5) * 0.06)
            })
        }
        6 => {
            let wall = |x: f32, y: f32| {
                let (bx, by) = (x + 0.12 * cloud(x * 3., y * 3., 3, 5), y + 0.12 * cloud(x * 3., y * 3., 3, 6));
                let strokes = noise(bx * 9. + by * 3., by * 34. - bx * 12., 7);
                cloud(bx * 5., by * 5., 6, 1) + strokes * 0.12 + noise(x * 330., y * 330., 2) * 0.035
            };
            let base = if light { c(218, 215, 207) } else { c(96, 96, 93) };
            Canvas::draw(w, h, |x, y| {
                let (x, y) = at(x, y);
                let v = wall(x, y);
                // Light that grazes the wall from the upper left shows its relief.
                let e = 1.4 / 900.;
                let edge = (wall(x + e, y + e) - v) * 5.5;
                lit(base, 0.98 + (v - 0.5) * 0.36 - edge.clamp(-0.22, 0.22) - (x / wide - 0.35).abs() * 0.18)
            })
        }
        _ => {
            let base = if light { c(224, 216, 202) } else { c(66, 68, 69) };
            let sun = if light { c(255, 247, 228) } else { c(204, 168, 122) };
            Canvas::draw(w, h, |x, y| {
                let (x, y) = at(x, y);
                // The panes are projected at a slant. Far from the frame the edges get softer.
                let u = x - wide * 0.46 + (y - 0.5) * 0.42;
                let v = y - 0.5 + (x - wide * 0.46) * 0.16;
                let soft = 0.012 + 0.03 * (y + 0.1).max(0.);
                let slot = |p: f32, half: f32| smooth(half + soft, half - soft, p.abs());
                let mut sunny: f32 = 0.;
                for i in 0..3 {
                    for j in 0..3 {
                        sunny += slot(u - (i as f32 - 1.) * 0.27, 0.118) * slot(v - (j as f32 - 1.) * 0.285, 0.128);
                    }
                }
                // Leaves outside take some of it.
                let leaves = smooth(0.4, 0.66, cloud(u * 5., v * 5., 3, 31));
                sunny = sunny.min(1.) * (1. - 0.62 * leaves);
                let wall = 1. + (cloud(x * 260., y * 260., 3, 3) - 0.5) * 0.09 + (cloud(x * 2., y * 2., 3, 4) - 0.5) * 0.14;
                let p = mix(base, sun, sunny * if light { 0.85 } else { 0.7 });
                lit(p, wall * (1.04 - 0.22 * (x / wide - 0.45).abs() - 0.14 * y))
            })
        }
    }
}
