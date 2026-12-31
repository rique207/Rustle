// Effects that move: flangers, a filter, tremolo and a frequency shifter.
// None of them adds latency.
use super::*;

pub const LENGTHS: &[&str] = &[
    "1/16", "1/8", "1/8D", "1/4", "1/2", "1 bar", "2 bars", "4 bars", "8 bars",
];
// The same in sixteenth notes.
const SPAN: [f32; 9] = [1., 2., 3., 4., 8., 16., 32., 64., 128.];
pub const SWINGS: &[&str] = &["Sine", "Triangle", "Fall", "Rise", "Square", "Random"];
const CLOCK: Scale = Choice(&["Free", "Beat"]);

pub mod flanger {
    pub const RATE: usize = 0;
    pub const SYNC: usize = 1;
    pub const LENGTH: usize = 2;
    pub const DEPTH: usize = 3;
    pub const DELAY: usize = 4;
    pub const STEREO: usize = 5;
    pub const FEEDBACK: usize = 6;
    pub const DAMP: usize = 7;
    pub const SHAPE: usize = 8;
    pub const WET: usize = 9;
    pub const MIX: usize = 10;
}
pub static FLANGER: &[Param] = &[
    param("Rate", 0.02, 10., 0.25, Hz),
    param("Clock", 0., 1., 0., CLOCK),
    param("Length", 0., 8., 6., Choice(LENGTHS)),
    param("Depth", 0., 1., 0.7, Percent),
    param("Delay", 0.1, 20., 1.6, Ms),
    param("Stereo", 0., 1., 0.25, Percent),
    param("Feedback", -0.95, 0.95, 0.55, Percent),
    param("Damping", 1000., 20000., 12000., Hz),
    param("Shape", 0., 1., 0., Choice(&["Sine", "Triangle"])),
    param("Polarity", 0., 1., 0., Choice(&["Plus", "Minus"])),
    param("Mix", 0., 1., 0.5, Percent),
];
pub mod orbit {
    pub const VOICES: usize = 0;
    pub const SPEED: usize = 1;
    pub const DEPTH: usize = 2;
    pub const DELAY: usize = 3;
    pub const SPREAD: usize = 4;
    pub const CROSS: usize = 5;
    pub const FEEDBACK: usize = 6;
    pub const DRY: usize = 7;
    pub const WET: usize = 8;
}
pub static ORBIT: &[Param] = &[
    param("Voices", 1., 7., 4., Count),
    param("Speed", 0.02, 8., 0.3, Hz),
    param("Depth", 0., 1., 0.5, Percent),
    param("Delay", 0.2, 20., 4., Ms),
    param("Spread", 0., 1., 0.8, Percent),
    param("Cross", -1., 1., 0., Percent),
    param("Feedback", 0., 0.9, 0.2, Percent),
    param("Dry", 0., 1., 0.7, Percent),
    param("Wet", 0., 1., 0.6, Percent),
];
pub mod filter {
    pub const SHAPE: usize = 0;
    pub const SLOPE: usize = 1;
    pub const CUTOFF: usize = 2;
    pub const RESONANCE: usize = 3;
    pub const DRIVE: usize = 4;
    pub const SWAY: usize = 5;
    pub const SYNC: usize = 6;
    pub const RATE: usize = 7;
    pub const LENGTH: usize = 8;
    pub const SWING: usize = 9;
    pub const FOLLOW: usize = 10;
    pub const ATTACK: usize = 11;
    pub const RELEASE: usize = 12;
    pub const STEREO: usize = 13;
    pub const MIX: usize = 14;
}
pub static FILTER: &[Param] = &[
    param("Type", 0., 4., 0., Choice(&["Low pass", "Band pass", "High pass", "Notch", "Peak"])),
    param("Slope", 0., 1., 1., Choice(&["12 dB", "24 dB"])),
    param("Cutoff", 20., 20000., 1400., Hz),
    param("Resonance", 0., 1., 0.3, Percent),
    param("Drive", 0., 24., 0., Db),
    param("LFO amount", -1., 1., 0., Percent),
    param("Clock", 0., 1., 1., CLOCK),
    param("LFO rate", 0.05, 20., 1., Hz),
    param("LFO length", 0., 8., 3., Choice(LENGTHS)),
    param("LFO shape", 0., 5., 0., Choice(SWINGS)),
    param("Follow", -1., 1., 0., Percent),
    param("Attack", 1., 200., 8., Ms),
    param("Release", 10., 1500., 160., Ms),
    param("Stereo", 0., 1., 0., Percent),
    param("Mix", 0., 1., 1., Percent),
];
pub mod sway {
    pub const VOLUME: usize = 0;
    pub const PAN: usize = 1;
    pub const SYNC: usize = 2;
    pub const RATE: usize = 3;
    pub const LENGTH: usize = 4;
    pub const SHAPE: usize = 5;
    pub const STEREO: usize = 6;
    pub const SMOOTH: usize = 7;
}
pub static SWAY: &[Param] = &[
    param("Volume", 0., 1., 0.6, Percent),
    param("Pan", 0., 1., 0., Percent),
    param("Clock", 0., 1., 1., CLOCK),
    param("Rate", 0.05, 30., 5., Hz),
    param("Length", 0., 8., 1., Choice(LENGTHS)),
    param("Shape", 0., 5., 0., Choice(SWINGS)),
    param("Stereo", 0., 1., 0., Percent),
    param("Smooth", 0.5, 60., 3., Ms),
];
pub static SHIFT: &[Param] = &[
    param("Mode", 0., 1., 0., Choice(&["Shift", "Ring"])),
    param("Direction", 0., 2., 0., Choice(&["Up", "Down", "Wide"])),
    param("Frequency", 0.1, 5000., 4., Hz),
    param("Feedback", 0., 0.95, 0., Percent),
    param("Mix", 0., 1., 0.5, Percent),
];

