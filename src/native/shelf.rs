// The instruments that come with Vault. Nothing is recorded or bundled: every note is
// built from its physics when an instrument is opened for the first time, then played
// back like any other sample.
use super::vault::{Bank, Sample, Zone};
use crate::project::Frame;
use std::{f32::consts::TAU, sync::Arc};

pub struct Made {
    pub name: &'static str,
    pub group: &'static str,
    pub hint: &'static str,
    // Lowest and highest key worth playing.
    pub keys: (u8, u8),
    // Settings that suit it, by index in the parameters of Vault.
    pub set: &'static [(usize, f32)],
    build: Build,
}
#[derive(Clone, Copy)]
enum Build {
    String(&'static Stringed, &'static [f32]),
    Mallet(&'static Bar),
    Tine,
    Section(&'static Section),
    Wind(&'static Wind),
    Kit(u8),
}
const fn made(
    name: &'static str,
    group: &'static str,
    hint: &'static str,
    keys: (u8, u8),
    build: Build,
    set: &'static [(usize, f32)],
) -> Made {
    Made { name, group, hint, keys, set, build }
}
use Build::*;
pub static SHELF: &[Made] = &[
    made("Concert Grand", "Piano", "Bright, wide and long", (24, 105), String(&GRAND, &[0.35, 0.65, 1.]),
        &[(3, 0.35), (22, 0.16), (23, 2.)]),
    made("Felt Piano", "Piano", "Soft hammers close to the ear", (28, 96), String(&FELT, &[0.45, 1.]),
        &[(3, 0.45), (22, 0.22), (4, 6500.)]),
    made("Tine Piano", "Piano", "Electric piano with bark", (28, 96), Tine,
        &[(3, 0.3), (9, 0.5), (20, 0.35), (27, 0.35), (22, 0.12)]),
    made("Nylon Guitar", "Guitar and harp", "Warm fingers on nylon", (40, 84), String(&NYLON, &[0.5, 1.]),
        &[(3, 0.25), (22, 0.16)]),
    made("Steel Guitar", "Guitar and harp", "Bright acoustic strings", (40, 88), String(&STEEL, &[0.5, 1.]),
        &[(3, 0.25), (22, 0.14)]),
    made("Harp", "Guitar and harp", "Long, clear plucks", (28, 100), String(&HARP, &[0.6, 1.]),
        &[(3, 1.6), (22, 0.3), (23, 2.)]),
    made("Upright Bass", "Bass", "Round wood with a soft thump", (24, 60), String(&UPRIGHT, &[0.6, 1.]),
        &[(3, 0.14), (12, 1.), (22, 0.05), (23, 0.)]),
    made("Finger Bass", "Bass", "Electric bass, tight and full", (23, 64), String(&FINGER, &[0.6, 1.]),
        &[(3, 0.1), (12, 1.), (22, 0.), (19, 0.12)]),
    made("String Ensemble", "Orchestra", "Ten players, wide and warm", (31, 96), Section(&STRINGS),
        &[(0, 0.16), (3, 0.6), (22, 0.32), (23, 2.), (9, 0.5)]),
    made("Solo Cello", "Orchestra", "One bow with slow vibrato", (36, 76), Wind(&CELLO),
        &[(0, 0.07), (3, 0.3), (12, 2.), (13, 0.07), (22, 0.3), (23, 2.)]),
    made("Brass Section", "Orchestra", "Opens up when played hard", (36, 84), Section(&BRASS),
        &[(0, 0.03), (3, 0.22), (9, 0.85), (22, 0.24), (23, 2.)]),
    made("Flute", "Orchestra", "Breathy and gentle", (60, 96), Wind(&FLUTE),
        &[(0, 0.05), (3, 0.2), (12, 2.), (13, 0.03), (22, 0.3), (23, 2.)]),
    made("Choir Aah", "Voices", "Open vowel, eight singers", (36, 84), Section(&AAH),
        &[(0, 0.2), (3, 0.8), (22, 0.45), (23, 3.)]),
    made("Choir Ooh", "Voices", "Closed vowel, soft and dark", (36, 84), Section(&OOH),
        &[(0, 0.28), (3, 0.9), (22, 0.45), (23, 3.)]),
    made("Marimba", "Mallets", "Warm wooden bars", (36, 96), Mallet(&MARIMBA), &[(3, 0.6), (22, 0.2)]),
    made("Vibraphone", "Mallets", "Metal bars with a slow motor", (48, 96), Mallet(&VIBES),
        &[(3, 0.9), (27, 0.5), (15, 4.6), (22, 0.25)]),
    made("Kalimba", "Mallets", "Thumb piano", (48, 96), Mallet(&KALIMBA), &[(3, 0.7), (22, 0.24)]),
    made("Glockenspiel", "Mallets", "Small shining bells", (60, 108), Mallet(&GLOCK),
        &[(3, 1.2), (22, 0.3), (23, 2.)]),
    made("Studio Kit", "Drums", "Natural drums in a room", (35, 59), Kit(0),
        &[(3, 0.4), (22, 0.09), (23, 0.), (9, 0.45), (18, 0.3)]),
    made("Tape Kit", "Drums", "Dusty, soft and warm", (35, 59), Kit(1),
        &[(3, 0.4), (22, 0.06), (23, 0.), (9, 0.3), (18, 0.35)]),
    made("Eight Kit", "Drums", "Deep analog machine drums", (35, 59), Kit(2),
        &[(3, 0.6), (22, 0.), (9, 0.1), (18, 0.05)]),
];
// What the pads of every kit play.
pub const PADS: [(u8, &str); 17] = [
    (35, "Soft kick"), (36, "Kick"), (37, "Rim"), (38, "Snare"), (39, "Clap"), (40, "Tight snare"),
    (41, "Low tom"), (42, "Closed hat"), (44, "Pedal hat"), (45, "Mid tom"), (46, "Open hat"),
    (48, "High tom"), (49, "Crash"), (51, "Ride"), (54, "Tambourine"), (56, "Cowbell"), (58, "Shaker"),
];

pub const SR: f32 = 44100.;
type Buf = Vec<Frame>;
fn hz_of(key: f32) -> f32 {
    440. * ((key - 69.) / 12.).exp2()
}
struct Dice(u32);
impl Dice {
    fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(2654435761) | 1)
    }
    // From -1 to 1.
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as i32 as f32 / 2147483648.
    }
    fn unit(&mut self) -> f32 {
        self.roll() * 0.5 + 0.5
    }
}
fn silence(seconds: f32) -> Buf {
    vec![[0.; 2]; (seconds * SR) as usize]
}
fn sides(pan: f32) -> Frame {
    let a = (pan.clamp(-1., 1.) + 1.) * TAU / 8.;
    [a.cos() * 1.4142, a.sin() * 1.4142]
}
// Adds one ringing partial. `fall` is the time it takes to lose 60 dB.
fn ring(out: &mut [Frame], hz: f32, amp: f32, fall: f32, phase: f32, pan: f32) {
    if !(16. ..SR * 0.46).contains(&hz) || amp.abs() < 1e-6 {
        return;
    }
    let w = (TAU * hz / SR) as f64;
    let r = 10f64.powf(-3. / (fall.max(0.002) as f64 * SR as f64));
    let (s, c) = w.sin_cos();
    let (s, c) = (s * r, c * r);
    let (mut y, mut x) = (phase as f64).sin_cos();
    let g = sides(pan).map(|g| g * amp);
    let n = ((fall * 1.7 * SR) as usize).min(out.len());
    for f in &mut out[..n] {
        (x, y) = (x * c - y * s, x * s + y * c);
        f[0] += y as f32 * g[0];
        f[1] += y as f32 * g[1];
    }
}
#[derive(Clone, Copy)]
enum Pass {
    Low,
    Band,
    High,
}
fn filter(out: &mut [Frame], pass: Pass, hz: f32, q: f32) {
    let g = (TAU * 0.5 * hz.min(SR * 0.45) / SR).tan();
    let k = 1. / q;
    let a = 1. / (1. + g * (g + k));
    let mut z = [[0f32; 2]; 2];
    for f in out {
        for c in 0..2 {
            let v3 = f[c] - z[c][1];
            let v1 = a * z[c][0] + a * g * v3;
            let v2 = z[c][1] + g * v1;
            z[c] = [2. * v1 - z[c][0], 2. * v2 - z[c][1]];
            f[c] = match pass {
                Pass::Low => v2,
                Pass::Band => v1 * k,
                Pass::High => f[c] - k * v1 - v2,
            };
        }
    }
}
fn shape(out: &mut [Frame], f: impl Fn(f32) -> f32) {
    for (i, x) in out.iter_mut().enumerate() {
        let g = f(i as f32 / SR);
        *x = [x[0] * g, x[1] * g];
    }
}
fn add(out: &mut [Frame], x: &[Frame], gain: f32) {
    for (a, b) in out.iter_mut().zip(x) {
        a[0] += b[0] * gain;
        a[1] += b[1] * gain;
    }
}
// Noise that falls by 60 dB in `fall` seconds. `wide` runs from mono to stereo.
fn hiss(seconds: f32, fall: f32, wide: f32, dice: &mut Dice) -> Buf {
    let mut out = silence(seconds);
    let r = 10f32.powf(-3. / (fall * SR));
    let mut g = 1.;
    for f in &mut out {
        let (m, s) = (dice.roll(), dice.roll() * wide);
        *f = [(m + s) * g, (m - s) * g];
        g *= r;
    }
    out
}
fn warm(out: &mut [Frame], drive: f32) {
    for f in out {
        *f = f.map(|x| (x * drive).tanh() / drive);
    }
}
// Ends without a click.
fn close(out: &mut [Frame], seconds: f32) {
    let n = ((seconds * SR) as usize).min(out.len());
    let from = out.len() - n;
    for (i, f) in out[from..].iter_mut().enumerate() {
        let g = 1. - (i + 1) as f32 / n as f32;
        *f = [f[0] * g, f[1] * g];
    }
}

