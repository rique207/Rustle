// The advanced side of the Parametric EQ: sixteen bands with slopes, stereo placement and
// a dynamic range each. The first seven share their settings with the basic side.
use super::*;

pub const BANDS: usize = 16;
pub const MODE: usize = 29;
pub const LISTEN: usize = 30;
pub const AUTO: usize = 31;
const EXTRA: usize = 32;
const MORE: usize = EXTRA + (BANDS - 7) * 4;
// Order of the advanced settings of a band.
pub const ON: usize = 0;
pub const SLOPE: usize = 1;
pub const PLACE: usize = 2;
pub const RANGE: usize = 3;
pub const THRESHOLD: usize = 4;
pub const ATTACK: usize = 5;
pub const RELEASE: usize = 6;
pub const FOLLOW: usize = 7;
const SLOPES: &[&str] = &["12 dB", "24 dB", "36 dB", "48 dB", "72 dB", "96 dB"];
const STAGES: [usize; 6] = [1, 2, 3, 4, 6, 8];
const PLACES: &[&str] = &["Stereo", "Mid", "Side", "Left", "Right"];
// Changes of a dynamic band are applied every few samples.
const STRIDE: usize = 16;

// Shape, frequency, gain and Q of a band.
pub fn core(i: usize) -> usize {
    if i < 7 {
        i * 4
    } else {
        EXTRA + (i - 7) * 4
    }
}
pub fn more(i: usize) -> usize {
    MORE + i * 8
}
macro_rules! more {
    ($($n:literal $on:literal),*) => {
        [$(
            param(concat!("Band ", $n, " on"), 0., 1., $on, Choice(&["Off", "On"])),
            param(concat!("Band ", $n, " slope"), 0., 5., 1., Choice(SLOPES)),
            param(concat!("Band ", $n, " stereo"), 0., 4., 0., Choice(PLACES)),
            param(concat!("Band ", $n, " dynamic range"), -24., 24., 0., Db),
            param(concat!("Band ", $n, " threshold"), -72., 0., -30., Db),
            param(concat!("Band ", $n, " attack"), 0.5, 200., 12., Ms),
            param(concat!("Band ", $n, " release"), 10., 2000., 140., Ms),
            param(concat!("Band ", $n, " auto threshold"), 0., 1., 1., Choice(&["Off", "On"])),
        )*]
    };
}
macro_rules! extra {
    ($($n:literal),*) => {
        [$(
            param(concat!("Band ", $n, " shape"), 0., 6., 0., Choice(SHAPES)),
            param(concat!("Band ", $n, " frequency"), 20., 20000., 1000., Hz),
            param(concat!("Band ", $n, " gain"), -18., 18., 0., Db),
            param(concat!("Band ", $n, " Q"), 0.2, 12., 1., Factor),
        )*]
    };
}
const COUNT: usize = MORE + BANDS * 8;
pub static PARAMS: [Param; COUNT] = {
    let top = [
        param("Mode", 0., 1., 0., Choice(&["Basic", "Advanced"])),
        param("Listen to band", 0., 16., 0., Count),
        param("Auto gain", 0., 1., 0., Choice(&["Off", "On"])),
    ];
    let extra = extra!(8, 9, 10, 11, 12, 13, 14, 15, 16);
    let more = more!(
        1 1., 2 1., 3 1., 4 1., 5 1., 6 1., 7 1., 8 0., 9 0., 10 0., 11 0., 12 0., 13 0.,
        14 0., 15 0., 16 0.
    );
    let mut all = [top[0]; COUNT];
    let mut i = 0;
    while i < COUNT {
        all[i] = if i < MODE {
            BASIC[i]
        } else if i < EXTRA {
            top[i - MODE]
        } else if i < MORE {
            extra[i - EXTRA]
        } else {
            more[i - MORE]
        };
        i += 1;
    }
    all
};
pub fn advanced(v: &[f32]) -> bool {
    v[MODE] > 0.5
}
pub fn is_on(v: &[f32], i: usize) -> bool {
    if advanced(v) {
        v[more(i) + ON] > 0.5
    } else {
        i < 7
    }
}
fn cut(shape: usize) -> bool {
    matches!(shape, 3 | 4)
}
fn moves(v: &[f32], i: usize) -> bool {
    let shape = v[core(i)] as usize;
    advanced(v) && v[more(i) + RANGE].abs() > 0.05 && !(3..=5).contains(&shape)
}
pub fn active(v: &[f32], i: usize) -> bool {
    let c = core(i);
    let shapes = (3. ..6.).contains(&v[c]) || v[c + 2].abs() > 0.01;
    is_on(v, i) && (shapes || moves(v, i))
}
fn stages(v: &[f32], i: usize) -> usize {
    if advanced(v) && cut(v[core(i)] as usize) {
        STAGES[(v[more(i) + SLOPE] as usize).min(5)]
    } else {
        1
    }
}
// One filter of a band. `extra` is what the dynamics add to the gain right now.
fn stage(v: &[f32], i: usize, k: usize, extra: f32, sr: f32) -> [f32; 5] {
    let [shape, hz, gain, q] = [0, 1, 2, 3].map(|n| v[core(i) + n]);
    let gain = gain + extra;
    if shape as usize == 6 {
        // One side falls as much as the other rises.
        let mut c = Biquad::design(2, hz, gain * 2., 0.5, sr);
        c[..3].iter_mut().for_each(|b| *b *= db(-gain));
        return c;
    }
    let n = stages(v, i);
    let q = if n == 1 {
        q
    } else {
        // Steep cuts stay flat up to the corner. Q lifts only the sharpest stage.
        let flat = 0.5 / (PI * (2 * k + 1) as f32 / (4 * n) as f32).cos();
        if k + 1 == n {
            flat * q.max(0.3)
        } else {
            flat
        }
    };
    Biquad::design(shape as usize, hz, gain, q, sr)
}
fn power([b0, b1, b2, a1, a2]: [f32; 5], w: f32) -> f32 {
    let part = |c0: f32, c1: f32, c2: f32| {
        let re = c0 + c1 * w.cos() + c2 * (2. * w).cos();
        let im = c1 * w.sin() + c2 * (2. * w).sin();
        re * re + im * im
    };
    (part(b0, b1, b2) / part(1., a1, a2)).max(1e-12)
}
// Response of a single band in dB.
pub fn band_curve(v: &[f32], i: usize, extra: f32, hz: f32, sr: f32) -> f32 {
    if !active(v, i) {
        return 0.;
    }
    let w = TAU * hz.min(sr * 0.49) / sr;
    (0..stages(v, i))
        .map(|k| 10. * power(stage(v, i, k, extra, sr), w).log10())
        .sum()
}
// Exact response of the filters in use, so the drawn curve is the one you hear.
pub fn curve(v: &[f32], extra: &[f32; BANDS], hz: f32, sr: f32) -> f32 {
    v[28] + lift(v, sr) + (0..BANDS).map(|i| band_curve(v, i, extra[i], hz, sr)).sum::<f32>()
}
// What auto gain gives back: the average change over the range where music has its weight.
fn lift(v: &[f32], sr: f32) -> f32 {
    if !advanced(v) || v[AUTO] < 0.5 {
        return 0.;
    }
    let total: f32 = (0..16)
        .map(|k| {
            let hz = 60. * 130f32.powf(k as f32 / 15.);
            let db: f32 = (0..BANDS).map(|i| band_curve(v, i, 0., hz, sr)).sum();
            10f32.powf(db * 0.1)
        })
        .sum();
    (-10. * (total / 16.).log10()).clamp(-18., 18.)
}
#[derive(Default)]
struct Band {
    on: bool,
    count: usize,
    filter: [Biquad; 8],
    place: usize,
    // Dynamics: the part of the sound that is measured, and how far the band moved.
    moves: bool,
    probe: Biquad,
    env: f32,
    usual: f32,
    delta: f32,
    pace: [f32; 2],
}
pub struct Bank {
    bands: [Band; BANDS],
    solo: Option<usize>,
    solo_filter: Biquad,
    lift: f32,
    clock: usize,
}
impl Default for Bank {
    fn default() -> Self {
        Self {
            bands: Default::default(),
            solo: None,
            solo_filter: Default::default(),
            lift: 1.,
            clock: 0,
        }
    }
}
fn listen(v: &[f32], i: usize, sr: f32) -> [f32; 5] {
    let [shape, hz, _, q] = [0, 1, 2, 3].map(|n| v[core(i) + n]);
    match shape as usize {
        1 | 3 => Biquad::design(4, hz, 0., 0.7, sr),
        2 | 4 => Biquad::design(3, hz, 0., 0.7, sr),
        _ => {
            // A band pass with unity gain at its center.
            let w = TAU * hz.clamp(10., sr * 0.49) / sr;
            let alpha = w.sin() / (2. * q.max(0.3));
            let a0 = 1. + alpha;
            [
                alpha / a0,
                0.,
                -alpha / a0,
                -2. * w.cos() / a0,
                (1. - alpha) / a0,
            ]
        }
    }
}
impl Bank {
    pub fn set(&mut self, v: &[f32], sr: f32) {
        for (i, b) in self.bands.iter_mut().enumerate() {
            b.on = active(v, i);
            b.moves = moves(v, i);
            if !b.on {
                b.delta = 0.;
                continue;
            }
            b.count = stages(v, i);
            let m = more(i);
            b.place = if advanced(v) { v[m + PLACE] as usize } else { 0 };
            if b.moves {
                b.probe.c = listen(v, i, sr);
                b.pace = [ATTACK, RELEASE].map(|k| 1. - (-1000. / (v[m + k] * sr)).exp());
            } else {
                b.delta = 0.;
            }
            for k in 0..b.count {
                b.filter[k].c = stage(v, i, k, b.delta, sr);
            }
        }
        self.lift = db(lift(v, sr));
        let solo = (advanced(v) && v[LISTEN] > 0.5).then(|| v[LISTEN] as usize - 1);
        self.solo = solo.filter(|&i| i < BANDS);
        if let Some(i) = self.solo {
            self.solo_filter.c = listen(v, i, sr);
        }
    }
    pub fn deltas(&self) -> [f32; BANDS] {
        std::array::from_fn(|i| self.bands[i].delta)
    }
    pub fn run(&mut self, x: Frame, v: &[f32], sr: f32) -> Frame {
        self.clock = (self.clock + 1) % STRIDE;
        let tick = self.clock == 0;
        let mut y = x;
        for (i, b) in self.bands.iter_mut().enumerate().filter(|(_, b)| b.on) {
            if b.moves {
                // Measured before the equalizer, so bands do not chase each other.
                let heard = match b.place {
                    1 => [(x[0] + x[1]) * 0.5; 2],
                    2 => [(x[0] - x[1]) * 0.5; 2],
                    3 => [x[0]; 2],
                    4 => [x[1]; 2],
                    _ => x,
                };
                let p = b.probe.run(heard);
                let now = p[0].abs().max(p[1].abs());
                b.env = snap(b.env + (now - b.env) * b.pace[usize::from(now < b.env)]);
                if tick {
                    b.adjust(v, i, sr);
                }
            }
            let steps = b.count;
            let mut run = |mut f: Frame| {
                for stage in &mut b.filter[..steps] {
                    f = stage.run(f);
                }
                f
            };
            y = match b.place {
                1 | 2 => {
                    let (m, s) = ((y[0] + y[1]) * 0.5, (y[0] - y[1]) * 0.5);
                    if b.place == 1 {
                        let m = run([m; 2])[0];
                        [m + s, m - s]
                    } else {
                        let s = run([s; 2])[0];
                        [m + s, m - s]
                    }
                }
                3 => [run([y[0]; 2])[0], y[1]],
                4 => [y[0], run([y[1]; 2])[1]],
                _ => run(y),
            };
        }
        if self.solo.is_some() {
            return self.solo_filter.run(x);
        }
        y.map(|s| s * self.lift)
    }
}
impl Band {
    fn adjust(&mut self, v: &[f32], i: usize, sr: f32) {
        let m = more(i);
        let level = 20. * self.env.max(1e-6).log10();
        // The automatic threshold sits at the usual loudness of this band.
        if level > -70. {
            if self.usual == 0. {
                self.usual = level;
            }
            let pace = if level > self.usual { 0.6 } else { 1.8 };
            self.usual += (level - self.usual) * (STRIDE as f32 / (sr * pace)).min(1.);
        }
        let threshold = if v[m + FOLLOW] > 0.5 {
            self.usual
        } else {
            v[m + THRESHOLD]
        };
        let range = v[m + RANGE];
        let over = (level - threshold).max(0.) * 0.8;
        let want = over.min(range.abs()).copysign(range);
        if (want - self.delta).abs() > 0.02 {
            self.delta = want;
            self.filter[0].c = stage(v, i, 0, want, sr);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn drive(set: &[(usize, f32)], side: f32, level: f32, hz: f32) -> ([f32; 2], Vec<f32>) {
        let mut v = Kind::Eq.values(&[]);
        v[MODE] = 1.;
        for &(i, x) in set {
            v[i] = x;
        }
        let mut bank = Bank::default();
        bank.set(&v, 48000.);
        let mut sum = [0f32; 2];
        for i in 0..48000 {
            let x = (i as f32 * hz * TAU / 48000.).sin() * level;
            let y = bank.run([x, x * side], &v, 48000.);
            if i >= 24000 {
                sum = [sum[0] + y[0] * y[0], sum[1] + y[1] * y[1]];
            }
        }
        let db = |s: f32| 10. * (s / 12000. / (level * level)).max(1e-12).log10();
        (sum.map(db), v)
    }
    #[test]
    fn old_settings_sound_the_same() {
        let old = encode(&[0., 500., 6., 1.]);
        let v = Kind::Eq.values(&old);
        assert_eq!(v.len(), COUNT);
        assert!(!advanced(&v) && (0..7).all(|i| v[more(i) + ON] == 1.));
        let gain = curve(&v, &[0.; BANDS], 500., 48000.);
        assert!((gain - 6.).abs() < 0.05, "{gain}");
    }
    #[test]
    fn steep_cuts_and_tilt() {
        let (out, v) = drive(&[(0, 3.), (1, 1000.), (3, 1.), (more(0) + SLOPE, 3.)], 1., 0.5, 500.);
        // 48 dB per octave, one octave below the corner.
        assert!((out[0] + 48.).abs() < 2., "{out:?}");
        assert!((curve(&v, &[0.; BANDS], 500., 48000.) - out[0]).abs() < 0.3);
        let set = [(core(8), 6.), (core(8) + 1, 1000.), (core(8) + 2, 4.), (more(8) + ON, 1.)];
        assert!((drive(&set, 1., 0.5, 60.).0[0] + 4.).abs() < 0.6);
        assert!((drive(&set, 1., 0.5, 14000.).0[0] - 4.).abs() < 0.6);
    }
    #[test]
    fn one_side_only() {
        let at = |place: f32| [(2, 9.), (0, 0.), (1, 1000.), (3, 1.), (more(0) + PLACE, place)];
        let left = drive(&at(3.), 1., 0.2, 1000.).0;
        assert!((left[0] - 9.).abs() < 0.2 && left[1].abs() < 0.2, "{left:?}");
        // The same sound on both sides has nothing in "Side".
        let side = drive(&at(2.), 1., 0.2, 1000.).0;
        assert!(side[0].abs() < 0.2, "{side:?}");
        let side = drive(&at(2.), -1., 0.2, 1000.).0;
        assert!((side[0] - 9.).abs() < 0.2, "{side:?}");
    }
    #[test]
    fn dynamic_band_follows_the_level() {
        let set = [
            (0, 0.),
            (1, 1000.),
            (3, 1.),
            (more(0) + RANGE, -10.),
            (more(0) + THRESHOLD, -24.),
            (more(0) + FOLLOW, 0.),
        ];
        let loud = drive(&set, 1., 0.7, 1000.).0[0];
        let soft = drive(&set, 1., 0.03, 1000.).0[0];
        assert!((loud + 10.).abs() < 0.6, "{loud}");
        assert!(soft.abs() < 0.1, "{soft}");
        // Loud sound elsewhere leaves this band alone.
        let far = drive(&set, 1., 0.5, 60.).0[0];
        assert!(far.abs() < 0.3, "{far}");
    }
}
