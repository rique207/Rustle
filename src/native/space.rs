// The Reverb and the Echo Delay. Both build their sound from one small ring buffer.
use super::*;

pub mod hall {
    pub const SIZE: usize = 0;
    pub const DECAY: usize = 1;
    pub const PRE: usize = 2;
    pub const DAMP: usize = 3;
    pub const LOW: usize = 4;
    pub const WIDTH: usize = 5;
    pub const MIX: usize = 6;
    pub const MODE: usize = 7;
    pub const DIFFUSE: usize = 8;
    pub const RATE: usize = 9;
    pub const DEPTH: usize = 10;
    pub const BASS: usize = 11;
    pub const CROSS: usize = 12;
    pub const HIGH: usize = 13;
    pub const EARLY: usize = 14;
    pub const SHIMMER: usize = 15;
    pub const DUCK: usize = 16;
    pub const FREEZE: usize = 17;
}
pub mod echo {
    pub const TIME: usize = 0;
    pub const FEEDBACK: usize = 1;
    pub const PONG: usize = 2;
    pub const LOW: usize = 3;
    pub const HIGH: usize = 4;
    pub const DEPTH: usize = 5;
    pub const MIX: usize = 6;
    pub const STYLE: usize = 7;
    pub const FREE: usize = 8;
    pub const MILLIS: usize = 9;
    pub const SPREAD: usize = 10;
    pub const DIFFUSE: usize = 11;
    pub const DRIVE: usize = 12;
    pub const RATE: usize = 13;
    pub const WIDTH: usize = 14;
    pub const DUCK: usize = 15;
    pub const HOLD: usize = 16;
}
pub const MODES: &[&str] = &["Room", "Chamber", "Plate", "Hall", "Cathedral", "Ambient", "Vintage"];
pub const STYLES: &[&str] = &["Clean", "Tape", "Analog", "Lo-fi", "Reverse"];
const SWITCH: Scale = Choice(&["Off", "On"]);

// The first seven of both lists are older than the rest and keep their places.
pub static REVERB: &[Param] = &[
    param("Size", 0.2, 1., 0.65, Percent),
    param("Decay", 0.2, 20., 2.2, Seconds),
    param("Pre-delay", 0., 200., 15., Ms),
    param("Damping", 800., 20000., 6500., Hz),
    param("Low cut", 20., 1000., 160., Hz),
    param("Width", 0., 1., 1., Percent),
    param("Mix", 0., 1., 0.28, Percent),
    param("Mode", 0., 6., 3., Choice(MODES)),
    param("Diffusion", 0., 1., 0.85, Percent),
    param("Mod rate", 0.05, 5., 0.5, Hz),
    param("Mod depth", 0., 1., 0.35, Percent),
    param("Bass decay", 0.3, 3., 1.15, Factor),
    param("Bass below", 80., 1500., 350., Hz),
    param("High cut", 1000., 20000., 14000., Hz),
    param("Early", 0., 1., 0.35, Percent),
    param("Shimmer", 0., 1., 0., Percent),
    param("Duck", 0., 1., 0., Percent),
    param("Freeze", 0., 1., 0., SWITCH),
];
pub static DELAY: &[Param] = &[
    param("Time", 0., 10., 6., Choice(TIMES)),
    param("Feedback", 0., 0.95, 0.4, Percent),
    param("Mode", 0., 1., 1., Choice(&["Stereo", "Ping-pong"])),
    param("Low cut", 20., 2000., 180., Hz),
    param("High cut", 500., 20000., 6500., Hz),
    param("Mod depth", 0., 1., 0.1, Percent),
    param("Mix", 0., 1., 0.3, Percent),
    param("Style", 0., 4., 0., Choice(STYLES)),
    param("Clock", 0., 1., 0., Choice(&["Sync", "Free"])),
    param("Milliseconds", 1., 2000., 375., Ms),
    param("Spread", 0., 1., 0., Percent),
    param("Diffusion", 0., 1., 0., Percent),
    param("Drive", 0., 1., 0., Percent),
    param("Mod rate", 0.05, 8., 0.7, Hz),
    param("Width", 0., 1., 1., Percent),
    param("Duck", 0., 1., 0., Percent),
    param("Hold", 0., 1., 0., SWITCH),
];