// Strings that are hit or plucked.
struct Stringed {
    // Where the string is excited, as a part of its length.
    at: f32,
    // Brightness in Hz of a hard note.
    cut: f32,
    slope: f32,
    // Seconds that the middle C rings, and how many octaves up halve that.
    fall: f32,
    per: f32,
    // Frequency above which the sound dies quickly.
    damp: f32,
    stiff: f32,
    // Difference between the strings of one note, in cents.
    apart: f32,
    // Noise of the hammer or the finger, and its color.
    knock: f32,
    tone: f32,
    rise: f32,
    wide: f32,
    body: &'static [(f32, f32)],
    long: f32,
}
static GRAND: Stringed = Stringed {
    at: 0.122, cut: 3600., slope: 0.75, fall: 11., per: 1.45, damp: 2600., stiff: 1., apart: 0.55,
    knock: 0.10, tone: 900., rise: 0.0011, wide: 0.55,
    body: &[(68., 0.5), (110., 0.6), (185., 0.5), (290., 0.3), (430., 0.2)], long: 7.,
};
static FELT: Stringed = Stringed {
    at: 0.14, cut: 950., slope: 0.85, fall: 7.5, per: 1.5, damp: 1500., stiff: 0.9, apart: 0.9,
    knock: 0.22, tone: 420., rise: 0.004, wide: 0.45,
    body: &[(80., 0.8), (140., 0.8), (230., 0.6), (370., 0.4)], long: 5.5,
};
static NYLON: Stringed = Stringed {
    at: 0.19, cut: 2100., slope: 0.95, fall: 3.6, per: 1.7, damp: 1500., stiff: 0.12, apart: 0.,
    knock: 0.09, tone: 1500., rise: 0.0012, wide: 0.28,
    body: &[(98., 1.), (196., 0.9), (270., 0.5), (410., 0.35), (560., 0.2)], long: 4.,
};
static STEEL: Stringed = Stringed {
    at: 0.13, cut: 5200., slope: 0.8, fall: 5.5, per: 1.6, damp: 3400., stiff: 0.35, apart: 0.3,
    knock: 0.10, tone: 3200., rise: 0.0006, wide: 0.35,
    body: &[(104., 0.8), (205., 0.8), (330., 0.4), (480., 0.3)], long: 5.,
};
static HARP: Stringed = Stringed {
    at: 0.31, cut: 2300., slope: 1.05, fall: 5., per: 1.35, damp: 2300., stiff: 0.08, apart: 0.,
    knock: 0.05, tone: 1100., rise: 0.0015, wide: 0.4,
    body: &[(130., 0.4), (240., 0.5), (390., 0.4)], long: 5.,
};
static UPRIGHT: Stringed = Stringed {
    at: 0.24, cut: 700., slope: 0.8, fall: 2.3, per: 1.6, damp: 620., stiff: 0.2, apart: 0.,
    knock: 0.17, tone: 520., rise: 0.004, wide: 0.12,
    body: &[(62., 0.8), (104., 1.), (168., 0.7), (260., 0.4)], long: 3.5,
};
static FINGER: Stringed = Stringed {
    at: 0.21, cut: 1100., slope: 0.7, fall: 6.5, per: 1.5, damp: 900., stiff: 0.25, apart: 0.,
    knock: 0.07, tone: 800., rise: 0.002, wide: 0.04, body: &[], long: 4.5,
};
fn stringed(s: &Stringed, key: u8, vel: f32) -> Buf {
    let mut dice = Dice::new(key as u32 * 77 + 5);
    let f = hz_of(key as f32);
    let up = (key as f32 - 60.) / 12.;
    let fall = s.fall * (-up / s.per).exp2();
    let mut out = silence((fall * 1.25).clamp(0.9, s.long));
    // Harder notes are brighter, and high notes keep some of their harmonics.
    let cut = s.cut * (0.28 + 0.72 * vel.powf(1.4)) * (up * 0.35).exp2();
    let stiff = s.stiff * (8e-5 + 2.2e-4 * (up * 0.9).exp());
    for n in 1..=64 {
        let k = n as f32;
        let hz = f * k * (1. + stiff * k * k).sqrt();
        if hz > 15000. {
            break;
        }
        let amp = (TAU * 0.5 * k * s.at).sin().abs().max(0.03) * k.powf(-s.slope)
            * (-(hz - f).max(0.) / cut).exp();
        if amp < 2e-5 {
            break;
        }
        let last = fall / (1. + (hz / s.damp).powf(1.25));
        let pan = dice.roll() * s.wide * (0.35 + (k / 8.).min(0.65));
        let ph = dice.roll() * 0.5;
        if s.apart > 0. {
            // Three strings drift apart: first strong and short, then soft and long.
            for (cents, g, l) in [(-1., 0.42, 0.55), (0.15, 0.40, 0.62), (1.1, 0.18, 1.5)] {
                let cents = cents * s.apart * (0.8 + 0.4 * dice.unit());
                ring(&mut out, hz * (cents / 1200.).exp2(), amp * g, last * l, ph, pan + cents * 0.15);
            }
        } else {
            ring(&mut out, hz, amp * 0.8, last * 0.7, ph, pan);
            ring(&mut out, hz * 1.00025, amp * 0.2, last * 1.5, ph, -pan);
        }
    }
    for &(hz, g) in s.body {
        let q = 0.09 + 0.12 * dice.unit();
        ring(&mut out, hz, g * s.knock * 0.8 * vel, q, 0., dice.roll() * 0.3);
    }
    let mut noise = hiss(0.12, 0.07, 0.4, &mut dice);
    filter(&mut noise, Pass::Low, s.tone * (0.6 + 0.7 * vel) * (up * 0.3).exp2(), 0.7);
    add(&mut out, &noise, s.knock * 2.4 * vel);
    shape(&mut out, |t| 1. - (-t / s.rise).exp());
    close(&mut out, 0.25);
    out
}
// Bars and tongues: a few partials that are no harmonics.
struct Bar {
    partials: &'static [(f32, f32, f32)],
    fall: f32,
    per: f32,
    stick: f32,
    tone: f32,
}
static MARIMBA: Bar = Bar {
    partials: &[(1., 1., 1.), (3.93, 0.28, 0.28), (9.3, 0.10, 0.09), (0.5, 0.05, 0.6)],
    fall: 1.5, per: 1.2, stick: 0.22, tone: 900.,
};
static VIBES: Bar = Bar {
    partials: &[(1., 1., 1.), (4., 0.22, 0.42), (10.1, 0.07, 0.1), (2.01, 0.03, 0.7)],
    fall: 7., per: 2., stick: 0.08, tone: 2400.,
};
static KALIMBA: Bar = Bar {
    partials: &[(1., 1., 1.), (2., 0.12, 0.6), (5.42, 0.24, 0.13), (6.3, 0.14, 0.1), (13.2, 0.05, 0.05)],
    fall: 2.2, per: 1.7, stick: 0.2, tone: 1800.,
};
static GLOCK: Bar = Bar {
    partials: &[(1., 1., 1.), (2.76, 0.42, 0.55), (5.4, 0.22, 0.3), (8.93, 0.1, 0.16)],
    fall: 4.5, per: 2., stick: 0.1, tone: 6000.,
};
fn mallet(b: &Bar, key: u8, vel: f32) -> Buf {
    let mut dice = Dice::new(key as u32 * 31 + 9);
    let f = hz_of(key as f32);
    let fall = b.fall * (-(key as f32 - 72.) / 12. / b.per).exp2();
    let mut out = silence((fall * 1.2).clamp(0.5, 6.));
    for (i, &(r, a, l)) in b.partials.iter().enumerate() {
        let a = if i == 0 { a } else { a * (0.35 + 0.65 * vel) };
        let pan = if i == 0 { 0. } else { dice.roll() * 0.6 };
        ring(&mut out, f * r, a * 0.6, fall * l, 0., pan);
        ring(&mut out, f * r * 1.0006, a * 0.4, fall * l * 1.1, 0.3, -pan);
    }
    let mut noise = hiss(0.08, 0.035, 0.3, &mut dice);
    filter(&mut noise, Pass::Low, b.tone * (0.6 + 0.6 * vel), 0.8);
    add(&mut out, &noise, b.stick * 2. * vel);
    shape(&mut out, |t| 1. - (-t / 0.0012).exp());
    close(&mut out, 0.2);
    out
}
// A hammer on a tine in front of a pickup, which bends loud notes.
fn tine(key: u8, vel: f32) -> Buf {
    let f = hz_of(key as f32);
    let up = (key as f32 - 60.) / 12.;
    let fall = 7. * (-up / 1.9).exp2();
    let mut out = silence((fall * 1.1).clamp(1., 6.));
    ring(&mut out, f, 0.8, fall, 0., 0.);
    ring(&mut out, f * 1.0005, 0.2, fall * 1.4, 1., 0.);
    let bite = 0.25 + 0.75 * vel;
    let bend = (0.25 + 1.5 * vel * vel) * (-up * 0.4).exp2().min(1.6);
    for x in &mut out {
        let v = x[0] * bend + 0.32;
        let y = (v / (1. + v * v * 0.55) - 0.32 / (1. + 0.32 * 0.32 * 0.55)) / bend;
        *x = [y * 0.9, y * 0.9];
    }
    ring(&mut out, f * 6.27, 0.10 * bite, 0.42 * (-up / 2.).exp2(), 0., 0.25);
    ring(&mut out, f * 6.31, 0.05 * bite, 0.3, 0.5, -0.3);
    ring(&mut out, f * 17.55, 0.035 * bite * vel, 0.09, 0., 0.);
    let mut thud = hiss(0.06, 0.03, 0.2, &mut Dice::new(key as u32));
    filter(&mut thud, Pass::Low, 700., 0.8);
    add(&mut out, &thud, 0.18 * vel);
    filter(&mut out, Pass::High, 28., 0.7);
    shape(&mut out, |t| 1. - (-t / 0.0014).exp());
    close(&mut out, 0.3);
    out
}

