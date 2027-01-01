// Built-in processors. They live in ordinary insert slots under a rustle:// path,
// so sessions keep the RUSTLE05/06 layout and slots, mix, bypass and curves just work.
use crate::host::{Insert, N};
use crate::project::Frame;
use std::f32::consts::{PI, TAU};
mod classics;
pub mod eq;
pub mod motion;
pub mod shape;
mod real;
mod starts;
pub mod shelf;
pub mod space;
pub mod tune;
pub mod vault;
pub mod warp;
pub use classics::tube_curve;
use classics::Classic;
pub use starts::{apply, recall, starts, wears};
use std::sync::{
    atomic::{AtomicU32, Ordering::Relaxed},
    Arc,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Eq,
    Compressor,
    Limiter,
    Clip,
    Glow,
    Tune,
    Delay,
    Reverb,
    Chorus,
    Flux,
    Opto,
    Fet,
    Glue,
    TubeEq,
    Tape,
    Deess,
    Gate,
    Width,
    Crush,
    Phaser,
    Warp,
    Vault,
    Flanger,
    Orbit,
    Filter,
    Sway,
    Shift,
    Multi,
    Drive,
    Punch,
    Robot,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Scale {
    Percent,
    Db,
    Hz,
    Ms,
    Seconds,
    Ratio,
    Factor,
    Semitones,
    Count,
    Choice(&'static [&'static str]),
}
#[derive(Clone, Copy)]
pub struct Param {
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub scale: Scale,
}
const fn param(name: &'static str, min: f32, max: f32, default: f32, scale: Scale) -> Param {
    Param {
        name,
        min,
        max,
        default,
        scale,
    }
}
impl Param {
    fn log(&self) -> bool {
        self.min > 0. && matches!(self.scale, Scale::Hz | Scale::Ms | Scale::Seconds)
    }
    fn stepped(&self) -> bool {
        matches!(self.scale, Scale::Choice(_) | Scale::Count)
    }
    pub fn normal(&self, v: f32) -> f32 {
        if self.log() {
            (v / self.min).ln() / (self.max / self.min).ln()
        } else {
            (v - self.min) / (self.max - self.min)
        }
        .clamp(0., 1.)
    }
    pub fn value(&self, u: f32) -> f32 {
        let u = u.clamp(0., 1.);
        let v = if self.log() {
            self.min * (self.max / self.min).powf(u)
        } else {
            self.min + (self.max - self.min) * u
        };
        self.clean(v)
    }
    fn clean(&self, v: f32) -> f32 {
        let v = if v.is_finite() { v } else { self.default };
        let v = v.clamp(self.min, self.max);
        if self.stepped() {
            v.round()
        } else {
            v
        }
    }
    pub fn text(&self, v: f32) -> String {
        self.scale.text(v)
    }
}
impl Scale {
    pub fn text(self, v: f32) -> String {
        match self {
            Scale::Percent => format!("{:.0}%", v * 100.),
            Scale::Db => format!("{v:+.1} dB"),
            Scale::Hz if v >= 1000. => format!("{:.1} kHz", v / 1000.),
            Scale::Hz if v < 20. => format!("{v:.2} Hz"),
            Scale::Hz => format!("{v:.0} Hz"),
            Scale::Ms if v < 1. => format!("{:.0} µs", v * 1000.),
            Scale::Ms if v < 10. => format!("{v:.1} ms"),
            Scale::Ms => format!("{v:.0} ms"),
            Scale::Seconds if v < 1. => format!("{:.0} ms", v * 1000.),
            Scale::Seconds => format!("{v:.1} s"),
            Scale::Ratio => format!("{v:.1}:1"),
            Scale::Factor => format!("{v:.2}"),
            Scale::Semitones => format!("{v:+.0} st"),
            Scale::Count => format!("{v:.0}"),
            Scale::Choice(names) => names[(v as usize).min(names.len() - 1)].into(),
        }
    }
}
use Scale::*;
pub const SHAPES: &[&str] = &[
    "Bell",
    "Low shelf",
    "High shelf",
    "Low cut",
    "High cut",
    "Notch",
    "Tilt",
];
pub const KEYS: &[&str] = &[
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];
pub const SCALES: &[&str] = &["Chromatic", "Major", "Minor", "Major penta", "Minor penta"];
const TIMES: &[&str] = &[
    "1/32", "1/16", "1/8T", "1/16D", "1/8", "1/4T", "1/8D", "1/4", "1/4D", "1/2", "1/1",
];
// Lengths in sixteenth notes, matching TIMES.
const STEPS: [f32; 11] = [0.5, 1., 4. / 3., 1.5, 2., 8. / 3., 3., 4., 6., 8., 16.];
const WAVES: &[&str] = &["Saw", "Square", "Triangle", "Sine"];
macro_rules! band {
    ($($n:literal $shape:literal $hz:literal $q:literal),*) => {
        &[$(
            param(concat!("Band ", $n, " shape"), 0., 6., $shape, Choice(SHAPES)),
            param(concat!("Band ", $n, " frequency"), 20., 20000., $hz, Hz),
            param(concat!("Band ", $n, " gain"), -18., 18., 0., Db),
            param(concat!("Band ", $n, " Q"), 0.2, 12., $q, Factor),
        )* param("Output", -18., 18., 0., Db)]
    };
}
static BASIC: &[Param] = band!(
    1 1. 70. 0.7, 2 0. 180. 1., 3 0. 450. 1., 4 0. 1100. 1.,
    5 0. 2600. 1., 6 0. 6000. 1., 7 2. 11000. 0.7
);
static COMPRESSOR: &[Param] = &[
    param("Threshold", -60., 0., -18., Db),
    param("Ratio", 1., 20., 3., Ratio),
    param("Attack", 0.1, 200., 10., Ms),
    param("Release", 5., 2000., 120., Ms),
    param("Knee", 0., 24., 6., Db),
    param("Makeup", -12., 24., 0., Db),
    param("Sidechain", 0., 1., 0., Choice(&["Off", "On"])),
];
static LIMITER: &[Param] = &[
    param("Gain", -12., 24., 0., Db),
    param("Ceiling", -24., 0., -0.3, Db),
    param("Release", 1., 1000., 80., Ms),
    param("Sidechain", 0., 1., 0., Choice(&["Off", "On"])),
    param("Duck above", -60., 0., -30., Db),
    param("Duck depth", 0., 36., 12., Db),
];
static CLIP: &[Param] = &[
    param("Drive", 0., 24., 3., Db),
    param("Softness", 0., 1., 0.5, Percent),
    param("Output", -24., 6., 0., Db),
];
static GLOW: &[Param] = &[
    param("Amount", 0., 1., 0.4, Percent),
    param(
        "Flavor",
        0.,
        3.,
        0.,
        Choice(&["Warm", "Bright", "Loud", "Air"]),
    ),
];
static CHORUS: &[Param] = &[
    param("Rate", 0.05, 8., 0.6, Hz),
    param("Depth", 0., 1., 0.45, Percent),
    param("Feedback", 0., 0.85, 0., Percent),
    param("Mix", 0., 1., 0.5, Percent),
];
pub static FLUX: &[Param] = &[
    param("Wave A", 0., 3., 0., Choice(WAVES)),
    param("Wave B", 0., 3., 0., Choice(WAVES)),
    param("Tune B", -24., 24., 0., Semitones),
    param("Blend", 0., 1., 0.3, Percent),
    param("Unison", 1., 7., 1., Count),
    param("Detune", 0., 1., 0.25, Percent),
    param("Sub", 0., 1., 0., Percent),
    param("Noise", 0., 1., 0., Percent),
    param("FM", 0., 1., 0., Percent),
    param("Cutoff", 40., 20000., 9000., Hz),
    param("Resonance", 0., 1., 0.1, Percent),
    param("Filter env", 0., 1., 0., Percent),
    param("Filter decay", 0.01, 8., 0.4, Seconds),
    param("Attack", 0.001, 8., 0.004, Seconds),
    param("Decay", 0.01, 10., 0.6, Seconds),
    param("Sustain", 0., 1., 0.7, Percent),
    param("Release", 0.01, 10., 0.25, Seconds),
    param("Vibrato", 0., 1., 0., Percent),
    param("LFO rate", 0.1, 12., 5., Hz),
    param("LFO filter", 0., 1., 0., Percent),
    param("Chorus", 0., 1., 0., Percent),
    param("Delay", 0., 1., 0., Percent),
    param("Reverb", 0., 1., 0.12, Percent),
    param("Drive", 0., 1., 0., Percent),
    param("Volume", 0., 1., 0.7, Percent),
    param("Preset", 0., 255., 0., Count),
];
pub const EFFECTS: [Kind; 29] = [
    Kind::Eq,
    Kind::Compressor,
    Kind::Limiter,
    Kind::Clip,
    Kind::Glow,
    Kind::Tune,
    Kind::Delay,
    Kind::Reverb,
    Kind::Chorus,
    Kind::Opto,
    Kind::Fet,
    Kind::Glue,
    Kind::TubeEq,
    Kind::Tape,
    Kind::Deess,
    Kind::Gate,
    Kind::Width,
    Kind::Crush,
    Kind::Phaser,
    Kind::Warp,
    Kind::Flanger,
    Kind::Orbit,
    Kind::Filter,
    Kind::Sway,
    Kind::Shift,
    Kind::Multi,
    Kind::Drive,
    Kind::Punch,
    Kind::Robot,
];
// How the list of effects is divided.
pub const GROUPS: [(&str, &[Kind]); 5] = [
    (
        "Dynamics",
        &[
            Kind::Compressor,
            Kind::Opto,
            Kind::Fet,
            Kind::Glue,
            Kind::Multi,
            Kind::Limiter,
            Kind::Gate,
            Kind::Punch,
        ],
    ),
    ("Voice", &[Kind::Tune, Kind::Deess, Kind::Robot]),
    ("Rhythm", &[Kind::Warp, Kind::Sway]),
    (
        "Tone and color",
        &[
            Kind::Eq,
            Kind::TubeEq,
            Kind::Filter,
            Kind::Tape,
            Kind::Drive,
            Kind::Clip,
            Kind::Glow,
            Kind::Crush,
        ],
    ),
    (
        "Space and movement",
        &[
            Kind::Reverb,
            Kind::Delay,
            Kind::Chorus,
            Kind::Flanger,
            Kind::Orbit,
            Kind::Phaser,
            Kind::Shift,
            Kind::Width,
        ],
    ),
];
impl Kind {
    pub fn info(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Kind::Eq => ("eq", "Parametric EQ", "Seven simple bands, or sixteen with dynamics"),
            Kind::Compressor => ("compressor", "Compressor", "Even out dynamics"),
            Kind::Limiter => ("limiter", "Limiter", "Lookahead peak control for loud mixes"),
            Kind::Clip => ("clip", "Soft Clip", "Rounded peaks and gentle saturation"),
            Kind::Glow => ("glow", "Glow", "One knob for fuller, brighter sound"),
            Kind::Tune => ("tune", "Voice Tune", "Pitch correction for solo vocals"),
            Kind::Delay => ("delay", "Echo Delay", "Clean, tape, analog, lo-fi and reverse repeats"),
            Kind::Reverb => ("reverb", "Reverb", "Seven spaces, from a small room to endless clouds"),
            Kind::Chorus => ("chorus", "Chorus", "Width and movement"),
            Kind::Flanger => ("flanger", "Flanger", "Jet sweeps, free or locked to the beat"),
            Kind::Orbit => ("orbit", "Orbit", "Up to seven moving voices, in the spirit of Flangus"),
            Kind::Filter => ("filter", "Motion Filter", "Filter moved by a rhythm or by the sound itself"),
            Kind::Sway => ("sway", "Tremolo & Pan", "Volume and position that move with the song"),
            Kind::Shift => ("shift", "Frequency Shifter", "Metallic shifts, slow barber poles and ring modulation"),
            Kind::Multi => ("multiband", "Multiband", "Three compressors for lows, mids and highs"),
            Kind::Drive => ("drive", "Overdrive", "Six kinds of distortion, from tube to fuzz"),
            Kind::Punch => ("punch", "Transient Punch", "Sharper or softer hits, longer or shorter tails"),
            Kind::Robot => ("robot", "Vocoder", "Makes a voice sing chords like a robot"),
            Kind::Flux => ("flux", "Flux", "Preset synthesizer"),
            Kind::Vault => ("vault", "Vault", "Sampled instruments, and your own samples"),
            Kind::Opto => ("opto", "Opto Leveler", "Smooth optical tube leveling for vocals"),
            Kind::Fet => ("fet", "FET Punch", "Very fast, aggressive compression"),
            Kind::Glue => ("glue", "Bus Glue", "Holds drums or a whole mix together"),
            Kind::TubeEq => ("tube-eq", "Tube EQ", "Broad, musical lows and air"),
            Kind::Tape => ("tape", "Tape Machine", "Warm saturation with gentle wow"),
            Kind::Deess => ("deess", "De-esser", "Softens sharp S sounds"),
            Kind::Gate => ("gate", "Noise Gate", "Silences noise between phrases"),
            Kind::Width => ("width", "Stereo Width", "Wider sides with solid mono bass"),
            Kind::Crush => ("crush", "Bit Crusher", "Lo-fi grit from old samplers"),
            Kind::Phaser => ("phaser", "Phaser", "Slow sweeping movement"),
            Kind::Warp => ("warp", "Beat Warp", "Repeats, half time, stops and gates in time with the song"),
        }
    }
    pub fn params(self) -> &'static [Param] {
        match self {
            Kind::Eq => &eq::PARAMS,
            Kind::Compressor => COMPRESSOR,
            Kind::Limiter => LIMITER,
            Kind::Clip => CLIP,
            Kind::Glow => GLOW,
            Kind::Tune => tune::PARAMS,
            Kind::Delay => space::DELAY,
            Kind::Reverb => space::REVERB,
            Kind::Chorus => CHORUS,
            Kind::Flux => FLUX,
            Kind::Vault => vault::PARAMS,
            Kind::Opto => classics::OPTO,
            Kind::Fet => classics::FET_76,
            Kind::Glue => classics::GLUE,
            Kind::TubeEq => classics::TUBE_EQ,
            Kind::Tape => classics::TAPE,
            Kind::Deess => classics::DEESS,
            Kind::Gate => classics::GATE,
            Kind::Width => classics::WIDTH,
            Kind::Crush => classics::CRUSH,
            Kind::Phaser => classics::PHASER,
            Kind::Warp => &warp::PARAMS,
            Kind::Flanger => motion::FLANGER,
            Kind::Orbit => motion::ORBIT,
            Kind::Filter => motion::FILTER,
            Kind::Sway => motion::SWAY,
            Kind::Shift => motion::SHIFT,
            Kind::Multi => &shape::MULTI,
            Kind::Drive => shape::DRIVE,
            Kind::Punch => shape::PUNCH,
            Kind::Robot => shape::ROBOT,
        }
    }
    // The switch that makes an effect react to another track instead of its own.
    pub fn sidechain(self) -> Option<usize> {
        match self {
            Kind::Compressor => Some(6),
            Kind::Limiter => Some(3),
            _ => None,
        }
    }
    pub fn of(path: &std::path::Path) -> Option<Self> {
        let id = path.to_str()?.strip_prefix("rustle://")?;
        EFFECTS
            .into_iter()
            .chain([Kind::Flux, Kind::Vault])
            .find(|k| k.info().0 == id)
    }
    pub fn insert(self) -> Insert {
        self.restore(&[])
    }
    pub fn restore(self, data: &[u8]) -> Insert {
        Insert {
            path: format!("rustle://{}", self.info().0).into(),
            name: self.info().1.into(),
            vendor: "Rustle".into(),
            wet: 1.,
            enabled: true,
            data: self.pack(&self.values(data), data),
            scope: Scope::new(),
            ..Default::default()
        }
    }
    // Settings as they are stored. What else the old data held stays with it.
    pub fn pack(self, values: &[f32], old: &[u8]) -> Vec<u8> {
        if self == Kind::Vault {
            vault::join(values, vault::split(old).1)
        } else {
            encode(values)
        }
    }
    pub fn values(self, data: &[u8]) -> Vec<f32> {
        let data = if self == Kind::Vault { vault::split(data).0 } else { data };
        let mut stored = data
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        self.params()
            .iter()
            .map(|p| p.clean(stored.next().unwrap_or(p.default)))
            .collect()
    }
    // Must match the delay that the processor adds to its dry path.
    pub fn latency(self, hz: u32) -> usize {
        match self {
            Kind::Limiter => (hz as usize * 3 / 1000).max(8) - 1,
            Kind::Tune => (hz as f32 * 0.022) as usize,
            _ => 0,
        }
    }
}
pub fn encode(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}
fn db(v: f32) -> f32 {
    10f32.powf(v * 0.05)
}
// Recursive filters decaying into denormals can cost far more CPU than audible sound.
fn snap(v: f32) -> f32 {
    if v.abs() < 1e-15 {
        0.
    } else {
        v
    }
}

