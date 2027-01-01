use crate::project::*;
use std::f32::consts::TAU;

pub fn voice(t: &Track, n: Note, x: f32, duration: f32) -> Frame {
    voice_pitch(t, t.pitch, n, x, duration)
}
pub fn voice_pitch(t: &Track, tune: f32, n: Note, x: f32, duration: f32) -> Frame {
    precise(t, tune, n, x as f64, duration)
}
pub fn precise(t: &Track, tune: f32, n: Note, seconds: f64, duration: f32) -> Frame {
    tuned(t, ratio(n, tune), n, seconds, duration, None, None)
}
pub fn ratio(n: Note, tune: f32) -> f32 {
    2f32.powf((n.key as f32 - 60. + tune) / 12.)
}
// Where a transposed clip is reading. Kept between samples so the pitch can move freely.
#[derive(Clone, Copy, Default)]
pub struct Grain {
    live: bool,
    time: f64,
    phase: f64,
    a: f64,
    b: f64,
}
impl Grain {
    // Two crossfading readers run at the new pitch. Each new one starts where the waveform
    // matches the old one, so voices keep a clean tone.
    fn next(&mut self, time: f64, pitch: f64, hz: f64, read: &impl Fn(f64) -> Frame) -> Frame {
        let hop = hz * 0.03;
        let dt = time - self.time;
        self.time = time;
        if self.live && !(0. ..hop * 0.5).contains(&dt) {
            self.live = false;
        }
        if self.live {
            self.phase += dt;
            self.a += dt * pitch;
            self.b += dt * pitch;
        } else {
            if pitch == 1. {
                return read(time);
            }
            *self = Self {
                live: true,
                time,
                phase: hop,
                a: time,
                b: time,
            };
        }
        if self.phase >= hop {
            self.phase -= hop;
            self.a = self.b;
            if pitch == 1. && self.a == time {
                self.live = false;
                return read(time);
            }
            let from = time + (hop - self.phase) * (1. - pitch);
            self.b = from + Self::lag(self.a, from, hz, read);
        }
        let w = 0.5 + 0.5 * (TAU * 0.5 * (self.phase / hop) as f32).cos();
        let (a, b) = (read(self.a), read(self.b));
        std::array::from_fn(|k| a[k] * w + b[k] * (1. - w))
    }
    fn lag(a: f64, b: f64, hz: f64, read: &impl Fn(f64) -> Frame) -> f64 {
        let step = (hz / 11025.).floor().max(1.);
        let reach = ((hz * 0.008 / step) as usize).min(200);
        let size = ((hz * 0.016 / step) as usize).min(400);
        let mono = |at: f64| {
            let v = read(at.floor());
            v[0] + v[1]
        };
        let mut old = [0f32; 400];
        let mut new = [0f32; 800];
        for (i, v) in old[..size].iter_mut().enumerate() {
            *v = mono(a + i as f64 * step);
        }
        for (i, v) in new[..size + reach * 2].iter_mut().enumerate() {
            *v = mono(b + (i as f64 - reach as f64) * step);
        }
        let old = &old[..size];
        let power: f32 = old.iter().map(|v| v * v).sum();
        if power < 1e-6 * size as f32 {
            return 0.;
        }
        let score = |k: usize| {
            let (mut both, mut own) = (0., 1e-9);
            for (x, y) in old.iter().zip(&new[k..k + size]) {
                both += x * y;
                own += y * y;
            }
            both / (power * own).sqrt() - 0.03 * (k as f32 - reach as f32).abs() / reach as f32
        };
        let mut best = (0., reach);
        for k in 0..reach * 2 {
            let v = score(k);
            if v > best.0 {
                best = (v, k);
            }
        }
        if best.0 < 0.4 {
            return 0.;
        }
        // Settle between two coarse positions.
        let mut shift = 0.;
        if best.1 > 0 && best.1 + 1 < reach * 2 {
            let (l, r) = (score(best.1 - 1), score(best.1 + 1));
            let bend = l - 2. * best.0 + r;
            if bend < -1e-6 {
                shift = (0.5 * (l - r) / bend).clamp(-0.5, 0.5) as f64;
            }
        }
        (best.1 as f64 - reach as f64 + shift) * step + a.fract() - b.fract()
    }
}
pub fn tuned(
    t: &Track,
    pitch: f32,
    n: Note,
    seconds: f64,
    duration: f32,
    grain: Option<&mut Grain>,
    voice: Option<(&crate::sung::Voice, &mut crate::sung::Singer)>,
) -> Frame {
    let x = seconds as f32;
    if x < 0. || x >= duration {
        return [0.; 2];
    }
    let a = TAU * 261.62555 * pitch * x;
    let env = (x * 300.).min(1.) * ((duration - x) * 100.).min(1.);
    let mut hash = (x * 48000.) as u32;
    hash = hash.wrapping_mul(0x9e3779b9);
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x85ebca6b);
    let noise = (hash as i32 as f32) / 2147483648.;
    let v = match t.sound {
        Sound::Kick => {
            ((TAU * (49. * x + 2.7 * (1. - (-40. * x).exp())) * pitch).sin() * 0.94
                + noise * 0.22 * (-300. * x).exp())
                * (-8. * x).exp()
        }
        Sound::Hat => noise * 0.45 * (-47. * x).exp(),
        Sound::Clap => noise * 0.65 * (-19. * x).exp() * (0.68 + 0.32 * (x * 352.).cos()),
        Sound::Bass => (a.sin() + 0.16 * (2. * a).sin()) * 0.57,
        Sound::Keys if t.patch == 1 => {
            (a + 2.6 * (a * 2.).sin() * (-6. * x).exp()).sin() * 0.32 * (-1.45 * x).exp()
        }
        Sound::Keys if t.patch == 2 => {
            ((a * 0.996).sin() + (a * 1.004).sin() + 0.5 * (0.5 * a).sin())
                * 0.16
                * (x * 6.).min(1.)
        }
        Sound::Keys if t.patch == 3 => {
            (a.sin() + 0.5 * (2. * a).sin() + 0.3 * (3. * a).sin() + 0.25 * (4. * a).sin()) * 0.28
        }
        Sound::Keys => {
            (a.sin() + 0.28 * (2.003 * a).sin() + 0.13 * (3. * a).sin()) * 0.32 * (-2.3 * x).exp()
        }
        Sound::Pluck => {
            (a.sin() + 0.42 * (a * 2.01).sin() + 0.19 * (a * 4.).sin()) * 0.38 * (-11. * x).exp()
        }
        Sound::Sample => {
            let size = t.audio.len();
            let time = seconds * t.hz as f64;
            let pitch = pitch as f64;
            let start = t.start as f64 * size as f64;
            let read = |offset: f64| -> Frame {
                let pos = start + offset;
                if offset < 0. || pos >= t.end as f64 * size as f64 || size == 0 {
                    return [0.; 2];
                }
                let pos = if t.rev {
                    (size as f64 - 1. - pos).max(0.)
                } else {
                    pos
                };
                let i = (pos as usize).min(size - 1);
                std::array::from_fn(|k| {
                    let a = t.audio[i][k];
                    let u = pos.fract() as f32;
                    if u < 1e-6 {
                        return a;
                    }
                    let b = t.audio[(i + 1).min(size - 1)][k];
                    let l = t.audio[i.saturating_sub(1)][k];
                    let r = t.audio[(i + 2).min(size - 1)][k];
                    a + 0.5
                        * u
                        * (b - l + u * (2. * l - 5. * a + 4. * b - r + u * (3. * (a - b) + r - l)))
                })
            };
            // Overlap two windowed grains on a fixed time grid. Their source clocks
            // advance at the pitch ratio while grain centers follow the original timeline.
            let y = if let Some((voice, singer)) = voice {
                let shifted = |at: f64| read(at - start);
                singer.next(voice, start + time, pitch, t.hz as f64, &shifted)
            } else if let Some(grain) = grain {
                grain.next(time, pitch, t.hz as f64, &read)
            } else if pitch == 1. {
                read(time)
            } else {
                let hop = t.hz as f64 * 0.035;
                let phase = time % hop;
                let w = 0.5 + 0.5 * (TAU * 0.5 * (phase / hop) as f32).cos();
                let a = read(time + phase * (pitch - 1.));
                let b = read(time + (phase - hop) * (pitch - 1.));
                std::array::from_fn(|k| a[k] * w + b[k] * (1. - w))
            };
            return [
                y[0] * n.vel * (1. - n.pan).min(1.),
                y[1] * n.vel * (1. + n.pan).min(1.),
            ];
        }
    } * env
        * n.vel;
    [v * (1. - n.pan).min(1.), v * (1. + n.pan).min(1.)]
}
// Decaying filters settle on denormal numbers, which are far slower than normal ones.
fn snap(v: f32) -> f32 {
    if v.abs() < 1e-15 {
        0.
    } else {
        v
    }
}
// Sides for a sound that has none, like a voice recorded in mono: the same sound with its
// phase turned more and more along the spectrum, added on the left and taken away on the right.
// In mono both cancel, so nothing changes there.
#[derive(Default, Clone, Copy)]
struct Opener {
    stages: [[f32; 4]; 6],
    bass: [f32; 2],
    keep: f32,
    fade: f32,
    mid: f32,
    side: f32,
    share: f32,
}
impl Opener {
    fn new(sr: f32) -> Self {
        let mut stages = [[0f32; 4]; 6];
        for (s, f) in stages.iter_mut().zip([120., 312., 811., 2109., 5483., 14257.]) {
            let w = TAU * f32::min(f, sr * 0.45) / sr;
            // Wide turns that follow each other closely leave both sides equally loud.
            let alpha = w.sin() / 0.5;
            (s[0], s[1]) = ((1. - alpha) / (1. + alpha), -2. * w.cos() / (1. + alpha));
        }
        Self {
            stages,
            keep: (-TAU * 140. / sr).exp(),
            fade: (-25. / sr).exp(),
            ..Default::default()
        }
    }
    // A sound with sides of its own keeps exactly those.
    fn run(&mut self, m: f32, s: f32, width: f32) -> f32 {
        self.mid = snap(m * m + (self.mid - m * m) * self.fade);
        self.side = snap(s * s + (self.side - s * s) * self.fade);
        let mono = if self.mid > 1e-9 { (1. - self.side / self.mid * 20.).clamp(0., 1.) } else { self.share };
        self.share = snap(mono + (self.share - mono) * self.fade);
        let mut x = m;
        for z in &mut self.bass {
            *z = snap(x + (*z - x) * self.keep);
            x -= *z;
        }
        for [c, b, z1, z2] in &mut self.stages {
            let y = *c * x + *z1;
            *z1 = snap(*b * x - *b * y + *z2);
            *z2 = snap(x - *c * y);
            x = y;
        }
        x * (width - 1.).clamp(0., 1.) * 0.8 * self.share
    }
}
#[derive(Default, Clone, Copy)]
struct Bell {
    coeff: [f32; 5],
    z1: Frame,
    z2: Frame,
}
impl Bell {
    fn new([f, g, q]: [f32; 3], sr: f32) -> Self {
        let a = 10f32.powf(g.clamp(-24., 24.) / 40.);
        let angle = TAU * f.clamp(20., sr * 0.47) / sr;
        let alpha = angle.sin() / (2. * q.clamp(0.25, 12.));
        let d = (1. + alpha / a).recip();
        let b = -2. * angle.cos() * d;
        Self {
            coeff: [
                (1. + alpha * a) * d,
                b,
                (1. - alpha * a) * d,
                b,
                (1. - alpha / a) * d,
            ],
            ..Default::default()
        }
    }
    fn run(&mut self, mut y: Frame) -> Frame {
        let [b0, b1, b2, a1, a2] = self.coeff;
        for k in 0..2 {
            let x = y[k];
            y[k] = b0 * x + self.z1[k];
            self.z1[k] = snap(b1 * x - a1 * y[k] + self.z2[k]);
            self.z2[k] = snap(b2 * x - a2 * y[k]);
        }
        y
    }
}
pub struct Fx {
    // Capture the unmodulated controls before the first audio block.
    defaults: Vec<f32>,
    bells: [Bell; 7],
    opener: Opener,
    count: usize,
    sr: f32,
    low: Frame,
    high: Frame,
    eq: [f32; 3],
    coeff: [f32; 2],
    tuner: Option<Tuner>,
    lp: Frame,
    env: f32,
    delay: Vec<Frame>,
    room: Vec<Frame>,
    i: usize,
    alpha: f32,
    release: f32,
}
impl Fx {
    pub fn carry(&mut self, old: &mut Self) {
        if self.count == old.count {
            for (a, b) in self.bells.iter_mut().zip(&old.bells) {
                a.z1 = b.z1;
                a.z2 = b.z2;
            }
        }
        self.opener = old.opener;
        self.low = old.low;
        self.high = old.high;
        self.lp = old.lp;
        self.env = old.env;
        self.i = old.i;
        if self.delay.len() == old.delay.len() {
            std::mem::swap(&mut self.delay, &mut old.delay);
        }
        if self.room.len() == old.room.len() {
            std::mem::swap(&mut self.room, &mut old.room);
        }
        if self.tuner.is_some() && old.tuner.is_some() {
            std::mem::swap(&mut self.tuner, &mut old.tuner);
        }
    }