// Many players or singers on one note, looped where they are steady.
struct Section {
    players: usize,
    // Spread of their tuning in cents, and depth of their vibrato.
    loose: f32,
    vibrato: f32,
    // A pulse is hollow and vocal, a saw is a bow.
    pulse: f32,
    cut: f32,
    air: f32,
    // Resonances: frequency, width and gain. Voices follow these alone.
    body: &'static [(f32, f32, f32)],
    vocal: bool,
    // Seconds until the tone is fully open.
    swell: f32,
}
static STRINGS: Section = Section {
    players: 10, loose: 11., vibrato: 9., pulse: 0., cut: 4600., air: 0.018,
    body: &[(290., 3., 0.5), (480., 3., 0.4), (1100., 2., 0.35), (2600., 1.6, 0.5)],
    vocal: false, swell: 0.,
};
static BRASS: Section = Section {
    players: 5, loose: 6., vibrato: 2.5, pulse: 0.25, cut: 3600., air: 0.01,
    body: &[(520., 1.5, 0.6), (1300., 1.4, 0.7), (2300., 2., 0.3)],
    vocal: false, swell: 0.07,
};
static AAH: Section = Section {
    players: 8, loose: 13., vibrato: 16., pulse: 0.35, cut: 5200., air: 0.05,
    body: &[(730., 7., 1.), (1150., 8., 0.6), (2750., 9., 0.24), (3500., 9., 0.14)],
    vocal: true, swell: 0.,
};
static OOH: Section = Section {
    players: 8, loose: 12., vibrato: 13., pulse: 0.35, cut: 2600., air: 0.035,
    body: &[(360., 5., 1.), (760., 7., 0.42), (2500., 9., 0.05)],
    vocal: true, swell: 0.,
};
fn section(s: &Section, key: u8) -> (Buf, [u32; 2]) {
    let mut dice = Dice::new(key as u32 * 13 + 3);
    let f = hz_of(key as f32);
    let (start, end, fade) = (1.5, 4.9, 1.3);
    let mut out = silence(end);
    for p in 0..s.players {
        let seat = (p as f32 + 0.5) / s.players as f32 * 2. - 1.;
        let g = sides(seat * 0.85);
        let tune = (dice.roll() * s.loose / 1200.).exp2();
        let rate = 4.7 + dice.roll() * 0.7;
        let deep = s.vibrato * (0.7 + 0.5 * dice.unit()) / 1200. * 0.6931;
        let (mut ph, mut lfo) = (dice.unit(), dice.unit());
        let (late, mut drift) = (0.05 * dice.unit(), 0.);
        let (d2, wander) = (1. / SR, dice.unit() * 6.);
        for (i, o) in out.iter_mut().enumerate() {
            let t = i as f32 * d2;
            lfo = (lfo + rate * d2).fract();
            if i % 64 == 0 {
                drift = (t * 0.9 + wander).sin() * 0.0009 + (t * 2.3 + wander * 2.).sin() * 0.0005;
            }
            let grown = (t / 0.5).min(1.);
            let d = f * tune * (1. + (TAU * lfo).sin() * deep * grown + drift) * d2;
            ph = (ph + d).fract();
            let saw = 2. * ph - 1. - super::blep(ph, d);
            let y = if s.pulse > 0. {
                let q = (ph + s.pulse).fract();
                saw - (2. * q - 1. - super::blep(q, d)) * 0.85
            } else {
                saw
            } * ((t - late) / 0.03).clamp(0., 1.);
            o[0] += y * g[0];
            o[1] += y * g[1];
        }
    }
    let mut noise = hiss(end, 900., 1., &mut dice);
    filter(&mut noise, Pass::Band, (f * 3.).clamp(700., 4200.), 0.6);
    add(&mut out, &noise, s.air * s.players as f32);
    if s.vocal {
        // Small voices have smaller mouths.
        let size = 1. + ((key as f32 - 55.) / 12.).clamp(-0.6, 1.4) * 0.09;
        let dry = out.clone();
        out.fill([0.; 2]);
        for &(hz, q, g) in s.body {
            let mut b = dry.clone();
            // The lowest resonance follows notes above it, as singers do.
            let hz = if hz < 1000. { (hz * size).max(f * 1.02) } else { hz * size };
            filter(&mut b, Pass::Band, hz, q * 0.75);
            add(&mut out, &b, g);
        }
        add(&mut out, &dry, 0.025);
    } else {
        let dry = out.clone();
        for &(hz, q, g) in s.body {
            let mut b = dry.clone();
            filter(&mut b, Pass::Band, hz, q);
            add(&mut out, &b, g);
        }
        filter(&mut out, Pass::High, f * 0.6, 0.7);
    }
    let cut = s.cut * ((key as f32 - 60.) / 12. * 0.3).exp2();
    if s.swell > 0. {
        // Brass starts dark and opens.
        let mut dark = out.clone();
        filter(&mut dark, Pass::Low, cut * 0.22, 0.8);
        for (i, (o, d)) in out.iter_mut().zip(&dark).enumerate() {
            let u = 1. - (-(i as f32) / SR / s.swell).exp();
            *o = [d[0] + (o[0] - d[0]) * u, d[1] + (o[1] - d[1]) * u];
        }
    }
    filter(&mut out, Pass::Low, cut, 0.7);
    filter(&mut out, Pass::Low, cut * 1.7, 0.6);
    let [a, b, x] = [start, end, fade].map(|t| (t * SR) as usize);
    for k in 0..x {
        let u = k as f32 / x as f32 * TAU / 4.;
        let (old, new) = (out[b - x + k], out[a - x + k]);
        out[b - x + k] = [0, 1].map(|c| old[c] * u.cos() + new[c] * u.sin());
    }
    let tail = out[a..a + 8].to_vec();
    out.extend(tail);
    (out, [a as u32, b as u32])
}
// One player. The loop holds whole periods, so it repeats without any seam.
struct Wind {
    harmonics: &'static [f32],
    vibrato: f32,
    swell: f32,
    rate: f32,
    breath: f32,
    tone: f32,
    body: &'static [(f32, f32, f32)],
}
static FLUTE: Wind = Wind {
    harmonics: &[1., 0.34, 0.16, 0.05, 0.025, 0.01],
    vibrato: 7., swell: 0.16, rate: 5., breath: 0.11, tone: 1.6, body: &[],
};
static CELLO: Wind = Wind {
    harmonics: &[
        0.8, 1., 0.75, 0.62, 0.42, 0.45, 0.3, 0.22, 0.24, 0.18, 0.14, 0.12, 0.1, 0.08, 0.07, 0.06,
        0.05, 0.045, 0.04, 0.034, 0.03, 0.026, 0.022, 0.02,
    ],
    vibrato: 15., swell: 0.07, rate: 5., breath: 0.02, tone: 4.,
    body: &[(105., 6., 0.6), (190., 5., 0.7), (420., 4., 0.5), (1050., 2., 0.35), (2300., 2., 0.4)],
};
fn wind(s: &Wind, key: u8) -> (Buf, [u32; 2], f32) {
    let mut dice = Dice::new(key as u32 * 5 + 1);
    let want = hz_of(key as f32);
    // Whole periods of the note and of its vibrato in four seconds.
    let f = (want * 4.).round() / 4.;
    let (a, l) = ((0.9 * SR) as usize, (4. * SR) as usize);
    let mut out = silence(4.9);
    let deep = s.vibrato / 1200. * 0.6931;
    let phases: Vec<f32> = s.harmonics.iter().map(|_| dice.roll() * 0.6).collect();
    let step = TAU as f64 / SR as f64;
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f64 / SR as f64;
        let on = ((t as f32 - 0.25) / 0.55).clamp(0., 1.);
        let w = (s.rate as f64 * t * TAU as f64) as f32;
        // The integral of the vibrato, so that the note returns to where it began.
        let ph = f as f64 * i as f64 * step
            - ((f * deep / s.rate) as f64) * (w.cos() as f64) * on as f64;
        let ph = (ph % (TAU as f64)) as f32;
        let loud = 1. + w.sin() * s.swell * on;
        let mut y = [0f32; 2];
        for (k, (h, p)) in s.harmonics.iter().zip(&phases).enumerate() {
            let k1 = k as f32 + 1.;
            if f * k1 > 15000. {
                break;
            }
            let v = (ph * k1 + p).sin() * h * if k > 0 { loud } else { 1. };
            let side = if k % 2 == 0 { 0.12 } else { -0.12 };
            y[0] += v * (1. - side);
            y[1] += v * (1. + side);
        }
        *o = y.map(|v| v * loud);
    }
    if !s.body.is_empty() {
        let dry = out.clone();
        for &(hz, q, g) in s.body {
            let mut b = dry.clone();
            filter(&mut b, Pass::Band, hz, q);
            add(&mut out, &b, g);
        }
    }
    let mut noise = hiss(4.9, 900., 0.5, &mut dice);
    filter(&mut noise, Pass::Band, f * s.tone, 1.4);
    // The breath fades into its own beginning, because noise has no period.
    let x = (0.5 * SR) as usize;
    let end = a + l;
    for k in 0..x {
        let u = k as f32 / x as f32 * TAU / 4.;
        let (old, new) = (noise[end - x + k], noise[a - x + k]);
        noise[end - x + k] = [0, 1].map(|c| old[c] * u.cos() + new[c] * u.sin());
    }
    add(&mut out, &noise, s.breath * 2.2);
    out.truncate(end);
    let tail = out[a..a + 8].to_vec();
    out.extend(tail);
    (out, [a as u32, end as u32], (want / f).log2() * 1200.)
}