// Position in a cycle, tied to the song while it plays and running freely otherwise.
#[derive(Default, Clone, Copy)]
struct Turn {
    at: f32,
    step: f32,
    // Full cycles so far. Random shapes draw a new value from it.
    count: u32,
    song: f32,
}
impl Turn {
    fn free(&mut self, hz: f32, sr: f32) {
        self.step = hz / sr;
    }
    fn beat(&mut self, length: f32, pos: f32, step: f32) {
        let span = SPAN[(length as usize).min(8)];
        self.step = 1. / (span * step);
        if pos != self.song {
            self.song = pos;
            let u = pos / span;
            let goal = u.rem_euclid(1.);
            let off = (goal - self.at + 0.5).rem_euclid(1.) - 0.5;
            if off.abs() > 0.002 {
                self.at = goal;
                self.count = u.max(0.) as u32;
            } else {
                // Places in a long song are not exact enough to jump to them every time.
                self.at = (self.at + off * 0.02).rem_euclid(1.);
            }
        }
    }
    fn next(&mut self) {
        self.at += self.step;
        if self.at >= 1. {
            self.at = self.at.fract();
            self.count = self.count.wrapping_add(1);
        }
    }
}
fn dice(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
    x = (x ^ (x >> 15)).wrapping_mul(0x85eb_ca6b);
    x = (x ^ (x >> 13)).wrapping_mul(0xc2b2_ae35);
    (x ^ (x >> 16)) as f32 / u32::MAX as f32 * 2. - 1.
}
// From -1 to 1. Starts high for shapes with an edge, so that beats begin open.
pub fn swing(shape: usize, at: f32, count: u32) -> f32 {
    let turns = at.floor();
    let u = at - turns;
    match shape {
        0 => (TAU * u).cos(),
        1 => (u - 0.5).abs() * 4. - 1.,
        2 => 1. - 2. * u,
        3 => 2. * u - 1.,
        4 => {
            if u < 0.5 {
                1.
            } else {
                -1.
            }
        }
        _ => dice(count.wrapping_add(turns as u32)),
    }
}
// Four-point curve through the samples: a moving delay stays bright and free of zipper noise.
fn between(line: &Line, back: f32) -> Frame {
    let back = back.clamp(1., line.buf.len() as f32 - 4.);
    let i = back as usize;
    let u = back - i as f32;
    let len = line.buf.len();
    let get = |d: usize| line.buf[if line.at >= d { line.at - d } else { line.at + len - d }];
    let (a, b, c, d) = (get(i - 1), get(i), get(i + 1), get(i + 2));
    std::array::from_fn(|k| {
        let m = 0.5 * (c[k] - a[k]);
        let n = 0.5 * (d[k] - b[k]);
        let e = b[k] - c[k];
        ((2. * e + m + n) * u - 3. * e - 2. * m - n) * u * u + m * u + b[k]
    })
}

