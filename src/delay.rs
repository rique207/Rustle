// How late a take lands: the way of the sound to the ears and from the microphone back. Over
// Bluetooth this is a fifth of a second, and no driver tells it. So it is measured: clicks are
// played the way a song is, and recorded the way a take is. Before anybody does that, the kind
// of the device gives a good guess.
use crate::{engine::Audio, project::*, Studio};
use std::time::Instant;

// Seconds. Uneven, so that they only fit in one place.
const CLICKS: [f32; 6] = [1.3, 1.75, 2.4, 2.75, 3.5, 4.05];
const LONGEST: f32 = 0.7;
const LASTS: f32 = CLICKS[5] + LONGEST + 0.4;
// Looks at the sound in pieces of this many seconds.
const PIECE: f32 = 0.0005;

pub struct Test {
    audio: Audio,
    begun: Instant,
}
fn clicks(hz: u32) -> Vec<Frame> {
    let mut dice = 7u32;
    let mut noise = move || {
        dice = dice.wrapping_mul(1664525).wrapping_add(1013904223);
        (dice >> 8) as f32 / 8388608. - 1.
    };
    (0..(LASTS * hz as f32) as usize)
        .map(|i| {
            let t = i as f32 / hz as f32;
            let loud = CLICKS.iter().map(|c| t - c).find(|d| (0. ..0.012).contains(d)).map_or(0., |d| 0.5 * (-d * 250.).exp());
            // Headphones that sleep wake up with the first sound, and not at once.
            [noise() * loud.max(0.0003); 2]
        })
        .collect()
}
// Seconds between playing and hearing. None when the clicks cannot be told from the room.
pub fn find(heard: &[Frame], hz: u32) -> Option<f32> {
    let n = ((PIECE * hz as f32) as usize).max(1);
    let each = n as f32 / hz as f32;
    // Differences leave out hum and rumble.
    let e: Vec<f32> = heard.chunks(n).map(|c| c.windows(2).map(|w| (w[1][0] + w[1][1] - w[0][0] - w[0][1]).powi(2)).sum::<f32>()).collect();
    let wide = (0.006 / each) as usize;
    let mut sum = vec![0f64; e.len() + 1];
    for (i, v) in e.iter().enumerate() {
        sum[i + 1] = sum[i] + *v as f64;
    }
    let window = |i: usize| (sum[(i + wide).min(e.len())] - sum[i.min(e.len())]) as f32;
    let mut room: Vec<f32> = (0..e.len()).step_by(wide).map(window).collect();
    if room.len() < 50 {
        return None;
    }
    let mid = room.len() / 2;
    let quiet = *room.select_nth_unstable_by(mid, f32::total_cmp).1 + 1e-10;
    // The weakest but one of the clicks decides, so that a cough cannot stand in for them.
    let fits = |k: usize| {
        let mut all = CLICKS.map(|c| window((c / each) as usize + k));
        all.sort_by(f32::total_cmp);
        all[1] / quiet
    };
    let many = (LONGEST / each) as usize;
    let score: Vec<f32> = (0..many).map(fits).collect();
    let best = (0..many).max_by(|a, b| score[*a].total_cmp(&score[*b]))?;
    if score[best] < 8. {
        return None;
    }
    // The window is best when it holds the whole click. It begins where the sound rises.
    let rise: Vec<f32> = (best.saturating_sub(wide)..best + wide).map(|k| CLICKS.iter().map(|c| e.get((c / each) as usize + k).copied().unwrap_or(0.).sqrt()).sum()).collect();
    let top = rise.iter().copied().fold(0., f32::max);
    let first = rise.iter().position(|v| *v > top * 0.35)?;
    Some((best.saturating_sub(wide) + first) as f32 * each)
}
// Every output that Windows has: its name, the name of its maker, and how it is connected.
fn outputs() -> Vec<[String; 3]> {
    use std::ptr::{null, null_mut};
    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(key: isize, sub: *const u16, options: u32, access: u32, out: *mut isize) -> i32;
        fn RegEnumKeyExW(key: isize, n: u32, name: *mut u16, len: *mut u32, a: *const u32, b: *mut u16, c: *mut u32, d: *mut u64) -> i32;
        fn RegGetValueW(key: isize, sub: *const u16, value: *const u16, flags: u32, kind: *mut u32, data: *mut u8, len: *mut u32) -> i32;
        fn RegCloseKey(key: isize) -> i32;
    }
    const MACHINE: isize = 0x8000_0002u32 as i32 as isize;
    const READ: u32 = 0x20019;
    const TEXT: u32 = 2;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let mut key = 0;
    let place = wide(r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render");
    let mut out = vec![];
    unsafe {
        if RegOpenKeyExW(MACHINE, place.as_ptr(), 0, READ, &mut key) != 0 {
            return out;
        }
        for n in 0..200 {
            let (mut name, mut len) = ([0u16; 256], 256);
            if RegEnumKeyExW(key, n, name.as_mut_ptr(), &mut len, null(), null_mut(), null_mut(), null_mut()) != 0 {
                break;
            }
            let sub = wide(&format!("{}\\Properties", String::from_utf16_lossy(&name[..len as usize])));
            out.push(["{a45c254e-df1c-4efd-8020-67d146a850e0},2", "{b3f8fa53-0004-438e-9003-51a46e139bfc},6", "{a45c254e-df1c-4efd-8020-67d146a850e0},24"].map(|v| {
                let (mut text, mut len) = ([0u16; 256], 512);
                let good = RegGetValueW(key, sub.as_ptr(), wide(v).as_ptr(), TEXT, null_mut(), text.as_mut_ptr().cast(), &mut len) == 0;
                let n = text.iter().position(|c| *c == 0).unwrap_or(0);
                if good { String::from_utf16_lossy(&text[..n]) } else { String::new() }
            }));
        }
        RegCloseKey(key);
    }
    out
}
fn by_air(name: &str, all: &[[String; 3]]) -> bool {
    all.iter().any(|[what, maker, way]| {
        // Some drivers cut a long name off.
        let whole = format!("{what} ({maker})");
        way.starts_with("BTH") && !name.is_empty() && (whole == name || name.len() > 20 && whole.starts_with(name))
    })
}
// Milliseconds from the buffer of Windows to the ear.
fn after(air: bool) -> f32 {
    if air { 180. } else { 10. }
}
// Milliseconds. What Windows holds back on both ways, and what the radio adds.
fn guess(driver: usize, air: bool, block: f32) -> f32 {
    let held = match driver {
        // An interface with a driver of its own.
        1 => 2. * block + 4.,
        0 => block.max(22.) + 20.,
        _ => 2. * block.max(20.) + 30.,
    };
    (held + if air { 170. } else { 0. }).round().min(400.)
}
impl Studio {
    // How much earlier a take is put: what somebody chose or measured, or else the guess.
    pub fn take_delay(&self) -> f32 {
        if self.prefs.compensation > 0. {
            return self.prefs.compensation;
        }
        // Windows tells when the microphone heard the first sample and when the song began, so
        // only what comes after Windows is a guess. Below zero, the microphone was late.
        let known = self.a.as_ref().and_then(|a| {
            use std::sync::atomic::Ordering::Relaxed;
            let ms = crate::engine::ahead(a.state.mic_at.load(Relaxed), a.state.song_at.load(Relaxed))?;
            Some(ms + after(by_air(&a.name, &outputs())))
        });
        known.unwrap_or_else(|| self.guessed_delay())
    }
    pub fn guessed_delay(&self) -> f32 {
        let Some(a) = &self.a else { return 0. };
        let block = a.state.block_frames.load(std::sync::atomic::Ordering::Relaxed) as f32 * 1000. / a.hz as f32;
        let whole = self.auto_size.of(self.prefs.driver, self.prefs.buf) as f32 * 1000. / a.hz as f32;
        // Windows asks for small pieces, and keeps the whole buffer full.
        let block = if self.prefs.driver == 0 { block.max(whole) } else { block };
        guess(self.prefs.driver, by_air(&a.name, &outputs()), block)
    }
    fn delay_way(&self) -> String {
        format!("{}|{}|{}", self.prefs.driver, self.prefs.output, self.prefs.input)
    }
    pub fn measures_delay(&self) -> bool {
        self.delay.is_some()
    }
    // Another device has another delay.
    pub fn recall_delay(&mut self) {
        let way = self.delay_way();
        let known = self.prefs.delays.iter().find(|d| d.0 == way).map(|d| d.1);
        // What was measured with one device says nothing about the next.
        let old = self.prefs.delays.iter().any(|d| d.1 == self.prefs.compensation);
        if known.is_some() || old {
            self.prefs.compensation = known.unwrap_or(0.);
        }
    }
    pub fn measure_delay(&mut self) {
        if self.recording() || self.delay.is_some() {
            return;
        }
        self.stop();
        let hz = self.a.as_ref().map_or(48000, |a| a.hz);
        let mut p = Project::blank();
        p.master = 1.;
        p.tracks = vec![Track::sample("Clicks".into(), clicks(hz), hz, p.bpm, 0.)];
        p.tracks[0].level = 1.;
        // Some drivers only play for one at a time.
        self.a = None;
        let size = self.auto_size.of(self.prefs.driver, self.prefs.buf);
        let begun = Audio::configured(&p, self.prefs.driver, &self.prefs.output, &self.prefs.input, size).and_then(|mut a| {
            a.state.endless.store(true, std::sync::atomic::Ordering::Relaxed);
            a.record(&self.prefs.input, !self.prefs.stereo, 0., &p.bus, p.bpm, false, false)?;
            Ok(a)
        });
        match begun {
            Ok(audio) => self.delay = Some(Test { audio, begun: Instant::now() }),
            Err(e) => {
                self.audio_error = Some(e);
                self.reopen_after_delay();
            }
        }
    }
    fn reopen_after_delay(&mut self) {
        let draft = self.audio_draft.clone();
        self.audio_draft = (self.prefs.driver, self.prefs.output.clone(), self.prefs.input.clone(), self.prefs.buf);
        if let Err(e) = self.apply_audio() {
            self.audio_error = Some(e);
        }
        self.audio_draft = draft;
    }
    pub fn tend_delay(&mut self, ctx: &eframe::egui::Context) {
        let Some(t) = &mut self.delay else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
        t.audio.drain();
        if t.begun.elapsed().as_secs_f32() < LASTS + 0.3 {
            return;
        }
        let Some(mut t) = self.delay.take() else { return };
        t.audio.drain();
        let hz = t.audio.hz;
        let heard = t.audio.rec.take().map(|r| r.2).unwrap_or_default();
        drop(t);
        self.reopen_after_delay();
        self.status = match find(&heard, hz) {
            Some(d) => {
                let ms = (d * 1000.).round();
                let way = self.delay_way();
                self.prefs.delays.retain(|x| x.0 != way);
                self.prefs.delays.push((way, ms));
                self.prefs.compensation = ms;
                if !cfg!(test) {
                    self.persist();
                }
                format!("Delay measured: {ms:.0} ms. New takes land in time")
            }
            None => "The microphone did not hear the clicks. Hold it against the headphones and turn them up".into(),
        };
        self.delay_said = self.status.clone();
    }
}
#[test]
fn bluetooth_is_known_by_its_name() {
    let d = |a: &str, b: &str, c: &str| [a.to_string(), b.to_string(), c.to_string()];
    let all = [d("Headphones", "Realtek Audio", "HDAUDIO"), d("Headphones", "JBL TUNE520BT", "BTHENUM"), d("Headset", "JBL TUNE520BT Hands-Free", "BTHHFENUM")];
    assert!(by_air("Headphones (JBL TUNE520BT)", &all) && by_air("Headset (JBL TUNE520BT Hands-F", &all));
    assert!(!by_air("Headphones (Realtek Audio)", &all) && !by_air("", &all) && !by_air("Headphones", &all));
    assert!(guess(0, true, 10.) > 200. && guess(0, false, 10.) < 50. && guess(1, false, 3.) < 12.);
    for o in outputs() {
        println!("{o:?}");
    }
}
#[test]
fn the_delay_is_heard_through_a_noisy_room() {
    for hz in [44100, 48000] {
        let played = clicks(hz);
        for ms in [3f32, 24., 187., 240., 610.] {
            let late = (ms * hz as f32 / 1000.) as usize;
            let mut dice = 99u32;
            let mut low = 0f32;
            let room: Vec<Frame> = (0..played.len())
                .map(|i| {
                    dice = dice.wrapping_mul(1664525).wrapping_add(1013904223);
                    // The small speaker at the microphone is dull and quiet, and the room hums and hisses.
                    let x = i.checked_sub(late).map_or(0., |k| played[k][0]);
                    low += 0.5 * (x - low);
                    let hum = (i as f32 * 314. / hz as f32).sin() * 0.05;
                    let hiss = ((dice >> 8) as f32 / 8388608. - 1.) * 0.0015;
                    // And a door that falls shut.
                    let door = if (hz as usize..hz as usize + 900).contains(&i) { 0.4 * (i as f32 * 0.9).sin() } else { 0. };
                    [low * 0.06 + hum + hiss + door; 2]
                })
                .collect();
            let found = find(&room, hz).expect("heard") * 1000.;
            assert!((found - ms).abs() < 1.6, "{ms} ms was taken for {found}");
        }
        // Without the clicks nothing is made up.
        let empty: Vec<Frame> = played.iter().enumerate().map(|(i, _)| [(i as f32 * 0.7).sin() * 0.01 * (1. + (i as f32 * 0.0001).sin()); 2]).collect();
        assert_eq!(find(&empty, hz), None);
        assert_eq!(find(&[], hz), None);
    }
}
