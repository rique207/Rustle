// Consolidate, as FL Studio does it: the selected clips become one audio clip on a track of
// its own, with the effects of their tracks but without the master. The old clips stay muted.
use super::*;
use crate::engine::Engine;
use crate::project::Frame;
use std::sync::Arc;
use crate::moves::Spot;
use crate::ui::StudioButton as _;
use egui::*;
use egui_phosphor::regular as icon;

pub struct Bounce {
    rx: Receiver<Result<Vec<Frame>>>,
    pub clips: Vec<(usize, Clip)>,
    at: f32,
    hz: u32,
    // Progress, where a value above one means that the user wants to stop.
    done: Arc<std::sync::atomic::AtomicU32>,
}
// Room above full scale, because the engine limits what it gives back.
const ROOM: f32 = 16.;
const TAIL: f32 = 8.;
const QUIET: f32 = 0.0001;

fn render(
    mut p: Project,
    ids: &[(usize, usize)],
    (lo, hi): (f32, f32),
    hz: u32,
    step: impl Fn(f32) -> Result<()>,
) -> Result<Vec<Frame>> {
    for (i, t) in p.tracks.iter_mut().enumerate() {
        t.solo = false;
        for (j, c) in t.clips.iter_mut().enumerate() {
            c.muted |= !ids.contains(&(i, j));
        }
    }
    p.bus = Project::demo().bus;
    p.bus.bypass = true;
    p.master = 1. / ROOM;
    // Plug-ins that no clip goes through stay out, because each one takes time to start.
    let mut used: Vec<bool> = p.tracks.iter().map(|t| t.clips.iter().any(|c| !c.muted)).collect();
    while let Some(next) = (0..used.len())
        .filter(|&i| used[i])
        .flat_map(|i| p.tracks[i].routing.edges().map(|e| e.0))
        .find(|&i| used.get(i) == Some(&false))
    {
        used[next] = true;
    }
    for (t, _) in p.tracks.iter_mut().zip(used).filter(|u| !u.1) {
        t.inserts.clear();
        t.instrument = None;
    }
    let mut e = Engine::new(&p.offline_told(hz, false, &|_| step(0.))?, hz);
    let spot = |x: f32| (x as f64 * 15. * hz as f64 / p.bpm as f64).round() as u64;
    let lag = e.latency as u64;
    let (a, b) = (spot(lo) + lag, spot(hi) + lag);
    // Filters and smoothed values settle before the first clip.
    for i in a.saturating_sub(lag + hz as u64 / 2)..a {
        e.frame(i, false);
    }
    let limit = b + (TAIL * hz as f32) as u64;
    let mut out: Vec<Frame> = Vec::with_capacity((b - a) as usize);
    let (mut peak, mut last) = (0f32, b);
    for i in a..limit {
        if (i - a) % 8192 == 0 {
            step(((i - a) as f32 / (b - a) as f32).min(0.99))?;
        }
        let f = e.frame(i, false).map(|v| v * ROOM);
        if f.iter().any(|v| !v.is_finite()) {
            return Err("Invalid audio. Check the effects of these clips.".into());
        }
        let loud = f[0].abs().max(f[1].abs());
        peak = peak.max(loud);
        out.push(f);
        // Echoes ring out after the last clip.
        if loud > QUIET {
            last = last.max(i + 1);
        } else if i > b && i > last + hz as u64 / 2 {
            break;
        }
    }
    if peak == 0. {
        return Err("These clips make no sound. Check mute and volume.".into());
    }
    let len = (last - a) as usize;
    out.truncate(len);
    if last == limit {
        let fade = (hz as usize / 4).min(len);
        for k in 0..fade {
            let g = k as f32 / fade as f32;
            out[len - 1 - k] = out[len - 1 - k].map(|v| v * g);
        }
    }
    Ok(out)
}
impl Studio {
    // The marked clips, or the one that is selected.
    pub fn chosen_clips(&self) -> Vec<(usize, usize)> {
        let there = |v: &(usize, usize)| self.p.tracks.get(v.0).is_some_and(|t| v.1 < t.clips.len());
        let mut ids: Vec<_> = self.nav.selected.iter().copied().filter(there).collect();
        if ids.is_empty() {
            ids.extend(self.clip.map(|j| (self.sel, j)).filter(there));
        }
        ids
    }
    pub fn consolidate(&mut self, from_start: bool) {
        if self.bounce.is_some() || self.recording() {
            return;
        }
        let mut ids = self.chosen_clips();
        ids.retain(|&(i, j)| !self.p.tracks[i].clips[j].muted);
        if ids.is_empty() {
            self.notice = Some("Select the clips to consolidate first. Hold Ctrl and drag over them.".into());
            return;
        }
        if let Err(e) = self.p.capture() {
            self.notice = Some(e);
            return;
        }
        let clips: Vec<(usize, Clip)> = ids.iter().map(|&(i, j)| (i, self.p.tracks[i].clips[j].clone())).collect();
        let first = clips.iter().map(|c| c.1.at).fold(f32::MAX, f32::min);
        let hi = clips.iter().map(|c| c.1.at + c.1.len).fold(0., f32::max);
        let lo = if from_start { 0. } else { first };
        let hz = self.a.as_ref().map_or(48000, |a| a.hz);
        let (tx, rx) = channel();
        let done = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let (p, progress) = (self.p.clone(), done.clone());
        std::thread::spawn(move || {
            let step = |v: f32| {
                if f32::from_bits(progress.load(Relaxed)) > 1. {
                    return Err(String::new());
                }
                // A request to stop that comes in between wins.
                let old = progress.load(Relaxed);
                let _ = progress.compare_exchange(old, v.to_bits(), Relaxed, Relaxed);
                Ok(())
            };
            let _ = tx.send(render(p, &ids, (lo, hi), hz, step));
        });
        self.bounce = Some(Bounce { rx, clips, at: lo, hz, done });
        self.status = "Consolidating…".into();
    }
    pub fn poll_bounce(&mut self, ctx: &Context) {
        let Some(b) = &self.bounce else { return };
        let r = match b.rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(60));
                return;
            }
            Err(_) => Err("Consolidating was interrupted".into()),
        };
        // A take in progress needs its tracks where they are.
        let b = self.bounce.take().unwrap();
        match r {
            Ok(audio) => self.place_bounce(b, audio),
            Err(e) if e.is_empty() => self.status = "Consolidating cancelled".into(),
            Err(e) => {
                self.status = "Could not consolidate".into();
                self.notice = Some(e);
            }
        }
    }
    fn place_bounce(&mut self, b: Bounce, audio: Vec<Frame>) {
        let n = self.p.tracks.len();
        let mut from: Vec<usize> = b.clips.iter().map(|c| c.0).filter(|&i| i < n).collect();
        from.dedup();
        for (i, c) in &b.clips {
            // The song may have been edited in the meantime.
            let same = |o: &&mut Clip| (o.at, o.len, o.offset, o.pat) == (c.at, c.len, c.offset, c.pat) && !o.muted;
            if let Some(o) = self.p.tracks.get_mut(*i).and_then(|t| t.clips.iter_mut().find(same)) {
                o.muted = true;
            }
        }
        let name = match from[..] {
            [i] => format!("{} consolidated", self.p.tracks[i].name),
            _ => "Consolidated".into(),
        };
        let mut t = Track::sample(name, audio, b.hz, self.p.bpm, b.at);
        t.level = 1.;
        t.solo = self.p.tracks.iter().any(|t| t.solo);
        if let Some(&i) = from.first() {
            t.color = self.p.tracks[i].color;
        }
        self.nav.selected.clear();
        self.push(t);
        if let Some(&i) = from.last() {
            let root = self.p.root(i);
            self.place_track(n, Spot::After(root));
        }
        self.clip = Some(0);
        self.changed = true;
        self.status = "Consolidated  ·  The old clips are muted below the new one".into();
    }
    // Shown in the toolbar while it has something to offer.
    pub fn bounce_button(&mut self, ui: &mut Ui) {
        if let Some(b) = &self.bounce {
            let v = f32::from_bits(b.done.load(Relaxed)).min(1.);
            let text = format!("Consolidating {:.0}%  {}", v * 100., icon::X);
            if ui.key_button(text).on_hover_text("Click to cancel").clicked() {
                b.done.store(2f32.to_bits(), Relaxed);
            }
        } else if self.nav.selected.len() > 1 && !self.recording() {
            let text = format!("{}  Consolidate", icon::ARROWS_IN_LINE_HORIZONTAL);
            let hint = "Make one audio clip of the selected clips, with the effects of their tracks\nThe old clips stay, muted  ·  Ctrl+Alt+C";
            if ui.key_button(text).on_hover_text(hint).clicked() {
                self.consolidate(false);
            }
        }
    }
    pub fn bounce_menu(&mut self, ui: &mut Ui) {
        let ready = self.bounce.is_none() && !self.chosen_clips().is_empty();
        for (k, text) in ["Consolidate selected clips   Ctrl+Alt+C", "Consolidate from song start   Ctrl+Alt+Shift+C"].iter().enumerate() {
            ui.add_enabled_ui(ready, |ui| {
                if ui.key_button(*text).clicked() {
                    self.consolidate(k == 1);
                    ui.close_menu();
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sine(at: f32, f: f32, secs: f32) -> Track {
        let a = (0..(48000. * secs) as usize).map(|i| [(i as f32 * f).sin() * 0.7, (i as f32 * f * 1.5).cos() * 0.6]).collect();
        Track::sample("Take".into(), a, 48000, 120., at)
    }
    fn hear(p: &Project, from: f32, to: f32) -> Vec<Frame> {
        let mut e = Engine::new(&p.offline(48000).unwrap(), 48000);
        let (a, b) = ((from * 6000.) as u64, (to * 6000.) as u64);
        let lag = e.latency as u64;
        (a + lag..b + lag).map(|i| e.frame(i, false)).collect()
    }
    fn wait(s: &mut Studio) {
        let ctx = Context::default();
        let start = Instant::now();
        while s.bounce.is_some() {
            assert!(start.elapsed().as_secs() < 30);
            s.poll_bounce(&ctx);
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    #[test]
    fn consolidated_clips_sound_the_same() {
        let mut s = Studio::new(None);
        s.a = None;
        (s.p.bars, s.p.bpm) = (8, 120.);
        s.p.tracks = vec![sine(16., 0.03, 2.), sine(24., 0.05, 1.), sine(0., 0.02, 1.)];
        s.p.tracks[0].level = 0.4;
        s.p.tracks[0].pan = -0.3;
        s.p.tracks[1].level = 0.6;
        s.p.tracks[1].inserts.push(crate::native::Kind::Eq.insert());
        s.p.tracks[2].inserts.push(crate::native::Kind::Delay.insert());
        let mut second = Clip::new(40., 8., 0);
        (second.gain, second.fade) = (0.5, 2.);
        s.p.tracks[0].clips.push(second);
        s.p.master = 0.8;
        let before = hear(&s.p, 8., 100.);
        s.nav.selected = [(0, 0), (0, 1), (1, 0)].into();
        s.consolidate(false);
        wait(&mut s);
        assert!(s.notice.is_none(), "{:?}", s.notice);
        assert_eq!(s.p.tracks.len(), 4);
        // It comes after the last track that it was made from.
        let t = &s.p.tracks[2];
        assert!(t.name.contains("onsolidated") && t.sound == Sound::Sample);
        assert_eq!((t.clips.len(), t.clips[0].at), (1, 16.));
        assert!((t.clips[0].len - 32.).abs() < 0.1);
        assert!(s.p.tracks[0].clips.iter().chain(&s.p.tracks[1].clips).all(|c| c.muted));
        assert!(!s.p.tracks[3].clips[0].muted);
        let after = hear(&s.p, 8., 100.);
        let off = before.iter().zip(&after).map(|(a, b)| (a[0] - b[0]).abs().max((a[1] - b[1]).abs())).fold(0., f32::max);
        println!("largest difference {off}");
        assert!(off < 0.0001);
        s.p.validate().unwrap();

        // From the start of the song, and nothing at all.
        s.nav.selected = [(3, 0)].into();
        s.p.tracks[3].clips[0].at = 8.;
        s.consolidate(true);
        wait(&mut s);
        assert_eq!(s.p.tracks[4].clips[0].at, 0.);
        assert!(s.p.tracks[4].clips[0].len > 20., "the echo rings out");
        s.nav.selected = [(3, 0)].into();
        s.consolidate(false);
        assert!(s.bounce.is_none() && s.notice.is_some());
    }
}