struct Ring {
    buf: Vec<f32>,
    at: usize,
}
impl Ring {
    fn new(len: usize) -> Self {
        Self { buf: vec![0.; (len + 8).next_power_of_two()], at: 0 }
    }
    fn push(&mut self, v: f32) {
        self.at = (self.at + 1) & (self.buf.len() - 1);
        self.buf[self.at] = snap(v);
    }
    // Zero is the value that was just pushed.
    fn get(&self, back: usize) -> f32 {
        self.buf[self.at.wrapping_sub(back) & (self.buf.len() - 1)]
    }
    // Between two samples, on a smooth curve through four.
    fn read(&self, back: f32) -> f32 {
        let back = back.clamp(1., self.buf.len() as f32 - 4.);
        let i = back as usize;
        let u = back - i as f32;
        let (a, b, c, d) = (self.get(i - 1), self.get(i), self.get(i + 1), self.get(i + 2));
        let (m, n) = ((c - a) * 0.5, (d - b) * 0.5);
        let s = b - c;
        ((2. * s + m + n) * u - 3. * s - 2. * m - n) * u * u + m * u + b
    }
}
// The same curve for many places at once. The processor does several of them in one step
// when the samples are collected first.
struct Taps<const M: usize> {
    near: [[f32; M]; 4],
    part: [f32; M],
}
impl<const M: usize> Taps<M> {
    fn new() -> Self {
        Self { near: [[0.; M]; 4], part: [0.; M] }
    }
    #[inline(always)]
    fn take(&mut self, k: usize, ring: &Ring, back: f32) {
        let back = back.clamp(1., ring.buf.len() as f32 - 4.);
        let i = back as usize;
        self.part[k] = back - i as f32;
        let last = ring.buf.len() - 1;
        let first = ring.at.wrapping_sub(i + 2) & last;
        // Rarely the four samples lie across the end of the ring.
        if let Some(&[d, c, b, a]) = ring.buf.get(first..first + 4).and_then(|s| s.first_chunk()) {
            [self.near[0][k], self.near[1][k], self.near[2][k], self.near[3][k]] = [a, b, c, d];
        } else {
            for (n, to) in self.near.iter_mut().enumerate() {
                to[k] = ring.get(i - 1 + n);
            }
        }
    }
    #[inline(always)]
    fn read(&self) -> [f32; M] {
        let mut out = [0.; M];
        for k in 0..M {
            let [a, b, c, d] = [self.near[0][k], self.near[1][k], self.near[2][k], self.near[3][k]];
            let u = self.part[k];
            let (m, n) = ((c - a) * 0.5, (d - b) * 0.5);
            let s = b - c;
            out[k] = ((2. * s + m + n) * u - 3. * s - 2. * m - n) * u * u + m * u + b;
        }
        out
    }
}
// Smears a sound in time without changing its tone.
struct Smear(Ring);
impl Smear {
    fn run(&mut self, x: f32, len: usize, g: f32) -> f32 {
        let old = self.0.get(len.max(1) - 1);
        let v = x + old * g;
        self.0.push(v);
        old - v * g
    }
}
// Never lets a loop run away, and leaves normal levels alone.
fn guard(v: f32) -> f32 {
    if v.abs() <= 2. {
        v
    } else {
        (2. + (v.abs() - 2.).tanh()).copysign(v)
    }
}
// Follows the dry sound so that the effect can step back while it plays.
#[derive(Default)]
struct Shy(f32);
impl Shy {
    fn run(&mut self, x: Frame, amount: f32, sr: f32) -> f32 {
        let level = x[0].abs().max(x[1].abs());
        let ms = if level > self.0 { 4. } else { 260. };
        self.0 = snap(self.0 + (level - self.0) * (1000. / (ms * sr)).min(1.));
        1. / (1. + amount * amount * self.0 * 30.)
    }
}
fn spread(f: Frame, width: f32) -> Frame {
    let mid = (f[0] + f[1]) * 0.5;
    let side = (f[0] - f[1]) * 0.5 * width;
    [mid + side, mid - side]
}

const LINES: usize = 16;
// What makes a room: shortest and longest path in seconds, how far the input is smeared,
// when the first reflections arrive and how loud, movement, and the brightest tail.
struct Place {
    paths: [f32; 2],
    smear: f32,
    first: f32,
    early: f32,
    sway: f32,
    bright: f32,
}
const PLACES: [Place; 7] = [
    Place { paths: [0.0085, 0.036], smear: 0.55, first: 0.024, early: 1.1, sway: 0.5, bright: 20000. },
    Place { paths: [0.015, 0.053], smear: 0.8, first: 0.034, early: 0.9, sway: 0.6, bright: 16000. },
    Place { paths: [0.011, 0.047], smear: 1., first: 0.006, early: 0.25, sway: 0.8, bright: 20000. },
    Place { paths: [0.034, 0.104], smear: 1.2, first: 0.062, early: 0.75, sway: 1., bright: 15000. },
    Place { paths: [0.055, 0.168], smear: 1.8, first: 0.098, early: 0.5, sway: 1.2, bright: 11000. },
    Place { paths: [0.046, 0.158], smear: 4.6, first: 0.12, early: 0., sway: 1.9, bright: 13000. },
    Place { paths: [0.028, 0.088], smear: 0.9, first: 0.045, early: 0.6, sway: 2.6, bright: 6800. },
];
const SMEARS: [[f32; 4]; 2] = [[0.0047, 0.0036, 0.0127, 0.0093], [0.0051, 0.0033, 0.0119, 0.0101]];
// First reflections: time as a part of the last one, and level, for each side.
const FIRST: [[(f32, f32); 7]; 2] = [
    [(0.11, 0.8), (0.23, -0.62), (0.37, 0.55), (0.52, 0.45), (0.66, -0.4), (0.83, 0.3), (1., 0.22)],
    [(0.14, -0.76), (0.27, 0.66), (0.34, 0.5), (0.57, -0.47), (0.71, 0.36), (0.79, 0.33), (0.96, -0.24)],
];

