use super::*;
use midir::{MidiInput, MidiInputConnection};
pub struct Inputs {
    pub names: Vec<String>,
    pub record: bool,
    ports: Vec<MidiInputConnection<()>>,
    last: Option<Instant>,
    events: std::sync::Arc<crossbeam_queue::ArrayQueue<(u8, u8)>>,
    pub notes: std::collections::BTreeMap<u8, (usize, usize, f32, u8)>,
}
impl Inputs {
    fn scan(&mut self) {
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
            if let Ok(input) = MidiInput::new("Rustle") {
                if let Ok(conn) = input.connect(
                    &port,
                    "Rustle",
                    move |_, msg, _| {
                        if msg.len() >= 3 && matches!(msg[0] & 240, 128 | 144) {
                            q.force_push((
                                msg[1] & 127,
                                if msg[0] & 240 == 144 { msg[2] & 127 } else { 0 },
                            ));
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
    pub fn midi_tick(&mut self) {
        if cfg!(test) {
            return;
        }
        self.midi.scan();
        while let Some((key, vel)) = self.midi.events.pop() {
            if let Some(a) = &self.a {
                a.notes.force_push((key, vel, self.sel));
            }
            if vel != 0 {
                if self.midi.record && self.playing() {
                    self.midi
                        .notes
                        .insert(key, (self.sel, self.pat, self.head, vel));
                }
            } else {
                self.finish_note(key);
            }
        }
        if !self.playing() {
            while let Some((&k, _)) = self.midi.notes.first_key_value() {
                self.finish_note(k);
            }
        }
    }
    fn finish_note(&mut self, key: u8) {
        let Some((i, pat, at, vel)) = self.midi.notes.remove(&key) else {
            return;
        };
        let Some(t) = self.p.tracks.get_mut(i) else {
            return;
        };
        if t.sound == Sound::Sample || pat >= t.patterns.len() {
            return;
        }
        let base = t
            .clips
            .iter()
            .find(|c| c.pat == pat && c.at <= at && c.at + c.len > at)
            .map(|c| c.at - c.offset)
            .unwrap_or_else(|| {
                let x = (at / 16.).floor() * 16.;
                t.clips.push(Clip::new(x, 16., pat));
                x
            });
        let mut n = Note::new(at - base, key);
        n.len = (self.head - at).max(0.25);
        n.vel = vel as f32 / 127.;
        t.patterns[pat].push(n);
        self.changed = true;
    }
}
pub struct Voices {
    active: [Option<(u8, usize, Note, u32, f32)>; 24],
}
impl Default for Voices {
    fn default() -> Self {
        Self { active: [None; 24] }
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
            let j = self.active.iter().position(|a| a.is_none()).unwrap_or(0);
            self.active[j] = Some((k, i, n, 0, 1.));
        }
    }
    pub fn mix(&mut self, p: &Project, hz: u32, out: &mut project::Frame) {
        for slot in &mut self.active {
            if let Some((_, i, n, x, g)) = slot {
                let Some(t) = p.tracks.get(*i) else {
                    *slot = None;
                    continue;
                };
                let y = dsp::voice(t, *n, *x as f32 / hz as f32, 30.);
                *x += 1;
                if !t.mute {
                    for j in 0..2 {
                        out[j] = (out[j] + y[j] * t.level * p.master * *g).clamp(-1., 1.);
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
            record: false,
            ports: vec![],
            last: None,
            events: std::sync::Arc::new(crossbeam_queue::ArrayQueue::new(512)),
            notes: Default::default(),
        }
    }
}
