// Bends time and volume over one or two bars, locked to the song.
use super::*;

pub const CELLS: usize = 32;
// The furthest a cell can reach back, in sixteenth notes.
pub const REACH: f32 = 16.;
pub const LENGTH: usize = 0;
pub const SMOOTH: usize = 1;
const TIME: usize = 2;
const LEVEL: usize = TIME + CELLS * 2;
// Songs from before the points keep their steps until somebody edits them.
const USED: usize = LEVEL + CELLS * 2;
const DOTS: usize = USED + 2;
// A line has so many points at most.
pub const MOST: usize = 64;
const COUNT: usize = DOTS + MOST * 6;

// How a line goes on after a point. Up to 1 it is bent, and 0 is straight.
pub const LINE: f32 = 0.;
pub const STEP: f32 = 2.;
pub const SOFT: f32 = 3.;
// Where in the pattern, in sixteenths, the value, and how it goes on.
pub type Dot = [f32; 3];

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
macro_rules! dots {
    ($name:literal $max:literal: $($n:literal)*) => {
        [$(
            param(concat!($name, " point ", $n, " place"), 0., 32., 0., Factor),
            param(concat!($name, " point ", $n, " value"), 0., $max, 0., Factor),
            param(concat!($name, " point ", $n, " shape"), -1., 3., 0., Factor),
        )*]
    };
}
pub static PARAMS: [Param; COUNT] = {
    let time = cells!("Time" 16. 0.: 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32);
    let level = cells!("Volume" 1. 1.: 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32);
    let a = dots!("Time" 16.: 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61 62 63 64);
    let b = dots!("Volume" 1.: 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61 62 63 64);
    let mut all = [param("Length", 0., 1., 0., Choice(&["1 bar", "2 bars"])); COUNT];
    all[SMOOTH] = param("Smooth", 0.5, 40., 4., Ms);
    let mut i = 0;
    while i < CELLS * 2 {
        all[TIME + i] = time[i];
        all[LEVEL + i] = level[i];
        i += 1;
    }
    all[USED] = param("Time points", 0., MOST as f32, 0., Factor);
    all[USED + 1] = param("Volume points", 0., MOST as f32, 0., Factor);
    i = 0;
    while i < MOST * 3 {
        all[DOTS + i] = a[i];
        all[DOTS + MOST * 3 + i] = b[i];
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
type Look = fn() -> Vec<Dot>;
fn steps(list: &[(f32, f32)], end: f32) -> Vec<Dot> {
    list.iter().map(|(x, v)| [*x, *v, STEP]).chain([[16., end, LINE]]).collect()
}
fn gate(on: f32, every: f32) -> Vec<Dot> {
    let n = (16. / every).ceil() as usize;
    let all: Vec<_> = (0..n).flat_map(|k| [(k as f32 * every, 1.), (k as f32 * every + on, 0.)]).filter(|v| v.0 < 16.).collect();
    steps(&all, all.last().unwrap().1)
}
// How far back to play at each moment of a bar.
pub const TIMES: [(&str, Look); 9] = [
    ("Straight", || vec![[0., 0., LINE], [16., 0., LINE]]),
    ("Half time", || vec![[0., 0., LINE], [8., 4., LINE], [8., 0., LINE], [16., 4., LINE]]),
    ("Half time, long", || vec![[0., 0., LINE], [16., 8., LINE]]),
    ("Repeat beat", || steps(&[(0., 0.), (4., 4.), (8., 8.), (12., 12.)], 12.)),
    ("Repeat 1/8", || steps(&[(0., 0.), (2., 2.), (4., 4.), (6., 6.), (8., 0.), (10., 2.), (12., 4.), (14., 6.)], 6.)),
    ("Stutter end", || steps(&[(0., 0.), (13., 1.), (14., 2.), (15., 3.)], 3.)),
    ("Reverse end", || vec![[0., 0., LINE], [12., 0., LINE], [16., 8., LINE]]),
    ("Tape stop", || vec![[0., 0., LINE], [8., 0., bend(0.25)], [16., 4., LINE]]),
    ("Scratch", || vec![[0., 0., LINE], [12., 0., SOFT], [13., 1.5, SOFT], [14., 0., SOFT], [15., 1.5, SOFT], [16., 0., LINE]]),
];
pub const LEVELS: [(&str, Look); 8] = [
    ("Full", || vec![[0., 1., LINE], [16., 1., LINE]]),
    ("Pump", || (0..4).map(|k| k as f32 * 4.).flat_map(|x| [[x, 0., bend(0.6)], [x + 2.8, 1., LINE], [x + 4., 1., LINE]]).collect()),
    ("Gate 1/8", || gate(2., 4.)),
    ("Gate 1/16", || gate(1., 2.)),
    ("Trance", || steps(&[(0., 1.), (1., 0.), (2., 1.), (4., 0.), (5., 1.), (6., 0.), (7., 1.), (9., 0.), (10., 1.), (11., 0.), (12., 1.), (14., 0.), (15., 1.)], 1.)),
    ("Chop", || gate(2., 3.)),
    ("Fade in", || vec![[0., 0., LINE], [16., 1., LINE]]),
    ("Cut end", || steps(&[(0., 1.), (12., 0.)], 0.)),
];
// The bend that goes through this height half way, between 0 and 1.
pub fn bend(half: f32) -> f32 {
    (2. * (1. / half.clamp(0.018, 0.982) - 1.).ln() / 8.).clamp(-1., 1.)
}
// How much of the way is done at this part of it.
pub fn way(shape: f32, u: f32) -> f32 {
    if shape > 2.5 {
        0.5 - 0.5 * (PI * u).cos()
    } else if shape > 1.5 {
        0.
    } else if shape.abs() < 0.005 {
        u
    } else {
        let k = shape.clamp(-1., 1.) * 8.;
        (k * u).exp_m1() / k.exp_m1()
    }
}
fn place(volume: bool) -> usize {
    DOTS + volume as usize * MOST * 3
}
// The points of one of the two lines. The first and the last are its ends.
pub fn dots(v: &[f32], volume: bool) -> Vec<Dot> {
    let (n, end) = (v[USED + volume as usize] as usize, length(v) as f32);
    let mut all: Vec<Dot> = if n > 1 {
        v[place(volume)..].chunks_exact(3).take(n.min(MOST)).map(|d| [d[0], d[1], d[2]]).collect()
    } else {
        let first = |k: usize| if volume { level(k) } else { time(k) };
        let mut all: Vec<Dot> = vec![];
        for k in 0..end as usize {
            let (a, b) = (v[first(k)], v[first(k) + 1]);
            // Steps are held, so they look the way they were drawn.
            let (flat, x) = (a == b, k as f32);
            let goes_on = all.last().is_some_and(|l| l[2] == STEP && flat && l[1] == a);
            if !goes_on {
                all.push([x, a, if flat { STEP } else { LINE }]);
            }
            if !flat {
                all.push([x + 1., b, LINE]);
            }
        }
        // Points in the middle of a straight line, and doubled ones.
        let mut k = 1;
        while k < all.len() {
            let (a, b) = (all[k - 1], all[k]);
            let next = all.get(k + 1);
            let middle = next.is_some_and(|c| a[2] == LINE && b[2] == LINE && c[0] > b[0] && b[0] > a[0] && ((b[1] - a[1]) / (b[0] - a[0]) - (c[1] - b[1]) / (c[0] - b[0])).abs() < 0.02);
            if a[0] == b[0] && a[1] == b[1] {
                all.remove(k - 1);
                k = (k - 1).max(1);
            } else if middle {
                all.remove(k);
            } else {
                k += 1;
            }
        }
        all
    };
    // One bar becomes two, and two become one.
    let last = all.last().map_or(0., |d| d[0]);
    if end > 16. && last <= 16. && n > 1 {
        let more: Vec<_> = all.iter().map(|d| [d[0] + 16., d[1], d[2]]).collect();
        all.extend(more);
    }
    all.retain(|d| d[0] <= end);
    if all.last().is_none_or(|d| d[0] < end) {
        let v = all.last().map_or(0., |d| d[1]);
        all.push([end, v, LINE]);
    }
    all
}
pub fn store(v: &mut [f32], volume: bool, all: &[Dot]) {
    let (n, at) = (all.len().min(MOST), place(volume));
    v[USED + volume as usize] = n as f32;
    for (k, d) in all[..n].iter().enumerate() {
        v[at + k * 3..at + k * 3 + 3].copy_from_slice(d);
    }
    v[at + n * 3..at + MOST * 3].fill(0.);
}
// Steps that are set by name are heard instead of the points.
pub fn named(v: &mut [f32], id: usize) {
    if (TIME..USED).contains(&id) {
        v[USED + (id >= LEVEL) as usize] = 0.;
    }
}
pub fn fill(v: &mut [f32], volume: bool, look: Look) {
    let mut all = look();
    if length(v) > 16 {
        let more: Vec<_> = all.iter().map(|d| [d[0] + 16., d[1], d[2]]).collect();
        all.extend(more);
    }
    store(v, volume, &all);
}
pub fn at(v: &[f32], volume: bool, pos: f32) -> f32 {
    let n = (v[USED + volume as usize] as usize).min(MOST);
    if n < 2 {
        let i = pos as usize % CELLS;
        let first = if volume { level(i) } else { time(i) };
        return v[first] + (v[first + 1] - v[first]) * pos.fract();
    }
    let all = &v[place(volume)..][..n * 3];
    let end = all[n * 3 - 3];
    let pos = if end > 0. { pos % end } else { 0. };
    // The last point that has been passed. Two in one place are a jump.
    let k = (0..n).rposition(|k| all[k * 3] <= pos).unwrap_or(0);
    let a = &all[k * 3..];
    if k + 1 >= n || a[2] == STEP {
        return a[1];
    }
    let u = ((pos - a[0]) / (a[3] - a[0]).max(1e-6)).clamp(0., 1.);
    a[1] + (a[4] - a[1]) * way(a[2], u)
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
        let goal = at(v, false, pos) * step;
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
        let want = at(v, true, pos);
        self.gain = snap(self.gain + (want - self.gain) * (1. - (-2500. / (v[SMOOTH] * sr)).exp()));
        y.map(|s| s * self.gain)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const SIZE: f32 = 6000.;
    // Feeds a ramp, so every output sample tells when it was recorded.
    fn heard(times: usize, levels: usize) -> Vec<f32> {
        let mut v = Kind::Warp.values(&[]);
        fill(&mut v, false, TIMES[times].1);
        fill(&mut v, true, LEVELS[levels].1);
        let mut w = Warp::new(SIZE);
        (0..SIZE as usize * 32)
            .map(|i| {
                let t = i as f32 / SIZE;
                w.run([t; 2], &v, t % 16., SIZE, 48000.)[0]
            })
            .collect()
    }
    #[test]
    fn time_is_bent_in_place() {
        let at = |list: &[f32], step: f32| list[(step * SIZE) as usize];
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
        assert!((gate[(17.5 * SIZE) as usize] - 17.5).abs() < 0.01);
        assert!(gate[(19.5 * SIZE) as usize].abs() < 0.01);
    }
    #[test]
    fn old_steps_become_points_that_sound_the_same() {
        let mut v = Kind::Warp.values(&[]);
        for k in 0..CELLS {
            let x = k % 16;
            (v[level(k)], v[level(k) + 1]) = if x < 8 { ((x % 2) as f32, (x % 2) as f32) } else { ((x - 8) as f32 / 8., (x - 7) as f32 / 8.) };
            (v[time(k)], v[time(k) + 1]) = ((x / 4) as f32, (x / 4) as f32);
        }
        for bars in [0., 1.] {
            v[LENGTH] = bars;
            let mut w = v.clone();
            (0..2).for_each(|k| store(&mut w, k == 1, &dots(&v, k == 1)));
            assert!(dots(&w, true).len() < 24 && dots(&w, false).len() < 12);
            for i in 0..length(&v) * 10 {
                let x = i as f32 / 10. + 0.03;
                (0..2).for_each(|k| assert!((at(&v, k == 1, x) - at(&w, k == 1, x)).abs() < 0.01, "{k} {x}"));
            }
            named(&mut w, level(3));
            assert!(dots(&w, true).len() == dots(&v, true).len() && w[USED] > 1.);
        }
    }
    #[test]
    fn every_line_fits_two_bars() {
        for bars in [0., 1.] {
            let mut v = Kind::Warp.values(&[]);
            v[LENGTH] = bars;
            for (volume, list) in [(false, &TIMES[..]), (true, &LEVELS[..])] {
                for (name, look) in list {
                    fill(&mut v, volume, *look);
                    let all = dots(&v, volume);
                    assert!(all.len() <= MOST && all.windows(2).all(|w| w[0][0] <= w[1][0]), "{name}");
                    assert_eq!(all.last().unwrap()[0], length(&v) as f32, "{name}");
                    assert!(Kind::Warp.values(&encode(&v)) == v, "{name}");
                }
            }
        }
        assert!((way(bend(0.25), 0.5) - 0.25).abs() < 1e-3 && (way(bend(0.9), 0.5) - 0.9).abs() < 1e-3);
    }
}
