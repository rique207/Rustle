// Recorded drums: single hits of "Virtuosity Drums" by Versilian Studios, CC0-1.0.
// github.com/sfzinstruments/virtuosity_drums, mixed by tools/mix-drums.py.
//
// The sound is kept in blocks. Each one has its own step, a good deal finer than what is new
// in the signal, so the error stays below it; then every value is told by its neighbors and
// the rest is written in as few bits as it needs.
pub const BLOCK: usize = 256;
pub static DATA: &[u8] = include_bytes!("real.bin");
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    SoftKick,
    Kick,
    Stick,
    Snare,
    Rimshot,
    Closed,
    Pedal,
    Open,
    LowTom,
    HighTom,
    Crash,
    Ride,
}
// Name of the recordings, levels of force and how many of each; the order in the file.
pub const PARTS: [(Part, &str, &[&[&str]]); 12] = [
    (Part::SoftKick, "kick_snoff", &[&["1_rr1", "1_rr2"], &["3_rr1", "3_rr2"]]),
    (Part::Kick, "kick_snon", &[&["2_rr1", "2_rr2", "2_rr3", "2_rr4"], &["4_rr1", "4_rr2", "4_rr3", "4_rr4"]]),
    (Part::Stick, "snare_crossstick", &[&["6", "7"], &["15", "16"]]),
    (Part::Snare, "snare_center", &[&["8", "9", "10", "11"], &["20", "21", "22", "23"], &["33", "34", "35", "36"]]),
    (Part::Rimshot, "snare_rimshot", &[&["1", "2", "3", "4"], &["5", "6", "7", "8"], &["9", "10", "11", "12"]]),
    (Part::Closed, "hh_closed", &[&["2_rr1", "2_rr2", "2_rr3", "2_rr4"], &["4_rr1", "4_rr2", "4_rr3", "4_rr4"]]),
    (Part::Pedal, "hh_pedal", &[&["1_rr1", "1_rr2"], &["3_rr1", "3_rr2"]]),
    (Part::Open, "hh_open", &[&["2_rr1", "2_rr2"], &["4_rr1", "4_rr2"]]),
    (Part::LowTom, "ltom_center", &[&["6", "7"], &["15", "16"]]),
    (Part::HighTom, "htom_center", &[&["6", "7"], &["15", "16"]]),
    (Part::Crash, "crash_crash", &[&["3_rr1", "3_rr2"]]),
    (Part::Ride, "ride_ride", &[&["1_rr1", "1_rr2"], &["3_rr1", "3_rr2"]]),
];
// Recordings of the same force, and levels of force.
pub fn takes(part: Part) -> (u8, usize) {
    let p = PARTS.iter().find(|p| p.0 == part).unwrap();
    (p.2[0].len() as u8, p.2.len())
}
fn number(d: &[u8], at: usize) -> usize {
    u32::from_le_bytes(d[at..at + 4].try_into().unwrap()) as usize
}
// The file starts with the size of every hit: bytes, then frames.
pub fn hit(part: Part, level: usize, turn: usize) -> Vec<[f32; 2]> {
    let mut i = 0;
    for p in &PARTS {
        if p.0 == part {
            i += level.min(p.2.len() - 1) * p.2[0].len() + turn % p.2[0].len();
            break;
        }
        i += p.2.len() * p.2[0].len();
    }
    let count: usize = PARTS.iter().map(|p| p.2.len() * p.2[0].len()).sum();
    let start = count * 8 + (0..i).map(|k| number(DATA, k * 8)).sum::<usize>();
    unpack(&DATA[start..start + number(DATA, i * 8)], number(DATA, i * 8 + 4))
}
struct Bits<'a> {
    d: &'a [u8],
    at: usize,
}
impl Bits<'_> {
    fn bit(&mut self) -> u32 {
        let b = self.d.get(self.at / 8).map_or(0, |v| v >> (7 - self.at % 8) & 1);
        self.at += 1;
        b as u32
    }
    fn take(&mut self, n: u32) -> u32 {
        (0..n).fold(0, |v, _| v << 1 | self.bit())
    }
    fn rice(&mut self, k: u32) -> i32 {
        let mut high = 0;
        while high < 24 && self.bit() == 0 {
            high += 1;
        }
        let v = if high == 24 { self.take(20) } else { high << k | self.take(k) };
        (v >> 1) as i32 ^ -((v & 1) as i32)
    }
}
// What the last three values say about the next one.
pub fn guess(order: u32, h: [i32; 3]) -> i32 {
    match order {
        0 => 0,
        1 => h[0],
        2 => 2 * h[0] - h[1],
        _ => 3 * (h[0] - h[1]) + h[2],
    }
}
pub fn unpack(d: &[u8], frames: usize) -> Vec<[f32; 2]> {
    let mut bits = Bits { d, at: 0 };
    let mut sides = [vec![], vec![]];
    while sides[1].len() < frames {
        let n = BLOCK.min(frames - sides[1].len());
        for side in &mut sides {
            let (order, step, k) = (bits.take(2), bits.take(4), bits.take(4));
            let old = |i: usize| side.len().checked_sub(i).map_or(0, |i| side[i]);
            let round = |v: i32| (v + (1 << step >> 1)) >> step;
            let mut h = [round(old(1)), round(old(2)), round(old(3))];
            for _ in 0..n {
                let v = guess(order, h) + bits.rice(k);
                h = [v, h[0], h[1]];
                side.push(v << step);
            }
        }
    }
    let [mid, far] = sides;
    mid.iter().zip(far).map(|(&m, s)| [(m + s) as f32 / 32768., (m - s) as f32 / 32768.]).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    fn push(out: &mut Vec<bool>, v: u32, n: u32) {
        out.extend((0..n).rev().map(|i| v >> i & 1 == 1));
    }
    // How many bits a block needs with the best order.
    fn plan(q: &[i32], h: [i32; 3]) -> (u32, u32, Vec<u32>) {
        (0..4)
            .map(|order| {
                let mut h = h;
                let rest: Vec<u32> = q
                    .iter()
                    .map(|&v| {
                        let e = v - guess(order, h);
                        h = [v, h[0], h[1]];
                        ((e << 1) ^ (e >> 31)) as u32
                    })
                    .collect();
                let cost = |k: u32| rest.iter().map(|v| (v >> k) as u64 + 1 + k as u64).sum::<u64>();
                let k = (0..15).min_by_key(|&k| cost(k)).unwrap();
                (cost(k), order, k, rest)
            })
            .min_by_key(|x| x.0)
            .map(|x| (x.1, x.2, x.3))
            .unwrap()
    }
    fn pack(x: &[[i16; 2]]) -> Vec<u8> {
        let sides = [0, 1].map(|s| x.iter().map(|f| (f[0] as i32 + [1, -1][s] * f[1] as i32) >> 1).collect::<Vec<i32>>());
        let mut made = [vec![], vec![]];
        let mut out = vec![];
        for from in (0..x.len()).step_by(BLOCK) {
            let end = (from + BLOCK).min(x.len());
            // Both sides may be as rough as the louder one allows.
            let fresh = |s: &Vec<i32>| {
                let at = |i: usize| if i < 2 { 0. } else { (s[i] - 2 * s[i - 1] + s[i - 2]) as f32 };
                let plain = s[from..end].iter().map(|v| (*v as f32).powi(2)).sum::<f32>();
                ((from..end).map(|i| at(i).powi(2)).sum::<f32>().min(plain) / (end - from) as f32).sqrt()
            };
            let rough = fresh(&sides[0]).max(fresh(&sides[1]) * 0.7);
            let step = ((rough / 7.).max(1.).log2() as u32).min(10);
            for (s, made) in sides.iter().zip(&mut made) {
                let round = |v: i32| (v + (1 << step >> 1)) >> step;
                let old = |i: usize| made.len().checked_sub(i).map_or(0, |i: usize| made[i]);
                let h = [round(old(1)), round(old(2)), round(old(3))];
                let q: Vec<i32> = s[from..end].iter().map(|&v| round(v)).collect();
                let (order, k, rest) = plan(&q, h);
                push(&mut out, order, 2);
                push(&mut out, step, 4);
                push(&mut out, k, 4);
                for v in rest {
                    if v >> k < 24 {
                        push(&mut out, 1, (v >> k) + 1);
                        push(&mut out, v & ((1 << k) - 1), k);
                    } else {
                        push(&mut out, 0, 24);
                        push(&mut out, v, 20);
                    }
                }
                made.extend(q.iter().map(|v| v << step));
            }
        }
        out.chunks(8).map(|c| c.iter().enumerate().fold(0, |v, (i, b)| v | (*b as u8) << (7 - i))).collect()
    }
    #[test]
    fn what_is_packed_comes_back() {
        let x: Vec<[i16; 2]> = (0..5000)
            .map(|i| {
                let t = i as f32 / 44100.;
                let v = (t * 700.).sin() * (-t * 30.).exp() * 30000.;
                [v as i16, (v * 0.6 + (i * 7919 % 400) as f32 - 200.) as i16]
            })
            .collect();
        let y = unpack(&pack(&x), x.len());
        assert_eq!(x.len(), y.len());
        for (a, b) in x.iter().zip(&y) {
            assert!((0..2).all(|s| (a[s] as f32 / 32768. - b[s]).abs() < 0.01));
        }
        assert!(unpack(&[], 10).len() == 10);
    }
    #[test]
    fn every_recording_is_there() {
        let mut all = vec![];
        for (part, name, levels) in PARTS {
            assert!(levels.iter().all(|l| l.len() == levels[0].len()));
            for level in 0..levels.len() {
                for turn in 0..levels[0].len() {
                    let x = hit(part, level, turn);
                    let top = x.iter().flatten().fold(0f32, |a, b| a.max(b.abs()));
                    assert!((0.8..1.05).contains(&top), "{name} {level} {turn}: {top}");
                    let first = x.iter().position(|f| f[0].abs().max(f[1].abs()) > top * 0.1).unwrap();
                    assert!(first < if part == Part::Pedal { 3000 } else { 500 }, "{name} {level} {turn} starts late: {first}");
                    assert!(!all.contains(&x));
                    all.push(x);
                }
            }
        }
    }
    // RUSTLE_HITS=<output of tools/mix-drums.py> cargo test pack_the_drums -- --ignored
    #[test]
    #[ignore]
    fn pack_the_drums() {
        let from = std::env::var("RUSTLE_HITS").unwrap();
        let (mut head, mut body) = (vec![], vec![]);
        for (_, name, levels) in PARTS {
            let (mut size, mut raw, mut worst) = (0, 0, f32::MAX);
            for take in levels.iter().flat_map(|l| l.iter()) {
                let d = std::fs::read(format!("{from}/{name}_vl{take}.i16")).unwrap();
                let x: Vec<[i16; 2]> = d.chunks_exact(4).map(|c| [i16::from_le_bytes([c[0], c[1]]), i16::from_le_bytes([c[2], c[3]])]).collect();
                let p = pack(&x);
                let y = unpack(&p, x.len());
                let (mut a, mut e) = (0f64, 1e-9f64);
                for (x, y) in x.iter().zip(&y) {
                    a += (x[0] as f64 / 32768.).powi(2);
                    e += (x[0] as f64 / 32768. - y[0] as f64).powi(2);
                }
                worst = worst.min((10. * (a / e).log10()) as f32);
                size += p.len();
                raw += d.len();
                head.extend((p.len() as u32).to_le_bytes());
                head.extend((x.len() as u32).to_le_bytes());
                body.extend(p);
            }
            println!("{name:18} {raw:8} -> {size:7}  error at least {worst:.1} dB down");
        }
        head.extend(body);
        println!("{} bytes", head.len());
        std::fs::write("src/native/real.bin", head).unwrap();
    }
}
