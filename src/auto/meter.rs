// Loudness after ITU BS.1770, true peak, spectrum and stereo image of one sound.
use crate::project::Frame;
use std::f64::consts::PI;

// Stands for silence everywhere, so that sums and differences stay finite.
pub const SILENT: f32 = -120.;
pub const BANDS: usize = 31;
// Centers of the third-octave bands, from 20 Hz to 20 kHz.
pub fn center(band: usize) -> f32 {
    1000. * 2f32.powf((band as f32 - 17.) / 3.)
}
pub fn power(db: f32) -> f64 {
    10f64.powf(db as f64 * 0.1)
}
pub fn decibels(power: f64) -> f32 {
    if power > 1e-12 {
        10. * power.log10() as f32
    } else {
        SILENT
    }
}
fn peak_db(v: f32) -> f32 {
    20. * v.max(1e-6).log10()
}

#[derive(Clone, Copy, Default)]
struct Biquad {
    c: [f64; 5],
    z: [f64; 2],
}
impl Biquad {
    fn run(&mut self, x: f64) -> f64 {
        let [b0, b1, b2, a1, a2] = self.c;
        let y = b0 * x + self.z[0];
        self.z[0] = b1 * x - a1 * y + self.z[1];
        self.z[1] = b2 * x - a2 * y;
        y
    }
}
// The two filters of the standard, designed for any sample rate.
fn weighting(hz: f64) -> [Biquad; 2] {
    let k = (PI * 1681.974450955533 / hz).tan();
    let q = 0.7071752369554196;
    let vh = 10f64.powf(3.999843853973347 / 20.);
    let vb = vh.powf(0.4996667741545416);
    let a = 1. + k / q + k * k;
    let shelf = [
        (vh + vb * k / q + k * k) / a,
        2. * (k * k - vh) / a,
        (vh - vb * k / q + k * k) / a,
        2. * (k * k - 1.) / a,
        (1. - k / q + k * k) / a,
    ];
    let k = (PI * 38.13547087602444 / hz).tan();
    let q = 0.5003270373238773;
    let a = 1. + k / q + k * k;
    let cut = [1., -2., 1., 2. * (k * k - 1.) / a, (1. - k / q + k * k) / a];
    [shelf, cut].map(|c| Biquad { c, z: [0.; 2] })
}
fn high_pass(cutoff: f64, hz: f64) -> Biquad {
    let k = (PI * cutoff.min(hz * 0.45) / hz).tan();
    let q = std::f64::consts::FRAC_1_SQRT_2;
    let a = 1. + k / q + k * k;
    Biquad {
        c: [1. / a, -2. / a, 1. / a, 2. * (k * k - 1.) / a, (1. - k / q + k * k) / a],
        z: [0.; 2],
    }
}

// Peaks between the samples, from three extra points on a windowed sinc.
const TAPS: usize = 16;
struct Between {
    last: [[f32; TAPS]; 2],
    points: [[f32; TAPS]; 3],
}
impl Between {
    fn new() -> Self {
        let points = std::array::from_fn(|p| {
            let taps: [f64; TAPS] = std::array::from_fn(|i| {
                let x = i as f64 - (TAPS / 2 - 1) as f64 - (p + 1) as f64 * 0.25;
                let window = (PI * x / TAPS as f64).cos().powi(2);
                (PI * x).sin() / (PI * x) * window
            });
            let sum: f64 = taps.iter().sum();
            taps.map(|t| (t / sum) as f32)
        });
        Self { last: [[0.; TAPS]; 2], points }
    }
    fn run(&mut self, f: Frame) -> f32 {
        let mut top = f[0].abs().max(f[1].abs());
        for (last, x) in self.last.iter_mut().zip(f) {
            last.copy_within(1.., 0);
            last[TAPS - 1] = x;
            for p in &self.points {
                let v: f32 = p.iter().zip(&*last).map(|(a, b)| a * b).sum();
                top = top.max(v.abs());
            }
        }
        top
    }
}