pub struct Flanger {
    line: Line,
    turn: Turn,
    held: Frame,
    low: Frame,
    now: Frame,
    c: [f32; 2],
}
impl Flanger {
    pub fn new(sr: f32) -> Self {
        Self {
            line: Line::new((sr * 0.085) as usize),
            turn: Default::default(),
            held: [0.; 2],
            low: [0.; 2],
            now: [0.; 2],
            c: [0.; 2],
        }
    }
    pub fn set(&mut self, v: &[f32], sr: f32) {
        self.c = [v[flanger::DELAY] * 0.001 * sr, pole(v[flanger::DAMP], sr)];
    }
    pub fn clock(&mut self, v: &[f32], pos: f32, step: f32, sr: f32) {
        use flanger::*;
        if v[SYNC] > 0.5 {
            self.turn.beat(v[LENGTH], pos, step);
        } else {
            self.turn.free(v[RATE], sr);
        }
    }
    pub fn run(&mut self, x: Frame, v: &[f32]) -> Frame {
        use flanger::*;
        self.turn.next();
        self.line.push(std::array::from_fn(|k| x[k] + self.held[k]));
        let mut y = x;
        for k in 0..2 {
            let s = swing(v[SHAPE] as usize, self.turn.at + k as f32 * v[STEREO] * 0.5, 0);
            // An even sweep in pitch: up to two octaves to each side.
            self.now[k] = s;
            let back = self.c[0] * (s * v[DEPTH] * 1.9).exp2();
            let wet = between(&self.line, back)[k];
            self.low[k] = snap(self.low[k] + self.c[1] * (wet - self.low[k]));
            // The loop rounds off, so even full feedback never runs away.
            let loops = self.low[k] * v[FEEDBACK];
            self.held[k] = loops / (1. + (loops * 0.25).powi(2)).sqrt();
            let sign = if v[WET] > 0.5 { -1. } else { 1. };
            y[k] = x[k] * (1. - 0.5 * v[MIX]) + wet * sign * v[MIX] * (1. - 0.35 * v[FEEDBACK].abs());
        }
        y
    }
    pub fn seen(&self) -> [f32; 2] {
        self.now
    }
}

pub struct Orbit {
    line: Line,
    turns: [f32; 7],
    held: Frame,
    sr: f32,
}
// Every voice runs at a pace of its own, so the pattern never quite repeats.
const PACE: [f32; 7] = [1., 1.13, 0.87, 1.29, 0.74, 1.43, 0.61];
pub fn place(k: usize, voices: f32) -> f32 {
    if voices < 2. {
        0.
    } else {
        k as f32 / (voices - 1.) * 2. - 1.
    }
}
impl Orbit {
    pub fn new(sr: f32) -> Self {
        Self {
            line: Line::new((sr * 0.05) as usize),
            turns: [0.; 7],
            held: [0.; 2],
            sr,
        }
    }
    fn angle(&self, k: usize, voices: f32) -> f32 {
        TAU * (self.turns[k] + k as f32 / voices).fract()
    }
    pub fn run(&mut self, x: Frame, v: &[f32]) -> Frame {
        use orbit::*;
        for (turn, pace) in self.turns.iter_mut().zip(PACE) {
            *turn += v[SPEED] / self.sr * pace;
            if *turn >= 1. {
                *turn -= 1.;
            }
        }
        self.line.push([x[0] + self.held[0], x[1] + self.held[1]]);
        let voices = v[VOICES];
        let count = voices as usize;
        let mut wet = [0.; 2];
        for k in 0..count {
            let s = self.angle(k, voices).sin();
            let back = v[DELAY] * 0.001 * self.sr * (1. + 0.3 * k as f32 / voices);
            let f = between(&self.line, back * (1. + s * v[DEPTH] * 0.95));
            let pan = place(k, voices) * v[SPREAD];
            let sign = if k % 2 == 0 { 1. } else { -1. };
            wet[0] += f[0] * (1. - pan).min(1.) * sign;
            wet[1] += f[1] * (1. + pan).min(1.) * sign;
        }
        let level = 1. / voices.sqrt();
        let wet = wet.map(|s| s * level);
        for k in 0..2 {
            let loops = wet[k] * v[FEEDBACK];
            self.held[k] = loops / (1. + (loops * 0.4).powi(2)).sqrt();
        }
        let c = v[CROSS];
        let wet = [
            wet[0] * (1. - c.abs()) + wet[1] * c,
            wet[1] * (1. - c.abs()) + wet[0] * c,
        ];
        [x[0] * v[DRY] + wet[0] * v[WET], x[1] * v[DRY] + wet[1] * v[WET]]
    }
    pub fn seen(&self, v: &[f32]) -> [f32; 7] {
        std::array::from_fn(|k| self.angle(k, v[orbit::VOICES]))
    }
}