    pub fn new(t: &Track, sr: f32, bpm: f32) -> Self {
        let mut bells = [Bell::default(); 7];
        let mut count = 0;
        for b in t.native.bands {
            if b[1].abs() > 0.001 {
                bells[count] = Bell::new(b, sr);
                count += 1;
            }
        }
        let auto = |name: &str| t.native.lanes.iter().any(|a| a.0 == name);
        Self {
            defaults: t.native.lanes.iter().map(|(name, _, _, _)| match name.as_str() {
                "Low" => t.eq[0], "Mid" => t.eq[1], "High" => t.eq[2],
                "Tuning" => t.tune, "Cutoff Hz" => t.cutoff, "Delay" => t.echo,
                "Room" => t.room, "Pan" => t.pan, "Drive" => t.drive,
                "Gate" => t.gate, "Width" => t.width, "Clipper" => t.limit,
                "Compressor" => t.comp, "De-esser" => t.deess, "Pulse" => t.native.pulse,
                "Volume" => t.level, "Pitch" => t.pitch, _ => 0.,
            }).collect(),
            bells,
            opener: Opener::new(sr),
            count,
            sr,
            lp: [0.; 2],
            low: [0.; 2],
            high: [0.; 2],
            eq: t.eq.map(|db| 10f32.powf(db * 0.05)),
            coeff: [220., 4500.].map(|hz| 1. - (-TAU * hz / sr).exp()),
            tuner: (t.tune > 0. || auto("Tuning")).then(|| Tuner::new(sr)),
            env: 0.,
            i: 0,
            delay: vec![
                [0.; 2];
                if t.echo > 0. || auto("Delay") {
                    (sr * 45. / bpm) as usize
                } else {
                    0
                }
            ],
            room: vec![
                [0.; 2];
                if t.room > 0. || auto("Room") {
                    (sr * 0.061) as usize
                } else {
                    0
                }
            ],
            alpha: 1. - (-TAU * t.cutoff / sr).exp(),
            release: (-12. / sr).exp(),
        }
    }
    pub fn automate(&mut self, t: &mut Track, pos: f32) {
        for ((name, min, max, pts), &base) in t.native.lanes.iter().zip(&self.defaults) {
            if pts.is_empty() {
                continue;
            }
            let k = pts.partition_point(|p| p[0] <= pos);
            let a = pts[k.saturating_sub(1)];
            let b = pts[k.min(pts.len() - 1)];
            let u = if b[0] <= a[0] {
                a[1]
            } else {
                a[1] + (b[1] - a[1]) * (pos - a[0]) / (b[0] - a[0])
            };
            let v = if crate::project::outside_clip(pts, pos) {
                base
            } else {
                min + (max - min) * u.clamp(0., 1.)
            };
            match name.as_str() {
                "Low" | "Mid" | "High" => {
                    let i = if name == "Low" {
                        0
                    } else if name == "Mid" {
                        1
                    } else {
                        2
                    };
                    t.eq[i] = v;
                    self.eq[i] = 10f32.powf(v * 0.05);
                }
                "Tuning" => t.tune = v,
                "Cutoff Hz" => {
                    t.cutoff = v;
                    self.alpha = 1. - (-TAU * v / self.sr).exp();
                }
                "Delay" => t.echo = v,
                "Room" => t.room = v,
                "Pan" => t.pan = v,
                "Drive" => t.drive = v,
                "Gate" => t.gate = v,
                "Width" => t.width = v,
                "Clipper" => t.limit = v,
                "Compressor" => t.comp = v,
                "De-esser" => t.deess = v,
                "Pulse" => t.native.pulse = v,
                "Volume" => t.level = v,
                "Pitch" => t.pitch = v,
                _ => {}
            }
        }
    }
    pub fn apply(&mut self, t: &Track, mut y: Frame) -> Frame {
        if !t.bypass {
            for bell in &mut self.bells[..self.count] {
                y = bell.run(y);
            }
            if let Some(tuner) = &mut self.tuner {
                y = tuner.apply(y, t.tune)
            }
            if t.eq != [0.; 3] || t.deess > 0. {
                for k in 0..2 {
                    self.low[k] = snap(self.low[k] + self.coeff[0] * (y[k] - self.low[k]));
                    self.high[k] = snap(self.high[k] + self.coeff[1] * (y[k] - self.high[k]));
                    let hi = y[k] - self.high[k];
                    y[k] = self.low[k] * self.eq[0]
                        + (self.high[k] - self.low[k]) * self.eq[1]
                        + hi * self.eq[2] / (1. + hi.abs() * t.deess * 24.);
                }
            }
            let peak = y[0].abs().max(y[1].abs());
            self.env = snap(peak.max(self.env * self.release));
            let gain = if self.env < t.gate {
                0.
            } else if t.comp == 0. {
                // The same result as below, without a root for every sample.
                1.
            } else {
                (1. + t.comp * (self.env * 6. - 1.).max(0.)).recip().sqrt()
            };
            for k in 0..2 {
                self.lp[k] = snap(self.lp[k] + self.alpha * (y[k] - self.lp[k]));
                if t.cutoff < 19999. {
                    y[k] = self.lp[k]
                }
                y[k] *= gain;
                if t.drive > 0. {
                    y[k] = (y[k] * (1. + t.drive * 6.)).tanh()
                }
                if !self.delay.is_empty() {
                    let j = self.i % self.delay.len();
                    let d = self.delay[j][k];
                    self.delay[j][k] = snap(y[k] + d * 0.39);
                    y[k] += d * t.echo
                }
                if !self.room.is_empty() {
                    let l = self.room.len();
                    let j = self.i % l;
                    let d = self.room[j][k] * 0.55 + self.room[(j + l / 3 + k * 23) % l][k] * 0.45;
                    self.room[j][k] = snap(y[k] + d * 0.71);
                    y[k] += d * t.room
                }
            }
            if t.limit < 1. {
                y = y.map(|x| x.clamp(-t.limit, t.limit))
            }
            self.i = self.i.wrapping_add(1);
        }
        let m = (y[0] + y[1]) * 0.5;
        let mut s = (y[0] - y[1]) * 0.5;
        let more = if t.width > 1. { self.opener.run(m, s, t.width) } else { 0. };
        s = s * t.width + more;
        let g = if t.flip { -t.level } else { t.level };
        [
            (m + s) * g * (1. - t.pan).min(1.),
            (m - s) * g * (1. + t.pan).min(1.),
        ]
    }
}
// Monophonic chromatic correction. Estimate the fundamental by normalized
// autocorrelation and read two cross-faded delay taps at the corrected speed.
struct Tuner {
    sr: f32,
    ring: Vec<Frame>,
    recent: Vec<f32>,
    n: usize,
    phase: f32,
    ratio: f32,
    target: f32,
}
impl Tuner {
    fn new(sr: f32) -> Self {
        Self {
            sr,
            ring: vec![[0.; 2]; (sr * 0.08) as usize],
            recent: vec![0.; (sr * 0.022) as usize + (sr / 70.) as usize + 2],
            n: 0,
            phase: 0.5,
            ratio: 1.,
            target: 1.,
        }
    }
    fn sample(&self, back: usize) -> Frame {
        self.ring[(self.n + self.ring.len() - back) % self.ring.len()]
    }
    fn ratio(&mut self) -> f32 {
        // Unroll the ring once. Correlating it in place divides on every read.
        let mut i = self.n % self.ring.len();
        for v in &mut self.recent {
            *v = self.ring[i][0];
            i = if i == 0 { self.ring.len() } else { i } - 1;
        }
        let recent = &self.recent;
        let stride = (self.sr / 12000.).round().max(1.) as usize;
        let corr = |lag: usize| {
            let (mut ab, mut aa, mut bb) = (0., 0., 0.);
            for j in (0..(self.sr * 0.022) as usize).step_by(stride) {
                let a = recent[j];
                let b = recent[j + lag];
                aa += a * a;
                bb += b * b;
                ab += a * b
            }
            ab / (aa * bb + 1e-10).sqrt()
        };
        let mut last = -1.;
        let mut rising = false;
        for lag in ((self.sr / 1000.) as usize..(self.sr / 70.) as usize).step_by(stride) {
            let c = corr(lag);
            if rising && c < last && last > 0.72 {
                let center = lag - stride;
                let best = (center - stride..=lag)
                    .max_by(|a, b| corr(*a).total_cmp(&corr(*b)))
                    .unwrap();
                let pitch = 12. * (self.sr / (best as f32 * 440.)).log2();
                return 2f32.powf((pitch.round() - pitch) / 12.);
            }
            rising = c > last;
            last = c
        }
        1.
    }
    fn apply(&mut self, v: Frame, amount: f32) -> Frame {
        self.n += 1;
        let i = self.n % self.ring.len();
        self.ring[i] = v;
        if self.n % (self.sr * 0.02) as usize == 0 {
            self.target = 1. + amount * (self.ratio() - 1.)
        }
        self.ratio += 0.002 * (self.target - self.ratio);
        let size = self.sr * 0.035;
        self.phase = (self.phase + (1. - self.ratio) / size).rem_euclid(1.);
        let tap = |q: f32| {
            let x = q * size;
            let a = self.sample(x as usize);
            let b = self.sample(x as usize + 1);
            let w = 0.5 - 0.5 * (TAU * q).cos();
            [0, 1].map(|i| (a[i] + (b[i] - a[i]) * x.fract()) * w)
        };
        let a = tap(self.phase);
        let b = tap((self.phase + 0.5).fract());
        [a[0] + b[0], a[1] + b[1]]
    }
}