pub struct Hall {
    pre: [Ring; 2],
    smears: [[Smear; 4]; 2],
    lines: [Ring; LINES],
    bass: [f32; LINES],
    body: [f32; LINES],
    // Length of each path and the way it moves.
    len: [f32; LINES],
    // For lows, middle and highs.
    gain: [[f32; LINES]; 3],
    sway: [f32; LINES],
    step: [f32; LINES],
    phase: f64,
    tick: u32,
    size: f32,
    late: f32,
    low: Frame,
    high: [Frame; 2],
    mode: usize,
    // Fades out and in around a change of the room.
    door: f32,
    feed: f32,
    poles: [f32; 5],
    // An octave up, from two crossfaded readers that run at double speed.
    lift: Ring,
    lifted: f32,
    dull: [f32; 2],
    turn: f32,
    shy: Shy,
    // Loudness of the dry and the wet sound for the editor.
    pub seen: [f32; 2],
}
impl Hall {
    pub fn new(sr: f32) -> Self {
        let long = |s: f32| (sr * s) as usize;
        Self {
            pre: std::array::from_fn(|_| Ring::new(long(0.33))),
            smears: SMEARS.map(|side| side.map(|t| Smear(Ring::new(long(t * 4.7))))),
            lines: std::array::from_fn(|_| Ring::new(long(0.18))),
            bass: [0.; LINES],
            body: [0.; LINES],
            len: [0.; LINES],
            gain: [[0.; LINES]; 3],
            sway: [0.; LINES],
            step: [0.; LINES],
            phase: 0.,
            tick: 0,
            size: 0.,
            late: -1.,
            low: [0.; 2],
            high: [[0.; 2]; 2],
            mode: usize::MAX,
            door: 1.,
            feed: 0.,
            poles: [0.; 5],
            lift: Ring::new(long(0.13)),
            lifted: 0.,
            dull: [0.; 2],
            turn: 0.,
            shy: Shy::default(),
            seen: [0.; 2],
        }
    }
    pub fn set(&mut self, v: &[f32], sr: f32) {
        if self.mode == usize::MAX {
            self.mode = v[hall::MODE] as usize;
            self.size = v[hall::SIZE];
            self.late = v[hall::PRE] * 0.001 * sr;
        }
        let place = &PLACES[self.mode];
        let [a, b] = place.paths;
        let decay = v[hall::DECAY];
        let frozen = v[hall::FREEZE] > 0.5;
        let mut energy = 0.;
        for i in 0..LINES {
            // Uneven steps, so that no two paths ring together.
            let off = ((i * 7 + 3) % 16) as f32 / 16. - 0.47;
            let t = a * (b / a).powf((i as f32 + off * 0.7) / 15.6);
            self.len[i] = t * sr;
            let lose = |seconds: f32| 10f32.powf(-3. * t * v[hall::SIZE] / seconds);
            let gain = if frozen {
                [0.99999; 3]
            } else {
                [lose(decay * v[hall::BASS]), lose(decay), lose(decay * 0.24)]
            };
            for (to, g) in self.gain.iter_mut().zip(gain) {
                to[i] = g;
            }
            energy += lose(decay).powi(2) / LINES as f32;
        }
        // A longer tail is a little louder, not many times louder.
        self.feed = 0.54 * (1. - energy).max(1e-4).powf(0.36);
        self.poles = [
            pole(v[hall::CROSS], sr),
            pole(v[hall::DAMP].min(place.bright), sr),
            pole(v[hall::LOW], sr),
            pole(v[hall::HIGH].min(sr * 0.45), sr),
            pole(5200., sr),
        ];
    }
    // Returns only the wet signal.
    pub fn run(&mut self, x: Frame, v: &[f32], sr: f32) -> Frame {
        let want = v[hall::MODE] as usize;
        if want != self.mode {
            self.door -= 150. / sr;
            if self.door <= 0. {
                self.door = 0.;
                self.mode = want;
                for line in &mut self.lines {
                    line.buf.fill(0.);
                }
                for s in self.smears.iter_mut().flatten() {
                    s.0.buf.fill(0.);
                }
                (self.bass, self.body, self.lifted) = ([0.; LINES], [0.; LINES], 0.);
                self.set(v, sr);
            }
        } else if self.door < 1. {
            self.door = (self.door + 100. / sr).min(1.);
        }
        let place = &PLACES[self.mode];
        let frozen = v[hall::FREEZE] > 0.5;
        self.size += (v[hall::SIZE] - self.size) * (12. / sr);
        self.late += (v[hall::PRE] * 0.001 * sr - self.late) * (30. / sr);
        let mut y = [0f32; 2];
        for k in 0..2 {
            self.low[k] = snap(self.low[k] + self.poles[2] * (x[k] - self.low[k]));
            self.pre[k].push(x[k] - self.low[k]);
            y[k] = self.pre[k].read(self.late + 1.);
        }
        let mut early = [0f32; 2];
        let loud = v[hall::EARLY] * place.early;
        if loud > 0. {
            let far = place.first * self.size * sr;
            for k in 0..2 {
                let mut taps = Taps::<7>::new();
                for (n, (at, _)) in FIRST[k].iter().enumerate() {
                    let side = if n % 3 == 1 { 1 - k } else { k };
                    taps.take(n, &self.pre[side], self.late + 1. + at * far);
                }
                for (s, (_, g)) in taps.read().iter().zip(&FIRST[k]) {
                    early[k] += s * g;
                }
                early[k] *= loud * 0.75;
            }
        }
        // The octave above comes back in with the input and rises again on every round.
        let shine = v[hall::SHIMMER];
        let g = 0.78 * v[hall::DIFFUSE];
        for k in 0..2 {
            let mut s = if frozen { 0. } else { y[k] * self.feed + self.lifted * shine * 0.42 };
            for (n, d) in self.smears[k].iter_mut().enumerate() {
                let len = (SMEARS[k][n] * place.smear * sr) as usize;
                s = d.run(s, len, if n < 2 { g } else { g * 0.88 });
            }
            y[k] = s;
        }
        // The paths drift slowly and each in its own way.
        if self.tick == 0 {
            self.tick = 32;
            self.phase += 32. * v[hall::RATE] as f64 / sr as f64;
            let deep = v[hall::DEPTH] * place.sway * sr * 0.0007;
            for i in 0..LINES {
                let n = i as f64;
                let a = (self.phase * (0.71 + 0.043 * n) + n * 0.381).fract() as f32;
                let b = (self.phase * (1.37 - 0.031 * n) + n * 0.617).fract() as f32;
                let to = ((TAU * a).sin() + 0.5 * (TAU * b).sin()) * deep;
                self.step[i] = (to - self.sway[i]) / 32.;
            }
        }
        self.tick -= 1;
        let mut out = [0f32; LINES];
        let mut taps = Taps::<LINES>::new();
        for i in 0..LINES {
            self.sway[i] += self.step[i];
            taps.take(i, &self.lines[i], self.len[i] * self.size + self.sway[i] + 1.);
        }
        let heard = taps.read();
        let [low, high, ..] = self.poles;
        for i in 0..LINES {
            let s = heard[i];
            self.bass[i] = snap(self.bass[i] + low * (s - self.bass[i]));
            self.body[i] = snap(self.body[i] + high * (s - self.body[i]));
            out[i] = s * self.gain[2][i]
                + self.body[i] * (self.gain[1][i] - self.gain[2][i])
                + self.bass[i] * (self.gain[0][i] - self.gain[1][i]);
        }
        // Each side hears every path, with signs that leave the two sides unrelated.
        let mut wet = [0f32; 2];
        for i in 0..LINES {
            wet[0] += if (i / 2) % 2 == 0 { out[i] } else { -out[i] };
            wet[1] += if (i / 4 + i) % 2 == 0 { out[i] } else { -out[i] };
        }
        // Every path feeds all the others, without loss.
        let mut m = out;
        let mut half = LINES / 2;
        while half > 0 {
            for pair in m.chunks_exact_mut(half * 2) {
                let (a, b) = pair.split_at_mut(half);
                for (p, q) in a.iter_mut().zip(b) {
                    (*p, *q) = (*p + *q, *p - *q);
                }
            }
            half /= 2;
        }
        for (i, v) in m.iter_mut().enumerate() {
            *v = *v * 0.25 + y[i % 2];
        }
        for (line, v) in self.lines.iter_mut().zip(m) {
            line.push(guard(v));
        }
        if shine > 0. || self.lifted != 0. {
            let c = self.poles[4];
            self.dull[0] = snap(self.dull[0] + c * ((wet[0] + wet[1]) * 0.35 - self.dull[0]));
            self.dull[1] = snap(self.dull[1] + c * (self.dull[0] - self.dull[1]));
            self.lift.push(self.dull[1]);
            let span = 0.085 * sr;
            self.turn = (self.turn + 1. / span).fract();
            let head = |u: f32| {
                let w = (std::f32::consts::PI * u).sin();
                self.lift.read((1. - u) * span + 2.) * w * w
            };
            self.lifted = snap(head(self.turn) + head((self.turn + 0.5).fract()));
        }
        let hush = self.shy.run(x, v[hall::DUCK], sr) * self.door;
        for k in 0..2 {
            let mut s = wet[k] * 0.42 + early[k];
            for h in &mut self.high {
                h[k] = snap(h[k] + self.poles[3] * (s - h[k]));
                s = h[k];
            }
            wet[k] = s * hush;
        }
        let wet = spread(wet, v[hall::WIDTH]);
        self.seen[0] = self.seen[0].max(x[0].abs()).max(x[1].abs());
        self.seen[1] = self.seen[1].max(wet[0].abs()).max(wet[1].abs());
        wet
    }
}

