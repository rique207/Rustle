// The crab of Rustle and the pen that draws it: flat colors that sit a little beside an
// uneven ink line, like a print in two colors. No window, no clock, no other files.
pub type Pt = [f32; 2];
pub type Color = [f32; 3];
const fn hex(c: u32) -> Color {
    [(c >> 16 & 255) as f32 / 255., (c >> 8 & 255) as f32 / 255., (c & 255) as f32 / 255.]
}
pub const INK: Color = hex(0x211c1b);
pub const RUST: Color = hex(0xdd5a34);
pub const DEEP: Color = hex(0xb23f22);
pub const BONE: Color = hex(0xfbf4e4);
pub const CARD: Color = hex(0x8dadb4);

pub fn solid(c: Color) -> [u8; 4] {
    let [r, g, b] = c.map(|v| (v * 255. + 0.5) as u8);
    [r, g, b, 255]
}
// Puts a color over a premultiplied pixel.
pub fn lay(p: &mut [u8; 4], c: [u8; 4], a: f32) {
    for (p, c) in p.iter_mut().zip(c) {
        *p = (c as f32 * a + *p as f32 * (1. - a) + 0.5) as u8;
    }
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn hash(n: u32) -> f32 {
    let mut n = n.wrapping_mul(0x9e3779b1) ^ 0x5bd1e995;
    n = (n ^ n >> 15).wrapping_mul(0x2c1b3c6d);
    n = (n ^ n >> 12).wrapping_mul(0x297a2d39);
    ((n ^ n >> 15) & 0xffff) as f32 / 32767.5 - 1.
}
// Smooth noise from -1 to 1 along a line.
fn noise(seed: u32, x: f32) -> f32 {
    let i = x.floor();
    let t = x - i;
    let at = |k: f32| hash(seed.wrapping_mul(7919).wrapping_add(k as i32 as u32));
    mix(at(i), at(i + 1.), t * t * (3. - 2. * t))
}
// Moves, turns and stretches shapes on their way to the pixels.
#[derive(Clone, Copy)]
pub struct Map {
    at: Pt,
    x: Pt,
    y: Pt,
}
impl Map {
    pub fn new(x: f32, y: f32, scale: f32) -> Self {
        Self { at: [x, y], x: [scale, 0.], y: [0., scale] }
    }
    pub fn to(&self, p: Pt) -> Pt {
        std::array::from_fn(|i| self.at[i] + self.x[i] * p[0] + self.y[i] * p[1])
    }
    pub fn then(&self, at: Pt, turn: f32, w: f32, h: f32) -> Self {
        let (s, c) = turn.sin_cos();
        let axis = |a: f32, b: f32| std::array::from_fn(|i| self.x[i] * a + self.y[i] * b);
        Self { at: self.to(at), x: axis(c * w, s * w), y: axis(-s * h, c * h) }
    }
    fn size(&self) -> f32 {
        (self.x[0] * self.y[1] - self.x[1] * self.y[0]).abs().sqrt()
    }
}
// Premultiplied pixels, and the area that the lines drawn so far enclose in each of them.
#[derive(Clone)]
pub struct Sheet {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[u8; 4]>,
    area: Vec<f32>,
    rows: [usize; 2],
    cols: [usize; 2],
}
impl Sheet {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            px: vec![[0; 4]; w * h],
            area: vec![0.; (w + 2) * h],
            rows: [h, 0],
            cols: [w, 0],
        }
    }
    fn edge(&mut self, a: Pt, b: Pt) {
        let (dir, a, b) = if a[1] < b[1] { (1., a, b) } else { (-1., b, a) };
        let (w, high) = (self.w as f32, self.h as f32);
        if b[1] - a[1] < 1e-5 || b[1] <= 0. || a[1] >= high {
            return;
        }
        let slope = (b[0] - a[0]) / (b[1] - a[1]);
        let rows = a[1].max(0.) as usize..(b[1].min(high).ceil() as usize).min(self.h);
        let left = a[0].min(b[0]).clamp(0., w) as usize;
        self.rows = [self.rows[0].min(rows.start), self.rows[1].max(rows.end)];
        self.cols[0] = self.cols[0].min(left);
        self.cols[1] = self.cols[1].max((a[0].max(b[0]).clamp(0., w) as usize + 2).min(self.w));
        for y in rows {
            let (y0, y1) = (a[1].max(y as f32), b[1].min(y as f32 + 1.));
            let d = (y1 - y0) * dir;
            let at = |y: f32| (a[0] + slope * (y - a[1])).clamp(0., w);
            let (p, q) = (at(y0), at(y1));
            let (x0, x1) = (p.min(q), p.max(q));
            let row = &mut self.area[y * (self.w + 2)..(y + 1) * (self.w + 2)];
            let (first, last) = (x0 as usize, x1.ceil() as usize);
            if last <= first + 1 {
                let part = (x0 + x1) / 2. - first as f32;
                row[first] += d * (1. - part);
                row[first + 1] += d * part;
                continue;
            }
            // The share of each pixel that lies right of the line, as steps to the last one.
            let s = 0.5 / (x1 - x0);
            let (mut old, mut before) = (0., 0.);
            for x in first..=last {
                let u = x as f32 + 1. - x0;
                let v = (x as f32 + 1. - x1).max(0.);
                let sum = s * (u * u - v * v);
                row[x] += d * (sum - old - before);
                (before, old) = (sum - old, sum);
            }
        }
    }
    pub fn add(&mut self, shape: &[Pt]) {
        let mut twice = 0.;
        for (i, a) in shape.iter().enumerate() {
            let b = shape[(i + 1) % shape.len()];
            twice += a[0] * b[1] - a[1] * b[0];
        }
        // All shapes run the same way, so that those that overlap never cancel out.
        for (i, &a) in shape.iter().enumerate() {
            let b = shape[(i + 1) % shape.len()];
            if twice > 0. { self.edge(a, b) } else { self.edge(b, a) }
        }
    }
    // Colors everything added since the last time.
    pub fn fill(&mut self, c: Color) {
        let full = solid(c);
        let [x0, x1] = self.cols;
        for y in self.rows[0]..self.rows[1] {
            let row = &mut self.area[y * (self.w + 2)..(y + 1) * (self.w + 2)];
            let mut sum = 0f32;
            let px = &mut self.px[y * self.w..(y + 1) * self.w];
            for (p, d) in px[x0..x1.max(x0)].iter_mut().zip(&row[x0..]) {
                sum += d;
                let a = sum.abs().min(1.);
                if a > 0.997 {
                    *p = full;
                } else if a > 0.003 {
                    lay(p, full, a);
                }
            }
            row[x0..(x1 + 2).max(x0)].fill(0.);
        }
        (self.rows, self.cols) = ([self.h, 0], [self.w, 0]);
    }
    fn disc(&mut self, at: Pt, r: f32) {
        let n = 10 + (r * 1.5) as usize;
        let shape: Vec<Pt> = (0..n)
            .map(|k| {
                let (s, c) = (k as f32 / n as f32 * std::f32::consts::TAU).sin_cos();
                [at[0] + c * r, at[1] + s * r]
            })
            .collect();
        self.add(&shape);
    }
    // A brush along points on the page, as wide as it says at each of them.
    pub fn brush(&mut self, line: &[Pt], wide: impl Fn(usize) -> f32, closed: bool) {
        let n = line.len();
        let side = |i: usize| -> [Pt; 2] {
            let a = line[if i > 0 { i - 1 } else if closed { n - 2 } else { 0 }];
            let b = line[if i + 1 < n { i + 1 } else if closed { 1 } else { i }];
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let k = wide(i) / 2. / (dx * dx + dy * dy).sqrt().max(1e-6);
            let p = line[i];
            [[p[0] - dy * k, p[1] + dx * k], [p[0] + dy * k, p[1] - dx * k]]
        };
        let mut old = side(0);
        for i in 1..n {
            let new = side(i);
            self.add(&[old[0], new[0], new[1], old[1]]);
            old = new;
            // A sharp turn is rounded, or its tip would look cut.
            let (a, p, b) = (line[i - 1], line[i], line[if i + 1 < n { i + 1 } else { 1 }]);
            let (u, v) = ([p[0] - a[0], p[1] - a[1]], [b[0] - p[0], b[1] - p[1]]);
            let far = |v: Pt| (v[0] * v[0] + v[1] * v[1]).sqrt();
            if (closed || i + 1 < n) && u[0] * v[0] + u[1] * v[1] < 0.8 * far(u) * far(v) {
                self.disc(p, wide(i) / 2.);
            }
        }
        if !closed {
            self.disc(line[0], wide(0) / 2.);
            self.disc(line[n - 1], wide(n - 1) / 2.);
        }
    }
}
// A smooth line through the points. The third number is 1 where it turns a corner.
fn curve(points: &[[f32; 3]], closed: bool) -> Vec<Pt> {
    let n = points.len();
    let steps = 7;
    let mut out = vec![];
    let slope = |i: usize| -> Pt {
        let (a, b) = if closed {
            (points[(i + n - 1) % n], points[(i + 1) % n])
        } else {
            (points[i.saturating_sub(1)], points[(i + 1).min(n - 1)])
        };
        let k = 0.5 * (1. - points[i][2]);
        [(b[0] - a[0]) * k, (b[1] - a[1]) * k]
    };
    for i in 0..if closed { n } else { n - 1 } {
        let j = (i + 1) % n;
        let (a, b, u, v) = (points[i], points[j], slope(i), slope(j));
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            let (t2, t3) = (t * t, t * t * t);
            out.push(std::array::from_fn(|k| {
                a[k] * (2. * t3 - 3. * t2 + 1.)
                    + u[k] * (t3 - 2. * t2 + t)
                    + b[k] * (3. * t2 - 2. * t3)
                    + v[k] * (t3 - t2)
            }));
        }
    }
    let end = if closed { points[0] } else { points[n - 1] };
    out.push([end[0], end[1]]);
    out
}
// Ink is this wide, in units of the crab.
const LINE: f32 = 1.05;
// How far the colors slipped in the press.
const SLIP: Pt = [0.95, 0.6];

