// A microphone often runs at another rate than the speakers. Its sound is brought over while
// it arrives, with a windowed sinc.
use crate::project::Frame;
use std::collections::VecDeque;

// Zero crossings on each side, and table steps between two of them.
const WIDE: usize = 24;
const FINE: usize = 512;

pub struct Rate {
    step: f64,
    at: f64,
    half: usize,
    scale: f64,
    table: Vec<f32>,
    past: VecDeque<Frame>,
}
impl Rate {
    // Nothing to do when both are the same.
    pub fn new(from: u32, to: u32) -> Option<Self> {
        if from == to || from == 0 || to == 0 {
            return None;
        }
        // Going down, everything above the new limit has to go.
        let scale = (to as f64 / from as f64).min(1.) * 0.96;
        let half = (WIDE as f64 / scale).ceil() as usize;
        let table = (0..=WIDE * FINE + 1)
            .map(|i| {
                let x = i as f64 / FINE as f64;
                let w = (x / WIDE as f64).min(1.) * std::f64::consts::PI;
                let window = 0.42 + 0.5 * w.cos() + 0.08 * (2. * w).cos();
                let p = x * std::f64::consts::PI;
                (if i == 0 { 1. } else { p.sin() / p * window }) as f32
            })
            .collect();
        let mut past = VecDeque::with_capacity(half * 2 + 8);
        past.extend(std::iter::repeat_n([0.; 2], half));
        Some(Self { step: from as f64 / to as f64, at: half as f64, half, scale, table, past })
    }
    pub fn push(&mut self, f: Frame, mut out: impl FnMut(Frame)) {
        self.past.push_back(f);
        while self.at + (self.half as f64) < self.past.len() as f64 {
            let i = self.at as usize;
            let mut v = [0f32; 2];
            for k in (i + 1).saturating_sub(self.half)..=(i + self.half).min(self.past.len() - 1) {
                let x = (k as f64 - self.at).abs() * self.scale * FINE as f64;
                let n = x as usize;
                if n >= WIDE * FINE {
                    continue;
                }
                let g = self.table[n] + (self.table[n + 1] - self.table[n]) * (x - n as f64) as f32;
                v[0] += self.past[k][0] * g;
                v[1] += self.past[k][1] * g;
            }
            out(v.map(|v| v * self.scale as f32));
            self.at += self.step;
        }
        while self.at >= self.half as f64 + 1. {
            self.past.pop_front();
            self.at -= 1.;
        }
    }
}

#[test]
fn a_microphone_at_another_rate_sounds_the_same() {
    assert!(Rate::new(48000, 48000).is_none());
    for (from, to) in [(48000, 44100), (44100, 48000), (16000, 48000), (96000, 44100), (192000, 48000)] {
        let tone = |i: usize, hz: u32, f: f64| ((i as f64 * f * std::f64::consts::TAU / hz as f64).sin() * 0.5) as f32;
        let run = |f: f64| {
            let (mut r, mut got) = (Rate::new(from, to).unwrap(), vec![]);
            for i in 0..from as usize {
                let v = tone(i, from, f);
                r.push([v, -v], |f| got.push(f));
            }
            got
        };
        for f in [100., 1000., 6000.] {
            let got = run(f);
            assert!((got.len() as i64 - to as i64).abs() < 200, "{from} {to}: {}", got.len());
            let wrong = (400..got.len()).map(|i| (got[i][0] - tone(i, to, f)).abs()).fold(0., f32::max);
            assert!(wrong < 0.001, "{from} to {to} at {f}: {wrong}");
            assert!(got.iter().all(|v| v[0] == -v[1]));
        }
        // What the new rate cannot hold is gone, and does not come back as another tone.
        if from > to {
            let got = run(to as f64 * 0.54);
            let left = got[400..].iter().map(|v| v[0].abs()).fold(0., f32::max);
            assert!(left < 0.002, "{from} to {to}: {left}");
        }
    }
}