const BLUR: [[f32; 4]; 2] = [[0.0071, 0.0113, 0.0171, 0.0229], [0.0067, 0.0121, 0.0163, 0.0233]];
pub struct Repeats {
    rings: [Ring; 2],
    blur: [[Smear; 4]; 2],
    // Lengths that play now, the ones that fade in, and how far that is.
    now: Frame,
    next: Frame,
    want: Frame,
    fade: f32,
    low: Frame,
    high: [Frame; 2],
    poles: [f32; 2],
    phase: f32,
    flutter: f32,
    grain: f32,
    kept: Frame,
    clock: f32,
    shy: Shy,
    pub seen: [f32; 2],
}
impl Repeats {
    pub fn new(sr: f32, bpm: f32) -> Self {
        // Reverse reads twice as far back as a repeat is long.
        let len = (sr * (240. / bpm).max(2.) * 2.24) as usize + 64;
        Self {
            rings: std::array::from_fn(|_| Ring::new(len)),
            blur: BLUR.map(|side| side.map(|t| Smear(Ring::new((sr * t) as usize)))),
            now: [0.; 2],
            next: [0.; 2],
            want: [0.; 2],
            fade: 0.,
            low: [0.; 2],
            high: [[0.; 2]; 2],
            poles: [0.; 2],
            phase: 0.,
            flutter: 0.,
            grain: 0.,
            kept: [0.; 2],
            clock: 0.,
            shy: Shy::default(),
            seen: [0.; 2],
        }
    }
    pub fn set(&mut self, v: &[f32], step: f32, sr: f32) {
        let time = if v[echo::FREE] > 0.5 {
            v[echo::MILLIS] * 0.001 * sr
        } else {
            STEPS[(v[echo::TIME] as usize).min(10)] * step
        };
        self.want = [time, time * (1. + v[echo::SPREAD] * 0.12)];
        if self.now[0] == 0. {
            self.now = self.want;
        }
        let bright: f32 = match v[echo::STYLE] as usize {
            1 => 7500.,
            2 => 3600.,
            3 => 5500.,
            _ => 20000.,
        };
        self.poles = [pole(v[echo::LOW], sr), pole(v[echo::HIGH].min(bright), sr)];
    }
    // Returns only the wet signal.
    pub fn run(&mut self, x: Frame, v: &[f32], sr: f32) -> Frame {
        let style = v[echo::STYLE] as usize;
        let hold = v[echo::HOLD] > 0.5;
        let tape = style == 1 || style == 2;
        if tape {
            // The motor needs a moment, which bends the pitch.
            for k in 0..2 {
                self.now[k] += (self.want[k] - self.now[k]) * (14.4 / sr);
            }
            self.fade = 0.;
        } else if self.fade > 0. {
            self.fade += 30. / sr;
            if self.fade >= 1. {
                (self.now, self.fade) = (self.next, 0.);
            }
        } else if (0..2).any(|k| (self.want[k] - self.now[k]).abs() > 0.01) {
            (self.next, self.fade) = (self.want, 30. / sr);
        }
        self.phase = (self.phase + v[echo::RATE] / sr).fract();
        self.flutter = (self.flutter + 6.3 / sr).fract();
        let deep = v[echo::DEPTH] * sr * 0.0015;
        let shake = if style == 1 { deep.max(sr * 0.0001) * 0.09 * (TAU * self.flutter).sin() } else { 0. };
        let blur = v[echo::DIFFUSE];
        // The smear holds the sound back, so read earlier by as much to stay on the grid.
        let total: f32 = BLUR[0].iter().sum::<f32>() * sr;
        let shrink = (self.now[0] * 0.5 / total).min(1.);
        let early = if blur > 0.001 { total * shrink } else { 0. };
        let mut d = [0f32; 2];
        self.grain = (self.grain + 1. / self.now[0].max(1.)).fract();
        for k in 0..2 {
            let ring = &self.rings[k];
            d[k] = if style == 4 {
                // Two heads that run backwards and take turns.
                let head = |u: f32| {
                    let w = (std::f32::consts::PI * u).sin();
                    ring.read(2. * u * self.now[k] + 1.) * w * w
                };
                head(self.grain) + head((self.grain + 0.5).fract())
            } else {
                let turn = self.phase + if k == 1 { 0.25 } else { 0. };
                let sway = (1. + (TAU * turn).sin()) * deep + shake - 1. - early;
                let a = ring.read(self.now[k] + sway);
                if self.fade > 0. {
                    a + (ring.read(self.next[k] + sway) - a) * self.fade
                } else {
                    a
                }
            };
        }
        if style == 3 {
            // An old sampler: few steps in time and in level.
            self.clock += 11025. / sr;
            if self.clock >= 1. {
                self.clock -= 1.;
                self.kept = d.map(|s| (s * 220.).round() / 220.);
            }
            d = self.kept;
        }
        let mut back = d;
        for k in 0..2 {
            if !hold {
                self.low[k] = snap(self.low[k] + self.poles[0] * (d[k] - self.low[k]));
                let mut s = d[k] - self.low[k];
                self.high[0][k] = snap(self.high[0][k] + self.poles[1] * (s - self.high[0][k]));
                s = self.high[0][k];
                if style >= 2 && style != 4 {
                    self.high[1][k] = snap(self.high[1][k] + self.poles[1] * (s - self.high[1][k]));
                    s = self.high[1][k];
                }
                let push = v[echo::DRIVE] * 7. + if tape { 0.8 } else { 0. };
                if push > 0. {
                    s = (s * push).tanh() / push;
                }
                d[k] = s;
                back[k] = s;
            }
            if blur > 0.001 {
                for (n, a) in self.blur[k].iter_mut().enumerate() {
                    let len = (BLUR[k][n] * shrink * sr) as usize;
                    d[k] = a.run(d[k], len, 0.68 * blur.sqrt());
                }
                back[k] = d[k];
            }
        }
        let fb = v[echo::FEEDBACK];
        let pong = v[echo::PONG] > 0.5;
        let input = match (hold, pong) {
            (true, false) => back,
            (true, true) => [back[1], back[0]],
            (_, true) => {
                let mono = (x[0] + x[1]) * 0.5;
                [mono + back[1] * fb, if fb > 0. { back[0] } else { 0. }]
            }
            _ => [x[0] + back[0] * fb, x[1] + back[1] * fb],
        };
        for k in 0..2 {
            self.rings[k].push(guard(input[k]));
        }
        let hush = self.shy.run(x, v[echo::DUCK], sr);
        // Driven repeats are louder, up to the point where they are only dirtier.
        let lift = hush * (1. + v[echo::DRIVE] * 1.6);
        let wet = spread(d.map(|s| s * lift), v[echo::WIDTH]);
        self.seen[0] = self.seen[0].max(x[0].abs()).max(x[1].abs());
        self.seen[1] = self.seen[1].max(wet[0].abs()).max(wet[1].abs());
        wet
    }
}

