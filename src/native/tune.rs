// Automatic tuning for one voice. The sound is cut at each cycle of the voice and the
// cycles are laid out again at the wanted pitch, so timbre and consonants survive.
use super::*;

pub const KEY: usize = 0;
pub const SCALE: usize = 1;
pub const RETUNE: usize = 2;
pub const AMOUNT: usize = 3;
pub const SHIFT: usize = 4;
pub const KEEP: usize = 5;
pub const FLEX: usize = 6;
pub const HUMAN: usize = 7;
pub const THROAT: usize = 8;
pub const VOICE: usize = 9;
pub const TRACK: usize = 10;
pub const STYLE: usize = 11;
pub const NOTES: usize = 12;
pub const VIB: usize = 24;
pub const VIB_RATE: usize = 25;
pub const VIB_DELAY: usize = 26;
// What a key of the keyboard does: follow the scale, stay out, or take part.
const SINGLE: Scale = Choice(&["Scale", "Off", "On"]);

pub static PARAMS: &[Param] = &[
    param("Key", 0., 11., 0., Choice(KEYS)),
    param("Scale", 0., 4., 0., Choice(SCALES)),
    param("Retune", 1., 400., 70., Ms),
    param("Amount", 0., 1., 1., Percent),
    param("Shift", -12., 12., 0., Semitones),
    param("Keep vibrato", 0., 1., 0.7, Percent),
    param("Flex", 0., 1., 0., Percent),
    param("Humanize", 0., 1., 0., Percent),
    param("Throat", -12., 12., 0., Semitones),
    param("Voice", 0., 3., 0., Choice(&["Any voice", "High", "Medium", "Low"])),
    param("Tracking", 0., 1., 0.5, Percent),
    param("Style", 0., 1., 0., Choice(&["Natural", "Classic"])),
    param("Note C", 0., 2., 0., SINGLE),
    param("Note C#", 0., 2., 0., SINGLE),
    param("Note D", 0., 2., 0., SINGLE),
    param("Note D#", 0., 2., 0., SINGLE),
    param("Note E", 0., 2., 0., SINGLE),
    param("Note F", 0., 2., 0., SINGLE),
    param("Note F#", 0., 2., 0., SINGLE),
    param("Note G", 0., 2., 0., SINGLE),
    param("Note G#", 0., 2., 0., SINGLE),
    param("Note A", 0., 2., 0., SINGLE),
    param("Note A#", 0., 2., 0., SINGLE),
    param("Note B", 0., 2., 0., SINGLE),
    param("Vibrato", 0., 1., 0., Semitones),
    param("Vibrato rate", 2., 9., 5.5, Hz),
    param("Vibrato delay", 0., 1500., 400., Ms),
];
// Lowest and highest pitch to look for.
const RANGES: [[f32; 2]; 4] = [[62., 1050.], [150., 1200.], [90., 750.], [55., 420.]];

// Whether the voice may land on a pitch class, 0 being C.
pub fn allowed(v: &[f32], class: i32) -> bool {
    let class = class.rem_euclid(12);
    match v[NOTES + class as usize] as usize {
        1 => false,
        2 => true,
        _ => {
            let n = 60. + class as f32;
            nearest(n, v[KEY] as i32, v[SCALE] as usize) == n
        }
    }
}
// Closest note to land on. With no notes at all the voice is left alone.
pub fn land(v: &[f32], note: f32) -> f32 {
    let base = note.round() as i32;
    (base - 7..=base + 7)
        .filter(|&n| allowed(v, n))
        .map(|n| n as f32)
        .min_by(|a, b| (a - note).abs().total_cmp(&(b - note).abs()))
        .unwrap_or(note)
}
fn smoothstep(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut lanes = [0f32; 8];
    let (x, y) = (a.chunks_exact(8), b.chunks_exact(8));
    let rest: f32 = x.remainder().iter().zip(y.remainder()).map(|(a, b)| a * b).sum();
    for (a, b) in x.zip(y) {
        for k in 0..8 {
            lanes[k] += a[k] * b[k];
        }
    }
    lanes.iter().sum::<f32>() + rest
}
// Top of the curve through three points, from -0.5 to 0.5 around the middle one.
fn summit(a: f32, b: f32, c: f32) -> f32 {
    let bend = a - 2. * b + c;
    if bend < -1e-9 {
        (0.5 * (a - c) / bend).clamp(-0.5, 0.5)
    } else {
        0.
    }
}