// Lock-free tap for the editor. The audio thread writes, the interface reads.
#[derive(Default)]
pub struct Scope {
    ring: Vec<AtomicU32>,
    at: AtomicU32,
    pub level: AtomicU32,
    // How far each dynamic band of the equalizer is moving.
    pub bands: [AtomicU32; eq::BANDS],
}
pub const SCOPE: usize = 4096;
impl Scope {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            ring: (0..SCOPE).map(|_| AtomicU32::new(0)).collect(),
            ..Default::default()
        })
    }
    pub fn write(&self, frames: &[Frame; N]) {
        if self.ring.is_empty() {
            return;
        }
        let at = self.at.load(Relaxed) as usize;
        for (i, f) in frames.iter().enumerate() {
            self.ring[(at + i) % SCOPE].store(((f[0] + f[1]) * 0.5).to_bits(), Relaxed);
        }
        self.at.store(((at + N) % SCOPE) as u32, Relaxed);
    }
    pub fn read(&self) -> Vec<f32> {
        if self.ring.is_empty() {
            return vec![0.; SCOPE];
        }
        let at = self.at.load(Relaxed) as usize;
        (0..SCOPE)
            .map(|i| f32::from_bits(self.ring[(at + i) % SCOPE].load(Relaxed)))
            .collect()
    }
}

#[derive(Clone, Copy, Default)]
pub struct Biquad {
    c: [f32; 5],
    z: [Frame; 2],
}
impl Biquad {
    fn design(shape: usize, hz: f32, gain: f32, q: f32, sr: f32) -> [f32; 5] {
        let w = TAU * hz.clamp(10., sr * 0.47) / sr;
        let (s, c) = w.sin_cos();
        let alpha = s / (2. * q.max(0.1));
        let a = 10f32.powf(gain / 40.);
        let k = 2. * a.sqrt() * alpha;
        let (b0, b1, b2, a0, a1, a2) = match shape {
            0 => (
                1. + alpha * a,
                -2. * c,
                1. - alpha * a,
                1. + alpha / a,
                -2. * c,
                1. - alpha / a,
            ),
            1 => (
                a * ((a + 1.) - (a - 1.) * c + k),
                2. * a * ((a - 1.) - (a + 1.) * c),
                a * ((a + 1.) - (a - 1.) * c - k),
                (a + 1.) + (a - 1.) * c + k,
                -2. * ((a - 1.) + (a + 1.) * c),
                (a + 1.) + (a - 1.) * c - k,
            ),
            2 => (
                a * ((a + 1.) + (a - 1.) * c + k),
                -2. * a * ((a - 1.) + (a + 1.) * c),
                a * ((a + 1.) + (a - 1.) * c - k),
                (a + 1.) - (a - 1.) * c + k,
                2. * ((a - 1.) - (a + 1.) * c),
                (a + 1.) - (a - 1.) * c - k,
            ),
            3 => (
                (1. + c) / 2.,
                -(1. + c),
                (1. + c) / 2.,
                1. + alpha,
                -2. * c,
                1. - alpha,
            ),
            4 => (
                (1. - c) / 2.,
                1. - c,
                (1. - c) / 2.,
                1. + alpha,
                -2. * c,
                1. - alpha,
            ),
            _ => (1., -2. * c, 1., 1. + alpha, -2. * c, 1. - alpha),
        };
        [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0]
    }
    fn run(&mut self, x: Frame) -> Frame {
        let [b0, b1, b2, a1, a2] = self.c;
        std::array::from_fn(|k| {
            let y = b0 * x[k] + self.z[0][k];
            self.z[0][k] = snap(b1 * x[k] - a1 * y + self.z[1][k]);
            self.z[1][k] = snap(b2 * x[k] - a2 * y);
            y
        })
    }
}
pub fn compressor_gain(v: &[f32], level: f32) -> f32 {
    let over = level - v[0];
    let knee = v[4].max(0.01);
    let slope = 1. / v[1] - 1.;
    if over <= -knee / 2. {
        0.
    } else if over < knee / 2. {
        slope * (over + knee / 2.).powi(2) / (2. * knee)
    } else {
        slope * over
    }
}
pub fn clip_curve(x: f64, soft: f64) -> f64 {
    let t = 1. - soft.clamp(0.02, 1.);
    let a = x.abs();
    if a <= t {
        x
    } else {
        (t + (1. - t) * ((a - t) / (1. - t)).tanh()).copysign(x)
    }
}
fn clip_integral(x: f64, soft: f64) -> f64 {
    let t = 1. - soft.clamp(0.02, 1.);
    let a = x.abs();
    if a <= t {
        return a * a * 0.5;
    }
    let u = (a - t) / (1. - t);
    // ln(cosh(u)) without overflow.
    let lc = u + (1. + (-2. * u).exp()).ln() - std::f64::consts::LN_2;
    t * t * 0.5 + t * (a - t) + (1. - t) * (1. - t) * lc
}

struct Line {
    buf: Vec<Frame>,
    at: usize,
}
impl Line {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![[0.; 2]; len.max(4)],
            at: 0,
        }
    }
    fn push(&mut self, v: Frame) {
        self.at += 1;
        if self.at == self.buf.len() {
            self.at = 0;
        }
        self.buf[self.at] = v.map(snap);
    }
    // One sample back is the value from the previous push.
    fn read(&self, back: f32) -> Frame {
        let back = back.clamp(0., self.buf.len() as f32 - 2.);
        let i = back as usize;
        let u = back - i as f32;
        let get = |d: usize| {
            self.buf[if self.at >= d {
                self.at - d
            } else {
                self.at + self.buf.len() - d
            }]
        };
        let (a, b) = (get(i), get(i + 1));
        [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u]
    }
}

struct Limiter {
    line: Line,
    hold: std::collections::VecDeque<(u64, f32)>,
    env: f32,
    smooth: Vec<f32>,
    sum: f64,
    n: u64,
}
impl Limiter {
    fn new(sr: f32) -> Self {
        let len = Kind::Limiter.latency(sr as u32) + 1;
        Self {
            line: Line::new(len + 2),
            hold: std::collections::VecDeque::with_capacity(len + 2),
            env: 1.,
            smooth: vec![1.; len],
            sum: len as f64,
            n: 0,
        }
    }
    fn run(&mut self, x: Frame, ceiling: f32, release: f32) -> (Frame, f32) {
        let len = self.smooth.len();
        let peak = x[0].abs().max(x[1].abs());
        let need = if peak > ceiling { ceiling / peak } else { 1. };
        while self.hold.back().is_some_and(|b| b.1 >= need) {
            self.hold.pop_back();
        }
        self.hold.push_back((self.n, need));
        while self.hold[0].0 + (len as u64) <= self.n {
            self.hold.pop_front();
        }
        self.env = self.hold[0].1.min(self.env + (1. - self.env) * release);
        let i = (self.n % len as u64) as usize;
        self.sum += self.env as f64 - self.smooth[i] as f64;
        self.smooth[i] = self.env;
        if i == 0 {
            self.sum = self.smooth.iter().map(|v| *v as f64).sum();
        }
        self.n += 1;
        self.line.push(x);
        let gain = (self.sum / len as f64) as f32;
        (
            self.line
                .read(len as f32 - 1.)
                .map(|v| (v * gain).clamp(-ceiling, ceiling)),
            gain,
        )
    }
}