pub struct Filter {
    turn: Turn,
    env: f32,
    z: [[Frame; 2]; 2],
    c: [[f32; 3]; 2],
    hz: [f32; 2],
    rates: [f32; 2],
    count: u8,
    sr: f32,
}
pub fn damping(v: &[f32]) -> f32 {
    // Two stages share the resonance.
    let r = v[filter::RESONANCE];
    let one = 1.414 * (0.02f32 / 1.414).powf(r);
    if v[filter::SLOPE] > 0.5 {
        (one * 1.1).sqrt().max(0.13)
    } else {
        one.max(0.03)
    }
}
impl Filter {
    pub fn new(sr: f32) -> Self {
        Self {
            turn: Default::default(),
            env: 0.,
            z: Default::default(),
            c: Default::default(),
            hz: [0.; 2],
            rates: [0.; 2],
            count: 0,
            sr,
        }
    }
    pub fn set(&mut self, v: &[f32]) {
        let ms = |t: f32| 1. - (-1000. / (t * self.sr)).exp();
        self.rates = [ms(v[filter::ATTACK]), ms(v[filter::RELEASE])];
        self.count = 0;
    }
    pub fn clock(&mut self, v: &[f32], pos: f32, step: f32) {
        use filter::*;
        if v[SYNC] > 0.5 {
            self.turn.beat(v[LENGTH], pos, step);
        } else {
            self.turn.free(v[RATE], self.sr);
        }
    }
    pub fn run(&mut self, x: Frame, v: &[f32]) -> Frame {
        use filter::*;
        self.turn.next();
        let loud = x[0].abs().max(x[1].abs());
        let rate = self.rates[(loud < self.env) as usize];
        self.env = snap(self.env + rate * (loud - self.env));
        // The cutoff is worked out every fourth sample, far above what can be heard.
        if self.count == 0 {
            self.count = 4;
            let k = damping(v);
            for ch in 0..2 {
                let s = swing(
                    v[SWING] as usize,
                    self.turn.at + ch as f32 * v[STEREO] * 0.5,
                    self.turn.count,
                );
                let up = s * v[SWAY] * 4. + self.env.min(1.).sqrt() * v[FOLLOW] * 6.;
                let hz = (v[CUTOFF] * up.exp2()).clamp(16., self.sr * 0.46);
                // Steps of the square and random shapes are rounded a little.
                self.hz[ch] = if self.hz[ch] == 0. {
                    hz
                } else {
                    self.hz[ch] * (hz / self.hz[ch]).powf(0.12)
                };
                let g = (PI * self.hz[ch] / self.sr).tan();
                self.c[ch] = [g, k, 1. / (1. + g * (g + k))];
            }
        }
        self.count -= 1;
        let hot = db(v[DRIVE]);
        let stages = 1 + (v[SLOPE] > 0.5) as usize;
        let mut y = x;
        for ch in 0..2 {
            let mut s = x[ch];
            if hot > 1. {
                s = (s * hot).tanh() / hot.sqrt();
            }
            let [g, k, a] = self.c[ch];
            for z in &mut self.z[..stages] {
                let high = (s - (g + k) * z[0][ch] - z[1][ch]) * a;
                let band = g * high + z[0][ch];
                let low = g * band + z[1][ch];
                z[0][ch] = snap(2. * band - z[0][ch]);
                z[1][ch] = snap(2. * low - z[1][ch]);
                s = match v[SHAPE] as usize {
                    0 => low,
                    1 => band * k,
                    2 => high,
                    3 => high + low,
                    // A resonant bump on top of the sound.
                    _ => s + band * k * (1.6 / k.max(0.2) - 1.).max(0.) * 0.7,
                };
            }
            // Strong resonance bends instead of clipping hard.
            if s.abs() > 1.2 {
                s = (1.2 + ((s.abs() - 1.2) * 1.3).tanh() / 1.3) * s.signum();
            }
            y[ch] = x[ch] + (s - x[ch]) * v[MIX];
        }
        y
    }
    pub fn seen(&self) -> [f32; 2] {
        self.hz
    }
}
// Response of the filter in dB, for its picture.
pub fn filter_curve(v: &[f32], cutoff: f32, hz: f32, sr: f32) -> f32 {
    use filter::*;
    let g = (PI * (cutoff.min(sr * 0.46)) / sr).tan();
    let k = damping(v);
    let w = (PI * hz.min(sr * 0.49) / sr).tan() / g;
    // One stage is the analog one at the warped frequency w.
    let (re, im) = (1. - w * w, k * w);
    let under = re * re + im * im;
    let over = match v[SHAPE] as usize {
        0 => 1.,
        1 => (k * w).powi(2),
        2 => w.powi(4),
        3 => re * re,
        _ => {
            let top = k * w * (1. + (1.6 / k.max(0.2) - 1.).max(0.) * 0.7);
            re * re + top * top
        }
    };
    let one = 10. * (over / under).max(1e-12).log10();
    one * if v[SLOPE] > 0.5 { 2. } else { 1. }
}