struct Listener {
    rate: f32,
    step: usize,
    acc: (f32, usize),
    ring: Vec<f32>,
    fill: usize,
    window: Vec<f32>,
    sums: Vec<f32>,
    likeness: Vec<f32>,
    // The last three readings. The middle one ignores single slips.
    heard: [f32; 3],
}
impl Listener {
    fn new(sr: f32) -> Self {
        let step = (sr / 12000.).round().max(1.) as usize;
        let rate = sr / step as f32;
        let len = (rate * 0.042) as usize;
        Self {
            rate,
            step,
            acc: (0., 0),
            ring: vec![0.; len],
            fill: 0,
            window: vec![0.; len],
            sums: vec![0.; len + 1],
            likeness: vec![0.; (rate / 50.) as usize + 4],
            heard: [0.; 3],
        }
    }
    fn push(&mut self, x: f32) {
        self.acc.0 += x;
        self.acc.1 += 1;
        if self.acc.1 == self.step {
            self.ring[self.fill] = self.acc.0 / self.step as f32;
            self.fill = (self.fill + 1) % self.ring.len();
            self.acc = (0., 0);
        }
    }
    // Pitch in Hz, or 0 without one.
    fn read(&mut self, range: [f32; 2], strict: f32) -> f32 {
        let before = self.heard[2];
        self.heard.rotate_left(1);
        self.heard[2] = self.detect(range, strict, before);
        let mut sorted = self.heard;
        sorted.sort_unstable_by(f32::total_cmp);
        sorted[1]
    }
    // How well the sound repeats after each delay, always around the middle of the window.
    fn detect(&mut self, range: [f32; 2], strict: f32, before: f32) -> f32 {
        let len = self.ring.len();
        let (old, new) = self.ring.split_at(self.fill);
        self.window[..new.len()].copy_from_slice(new);
        self.window[new.len()..].copy_from_slice(old);
        let w = &self.window;
        for i in 0..len {
            self.sums[i + 1] = self.sums[i] + w[i] * w[i];
        }
        let all = self.sums[len];
        if all / (len as f32) < 1e-6 {
            return 0.;
        }
        let hi = ((self.rate / range[0]) as usize).min(self.likeness.len() - 2);
        let lo = ((self.rate / range[1]) as usize).max(3);
        let n = &mut self.likeness;
        for lag in lo - 1..=hi + 1 {
            let energy = self.sums[len - lag] + all - self.sums[lag];
            n[lag] = 2. * dot(&w[..len - lag], &w[lag..]) / (energy + 1e-9);
        }
        // The first delays always match. Real cycles come after the first dip.
        let Some(start) = (lo - 1..hi).find(|&i| n[i] < 0.5) else {
            return 0.;
        };
        let peak = |i: usize| i > start && i <= hi && n[i] >= n[i - 1] && n[i] > n[i + 1];
        let best = (start + 1..=hi).filter(|&i| peak(i)).map(|i| n[i]).fold(0., f32::max);
        let need = 0.93 - 0.36 * strict - if before > 0. { 0.12 } else { 0. };
        if best < need {
            return 0.;
        }
        let mut lag = (start + 1..=hi)
            .find(|&i| peak(i) && n[i] >= best * 0.9)
            .unwrap_or(lo);
        if before > 0. {
            // Do not jump an octave while the old reading still fits.
            let old = self.rate / before;
            let jump = (lag as f32 / old).log2().abs();
            let near = (old * 0.94) as usize..=(old * 1.06) as usize + 1;
            if (jump - 1.).abs() < 0.08 {
                if let Some(i) = near.into_iter().find(|&i| peak(i) && n[i] > n[lag] * 0.94) {
                    lag = i;
                }
            }
        }
        let fine = |i: usize| i as f32 + summit(n[i - 1], n[i], n[i + 1]);
        let mut cycle = fine(lag);
        // Several cycles together measure the length of one more precisely.
        for k in 2..=8 {
            let at = (cycle * k as f32).round() as usize;
            if at + 2 > hi || at > len / 2 {
                break;
            }
            match (at - 1..=at + 1).find(|&i| peak(i) && n[i] > n[lag] * 0.85) {
                Some(i) => cycle = fine(i) / k as f32,
                None => break,
            }
        }
        self.rate / cycle
    }
}