struct Reverb {
    pre: Line,
    diffuse: [Line; 4],
    lines: [Line; 8],
    damp: [f32; 8],
    low: Frame,
    size: f32,
    phase: f32,
}
const PRIMES: [f32; 8] = [
    0.0397, 0.0443, 0.0491, 0.0547, 0.0599, 0.0671, 0.0733, 0.0797,
];
impl Reverb {
    fn new(sr: f32) -> Self {
        Self {
            pre: Line::new((sr * 0.21) as usize),
            diffuse: [0.0047, 0.0036, 0.0127, 0.0093].map(|t| Line::new((sr * t) as usize + 4)),
            lines: PRIMES.map(|t| Line::new((sr * t * 1.03) as usize + 8)),
            damp: [0.; 8],
            low: [0.; 2],
            size: 0.,
            phase: 0.,
        }
    }
    // Returns only the wet signal.
    fn run(&mut self, x: Frame, v: &[f32], c: &ReverbCoeff, sr: f32) -> Frame {
        if self.size == 0. {
            self.size = v[0];
        }
        self.size += (v[0] - self.size) * 0.0005;
        self.phase = (self.phase + 0.43 / sr).fract();
        self.pre.push(x);
        let mut y = self.pre.read(v[2] * 0.001 * sr);
        for k in 0..2 {
            self.low[k] += c.low * (y[k] - self.low[k]);
            self.low[k] = snap(self.low[k]);
            y[k] -= self.low[k];
        }
        for d in &mut self.diffuse {
            let old = d.read(d.buf.len() as f32 - 3.);
            let input = [y[0] + old[0] * 0.6, y[1] + old[1] * 0.6];
            d.push(input);
            y = [old[0] - input[0] * 0.6, old[1] - input[1] * 0.6];
        }
        let sway = (TAU * self.phase).sin() * sr * 0.00025;
        let mut out = [0f32; 8];
        for i in 0..8 {
            let back = PRIMES[i] * self.size * sr + if i % 2 == 0 { sway } else { -sway };
            let s = self.lines[i].read(back)[0];
            self.damp[i] = snap(self.damp[i] + c.damp * (s - self.damp[i]));
            out[i] = self.damp[i] * c.gain[i];
        }
        let mix = out.iter().sum::<f32>() * 0.25;
        for i in 0..8 {
            self.lines[i].push([out[i] - mix + y[i % 2] * 0.4; 2]);
        }
        let l = out[0] - out[2] + out[4] - out[6];
        let r = out[1] - out[3] + out[5] - out[7];
        let mid = (l + r) * 0.5;
        let side = (l - r) * 0.5 * v[5];
        [mid + side, mid - side]
    }
}
#[derive(Default, Clone, Copy)]
struct ReverbCoeff {
    gain: [f32; 8],
    damp: f32,
    low: f32,
}
impl ReverbCoeff {
    fn new(v: &[f32], sr: f32) -> Self {
        Self {
            gain: PRIMES.map(|t| 10f32.powf(-3. * t * v[0] / v[1])),
            damp: pole(v[3], sr),
            low: pole(v[4], sr),
        }
    }
}
fn pole(hz: f32, sr: f32) -> f32 {
    1. - (-TAU * hz / sr).exp()
}

struct Echo {
    line: Line,
    time: f32,
    low: Frame,
    high: Frame,
    phase: f32,
}
impl Echo {
    fn new(sr: f32, bpm: f32) -> Self {
        Self {
            line: Line::new((sr * 240. / bpm * 1.01) as usize + 64),
            time: 0.,
            low: [0.; 2],
            high: [0.; 2],
            phase: 0.,
        }
    }
    fn run(&mut self, x: Frame, v: &[f32], c: [f32; 3], sr: f32) -> Frame {
        if self.time == 0. {
            self.time = c[0];
        }
        self.time += (c[0] - self.time) * 0.0003;
        self.phase = (self.phase + 0.7 / sr).fract();
        let sway = (1. + (TAU * self.phase).sin()) * v[5] * sr * 0.0015;
        let mut d = self.line.read(self.time - 1. + sway);
        for k in 0..2 {
            self.low[k] = snap(self.low[k] + c[1] * (d[k] - self.low[k]));
            self.high[k] = snap(self.high[k] + c[2] * (d[k] - self.low[k] - self.high[k]));
            d[k] = self.high[k];
        }
        let fb = v[1];
        self.line.push(if v[2] > 0.5 {
            let mono = (x[0] + x[1]) * 0.5;
            [mono + d[1] * fb, d[0] * if fb > 0. { 1. } else { 0. }]
        } else {
            [x[0] + d[0] * fb, x[1] + d[1] * fb]
        });
        d
    }
}
struct Ensemble {
    line: Line,
    phase: f32,
    last: Frame,
}
impl Ensemble {
    fn new(sr: f32) -> Self {
        Self {
            line: Line::new((sr * 0.05) as usize),
            phase: 0.,
            last: [0.; 2],
        }
    }
    fn run(&mut self, x: Frame, rate: f32, depth: f32, fb: f32, sr: f32) -> Frame {
        self.phase = (self.phase + rate / sr).fract();
        self.line
            .push([x[0] + self.last[1] * fb, x[1] + self.last[0] * fb]);
        let mut y = [0.; 2];
        for j in 0..3 {
            for k in 0..2 {
                let p = self.phase + j as f32 / 3. + k as f32 * 0.25;
                let t = 0.009 + 0.004 * j as f32 + (TAU * p).sin() * depth * 0.0045;
                y[k] += self.line.read(t * sr)[k] * 0.577;
            }
        }
        self.last = y;
        y
    }
}

pub fn nearest(note: f32, key: i32, scale: usize) -> f32 {
    let steps: &[i32] = match scale {
        1 => &[0, 2, 4, 5, 7, 9, 11],
        2 => &[0, 2, 3, 5, 7, 8, 10],
        3 => &[0, 2, 4, 7, 9],
        4 => &[0, 3, 5, 7, 10],
        _ => return note.round(),
    };
    let base = note.round() as i32;
    (base - 3..=base + 3)
        .filter(|n| steps.contains(&(n - key).rem_euclid(12)))
        .min_by(|a, b| (*a as f32 - note).abs().total_cmp(&(*b as f32 - note).abs()))
        .unwrap_or(base) as f32
}

#[derive(Default)]
struct Glow {
    low: Frame,
    high: Frame,
    env: [f32; 3],
}
impl Glow {
    fn run(&mut self, x: Frame, amount: f32, flavor: usize, c: [f32; 4]) -> Frame {
        // Per-band drive targets: low, mid, high.
        let (goal, tone) = [
            ([0.30, 0.20, 0.10], [1.25, 1.0, 0.95]),
            ([0.22, 0.20, 0.15], [1.0, 1.0, 1.3]),
            ([0.36, 0.32, 0.20], [1.15, 1.1, 1.1]),
            ([0.20, 0.17, 0.16], [0.95, 0.95, 1.5]),
        ][flavor.min(3)];
        let mut bands = [[0f32; 2]; 3];
        for k in 0..2 {
            self.low[k] = snap(self.low[k] + c[0] * (x[k] - self.low[k]));
            self.high[k] = snap(self.high[k] + c[1] * (x[k] - self.high[k]));
            bands[0][k] = self.low[k];
            bands[1][k] = self.high[k] - self.low[k];
            bands[2][k] = x[k] - self.high[k];
        }
        let mut y = [0.; 2];
        for (i, b) in bands.iter().enumerate() {
            let p = b[0].abs().max(b[1].abs());
            let rate = if p > self.env[i] { c[2] } else { c[3] };
            self.env[i] = snap(self.env[i] + rate * (p - self.env[i]));
            // Raise quiet detail, hold back loud passages.
            let gain = (goal[i] / (self.env[i] + 0.02)).clamp(0.35, 4.).powf(0.6 * amount);
            let g = gain * (1. + (tone[i] - 1.) * amount);
            for k in 0..2 {
                y[k] += b[k] * g;
            }
        }
        y.map(|v| {
            let hot = (v * 1.2).tanh() / 1.2;
            v + (hot - v) * amount
        })
    }
}

#[derive(Clone, Copy)]
struct Voice {
    key: u8,
    vel: f32,
    held: bool,
    age: u64,
    hz: f32,
    phase: [f32; 7],
    b: f32,
    sub: f32,
    amp: f32,
    rising: bool,
    filter: f32,
    ic: [[f32; 2]; 2],
    cut: Cut,
    last: Frame,
}
// The tangent that a filter needs, worked out again only when its frequency moves.
#[derive(Default, Clone, Copy)]
pub(crate) struct Cut(f32, f32);
impl Cut {
    fn at(&mut self, hz: f32, sr: f32) -> f32 {
        if hz != self.0 {
            *self = Self(hz, (PI * hz / sr).tan());
        }
        self.1
    }
}
struct Flux {
    voices: Vec<Voice>,
    // The last of notes that had to make room.
    rest: Frame,
    queue: Vec<(usize, u8, f32)>,
    clock: u64,
    lfo: f32,
    noise: u32,
    chorus: Ensemble,
    echo: Echo,
    reverb: Reverb,
}
fn blep(p: f32, d: f32) -> f32 {
    if p < d {
        let t = p / d;
        t + t - t * t - 1.
    } else if p > 1. - d {
        let t = (p - 1.) / d;
        t * t + t + t + 1.
    } else {
        0.
    }
}
fn wave(kind: usize, p: f32, d: f32) -> f32 {
    match kind {
        0 => 2. * p - 1. - blep(p, d),
        1 => {
            let q = (p + 0.5).fract();
            (if p < 0.5 { 1. } else { -1. } + blep(p, d) - blep(q, d)) * 0.8
        }
        2 => 4. * (p - 0.5).abs() - 1.,
        _ => (TAU * p).sin(),
    }
}
impl Flux {
    fn new(sr: f32, bpm: f32) -> Self {
        Self {
            voices: Vec::with_capacity(16),
            rest: [0.; 2],
            queue: Vec::with_capacity(128),
            clock: 0,
            lfo: 0.,
            noise: 0x1234567,
            chorus: Ensemble::new(sr),
            echo: Echo::new(sr, bpm),
            reverb: Reverb::new(sr),
        }
    }
    fn on(&mut self, key: u8, vel: f32) {
        self.clock += 1;
        for v in &mut self.voices {
            if v.key == key {
                v.held = false;
            }
        }
        if self.voices.len() == 16 {
            let i = (0..16)
                .min_by_key(|&i| (self.voices[i].held, self.voices[i].age))
                .unwrap();
            // Its sound fades from where it was instead of stopping at once.
            let old = self.voices.swap_remove(i);
            (0..2).for_each(|k| self.rest[k] += old.last[k]);
        }
        // Spread starting phases so unison does not begin as one loud click.
        let seed = self.clock as f32 * 0.381966;
        self.voices.push(Voice {
            key,
            vel,
            held: true,
            age: self.clock,
            hz: 440. * 2f32.powf((key as f32 - 69.) / 12.),
            phase: std::array::from_fn(|i| {
                if i == 0 {
                    0.
                } else {
                    (seed + i as f32 * 0.618034).fract()
                }
            }),
            b: 0.,
            sub: 0.,
            amp: 0.,
            rising: true,
            filter: 1.,
            ic: [[0.; 2]; 2],
            cut: Default::default(),
            last: [0.; 2],
        });
    }
    fn off(&mut self, key: u8) {
        for v in &mut self.voices {
            if v.key == key {
                v.held = false;
            }
        }
    }
    fn run(&mut self, v: &[f32], c: &FluxCoeff, sr: f32) -> Frame {
        self.lfo = (self.lfo + v[18] / sr).fract();
        let lfo = (TAU * self.lfo).sin();
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        let noise = self.noise as i32 as f32 / 2147483648. * v[7];
        let bend = 1. + lfo * v[17] * 0.02;
        let count = c.unison;
        let mut mix = [0f32; 2];
        for o in &mut self.voices {
            if o.held {
                if o.rising {
                    o.amp += c.attack;
                    if o.amp >= 1. {
                        o.amp = 1.;
                        o.rising = false;
                    }
                } else {
                    o.amp += (v[15] - o.amp) * c.decay;
                }
            } else {
                o.amp -= o.amp * c.release;
            }
            o.filter -= o.filter * c.filter;
            let d = o.hz * bend / sr;
            let db = d * c.tune;
            o.b = (o.b + db).fract();
            let b = wave(v[1] as usize, o.b, db.min(0.5));
            let fm = (TAU * o.b).sin() * v[8] * 0.6;
            let mut s = [0f32; 2];
            for i in 0..count {
                let di = d * c.spread[i];
                o.phase[i] = (o.phase[i] + di).fract();
                let p = if v[8] > 0. {
                    (o.phase[i] + fm).rem_euclid(1.)
                } else {
                    o.phase[i]
                };
                let a = wave(v[0] as usize, p, di.min(0.5));
                s[0] += a * c.pan[i][0];
                s[1] += a * c.pan[i][1];
            }
            let mut extra = noise;
            if v[6] > 0. {
                o.sub = (o.sub + d * 0.5).fract();
                extra += (TAU * o.sub).sin() * v[6];
            }
            // Topology-preserving low-pass, stable while the cutoff moves.
            let open = if v[11] > 0. || v[19] > 0. {
                (v[11] * o.filter * 7. + lfo * v[19] * 2.).exp2()
            } else {
                1.
            };
            let g = o.cut.at((v[9] * open).min(sr * 0.42), sr);
            let k = 2. - 1.9 * v[10];
            let a1 = 1. / (1. + g * (g + k));
            let gain = o.amp * o.vel * 0.3;
            for ch in 0..2 {
                let x = s[ch] * (1. - v[3] * 0.5) + b * v[3] * 0.7 + extra;
                let v3 = x - o.ic[ch][1];
                let v1 = a1 * o.ic[ch][0] + a1 * g * v3;
                let v2 = o.ic[ch][1] + g * v1;
                o.ic[ch] = [snap(2. * v1 - o.ic[ch][0]), snap(2. * v2 - o.ic[ch][1])];
                o.last[ch] = v2 * gain;
                mix[ch] += o.last[ch];
            }
        }
        for k in 0..2 {
            mix[k] += self.rest[k];
            self.rest[k] = snap(self.rest[k] * 0.99);
        }
        self.voices.retain(|o| o.held || o.amp > 0.0001);
        if v[23] > 0. {
            let g = 1. + v[23] * 9.;
            mix = mix.map(|x| (x * g).tanh() / g.sqrt());
        }
        if v[20] > 0. {
            let wet = self.chorus.run(mix, 0.7, 0.55, 0., sr);
            for k in 0..2 {
                mix[k] += (wet[k] - mix[k]) * v[20] * 0.6;
            }
        }
        if v[21] > 0. {
            let wet = self.echo.run(mix, &ECHO, c.echo, sr);
            for k in 0..2 {
                mix[k] += wet[k] * v[21] * 0.7;
            }
        }
        if v[22] > 0. {
            let wet = self.reverb.run(mix, &HALL, &c.hall, sr);
            for k in 0..2 {
                mix[k] += wet[k] * v[22];
            }
        }
        mix.map(|x| x * v[24] * 1.2)
    }
}
const ECHO: [f32; 7] = [6., 0.42, 1., 200., 5200., 0.12, 1.];
const HALL: [f32; 7] = [0.8, 2.8, 12., 6000., 180., 1., 1.];
#[derive(Default, Clone, Copy)]
struct FluxCoeff {
    unison: usize,
    spread: [f32; 7],
    pan: [Frame; 7],
    tune: f32,
    attack: f32,
    decay: f32,
    release: f32,
    filter: f32,
    echo: [f32; 3],
    hall: ReverbCoeff,
}

