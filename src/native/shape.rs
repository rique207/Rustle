// Effects that shape: multiband dynamics, overdrive, transients and a vocoder.
use super::*;

pub mod multi {
    pub const LOW: usize = 0;
    pub const HIGH: usize = 1;
    pub const THRESHOLD: usize = 0;
    pub const RATIO: usize = 1;
    pub const ATTACK: usize = 2;
    pub const RELEASE: usize = 3;
    pub const GAIN: usize = 4;
    pub const STATE: usize = 5;
    pub const LIFT: usize = 20;
    pub const OUTPUT: usize = 21;
    pub const CEILING: usize = 22;
    pub const MIX: usize = 23;
    pub fn band(b: usize) -> usize {
        2 + b * 6
    }
}
macro_rules! part {
    ($name:literal $attack:literal $release:literal) => {
        [
            param(concat!($name, " threshold"), -60., 0., -24., Db),
            param(concat!($name, " ratio"), 1., 20., 3., Ratio),
            param(concat!($name, " attack"), 0.1, 200., $attack, Ms),
            param(concat!($name, " release"), 5., 1500., $release, Ms),
            param(concat!($name, " gain"), -18., 18., 0., Db),
            param(concat!($name, " band"), 0., 2., 0., Choice(&["On", "Solo", "Mute"])),
        ]
    };
}
pub static MULTI: [Param; 24] = {
    let mut all = [param("Low split", 40., 600., 150., Hz); 24];
    all[1] = param("High split", 800., 12000., 3500., Hz);
    let parts = [part!("Low" 25. 180.), part!("Mid" 12. 120.), part!("High" 4. 70.)];
    let mut b = 0;
    while b < 3 {
        let mut i = 0;
        while i < 6 {
            all[2 + b * 6 + i] = parts[b][i];
            i += 1;
        }
        b += 1;
    }
    all[multi::LIFT] = param("Lift", 0., 1., 0., Percent);
    all[multi::OUTPUT] = param("Output", -18., 18., 0., Db);
    all[multi::CEILING] = param("Ceiling", 0., 1., 1., Choice(&["Off", "On"]));
    all[multi::MIX] = param("Mix", 0., 1., 1., Percent);
    all
};
pub mod drive {
    pub const STYLE: usize = 0;
    pub const DRIVE: usize = 1;
    pub const LOW: usize = 2;
    pub const FOCUS: usize = 3;
    pub const BOOST: usize = 4;
    pub const BIAS: usize = 5;
    pub const TONE: usize = 6;
    pub const OUTPUT: usize = 7;
    pub const MIX: usize = 8;
}
pub static DRIVE: &[Param] = &[
    param("Style", 0., 5., 0., Choice(&["Tube", "Amp", "Hard", "Fuzz", "Fold", "Rectify"])),
    param("Drive", 0., 48., 15., Db),
    param("Low cut", 20., 1000., 40., Hz),
    param("Focus", 150., 8000., 1200., Hz),
    param("Boost", -12., 18., 0., Db),
    param("Bias", 0., 1., 0., Percent),
    param("Tone", 500., 20000., 9000., Hz),
    param("Output", -30., 12., -4., Db),
    param("Mix", 0., 1., 1., Percent),
];
pub static PUNCH: &[Param] = &[
    param("Attack", -1., 1., 0.4, Percent),
    param("Sustain", -1., 1., 0., Percent),
    param("Speed", 0., 2., 1., Choice(&["Fast", "Medium", "Slow"])),
    param("Only above", 20., 4000., 20., Hz),
    param("Output", -18., 12., 0., Db),
    param("Mix", 0., 1., 1., Percent),
];
pub mod robot {
    pub const CARRIER: usize = 0;
    pub const KEY: usize = 1;
    pub const CHORD: usize = 2;
    pub const OCTAVE: usize = 3;
    pub const FORMANT: usize = 4;
    pub const ATTACK: usize = 5;
    pub const RELEASE: usize = 6;
    pub const CLEAR: usize = 7;
    pub const DETUNE: usize = 8;
    pub const DRY: usize = 9;
    pub const OUTPUT: usize = 10;
}
pub static ROBOT: &[Param] = &[
    param("Carrier", 0., 3., 0., Choice(&["Saw", "Pulse", "Choir", "Whisper"])),
    param("Key", 0., 11., 0., Choice(KEYS)),
    param(
        "Chord",
        0.,
        7.,
        0.,
        Choice(&["One note", "Octaves", "Fifth", "Major", "Minor", "Minor 7", "Major 7", "Sus 4"]),
    ),
    param("Octave", 1., 5., 3., Count),
    param("Formant", -12., 12., 0., Semitones),
    param("Attack", 1., 100., 4., Ms),
    param("Release", 5., 600., 45., Ms),
    param("Clearness", 0., 1., 0.45, Percent),
    param("Detune", 0., 1., 0.3, Percent),
    param("Dry", 0., 1., 0., Percent),
    param("Output", -18., 18., 0., Db),
];
const CHORDS: [&[i32]; 8] = [
    &[0],
    &[0, 12, 24],
    &[0, 7, 12],
    &[0, 4, 7, 12],
    &[0, 3, 7, 12],
    &[0, 3, 7, 10],
    &[0, 4, 7, 11],
    &[0, 5, 7, 12],
];