pub struct Sway {
    turn: Turn,
    now: [f32; 2],
    rate: f32,
}
impl Sway {
    pub fn new() -> Self {
        Self { turn: Default::default(), now: [1.; 2], rate: 1. }
    }
    pub fn set(&mut self, v: &[f32], sr: f32) {
        self.rate = 1. - (-1000. / (v[sway::SMOOTH] * sr)).exp();
    }
    pub fn clock(&mut self, v: &[f32], pos: f32, step: f32, sr: f32) {
        use sway::*;
        if v[SYNC] > 0.5 {
            self.turn.beat(v[LENGTH], pos, step);
        } else {
            self.turn.free(v[RATE], sr);
        }
    }
    pub fn gains(v: &[f32], at: f32, count: u32) -> [f32; 2] {
        use sway::*;
        let shape = v[SHAPE] as usize;
        let pan = swing(shape, at + 0.25 * (shape < 2) as u8 as f32, count) * v[PAN];
        std::array::from_fn(|k| {
            let s = swing(shape, at + k as f32 * v[STEREO] * 0.5, count);
            let level = 1. - v[VOLUME] * (0.5 - 0.5 * s);
            level * (1. + if k == 0 { -pan } else { pan }).min(1.)
        })
    }
    pub fn run(&mut self, x: Frame, v: &[f32]) -> Frame {
        self.turn.next();
        let goal = Self::gains(v, self.turn.at, self.turn.count);
        for k in 0..2 {
            self.now[k] += self.rate * (goal[k] - self.now[k]);
        }
        [x[0] * self.now[0], x[1] * self.now[1]]
    }
    pub fn seen(&self) -> [f32; 4] {
        [self.turn.at, self.now[0], self.now[1], 0.]
    }
}

// Two chains of all-pass filters whose outputs stay a quarter turn apart.
const QUARTER: [[f32; 4]; 2] = [
    [0.692_387_8, 0.936_065_43, 0.988_229_5, 0.998_748_85],
    [0.402_192_12, 0.856_171_1, 0.972_290_95, 0.995_288_5],
];
#[derive(Default)]
pub struct Shifter {
    // For each side and chain: inputs and outputs, one and two samples ago.
    z: [[[[f32; 4]; 4]; 2]; 2],
    late: Frame,
    held: Frame,
    at: f64,
}
impl Shifter {
    fn split(&mut self, side: usize, x: f32) -> [f32; 2] {
        let mut out = [0.; 2];
        for (chain, a) in QUARTER.iter().enumerate() {
            let mut s = x;
            for (z, a) in self.z[side][chain].iter_mut().zip(a) {
                let y = a * a * (s + z[3]) - z[1];
                *z = [s, z[0], snap(y), z[2]];
                s = y;
            }
            out[chain] = s;
        }
        // The first chain is one sample late.
        [std::mem::replace(&mut self.late[side], out[0]), out[1]]
    }
    pub fn run(&mut self, x: Frame, v: &[f32], sr: f32) -> Frame {
        self.at = (self.at + (v[2] / sr) as f64).fract();
        let (s, c) = (std::f64::consts::TAU * self.at).sin_cos();
        let (s, c) = (s as f32, c as f32);
        let mut y = x;
        for k in 0..2 {
            let input = x[k] + self.held[k];
            let wet = if v[0] > 0.5 {
                input * c
            } else {
                let [a, b] = self.split(k, input);
                let down = match v[1] as usize {
                    0 => false,
                    1 => true,
                    _ => k == 1,
                };
                // Turning one part against the other cancels one sideband.
                if down {
                    a * c - b * s
                } else {
                    a * c + b * s
                }
            };
            let loops = wet * v[3];
            self.held[k] = snap(loops / (1. + (loops * 0.4).powi(2)).sqrt());
            y[k] = x[k] + (wet - x[k]) * v[4];
        }
        y
    }
}