enum Dsp {
    Eq(Box<eq::Bank>),
    Compressor(f32),
    Limiter(Box<Limiter>),
    Clip([f64; 2]),
    Glow(Glow),
    Tune(Box<tune::Tune>),
    Delay(Box<space::Repeats>),
    Reverb(Box<space::Hall>),
    Chorus(Ensemble),
    Flux(Box<Flux>),
    Vault(Box<vault::Vault>),
    Classic(Box<Classic>),
    Warp(Box<warp::Warp>),
    Flanger(Box<motion::Flanger>),
    Orbit(Box<motion::Orbit>),
    Filter(Box<motion::Filter>),
    Sway(motion::Sway),
    Shift(Box<motion::Shifter>),
    Multi(Box<shape::Multi>),
    Drive(Box<shape::Drive>),
    Punch(shape::Punch),
    Robot(Box<shape::Robot>),
}
pub struct Unit {
    kind: Kind,
    base: Vec<f32>,
    now: Vec<f32>,
    goal: Vec<f32>,
    sr: f32,
    step: f32,
    dsp: Dsp,
    flux: FluxCoeff,
    gain: f32,
    dry: Line,
    key: [f32; N],
    duck: f32,
    mix: Option<f32>,
    quiet: usize,
    tail: usize,
    ready: bool,
}
impl Unit {
    pub fn new(slot: &Insert, sr: f32, bpm: f32) -> Option<Self> {
        let kind = Kind::of(&slot.path)?;
        let base = kind.values(&slot.data);
        let lag = kind.latency(sr as u32);
        // Longest gap between two repeats, before a silent effect may sleep.
        let tail = (sr * if kind == Kind::Warp {
            480. / bpm
        } else if kind == Kind::Delay {
            (240. / bpm).max(2.) * 2.3 + 0.5
        } else if matches!(kind, Kind::Flux | Kind::Vault) {
            240. / bpm + 0.5
        } else {
            0.5
        }) as usize;
        // Nothing has sounded in these yet, so they wait for the first note.
        let asleep = matches!(kind, Kind::Flux | Kind::Vault | Kind::Reverb | Kind::Delay);
        Some(Self {
            now: base.clone(),
            goal: base.clone(),
            base,
            kind,
            sr,
            step: sr * 15. / bpm,
            dsp: match kind {
                Kind::Eq => Dsp::Eq(Default::default()),
                Kind::Compressor => Dsp::Compressor(0.),
                Kind::Limiter => Dsp::Limiter(Box::new(Limiter::new(sr))),
                Kind::Clip => Dsp::Clip([0.; 2]),
                Kind::Glow => Dsp::Glow(Default::default()),
                Kind::Tune => Dsp::Tune(Box::new(tune::Tune::new(sr))),
                Kind::Delay => Dsp::Delay(Box::new(space::Repeats::new(sr, bpm))),
                Kind::Reverb => Dsp::Reverb(Box::new(space::Hall::new(sr))),
                Kind::Chorus => Dsp::Chorus(Ensemble::new(sr)),
                Kind::Flux => Dsp::Flux(Box::new(Flux::new(sr, bpm))),
                Kind::Vault => Dsp::Vault(Box::new(vault::Vault::new(&slot.data, sr, bpm))),
                Kind::Warp => Dsp::Warp(Box::new(warp::Warp::new(sr * 15. / bpm))),
                Kind::Flanger => Dsp::Flanger(Box::new(motion::Flanger::new(sr))),
                Kind::Orbit => Dsp::Orbit(Box::new(motion::Orbit::new(sr))),
                Kind::Filter => Dsp::Filter(Box::new(motion::Filter::new(sr))),
                Kind::Sway => Dsp::Sway(motion::Sway::new()),
                Kind::Shift => Dsp::Shift(Default::default()),
                Kind::Multi => Dsp::Multi(Default::default()),
                Kind::Drive => Dsp::Drive(Default::default()),
                Kind::Punch => Dsp::Punch(Default::default()),
                Kind::Robot => Dsp::Robot(Box::new(shape::Robot::new(sr))),
                _ => Dsp::Classic(Box::new(Classic::new(kind, sr))),
            },
            flux: Default::default(),
            gain: 1.,
            dry: Line::new(if lag > 0 { lag + 3 } else { 0 }),
            key: [0.; N],
            mix: None,
            duck: 0.,
            quiet: if asleep { tail + 1 } else { 0 },
            tail,
            ready: false,
        })
    }
    // Move running state into an edited graph so tweaks never cut a tail.
    pub fn carry(&mut self, old: &mut Self) {
        if self.kind != old.kind || self.sr != old.sr || self.step != old.step {
            return;
        }
        if let (Dsp::Vault(new), Dsp::Vault(old)) = (&self.dsp, &mut old.dsp) {
            old.follow(new);
        }
        std::mem::swap(&mut self.dsp, &mut old.dsp);
        std::mem::swap(&mut self.dry, &mut old.dry);
        std::mem::swap(&mut self.now, &mut old.now);
        self.gain = old.gain;
        self.quiet = old.quiet;
        self.duck = old.duck;
        self.ready = false;
    }
    pub fn listens(&self) -> bool {
        self.kind.sidechain().is_some_and(|i| self.base[i] > 0.5)
    }
    // Loudness of the sidechain for the next block.
    pub fn listen(&mut self, key: &[f32; N]) {
        self.key = *key;
    }
    pub fn note(&mut self, key: u8, vel: f32) {
        self.note_at(0, key, vel);
    }
    // Queue a note at a frame offset in the next block. Offsets must not decrease.
    pub fn note_at(&mut self, at: usize, key: u8, vel: f32) {
        if let Dsp::Flux(s) = &mut self.dsp {
            // Never grow the queue on the audio thread.
            if s.queue.len() < s.queue.capacity() {
                self.quiet = 0;
                s.queue.push((at, key, vel));
            }
        }
        if let Dsp::Vault(s) = &mut self.dsp {
            if s.queue.len() < s.queue.capacity() {
                self.quiet = 0;
                s.queue.push((at, key, vel));
            }
        }
    }
    pub fn release(&mut self) {
        if let Dsp::Vault(s) = &mut self.dsp {
            s.release();
        }
        if let Dsp::Flux(s) = &mut self.dsp {
            s.queue.clear();
            for v in &mut s.voices {
                v.held = false;
            }
        }
    }
    fn prepare(&mut self, slot: &Insert, pos: f32) {
        self.goal.copy_from_slice(&self.base);
        for (id, _, points) in &slot.curves {
            let Some(p) = self.kind.params().get(*id as usize) else {
                continue;
            };
            if points.is_empty() || crate::project::outside_clip(points, pos) {
                continue;
            }
            let k = points.partition_point(|p| p[0] <= pos);
            let a = points[k.saturating_sub(1)];
            let b = points[k.min(points.len() - 1)];
            self.goal[*id as usize] = p.value(if a[0] >= b[0] {
                a[1]
            } else {
                a[1] + (b[1] - a[1]) * (pos - a[0]) / (b[0] - a[0])
            });
        }
        let mut moved = !self.ready;
        for ((now, goal), p) in self.now.iter_mut().zip(&self.goal).zip(self.kind.params()) {
            if *now == *goal {
                continue;
            }
            moved = true;
            // Glide over a few blocks instead of stepping audibly.
            let next = *now + (*goal - *now) * 0.35;
            *now = if p.stepped() || (*goal - next).abs() < (p.max - p.min) * 1e-4 {
                *goal
            } else {
                next
            };
        }
        if !moved {
            return;
        }
        self.ready = true;
        let (v, sr) = (&self.now, self.sr);
        match &mut self.dsp {
            Dsp::Eq(bank) => bank.set(v, sr),
            Dsp::Reverb(r) => r.set(v, sr),
            Dsp::Delay(e) => e.set(v, self.step, sr),
            Dsp::Classic(c) => c.set(v),
            Dsp::Vault(s) => s.set(v, sr),
            Dsp::Flanger(f) => f.set(v, sr),
            Dsp::Filter(f) => f.set(v),
            Dsp::Sway(s) => s.set(v, sr),
            Dsp::Multi(m) => m.set(v, sr),
            Dsp::Drive(d) => d.set(v, sr),
            Dsp::Punch(p) => p.set(v, sr),
            Dsp::Robot(r) => r.set(v),
            Dsp::Flux(_) => {
                let unison = (v[4] as usize).clamp(1, 7);
                let mid = (unison - 1) as f32 * 0.5;
                let level = 1. / (unison as f32).sqrt();
                let at = |i: usize| (i as f32 - mid) / mid.max(1.);
                self.flux = FluxCoeff {
                    unison,
                    spread: std::array::from_fn(|i| 2f32.powf(at(i) * v[5] * 0.5 / 12.)),
                    pan: std::array::from_fn(|i| {
                        let p = at(i) * 0.8;
                        [(1. - p).min(1.) * level, (1. + p).min(1.) * level]
                    }),
                    tune: 2f32.powf(v[2] / 12.),
                    attack: 1. / (v[13] * sr),
                    decay: 1. - (-3. / (v[14] * sr)).exp(),
                    release: 1. - (-5. / (v[16] * sr)).exp(),
                    filter: 1. - (-3. / (v[12] * sr)).exp(),
                    echo: [
                        STEPS[ECHO[0] as usize] * self.step,
                        pole(ECHO[3], sr),
                        pole(ECHO[4], sr),
                    ],
                    hall: ReverbCoeff::new(&HALL, sr),
                };
            }
            _ => {}
        }
    }
    pub fn process(&mut self, slot: &Insert, frames: &mut [Frame; N], pos: f32) {
        if slot.idle() {
            return;
        }
        let silent = frames.iter().all(|f| *f == [0.; 2]);
        // Without its own delay an instrument has nothing left to say much sooner.
        let echoes = match self.kind {
            Kind::Flux => self.now[21] > 0.,
            Kind::Vault => self.now[vault::DELAY] > 0.,
            _ => true,
        };
        let tail = if echoes { self.tail } else { (self.sr * 0.4) as usize };
        if silent && self.quiet > tail {
            slot.scope.level.store(0, Relaxed);
            if matches!(self.dsp, Dsp::Limiter(_) | Dsp::Reverb(_) | Dsp::Delay(_)) {
                slot.scope.bands[..2].iter().for_each(|b| b.store(0, Relaxed));
            }
            slot.scope.write(frames);
            return;
        }
        self.prepare(slot, pos);
        let (v, sr) = (&self.now, self.sr);
        match &mut self.dsp {
            Dsp::Flanger(f) => f.clock(v, pos, self.step, sr),
            Dsp::Filter(f) => f.clock(v, pos, self.step),
            Dsp::Sway(s) => s.clock(v, pos, self.step, sr),
            _ => {}
        }
        let keyed = self.kind.sidechain().is_some_and(|i| v[i] > 0.5);
        // Automation of the mix glides from block to block.
        let to_mix = slot.mix(pos);
        let from_mix = self.mix.replace(to_mix).unwrap_or(to_mix);
        let lag = self.kind.latency(sr as u32);
        let mut level = 0f32;
        let mut loudest = 0f32;
        let from = self.gain;
        let to = match self.kind {
            Kind::Eq => db(v[28]),
            Kind::Compressor => db(v[5]),
            Kind::Limiter | Kind::Clip => db(v[0]),
            _ => 1.,
        };
        self.gain = to;
        let coeff = match self.kind {
            Kind::Compressor => [
                1. - (-1000. / (v[2] * sr)).exp(),
                1. - (-1000. / (v[3] * sr)).exp(),
                0.,
                0.,
            ],
            Kind::Limiter => [
                db(v[1]),
                1. - (-1000. / (v[2] * sr)).exp(),
                1. - (-1000. / sr).exp(),
                0.,
            ],
            Kind::Clip => [db(v[2]), 0., 0., 0.],
            Kind::Glow => [pole(180., sr), pole(3200., sr), pole(60., sr), pole(2., sr)],
            _ => [0.; 4],
        };
        for (i, f) in frames.iter_mut().enumerate() {
            let x = *f;
            let gain = from + (to - from) * (i + 1) as f32 / N as f32;
            let mut dry = x;
            if lag > 0 {
                self.dry.push(x);
                dry = self.dry.read(lag as f32);
            }
            let blend = |wet: Frame, mix: f32| {
                [x[0] + (wet[0] - x[0]) * mix, x[1] + (wet[1] - x[1]) * mix]
            };
            let y = match &mut self.dsp {
                Dsp::Eq(bank) => bank.run(x, v, sr).map(|s| s * gain),
                Dsp::Compressor(env) => {
                    let heard = if keyed {
                        self.key[i]
                    } else {
                        x[0].abs().max(x[1].abs())
                    };
                    let peak = 20. * heard.max(1e-6).log10();
                    let want = compressor_gain(v, peak);
                    *env += (want - *env) * if want < *env { coeff[0] } else { coeff[1] };
                    level = level.min(*env);
                    let g = db(*env) * gain;
                    x.map(|s| s * g)
                }
                Dsp::Limiter(l) => {
                    let (mut y, g) = l.run(x.map(|s| s * gain), coeff[0], coeff[1]);
                    let mut change = 20. * g.max(1e-6).log10();
                    let want = if keyed {
                        let over = 20. * self.key[i].max(1e-6).log10() - v[4];
                        -over.clamp(0., v[5])
                    } else {
                        0.
                    };
                    // Down in about a millisecond, back up with the release knob.
                    let rate = if want < self.duck { coeff[2] } else { coeff[1] };
                    self.duck = snap(self.duck + (want - self.duck) * rate);
                    if self.duck < -1e-3 {
                        let g = db(self.duck);
                        y = y.map(|s| s * g);
                        change += self.duck;
                    }
                    level = level.min(change);
                    y
                }
                Dsp::Clip(last) => {
                    // First-order antiderivative form suppresses most aliasing without oversampling.
                    let soft = v[1] as f64;
                    std::array::from_fn(|k| {
                        let a = (x[k] * gain) as f64;
                        let b = std::mem::replace(&mut last[k], a);
                        let y = if (a - b).abs() < 1e-4 {
                            clip_curve((a + b) * 0.5, soft)
                        } else {
                            (clip_integral(a, soft) - clip_integral(b, soft)) / (a - b)
                        };
                        y as f32 * coeff[0]
                    })
                }
                Dsp::Classic(c) => {
                    let (y, change) = c.run(x, v);
                    level = level.min(change);
                    y
                }
                Dsp::Warp(w) => {
                    let place = (pos + i as f32 / self.step).rem_euclid(warp::length(v) as f32);
                    // The editor shows where the pattern is.
                    level = place;
                    w.run(x, v, place, self.step, sr)
                }
                Dsp::Flanger(f) => f.run(x, v),
                Dsp::Orbit(o) => o.run(x, v),
                Dsp::Filter(f) => f.run(x, v),
                Dsp::Sway(s) => s.run(x, v),
                Dsp::Shift(s) => s.run(x, v, sr),
                Dsp::Drive(d) => d.run(x, v),
                Dsp::Robot(r) => r.run(x, v),
                Dsp::Multi(m) => {
                    let (y, change) = m.run(x, v);
                    level = level.min(change);
                    y
                }
                Dsp::Punch(p) => {
                    let (y, change) = p.run(x, v);
                    if change.abs() > level.abs() {
                        level = change;
                    }
                    y
                }
                Dsp::Glow(g) => g.run(x, v[0], v[1] as usize, coeff),
                Dsp::Tune(t) => t.run(x, v),
                Dsp::Delay(e) => {
                    let wet = e.run(x, v, sr);
                    [x[0] + wet[0] * v[6], x[1] + wet[1] * v[6]]
                }
                Dsp::Reverb(r) => {
                    let wet = r.run(x, v, sr);
                    let clear = 1. - v[6] * v[6];
                    [x[0] * clear + wet[0] * v[6], x[1] * clear + wet[1] * v[6]]
                }
                Dsp::Chorus(c) => blend(c.run(x, v[0], v[1], v[2], sr), v[3]),
                Dsp::Flux(s) => {
                    for j in 0..s.queue.len() {
                        let (at, key, vel) = s.queue[j];
                        if at == i {
                            if vel > 0. {
                                s.on(key, vel)
                            } else {
                                s.off(key)
                            }
                        }
                    }
                    s.run(v, &self.flux, sr)
                }
                Dsp::Vault(s) => {
                    for j in 0..s.queue.len() {
                        let (at, key, vel) = s.queue[j];
                        if at == i {
                            if vel > 0. {
                                s.on(key, vel, v, sr)
                            } else {
                                s.off(key, v)
                            }
                        }
                    }
                    s.run(v, sr)
                }
            };
            let wet = from_mix + (to_mix - from_mix) * (i + 1) as f32 / N as f32;
            for k in 0..2 {
                if y[k].is_finite() {
                    f[k] = dry[k] + (y[k] - dry[k]) * wet;
                }
            }
            loudest = loudest.max(f[0].abs()).max(f[1].abs());
        }
        if let Dsp::Flux(s) = &mut self.dsp {
            s.queue.clear();
        }
        if let Dsp::Vault(s) = &mut self.dsp {
            s.queue.clear();
            for (to, v) in slot.scope.bands.iter().zip(s.lit()) {
                to.store(v, Relaxed);
            }
        }
        if let Dsp::Eq(bank) = &self.dsp {
            for (to, v) in slot.scope.bands.iter().zip(bank.deltas()) {
                to.store(v.to_bits(), Relaxed);
            }
        }
        let seen = match &mut self.dsp {
            Dsp::Reverb(r) => Some(std::mem::take(&mut r.seen)),
            Dsp::Delay(e) => Some(std::mem::take(&mut e.seen)),
            _ => None,
        };
        for (to, v) in slot.scope.bands.iter().zip(seen.into_iter().flatten()) {
            to.store(v.to_bits(), Relaxed);
        }
        if let Dsp::Limiter(_) = &self.dsp {
            // The editor draws what the other track sends.
            let key = if keyed { self.key.iter().copied().fold(0., f32::max) } else { 0. };
            slot.scope.bands[0].store(key.to_bits(), Relaxed);
        }
        if let Dsp::Tune(t) = &self.dsp {
            // The editor shows the sung note, the one that comes out and the target.
            let notes = t.notes();
            level = notes[0];
            for (to, v) in slot.scope.bands.iter().zip(notes) {
                to.store(v.to_bits(), Relaxed);
            }
        }
        // What the editors of the moving effects draw.
        let show = |list: &[f32]| {
            for (to, v) in slot.scope.bands.iter().zip(list) {
                to.store(v.to_bits(), Relaxed);
            }
        };
        match &self.dsp {
            Dsp::Flanger(f) => show(&f.seen()),
            Dsp::Orbit(o) => show(&o.seen(v)),
            Dsp::Filter(f) => show(&f.seen()),
            Dsp::Sway(s) => show(&s.seen()),
            Dsp::Multi(m) => show(&m.seen()),
            Dsp::Robot(r) => show(&r.seen()),
            _ => {}
        }
        let busy = match &self.dsp {
            Dsp::Flux(s) => !s.voices.is_empty(),
            Dsp::Vault(s) => s.busy(),
            _ => false,
        };
        self.quiet = if silent && !busy && loudest < 1e-6 {
            self.quiet + N
        } else {
            0
        };
        slot.scope.level.store(level.to_bits(), Relaxed);
        slot.scope.write(frames);
    }
}