// Splits the sound into three bands that add up to the original level at every frequency.
#[derive(Default)]
pub struct Multi {
    cut: [[Biquad; 2]; 4],
    // Turns the phase of the low band like the upper split does.
    even: Biquad,
    env: [f32; 3],
    lift: [f32; 3],
    loud: [f32; 3],
    c: [[f32; 3]; 3],
}
impl Multi {
    pub fn set(&mut self, v: &[f32], sr: f32) {
        use multi::*;
        let (low, high) = (v[LOW], v[HIGH]);
        for (cut, (shape, hz)) in self.cut.iter_mut().zip([(4, low), (3, low), (4, high), (3, high)]) {
            for b in cut {
                b.c = Biquad::design(shape, hz, 0., std::f32::consts::FRAC_1_SQRT_2, sr);
            }
        }
        // The two halves of a fourth-order split add up to this all-pass.
        let w = TAU * high / sr;
        let alpha = w.sin() / std::f32::consts::SQRT_2;
        let a0 = 1. + alpha;
        let (a1, a2) = (-2. * w.cos() / a0, (1. - alpha) / a0);
        self.even.c = [a2, a1, 1., a1, a2];
        let ms = |t: f32| 1. - (-1000. / (t * sr)).exp();
        let solo = (0..3).any(|b| v[band(b) + STATE] == 1.);
        for b in 0..3 {
            let k = band(b);
            let on = if solo { v[k + STATE] == 1. } else { v[k + STATE] != 2. };
            self.c[b] = [ms(v[k + ATTACK]), ms(v[k + RELEASE]), if on { db(v[k + GAIN]) } else { 0. }];
        }
    }
    pub fn run(&mut self, x: Frame, v: &[f32]) -> (Frame, f32) {
        use multi::*;
        let pass = |c: &mut [Biquad; 2], x: Frame| {
            let y = c[0].run(x);
            c[1].run(y)
        };
        let [a, b, c, d] = &mut self.cut;
        let low = pass(a, x);
        let low = self.even.run(low);
        let rest = pass(b, x);
        let bands = [low, pass(c, rest), pass(d, rest)];
        let (mut y, mut plain) = ([0.; 2], [0.; 2]);
        let mut least = 0f32;
        for (b, s) in bands.into_iter().enumerate() {
            let k = band(b);
            let level = 20. * s[0].abs().max(s[1].abs()).max(1e-5).log10();
            let [up, down, gain] = self.c[b];
            let want = compressor_gain(&[v[k + THRESHOLD], v[k + RATIO], 0., 0., 6.], level);
            self.env[b] = snap(self.env[b] + (want - self.env[b]) * if want < self.env[b] { up } else { down });
            // What lies under the threshold comes up. Near silence is left alone, or noise would rise.
            let under = (v[k + THRESHOLD] - level).clamp(0., 40.);
            let quiet = ((level + 78.) / 24.).clamp(0., 1.);
            let want = under * 0.6 * v[LIFT] * quiet;
            self.lift[b] = snap(self.lift[b] + (want - self.lift[b]) * if want > self.lift[b] { down } else { up });
            self.loud[b] = (self.loud[b] * 0.9995).max(s[0].abs().max(s[1].abs()));
            let g = db(self.env[b] + self.lift[b]) * gain;
            least = least.min(self.env[b]);
            for k in 0..2 {
                plain[k] += s[k];
                y[k] += s[k] * g;
            }
        }
        let out = db(v[OUTPUT]);
        (
            std::array::from_fn(|k| {
                let mut s = y[k] * out;
                if v[CEILING] > 0.5 {
                    s = clip_curve(s as f64, 0.35) as f32;
                }
                plain[k] + (s - plain[k]) * v[MIX]
            }),
            least,
        )
    }
    // How far each band moves, then how loud each one is.
    pub fn seen(&self) -> [f32; 6] {
        std::array::from_fn(|i| {
            if i < 3 {
                self.env[i] + self.lift[i]
            } else {
                self.loud[i - 3]
            }
        })
    }
}

