use super::*;
use midir::{MidiInput, MidiInputConnection};
pub struct Inputs {
    pub names: Vec<String>,
    // Played notes are being written into the pattern.
    pub live: bool,
    // The metronome setting to return to after recording.
    click: Option<bool>,
    // Track that got each held key, so its release always reaches the same one.
    held: std::collections::BTreeMap<u8, usize>,
    ports: Vec<MidiInputConnection<()>>,
    last: Option<Instant>,
    events: std::sync::Arc<crossbeam_queue::ArrayQueue<(u8, u8)>>,
    pub notes: std::collections::BTreeMap<u8, (usize, usize, f32, u8)>,
    // Last thing played, to show in Settings that the keyboard works.
    pub seen: Option<(String, Instant)>,
}
// Values from here up in the event queue are controls: 128 + controller number.
pub const CONTROL: u8 = 128;
pub const BEND: u8 = 255;
pub const TOUCH: [&str; 4] = ["Normal", "Gentle", "Heavy", "Always full"];
pub const GRIDS: [(&str, f32); 5] = [
    ("Off", 0.),
    ("1/4", 4.),
    ("1/8", 2.),
    ("1/16", 1.),
    ("1/32", 0.5),
];
fn touch(vel: u8, curve: usize) -> u8 {
    let u = vel as f32 / 127.;
    let u = match curve {
        1 => u.powf(0.6),
        2 => u.powf(1.6),
        3 => 1.,
        _ => return vel,
    };
    (u * 127.).round().clamp(1., 127.) as u8
}
fn decode(msg: &[u8]) -> Option<(u8, u8)> {
    let (&a, &b) = (msg.get(1)?, msg.get(2)?);
    match msg[0] & 240 {
        128 => Some((a & 127, 0)),
        144 => Some((a & 127, b & 127)),
        // Channel mode messages (120 and up) are left out.
        176 if a < 120 => Some((CONTROL + a, b & 127)),
        224 => Some((BEND, b & 127)),
        _ => None,
    }
}
fn describe(key: u8, value: u8) -> String {
    match key {
        BEND => "Pitch bend".into(),
        k if k == CONTROL + 1 => format!("Modulation {value}"),
        k if k == CONTROL + 64 => format!("Pedal {}", if value > 63 { "down" } else { "up" }),
        k if k >= CONTROL => format!("Control {}: {value}", k - CONTROL),
        k => format!(
            "{}{}",
            ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"][k as usize % 12],
            k as i32 / 12 - 1
        ),
    }
}
impl Inputs {
    fn scan(&mut self, ctx: &egui::Context) {
        if self.last.is_some_and(|t| t.elapsed().as_secs() < 5) {
            return;
        }
        self.last = Some(Instant::now());
        let Ok(m) = MidiInput::new("Rustle") else {
            return;
        };
        let ports = m.ports();
        let names = ports
            .iter()
            .map(|p| m.port_name(p).unwrap_or_default())
            .collect::<Vec<_>>();
        if self.names == names {
            return;
        }
        self.ports.clear();
        self.names.clear();
        for (port, name) in ports.into_iter().zip(names) {
            let q = self.events.clone();
            // Played keys wake the window, so it can rest until then.
            let wake = ctx.clone();
            if let Ok(input) = MidiInput::new("Rustle") {
                if let Ok(conn) = input.connect(
                    &port,
                    "Rustle",
                    move |_, msg, _| {
                        if let Some(event) = decode(msg) {
                            q.force_push(event);
                            wake.request_repaint();
                        }
                    },
                    (),
                ) {
                    self.ports.push(conn);
                    self.names.push(name);
                }
            }
        }
    }
}
impl Studio {
    // The keyboard plays the selected channel, or the first one when an audio track is selected.
    pub fn midi_track(&self) -> Option<usize> {
        let tracks = &self.p.tracks;
        let own = tracks.get(self.sel);
        if own.is_some_and(|t| t.is_channel()) {
            return Some(self.sel);
        }
        tracks
            .iter()
            .position(|t| t.is_channel())
            .or(own.filter(|t| !t.is_audio()).map(|_| self.sel))
    }
    pub fn begin_click(&mut self) {
        if let Some(a) = self.a.as_ref().filter(|_| self.prefs.click) {
            self.midi.click = Some(a.state.metro.swap(true, Relaxed));
        }
    }
    // Record only the keyboard. In pattern mode the notes go into the pattern on screen.
    pub fn begin_notes(&mut self) {
        if self.midi_track().is_none() {
            self.add_generator(Sound::Keys, 0, "Flux", None);
        }
        if !self.playing() {
            self.play();
        }
        self.begin_click();
        self.midi.live = self.playing();
        if let Some(a) = self.a.as_ref().filter(|a| self.midi.live && !self.pattern_mode && !a.state.looping.load(Relaxed)) {
            a.state.endless.store(true, Relaxed);
        }
    }
    pub fn end_notes(&mut self) {
        while let Some((&k, _)) = self.midi.notes.first_key_value() {
            self.finish_note(k);
        }
        self.midi.live = false;
        if let (Some(on), Some(a)) = (self.midi.click.take(), &self.a) {
            a.state.metro.store(on, Relaxed);
        }
    }
    pub fn midi_tick(&mut self, ctx: &egui::Context) {
        if !cfg!(test) {
            self.midi.scan(ctx);
        }
        while let Some((key, vel)) = self.midi.events.pop() {
            let Some(to) = self.midi_track() else {
                if vel != 0 {
                    self.midi.seen = Some((describe(key, vel), Instant::now()));
                }
                continue;
            };
            if key >= CONTROL {
                if let Some(a) = &self.a {
                    a.notes.force_push((key, vel, to));
                }
                self.midi.seen = Some((describe(key, vel), Instant::now()));
                continue;
            }
            let send = |s: &Self, vel: u8, to: usize| {
                let key = (key as i32 + 12 * s.prefs.octave).clamp(0, 127) as u8;
                if let Some(a) = &s.a {
                    a.notes.force_push((key, vel, to));
                }
            };
            if vel == 0 {
                let to = self.midi.held.remove(&key).unwrap_or(to);
                send(self, 0, to);
                self.finish_note(key);
                continue;
            }
            let vel = touch(vel, self.prefs.touch);
            send(self, vel, to);
            self.midi.held.insert(key, to);
            self.midi.seen = Some((describe(key, vel), Instant::now()));
            if self.midi.live {
                let pat = if to == self.sel { self.pat } else { 0 };
                self.midi.notes.insert(key, (to, pat, self.head, vel));
            }
        }
    }
    fn finish_note(&mut self, key: u8) {
        let Some((i, mut pat, from, vel)) = self.midi.notes.remove(&key) else {
            return;
        };
        let grid = GRIDS[self.prefs.fix_timing.min(4)].1;
        let mut at = from;
        if grid > 0. {
            at = (at / grid).round() * grid;
        }
        let Some(t) = self.p.tracks.get_mut(i) else {
            return;
        };
        if t.is_audio() || pat >= t.patterns.len() {
            return;
        }
        let mut len = self.head - from;
        let base = if self.pattern_mode {
            // The pattern repeats, so a held note may end before it began.
            if len < 0. {
                len += t.size;
            }
            0.
        } else {
            let under = |c: &&Clip| c.source.is_none() && c.at <= at && c.at + c.len > at;
            let clip = t
                .clips
                .iter()
                .filter(under)
                .find(|c| c.pat == pat)
                .or(t.clips.iter().find(under));
            if let Some(c) = clip {
                pat = c.pat;
                c.at - c.offset
            } else {
                // Nothing plays here yet. Never add notes to a pattern used elsewhere.
                if !t.patterns[pat].is_empty() {
                    t.patterns.push(vec![]);
                    pat = t.patterns.len() - 1;
                }
                let x = (at / 16.).floor() * 16.;
                t.clips.push(Clip::new(x, t.size, pat));
                self.p.bars = self
                    .p
                    .bars
                    .max(((x + t.size) / 16.).ceil() as usize)
                    .min(4096);
                x
            }
        };
        let key = (key as i32 + 12 * self.prefs.octave).clamp(0, 127) as u8;
        let mut n = Note::new((at - base).rem_euclid(t.size.max(1.)), key);
        n.len = len.max(0.25);
        n.vel = vel as f32 / 127.;
        t.patterns[pat].push(n);
        self.changed = true;
    }
}
pub struct Voices {
    active: [Option<(u8, usize, Note, u32, f32)>; 32],
    // The last of a note that had to make room, fading away.
    last: [project::Frame; 32],
    rest: project::Frame,
}
impl Default for Voices {
    fn default() -> Self {
        Self { active: [None; 32], last: [[0.; 2]; 32], rest: [0.; 2] }
    }
}
impl Voices {
    pub fn event(&mut self, (k, v, i): (u8, u8, usize)) {
        for a in self.active.iter_mut().flatten() {
            if a.0 == k {
                a.4 = 0.999;
            }
        }
        if v > 0 {
            let mut n = Note::new(0., k);
            n.vel = v as f32 / 127.;
            let j = self.active.iter().position(|a| a.is_none()).unwrap_or_else(|| {
                // Notes that were let go leave first, then the oldest.
                let age = |a: &Option<(u8, usize, Note, u32, f32)>| a.map_or((true, 0), |a| (a.4 < 1., a.3));
                let j = (0..self.active.len()).max_by_key(|j| age(&self.active[*j])).unwrap_or(0);
                // Its sound fades from where it was instead of stopping at once.
                (0..2).for_each(|s| self.rest[s] += self.last[j][s]);
                j
            });
            self.active[j] = Some((k, i, n, 0, 1.));
        }
    }
    pub fn mix(&mut self, p: &Project, hz: u32, out: &mut project::Frame) {
        for s in 0..2 {
            out[s] += self.rest[s];
            self.rest[s] *= 0.99;
        }
        for (slot, last) in self.active.iter_mut().zip(&mut self.last) {
            if let Some((_, i, n, x, g)) = slot {
                let Some(t) = p.tracks.get(*i) else {
                    *slot = None;
                    continue;
                };
                let y = dsp::voice(t, *n, *x as f32 / hz as f32, 30.);
                *x += 1;
                *last = [0.; 2];
                if !t.mute {
                    for j in 0..2 {
                        last[j] = y[j] * t.level * p.master * *g;
                        out[j] += last[j];
                    }
                }
                if *g < 1. {
                    *g *= 0.996;
                }
                if *x > hz * 30 || *g < 0.001 {
                    *slot = None;
                }
            }
        }
    }
}
impl Default for Inputs {
    fn default() -> Self {
        Self {
            names: vec![],
            live: false,
            click: None,
            held: Default::default(),
            ports: vec![],
            last: None,
            events: std::sync::Arc::new(crossbeam_queue::ArrayQueue::new(512)),
            notes: Default::default(),
            seen: None,
        }
    }
}