// Metal: a cloud of partials that die at their own pace.
fn metal(seconds: f32, fall: f32, from: f32, to: f32, count: usize, dice: &mut Dice) -> Buf {
    let mut out = silence(seconds);
    for _ in 0..count {
        let hz = from * (to / from).powf(dice.unit());
        let amp = (0.4 + 0.6 * dice.unit()) * (hz / 6000.).powf(0.35).min(1.2);
        let last = fall * (0.5 + 0.9 * dice.unit()) * (3500. / hz).powf(0.45).clamp(0.5, 1.8);
        ring(&mut out, hz, amp, last, dice.unit() * TAU, dice.roll() * 0.8);
    }
    out
}
// A drum skin: a tone that drops to its pitch.
fn skin(hz: f32, drop: f32, speed: f32, fall: f32, seconds: f32) -> Buf {
    let mut out = silence(seconds);
    let (mut ph, r) = (0f64, 10f32.powf(-3. / (fall * SR)));
    let mut g = 1.;
    for (i, f) in out.iter_mut().enumerate() {
        let t = i as f32 / SR;
        ph += (hz * (1. + drop * (-t / speed).exp()) / SR) as f64;
        let y = ((ph.fract() as f32) * TAU).sin() * g;
        *f = [y, y];
        g *= r;
    }
    out
}
fn click(hz: f32, fall: f32, dice: &mut Dice) -> Buf {
    let mut c = hiss(0.05, fall, 0.1, dice);
    filter(&mut c, Pass::Band, hz, 0.8);
    c
}
fn drum(kit: u8, key: u8, turn: u8) -> Buf {
    let dice = &mut Dice::new(key as u32 * 101 + turn as u32 * 977 + kit as u32 * 7);
    let vary = 1. + dice.roll() * if kit == 2 { 0. } else { 0.012 };
    let old = kit == 2;
    let mut out = match key {
        35 | 36 if old => {
            let long = if key == 36 { 1.9 } else { 0.9 };
            let mut o = skin(48., 2.6, 0.022, long, long * 1.1);
            add(&mut o, &click(2600., 0.008, dice), 0.5);
            warm(&mut o, 1.5);
            o
        }
        35 | 36 => {
            let hard = key == 36;
            let mut o = skin(52. * vary, if hard { 3.4 } else { 2. }, 0.017, 0.42, 0.55);
            add(&mut o, &skin(104. * vary, 1.4, 0.012, 0.13, 0.3), 0.35);
            add(&mut o, &click(if hard { 3600. } else { 1500. }, 0.014, dice), if hard { 0.9 } else { 0.4 });
            let mut room = hiss(0.3, 0.16, 0.9, dice);
            filter(&mut room, Pass::Low, 380., 0.8);
            add(&mut o, &room, 0.35);
            warm(&mut o, 1.6);
            o
        }
        37 => {
            let mut o = silence(0.16);
            for (hz, g) in [(480., 0.5), (1720., 0.9), (2650., 0.5)] {
                ring(&mut o, hz * vary, g, 0.07, 0., dice.roll() * 0.2);
            }
            add(&mut o, &click(3800., 0.02, dice), 0.7);
            o
        }
        38 | 40 => {
            let tight = key == 40;
            let hz = if tight { 215. } else { 178. } * vary;
            let fall = if tight { 0.16 } else { 0.27 };
            let mut o = skin(hz, 0.55, 0.012, fall * 0.8, 0.6);
            add(&mut o, &skin(hz * 1.83, 0.3, 0.01, fall * 0.5, 0.4), 0.5);
            for r in [2.4, 3.1, 4.3] {
                ring(&mut o, hz * r, 0.08, fall * 0.8, dice.unit(), dice.roll() * 0.3);
            }
            let mut wires = hiss(0.6, fall * if old { 0.9 } else { 1.25 }, 0.45, dice);
            filter(&mut wires, Pass::High, if tight { 2400. } else { 1500. }, 0.7);
            filter(&mut wires, Pass::Low, 9500., 0.7);
            add(&mut o, &wires, if old { 0.75 } else { 0.95 });
            add(&mut o, &click(4200., 0.006, dice), 0.7);
            warm(&mut o, 1.4);
            o
        }
        39 => {
            let mut o = silence(0.5);
            for (at, g, fall) in [(0., 0.7, 0.012), (0.011, 0.8, 0.012), (0.023, 0.9, 0.014), (0.034, 1., 0.21)] {
                let c = hiss(0.45, fall, 0.5, dice);
                add(&mut o[(at * SR * vary) as usize..], &c, g);
            }
            filter(&mut o, Pass::Band, 1500. * vary, 0.75);
            filter(&mut o, Pass::High, 600., 0.7);
            o
        }
        41 | 45 | 48 => {
            let hz = match key { 41 => 82., 45 => 116., _ => 158. } * vary;
            let mut o = skin(hz, 0.7, 0.035, if old { 0.9 } else { 0.55 }, 0.9);
            add(&mut o, &skin(hz * 1.55, 0.4, 0.02, 0.22, 0.5), 0.3);
            add(&mut o, &click(2200., 0.012, dice), 0.35);
            warm(&mut o, 1.3);
            o
        }
        42 | 44 | 46 => {
            let (fall, long) = match key { 42 => (0.075, 0.2), 44 => (0.055, 0.15), _ => (0.75, 1.1) };
            if old {
                let mut o = silence(long);
                let mut ph = [0f32; 6];
                for (i, f) in o.iter_mut().enumerate() {
                    let g = 10f32.powf(-3. * i as f32 / SR / fall);
                    let mut y = 0.;
                    for (p, hz) in ph.iter_mut().zip([205.3, 304.4, 369.6, 522.7, 540., 800.]) {
                        *p = (*p + hz * 1.6 / SR).fract();
                        y += if *p < 0.5 { 1. } else { -1. };
                    }
                    *f = [y * g * 0.3; 2];
                }
                filter(&mut o, Pass::High, 7000., 0.9);
                filter(&mut o, Pass::High, 6000., 0.7);
                o
            } else {
                let mut o = metal(long, fall, 3200. * vary, 15500., 150, dice);
                let n = hiss(long, fall * 0.7, 0.6, dice);
                add(&mut o, &n, 2.6);
                filter(&mut o, Pass::High, 5200., 0.7);
                if key == 44 {
                    shape(&mut o, |t| 1. - (-t / 0.004).exp());
                }
                o
            }
        }
        49 | 51 => {
            let crash = key == 49;
            let mut o = if crash {
                metal(3.4, 2.1, 380. * vary, 15000., 420, dice)
            } else {
                metal(2.6, 1.5, 520. * vary, 13000., 170, dice)
            };
            if crash {
                let n = hiss(3.4, 1.1, 0.9, dice);
                add(&mut o, &n, 4.);
                shape(&mut o, |t| 1. - 0.5 * (-t / 0.03).exp());
            } else {
                for hz in [2950., 4310., 5870.] {
                    ring(&mut o, hz, 4., 0.5, 0., 0.);
                }
            }
            filter(&mut o, Pass::High, if crash { 900. } else { 1600. }, 0.7);
            o
        }
        54 => {
            let mut o = silence(0.35);
            for k in 0..5 {
                let m = metal(0.25, 0.09, 5200., 15000., 40, dice);
                add(&mut o[(k as f32 * 0.009 * SR) as usize..], &m, 1. - k as f32 * 0.14);
            }
            o
        }
        56 => {
            let mut o = silence(0.4);
            for (hz, g) in [(562., 0.8), (845., 1.), (1690., 0.3), (2530., 0.25)] {
                ring(&mut o, hz, g, 0.24, 0., 0.);
            }
            add(&mut o, &click(3000., 0.01, dice), 0.4);
            warm(&mut o, 2.);
            o
        }
        _ => {
            // Grains that swing forward and stop.
            let mut o = hiss(0.16, 9., 0.35, dice);
            filter(&mut o, Pass::Band, 6800. * vary, 0.9);
            shape(&mut o, |t| {
                let u = t / 0.055;
                if u < 1. { u * u } else { (-(u - 1.) * 2.6).exp() }
            });
            o
        }
    };
    if kit == 1 {
        // An old machine: less top, some push and a little dust.
        warm(&mut out, 2.2);
        filter(&mut out, Pass::Low, 5600., 0.6);
        filter(&mut out, Pass::Low, 8000., 0.7);
        for f in &mut out {
            *f = f.map(|x| (x * 220.).round() / 220.);
        }
        filter(&mut out, Pass::Low, 9500., 0.7);
    }
    close(&mut out, 0.02);
    out
}