// Half-band filter made of all-passes: doubles or halves the sample rate without latency.
const HALF: [[f32; 6]; 2] = [
    [0.036_681_503, 0.274_631_77, 0.561_099, 0.769_741_83, 0.892_260_8, 0.962_094_55],
    [0.136_547_63, 0.423_138_62, 0.677_540_06, 0.839_889_6, 0.931_541_9, 0.987_816_4],
];
#[derive(Default, Clone, Copy)]
struct Half([[f32; 7]; 2]);
impl Half {
    fn path(&mut self, i: usize, x: f32) -> f32 {
        let z = &mut self.0[i];
        let mut s = x;
        for (k, a) in HALF[i].iter().enumerate() {
            // The output kept for one stage is also the input kept for the next.
            let y = a * (s - z[k + 1]) + z[k];
            z[k] = snap(s);
            s = y;
        }
        z[6] = snap(s);
        s
    }
    fn up(&mut self, x: f32) -> [f32; 2] {
        [self.path(0, x), self.path(1, x)]
    }
    fn down(&mut self, x: [f32; 2]) -> f32 {
        (self.path(0, x[1]) + self.path(1, x[0])) * 0.5
    }
}
// Shape of the distortion. Every style returns silence for silence.
pub fn bend(style: usize, x: f32) -> f32 {
    match style {
        // Softer above than below, so even harmonics join in.
        0 => {
            if x > 0. {
                1. - (-x).exp()
            } else {
                (x * 0.8).tanh() * 1.1
            }
        }
        1 => {
            let s = x / (1. + x * x).sqrt();
            s * 1.35 - s * s * s * 0.35
        }
        2 => x.clamp(-1., 1.),
        3 => {
            let s = (x * 3.).tanh();
            s * (0.75 + 0.25 * (1. - (-x.abs() * 2.).exp()))
        }
        4 => (x * std::f32::consts::FRAC_PI_2).sin(),
        _ => x.abs().tanh() * 1.6 - (x * 0.5).tanh().abs() * 0.6,
    }
}
#[derive(Default)]
pub struct Drive {
    pre: [Biquad; 2],
    // Up and down, twice, for each side.
    half: [[Half; 4]; 2],
    low: Frame,
    block: [Frame; 2],
    c: [f32; 5],
}
impl Drive {
    pub fn set(&mut self, v: &[f32], sr: f32) {
        use drive::*;
        self.pre[0].c = Biquad::design(3, v[LOW], 0., 0.7, sr);
        self.pre[1].c = Biquad::design(0, v[FOCUS], v[BOOST], 0.8, sr);
        // Loud drive is held back, so the knob changes the sound more than the level.
        let gain = db(v[DRIVE]);
        self.c = [
            gain,
            db(v[OUTPUT]) / (0.55 + 0.45 * gain.powf(0.22)),
            pole(v[TONE], sr),
            v[BIAS] * 0.7,
            pole(8., sr),
        ];
    }
    pub fn run(&mut self, x: Frame, v: &[f32]) -> Frame {
        let c = self.c;
        let style = v[drive::STYLE] as usize;
        let hot = self.pre[0].run(x);
        let hot = self.pre[1].run(hot);
        let rest = bend(style, c[3]);
        let mut y = x;
        for k in 0..2 {
            let [a, b, d, e] = &mut self.half[k];
            let two = a.up(hot[k] * c[0]);
            let two = two.map(|s| {
                let four = b.up(s).map(|s| bend(style, s + c[3]) - rest);
                d.down(four)
            });
            let mut s = e.down(two);
            // Bias and rectifying leave an offset behind.
            let z = &mut self.block[k];
            z[0] = snap(z[0] + c[4] * (s - z[0]));
            s -= z[0];
            self.low[k] = snap(self.low[k] + c[2] * (s - self.low[k]));
            y[k] = x[k] + (self.low[k] * c[1] - x[k]) * v[drive::MIX];
        }
        y
    }
}

