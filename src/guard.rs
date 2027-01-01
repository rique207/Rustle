// The last step before the speakers. Several sounds together can be louder than a speaker
// can play. Cutting off the tops of the waves is heard as crackling, so everything gets
// quieter for a moment instead.
use crate::project::Frame;

const TOP: f64 = 0.98;
pub struct Guard {
    // Exact enough to come all the way back.
    gain: f64,
    wait: u32,
    back: f64,
    hold: u32,
}
impl Guard {
    pub fn new(hz: u32) -> Self {
        Self { gain: 1., wait: 0, back: 1. - (-1. / (0.18 * hz as f64)).exp(), hold: hz / 40 }
    }
    // What fits is not touched at all.
    pub fn apply(&mut self, v: Frame) -> Frame {
        let v = v.map(|x| if x.is_finite() { x.clamp(-64., 64.) } else { 0. });
        let peak = v[0].abs().max(v[1].abs()) as f64;
        if peak * self.gain > 1. {
            self.gain = TOP / peak;
            self.wait = self.hold;
        } else if self.wait > 0 {
            self.wait -= 1;
        } else if self.gain < 1. {
            self.gain += (1. - self.gain) * self.back;
            if self.gain > 0.9999 {
                self.gain = 1.;
            }
            if peak * self.gain > 1. {
                self.gain = 1. / peak;
            }
        }
        let gain = self.gain as f32;
        v.map(|x| (x * gain).clamp(-1., 1.))
    }
}
// A sound that is asked for while another one plays. The old one leaves quickly and softly.
pub type Preview = Option<(Vec<Frame>, usize)>;
pub fn change(now: &mut Preview, next: Preview, hz: u32) {
    let fade = (hz / 90) as usize;
    let old: Vec<Frame> = match now.take() {
        Some((v, i)) => v.get(i..).unwrap_or(&[]).iter().take(fade).copied().collect(),
        None => vec![],
    };
    let (mut v, at) = next.unwrap_or_default();
    if old.is_empty() {
        *now = (!v.is_empty()).then_some((v, at));
        return;
    }
    if v.len() < at + old.len() {
        v.resize(at + old.len(), [0.; 2]);
    }
    for (k, (f, o)) in v[at..].iter_mut().zip(&old).enumerate() {
        let u = (k as f32 + 0.5) / fade as f32;
        // In the middle of a sound the new one comes in as the old one goes.
        let up = if at > 0 { u } else { 1. };
        let down = (1. - u) * (old.len() - k) as f32 / old.len() as f32;
        for s in 0..2 {
            f[s] = f[s] * up + o[s] * down.min(1.);
        }
    }
    *now = Some((v, at));
}

#[test]
fn many_sounds_together_do_not_crackle() {
    let hz = 48000;
    let tone = |i: usize, f: f32| (i as f32 * f * std::f32::consts::TAU / hz as f32).sin();
    // How much of a pure tone turned into something else.
    let dirt = |y: &[f32]| {
        let (mut a, mut b, mut all) = (0f64, 0f64, 0f64);
        for (i, v) in y.iter().enumerate() {
            let w = i as f64 * 200. * std::f64::consts::TAU / hz as f64;
            a += *v as f64 * w.sin();
            b += *v as f64 * w.cos();
            all += (*v as f64).powi(2);
        }
        let n = y.len() as f64;
        (1. - (a * a + b * b) * 2. / n / all).max(0.).sqrt()
    };
    let mut g = Guard::new(hz);
    let soft: Vec<f32> = (0..hz as usize).map(|i| g.apply([tone(i, 200.) * 3.; 2])[0]).collect();
    let hard: Vec<f32> = (0..hz as usize).map(|i| (tone(i, 200.) * 3.).clamp(-1., 1.)).collect();
    println!("dirt {:.4} instead of {:.4}", dirt(&soft[24000..]), dirt(&hard[24000..]));
    assert!(soft.iter().all(|v| v.abs() <= 1.0));
    assert!(dirt(&soft[24000..]) < 0.01 && dirt(&hard[24000..]) > 0.2);
    // Quiet again, it is exactly what came in.
    (0..hz * 3).for_each(|_| drop(g.apply([0.; 2])));
    assert!((0..5000).all(|i| g.apply([tone(i, 90.); 2])[0] == tone(i, 90.)));
    assert_eq!(g.apply([f32::NAN, 0.2]), [0., 0.2]);
}
#[test]
fn a_new_preview_does_not_click() {
    let wave: Vec<Frame> = (0..48000).map(|i| [(i as f32 * 0.02).cos() * 0.9; 2]).collect();
    let jump = |v: &[Frame], from: f32| v.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold((v[0][0] - from).abs(), f32::max);
    for (next, at) in [(Some(vec![[0.; 2]; 9000]), 0), (None, 0), (Some(wave.iter().map(|f| [-f[0]; 2]).collect()), 4000)] {
        let mut now = Some((wave.clone(), 628));
        change(&mut now, next.map(|v| (v, at)), 48000);
        let (v, i) = now.unwrap();
        assert!(jump(&v[i..], wave[627][0]) < 0.04, "{at}");
    }
}