fn loudest(x: &[Frame]) -> f32 {
    x.iter().flatten().fold(0f32, |m, v| m.max(v.abs()))
}
// How loud the start of a note seems, as the strongest tenth of a second.
fn weight(x: &[Frame]) -> f32 {
    let n = (0.1 * SR) as usize;
    x[..x.len().min(n * 12)]
        .chunks(n)
        .map(|c| (c.iter().flatten().map(|v| v * v).sum::<f32>() / (2 * n) as f32).sqrt())
        .fold(1e-6, f32::max)
}
struct Job {
    zone: Zone,
    vel: f32,
    turn: u8,
}
fn jobs(m: &Made) -> Vec<Job> {
    let mut list = vec![];
    if let Kit(_) = m.build {
        for (k, (key, name)) in PADS.iter().enumerate() {
            // Each pad reaches up to the next one.
            let hi = PADS.get(k + 1).map_or(*key + 1, |n| n.0 - 1);
            let turns = if matches!(key, 36 | 38 | 40 | 42 | 58) { 3 } else { 1 };
            for turn in 0..turns {
                list.push(Job {
                    zone: Zone {
                        file: name.to_string(),
                        root: *key,
                        lo: *key,
                        hi,
                        turn,
                        turns,
                        once: true,
                        choke: matches!(key, 42 | 44 | 46) as u8,
                        ..Default::default()
                    },
                    vel: 1.,
                    turn,
                });
            }
        }
        return list;
    }
    let step = match m.build {
        String(..) | Mallet(_) | Tine => 4,
        _ => 5,
    };
    let layers: &[f32] = match m.build {
        String(_, l) => l,
        Mallet(_) | Tine => &[0.4, 1.],
        _ => &[1.],
    };
    let roots: Vec<u8> = (m.keys.0..=m.keys.1).step_by(step).map(|k| k + 1).collect();
    for (k, &root) in roots.iter().enumerate() {
        let lo = if k == 0 { 0 } else { (roots[k - 1] + root) / 2 + 1 };
        let hi = roots.get(k + 1).map_or(127, |n| (root + n) / 2);
        for (i, &vel) in layers.iter().enumerate() {
            let n = layers.len();
            let edge = |i: usize| (127. * (i as f32 / n as f32).powf(0.8)) as u8;
            list.push(Job {
                zone: Zone {
                    file: format!("{} {}", m.name, super::KEYS[root as usize % 12]),
                    root,
                    lo,
                    hi,
                    vlo: if i == 0 { 0 } else { edge(i) + 1 },
                    vhi: if i + 1 == n { 127 } else { edge(i + 1) },
                    ..Default::default()
                },
                vel,
                turn: 0,
            });
        }
    }
    list
}
fn play(m: &Made, job: Job) -> (Zone, Arc<Sample>) {
    let mut zone = job.zone;
    let mut frames = match m.build {
        String(s, _) => stringed(s, zone.root, job.vel),
        Mallet(b) => mallet(b, zone.root, job.vel),
        Tine => tine(zone.root, job.vel),
        Section(s) => {
            let (x, l) = section(s, zone.root);
            zone.looped = Some(l);
            x
        }
        Wind(s) => {
            let (x, l, cents) = wind(s, zone.root);
            zone.looped = Some(l);
            zone.tune = cents;
            x
        }
        Kit(k) => drum(k, zone.root, job.turn),
    };
    // Every note of an instrument is about as loud as the others; the velocity of the
    // player does the rest. Drums are balanced against each other by their peaks.
    let gain = if let Kit(_) = m.build {
        let goal = match zone.root {
            35 | 36 => 0.95,
            38 | 40 => 0.8,
            39 => 0.62,
            41 | 45 | 48 => 0.75,
            37 | 56 => 0.45,
            49 => 0.5,
            46 | 51 => 0.3,
            _ => 0.27,
        };
        goal / loudest(&frames).max(1e-6)
    } else {
        let top = (zone.root as f32 - 72.).max(0.) / 12.;
        let bass = (48. - zone.root as f32).max(0.) / 12.;
        (0.17 * (1. - 0.12 * top + 0.12 * bass) / weight(&frames)).min(0.95 / loudest(&frames).max(1e-6))
    };
    for f in &mut frames {
        *f = f.map(|v| v * gain);
    }
    (zone, Arc::new(Sample { frames, hz: SR }))
}
pub fn build(i: usize, step: &(dyn Fn(f32) + Sync)) -> Bank {
    let m = &SHELF[i];
    let jobs = jobs(m);
    let count = jobs.len();
    let queue = std::sync::Mutex::new(jobs.into_iter().enumerate().collect::<Vec<_>>());
    let done = std::sync::Mutex::new(Vec::with_capacity(count));
    // Leaves processors for the song that may be playing.
    let hands = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 8);
    std::thread::scope(|s| {
        for _ in 0..hands {
            s.spawn(|| loop {
                let Some((k, job)) = queue.lock().unwrap().pop() else {
                    break;
                };
                let zone = play(m, job);
                let mut done = done.lock().unwrap();
                done.push((k, zone));
                step(done.len() as f32 / count as f32);
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|d| d.0);
    Bank { zones: done.into_iter().map(|d| d.1).collect(), missing: vec![], full: false }
}