#[cfg(test)]
mod checks {
    use super::*;

    fn noise(seed: &mut u32) -> f32 {
        *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        *seed as i32 as f32 / 2147483648.
    }
    fn hall(set: &[(usize, f32)]) -> (Vec<f32>, Hall) {
        let mut v: Vec<f32> = REVERB.iter().map(|p| p.default).collect();
        for (i, x) in set {
            v[*i] = *x;
        }
        let mut h = Hall::new(48000.);
        h.set(&v, 48000.);
        (v, h)
    }
    fn rms(x: &[Frame]) -> f32 {
        (x.iter().flatten().map(|v| v * v).sum::<f32>() / x.len() as f32 / 2.).sqrt()
    }
    // The answer to one click.
    fn click(set: &[(usize, f32)], seconds: f32) -> Vec<Frame> {
        let (v, mut h) = hall(set);
        (0..(seconds * 48000.) as usize)
            .map(|i| h.run(if i == 0 { [1.; 2] } else { [0.; 2] }, &v, 48000.))
            .collect()
    }
    #[test]
    fn rooms_decay_as_long_as_they_say() {
        for mode in 0..MODES.len() {
            for want in [1f32, 4.] {
                let out = click(
                    &[(hall::MODE, mode as f32), (hall::DECAY, want), (hall::DAMP, 20000.), (hall::BASS, 1.), (hall::EARLY, 0.), (hall::HIGH, 3000.)],
                    want * 1.2,
                );
                // Slope between a quarter and three quarters of the tail.
                let at = |u: f32| {
                    let i = (u * want * 48000.) as usize;
                    20. * rms(&out[i..i + 4800]).log10()
                };
                let time = want * 0.5 * 60. / (at(0.25) - at(0.75));
                println!("{} asked {want} got {time:.2}", MODES[mode]);
                assert!((0.75..1.25).contains(&(time / want)), "{} {want} {time}", MODES[mode]);
            }
        }
    }
    #[test]
    fn the_tail_is_dense_wide_and_even() {
        for mode in 0..MODES.len() {
            let out = click(&[(hall::MODE, mode as f32), (hall::DECAY, 3.), (hall::EARLY, 0.)], 1.5);
            let part = &out[14400..43200];
            // Gaussian noise has a kurtosis of 3. Separate echoes score far higher.
            let mut k = 0.;
            for w in part.chunks_exact(960) {
                let p = w.iter().map(|f| f[0] * f[0]).sum::<f32>() / 960.;
                k += w.iter().map(|f| f[0].powi(4)).sum::<f32>() / 960. / (p * p) / 30.;
            }
            let (l, r): (f32, f32) = part.iter().fold((0., 0.), |a, f| (a.0 + f[0] * f[0], a.1 + f[1] * f[1]));
            let c = part.iter().map(|f| f[0] * f[1]).sum::<f32>() / (l * r).sqrt();
            // The strongest single resonance against the average of its surroundings.
            println!("{} kurtosis {k:.2} sides {c:.2} balance {:.2} dB", MODES[mode], 10. * (l / r).log10());
            assert!(k < 4.6 && c.abs() < 0.25 && (10. * (l / r).log10()).abs() < 1.5);
        }
    }
    #[test]
    fn reverb_levels_and_limits() {
        let level = |set: &[(usize, f32)]| {
            let (v, mut h) = hall(set);
            let mut seed = 1;
            let out: Vec<_> = (0..240000)
                .map(|_| {
                    let x = noise(&mut seed) * 0.3;
                    h.run([x; 2], &v, 48000.)
                })
                .collect();
            20. * (rms(&out[144000..]) / (0.3 / 3f32.sqrt())).log10()
        };
        // The reverb that this one replaces, with its default settings.
        let v = [0.65, 2.2, 15., 6500., 160., 1., 0.28];
        let c = ReverbCoeff::new(&v, 48000.);
        let mut old = Reverb::new(48000.);
        let mut seed = 1;
        let out: Vec<_> = (0..240000)
            .map(|_| {
                let x = noise(&mut seed) * 0.3;
                old.run([x; 2], &v, &c, 48000.)
            })
            .collect();
        let was = 20. * (rms(&out[144000..]) / (0.3 / 3f32.sqrt())).log10();
        println!("before {was:.1} dB");
        for mode in 0..MODES.len() {
            let m = (hall::MODE, mode as f32);
            let all = [level(&[m, (hall::DECAY, 0.6)]), level(&[m]), level(&[m, (hall::DECAY, 12.)])];
            println!("{} {all:.1?}", MODES[mode]);
            assert!((all[1] - was).abs() < 4., "{} {all:?} {was}", MODES[mode]);
            assert!(all[2] - all[0] < 14.);
        }
        // Everything up, for a minute: loud, but never out of control.
        let (v, mut h) = hall(&[(hall::DECAY, 20.), (hall::SHIMMER, 1.), (hall::BASS, 3.), (hall::DAMP, 20000.)]);
        let mut seed = 5;
        let mut top = 0f32;
        for i in 0..48000 * 20 {
            let x = if i < 48000 * 10 { noise(&mut seed) } else { 0. };
            let y = h.run([x, -x], &v, 48000.);
            top = top.max(y[0].abs()).max(y[1].abs());
        }
        println!("everything up {top:.2}");
        assert!(top.is_finite() && top < 12.);
        // A frozen tail neither dies nor grows.
        let (mut v, mut h) = hall(&[(hall::MODE, 5.)]);
        let mut seed = 9;
        let mut out = vec![];
        for i in 0..48000 * 24 {
            if i == 48000 {
                v[hall::FREEZE] = 1.;
                h.set(&v, 48000.);
            }
            let x = noise(&mut seed) * 0.2;
            out.push(h.run([x; 2], &v, 48000.));
        }
        let part = |s: usize| 20. * rms(&out[s * 48000..(s + 1) * 48000]).log10();
        println!("frozen {:.1} dB, then {:.1} dB", part(3), part(23));
        assert!((part(3) - part(23)).abs() < 3.);
    }
    #[test]
    fn shimmer_is_an_octave_up() {
        let (v, mut h) = hall(&[(hall::SHIMMER, 0.8), (hall::DECAY, 5.), (hall::DEPTH, 0.)]);
        let mut out = vec![];
        for i in 0..96000 {
            let x = (TAU * 440. * i as f32 / 48000.).sin() * 0.3;
            out.push(h.run([x; 2], &v, 48000.)[0]);
        }
        let tone = |hz: f32| {
            let (mut a, mut b) = (0., 0.);
            for (i, x) in out[48000..].iter().enumerate() {
                let p = TAU * (hz * i as f32 / 48000.).fract();
                a += x * p.sin();
                b += x * p.cos();
            }
            a.hypot(b)
        };
        // The readers spread the note a little around the exact octave.
        let near = |hz: f32| (-40..=40).map(|k| tone(hz + k as f32).powi(2)).sum::<f32>().sqrt();
        let (up, aside) = (near(880.), near(660.));
        println!("octave {up:.1} beside it {aside:.1}");
        assert!(up > aside * 5.);
    }
    fn repeats(set: &[(usize, f32)]) -> (Vec<f32>, Repeats) {
        let mut v: Vec<f32> = DELAY.iter().map(|p| p.default).collect();
        for (i, x) in set {
            v[*i] = *x;
        }
        let mut e = Repeats::new(48000., 120.);
        e.set(&v, 6000., 48000.);
        (v, e)
    }
    #[test]
    fn repeats_stay_on_time_in_every_style() {
        for style in 0..4 {
            for blur in [0., 0.3, 1.] {
                let (v, mut e) = repeats(&[
                    (echo::STYLE, style as f32), (echo::PONG, 0.), (echo::DEPTH, 0.), (echo::DIFFUSE, blur), (echo::TIME, 7.), (echo::FEEDBACK, 0.7),
                ]);
                let out: Vec<_> = (0..96000)
                    .map(|i| e.run(if i < 48 { [0.5; 2] } else { [0.; 2] }, &v, 48000.)[0])
                    .collect();
                // Center of the energy of the first and the third repeat.
                for n in [1, 3] {
                    let (mut at, mut all) = (0f64, 0f64);
                    for i in n * 24000 - 11000..(n * 24000 + 11000).min(96000) {
                        let p = (out[i] as f64).powi(2);
                        at += p * i as f64;
                        all += p;
                    }
                    let ms = (at / all - n as f64 * 24000.) / 48.;
                    println!("{} blur {blur} repeat {n}: {ms:+.1} ms", STYLES[style]);
                    // Fully smeared repeats run into each other, which pulls the center.
                    assert!(all > 0. && ms.abs() < if blur > 0. { 40. } else { 3. });
                }
            }
        }
    }
    #[test]
    fn repeats_never_run_away_or_click() {
        for style in 0..STYLES.len() {
            let (v, mut e) = repeats(&[(echo::STYLE, style as f32), (echo::FEEDBACK, 0.95), (echo::DRIVE, 1.), (echo::DIFFUSE, 1.)]);
            let mut seed = 3;
            let top = (0..48000 * 15)
                .map(|_| {
                    let x = noise(&mut seed);
                    e.run([x; 2], &v, 48000.)[0].abs()
                })
                .fold(0f32, f32::max);
            println!("{} {top:.2}", STYLES[style]);
            assert!(top.is_finite() && top < 9.);
        }
        // Changing the time of a clean delay fades instead of jumping.
        let (mut v, mut e) = repeats(&[(echo::PONG, 0.), (echo::DEPTH, 0.), (echo::FEEDBACK, 0.), (echo::HIGH, 20000.)]);
        let mut last = 0.;
        let mut jump = 0f32;
        for i in 0..96000 {
            if i == 60000 {
                v[echo::TIME] = 4.;
                e.set(&v, 6000., 48000.);
            }
            let y = e.run([(TAU * 100. * i as f32 / 48000.).sin() * 0.5; 2], &v, 48000.)[0];
            if i > 50000 {
                jump = jump.max((y - last).abs());
            }
            last = y;
        }
        assert!(jump < 0.012, "{jump}");
        // Hold keeps the loop as it is.
        let (mut v, mut e) = repeats(&[(echo::DEPTH, 0.), (echo::FREE, 1.), (echo::MILLIS, 200.)]);
        let mut seed = 3;
        let mut out = vec![];
        for i in 0..48000 * 8 {
            if i == 48000 {
                v[echo::HOLD] = 1.;
                e.set(&v, 6000., 48000.);
            }
            let x = noise(&mut seed) * 0.3;
            out.push(e.run([x; 2], &v, 48000.));
        }
        let (a, b) = (rms(&out[96000..144000]), rms(&out[48000 * 7..]));
        assert!((a / b - 1.).abs() < 0.05, "{a} {b}");
    }
    #[test]
    fn both_are_light() {
        let (v, mut h) = hall(&[(hall::SHIMMER, 0.5)]);
        let (w, mut e) = repeats(&[(echo::DIFFUSE, 1.), (echo::STYLE, 1.)]);
        let mut seed = 1;
        let x: Vec<_> = (0..48000 * 4).map(|_| [noise(&mut seed) * 0.3; 2]).collect();
        let t = std::time::Instant::now();
        let a: f32 = x.iter().map(|f| h.run(*f, &v, 48000.)[0]).sum();
        let one = t.elapsed().as_secs_f32() / 4. * 100.;
        let t = std::time::Instant::now();
        let b: f32 = x.iter().map(|f| e.run(*f, &w, 48000.)[0]).sum();
        let two = t.elapsed().as_secs_f32() / 4. * 100.;
        println!("reverb {one:.1}% delay {two:.1}% of real time {}", (a + b).is_finite());
    }
}