#[derive(Default)]
pub struct Punch {
    low: Frame,
    fast: f32,
    slow: f32,
    tail: f32,
    gain: f32,
    c: [f32; 8],
}
impl Punch {
    pub fn set(&mut self, v: &[f32], sr: f32) {
        let ms = |t: f32| 1. - (-1000. / (t * sr)).exp();
        let k = [0.5, 1., 2.2][(v[2] as usize).min(2)];
        self.c = [
            ms(0.6 * k),
            ms(22. * k),
            ms(60. * k),
            ms(420. * k),
            pole(v[3], sr),
            db(v[4]),
            ms(0.8),
            // Quicker than the slow one, so the lift ends right after the hit.
            ms(26. * k),
        ];
    }
    pub fn run(&mut self, x: Frame, v: &[f32]) -> (Frame, f32) {
        let c = self.c;
        let mut top = x;
        if v[3] > 21. {
            for k in 0..2 {
                self.low[k] = snap(self.low[k] + c[4] * (x[k] - self.low[k]));
                top[k] -= self.low[k];
            }
        } else {
            self.low = [0.; 2];
        }
        let p = top[0].abs().max(top[1].abs());
        let ease = |z: &mut f32, up: f32, down: f32| {
            *z = snap(*z + (p - *z) * if p > *z { up } else { down });
        };
        ease(&mut self.fast, c[0], c[7]);
        ease(&mut self.slow, c[1], c[2]);
        ease(&mut self.tail, c[0], c[3]);
        let ratio = |a: f32, b: f32| 20. * ((a + 1e-4) / (b + 1e-4)).log10();
        // The hit is what the quick follower sees before the slow one, the tail what stays after it.
        let hit = ratio(self.fast, self.slow).clamp(0., 14.);
        let rest = ratio(self.tail, self.fast).clamp(0., 14.);
        let want = (hit * v[0] * 1.25 + rest * v[1] * 1.3).clamp(-30., 18.);
        self.gain = snap(self.gain + c[6] * (want - self.gain));
        let g = db(self.gain);
        (
            std::array::from_fn(|k| {
                let y = (self.low[k] + top[k] * g) * c[5];
                x[k] + (y - x[k]) * v[5]
            }),
            self.gain,
        )
    }
}