#[derive(Clone, Copy, Default)]
struct Grain {
    // Where its middle plays and where it was sung.
    at: f64,
    from: f64,
    rate: f32,
    half: f32,
}
const GRAINS: usize = 12;
const MARKS: usize = 64;
pub struct Tune {
    sr: f32,
    delay: usize,
    n: usize,
    ring: Vec<Frame>,
    mono: Vec<f32>,
    ear: Listener,
    clock: usize,
    // The cycles found in the voice, newest last.
    marks: [f64; MARKS],
    count: usize,
    grains: [Grain; GRAINS],
    live: usize,
    next: f64,
    hz: f32,
    note: f32,
    // The note being sung without its vibrato, and where it goes.
    center: f32,
    goal: f32,
    pull: f32,
    shift: f32,
    held: f32,
    wave: f32,
    lean: [Frame; 3],
}
impl Tune {
    pub fn new(sr: f32) -> Self {
        let size = ((sr * 0.13) as usize).next_power_of_two();
        Self {
            sr,
            delay: Kind::Tune.latency(sr as u32),
            n: 0,
            ring: vec![[0.; 2]; size],
            mono: vec![0.; size],
            ear: Listener::new(sr),
            clock: 0,
            marks: [0.; MARKS],
            count: 0,
            grains: [Grain::default(); GRAINS],
            live: 0,
            next: 0.,
            hz: 0.,
            note: 0.,
            center: 0.,
            goal: 0.,
            pull: 0.,
            shift: 0.,
            held: 0.,
            wave: 0.,
            lean: [[0.; 2]; 3],
        }
    }
    // The sung note, the note that comes out and the target. 0 without a pitch.
    pub fn notes(&self) -> [f32; 3] {
        if self.hz > 0. {
            [self.note, self.note + self.shift, self.goal]
        } else {
            [0.; 3]
        }
    }
    fn listen(&mut self, v: &[f32], dt: f32) {
        let range = RANGES[(v[VOICE] as usize).min(3)];
        self.hz = self.ear.read(range, v[TRACK]);
        if self.hz <= 0. {
            self.center = 0.;
            self.held = 0.;
            self.count = 0;
            return;
        }
        let note = 69. + 12. * (self.hz / 440.).log2();
        self.note = note;
        let fresh = self.center == 0. || (note - self.center).abs() > 0.9;
        let follow = 1. - (-dt / (0.0005 + 0.22 * v[KEEP])).exp();
        self.center = if fresh {
            note
        } else {
            self.center + (note - self.center) * follow
        };
        // Stay on a note until the voice clearly leaves it.
        let next = land(v, self.center);
        let gone = land(v, self.goal) != self.goal;
        let old = self.goal;
        if fresh || gone || (self.center - next).abs() + 0.15 < (self.center - old).abs() {
            self.goal = next;
        }
        if self.goal != old {
            self.held = 0.;
        }
        self.held += dt;
        let far = self.goal - self.center;
        // Flex leaves deliberate slides alone and only catches what lands near a note.
        let grip = 1. - v[FLEX] * smoothstep((far.abs() - 0.12) / 0.3);
        self.pull = far * grip * v[AMOUNT];
    }
    fn like(&self, a: usize, b: usize, half: usize, stride: usize) -> f32 {
        let mask = self.mono.len() - 1;
        let (mut ab, mut aa, mut bb) = (0f32, 1e-9f32, 1e-9f32);
        for j in (0..=half * 2).step_by(stride) {
            let x = self.mono[(a + j).wrapping_sub(half) & mask];
            let y = self.mono[(b + j).wrapping_sub(half) & mask];
            ab += x * y;
            aa += x * x;
            bb += y * y;
        }
        ab / (aa * bb).sqrt()
    }
    // Follow the voice cycle by cycle. Matching shapes keeps every cut at the same place.
    fn mark(&mut self, cycle: f32) {
        let half = (cycle * 0.5) as usize;
        let reach = ((cycle * 0.13) as usize).max(3);
        if self.n < (cycle * 4.) as usize + 64 {
            return;
        }
        if self.count == 0 {
            // Start on the strongest part of a cycle.
            let mask = self.mono.len() - 1;
            let blur = (cycle / 8.) as usize + 1;
            let from = self.n - (cycle * 2.) as usize;
            let loud = |i: usize| -> f32 {
                (i - blur..=i + blur)
                    .step_by((blur / 6).max(1))
                    .map(|k| self.mono[k & mask].powi(2))
                    .sum()
            };
            let top = (from..from + cycle as usize)
                .step_by((cycle as usize / 60).max(1))
                .map(|i| (i, loud(i)))
                .fold((from, 0.), |m, x| if x.1 > m.1 { x } else { m });
            self.marks[0] = top.0 as f64;
            self.count = 1;
        }
        for _ in 0..4 {
            let last = self.marks[(self.count - 1) % MARKS];
            let guess = last + cycle as f64;
            if guess as usize + reach + half + 2 > self.n {
                return;
            }
            let (a, b) = (last.round() as usize, guess.round() as usize);
            let stride = (half / 40).max(1);
            let coarse = (reach / 12).max(1);
            let mut top = (b, f32::MIN);
            for i in (b - reach..=b + reach).step_by(coarse) {
                // Between equal matches the expected place wins.
                let off = (i as f32 - b as f32) / reach as f32;
                let s = self.like(a, i, half, stride) - 0.03 * off * off;
                if s > top.1 {
                    top = (i, s);
                }
            }
            let mut near = [0f32; 3];
            if coarse > 1 {
                let mut fine = (top.0, f32::MIN);
                for i in top.0 - coarse + 1..top.0 + coarse {
                    let s = self.like(a, i, half, stride);
                    if s > fine.1 {
                        fine = (i, s);
                    }
                }
                top = fine;
            }
            for (k, s) in near.iter_mut().enumerate() {
                *s = self.like(a, top.0 + k - 1, half, 1);
            }
            // The rounding of the last mark carries over, so errors never add up.
            let place = top.0 as f64 + summit(near[0], near[1], near[2]) as f64 + last - a as f64;
            self.marks[self.count % MARKS] = place;
            self.count += 1;
        }
    }
    fn spawn(&mut self, v: &[f32]) {
        let c = self.next;
        let throat = 2f32.powf(v[THROAT] / 12.);
        let mut g = Grain {
            at: c,
            from: c,
            rate: 1.,
            half: self.sr * 0.005,
        };
        let mut hop = g.half;
        if self.hz > 0. && self.count > 0 {
            let cycle = self.sr / self.hz;
            let ratio = 2f32.powf(self.shift / 12.);
            hop = cycle / ratio;
            let known = self.count.min(MARKS);
            let near = (0..known)
                .map(|k| self.marks[(self.count - 1 - k) % MARKS])
                .min_by(|a, b| (a - c).abs().total_cmp(&(b - c).abs()))
                .unwrap_or(c);
            if (near - c).abs() < cycle as f64 * 2. {
                g.from = near;
            }
            if v[STYLE] > 0.5 {
                // Like tape running faster or slower, with whole cycles added or dropped.
                g.rate = ratio * throat;
                g.half = hop;
            } else {
                g.rate = throat;
                g.half = (cycle / throat.max(1.)).max(hop * 0.8);
            }
            g.half = g.half.min(self.delay as f32 * 0.9);
        }
        if self.live == GRAINS {
            self.grains.rotate_left(1);
            self.live -= 1;
        }
        self.grains[self.live] = g;
        self.live += 1;
        self.next = c + hop.max(16.) as f64;
    }
    fn at(&self, place: f64) -> Frame {
        let mask = self.ring.len() - 1;
        let place = place.clamp(0., self.n as f64 - 2.);
        let i = place as usize;
        let u = (place - i as f64) as f32;
        let [l, a, b, r] = [i.wrapping_sub(1), i, i + 1, i + 2].map(|k| self.ring[k & mask]);
        if u == 0. {
            return a;
        }
        std::array::from_fn(|k| {
            let (l, a, b, r) = (l[k], a[k], b[k], r[k]);
            a + 0.5 * u * (b - l + u * (2. * l - 5. * a + 4. * b - r + u * (3. * (a - b) + r - l)))
        })
    }
    pub fn run(&mut self, x: Frame, v: &[f32]) -> Frame {
        let mask = self.ring.len() - 1;
        let mid = (x[0] + x[1]) * 0.5;
        self.n += 1;
        self.ring[self.n & mask] = x;
        self.mono[self.n & mask] = mid;
        self.ear.push(mid);
        self.clock += 1;
        if self.clock >= (self.sr * 0.005) as usize {
            let dt = self.clock as f32 / self.sr;
            self.clock = 0;
            self.listen(v, dt);
        }
        if self.hz > 0. {
            if self.n % 32 == 0 {
                self.mark(self.sr / self.hz);
            }
            // Long notes may breathe a little more than short ones.
            let long = smoothstep((self.held - 0.12) / 0.4) * v[HUMAN];
            let slow = v[RETUNE] * (1. + 3. * long) + 90. * long;
            let speed = if slow <= 1.01 {
                1.
            } else {
                1. - (-1000. / (slow * self.sr)).exp()
            };
            let made = self.shift - self.wave - v[SHIFT];
            let made = made + (self.pull - made) * speed;
            let since = (self.held - v[VIB_DELAY] / 1000.) / 0.35;
            self.wave = if v[VIB] > 0. && since > 0. {
                (TAU * v[VIB_RATE] * (self.n as f64 / self.sr as f64 % 1000.) as f32).sin()
                    * v[VIB]
                    * smoothstep(since)
            } else {
                0.
            };
            self.shift = made + self.wave + v[SHIFT];
        }
        let now = self.n as f64 - self.delay as f64;
        if now < 0. {
            return [0.; 2];
        }
        // A grain begins half its length before its middle.
        while self.next - self.reach(v) <= now {
            self.spawn(v);
        }
        let mut sum = [0f32; 2];
        let mut weight = 0f32;
        let mut k = 0;
        while k < self.live {
            let g = self.grains[k];
            let off = (now - g.at) as f32;
            if off >= g.half {
                self.grains.copy_within(k + 1..self.live, k);
                self.live -= 1;
                continue;
            }
            if off > -g.half {
                let w = 0.5 + 0.5 * (PI * off / g.half).cos();
                let s = self.at(g.from + off as f64 * g.rate as f64);
                sum[0] += s[0] * w;
                sum[1] += s[1] * w;
                weight += w;
            }
            k += 1;
        }
        // Joined cycles can lean to one side. Take only that offset out again.
        let dry = self.ring[(self.n - self.delay) & mask];
        let slow = 1. - (-TAU * 15. / self.sr).exp();
        std::array::from_fn(|k| {
            let y = sum[k] / weight.max(0.35);
            let mut offset = y - dry[k];
            for stage in &mut self.lean {
                stage[k] = snap(stage[k] + (offset - stage[k]) * slow);
                offset = stage[k];
            }
            y - offset
        })
    }
    // Longest half that the next grain can have.
    fn reach(&self, v: &[f32]) -> f64 {
        if self.hz <= 0. || self.count == 0 {
            return (self.sr * 0.005) as f64;
        }
        let cycle = self.sr / self.hz;
        let hop = cycle / 2f32.powf(self.shift / 12.);
        let half = if v[STYLE] > 0.5 { hop } else { cycle.max(hop * 0.8) };
        half.min(self.delay as f32 * 0.9) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU as TURN;
    const SR: f32 = 48000.;
    fn play(set: &[(usize, f32)], x: &[f32]) -> Vec<f32> {
        let mut v = Kind::Tune.values(&[]);
        for (i, value) in set {
            v[*i] = *value;
        }
        let mut t = Tune::new(SR);
        x.iter().map(|x| t.run([*x; 2], &v)[0]).collect()
    }
    // Pulses through three resonances, close to a sung "ah". `note` gives the pitch over time.
    fn sing(seconds: f32, note: impl Fn(f32) -> f32) -> Vec<f32> {
        let mut phase = 0f64;
        let mut res = [[0f64; 2]; 3];
        let mut out: Vec<f32> = (0..(seconds * SR) as usize)
            .map(|i| {
                let hz = 440. * 2f64.powf((note(i as f32 / SR) as f64 - 69.) / 12.);
                phase = (phase + hz / SR as f64) % 1.;
                let pulse = (0..(9000. / hz) as usize)
                    .map(|k| (TURN * phase * (k + 1) as f64).cos() / (k + 2) as f64)
                    .sum::<f64>();
                let mut y = 0.;
                for (r, (f, bw, g)) in res.iter_mut().zip([
                    (730., 90., 1.),
                    (1190., 110., 0.6),
                    (2500., 160., 0.35),
                ]) {
                    let p = (-std::f64::consts::PI * bw / SR as f64).exp();
                    let s = pulse * (1. - p) + 2. * p * (TURN * f / SR as f64).cos() * r[0]
                        - p * p * r[1];
                    *r = [s, r[0]];
                    y += s * g;
                }
                y as f32
            })
            .collect();
        let top = out.iter().fold(0f32, |m, v| m.max(v.abs()));
        out.iter_mut().for_each(|v| *v *= 0.5 / top);
        out
    }
    // Pitch over time in notes, measured by a listener of its own.
    fn curve(x: &[f32]) -> Vec<f32> {
        let mut ear = Listener::new(SR);
        let mut out = vec![];
        for (i, v) in x.iter().enumerate() {
            ear.push(*v);
            if i % 240 == 239 {
                let hz = ear.read(RANGES[0], 0.5);
                out.push(if hz > 0. { 69. + 12. * (hz / 440.).log2() } else { 0. });
            }
        }
        out
    }
    fn power(x: &[f32], hz: f64) -> f64 {
        let (mut re, mut im) = (0., 0.);
        for (i, v) in x.iter().enumerate() {
            let w = 0.5 - 0.5 * (TURN * i as f64 / x.len() as f64).cos();
            let a = TURN * hz * i as f64 / SR as f64;
            re += *v as f64 * w * a.cos();
            im += *v as f64 * w * a.sin();
        }
        (re * re + im * im) * 8. / (x.len() as f64).powi(2)
    }
    // How much of a steady sound is not part of its harmonics, in dB.
    fn dirt(x: &[f32], hz: f64) -> f64 {
        let all = x.iter().enumerate()
            .map(|(i, v)| {
                let w = 0.5 - 0.5 * (TURN * i as f64 / x.len() as f64).cos();
                (*v as f64 * w).powi(2)
            })
            .sum::<f64>() * 8. / 3. / x.len() as f64;
        let clean: f64 = (1..=(12000. / hz) as usize).map(|k| power(x, hz * k as f64)).sum();
        10. * ((all - clean).max(1e-12) / all).log10()
    }
    #[test]
    fn hears_every_range() {
        for note in [36.3f32, 43., 50.7, 57., 64.2, 71., 78.4, 83.] {
            let found = curve(&sing(0.5, |_| note));
            let worst = found[20..].iter().fold(0f32, |m, v| m.max((v - note).abs()));
            println!("note {note}: worst {:.2} cents", worst * 100.);
            assert!(worst < 0.05, "{note} {worst}");
        }
    }
    #[test]
    fn hard_tuning_is_flat() {
        // Vibrato and drift around A3. Every trace of it must go.
        let x = sing(2., |t| 57. + 0.2 * (TAU * 5.5 * t).sin() + 0.15 * (TAU * 0.7 * t).sin());
        for style in [0., 1.] {
            let y = play(&[(RETUNE, 1.), (KEEP, 0.), (STYLE, style)], &x);
            let got = curve(&y);
            let worst = got[60..].iter().fold(0f32, |m, v| m.max((v - 57.).abs()));
            println!("style {style}: worst {:.1} cents", worst * 100.);
            assert!(worst < 0.08, "{style} {worst}");
        }
    }
    #[test]
    fn clean_and_true_to_the_voice() {
        for (note, shift) in [(45.3f32, 0.), (57.4, 0.), (57., 4.), (57., -4.), (69.35, 0.), (74., 3.)] {
            let x = sing(1.5, |_| note);
            let y = play(&[(RETUNE, 1.), (KEEP, 0.), (SHIFT, shift)], &x);
            let hz = 440. * 2f64.powf(((note.round() + shift) as f64 - 69.) / 12.);
            let tail = &y[36000..68000];
            let (dirt, level) = (dirt(tail, hz), rms(tail) / rms(&x[36000..68000]));
            let own = 440. * 2f64.powf((note as f64 - 69.) / 12.);
            let base = super::tests::dirt(&x[36000..68000], own);
            let classic = play(&[(RETUNE, 1.), (KEEP, 0.), (SHIFT, shift), (STYLE, 1.)], &x);
            let classic = super::tests::dirt(&classic[36000..68000], hz);
            println!("{note} {shift:+}: dirt {dirt:.1} dB, classic {classic:.1}, input {base:.1}, level {level:.2}");
            assert!(dirt < -36. && (0.7..1.4).contains(&level), "{note} {shift} {dirt} {level}");
        }
    }
    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }
    #[test]
    fn timbre_stays_when_the_pitch_moves() {
        let x = sing(1.5, |_| 50.);
        // Loudest region of the spectrum, where the mouth resonates.
        let mouth = |x: &[f32], hz: f64| {
            let (mut a, mut b) = (0., 0.);
            for k in 1..(1800. / hz) as usize {
                let p = power(&x[36000..60000], hz * k as f64);
                a += p * hz * k as f64;
                b += p;
            }
            a / b
        };
        let hz = |n: f64| 440. * 2f64.powf((n - 69.) / 12.);
        let own = mouth(&x, hz(50.));
        let moved = |set: &[(usize, f32)]| {
            mouth(&play(&[&[(RETUNE, 1.), (KEEP, 0.), (SHIFT, 7.)], set].concat(), &x), hz(57.)) / own
        };
        let (natural, classic) = (moved(&[]), moved(&[(STYLE, 1.)]));
        println!("natural {natural:.2} classic {classic:.2}");
        assert!((natural - 1.).abs() < 0.12 && classic > 1.25);
        assert!(moved(&[(THROAT, 4.)]) > natural * 1.1);
    }
    #[test]
    fn breath_and_consonants_pass_untouched() {
        let mut seed = 1u32;
        let x: Vec<f32> = (0..24000)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                seed as i32 as f32 / 2147483648. * 0.2
            })
            .collect();
        let y = play(&[(RETUNE, 1.)], &x);
        let lag = Kind::Tune.latency(48000);
        let off = (6000..24000).map(|i| (y[i] - x[i - lag]).abs()).fold(0f32, f32::max);
        assert!(off < 1e-4, "{off}");
    }
    #[test]
    fn notes_flex_and_vibrato() {
        let mut v = Kind::Tune.values(&[]);
        v[SCALE] = 1.;
        assert_eq!(land(&v, 61.2), 62.);
        v[NOTES + 2] = 1.;
        assert_eq!(land(&v, 61.8), 60.);
        v[NOTES + 1] = 2.;
        assert_eq!(land(&v, 61.8), 61.);
        for k in 0..12 {
            v[NOTES + k] = 1.;
        }
        assert_eq!(land(&v, 61.8), 61.8);
        // Flex lets a far note be and still fixes a close one.
        let end = |note: f32, set: &[(usize, f32)]| {
            let c = curve(&play(&[&[(RETUNE, 1.), (KEEP, 0.)], set].concat(), &sing(0.8, |_| note)));
            c[c.len() - 20..].iter().sum::<f32>() / 20.
        };
        assert!((end(57.45, &[(FLEX, 1.)]) - 57.45).abs() < 0.05);
        assert!((end(57.1, &[(FLEX, 1.)]) - 57.).abs() < 0.03);
        assert!((end(57.3, &[(AMOUNT, 0.5)]) - 57.15).abs() < 0.04);
        let c = curve(&play(&[(RETUNE, 1.), (VIB, 0.5), (VIB_DELAY, 200.)], &sing(2., |_| 57.)));
        let sway = c[250..].iter().fold(0f32, |m, v| m.max((v - 57.).abs()));
        assert!((0.35..0.6).contains(&sway), "{sway}");
    }
    #[test]
    fn stable_and_quick() {
        // Fast slides over the whole range, gaps and loud clicks.
        let x: Vec<f32> = sing(4., |t| 55. + 24. * (TAU * 0.6 * t).sin())
            .iter().enumerate()
            .map(|(i, v)| if i / 9000 % 4 == 3 { 0. } else if i % 7000 == 0 { 1. } else { *v })
            .collect();
        for set in [&[(RETUNE, 1.), (SHIFT, 12.), (THROAT, 12.)][..], &[(SHIFT, -12.), (STYLE, 1.)], &[(VOICE, 3.), (THROAT, -12.)]] {
            let start = std::time::Instant::now();
            let y = play(set, &x);
            println!("{:.1}% of real time", start.elapsed().as_secs_f32() / 4. * 100.);
            assert!(y.iter().all(|v| v.is_finite() && v.abs() < 1.6));
        }
    }
}