#[test]
fn keyboard_messages_keep_controls() {
    assert_eq!(decode(&[0x90, 60, 100]), Some((60, 100)));
    assert_eq!(decode(&[0x93, 60, 0]), Some((60, 0)));
    assert_eq!(decode(&[0x80, 60, 64]), Some((60, 0)));
    assert_eq!(decode(&[0xb0, 64, 127]), Some((CONTROL + 64, 127)));
    assert_eq!(decode(&[0xe0, 0, 64]), Some((BEND, 64)));
    assert_eq!(decode(&[0xb0, 123, 0]), None);
    assert_eq!(decode(&[0xfe]), None);
    assert_eq!(describe(60, 1), "C4");
    assert_eq!(describe(CONTROL + 64, 127), "Pedal down");
}

#[test]
fn recorded_notes_land_in_the_pattern() {
    let mut s = Studio::new(None);
    s.p.tracks = vec![Track::new(Sound::Keys, 0)];
    s.p.tracks[0].patterns[0].clear();
    s.p.tracks[0].clips = vec![Clip::new(16., 16., 0)];
    s.select(0);
    let play = |s: &mut Studio, from: f32, to: f32| {
        s.head = from;
        let _ = s.midi.events.push((60, 100));
        s.midi_tick(&egui::Context::default());
        s.head = to;
        let _ = s.midi.events.push((60, 0));
        s.midi_tick(&egui::Context::default());
    };
    // Playing along without recording writes nothing.
    play(&mut s, 17., 19.);
    assert!(s.p.tracks[0].patterns[0].is_empty());
    s.midi.live = true;
    s.prefs.octave = 1;
    play(&mut s, 17.2, 19.2);
    s.prefs.fix_timing = 3;
    play(&mut s, 20.2, 21.2);
    let at = |s: &Studio, p: usize| -> Vec<_> {
        let list = &s.p.tracks[0].patterns[p];
        list.iter().map(|n| (n.at, n.key)).collect()
    };
    let first = at(&s, 0);
    assert!((first[0].0 - 1.2).abs() < 0.001 && first[1] == (4., 72));
    assert!((s.p.tracks[0].patterns[0][0].len - 2.).abs() < 0.001);
    // Past the last clip a new pattern begins, and the old one stays as it was.
    play(&mut s, 40., 41.);
    assert_eq!(at(&s, 0).len(), 2);
    assert_eq!(at(&s, 1), [(8., 72)]);
    let c = &s.p.tracks[0].clips[1];
    assert_eq!((c.at, c.pat), (32., 1));
    s.pattern_mode = true;
    s.select(0);
    play(&mut s, 15., 1.);
    assert_eq!(s.p.tracks[0].patterns[0][2].len, 2.);
}
#[test]
fn record_button_takes_only_notes() {
    let mut s = Studio::new(None);
    s.prefs.rec_mode = 1;
    s.prefs.click = true;
    s.record();
    assert!(s.recording() && !s.taping());
    assert_eq!(s.p.tracks.len(), 1, "an instrument appears, but no audio take");
    assert!(s.a.as_ref().unwrap().state.metro.load(Relaxed));
    s.record();
    assert!(!s.recording() && !s.playing());
    assert!(!s.a.as_ref().unwrap().state.metro.load(Relaxed));
}

#[test]
fn recording_goes_on_past_the_last_bar() {
    let mut s = Studio::new(None);
    s.p = Project::blank();
    s.p.tracks = vec![Track::new(Sound::Keys, 0)];
    s.a = Some(Audio::configured(&s.p, 4, "", "", 0).unwrap());
    let end = s.p.bars as f32 * 16.;
    let mut go = |record: bool| {
        s.seek(end - 1.);
        if record { s.begin_notes() } else { s.play() }
        std::thread::sleep(Duration::from_millis(700));
        let a = s.a.as_ref().unwrap();
        let at = a.state.pos.load(Relaxed) as f32 * s.p.bpm / (15. * a.hz as f32);
        let on = (s.playing(), at > end);
        s.stop();
        on
    };
    assert_eq!(go(true), (true, true));
    // Without recording it ends where the song does.
    assert_eq!(go(false), (false, false));
}
