// Processors in the spirit of well-known studio hardware. Each one adds no latency.
use super::*;

const LOWS: [f32; 4] = [20., 30., 60., 100.];
const HIGHS: [f32; 7] = [3000., 4000., 5000., 8000., 10000., 12000., 16000.];
const CUTS: [f32; 3] = [5000., 10000., 20000.];
const FET: [f32; 5] = [4., 8., 12., 20., 30.];
const BUS: [f32; 3] = [2., 4., 10.];
const BUS_ATTACK: [f32; 6] = [0.1, 0.3, 1., 3., 10., 30.];
const BUS_RELEASE: [f32; 4] = [100., 300., 600., 1200.];

pub static OPTO: &[Param] = &[
    param("Peak reduction", 0., 1., 0.35, Percent),
    param("Gain", 0., 30., 3., Db),
    param("Mode", 0., 1., 0., Choice(&["Compress", "Limit"])),
    param("Emphasis", 0., 1., 0., Percent),
];
pub static FET_76: &[Param] = &[
    param("Input", -12., 36., 6., Db),
    param("Output", -36., 12., -3., Db),
    param("Attack", 0.02, 0.8, 0.3, Ms),
    param("Release", 50., 1100., 200., Ms),
    param("Ratio", 0., 4., 0., Choice(&["4", "8", "12", "20", "All"])),
];
pub static GLUE: &[Param] = &[
    param("Threshold", -40., 0., -14., Db),
    param("Ratio", 0., 2., 0., Choice(&["2:1", "4:1", "10:1"])),
    param(
        "Attack",
        0.,
        5.,
        4.,
        Choice(&["0.1 ms", "0.3 ms", "1 ms", "3 ms", "10 ms", "30 ms"]),
    ),
    param(
        "Release",
        0.,
        4.,
        4.,
        Choice(&["0.1 s", "0.3 s", "0.6 s", "1.2 s", "Auto"]),
    ),
    param("Makeup", -6., 18., 0., Db),
    param("Ignore bass", 20., 300., 60., Hz),
    param("Mix", 0., 1., 1., Percent),
];
pub static TUBE_EQ: &[Param] = &[
    param(
        "Low frequency",
        0.,
        3.,
        2.,
        Choice(&["20 Hz", "30 Hz", "60 Hz", "100 Hz"]),
    ),
    param("Low boost", 0., 10., 0., Factor),
    param("Low cut", 0., 10., 0., Factor),
    param(
        "High frequency",
        0.,
        6.,
        4.,
        Choice(&["3k", "4k", "5k", "8k", "10k", "12k", "16k"]),
    ),
    param("High boost", 0., 10., 0., Factor),
    param("Bandwidth", 0., 1., 0.5, Percent),
    param("High cut", 0., 10., 0., Factor),
    param("Cut frequency", 0., 2., 1., Choice(&["5k", "10k", "20k"])),
    param("Tubes", 0., 1., 0.2, Percent),
];
pub static TAPE: &[Param] = &[
    param("Drive", 0., 18., 5., Db),
    param("Speed", 0., 2., 1., Choice(&["7.5 ips", "15 ips", "30 ips"])),
    param("Wow", 0., 1., 0.1, Percent),
    param("Hiss", 0., 1., 0., Percent),
    param("Output", -18., 12., 0., Db),
];
pub static DEESS: &[Param] = &[
    param("Frequency", 2500., 12000., 6000., Hz),
    param("Threshold", -60., 0., -30., Db),
    param("Range", 0., 18., 8., Db),
    param("Listen", 0., 1., 0., Choice(&["Voice", "Only the S"])),
];
pub static GATE: &[Param] = &[
    param("Threshold", -80., 0., -45., Db),
    param("Attack", 0.1, 50., 1., Ms),
    param("Hold", 1., 500., 60., Ms),
    param("Release", 5., 1000., 120., Ms),
    param("Reduction", -80., 0., -60., Db),
];
pub static WIDTH: &[Param] = &[
    param("Width", 0., 2., 1.3, Percent),
    param("Mono below", 20., 500., 120., Hz),
    param("Spread", 0., 1., 0., Percent),
    param("Output", -18., 12., 0., Db),
];
pub static CRUSH: &[Param] = &[
    param("Bits", 2., 16., 10., Count),
    param("Sample rate", 500., 48000., 12000., Hz),
    param("Tone", 500., 20000., 14000., Hz),
    param("Mix", 0., 1., 1., Percent),
];
pub static PHASER: &[Param] = &[
    param("Rate", 0.05, 8., 0.4, Hz),
    param("Depth", 0., 1., 0.7, Percent),
    param("Center", 200., 4000., 900., Hz),
    param("Feedback", 0., 0.9, 0.4, Percent),
    param("Mix", 0., 1., 0.5, Percent),
];