pub struct Preset {
    pub name: &'static str,
    pub group: &'static str,
    set: &'static [(usize, f32)],
}
macro_rules! presets {
    ($($group:literal { $($name:literal [$($i:literal=$v:literal)*])* })*) => {
        &[$($(Preset { name: $name, group: $group, set: &[$(($i, $v)),*] }),*),*]
    };
}
// Indices follow the FLUX table above.
pub static PRESETS: &[Preset] = presets! {
    "Keys" {
        "Night Piano" [0=3. 1=3. 2=12. 3=0.35 8=0.22 9=5200. 11=0.12 14=2.6 15=0. 16=0.4 20=0.3 22=0.25]
        "Soft Rhodes" [0=3. 1=3. 2=24. 3=0.12 8=0.35 9=3800. 14=3.2 15=0.05 16=0.35 17=0.05 20=0.6 22=0.2]
        "Glass Keys" [0=3. 1=3. 2=19. 3=0.2 8=0.6 9=12000. 14=1.8 15=0. 16=0.7 21=0.2 22=0.35]
        "House Organ" [0=3. 1=3. 2=12. 3=0.8 6=0.5 9=7000. 13=0.003 15=1. 16=0.08 20=0.4 22=0.15]
        "Dusty Clav" [0=1. 1=0. 3=0.4 9=900. 10=0.45 11=0.45 12=0.15 14=0.7 15=0. 16=0.08 23=0.2]
    }
    "Bass" {
        "Deep Sub" [0=3. 3=0. 6=0.7 9=600. 14=2. 15=0.9 16=0.12 22=0. 24=0.85]
        "808 Glow" [0=3. 3=0. 6=0.55 9=1400. 11=0.3 12=0.12 14=3.5 15=0. 16=0.5 22=0. 23=0.45 24=0.85]
        "Rubber Bass" [0=0. 1=1. 3=0.5 6=0.4 9=260. 10=0.35 11=0.5 12=0.22 14=0.8 15=0.4 16=0.1 22=0.]
        "Reese" [0=0. 1=0. 3=0.8 4=5. 5=0.45 6=0.3 9=900. 15=1. 16=0.15 18=0.4 19=0.25 22=0.03 23=0.25]
        "Growl" [0=1. 1=0. 2=-12. 3=0.7 8=0.4 9=420. 10=0.6 15=1. 16=0.1 18=4. 19=0.7 22=0.05 23=0.5]
        "Acid Line" [0=0. 3=0. 9=220. 10=0.85 11=0.6 12=0.2 14=0.5 15=0.3 16=0.06 22=0.05 23=0.4]
    }
    "Lead" {
        "Super Saw" [0=0. 1=0. 2=12. 3=0.35 4=7. 5=0.5 9=14000. 15=1. 16=0.3 20=0.25 21=0.25 22=0.3]
        "Neon Lead" [0=1. 1=0. 3=0.5 4=3. 5=0.25 9=6000. 10=0.2 11=0.2 15=0.8 16=0.2 17=0.25 21=0.35 22=0.2]
        "Trap Flute" [0=2. 1=3. 2=12. 3=0.2 7=0.05 9=3600. 13=0.03 15=0.8 16=0.2 17=0.3 21=0.3 22=0.35]
        "Whistle" [0=3. 3=0. 7=0.02 9=9000. 13=0.02 15=1. 16=0.15 17=0.35 21=0.3 22=0.3]
        "Chip Hero" [0=1. 1=1. 2=12. 3=0.2 9=20000. 14=0.3 15=0.6 16=0.03 17=0.15 22=0.]
        "Hard Stack" [0=0. 1=1. 2=-12. 3=0.7 4=7. 5=0.35 9=9000. 15=1. 16=0.15 22=0.2 23=0.55]
    }
    "Pluck" {
        "Bright Pluck" [0=0. 1=0. 2=12. 3=0.3 4=3. 5=0.3 9=500. 11=0.65 12=0.22 14=0.5 15=0. 16=0.3 21=0.35 22=0.25]
        "Muted Pluck" [0=2. 1=1. 3=0.2 9=400. 11=0.4 12=0.12 14=0.35 15=0. 16=0.15 21=0.2 22=0.2]
        "Marimba" [0=3. 1=3. 2=24. 3=0.25 8=0.15 9=6000. 14=0.45 15=0. 16=0.3 22=0.25]
        "Kalimba" [0=3. 1=3. 2=19. 3=0.35 8=0.3 9=8000. 14=0.8 15=0. 16=0.5 21=0.2 22=0.3]
        "Koto Drops" [0=0. 1=2. 2=7. 3=0.2 9=1200. 10=0.4 11=0.4 12=0.1 14=0.9 15=0. 16=0.6 21=0.3 22=0.35]
    }
    "Pad" {
        "Warm Pad" [0=0. 1=2. 2=-12. 3=0.6 4=5. 5=0.35 9=1500. 13=0.7 15=0.9 16=1.8 18=0.2 19=0.2 20=0.5 22=0.5]
        "Aurora" [0=0. 1=0. 2=12. 3=0.4 4=7. 5=0.5 9=2600. 11=0.15 12=5. 13=1.6 15=1. 16=3. 18=0.15 19=0.35 20=0.6 21=0.2 22=0.7]
        "Glass Choir" [0=3. 1=3. 2=12. 3=0.6 4=5. 5=0.3 7=0.03 9=5000. 13=0.9 15=1. 16=2.2 17=0.2 20=0.7 22=0.65]
        "Tape Strings" [0=0. 1=0. 3=0.6 4=7. 5=0.4 9=3800. 13=0.35 15=0.95 16=0.9 17=0.12 20=0.7 22=0.4]
        "Dark Drift" [0=1. 1=0. 2=-12. 3=0.7 4=3. 5=0.6 6=0.3 9=520. 10=0.3 13=2.2 15=1. 16=3.5 18=0.1 19=0.5 22=0.7]
    }
    "Bell" {
        "FM Bell" [0=3. 1=3. 2=19. 3=0. 8=0.75 9=14000. 14=3.5 15=0. 16=2.5 21=0.25 22=0.45]
        "Music Box" [0=3. 1=3. 2=24. 3=0.3 8=0.3 9=16000. 14=1.2 15=0. 16=1. 21=0.15 22=0.4]
        "Frozen Chime" [0=2. 1=3. 2=19. 3=0.5 4=3. 5=0.2 8=0.4 9=11000. 14=2.8 15=0. 16=2.8 20=0.4 21=0.4 22=0.6]
    }
    "Brass & FX" {
        "Synth Brass" [0=0. 1=0. 3=0.6 4=5. 5=0.3 9=700. 11=0.4 12=0.9 13=0.05 15=0.8 16=0.25 20=0.3 22=0.25]
        "Low Horn" [0=0. 1=1. 2=-12. 3=0.6 4=3. 5=0.2 6=0.4 9=300. 11=0.4 12=1.4 13=0.08 15=0.9 16=0.4 22=0.35 23=0.3]
        "Laser Drop" [0=0. 3=0. 8=0.8 9=300. 10=0.7 11=1. 12=0.35 14=0.7 15=0. 16=0.4 21=0.45 22=0.4]
        "Wind Riser" [0=3. 3=0. 7=0.9 9=400. 10=0.6 13=3. 15=1. 16=1.5 18=0.1 19=0.8 21=0.2 22=0.7]
    }
    // Projects remember a preset by its place, so new ones only go to the end.
    "Keys" {
        "Velvet Wurli" [0=2. 1=3. 2=12. 3=0.25 8=0.28 9=2800. 11=0.2 12=0.5 14=2.2 15=0.05 16=0.25 18=4.5 19=0.06 20=0.35 22=0.2 23=0.15]
        "Gospel Organ" [0=3. 1=3. 2=19. 3=0.55 6=0.6 9=9000. 13=0.004 15=1. 16=0.1 17=0.3 18=6.5 20=0.6 22=0.3 23=0.2]
        "Toy Piano" [0=2. 1=3. 2=24. 3=0.45 8=0.35 9=15000. 14=0.55 15=0. 16=0.35 22=0.2]
        "Lo-Fi Keys" [0=3. 1=2. 2=12. 3=0.2 8=0.18 9=1700. 10=0.2 14=1.9 15=0.08 16=0.3 17=0.35 18=1.2 20=0.5 22=0.25 23=0.12]
    }
    "Bass" {
        "Sliding Sub" [0=3. 1=2. 3=0.15 6=0.6 9=800. 13=0.012 14=1.2 15=0.95 16=0.22 22=0. 23=0.25 24=0.85]
        "Donk Bass" [0=3. 1=3. 2=12. 3=0.35 8=0.7 9=2600. 11=0.35 12=0.08 14=0.35 15=0.15 16=0.1 22=0.04 23=0.3]
        "Pick Bass" [0=0. 1=2. 3=0.45 6=0.25 9=420. 10=0.2 11=0.45 12=0.09 14=1.3 15=0.35 16=0.09 22=0.03]
        "Wobble" [0=0. 1=1. 2=-12. 3=0.5 6=0.35 9=380. 10=0.55 15=1. 16=0.1 18=4. 19=0.95 22=0.03 23=0.35]
        "Synthwave Bass" [0=0. 1=1. 3=0.5 4=3. 5=0.2 6=0.3 9=600. 10=0.25 11=0.4 12=0.18 14=0.7 15=0.5 16=0.12 20=0.15 22=0.05]
    }
    "Lead" {
        "Festival Saw" [0=0. 1=0. 2=7. 3=0.3 4=7. 5=0.6 6=0.2 9=17000. 13=0.006 15=1. 16=0.4 21=0.3 22=0.4 23=0.15]
        "Soft Portrait" [0=2. 1=3. 3=0.4 9=2400. 10=0.15 13=0.06 15=0.9 16=0.35 17=0.35 20=0.35 21=0.25 22=0.35]
        "Phonk Lead" [0=1. 1=1. 2=12. 3=0.35 8=0.35 9=5200. 14=0.4 15=0.35 16=0.12 22=0.18 23=0.6]
        "Theremin" [0=3. 3=0. 9=5000. 13=0.09 15=1. 16=0.4 17=0.6 18=5.8 21=0.2 22=0.5]
    }
    "Pluck" {
        "Tropical Pluck" [0=3. 1=1. 2=12. 3=0.25 9=1400. 11=0.45 12=0.12 14=0.35 15=0. 16=0.25 20=0.25 21=0.3 22=0.3]
        "Harp Dust" [0=2. 1=3. 2=12. 3=0.4 9=3200. 11=0.25 12=0.3 14=1.4 15=0. 16=0.9 20=0.3 22=0.4]
        "Pizzicato" [0=0. 1=2. 3=0.5 4=3. 5=0.15 9=900. 11=0.35 12=0.07 14=0.22 15=0. 16=0.12 22=0.35]
        "Trance Gate" [0=0. 1=0. 2=12. 3=0.45 4=7. 5=0.45 9=1100. 11=0.55 12=0.15 14=0.3 15=0.1 16=0.2 21=0.5 22=0.35]
    }
    "Pad" {
        "Ocean Floor" [0=2. 1=3. 2=-12. 3=0.5 4=5. 5=0.45 7=0.06 9=900. 10=0.15 13=2.5 15=1. 16=4. 18=0.12 19=0.4 20=0.6 22=0.75]
        "Sunrise" [0=0. 1=0. 2=7. 3=0.35 4=7. 5=0.4 9=700. 11=0.5 12=7. 13=1.2 15=1. 16=2.5 20=0.5 21=0.15 22=0.6]
        "Hollow Voices" [0=1. 1=3. 2=12. 3=0.5 4=5. 5=0.3 7=0.05 9=1300. 10=0.45 13=0.6 15=1. 16=1.6 17=0.25 18=4.8 20=0.65 22=0.6]
        "Ice Field" [0=3. 1=3. 2=24. 3=0.35 4=5. 5=0.4 8=0.2 9=12000. 13=1.4 15=1. 16=3.2 20=0.5 21=0.35 22=0.8]
    }
    "Bell" {
        "Trap Bell" [0=3. 1=3. 2=12. 3=0.3 8=0.55 9=7000. 14=1.8 15=0. 16=1.2 21=0.2 22=0.35]
        "Gamelan" [0=3. 1=3. 2=17. 3=0.35 8=0.85 9=9000. 14=2.4 15=0. 16=1.8 22=0.4]
        "Lullaby" [0=2. 1=3. 2=12. 3=0.55 8=0.12 9=5200. 14=1.6 15=0. 16=1.4 17=0.12 20=0.4 21=0.2 22=0.5]
    }
    "Brass & FX" {
        "Stadium Brass" [0=0. 1=0. 2=12. 3=0.35 4=7. 5=0.35 9=1100. 11=0.4 12=0.6 13=0.03 15=0.85 16=0.3 20=0.35 22=0.35 23=0.2]
        "Siren" [0=1. 3=0. 9=4200. 13=0.02 15=1. 16=0.3 17=1. 18=1.1 21=0.3 22=0.35 23=0.2]
        "Vinyl Air" [0=3. 3=0. 7=0.55 9=2600. 10=0.1 13=0.4 15=1. 16=0.8 18=0.3 19=0.25 22=0.3]
    }
    "Keys" {
        "Trap Keys" [0=3. 1=2. 2=12. 3=0.3 7=0.015 8=0.3 9=3400. 11=0.15 12=0.4 14=1.6 15=0. 16=0.5 17=0.08 18=5. 20=0.3 21=0.15 22=0.35]
        "Suitcase" [0=3. 1=3. 2=24. 3=0.1 7=0.01 8=0.26 9=3100. 11=0.18 12=0.25 14=2.8 15=0.04 16=0.3 18=3.8 19=0.05 20=0.55 22=0.22 23=0.18]
        "Afro Organ" [0=3. 1=3. 2=12. 3=0.6 6=0.35 9=4200. 13=0.003 14=0.3 15=0.45 16=0.08 20=0.35 21=0.15 22=0.2 23=0.15]
        "Cloud Piano" [0=3. 1=3. 2=12. 3=0.3 7=0.02 8=0.2 9=2400. 13=0.012 14=3.2 15=0. 16=1.4 17=0.1 18=0.8 20=0.55 21=0.2 22=0.6]
    }
    "Bass" {
        "Drill Slide" [0=3. 1=2. 3=0.25 6=0.6 9=1100. 11=0.25 12=0.1 14=2.4 15=0.35 16=0.3 22=0. 23=0.55 24=0.85]
        "Perreo Bass" [0=0. 1=2. 2=-12. 3=0.5 6=0.5 9=340. 10=0.3 11=0.4 12=0.1 14=0.5 15=0.45 16=0.08 22=0.02 23=0.35]
        "Amapiano Log" [0=3. 1=3. 2=12. 3=0.25 6=0.4 8=0.45 9=1500. 11=0.3 12=0.06 14=0.6 15=0.1 16=0.15 22=0.05 23=0.4]
        "Dusty Upright" [0=2. 1=3. 3=0.5 6=0.35 7=0.02 9=520. 11=0.35 12=0.1 14=1.1 15=0.1 16=0.12 22=0.05 23=0.15]
    }
    "Lead" {
        "Dembow Lead" [0=1. 1=0. 2=12. 3=0.4 4=3. 5=0.2 9=3600. 10=0.2 11=0.35 12=0.15 14=0.5 15=0.5 16=0.15 17=0.12 21=0.3 22=0.2 23=0.2]
        "Silver Flute" [0=3. 1=2. 2=12. 3=0.18 7=0.07 9=4600. 13=0.045 15=0.9 16=0.2 17=0.28 18=5.2 21=0.15 22=0.35]
        "Baile Flute" [0=2. 1=3. 2=12. 3=0.3 7=0.04 9=6500. 13=0.012 14=0.4 15=0.6 16=0.1 17=0.2 18=5.8 21=0.25 22=0.25 23=0.2]
        "Rage Lead" [0=0. 1=1. 2=12. 3=0.4 4=7. 5=0.3 9=8500. 10=0.15 15=0.9 16=0.2 17=0.15 18=5.5 20=0.3 21=0.3 22=0.35 23=0.5]
    }
    "Pluck" {
        "Reggaeton Pluck" [0=2. 1=0. 2=12. 3=0.35 4=3. 5=0.2 9=700. 10=0.15 11=0.55 12=0.1 14=0.32 15=0. 16=0.18 21=0.3 22=0.25]
        "Glass Drop" [0=3. 1=3. 2=19. 3=0.35 8=0.5 9=9000. 14=0.6 15=0. 16=0.5 20=0.25 21=0.35 22=0.45]
        "Soft Mallet" [0=3. 1=3. 2=24. 3=0.14 7=0.01 8=0.12 9=4200. 14=0.75 15=0. 16=0.5 20=0.2 22=0.35]
        "Island Pluck" [0=2. 1=3. 2=7. 3=0.25 9=1500. 11=0.4 12=0.08 14=0.45 15=0. 16=0.3 20=0.3 21=0.35 22=0.3]
    }
    "Pad" {
        "Breathing Pad" [0=2. 1=0. 2=12. 3=0.3 4=7. 5=0.35 7=0.05 9=1300. 13=1.1 15=1. 16=2.4 17=0.1 18=0.18 19=0.35 20=0.6 22=0.6]
        "Velvet Strings" [0=0. 1=0. 2=12. 3=0.25 4=7. 5=0.32 7=0.015 9=3000. 13=0.28 15=0.95 16=0.8 17=0.16 18=5.1 20=0.45 22=0.45]
        "Night Drive" [0=0. 1=1. 2=-12. 3=0.4 4=5. 5=0.35 9=1100. 10=0.2 13=0.5 15=1. 16=1.8 18=0.25 19=0.3 20=0.5 21=0.15 22=0.5]
    }
    "Bell" {
        "Drill Bell" [0=3. 1=3. 2=19. 3=0.2 8=0.62 9=6000. 14=2.4 15=0. 16=1.6 20=0.2 21=0.3 22=0.5]
        "Warm Chime" [0=3. 1=3. 2=24. 3=0.25 8=0.2 9=7000. 14=2. 15=0. 16=1.6 17=0.06 20=0.35 22=0.45]
    }
    "Brass & FX" {
        "Phonk Horn" [0=0. 1=1. 3=0.5 4=3. 5=0.25 6=0.3 9=600. 10=0.2 11=0.5 12=0.3 13=0.015 14=0.8 15=0.6 16=0.15 22=0.2 23=0.55]
        "Air Horn" [0=0. 1=0. 2=7. 3=0.6 4=5. 5=0.3 9=5200. 13=0.01 15=1. 16=0.12 21=0.3 22=0.35 23=0.5]
    }
};
pub fn preset(i: usize) -> Vec<f32> {
    let mut v = Kind::Flux.values(&[]);
    if let Some(p) = PRESETS.get(i) {
        for &(k, x) in p.set {
            v[k] = FLUX[k].clean(x);
        }
        v[25] = i as f32;
    }
    v
}