#[test]
fn width_opens_a_voice_in_mono() {
    use crate::project::{Sound, Track};
    // Noise with about the colour of a voice.
    let mut z = 0f32;
    let noises: Vec<f32> = (0..600000)
        .map(|i| {
            z = z * 0.8 + ((i as f32 * 12.9898).sin() * 43758.547).fract() * 0.1;
            z
        })
        .collect();
    let noise = |i: usize| noises[i];
    let run = |width: f32, of: f32| {
        let mut t = Track::new(Sound::Keys, 0);
        (t.width, t.level, t.pan) = (width, 1., 0.);
        let mut fx = Fx::new(&t, 48000., 120.);
        (0..96000)
            .map(|i| {
                let (m, s) = (noise(i), noise(i + 500000) * of);
                ([m + s, m - s], fx.apply(&t, [m + s, m - s]))
            })
            .skip(48000)
            .collect::<Vec<_>>()
    };
    let side = |v: &[([f32; 2], [f32; 2])]| {
        let e = |f: fn([f32; 2]) -> f32| v.iter().map(|x| f(x.1).powi(2)).sum::<f32>();
        (e(|y| y[0] - y[1]) / e(|y| y[0] + y[1])).sqrt()
    };
    let (none, half, full) = (side(&run(1., 0.)), side(&run(1.5, 0.)), side(&run(2., 0.)));
    assert!(none < 1e-6 && half > 0.3 && full > half * 1.7 && full < 0.9, "{none} {half} {full}");
    // Both sides together are still the recording, and both are equally loud.
    let wide = run(2., 0.);
    assert!(wide.iter().all(|(x, y)| (x[0] + x[1] - y[0] - y[1]).abs() < 1e-5));
    let loud = |k: usize| wide.iter().map(|x| x.1[k].powi(2)).sum::<f32>().sqrt();
    assert!((loud(0) / loud(1)).ln().abs() < 0.12, "{} {}", loud(0), loud(1));
    // What has sides is widened as before.
    for (x, y) in run(1.6, 0.6) {
        let (m, s) = ((x[0] + x[1]) / 2., (x[0] - x[1]) / 2. * 1.6);
        assert!((y[0] - m - s).abs() < 1e-4 && (y[1] - m + s).abs() < 1e-4);
    }
}