struct Fourier {
    size: usize,
    turns: Vec<[f32; 2]>,
    window: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
}
impl Fourier {
    fn new(size: usize) -> Self {
        let turn = |i: usize| std::f32::consts::TAU * i as f32 / size as f32;
        Self {
            size,
            turns: (0..size / 2).map(|i| [turn(i).cos(), -turn(i).sin()]).collect(),
            window: (0..size).map(|i| 0.5 - 0.5 * turn(i).cos()).collect(),
            re: vec![0.; size],
            im: vec![0.; size],
        }
    }
    // Left goes in as the real part and right as the imaginary one. Together the two
    // halves of the result hold the energy of both.
    fn run(&mut self, x: &[Frame]) {
        let bits = self.size.trailing_zeros();
        for (i, f) in x.iter().enumerate() {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            self.re[j] = f[0] * self.window[i];
            self.im[j] = f[1] * self.window[i];
        }
        let mut len = 2;
        while len <= self.size {
            let step = self.size / len;
            for start in (0..self.size).step_by(len) {
                for k in 0..len / 2 {
                    let [c, s] = self.turns[k * step];
                    let (a, b) = (start + k, start + k + len / 2);
                    let x = self.re[b] * c - self.im[b] * s;
                    let y = self.re[b] * s + self.im[b] * c;
                    (self.re[b], self.im[b]) = (self.re[a] - x, self.im[a] - y);
                    self.re[a] += x;
                    self.im[a] += y;
                }
            }
            len *= 2;
        }
    }
    fn energy(&self, i: usize) -> f64 {
        let (a, b) = (i, (self.size - i) % self.size);
        let p = |k: usize| (self.re[k] as f64).powi(2) + (self.im[k] as f64).powi(2);
        (p(a) + p(b)) / (self.size as f64).powi(2)
    }
}

