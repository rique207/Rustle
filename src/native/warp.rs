// Bends time and volume over one or two bars, locked to the song.
use super::*;

pub const CELLS: usize = 32;
// The furthest a cell can reach back, in sixteenth notes.
pub const REACH: f32 = 16.;
pub const LENGTH: usize = 0;
pub const SMOOTH: usize = 1;
const TIME: usize = 2;
const LEVEL: usize = TIME + CELLS * 2;
const COUNT: usize = LEVEL + CELLS * 2;

// Each cell lasts a sixteenth and goes in a straight line from its start to its end.
pub fn time(cell: usize) -> usize {
    TIME + cell * 2
}
pub fn level(cell: usize) -> usize {
    LEVEL + cell * 2
}
macro_rules! cells {
    ($name:literal $max:literal $start:literal: $($n:literal)*) => {
        [$(
            param(concat!($name, " ", $n, " start"), 0., $max, $start, Factor),
            param(concat!($name, " ", $n, " end"), 0., $max, $start, Factor),
        )*]
    };
}
pub static PARAMS: [Param; COUNT] = {
    let time = cells!("Time" 16. 0.: 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32);
    let level = cells!("Volume" 1. 1.: 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32);
    let mut all = [param("Length", 0., 1., 0., Choice(&["1 bar", "2 bars"])); COUNT];
    all[SMOOTH] = param("Smooth", 0.5, 40., 4., Ms);
    let mut i = 0;
    while i < CELLS * 2 {
        all[TIME + i] = time[i];
        all[LEVEL + i] = level[i];
        i += 1;
    }
    all
};
pub fn length(v: &[f32]) -> usize {
    if v[LENGTH] > 0.5 {
        32
    } else {
        16
    }
}
type Curve = fn(f32) -> f32;
// How far back to play at each moment of a bar.
pub const TIMES: [(&str, Curve); 9] = [
    ("Straight", |_| 0.),
    ("Half time", |t| t % 8. / 2.),
    ("Half time, long", |t| t / 2.),
    ("Repeat beat", |t| (t / 4.).floor() * 4.),
    ("Repeat 1/8", |t| (t % 8. / 2.).floor() * 2.),
    ("Stutter end", |t| (t - 12.).max(0.).floor()),
    ("Reverse end", |t| (t - 12.).max(0.) * 2.),
    ("Tape stop", |t| ((t - 8.).max(0.) / 8.).powi(2) * 4.),
    ("Scratch", |t| {
        if t < 12. {
            0.
        } else {
            0.75 * (1. - ((t - 12.) * PI).cos())
        }
    }),
];
pub const LEVELS: [(&str, Curve); 8] = [
    ("Full", |_| 1.),
    ("Pump", |t| ((t % 4.) / 2.8).min(1.).powf(0.8)),
    ("Gate 1/8", |t| (t % 4. < 2.) as u8 as f32),
    ("Gate 1/16", |t| (t % 2. < 1.) as u8 as f32),
    ("Trance", |t| [1., 0., 1., 1., 0., 1., 0., 1., 1., 0., 1., 0., 1., 1., 0., 1.][t as usize % 16]),
    ("Chop", |t| (t % 3. < 2.) as u8 as f32),
    ("Fade in", |t| t / 16.),
    ("Cut end", |t| (t < 12.) as u8 as f32),
];
pub fn fill(v: &mut [f32], at: fn(usize) -> usize, curve: Curve) {
    for cell in 0..CELLS {
        let t = (cell % 16) as f32;
        let p = at(cell);
        v[p] = curve(t);
        v[p + 1] = curve(t + 0.999);
        // Straight lines inside a cell need clean ends.
        let max = PARAMS[p].max;
        for x in &mut v[p..p + 2] {
            *x = ((*x * 100.).round() / 100.).clamp(0., max);
        }
    }
}
fn at(v: &[f32], first: usize, pos: f32) -> f32 {
    let i = pos as usize % CELLS;
    let (a, b) = (v[first + i * 2], v[first + i * 2 + 1]);
    a + (b - a) * pos.fract()
}
pub fn back(v: &[f32], pos: f32) -> f32 {
    at(v, TIME, pos)
}
pub fn loud(v: &[f32], pos: f32) -> f32 {
    at(v, LEVEL, pos)
}
pub struct Warp {
    ring: Vec<Frame>,
    n: usize,
    // Samples back from now: the head in use and the one fading out.
    head: f32,
    old: f32,
    fade: f32,
    gain: f32,
}
impl Warp {
    pub fn new(step: f32) -> Self {
        Self {
            ring: vec![[0.; 2]; (step * REACH) as usize + 8],
            n: 0,
            head: 0.,
            old: 0.,
            fade: 0.,
            gain: 1.,
        }
    }
    fn read(&self, back: f32) -> Frame {
        let size = self.ring.len();
        let back = back.clamp(0., size as f32 - 4.);
        let (i, u) = (back as usize, back.fract());
        let at = |k: usize| self.ring[(self.n + size - k) % size];
        if u == 0. {
            return at(i);
        }
        let (l, a, b, r) = (at(i.saturating_sub(1)), at(i), at(i + 1), at(i + 2));
        std::array::from_fn(|k| {
            let (l, a, b, r) = (l[k], a[k], b[k], r[k]);
            a + 0.5 * u * (b - l + u * (2. * l - 5. * a + 4. * b - r + u * (3. * (a - b) + r - l)))
        })
    }
    // `pos` is the place in the pattern and `step` the length of a sixteenth in samples.
    pub fn run(&mut self, x: Frame, v: &[f32], pos: f32, step: f32, sr: f32) -> Frame {
        self.n = (self.n + 1) % self.ring.len();
        self.ring[self.n] = x;
        let goal = back(v, pos) * step;
        // A jump in time blends into the new place instead of clicking.
        if (goal - self.head).abs() > 24. {
            self.old = self.head;
            self.fade = 1.;
        }
        self.head = goal;
        let mut y = self.read(goal);
        if self.fade > 0. {
            let z = self.read(self.old);
            let w = 0.5 - 0.5 * (PI * self.fade).cos();
            y = std::array::from_fn(|k| y[k] + (z[k] - y[k]) * w);
            self.fade -= 1000. / (v[SMOOTH] * sr);
        }
        let want = loud(v, pos);
        self.gain = snap(self.gain + (want - self.gain) * (1. - (-2500. / (v[SMOOTH] * sr)).exp()));
        y.map(|s| s * self.gain)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const STEP: f32 = 6000.;
    // Feeds a ramp, so every output sample tells when it was recorded.
    fn heard(times: usize, levels: usize) -> Vec<f32> {
        let mut v = Kind::Warp.values(&[]);
        fill(&mut v, time, TIMES[times].1);
        fill(&mut v, level, LEVELS[levels].1);
        let mut w = Warp::new(STEP);
        (0..STEP as usize * 32)
            .map(|i| {
                let t = i as f32 / STEP;
                w.run([t; 2], &v, t % 16., STEP, 48000.)[0]
            })
            .collect()
    }
    #[test]
    fn time_is_bent_in_place() {
        let at = |list: &[f32], step: f32| list[(step * STEP) as usize];
        let plain = heard(0, 0);
        assert!((at(&plain, 21.5) - 21.5).abs() < 1e-3);
        // Half speed: after four steps only two have been heard.
        let half = heard(1, 0);
        assert!((at(&half, 20.) - 18.).abs() < 0.05, "{}", at(&half, 20.));
        // The first beat again in the second one.
        let again = heard(3, 0);
        assert!((at(&again, 22.) - 18.).abs() < 0.05);
        // Backwards during the last beat.
        let reverse = heard(6, 0);
        assert!((at(&reverse, 30.) - 26.).abs() < 0.1, "{}", at(&reverse, 30.));
    }
    #[test]
    fn volume_follows_the_pattern() {
        let gate = heard(0, 2);
        assert!((gate[(17.5 * STEP) as usize] - 17.5).abs() < 0.01);
        assert!(gate[(19.5 * STEP) as usize].abs() < 0.01);
    }
}