pub struct Classic {
    kind: Kind,
    sr: f32,
    c: [f32; 8],
    bands: [Biquad; 4],
    // Quick and slow gain reduction. Together they release like an optical cell.
    fast: f32,
    slow: f32,
    hold: f32,
    low: Frame,
    kept: Frame,
    loops: Frame,
    last: [f64; 2],
    passes: [Frame; 6],
    phase: f32,
    line: Line,
    noise: u32,
}
fn follow(env: &mut f32, want: f32, down: f32, up: f32) {
    *env = snap(*env + (want - *env) * if want < *env { down } else { up });
}
// Tubes and tape: one antiderivative step keeps aliasing low without oversampling.
fn saturate(x: Frame, last: &mut [f64; 2]) -> Frame {
    std::array::from_fn(|k| {
        let a = x[k] as f64;
        let b = std::mem::replace(&mut last[k], a);
        if (a - b).abs() < 1e-4 {
            clip_curve((a + b) * 0.5, 1.) as f32
        } else {
            ((clip_integral(a, 1.) - clip_integral(b, 1.)) / (a - b)) as f32
        }
    })
}
impl Classic {
    pub fn new(kind: Kind, sr: f32) -> Self {
        Self {
            kind,
            sr,
            c: [0.; 8],
            bands: Default::default(),
            fast: 0.,
            slow: 0.,
            hold: 0.,
            low: [0.; 2],
            kept: [0.; 2],
            loops: [0.; 2],
            last: [0.; 2],
            passes: [[0.; 2]; 6],
            phase: 0.,
            line: Line::new(if matches!(kind, Kind::Tape | Kind::Width) {
                (sr * 0.02) as usize
            } else {
                0
            }),
            noise: 0x2545f491,
        }
    }
    // Everything that depends only on the knobs.
    pub fn set(&mut self, v: &[f32]) {
        let sr = self.sr;
        let ms = |t: f32| 1. - (-1000. / (t * sr)).exp();
        let mut c = [0.; 8];
        match self.kind {
            Kind::Opto => {
                c[0] = -4. - 38. * v[0];
                c[1] = if v[2] > 0.5 { 12. } else { 3. };
                c[2] = db(v[1]);
                c[3] = (v[0] * 8.).min(1.);
                c[4] = pole(1200., sr);
                c[5] = ms(8.);
                c[6] = ms(70.);
                c[7] = ms(1400.);
            }
            Kind::Fet => {
                c[0] = db(v[0]);
                c[1] = db(v[1]);
                c[2] = ms(v[2]);
                c[3] = ms(v[3]);
                c[4] = FET[(v[4] as usize).min(4)];
                c[5] = if v[4] > 3.5 { 1. } else { 0.25 };
            }
            Kind::Glue => {
                c[0] = ms(BUS_ATTACK[(v[2] as usize).min(5)]);
                let auto = v[3] > 3.5;
                c[1] = ms(BUS_RELEASE.get(v[3] as usize).copied().unwrap_or(90.));
                c[2] = if auto { ms(1500.) } else { c[1] };
                c[3] = if auto { ms(120.) } else { c[0] };
                c[4] = db(v[4]);
                c[5] = pole(v[5], sr);
                c[6] = BUS[(v[1] as usize).min(2)];
            }
            Kind::TubeEq => {
                let low = LOWS[(v[0] as usize).min(3)];
                let bands = [
                    (1, low * 1.4, v[1] * 1.35, 0.6),
                    (1, low * 4., -v[2] * 1.5, 0.55),
                    (
                        0,
                        HIGHS[(v[3] as usize).min(6)],
                        v[4] * 1.6,
                        2.2 - 1.8 * v[5],
                    ),
                    (2, CUTS[(v[7] as usize).min(2)], -v[6] * 1.6, 0.6),
                ];
                for (b, (shape, hz, gain, q)) in self.bands.iter_mut().zip(bands) {
                    b.c = Biquad::design(shape, hz, gain, q, sr);
                }
            }
            Kind::Tape => {
                let speed = (v[1] as usize).min(2);
                c[0] = db(v[0]);
                c[1] = db(v[4] - v[0] * 0.7);
                c[2] = pole([9000., 15000., 21000.][speed], sr);
                c[3] = v[3] * v[3] * 0.012;
                self.bands[0].c =
                    Biquad::design(0, [55., 75., 110.][speed], [2.4, 1.6, 0.8][speed], 0.9, sr);
            }
            Kind::Deess => {
                self.bands[0].c = Biquad::design(3, v[0], 0., 0.7, sr);
                c[0] = ms(0.6);
                c[1] = ms(55.);
                c[2] = pole(v[0] * 0.6, sr);
            }
            Kind::Gate => {
                c[0] = ms(v[1]);
                c[1] = ms(v[3]);
                c[2] = v[2] * 0.001 * sr;
                c[3] = db(v[4]);
            }
            Kind::Width => {
                c[0] = pole(v[1], sr);
                c[1] = db(v[3]);
            }
            Kind::Crush => {
                c[0] = (v[1] / sr).min(1.);
                c[1] = 2f32.powf(v[0] - 1.);
                c[2] = pole(v[2], sr);
            }
            _ => {}
        }
        self.c = c;
    }
    // Returns the sound and the gain change in dB for the meter.
    pub fn run(&mut self, x: Frame, v: &[f32]) -> (Frame, f32) {
        let c = self.c;
        let loud = |f: Frame| 20. * f[0].abs().max(f[1].abs()).max(1e-6).log10();
        match self.kind {
            Kind::Opto => {
                let mut key = x;
                for k in 0..2 {
                    self.low[k] = snap(self.low[k] + c[4] * (x[k] - self.low[k]));
                    key[k] += (x[k] - self.low[k]) * v[3] * 2.;
                }
                let want = compressor_gain(&[c[0], c[1], 0., 0., 14.], loud(key)) * c[3];
                follow(&mut self.fast, want, c[5], c[6]);
                follow(&mut self.slow, want, c[6], c[7]);
                let gr = (self.fast + self.slow) * 0.5;
                let g = db(gr) * c[2];
                // The output tube rounds loud peaks very slightly.
                let y = x.map(|s| {
                    let s = s * g;
                    s + (s.tanh() - s) * 0.35
                });
                (y, gr)
            }
            Kind::Fet => {
                let hot = x.map(|s| s * c[0]);
                let want = compressor_gain(&[-18., c[4], 0., 0., 3.], loud(hot));
                follow(&mut self.fast, want, c[2], c[3]);
                let g = db(self.fast);
                let y = hot.map(|s| {
                    let s = s * g * 1.6;
                    (s + (s.tanh() - s) * c[5]) / 1.6 * c[1]
                });
                (y, self.fast)
            }
            Kind::Glue => {
                let mut key = x;
                for k in 0..2 {
                    self.low[k] = snap(self.low[k] + c[5] * (x[k] - self.low[k]));
                    key[k] -= self.low[k];
                }
                let want = compressor_gain(&[v[0], c[6], 0., 0., 6.], loud(key));
                follow(&mut self.fast, want, c[0], c[1]);
                follow(&mut self.slow, want, c[3], c[2]);
                let gr = (self.fast + self.slow) * 0.5;
                let g = 1. + (db(gr) * c[4] - 1.) * v[6];
                (x.map(|s| s * g), gr)
            }
            Kind::TubeEq => {
                let mut y = x;
                for b in &mut self.bands {
                    y = b.run(y);
                }
                let warm = saturate(y, &mut self.last);
                (
                    std::array::from_fn(|k| y[k] + (warm[k] - y[k]) * v[8]),
                    0.,
                )
            }
            Kind::Tape => {
                let hot = saturate(x.map(|s| s * c[0]), &mut self.last);
                let mut y = self.bands[0].run(hot);
                for k in 0..2 {
                    self.low[k] = snap(self.low[k] + c[2] * (y[k] - self.low[k]));
                    y[k] = self.low[k];
                }
                self.line.push(y);
                // Slow wow plus quicker flutter, both derived from one phase.
                self.phase = (self.phase + 0.35 / self.sr).fract();
                let p = TAU * self.phase;
                let sway = 1. + 0.62 * p.sin() + 0.06 * (p * 17.).sin();
                y = self.line.read(sway * v[2] * 0.0035 * self.sr);
                self.noise ^= self.noise << 13;
                self.noise ^= self.noise >> 17;
                self.noise ^= self.noise << 5;
                let hiss = self.noise as i32 as f32 / 2147483648. * c[3];
                (y.map(|s| (s + hiss) * c[1]), 0.)
            }
            Kind::Deess => {
                let high = self.bands[0].run(x);
                let over = (v[1] - loud(high)) * 0.8;
                follow(&mut self.fast, over.clamp(-v[2], 0.), c[0], c[1]);
                let g = db(self.fast);
                // The cut itself uses a gentle slope, whose phase lets the two parts add up cleanly.
                for k in 0..2 {
                    self.low[k] = snap(self.low[k] + c[2] * (x[k] - self.low[k]));
                }
                let y = if v[3] > 0.5 {
                    high
                } else {
                    std::array::from_fn(|k| self.low[k] + (x[k] - self.low[k]) * g)
                };
                (y, self.fast)
            }
            Kind::Gate => {
                let level = loud(x);
                // Three dB between opening and closing keeps it from chattering.
                let open = self.hold > 0.;
                if level > v[0] - if open { 3. } else { 0. } {
                    self.hold = c[2].max(1.);
                } else {
                    self.hold = (self.hold - 1.).max(0.);
                }
                let want = if self.hold > 0. { 0. } else { -1. };
                // Zero is open, minus one is closed.
                follow(&mut self.fast, want, c[1], c[0]);
                let g = c[3] + (1. - c[3]) * (1. + self.fast);
                (x.map(|s| s * g), 20. * g.max(1e-4).log10())
            }
            Kind::Width => {
                let mid = (x[0] + x[1]) * 0.5;
                let mut side = (x[0] - x[1]) * 0.5 * v[0];
                self.line.push([mid; 2]);
                side += self.line.read(0.011 * self.sr)[0] * v[2] * 0.6;
                self.low[0] = snap(self.low[0] + c[0] * (side - self.low[0]));
                side -= self.low[0];
                ([(mid + side) * c[1], (mid - side) * c[1]], 0.)
            }
            Kind::Crush => {
                self.phase += c[0];
                if self.phase >= 1. {
                    self.phase = self.phase.fract();
                    self.kept = x.map(|s| (s * c[1]).round() / c[1]);
                }
                let mut y = [0.; 2];
                for k in 0..2 {
                    self.low[k] = snap(self.low[k] + c[2] * (self.kept[k] - self.low[k]));
                    y[k] = x[k] + (self.low[k] - x[k]) * v[3];
                }
                (y, 0.)
            }
            _ => {
                self.phase = (self.phase + v[0] / self.sr).fract();
                let mut y = x;
                for k in 0..2 {
                    let sweep = (TAU * (self.phase + k as f32 * 0.2)).sin() * v[1] * 1.6;
                    let hz = (v[2] * sweep.exp2()).min(self.sr * 0.4);
                    let t = (PI * hz / self.sr).tan();
                    let a = (t - 1.) / (t + 1.);
                    let mut s = x[k] + self.loops[k] * v[3];
                    for z in &mut self.passes {
                        let o = a * s + z[k];
                        z[k] = snap(s - a * o);
                        s = o;
                    }
                    self.loops[k] = snap(s);
                    y[k] = x[k] + (s - x[k]) * v[4];
                }
                (y, 0.)
            }
        }
    }
}
// Response of the Tube EQ, for its picture.
pub fn tube_curve(v: &[f32], hz: f32, sr: f32) -> f32 {
    let mut unit = Classic::new(Kind::TubeEq, sr);
    unit.set(v);
    let w = TAU * hz.min(sr * 0.49) / sr;
    let power = |c0: f32, c1: f32, c2: f32| {
        let re = c0 + c1 * w.cos() + c2 * (2. * w).cos();
        let im = c1 * w.sin() + c2 * (2. * w).sin();
        re * re + im * im
    };
    unit.bands
        .iter()
        .map(|b| {
            let [b0, b1, b2, a1, a2] = b.c;
            10. * (power(b0, b1, b2) / power(1., a1, a2)).max(1e-9).log10()
        })
        .sum()
}