// What one hundredth of a second holds.
#[derive(Clone, Copy, Default)]
struct Tick {
    weighted: f64,
    square: f64,
    peak: f32,
    high: f32,
}
pub struct Meter {
    hz: f32,
    filters: [[Biquad; 2]; 2],
    high: [Biquad; 2],
    between: Option<Between>,
    now: Tick,
    count: usize,
    length: usize,
    ticks: Vec<Tick>,
    top: f32,
    both: [f64; 3],
    fourier: Fourier,
    ring: Vec<Frame>,
    bands: [f64; BANDS],
    windows: usize,
    edges: Vec<(usize, usize)>,
}
impl Meter {
    // `exact` also finds the peaks between samples.
    pub fn new(hz: u32, exact: bool) -> Self {
        let size = ((hz as f32 * 0.17) as usize).next_power_of_two();
        let edge = |f: f32| ((f * size as f32 / hz as f32).round() as usize).clamp(1, size / 2);
        Self {
            hz: hz as f32,
            filters: [weighting(hz as f64); 2],
            high: [high_pass(5500., hz as f64); 2],
            between: exact.then(Between::new),
            now: Tick::default(),
            count: 0,
            length: hz as usize / 100,
            ticks: vec![],
            top: 0.,
            both: [0.; 3],
            fourier: Fourier::new(size),
            ring: Vec::with_capacity(size),
            bands: [0.; BANDS],
            windows: 0,
            edges: (0..BANDS)
                .map(|b| (edge(center(b) * 2f32.powf(-1. / 6.)), edge(center(b) * 2f32.powf(1. / 6.))))
                .collect(),
        }
    }
    pub fn add(&mut self, frames: &[Frame]) {
        let silent = frames.iter().all(|f| *f == [0.; 2]);
        if silent {
            for f in self.filters.iter_mut().flatten().chain(&mut self.high) {
                f.z = [0.; 2];
            }
        }
        for &f in frames {
            if !silent {
                let mut peak = f[0].abs().max(f[1].abs());
                if let Some(between) = &mut self.between {
                    peak = between.run(f);
                }
                for k in 0..2 {
                    let x = f[k] as f64;
                    let [a, b] = &mut self.filters[k];
                    let y = b.run(a.run(x));
                    self.now.weighted += y * y;
                    self.now.square += x * x;
                    self.now.high = self.now.high.max(self.high[k].run(x).abs() as f32);
                    self.both[k] += x * x;
                }
                self.both[2] += f[0] as f64 * f[1] as f64;
                self.now.peak = self.now.peak.max(peak);
            }
            self.count += 1;
            if self.count == self.length {
                self.top = self.top.max(self.now.peak);
                self.ticks.push(std::mem::take(&mut self.now));
                self.count = 0;
            }
            self.ring.push(f);
            if self.ring.len() == self.fourier.size {
                self.windows += 1;
                if self.ring.iter().any(|f| *f != [0.; 2]) {
                    self.fourier.run(&self.ring);
                    for (band, &(a, b)) in self.bands.iter_mut().zip(&self.edges) {
                        *band += (a..b.max(a + 1)).map(|i| self.fourier.energy(i)).sum::<f64>();
                    }
                }
                self.ring.copy_within(self.fourier.size / 2.., 0);
                self.ring.truncate(self.fourier.size / 2);
            }
        }
    }
    pub fn finish(self) -> Reading {
        let tick = self.length as f64;
        let blocks: Vec<[f64; 2]> = (0..(self.ticks.len() + 10).saturating_sub(40) / 10)
            .map(|b| {
                let part = &self.ticks[b * 10..b * 10 + 40];
                [
                    part.iter().map(|t| t.weighted).sum::<f64>() / (tick * 40.),
                    part.iter().map(|t| t.square).sum::<f64>() / (tick * 80.),
                ]
            })
            .collect();
        let loud = |p: f64| -0.691 + 10. * p.max(1e-20).log10();
        let mean = |over: f64| {
            let kept: Vec<_> = blocks.iter().filter(|b| loud(b[0]) > over).collect();
            let n = kept.len().max(1) as f64;
            let sum = |k: usize| kept.iter().map(|b| b[k]).sum::<f64>() / n;
            (sum(0), sum(1), kept.len())
        };
        let (first, _, _) = mean(-70.);
        let gate = (loud(first) - 10.).max(-70.);
        let (weighted, square, active) = mean(gate);
        let lufs = if active > 0 { loud(weighted) as f32 } else { SILENT };

        let mut steps: Vec<f32> =
            blocks.iter().map(|b| loud(b[0]) as f32).filter(|v| *v as f64 > gate).collect();
        steps.sort_by(f32::total_cmp);
        let part = |v: &[f32], u: f32| match v.len() {
            0 => SILENT,
            n => v[((n - 1) as f32 * u).round() as usize],
        };
        let peak = peak_db(self.top);
        let sorted = |get: fn(&Tick) -> f32, floor: f32| {
            let mut v: Vec<f32> =
                self.ticks.iter().map(|t| peak_db(get(t))).filter(|v| *v > floor).collect();
            v.sort_by(f32::total_cmp);
            v
        };
        let peaks = sorted(|t| t.peak, peak - 40.);
        let highs = sorted(|t| t.high, peak - 40.);

        // A hit rises well above the last few hundredths of a second.
        let level: Vec<f32> =
            self.ticks.iter().map(|t| decibels(t.square / (tick * 2.))).collect();
        let strong = part(&peaks, 0.9) - 26.;
        let mut hits = 0;
        let mut last = 0;
        for i in 3..level.len() {
            let low = level[i.saturating_sub(5)..i].iter().fold(0f32, |a, b| a.min(*b));
            if level[i] > strong && level[i] - low > 7. && i > last + 7 {
                hits += 1;
                last = i;
            }
        }
        let [ll, rr, lr] = self.both;
        let windows = self.windows.max(1) as f64;
        let (mid, side) = ((ll + rr + 2. * lr) * 0.25, (ll + rr - 2. * lr) * 0.25);
        Reading {
            lufs,
            peak,
            crest: if active > 0 { peak - decibels(square) } else { 0. },
            range: part(&steps, 0.95) - part(&steps, 0.2),
            active: active as f32 / blocks.len().max(1) as f32,
            usual: part(&peaks, 0.95),
            dense: part(&peaks, 0.985),
            sharp: part(&highs, 0.95),
            hits: hits as f32 * 100. / level.len().max(1) as f32,
            match_lr: if ll * rr > 1e-12 { (lr / (ll * rr).sqrt()) as f32 } else { 1. },
            side: (decibels(side) - decibels(mid)).clamp(-60., 60.),
            bands: self.bands.map(|v| decibels(v / windows)),
            seconds: level.len() as f32 * self.length as f32 / self.hz,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Reading {
    // Integrated and gated.
    pub lufs: f32,
    pub peak: f32,
    pub crest: f32,
    // Between the quiet and the loud moments that count.
    pub range: f32,
    pub active: f32,
    // Peaks that only one moment in twenty, or in seventy, goes over.
    pub usual: f32,
    pub dense: f32,
    // The same as `usual` for the highs alone, where the S sounds are.
    pub sharp: f32,
    pub hits: f32,
    // One when both sides are the same, zero when they have nothing in common.
    pub match_lr: f32,
    pub side: f32,
    pub bands: [f32; BANDS],
    pub seconds: f32,
}
impl Reading {
    pub fn silent(&self) -> bool {
        self.lufs < -65.
    }
    // Average energy between two frequencies.
    pub fn near(&self, lo: f32, hi: f32) -> f32 {
        near(&self.bands, lo, hi)
    }
    // Part of the energy below a frequency, from zero to one.
    pub fn below(&self, hz: f32) -> f32 {
        let all: f64 = self.bands.iter().map(|v| power(*v)).sum();
        let low: f64 =
            (0..BANDS).filter(|b| center(*b) < hz).map(|b| power(self.bands[b])).sum();
        (low / all.max(1e-12)) as f32
    }
    pub fn loudest(&self, lo: f32, hi: f32) -> usize {
        (0..BANDS)
            .filter(|b| (lo..=hi).contains(&center(*b)))
            .max_by(|a, b| self.bands[*a].total_cmp(&self.bands[*b]))
            .unwrap_or(0)
    }
}
pub fn near(bands: &[f32; BANDS], lo: f32, hi: f32) -> f32 {
    let (mut sum, mut n) = (0., 0);
    for (b, v) in bands.iter().enumerate() {
        if (lo * 0.95..=hi * 1.05).contains(&center(b)) {
            sum += power(*v);
            n += 1;
        }
    }
    decibels(sum / n.max(1) as f64)
}

// How much each of the twelve tones sounds.
pub struct Tones {
    hz: f32,
    step: usize,
    acc: (f32, usize),
    fourier: Fourier,
    ring: Vec<Frame>,
    sum: [f32; 12],
}
impl Tones {
    pub fn new(hz: u32) -> Self {
        let step = (hz as f32 / 11000.).round().max(1.) as usize;
        let fourier = Fourier::new(8192);
        Self { hz: hz as f32 / step as f32, step, acc: (0., 0), fourier, ring: vec![], sum: [0.; 12] }
    }
    pub fn add(&mut self, frames: &[Frame]) {
        for f in frames {
            self.acc.0 += f[0] + f[1];
            self.acc.1 += 1;
            if self.acc.1 < self.step {
                continue;
            }
            self.ring.push([self.acc.0 / self.step as f32, 0.]);
            self.acc = (0., 0);
            if self.ring.len() == self.fourier.size {
                self.look();
                let half = self.fourier.size / 2;
                self.ring.copy_within(half.., 0);
                self.ring.truncate(half);
            }
        }
    }
    fn look(&mut self) {
        if self.ring.iter().all(|f| f[0].abs() < 1e-4) {
            return;
        }
        self.fourier.run(&self.ring);
        let wide = self.hz / self.fourier.size as f32;
        let (a, b) = ((62. / wide) as usize, (2100. / wide) as usize);
        let e: Vec<f32> = (a - 1..=b + 1).map(|i| self.fourier.energy(i).sqrt() as f32).collect();
        let top = e.iter().fold(0f32, |m, v| m.max(*v));
        // Only clear tones count. Drums spread over everything between them.
        for k in 8..e.len().saturating_sub(8) {
            let around = e[k - 8..=k + 8].iter().sum::<f32>() / 17.;
            if e[k] < e[k - 1] || e[k] <= e[k + 1] || e[k] < top * 0.04 || e[k] < around * 2. {
                continue;
            }
            let bend = e[k - 1] - 2. * e[k] + e[k + 1];
            let off = if bend < 0. { 0.5 * (e[k - 1] - e[k + 1]) / bend } else { 0. };
            let note = 69. + 12. * ((a - 1 + k) as f32 + off).mul_add(wide / 440., 0.).log2();
            let miss = (note - note.round()).abs();
            self.sum[(note.round() as i32).rem_euclid(12) as usize] +=
                (e[k] / top).sqrt() * (1. - 1.6 * miss).max(0.);
        }
    }
    pub fn finish(self) -> [f32; 12] {
        self.sum
    }
}