pub struct Pen {
    // Each drawing has a hand of its own.
    pub seed: u32,
    pub weight: f32,
    // For pictures of a few pixels: a face with claws, without limbs and fine lines.
    pub tiny: bool,
}
impl Pen {
    pub fn shape(&self, s: &mut Sheet, m: &Map, points: &[[f32; 3]], fill: Option<Color>, id: u32) {
        let line = curve(points, true);
        if let Some(c) = fill {
            let k = m.size();
            let to = |p: Pt| {
                let p = m.to(p);
                [p[0] + SLIP[0] * k, p[1] + SLIP[1] * k]
            };
            s.add(&line.iter().map(|&p| to(p)).collect::<Vec<_>>());
            s.fill(c);
        }
        self.trace(s, m, &line, id, true, 1.);
    }
    fn trace(&self, s: &mut Sheet, m: &Map, line: &[Pt], id: u32, closed: bool, k: f32) {
        let n = line.len();
        let seed = id * 31 + self.seed;
        let shift = |i: usize, way: u32| {
            // The end meets the start.
            let i = if closed && i == n - 1 { 0 } else { i };
            noise(seed + way, i as f32 * 0.23) * 0.16
        };
        let page: Vec<Pt> = line
            .iter()
            .enumerate()
            .map(|(i, p)| m.to([p[0] + shift(i, 1), p[1] + shift(i, 2)]))
            .collect();
        let unit = m.size() * LINE * self.weight * k;
        s.brush(
            &page,
            |i| {
                // The pen leans on the lower right side.
                let (a, b) = (page[i.saturating_sub(1)], page[(i + 1).min(n - 1)]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let lean = (dy - dx) / (dx * dx + dy * dy).sqrt().max(1e-6);
                unit * (1. + 0.3 * lean + 0.22 * noise(seed + 3, i as f32 * 0.31))
            },
            closed,
        );
        s.fill(INK);
    }
    // A leg or an arm: a round bar with ink around it, thinner at its end.
    fn limb(&self, s: &mut Sheet, m: &Map, joints: &[[f32; 3]], w: [f32; 2], fill: Color, id: u32) {
        let line = curve(joints, false);
        let n = line.len() as f32 - 1.;
        let k = m.size();
        let page: Vec<Pt> = line.iter().map(|&p| m.to(p)).collect();
        let edge = LINE * self.weight;
        let wide = |i: usize| {
            mix(w[0], w[1], i as f32 / n) + 0.2 * noise(id * 31 + self.seed, i as f32 * 0.4)
        };
        s.brush(&page, |i| (wide(i) + edge * 1.8) * k, false);
        s.fill(INK);
        s.brush(&page, |i| (wide(i) - 0.1).max(0.2) * k, false);
        s.fill(fill);
    }
}
#[derive(Clone, Copy)]
pub struct Claw {
    // Where the wrist is, from the middle of the shell. Outwards is always positive.
    pub hand: Pt,
    // Where it points: 0 outwards, up is negative.
    pub aim: f32,
    pub open: f32,
}
#[derive(Clone, Copy)]
pub struct Pose {
    // Middle of the shell above the ground between the feet, and how it leans.
    pub body: Pt,
    pub tilt: f32,
    // Below 0 it is pressed flat.
    pub tall: f32,
    // Tips of the feet: three on the left from the inside, then three on the right.
    pub feet: [Pt; 6],
    pub claws: [Claw; 2],
    // How far the eyes trail behind the shell.
    pub trail: Pt,
    pub look: Pt,
    // 1 open, 0 shut.
    pub lids: f32,
    // The headphones slip when it stops.
    pub phones: f32,
}
pub const FEET: [Pt; 6] = [[-12., 0.3], [-20.5, -0.4], [-28., 0.2], [12.5, 0.2], [20., -0.5], [28.5, 0.3]];
pub const HEIGHT: f32 = 13.;
pub const RESTING: Pose = Pose {
    body: [0., -HEIGHT],
    tilt: 0.,
    tall: 0.,
    feet: FEET,
    claws: [
        Claw { hand: [21., -3.5], aim: -1.25, open: 0.35 },
        Claw { hand: [21.5, -2.5], aim: -1.05, open: 0.5 },
    ],
    trail: [0.; 2],
    look: [0.; 2],
    lids: 1.,
    phones: 0.,
};
// The joint between two bones, on the side that `bend` says.
fn joint(a: Pt, b: Pt, long: [f32; 2], bend: f32) -> Pt {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let d = (dx * dx + dy * dy).sqrt().max(1e-4);
    let reach = d.min(long[0] + long[1] - 0.01);
    let along = (long[0] * long[0] - long[1] * long[1] + reach * reach) / (2. * reach);
    let off = (long[0] * long[0] - along * along).max(0.).sqrt() * bend;
    [a[0] + dx / d * along - dy / d * off, a[1] + dy / d * along + dx / d * off]
}
// The origin of the map is on the ground, in the middle of the feet when it rests.
pub fn draw(s: &mut Sheet, m: &Map, pose: &Pose, pen: &Pen) {
    let body = m.then(pose.body, pose.tilt, 1. - pose.tall * 0.6, 1. + pose.tall);
    // The same place on the shell, in units of the ground.
    let shell = {
        let (sin, cos) = pose.tilt.sin_cos();
        let (w, h) = (1. - pose.tall * 0.6, 1. + pose.tall);
        move |p: Pt| {
            let (x, y) = (p[0] * w, p[1] * h);
            [pose.body[0] + x * cos - y * sin, pose.body[1] + x * sin + y * cos]
        }
    };
    for i in [2usize, 5, 1, 4, 0, 3].into_iter().filter(|_| !pen.tiny) {
        let side = if i < 3 { -1. } else { 1. };
        let k = (i % 3) as f32;
        let hip = shell([side * (7. + k * 2.6), 5.5 - k * 1.6]);
        let foot = pose.feet[i];
        let knee = joint(hip, foot, [7. + k * 2.2, 10.5 + k * 2.4], -side);
        let c = if i % 3 == 1 { DEEP } else { RUST };
        let joints = [[hip[0], hip[1], 0.], [knee[0], knee[1], 0.7], [foot[0], foot[1], 0.]];
        pen.limb(s, m, &joints, [3.1, 0.7], c, 40 + i as u32);
    }
    // The band runs behind the eyes.
    let slip = pose.phones;
    let head = body.then([slip * 0.4, slip.abs() * 0.5], slip * 0.03, 1., 1.);
    let band = [[-16.6, -1., 0.], [-14.6, -11.8, 0.], [-7.6, -18.6, 0.], [0.4, -20.4, 0.], [8.2, -18.4, 0.], [15., -11.4, 0.], [16.8, -1., 0.]];
    pen.limb(s, &head, &band, if pen.tiny { [3.4; 2] } else { [2.5; 2] }, BONE, 21);
    for (i, side) in [-1f32, 1.].into_iter().enumerate() {
        let lag = [pose.trail[0] * (1. - 0.18 * i as f32), pose.trail[1]];
        let eye = [side * 5.4 + lag[0], -13.4 + lag[1] - 0.5 * i as f32];
        let mid = [side * 4.9 + lag[0] * 0.35, -9.5, 0.];
        pen.limb(s, &body, &[[side * 4.3, -5., 0.], mid, [eye[0], eye[1], 0.]], [2.2, 1.7], RUST, 30 + i as u32);
        let grown = if pen.tiny { 1.3 } else { 1. };
        let at = body.then(eye, pose.tilt * 0.4, grown, grown);
        let r = 3.9;
        let ball = [[-r, 0.1, 0.], [-r * 0.66, -r * 0.8, 0.], [0.1, -r * 1.06, 0.], [r * 0.74, -r * 0.76, 0.], [r, 0., 0.], [r * 0.7, r * 0.74, 0.], [0., r, 0.], [-r * 0.74, r * 0.7, 0.]];
        let open = pose.lids > 0.25;
        pen.shape(s, &at, &ball, Some(if open { BONE } else { RUST }), 32 + i as u32);
        if open {
            let p = at.to([pose.look[0], pose.look[1] + (1. - pose.lids)]);
            let k = at.size();
            s.brush(&[[p[0], p[1] - 0.7 * k * pose.lids], [p[0], p[1] + 0.7 * k * pose.lids]], |_| 3. * k, false);
            s.fill(INK);
            if pose.lids < 0.9 {
                // The lid on its way down.
                let y = r * (0.9 - 1.6 * pose.lids);
                let x = (r * r - y * y).max(0.).sqrt();
                let cap = [[-x, y, 1.], [-r * 0.8, -r * 0.62, 0.], [0., -r * 1.04, 0.], [r * 0.8, -r * 0.62, 0.], [x, y, 1.], [0., y + 0.7, 0.]];
                pen.shape(s, &at, &cap, Some(RUST), 38 + i as u32);
            }
        } else {
            let lid = curve(&[[-2.2, 0.2, 0.], [0., 1.3, 0.], [2.3, 0.1, 0.]], false);
            pen.trace(s, &at, &lid, 36 + i as u32, false, 0.95);
        }
    }
    for (i, side) in [-1f32, 1.].into_iter().enumerate() {
        let cup = head.then([side * 17., 1.2], side * 0.05, side, 1.);
        let pad = [[-2.6, -5.4, 0.3], [1.4, -5.7, 0.3], [3.3, -3., 0.], [3.4, 3.2, 0.], [1.3, 5.8, 0.3], [-2.7, 5.4, 0.3]];
        pen.shape(s, &cup, &pad, Some(BONE), 24 + i as u32);
    }
    let hands = [-1f32, 1.].map(|side| {
        let c = pose.claws[(side > 0.) as usize];
        shell([side * c.hand[0], c.hand[1]])
    });
    for (i, side) in [-1f32, 1.].into_iter().enumerate() {
        if pen.tiny {
            break;
        }
        let (at, hand) = (shell([side * 11., 5.]), hands[i]);
        let elbow = joint(at, hand, [8.6, 8.], side);
        let joints = [[at[0], at[1], 0.], [elbow[0], elbow[1], 0.4], [hand[0], hand[1], 0.]];
        pen.limb(s, m, &joints, [3.4, 3.], RUST, 50 + i as u32);
    }
    let top = [[-15.2, 1.6, 0.], [-13.4, -4.2, 0.], [-7.8, -8.1, 0.], [0.2, -9., 0.], [8.2, -8., 0.], [13.7, -4., 0.], [15.4, 1.8, 0.], [12.2, 6.7, 0.], [6., 9.4, 0.], [-0.6, 10., 0.], [-7., 9.2, 0.], [-12.4, 6.4, 0.]];
    let under = [[-14.6, 3.2, 1.], [-7.4, 6.2, 0.], [0.6, 7., 0.], [8., 6., 0.], [15., 2.8, 1.], [12.2, 6.7, 0.], [6., 9.4, 0.], [-0.6, 10., 0.], [-7., 9.2, 0.], [-12.4, 6.4, 0.]];
    let place = |p: Pt| {
        let (p, k) = (body.to(p), body.size());
        [p[0] + SLIP[0] * k, p[1] + SLIP[1] * k]
    };
    s.add(&curve(&top, true).iter().map(|&p| place(p)).collect::<Vec<_>>());
    s.fill(RUST);
    s.add(&curve(&under, true).iter().map(|&p| place(p)).collect::<Vec<_>>());
    s.fill(DEEP);
    pen.shape(s, &body, &top, None, 1);
    // A small mouth, a little off the middle.
    if !pen.tiny {
        let mouth = curve(&[[-3.2, 0.9, 0.], [-1.6, 2.2, 0.], [1., 2.4, 0.], [3.2, 0.8, 0.]], false);
        pen.trace(s, &body, &mouth, 5, false, 0.9);
    }
    for (i, side) in [-1f32, 1.].into_iter().enumerate() {
        let claw = pose.claws[i];
        let big = [0.86, 1.12][i];
        let turn = pose.tilt + if side > 0. { claw.aim } else { -claw.aim };
        let hold = m.then(hands[i], turn, side * big, big);
        let hinge = hold.then([7., -2.6], -0.1 - claw.open * 0.75, 1., 1.);
        let thumb = [[-1.6, 1.8, 0.], [-1.6, -2.4, 0.], [2.6, -4.8, 0.], [7.6, -3.8, 0.], [11.4, 0.8, 1.], [6.6, -0.2, 0.], [3., 1.4, 0.]];
        pen.shape(s, &hinge, &thumb, Some(RUST), 60 + i as u32);
        let palm = [[-1.6, -2., 0.], [1.6, -5., 0.], [6., -5.4, 0.], [9.4, -2.6, 0.6], [12.8, -0.8, 0.], [18.4, -2.4, 1.], [16.6, 2.6, 0.], [11.2, 5.6, 0.], [5., 5.8, 0.], [0., 3.4, 0.]];
        pen.shape(s, &hold, &palm, Some(RUST), 64 + i as u32);
    }
}
fn straight(s: &Sheet) -> Vec<u8> {
    let up = |v: u8, a: u8| (v as f32 * 255. / a.max(1) as f32 + 0.5) as u8;
    s.px.iter().flat_map(|&[r, g, b, a]| [up(r, a), up(g, a), up(b, a), a]).collect()
}
// The crab alone as a square picture with straight alpha.
pub fn mark(n: usize) -> Vec<u8> {
    let mut s = Sheet::new(n, n);
    let k = n as f32;
    let m = Map::new(k * 0.485, k * 0.77, k / 67.);
    let weight = 1. + (12. / k).min(0.3);
    draw(&mut s, &m, &RESTING, &Pen { seed: 0, weight, tiny: false });
    straight(&s)
}
// The sign of the program for Windows: the crab of the opening in as few strokes as possible.
fn sign(s: &mut Sheet, m: &Map, weight: f32, smile: bool) {
    let pen = Pen { seed: 0, weight, tiny: false };
    // Color right up to the line: no slip of the print, no shadow.
    let part = |s: &mut Sheet, m: &Map, points: &[[f32; 3]], c: Color, id: u32| {
        s.add(&curve(points, true).iter().map(|&p| m.to(p)).collect::<Vec<_>>());
        s.fill(c);
        pen.shape(s, m, points, None, id);
    };
    for side in [-1f32, 1.] {
        pen.limb(s, m, &[[side * 9., 4., 0.], [side * 17., 2., 0.6], [side * 18., -6., 0.]], [4.2, 3.6], RUST, 50);
    }
    for side in [-1f32, 1.] {
        let eye = m.then([side * 5.7, -10.6], 0., side, 1.);
        let r = 5.7;
        let ball = [[-r, 0., 0.], [-r * 0.7, -r * 0.74, 0.], [0., -r * 1.05, 0.], [r * 0.72, -r * 0.74, 0.], [r, 0., 0.], [r * 0.7, r * 0.72, 0.], [0., r, 0.], [-r * 0.7, r * 0.72, 0.]];
        part(s, &eye, &ball, BONE, 32);
        s.disc(m.to([side * 4.9, -10.2]), 2.5 * m.size());
        s.fill(INK);
    }
    let shell = [[-15., 2., 0.], [-12.6, -4., 0.], [-7., -6.6, 0.], [0., -7.2, 0.], [7., -6.6, 0.], [12.6, -4., 0.], [15., 2., 0.], [12.2, 9., 0.], [6.2, 12.8, 0.], [0., 13.4, 0.], [-6.2, 12.8, 0.], [-12.2, 9., 0.]];
    part(s, m, &shell, RUST, 1);
    if smile {
        let mouth = curve(&[[-3.6, 2.4, 0.], [0., 4.8, 0.], [3.6, 2.4, 0.]], false);
        pen.trace(s, m, &mouth, 5, false, 0.95);
    }
    for side in [-1f32, 1.] {
        // One line around the whole claw.
        let claw = m.then([side * 18.8, -11.6], side * 0.12, side, 1.);
        let edge = [[-3.4, 5.6, 0.], [-7.4, 0.6, 0.], [-6.8, -6., 0.], [-2.6, -11.4, 1.], [-0.6, -3., 1.], [4.6, -12.6, 1.], [8., -5.4, 0.], [7.2, 1.6, 0.], [3., 5.8, 0.]];
        part(s, &claw, &edge, RUST, 64);
    }
}
pub fn icon(n: usize) -> Vec<u8> {
    let k = n as f32;
    let weight = 1.35 + (14. / k).min(0.45);
    // Drawn once to see how far it reaches, so that it fills the picture from the middle.
    const TRY: usize = 240;
    let mut first = Sheet::new(TRY, TRY);
    sign(&mut first, &Map::new(120., 120., 3.), weight, n >= 48);
    let [mut lo, mut hi] = [[TRY as f32; 2], [0f32; 2]];
    for (i, _) in first.px.iter().enumerate().filter(|p| p.1[3] > 100) {
        for (j, v) in [i % TRY, i / TRY].into_iter().enumerate() {
            lo[j] = lo[j].min(v as f32);
            hi[j] = hi[j].max(v as f32 + 1.);
        }
    }
    let grow = k * 0.98 / (hi[0] - lo[0]).max(hi[1] - lo[1]);
    let [x, y] = [0, 1].map(|j| k / 2. + (120. - (lo[j] + hi[j]) / 2.) * grow);
    let mut s = Sheet::new(n, n);
    sign(&mut s, &Map::new(x, y, 3. * grow), weight, n >= 48);
    straight(&s)
}
#[test]
fn the_icon_is_in_the_middle() {
    for n in [32usize, 48, 64, 256] {
        let px = icon(n);
        let on: Vec<usize> = (0..n * n).filter(|i| px[i * 4 + 3] > 100).collect();
        for at in [|i: usize, n: usize| i % n, |i: usize, n: usize| i / n] {
            let (a, b) = on.iter().fold((n, 0), |s, &i| (s.0.min(at(i, n)), s.1.max(at(i, n))));
            assert!(a.abs_diff(n - 1 - b) <= 1 + n / 100, "{n}: {a} {b}");
        }
    }
}