#[cfg(test)]
mod checks {
    use super::*;
    fn drive(slot: &Insert, blocks: usize, f: impl Fn(usize) -> f32) -> Vec<Frame> {
        let mut u = Unit::new(slot, 48000., 120.).unwrap();
        let mut out = vec![];
        for b in 0..blocks {
            let mut x: [Frame; N] = std::array::from_fn(|i| [f(b * N + i); 2]);
            u.process(slot, &mut x, 0.);
            out.extend(x);
        }
        out
    }
    fn with(kind: Kind, set: &[(usize, f32)]) -> Insert {
        let mut v = kind.values(&[]);
        for &(i, x) in set {
            v[i] = x;
        }
        kind.restore(&encode(&v))
    }
    fn sine(hz: f32, a: f32) -> impl Fn(usize) -> f32 {
        move |i| ((i as f64 * hz as f64 / 48000. * std::f64::consts::TAU).sin() * a as f64) as f32
    }
    fn rms(v: &[Frame]) -> f32 {
        (v.iter().map(|x| x[0] * x[0]).sum::<f32>() / v.len() as f32).sqrt()
    }
    fn pitch(v: &[Frame]) -> f32 {
        let ups: Vec<_> = (1..v.len())
            .filter(|&i| v[i - 1][0] < 0. && v[i][0] >= 0.)
            .collect();
        48000. * (ups.len() - 1) as f32 / (ups[ups.len() - 1] - ups[0]) as f32
    }
    #[test]
    fn slots_survive_a_session() {
        for kind in EFFECTS.into_iter().chain([Kind::Flux]) {
            let slot = kind.insert();
            assert_eq!(Kind::of(&slot.path), Some(kind));
            assert_eq!(kind.values(&slot.data), kind.values(&[]));
            for p in kind.params() {
                assert!((p.min..=p.max).contains(&p.default), "{}", p.name);
                assert!((p.value(p.normal(p.default)) - p.default).abs() < 0.01 * p.max.abs().max(1.));
            }
            // Damaged data falls back to safe values.
            let bad = kind.values(&f32::NAN.to_le_bytes().repeat(40));
            assert!(bad.iter().all(|v| v.is_finite()));
        }
        assert!(Kind::of(std::path::Path::new(r"C:\x.vst3")).is_none());
    }
    #[test]
    fn effects_stay_finite_and_sleep() {
        for kind in EFFECTS {
            let slot = kind.insert();
            let mut u = Unit::new(&slot, 48000., 120.).unwrap();
            for b in 0..9000 {
                let mut x: [Frame; N] = std::array::from_fn(|i| {
                    let n = b * N + i;
                    [if b < 60 { ((n * n) as f32 * 0.01).sin() * 1.5 } else { 0. }; 2]
                });
                u.process(&slot, &mut x, 0.);
                assert!(x.iter().flatten().all(|v| v.is_finite() && v.abs() < 8.), "{kind:?}");
            }
            assert!(u.quiet > u.tail, "{kind:?} never sleeps");
        }
    }
    #[test]
    fn eq_matches_its_curve() {
        let slot = with(Kind::Eq, &[(12, 0.), (13, 1000.), (14, 9.), (15, 1.5)]);
        for hz in [200., 1000., 5000.] {
            let out = drive(&slot, 200, sine(hz, 0.1));
            let got = 20. * (rms(&out[25600..]) / (0.1 / 2f32.sqrt())).log10();
            let want = eq::curve(&Kind::Eq.values(&slot.data), &[0.; eq::BANDS], hz, 48000.);
            assert!((got - want).abs() < 0.1, "{hz} {got} {want}");
        }
    }
    #[test]
    fn limiter_never_exceeds_the_ceiling() {
        let slot = with(Kind::Limiter, &[(0, 18.), (1, -1.)]);
        let out = drive(&slot, 200, |i| (i as f32 * 0.13).sin() * if i / 3000 % 2 == 0 { 0.9 } else { 0.05 });
        let top = out.iter().fold(0f32, |m, v| m.max(v[0].abs()));
        assert!(top <= db(-1.) + 1e-6 && top > 0.8);
        // Below the ceiling it is only a delay, and the delay equals the reported latency.
        let slot = with(Kind::Limiter, &[(1, 0.)]);
        let out = drive(&slot, 40, |i| if i == 1000 { 0.5 } else { 0. });
        assert!((out[1000 + Kind::Limiter.latency(48000)][0] - 0.5).abs() < 1e-4);
    }
    #[test]
    fn compressor_reduces_by_ratio() {
        let slot = with(Kind::Compressor, &[(0, -20.), (1, 4.), (2, 0.1), (3, 2000.), (4, 0.)]);
        let out = drive(&slot, 300, sine(1000., 1.));
        let got = 20. * (rms(&out[50000..]) * 2f32.sqrt()).log10();
        assert!((got + 15.).abs() < 0.7, "{got}");
    }
    #[test]
    fn tune_corrects_a_flat_note() {
        // 40 cents below A3.
        let hz = 220. * 2f32.powf(-0.4 / 12.);
        let out = drive(&with(Kind::Tune, &[(2, 1.)]), 600, sine(hz, 0.4));
        let got = pitch(&out[48000..]);
        assert!((1200. * (got / 220.).log2()).abs() < 6., "{got}");
        assert!(rms(&out[48000..]) > 0.2);
        assert_eq!(nearest(61.2, 0, 1), 62.);
        assert_eq!(nearest(63.4, 0, 2), 63.);
    }
    #[test]
    fn tune_keeps_vibrato_unless_asked() {
        // A3 with 40 cents of vibrato, five times a second.
        let voice = |i: usize| {
            let t = i as f64 / 48000.;
            // The phase is the integral of a slowly bending frequency.
            let depth = 220. * 0.0231 / 5.;
            ((std::f64::consts::TAU * 220. * t
                - depth * (std::f64::consts::TAU * 5. * t).cos())
            .sin()
                * 0.4) as f32
        };
        let sway = |v: &[Frame]| {
            let ups: Vec<usize> = (1..v.len())
                .filter(|&i| v[i - 1][0] < 0. && v[i][0] >= 0.)
                .collect();
            let cents: Vec<f32> = ups
                .windows(5)
                .map(|w| 1200. * (48000. * 4. / (w[4] - w[0]) as f32 / 220.).log2())
                .collect();
            let mean = cents.iter().sum::<f32>() / cents.len() as f32;
            (cents.iter().map(|c| (c - mean).powi(2)).sum::<f32>() / cents.len() as f32).sqrt()
        };
        let natural = drive(&with(Kind::Tune, starts(Kind::Tune)[0].1), 900, voice);
        let robot = drive(&with(Kind::Tune, starts(Kind::Tune)[2].1), 900, voice);
        let (natural, robot) = (sway(&natural[48000..]), sway(&robot[48000..]));
        assert!(natural > 20. && robot < natural * 0.75, "{natural} {robot}");
    }
    #[test]
    fn classics_do_their_job() {
        let gain = |slot: &Insert, hz: f32, a: f32| {
            20. * (rms(&drive(slot, 900, sine(hz, a))[57600..]) * 2f32.sqrt() / a).log10()
        };
        // Leveling: loud parts come down, quiet ones stay.
        for (kind, set) in [
            (Kind::Opto, &[(0, 0.7), (1, 0.)][..]),
            (Kind::Fet, &[(0, 0.), (1, 0.)]),
            (Kind::Glue, &[(0, -20.), (1, 1.)]),
        ] {
            let slot = with(kind, set);
            let (loud, quiet) = (gain(&slot, 1000., 0.8), gain(&slot, 1000., 0.01));
            assert!(loud < -5. && quiet.abs() < 0.7, "{kind:?} {loud} {quiet}");
        }
        let slot = with(Kind::Deess, &[(1, -40.), (2, 10.)]);
        assert!(gain(&slot, 9000., 0.3) < -4.8 && gain(&slot, 300., 0.3).abs() < 0.3);
        let slot = Kind::Gate.insert();
        assert!(gain(&slot, 500., 0.001) < -45. && gain(&slot, 500., 0.2).abs() < 0.2);
        let v = Kind::TubeEq.values(&with(Kind::TubeEq, &[(1, 5.), (4, 5.), (8, 0.)]).data);
        let slot = Kind::TubeEq.restore(&encode(&v));
        for hz in [60., 1000., 10000.] {
            let (got, want) = (gain(&slot, hz, 0.1), tube_curve(&v, hz, 48000.));
            assert!((got - want).abs() < 0.15, "{hz} {got} {want}");
        }
        // A mono sound stays mono until it is spread, and always sums back to itself.
        let out = drive(&with(Kind::Width, &[(2, 1.)]), 60, sine(700., 0.2));
        assert!(out[9000..].iter().any(|f| (f[0] - f[1]).abs() > 0.05));
        let plain = sine(700., 0.2);
        assert!((9000..12000).all(|i| ((out[i][0] + out[i][1]) * 0.5 - plain(i)).abs() < 1e-4));
        for kind in EFFECTS {
            for (name, set) in starts(kind) {
                let out = drive(&with(kind, set), 300, sine(220., 0.5));
                let top = out.iter().fold(0f32, |m, f| m.max(f[0].abs()));
                assert!((0.05..2.5).contains(&top), "{kind:?} {name} {top}");
            }
        }
        // Every effect is offered exactly once.
        let listed: Vec<_> = GROUPS.iter().flat_map(|g| g.1).collect();
        assert_eq!(listed.len(), EFFECTS.len());
        assert!(EFFECTS.iter().all(|k| listed.contains(&k)));
    }
    // Strength of one frequency, 0 dB for a full sine.
    fn tone(v: &[Frame], hz: f32) -> f32 {
        let n = v.len() as f64;
        let (mut a, mut b) = (0f64, 0f64);
        for (i, f) in v.iter().enumerate() {
            let window = 0.5 - 0.5 * (i as f64 / n * std::f64::consts::TAU).cos();
            let (s, c) = (i as f64 * hz as f64 / 48000. * std::f64::consts::TAU).sin_cos();
            a += f[0] as f64 * s * window;
            b += f[0] as f64 * c * window;
        }
        20. * ((a * a + b * b).sqrt() * 4. / n).max(1e-9).log10() as f32
    }
    #[test]
    fn moving_effects_do_their_job() {
        // The picture of the filter is the filter.
        for shape in 0..5 {
            for slope in 0..2 {
                let set = [(0, shape as f32), (1, slope as f32), (2, 1000.), (3, 0.4)];
                let slot = with(Kind::Filter, &set);
                let v = Kind::Filter.values(&slot.data);
                for hz in [300., 1000., 3000.] {
                    let out = drive(&slot, 200, sine(hz, 0.05));
                    let got = 20. * (rms(&out[12800..]) / (0.05 / 2f32.sqrt())).log10();
                    let want = motion::filter_curve(&v, 1000., hz, 48000.);
                    assert!((got - want).abs() < 0.4 || got < -50. && want < -50., "{shape} {slope} {hz} {got} {want}");
                }
            }
        }
        // Shifted up by 100 Hz, with the mirror image far below.
        let out = drive(&with(Kind::Shift, &[(2, 100.), (4, 1.)]), 500, sine(1000., 0.5));
        let (up, down) = (tone(&out[16000..], 1100.), tone(&out[16000..], 900.));
        assert!((up + 6.).abs() < 0.5 && down < -50., "{up} {down}");
        // A square of eighths at 120 bpm is open and shut for 6000 samples each.
        let slot = with(Kind::Sway, &[(0, 1.), (4, 3.), (5, 4.), (7, 0.5)]);
        let out = drive(&slot, 200, |_| 0.5);
        assert!(out[6000][0] > 0.49 && out[18000][0] < 0.01, "{} {}", out[6000][0], out[18000][0]);
        // Without a mix nothing changes, and neither flanger is louder than it should be.
        let out = drive(&with(Kind::Flanger, &[(10, 0.)]), 100, sine(500., 0.5));
        assert!((0..3000).all(|i| (out[i][0] - sine(500., 0.5)(i)).abs() < 1e-5));
    }
    #[test]
    fn shaping_effects_do_their_job() {
        // Three bands that do nothing add up to the sound at every frequency.
        let flat = [(3, 1.), (9, 1.), (15, 1.), (22, 0.)];
        for hz in [60., 150., 800., 3500., 9000.] {
            let out = drive(&with(Kind::Multi, &flat), 300, sine(hz, 0.3));
            let off = 20. * (rms(&out[19200..]) * 2f32.sqrt() / 0.3).log10();
            assert!(off.abs() < 0.1, "{hz} {off}");
        }
        // Only the band that is too loud comes down.
        let set = [(2, -40.), (3, 10.), (9, 1.), (15, 1.), (22, 0.)];
        let loud = |hz| {
            let out = drive(&with(Kind::Multi, &set), 300, sine(hz, 0.5));
            20. * (rms(&out[19200..]) * 2f32.sqrt() / 0.5).log10()
        };
        assert!(loud(60.) < -20. && loud(1500.) > -1.5, "{} {}", loud(60.), loud(1500.));
        // Hard drive on a high note: what folds back below it stays out of hearing.
        let set = [(0, 2.), (1, 30.), (2, 20.), (6, 20000.), (7, 0.)];
        let out = drive(&with(Kind::Drive, &set), 600, sine(5000., 0.5));
        let main = tone(&out[24000..], 5000.);
        // Odd harmonics up to the 19th come back at 1, 3 and 7 kHz without oversampling.
        for hz in [1000., 3000., 7000., 9000.] {
            let ghost = tone(&out[24000..], hz) - main;
            assert!(ghost < -38., "{hz} {ghost}");
        }
        // A hit gets sharper, the level that follows stays.
        let hits = |i: usize| (i as f32 * 0.4).sin() * 0.4 * (-((i % 12000) as f32) / 1800.).exp();
        let plain = drive(&with(Kind::Punch, &[(0, 0.)]), 300, hits);
        let sharp = drive(&with(Kind::Punch, &[(0, 1.)]), 300, hits);
        let top = |v: &[Frame], a: usize| v[a..a + 400].iter().fold(0f32, |m, f| m.max(f[0].abs()));
        assert!(top(&sharp, 24000) > top(&plain, 24000) * 1.3);
        assert!((top(&sharp, 30000) / top(&plain, 30000) - 1.).abs() < 0.2);
        // The vocoder sings the chosen note whatever goes in, and is silent without a voice.
        let voice = |i: usize| ((i as f32 * 0.0191).fract() - 0.5) * 0.5;
        let set = [(1, 9.), (3, 4.), (7, 0.), (8, 0.)];
        let out = drive(&with(Kind::Robot, &set), 600, voice);
        let sung = tone(&out[24000..], 440.) - tone(&out[24000..], 0.0191 * 48000.);
        assert!(sung > 20., "{sung}");
        for (name, set) in starts(Kind::Robot) {
            let level = 20. * rms(&drive(&with(Kind::Robot, set), 600, voice)[24000..]).log10();
            println!("{name} {level:.1} dB of -16.8");
        }
        for (name, set) in starts(Kind::Drive) {
            let level = 20. * rms(&drive(&with(Kind::Drive, set), 600, sine(220., 0.4))[24000..]).log10();
            println!("{name} {level:.1} dB of -11");
        }
    }
    #[test]
    fn presets_are_whole() {
        for kind in EFFECTS {
            let list = starts(kind);
            assert!(!list.is_empty() || kind == Kind::Warp, "{kind:?}");
            for (k, (name, set)) in list.iter().enumerate() {
                assert!(list[..k].iter().all(|o| o.0 != *name), "{kind:?} {name}");
                let mut v = kind.values(&[]);
                // Whatever was there before leaves no trace.
                if let Some(p) = list.last() {
                    apply(kind, &mut v, p.1);
                }
                apply(kind, &mut v, set);
                assert_eq!(list.iter().position(|o| wears(kind, &v, o.1)), Some(k), "{kind:?} {name}");
                for (i, x) in *set {
                    let p = &kind.params()[*i];
                    assert!((p.min..=p.max).contains(x), "{kind:?} {name} {}", p.name);
                }
            }
        }
    }
    #[test]
    fn delay_repeats_on_the_grid() {
        let slot = with(Kind::Delay, &[(0, 7.), (2, 0.), (3, 20.), (4, 20000.), (5, 0.), (6, 1.)]);
        let out = drive(&slot, 200, |i| if i == 0 { 1. } else { 0. });
        let at = (100..out.len()).max_by(|&a, &b| out[a][0].abs().total_cmp(&out[b][0].abs()));
        assert!((23999..=24001).contains(&at.unwrap()), "{at:?}");
    }
    #[test]
    fn vault_instruments_play() {
        // Side by side, or it takes minutes.
        std::thread::scope(|s| (0..4).for_each(|part| { s.spawn(move || for (i, m) in shelf::SHELF.iter().enumerate().skip(part).step_by(4) {
            let slot = Kind::Vault.restore(&encode(&vault::ready(i)));
            let held = vault::fetch(&slot.data);
            let bank = held.wait().clone();
            assert!(!bank.zones.is_empty() && bank.missing.is_empty(), "{}", m.name);
            let mut u = Unit::new(&slot, 48000., 120.).unwrap();
            let key = if m.group == "Drums" { 38 } else { 60.clamp(m.keys.0, m.keys.1) };
            u.note(key, 0.9);
            let mut top = 0f32;
            for b in 0..900 {
                if b == 500 {
                    u.note(key, 0.);
                }
                let mut x = [[0.; 2]; N];
                u.process(&slot, &mut x, 0.);
                assert!(x.iter().flatten().all(|v| v.is_finite()), "{}", m.name);
                top = x.iter().flatten().fold(top, |m, v| m.max(v.abs()));
            }
            println!("{} peaks at {top:.2}, {} zones", m.name, bank.zones.len());
            assert!((0.05..2.).contains(&top), "{} peaks at {top}", m.name);
        }); }));
    }
    #[test]
    fn flux_presets_play_in_tune() {
        for (i, p) in PRESETS.iter().enumerate() {
            let slot = Kind::Flux.restore(&encode(&preset(i)));
            let mut u = Unit::new(&slot, 48000., 120.).unwrap();
            u.note(57, 0.9);
            u.note(64, 0.9);
            let mut top = 0f32;
            for b in 0..700 {
                if b == 350 {
                    u.note(57, 0.);
                    u.note(64, 0.);
                }
                let mut x = [[0.; 2]; N];
                u.process(&slot, &mut x, 0.);
                assert!(x.iter().flatten().all(|v| v.is_finite()), "{}", p.name);
                top = x.iter().flatten().fold(top, |m, v| m.max(v.abs()));
            }
            assert!((0.05..2.).contains(&top), "{} peaks at {top}", p.name);
        }
        let slot = with(Kind::Flux, &[(0, 3.), (3, 0.), (22, 0.)]);
        let mut u = Unit::new(&slot, 48000., 120.).unwrap();
        u.note(69, 1.);
        let mut out = vec![];
        for _ in 0..200 {
            let mut x = [[0.; 2]; N];
            u.process(&slot, &mut x, 0.);
            out.extend(x);
        }
        assert!((pitch(&out[4800..]) - 440.).abs() < 0.5);
    }
}