pub const VOICES: usize = 16;
// Sixteen filters side by side, laid out so that the processor works on many at once.
#[derive(Default, Clone, Copy)]
struct Comb {
    b: [f32; VOICES],
    a1: [f32; VOICES],
    a2: [f32; VOICES],
}
#[derive(Default, Clone, Copy)]
struct Rows([[f32; VOICES]; 4]);
impl Comb {
    fn new(shift: f32, sr: f32) -> Self {
        let mut c = Self::default();
        for k in 0..VOICES {
            let w = TAU * (center(k) * shift).min(sr * 0.45) / sr;
            let alpha = w.sin() / (2. * 4.6);
            c.b[k] = alpha / (1. + alpha);
            c.a1[k] = 2. * w.cos() / (1. + alpha);
            c.a2[k] = (alpha - 1.) / (1. + alpha);
        }
        c
    }
    // Twice the same band-pass, which gives clean and separate bands.
    fn run(&self, z: &mut Rows, x: &[f32; VOICES]) -> [f32; VOICES] {
        let mut out = [0.; VOICES];
        let [a, b, c, d] = &mut z.0;
        for k in 0..VOICES {
            let u = x[k] * self.b[k];
            let y = u + a[k];
            a[k] = self.a1[k] * y + b[k];
            b[k] = self.a2[k] * y - u;
            let u = y * self.b[k];
            let y = u + c[k];
            c[k] = self.a1[k] * y + d[k];
            d[k] = self.a2[k] * y - u;
            out[k] = y;
        }
        out
    }
    fn rest(z: &mut Rows) {
        z.0.iter_mut().flatten().for_each(|v| *v = snap(*v));
    }
}
pub fn center(k: usize) -> f32 {
    110. * (9500f32 / 110.).powf(k as f32 / (VOICES - 1) as f32)
}
pub struct Robot {
    hear: Comb,
    speak: Comb,
    ears: Rows,
    mouth: [Rows; 2],
    env: [f32; VOICES],
    phase: [[f32; 3]; 4],
    noise: u32,
    high: [f32; 2],
    c: [f32; 5],
    count: u8,
    sr: f32,
}
impl Robot {
    pub fn new(sr: f32) -> Self {
        Self {
            hear: Comb::new(1., sr),
            speak: Comb::new(1., sr),
            ears: Default::default(),
            mouth: Default::default(),
            env: [0.; VOICES],
            phase: [[0., 0.37, 0.71], [0.13, 0.5, 0.83], [0.29, 0.61, 0.97], [0.07, 0.43, 0.79]],
            noise: 0x3779_ab1d,
            high: [0.; 2],
            c: [0.; 5],
            count: 0,
            sr,
        }
    }
    pub fn set(&mut self, v: &[f32]) {
        use robot::*;
        let sr = self.sr;
        let ms = |t: f32| 1. - (-1000. / (t * sr)).exp();
        self.speak = Comb::new((v[FORMANT] / 12.).exp2(), sr);
        self.c = [
            ms(v[ATTACK]),
            ms(v[RELEASE]),
            pole(5200., sr),
            440. * ((v[KEY] + 12. * (v[OCTAVE] + 1.) - 69.) / 12.).exp2() / sr,
            db(v[OUTPUT]),
        ];
    }
    fn hiss(&mut self) -> f32 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        self.noise as i32 as f32 / 2147483648.
    }
    pub fn run(&mut self, x: Frame, v: &[f32]) -> Frame {
        use robot::*;
        let c = self.c;
        let voice = (x[0] + x[1]) * 0.5;
        let parts = self.hear.run(&mut self.ears, &[voice; VOICES]);
        for (e, p) in self.env.iter_mut().zip(&parts) {
            let p = p.abs();
            *e += (p - *e) * if p > *e { c[0] } else { c[1] };
        }
        let style = v[CARRIER] as usize;
        let noise = self.hiss();
        let mut tone = [0f32; 2];
        if style == 3 {
            tone = [noise * 0.45, self.hiss() * 0.45];
        } else {
            let chord = CHORDS[(v[CHORD] as usize).min(7)];
            let many = if style == 2 { 3 } else { 2 };
            let level = 0.62 / (chord.len() as f32 * many as f32).sqrt();
            for (n, step) in chord.iter().enumerate() {
                let hz = c[3] * STEP[*step as usize];
                for u in 0..many {
                    let off = u as f32 - (many - 1) as f32 * 0.5;
                    let wide = if style == 2 { 0.016 } else { 0.008 };
                    let d = hz * (1. + off * wide * v[DETUNE]);
                    let p = &mut self.phase[n][u];
                    *p += d;
                    if *p >= 1. {
                        *p -= 1.;
                    }
                    let s = if style == 1 {
                        let q = (*p + 0.72).fract();
                        (2. * *p - blep(*p, d)) - (2. * q - blep(q, d))
                    } else {
                        2. * *p - 1. - blep(*p, d)
                    } * level;
                    let pan = off * 0.8 * v[DETUNE].sqrt();
                    tone[0] += s * (1. - pan).min(1.);
                    tone[1] += s * (1. + pan).min(1.);
                }
            }
        }
        let mut y = [0.; 2];
        for k in 0..2 {
            let mut drive = [0.; VOICES];
            for b in 0..VOICES {
                drive[b] = tone[k] * self.env[b] * LOUD[b];
            }
            y[k] = self.speak.run(&mut self.mouth[k], &drive).iter().sum::<f32>();
        }
        // Breath and consonants above the bands keep the words clear.
        self.high[0] = snap(self.high[0] + c[2] * (voice - self.high[0]));
        let crisp = voice - self.high[0];
        self.high[1] = snap(self.high[1] + c[2] * (crisp - self.high[1]));
        let crisp = (crisp - self.high[1]) * v[CLEAR] * 1.4;
        self.count = self.count.wrapping_add(1);
        if self.count == 0 {
            Comb::rest(&mut self.ears);
            Comb::rest(&mut self.mouth[0]);
            Comb::rest(&mut self.mouth[1]);
            self.env.iter_mut().for_each(|e| *e = snap(*e));
        }
        std::array::from_fn(|k| {
            let s = y[k] * c[4] + crisp;
            // A loud chord bends softly.
            let s = if s.abs() > 0.9 { (0.9 + ((s.abs() - 0.9) * 2.).tanh() * 0.5) * s.signum() } else { s };
            s + x[k] * v[DRY]
        })
    }
    pub fn seen(&self) -> [f32; VOICES] {
        self.env
    }
}
// Semitones up to two octaves, as factors.
const STEP: [f32; 25] = {
    let mut all = [1f64; 25];
    let mut i = 1;
    while i < 25 {
        all[i] = all[i - 1] * 1.059_463_094_359_295_3;
        i += 1;
    }
    let mut out = [1f32; 25];
    let mut i = 0;
    while i < 25 {
        out[i] = all[i] as f32;
        i += 1;
    }
    out
};
// Carriers have less and less in their upper bands, voices too.
const LOUD: [f32; VOICES] = [
    16., 16., 17., 18., 19., 21., 23., 25., 28., 32., 37., 43., 50., 58., 66., 74.,
];
