use super::*;
use crate::ui::StudioButton as _;
use egui::*;
use egui_phosphor::regular as icon;
use std::collections::BTreeSet;

const GAP: f32 = 0.002;
const GREEN: Color32 = Color32::from_rgb(82, 214, 154);
const SCALES: [(&str, &[i32]); 7] = [
    ("All notes", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
    ("Major", &[0, 2, 4, 5, 7, 9, 11]),
    ("Minor", &[0, 2, 3, 5, 7, 8, 10]),
    ("Harmonic minor", &[0, 2, 3, 5, 7, 8, 11]),
    ("Pentatonic major", &[0, 2, 4, 7, 9]),
    ("Pentatonic minor", &[0, 3, 5, 7, 10]),
    ("Blues", &[0, 3, 5, 6, 7, 10]),
];
const NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];
fn name(k: i32) -> String {
    format!("{}{}", NAMES[k.rem_euclid(12) as usize], k.div_euclid(12) - 1)
}
// One sung note: what was recorded and what was asked of it.
#[derive(Clone)]
struct Tone {
    a: f32,
    b: f32,
    key: f32,
    // Time, detected pitch and loudness.
    line: Vec<[f32; 3]>,
    shift: f32,
    center: f32,
    vary: f32,
    glide: f32,
}
impl Tone {
    fn new(line: Vec<[f32; 3]>, step: f32) -> Self {
        let mut keys: Vec<f32> = line.iter().map(|p| p[1]).collect();
        keys.sort_by(f32::total_cmp);
        Self {
            a: line[0][0],
            b: line[line.len() - 1][0] + step,
            key: keys[keys.len() / 2],
            line,
            shift: 0.,
            center: 0.,
            vary: 1.,
            glide: 0.3,
        }
    }
    fn edited(&self) -> bool {
        self.shift != 0. || self.center != 0. || self.vary != 1.
    }
    fn reset(&mut self) {
        (self.shift, self.center, self.vary, self.glide) = (0., 0., 1., 0.3);
    }
    fn move_by(&mut self, semitones: f32) {
        if (self.shift + semitones).abs() <= 12.5 {
            self.shift += semitones;
        }
    }
    fn target(&self, scale: Scale) -> f32 {
        let raw = self.key + self.shift;
        raw + self.center * (scale.near(raw) - raw)
    }
    fn sung(&self, x: f32) -> f32 {
        let k = self.line.partition_point(|p| p[0] <= x);
        let (l, r) = (
            self.line[k.saturating_sub(1)],
            self.line[k.min(self.line.len() - 1)],
        );
        if r[0] <= l[0] {
            return l[1];
        }
        l[1] + (r[1] - l[1]) * ((x - l[0]) / (r[0] - l[0])).clamp(0., 1.)
    }
    // How far the audio moves at one moment, in semitones.
    fn delta(&self, x: f32, scale: Scale) -> f32 {
        self.target(scale) - self.key + (self.sung(x) - self.key) * (self.vary - 1.)
    }
    fn slide(&self) -> f32 {
        self.glide.min((self.b - self.a) * 0.7)
    }
    fn split(&self, x: f32, step: f32) -> Option<(Self, Self)> {
        let k = self.line.partition_point(|p| p[0] < x);
        if k < 3 || self.line.len() - k < 3 {
            return None;
        }
        let half = |line: &[[f32; 3]]| Self {
            shift: self.shift,
            center: self.center,
            vary: self.vary,
            glide: self.glide,
            ..Self::new(line.to_vec(), step)
        };
        let (mut l, mut r) = (half(&self.line[..k]), half(&self.line[k..]));
        l.b = r.a;
        r.b = self.b;
        Some((l, r))
    }
}
#[derive(Clone, Copy, PartialEq)]
struct Scale {
    root: i32,
    kind: usize,
}
impl Scale {
    fn has(self, k: i32) -> bool {
        SCALES[self.kind].1.contains(&(k - self.root).rem_euclid(12))
    }
    fn near(self, key: f32) -> f32 {
        let c = key.round() as i32;
        (c - 6..=c + 6)
            .filter(|k| self.has(*k))
            .map(|k| k as f32)
            .min_by(|a, b| (a - key).abs().total_cmp(&(b - key).abs()))
            .unwrap_or(key.round())
    }
}
enum Drag {
    // The grabbed note and where every selected one started.
    Move(usize, Vec<(usize, f32)>),
    Box(Pos2),
}
// The title of the song that only holds the clip of the pitch editor.
pub const ALONE: &str = "\u{1}alone";
pub struct Pitch {
    pub track: usize,
    clip: Clip,
    player: Option<Audio>,
    pub original: bool,
    repeat: bool,
    cue: f32,
    // Where the menu was opened.
    spot: f32,
    rx: Receiver<Vec<Tone>>,
    tones: Option<Vec<Tone>>,
    picked: BTreeSet<usize>,
    drag: Option<Drag>,
    scale: Scale,
    // Pixels per step and per semitone. Zero fits the clip.
    zoom: Vec2,
    // Time and pitch at the top left corner.
    view: Vec2,
    // The lane as last written, to notice an undo.
    seen: Option<Vec<[f32; 2]>>,
}
// The stretch of the recording from `from` to `to`, cut into notes.
fn analyze(voice: &crate::sung::Voice, hz: u32, from: usize, to: usize, at: f32, bpm: f32) -> Vec<Tone> {
    let step = bpm / 1500.;
    let hop = hz as f64 / 100.;
    let found: Vec<Option<[f32; 3]>> = (0..(to.saturating_sub(from) as f64 / hop) as usize)
        .map(|n| {
            let k = ((from as f64 + n as f64 * hop) * crate::sung::RATE as f64 / hz as f64).round() as usize;
            let [f, loud] = *voice.line.get(k)?;
            (f > 0.).then(|| [at + n as f32 * step, 69. + 12. * (f / 440.).log2(), loud])
        })
        .collect();
    // Lone octave slips disappear.
    let clean: Vec<_> = (0..found.len())
        .map(|i| {
            let p = found[i]?;
            let mut near: Vec<f32> = found[i.saturating_sub(2)..(i + 3).min(found.len())]
                .iter()
                .flatten()
                .map(|p| p[1])
                .collect();
            near.sort_by(f32::total_cmp);
            Some([p[0], near[near.len() / 2], p[2]])
        })
        .collect();
    // The slow movement, without vibrato, decides where a note ends.
    let slow = |i: usize| {
        let mut near: Vec<f32> = clean[i.saturating_sub(8)..(i + 9).min(clean.len())]
            .iter()
            .flatten()
            .map(|p| p[1])
            .collect();
        near.sort_by(f32::total_cmp);
        near[near.len() / 2]
    };
    let mut tones = vec![];
    let mut line: Vec<[f32; 3]> = vec![];
    let mut held: Vec<f32> = vec![];
    let mut away = 0;
    let mut quiet = 0;
    let mut close = |line: &mut Vec<[f32; 3]>| {
        if line.len() >= 6 {
            tones.push(Tone::new(std::mem::take(line), step));
        }
        line.clear();
    };
    for i in 0..clean.len() {
        let Some(p) = clean[i] else {
            quiet += 1;
            if quiet == 4 {
                close(&mut line);
                held.clear();
                away = 0;
            }
            continue;
        };
        quiet = 0;
        let now = slow(i);
        if !held.is_empty() {
            let mean = held.iter().sum::<f32>() / held.len() as f32;
            away = if (now - mean).abs() > 0.6 { away + 1 } else { 0 };
        }
        line.push(p);
        if away == 0 {
            held.push(now);
        } else if away >= 6 {
            let rest = line.split_off(line.len() - away);
            close(&mut line);
            line = rest;
            held = vec![now];
            away = 0;
        }
    }
    close(&mut line);
    // Notes that touch share one border.
    for i in 1..tones.len() {
        if tones[i].a - tones[i - 1].b < step * 3. {
            tones[i - 1].b = tones[i].a;
        }
    }
    tones
}
// Reads earlier edits back from the automation lane.
fn recall(tones: &mut Vec<Tone>, pts: &[[f32; 2]], base: f32, step: f32) {
    if pts.len() < 2 {
        tones.iter_mut().for_each(Tone::reset);
        return;
    }
    let cuts: Vec<f32> = pts
        .windows(3)
        .filter(|w| w[1][0] - w[0][0] < GAP * 1.6 && w[2][0] - w[1][0] >= GAP * 1.6)
        .map(|w| w[1][0])
        .collect();
    for x in cuts {
        if let Some(i) = tones
            .iter()
            .position(|t| x > t.a + step * 2.5 && x < t.b - step * 2.5)
        {
            if let Some((l, r)) = tones[i].split(x - step * 0.1, step) {
                tones.splice(i..=i, [l, r]);
            }
        }
    }
    for t in tones {
        t.reset();
        let inside = |x: f32| x > t.a + GAP * 0.5 && x < t.b - GAP * 3.;
        let first = pts.iter().find(|p| inside(p[0])).map(|p| p[0] - t.a);
        let from = first.filter(|x| *x < (t.b - t.a) * 0.75).unwrap_or(0.);
        let list: Vec<[f32; 2]> = t
            .line
            .iter()
            .filter(|p| p[0] >= t.a + from && p[0] < t.b - GAP * 4.)
            .filter(|p| !project::outside_clip(pts, p[0]))
            .map(|p| [p[1] - t.key, level(pts, p[0]) - base])
            .collect();
        if list.is_empty() {
            continue;
        }
        let n = list.len() as f32;
        let mean = |k: usize| list.iter().map(|p| p[k]).sum::<f32>() / n;
        let (mx, my) = (mean(0), mean(1));
        let sum = |f: &dyn Fn(&[f32; 2]) -> f32| list.iter().map(f).sum::<f32>();
        let xx = sum(&|p| (p[0] - mx).powi(2));
        let slope = if xx / n > 1e-5 {
            sum(&|p| (p[0] - mx) * (p[1] - my)) / xx
        } else {
            0.
        };
        if slope.abs() > 0.02 {
            t.vary = (1. + slope).clamp(0., 2.);
        }
        let moved = my - slope * mx;
        if moved.abs() > 0.015 {
            let e = t.key.round() - t.key;
            let whole = (moved - e * 0.5).round();
            let part = if e.abs() > 0.01 { (moved - whole) / e } else { 0. };
            if (-0.03..=1.03).contains(&part) && (moved - whole - part * e).abs() < 0.02 {
                (t.shift, t.center) = (whole, part.clamp(0., 1.));
            } else {
                t.shift = moved;
            }
        }
        if t.edited() && from > 0. {
            t.glide = from;
        }
    }
}
fn at(pts: &[[f32; 2]], x: f32) -> f32 {
    let k = pts.partition_point(|p| p[0] <= x);
    let (Some(l), Some(r)) = (pts.get(k.saturating_sub(1)), pts.get(k.min(pts.len().max(1) - 1)))
    else {
        return 0.5;
    };
    if r[0] <= l[0] {
        return l[1];
    }
    l[1] + (r[1] - l[1]) * (x - l[0]) / (r[0] - l[0])
}
fn level(pts: &[[f32; 2]], x: f32) -> f32 {
    at(pts, x) * 48. - 24.
}
impl Pitch {
    pub fn new(track: usize, c: &Clip, t: &Track, bpm: f32) -> Self {
        let (tx, rx) = channel();
        let (source, hz, at) = (t.clone(), t.hz, c.at);
        let size = t.audio.len();
        let start = (c.offset * 15. / bpm * hz as f32 + t.start * size as f32) as usize;
        let end = start.saturating_add((c.len * 15. / bpm * hz as f32) as usize).min(size);
        std::thread::spawn(move || {
            let _ = tx.send(analyze(source.sung(), hz, start, end, at, bpm));
        });
        Self {
            track,
            clip: c.clone(),
            player: None,
            original: false,
            repeat: true,
            cue: c.at,
            spot: c.at,
            rx,
            tones: None,
            picked: Default::default(),
            drag: None,
            scale: Scale { root: 0, kind: 0 },
            zoom: Vec2::ZERO,
            view: Vec2::ZERO,
            seen: None,
        }
    }
    pub fn active(&self) -> bool {
        self.player
            .as_ref()
            .is_some_and(|p| p.state.run.load(Relaxed))
    }
    pub fn silence(&mut self) {
        self.player = None;
    }
    fn solo(&self, project: &Project) -> Project {
        let mut p = Project::blank();
        p.bpm = project.bpm;
        p.master = 0.82;
        p.title = ALONE.into();
        let parent = &project.tracks[self.track];
        let source = self.clip.source.as_deref().unwrap_or(parent);
        let mut t = source.clone();
        t.level = 1.;
        t.pan = 0.;
        t.mute = false;
        t.solo = false;
        t.bypass = true;
        t.inserts.clear();
        t.routing = Default::default();
        t.auto.clear();
        t.native = Default::default();
        t.pitch = if self.original { 0. } else { parent.pitch };
        if !self.original {
            t.native.lanes = parent
                .native
                .lanes
                .iter()
                .filter(|v| v.0 == "Pitch")
                .cloned()
                .collect();
        }
        let mut clip = self.clip.clone();
        clip.source = None;
        clip.muted = false;
        t.patterns = vec![parent.patterns.get(clip.pat).cloned().unwrap_or_default()];
        clip.pat = 0;
        p.bars = ((clip.at + clip.len) / 16.).ceil().max(1.) as usize;
        t.clips = vec![clip];
        p.tracks.push(t);
        p
    }
    pub fn start(&mut self, p: &Project, output: &str, driver:usize) -> project::Result<()> {
        // Headphones that are switched off. The song plays through the output of Windows then, and
        // so does this.
        let solo = self.solo(p);
        let a = Audio::configured(&solo, driver, output, "", 0).or_else(|e| Audio::configured(&solo, 0, "", "", 0).map_err(|_| e))?;
        let step = 15. * a.hz as f32 / p.bpm;
        a.state.seek.store((self.cue * step) as u64 + 1, Relaxed);
        a.state
            .range_start
            .store((self.clip.at * step) as u64, Relaxed);
        a.state
            .range_end
            .store(((self.clip.at + self.clip.len) * step) as u64, Relaxed);
        a.state.single.store(!self.repeat, Relaxed);
        a.state.run.store(true, Relaxed);
        self.player = Some(a);
        Ok(())
    }
    pub fn refresh(&mut self, p: &Project) {
        if self.active() {
            let solo = self.solo(p);
            if let Some(a) = &mut self.player {
                a.sync(&solo);
            }
        }
    }
    // Turns the notes into the Pitch automation of this clip. The rest of the lane stays.
    fn write(&mut self, t: &mut Track) {
        let Some(tones) = &self.tones else { return };
        let (from, to) = (self.clip.at, self.clip.at + self.clip.len);
        let (base, scale) = (t.pitch, self.scale);
        let lanes = &mut t.native.lanes;
        let id = lanes.iter().position(|v| v.0 == "Pitch").unwrap_or_else(|| {
            lanes.push(("Pitch".into(), -24., 24., vec![]));
            lanes.len() - 1
        });
        let old = std::mem::take(&mut lanes[id].3);
        let flat = |v: f32| ((v + 24.) / 48.).clamp(0., 1.);
        let mut out: Vec<[f32; 2]> = vec![];
        if tones.iter().any(Tone::edited) {
            out.push([from, flat(base)]);
            let mut before: Option<&Tone> = None;
            for t in tones {
                let joined = before.filter(|p| t.a - p.b < 0.05);
                let last = joined.map(|p| p.delta(p.b, scale));
                let slide = if last.is_some() { t.slide() } else { 0. };
                let mut add = |x: f32, v: f32| out.push([x, flat(base + v)]);
                add(t.a - GAP, last.unwrap_or(t.delta(t.a, scale)));
                add(t.a, last.filter(|_| slide > 0.).unwrap_or(t.delta(t.a, scale)));
                if slide > 0. {
                    add(t.a + slide, t.delta(t.a + slide, scale));
                }
                if t.vary != 1. {
                    for p in &t.line {
                        if p[0] > t.a + slide + 0.01 && p[0] < t.b - 0.02 {
                            add(p[0], t.delta(p[0], scale));
                        }
                    }
                }
                add(t.b - GAP * 2., t.delta(t.b, scale));
                before = Some(t);
            }
            out.push([to, flat(base)]);
            out.retain(|p| p[0] >= from && p[0] <= to);
        }
        lanes[id].3 = splice(&old, from, to, out);
        if lanes[id].3.is_empty() {
            lanes.remove(id);
        }
        self.seen = Some(lane(t));
    }
    fn step(&self, bpm: f32) -> f32 {
        bpm / 1500.
    }
    pub fn show(
        &mut self,
        ctx: &Context,
        t: &mut Track,
        bpm: f32,
        busy: bool,
    ) -> (bool, bool, bool) {
        if self.tones.is_none() {
            self.tones = self.rx.try_recv().ok();
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        let step = self.step(bpm);
        if self.drag.is_none() {
            let now = lane(t);
            if self.seen.as_ref() != Some(&now) {
                if let Some(tones) = &mut self.tones {
                    let count = tones.len();
                    recall(tones, &now, t.pitch, step);
                    if count != tones.len() {
                        self.picked.clear();
                    }
                    self.seen = Some(now);
                }
            }
        }
        if !self.active() {
            self.silence();
        }
        let mut open = true;
        let mut changed = false;
        let mut toggle =
            !busy && !ctx.wants_keyboard_input() && ctx.input(|v| v.key_pressed(Key::Space));
        let active = self.active();
        let head = self.player.as_ref().map_or(self.cue, |a| {
            a.state.pos.load(Relaxed) as f32 * bpm / (15. * a.hz as f32)
        });
        if active {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        let screen = ctx.screen_rect().size();
        let accent = ui::PAL[0];
        crate::dialogs::Sheet::new("vocal-tuning", icon::MICROPHONE_STAGE, "Pitch editor")
            .note(crate::lang::own(&t.name))
            .width(1240f32.min(screen.x - 60.))
            .show(ctx, accent, &mut open, |ui| {
                toggle |= self.toolbar(ui, busy, active, head, bpm);
                ui.add_space(4.);
                let Some(count) = self.tones.as_ref().map(Vec::len) else {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Listening to the clip…");
                    });
                    return;
                };
                if count == 0 {
                    ui.label("No sung notes were found. Choose a clip with a single, dry voice.");
                    return;
                }
                let height = (screen.y * 0.74 - 190.).clamp(180., 640.);
                changed |= self.grid(ui, height, head, active, step);
                ui.add_space(4.);
                changed |= self.controls(ui, step);
            });
        if changed {
            self.write(t);
        }
        (open, changed, toggle)
    }
    fn toolbar(&mut self, ui: &mut Ui, busy: bool, active: bool, head: f32, bpm: f32) -> bool {
        let accent = ui::PAL[0];
        let mut toggle = false;
        ui.horizontal(|ui| {
            let (glyph, word) = if active { (icon::STOP, "Stop") } else { (icon::PLAY, "Play") };
            let play = Button::new(RichText::new(format!("{glyph}  {word}")).strong().color(Color32::BLACK))
                .fill(accent)
                .min_size(vec2(92., 32.));
            toggle = ui
                .enabled_button(!busy, play)
                .on_hover_text("Space  ·  Plays only this clip")
                .clicked();
            if ui.tab_button(self.repeat, icon::REPEAT).on_hover_text("Loop").clicked() {
                self.repeat = !self.repeat;
                if let Some(a) = &self.player {
                    a.state.single.store(!self.repeat, Relaxed);
                }
            }
            ui.add_space(10.);
            let on = usize::from(!self.original);
            if let Some(k) = crate::export::segments(ui, &["Original", "Tuned"], on, 190., accent) {
                self.original = k == 0;
            }
            ui.add_space(10.);
            ui.label("Key");
            ComboBox::from_id_salt("pitch-root")
                .width(52.)
                .selected_text(NAMES[self.scale.root as usize])
                .show_ui(ui, |ui| {
                    for (i, n) in NAMES.iter().enumerate() {
                        ui.choice(&mut self.scale.root, i as i32, *n);
                    }
                });
            ComboBox::from_id_salt("pitch-scale")
                .width(130.)
                .selected_text(SCALES[self.scale.kind].0)
                .show_ui(ui, |ui| {
                    for (i, s) in SCALES.iter().enumerate() {
                        ui.choice(&mut self.scale.kind, i, s.0);
                    }
                });
            if ui
                .key_button(icon::MAGIC_WAND)
                .on_hover_text("Finds the key from what is sung")
                .clicked()
            {
                if let Some(s) = self.tones.as_deref().and_then(guess) {
                    self.scale = s;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .key_button(icon::ARROWS_OUT_LINE_HORIZONTAL)
                    .on_hover_text("Fits the whole clip in the window")
                    .clicked()
                {
                    self.zoom = Vec2::ZERO;
                }
                if ui.key_button(icon::MAGNIFYING_GLASS_PLUS).clicked() {
                    self.zoom.x *= 1.4;
                }
                if ui.key_button(icon::MAGNIFYING_GLASS_MINUS).clicked() {
                    self.zoom.x /= 1.4;
                }
                ui.add_space(6.);
                let now = ((head - self.clip.at) * 15. / bpm).max(0.);
                ui.label(RichText::new(format!("{now:05.2} s")).monospace().color(ui::sub(ui)));
            });
        });
        toggle
    }
    fn grid(&mut self, ui: &mut Ui, height: f32, head: f32, active: bool, step: f32) -> bool {
        const KEYS: f32 = 52.;
        const RULER: f32 = 24.;
        let mut changed = false;
        let scale = self.scale;
        let (origin, length) = (self.clip.at, self.clip.len.max(0.01));
        let tones = self.tones.as_mut().unwrap();
        let (r, b) =
            ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click_and_drag());
        let ruler = Rect::from_min_max(pos2(r.left() + KEYS, r.top()), pos2(r.right(), r.top() + RULER));
        let g = Rect::from_min_max(pos2(ruler.left(), ruler.bottom()), r.max);
        let fit = g.width() / (length * 1.02);
        let low = tones.iter().map(|t| t.key.min(t.target(scale))).fold(127., f32::min) - 3.;
        let high = tones.iter().map(|t| t.key.max(t.target(scale))).fold(0., f32::max) + 3.;
        if self.zoom == Vec2::ZERO {
            let row = (g.height() / (high - low + 1.)).clamp(16., 44.);
            self.zoom = vec2(fit, row);
            self.view = vec2(
                origin,
                (high + low) / 2. + 0.5 + g.height() / row / 2.,
            );
        }
        let mouse = ui.input(|i| i.pointer.interact_pos()).unwrap_or(r.min);
        let mods = ui.input(|i| i.modifiers);
        if b.contains_pointer() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
            if pinch != 1. {
                let at = self.view.x + (mouse.x - g.left()) / self.zoom.x;
                self.zoom.x = (self.zoom.x * pinch).clamp(fit, fit.max(900.));
                self.view.x = at - (mouse.x - g.left()) / self.zoom.x;
            }
            self.view.x -= scroll.x / self.zoom.x;
            self.view.y += scroll.y / self.zoom.y;
        }
        self.zoom.x = self.zoom.x.clamp(fit, fit.max(900.));
        let wheel = ui.input(|s| {
            s.pointer.middle_down() && s.pointer.press_origin().is_some_and(|x| r.contains(x))
        });
        if wheel {
            let d = ui.input(|i| i.pointer.delta());
            self.view.x -= d.x / self.zoom.x;
            self.view.y += d.y / self.zoom.y;
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if active && (head < self.view.x || head > self.view.x + g.width() / self.zoom.x) {
            self.view.x = head;
        }
        let span = g.size() / self.zoom;
        self.view.x = self
            .view
            .x
            .min(origin + length * 1.02 - span.x)
            .max(origin);
        self.view.y = self.view.y.min((high + 12.).max(span.y)).max(low - 12. + span.y);
        let (zoom, view) = (self.zoom, self.view);
        let x = |t: f32| g.left() + (t - view.x) * zoom.x;
        // A pitch sits in the middle of its row.
        let y = |k: f32| g.top() + (view.y - k - 0.5) * zoom.y;
        let time = |p: f32| view.x + (p - g.left()) / zoom.x;
        let shape = |t: &Tone| {
            Rect::from_min_max(
                pos2(x(t.a), y(t.target(scale)) - zoom.y * 0.42),
                pos2(x(t.b) - 1., y(t.target(scale)) + zoom.y * 0.42),
            )
        };
        let hit = |tones: &[Tone], p: Pos2| {
            g.contains(p)
                .then(|| tones.iter().rposition(|t| shape(t).expand(2.).contains(p)))
                .flatten()
        };
        // The ruler moves the playhead.
        let cue = ui
            .interact(ruler, ui.id().with("cue"), Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::PointingHand);
        if let Some(pos) = cue.interact_pointer_pos() {
            self.cue = time(pos.x).clamp(origin, origin + length - 0.001);
            if let Some(a) = &self.player {
                let at = self.cue * 15. * a.hz as f32 / (step * 1500.);
                a.state.seek.store(at as u64 + 1, Relaxed);
            }
        }
        let over = b.hovered().then(|| hit(tones, mouse)).flatten();
        if over.is_some() && !wheel {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
        }
        if b.contains_pointer() && ui.input(|i| i.pointer.primary_pressed()) && g.contains(mouse) {
            match hit(tones, mouse) {
                Some(i) if mods.ctrl => {
                    if !self.picked.remove(&i) {
                        self.picked.insert(i);
                    }
                }
                Some(i) => {
                    if !self.picked.contains(&i) {
                        self.picked = [i].into();
                    }
                    if !active {
                        self.cue = tones[i].a;
                    }
                    let from = self.picked.iter().map(|&j| (j, tones[j].target(scale)));
                    self.drag = Some(Drag::Move(i, from.collect()));
                }
                None => {
                    if !mods.ctrl {
                        self.picked.clear();
                    }
                    self.drag = Some(Drag::Box(mouse));
                }
            }
        }
        let press = ui
            .input(|i| i.pointer.press_origin())
            .unwrap_or(mouse);
        let mut frame = None;
        match &self.drag {
            Some(Drag::Move(i, from)) if (press.y - mouse.y).abs() > 3. || b.dragged() => {
                let start = from.iter().find(|v| v.0 == *i).map_or(0., |v| v.1);
                let free = start + (press.y - mouse.y) / zoom.y;
                let moved = if mods.shift { free } else { scale.near(free) } - start;
                if (press.y - mouse.y).abs() > 3. {
                    for &(j, home) in from {
                        let t = &mut tones[j];
                        let goal = (home + moved).clamp(t.key - 12., t.key + 12.);
                        let old = (t.shift, t.center);
                        if mods.shift {
                            (t.shift, t.center) = (goal - t.key, 0.);
                        } else {
                            (t.shift, t.center) = (scale.near(goal) - t.key.round(), 1.);
                        }
                        changed |= old != (t.shift, t.center);
                    }
                }
            }
            Some(Drag::Box(start)) => {
                let area = Rect::from_two_pos(*start, mouse).intersect(g);
                if start.distance(mouse) > 3. {
                    self.picked = (0..tones.len())
                        .filter(|&i| shape(&tones[i]).intersects(area))
                        .collect();
                    frame = Some(area);
                }
            }
            _ => {}
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.drag = None;
        }
        if b.double_clicked() {
            if let Some(i) = hit(tones, mouse) {
                if let Some((l, r)) = tones[i].split(time(mouse.x), step) {
                    tones.splice(i..=i, [l, r]);
                    self.picked = [i + 1].into();
                }
            }
        }
        if b.secondary_clicked() {
            if let Some(i) = hit(tones, mouse) {
                if !self.picked.contains(&i) {
                    self.picked = [i].into();
                }
            }
        }
        if b.secondary_clicked() {
            self.spot = time(mouse.x);
        }
        let mut cut = false;
        let picked = self.picked.clone();
        b.context_menu(|ui| {
            if picked.is_empty() {
                ui.weak("Right-click a note");
                return;
            }
            let mut each = |f: &dyn Fn(&mut Tone)| {
                picked.iter().filter_map(|&i| tones.get_mut(i).map(f)).count();
                changed = true;
            };
            if ui.key_button("Put in tune").clicked() {
                each(&|t| t.center = 1.);
                ui.close_menu();
            }
            if ui.key_button("Flatten").clicked() {
                each(&|t| (t.center, t.vary) = (1., 0.));
                ui.close_menu();
            }
            for (text, d) in [("One octave up", 12.), ("One octave down", -12.)] {
                if ui.key_button(text).clicked() {
                    each(&|t| t.move_by(d));
                    ui.close_menu();
                }
            }
            if ui.key_button("Cut here").clicked() {
                cut = true;
                ui.close_menu();
            }
            if ui.key_button("Back to the original").clicked() {
                each(&Tone::reset);
                ui.close_menu();
            }
        });
        if cut {
            let at = self.spot;
            if let Some(i) = tones.iter().position(|t| (t.a..t.b).contains(&at)) {
                if let Some((l, r)) = tones[i].split(at, step) {
                    tones.splice(i..=i, [l, r]);
                    self.picked = [i + 1].into();
                }
            }
        }
        if !self.picked.is_empty() && !ui.ctx().wants_keyboard_input() {
            let d = ui.input_mut(|i| {
                let mut hit = |m, k| i32::from(i.consume_key(m, k));
                (hit(Modifiers::SHIFT, Key::ArrowUp) - hit(Modifiers::SHIFT, Key::ArrowDown)) * 12
                    + hit(Modifiers::NONE, Key::ArrowUp)
                    - hit(Modifiers::NONE, Key::ArrowDown)
            });
            if d != 0 {
                self.picked.iter().filter_map(|&i| tones.get_mut(i).map(|t| t.move_by(d as f32))).count();
                changed = true;
            }
        }
        let picked = self.picked.clone();

        let ink = ui.visuals().text_color();
        let dark = ui.visuals().dark_mode;
        let p = ui.painter_at(r);
        p.rect_filled(r, 5, ui.visuals().extreme_bg_color);
        let grid = p.with_clip_rect(g);
        let (bottom, top) = ((view.y - span.y).floor() as i32 - 1, view.y.ceil() as i32);
        for k in bottom..=top {
            let row = Rect::from_min_max(
                pos2(g.left(), y(k as f32 + 0.5)),
                pos2(g.right(), y(k as f32 - 0.5)),
            );
            let black = matches!(k.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
            if !scale.has(k) {
                grid.rect_filled(row, 0, Color32::from_black_alpha(if dark { 70 } else { 22 }));
            } else if !black || scale.kind != 0 {
                grid.rect_filled(row, 0, ink.gamma_multiply(0.045));
            }
            grid.hline(g.x_range(), row.top(), (1., ink.gamma_multiply(0.07)));
            let keys = p.with_clip_rect(Rect::from_min_max(pos2(r.left(), g.top()), g.left_bottom()));
            let key = Rect::from_min_max(
                pos2(r.left(), row.top()),
                pos2(g.left() - 3., row.bottom() - 1.),
            );
            let (fill, text) = if black {
                (ui::rgb(38, 42, 49), Color32::WHITE)
            } else {
                (ui::rgb(203, 209, 217), Color32::BLACK)
            };
            keys.rect_filled(key, 5, fill);
            if !scale.has(k) {
                continue;
            }
            keys.text(
                key.center(),
                Align2::CENTER_CENTER,
                name(k),
                FontId::monospace(11.),
                text,
            );
        }
        ui::relief(&p, ruler);
        let beat = [1f32, 4., 16., 64.]
            .into_iter()
            .find(|s| s * zoom.x > 46.)
            .unwrap_or(256.);
        let mut at = (view.x / beat).floor() * beat;
        while at < view.x + span.x {
            if at >= origin - 0.01 {
                let bar = at.rem_euclid(16.) < 0.01;
                grid.vline(
                    x(at),
                    g.y_range(),
                    (1., ink.gamma_multiply(if bar { 0.2 } else { 0.09 })),
                );
                let n = at.round() as i32;
                let text = match (n % 16 / 4, n % 4) {
                    (0, 0) => format!("{}", n / 16 + 1),
                    (q, 0) => format!("{}.{}", n / 16 + 1, q + 1),
                    _ => String::new(),
                };
                p.with_clip_rect(ruler).text(
                    pos2(x(at) + 4., ruler.center().y),
                    Align2::LEFT_CENTER,
                    text,
                    FontId::proportional(11.5),
                    ui::sub(ui),
                );
            }
            at += beat;
        }
        let loud = tones
            .iter()
            .flat_map(|t| &t.line)
            .map(|p| p[2])
            .fold(0.01, f32::max);
        for (i, t) in tones.iter().enumerate() {
            let bar = shape(t);
            if bar.right() < g.left() || bar.left() > g.right() {
                continue;
            }
            let on = picked.contains(&i);
            let c = tint(off(t.target(scale), scale));
            let lit = on || over == Some(i);
            // The note is as thick as it is loud.
            let goal = y(t.target(scale));
            let blob = |mid: f32, c: Color32| {
                let mut m = Mesh::default();
                let (mut edge, mut low) = (vec![], vec![]);
                let count = ((bar.width() / 3.) as usize).clamp(4, 900);
                for s in 0..=count {
                    let u = s as f32 / count as f32;
                    let px = bar.left() + bar.width() * u;
                    let k = t.line.partition_point(|p| p[0] < time(px)).min(t.line.len() - 1);
                    let near = &t.line[k.saturating_sub(2)..(k + 3).min(t.line.len())];
                    let size = near.iter().map(|p| p[2]).sum::<f32>() / near.len() as f32 / loud;
                    let round = ((u * bar.width() / 7.).min((1. - u) * bar.width() / 7.)).clamp(0., 1.).sqrt();
                    let h = (0.16 + 0.3 * size.sqrt()) * zoom.y * round + 1.;
                    edge.push(pos2(px, mid - h));
                    low.push(pos2(px, mid + h));
                    m.colored_vertex(pos2(px, mid - h), c);
                    m.colored_vertex(pos2(px, mid + h), c);
                    if s > 0 {
                        let n = s as u32 * 2;
                        m.add_triangle(n - 2, n - 1, n);
                        m.add_triangle(n - 1, n, n + 1);
                    }
                }
                edge.extend(low.into_iter().rev());
                (m, edge)
            };
            if t.edited() && lit {
                grid.add(blob(y(t.key), ink.gamma_multiply(0.09)).0);
            }
            let (body, edge) = blob(goal, c.gamma_multiply(if on { 0.75 } else if lit { 0.6 } else { 0.45 }));
            grid.add(body);
            if on {
                grid.add(Shape::closed_line(edge, (1.6, ink)));
            }
            let dim = if self.original { 0.35 } else { 0.9 };
            let now = t.line.iter().map(|p| {
                let key = t.target(scale) + (p[1] - t.key) * t.vary;
                pos2(x(p[0]), y(key))
            });
            grid.add(Shape::line(now.collect(), (1.5, ink.gamma_multiply(dim))));
            if lit && bar.width() > 14. || bar.width() > 46. {
                let cents = off(t.target(scale), scale).round() as i32;
                let mut text = name(scale.near(t.target(scale)) as i32);
                if lit && cents != 0 {
                    text += &format!(" {cents:+}");
                }
                let up = goal - zoom.y * 0.5;
                let (at, side) = if up - 14. > g.top() {
                    (pos2(bar.left() + 2., up), Align2::LEFT_BOTTOM)
                } else {
                    (pos2(bar.left() + 2., goal + zoom.y * 0.5), Align2::LEFT_TOP)
                };
                grid.text(at, side, text, FontId::proportional(11.5), if lit { ink } else { ui::sub(ui) });
            }
        }
        if let Some(area) = frame {
            grid.rect(
                area,
                2,
                ui::PAL[0].gamma_multiply(0.12),
                (1., ui::PAL[0]),
                StrokeKind::Inside,
            );
        }
        if (view.x..=view.x + span.x).contains(&head) {
            grid.vline(x(head), g.y_range(), (1.5, ui::PAL[0]));
            p.text(
                pos2(x(head), ruler.bottom() + 2.),
                Align2::CENTER_BOTTOM,
                icon::CARET_DOWN,
                FontId::proportional(14.),
                ui::PAL[0],
            );
        }
        changed
    }
    fn controls(&mut self, ui: &mut Ui, step: f32) -> bool {
        let mut changed = false;
        let scale = self.scale;
        let tones = self.tones.as_mut().unwrap();
        self.picked.retain(|i| *i < tones.len());
        // With nothing selected, the controls act on every note.
        let ids: Vec<usize> = if self.picked.is_empty() {
            (0..tones.len()).collect()
        } else {
            self.picked.iter().copied().collect()
        };
        ui.add_space(4.);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(210., 52.), Sense::hover());
            let p = ui.painter_at(r);
            let ink = ui.visuals().text_color();
            let one = match &ids[..] {
                [i] if !self.picked.is_empty() => Some(tones[*i].target(scale)),
                _ => None,
            };
            let wrong = ids.iter().filter(|i| off(tones[**i].target(scale), scale).abs() > 10.).count();
            let title = match one {
                Some(goal) => name(scale.near(goal) as i32),
                None if self.picked.is_empty() => format!("All {} notes", ids.len()),
                None => format!("{} notes selected", ids.len()),
            };
            let (text, c): (String, _) = match one.map(|goal| off(goal, scale)) {
                Some(v) if v > 10. => (format!("{v:.0} cents too high"), tint(v)),
                Some(v) if v < -10. => (format!("{:.0} cents too low", -v), tint(v)),
                Some(_) => ("In tune".into(), GREEN),
                None if wrong == 0 => ("All in tune".into(), GREEN),
                None => (format!("{wrong} out of tune"), tint(20.)),
            };
            p.text(pos2(r.left() + 4., r.top() + 16.), Align2::LEFT_CENTER, title, FontId::proportional(18.), ink);
            p.text(pos2(r.left() + 4., r.bottom() - 12.), Align2::LEFT_CENTER, text, FontId::proportional(13.), c);

            let mean = |f: fn(&Tone) -> f32| {
                ids.iter().map(|i| f(&tones[*i])).sum::<f32>() / ids.len() as f32
            };
            let ms = 10. / step;
            let mut center = mean(|t| t.center) * 100.;
            let mut vary = mean(|t| t.vary) * 100.;
            let mut glide = mean(|t| t.glide) * ms;
            let wide = ((ui.available_width() - 190.) / 3. - 18.).clamp(120., 230.);
            let mut row = |name: &str, hint: &str, v: &mut f32, max: f32, unit: &str| {
                let r = ui.vertical(|ui| {
                    ui.set_width(wide);
                    ui.label(name).on_hover_text(hint);
                    ui.spacing_mut().slider_width = wide - 62.;
                    ui.add(Slider::new(v, 0. ..=max).fixed_decimals(0).suffix(unit)).on_hover_text(hint)
                });
                ui.add_space(10.);
                r.inner.changed()
            };
            let turned = [
                row("In tune", "Pulls each note to the exact pitch", &mut center, 100., "%"),
                row(
                    "Vibrato",
                    "How much vibrato and movement stays. 0% is flat, 100% is the original",
                    &mut vary,
                    200.,
                    "%",
                ),
                row("Slide", "How slowly one note slides into the next", &mut glide, 250., " ms"),
            ];
            for &i in &ids {
                let t = &mut tones[i];
                if turned[0] {
                    t.center = center / 100.;
                }
                if turned[1] {
                    t.vary = vary / 100.;
                }
                if turned[2] {
                    t.glide = glide / ms;
                }
            }
            changed |= turned.contains(&true);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let fix = Button::new(RichText::new("Put in tune").strong().color(Color32::BLACK))
                    .fill(ui::PAL[0])
                    .min_size(vec2(104., 34.));
                if ui
                    .add(fix)
                    .on_hover_text("Puts the notes in tune and keeps the natural movement")
                    .clicked()
                {
                    ids.iter().for_each(|&i| tones[i].center = 1.);
                    changed = true;
                }
                if ui
                    .key_button(icon::ARROW_COUNTER_CLOCKWISE)
                    .on_hover_text("Back to the original")
                    .clicked()
                {
                    ids.iter().for_each(|&i| tones[i].reset());
                    changed = true;
                }
            });
        });
        ui.label(
            RichText::new("Drag a note up or down  ·  Shift: freely  ·  Double-click: cut  ·  Right-click: more")
                .size(11.5)
                .color(ui::sub(ui)),
        );
        changed
    }
}
// The major or minor key that holds most of what is sung.
fn guess(tones: &[Tone]) -> Option<Scale> {
    let mut held = [0f32; 12];
    for t in tones {
        held[(t.key.round() as i32).rem_euclid(12) as usize] += t.b - t.a;
    }
    let all: f32 = held.iter().sum();
    // How much each step of a key is usually sung.
    const MAJOR: [f32; 12] = [6.4, 2.2, 3.5, 2.3, 4.4, 4.1, 2.5, 5.2, 2.4, 3.7, 2.3, 2.9];
    const MINOR: [f32; 12] = [6.3, 2.7, 3.5, 5.4, 2.6, 3.5, 2.5, 4.8, 4., 2.7, 3.3, 3.2];
    let score = |root: usize, p: &[f32; 12]| {
        let mean = p.iter().sum::<f32>() / 12.;
        let size = p.iter().map(|v| (v - mean).powi(2)).sum::<f32>().sqrt();
        (0..12).map(|k| held[(root + k) % 12] * (p[k] - mean)).sum::<f32>() / size
    };
    (all > 0.).then_some(())?;
    (0..12)
        .flat_map(|r| [(r, 1, score(r, &MAJOR)), (r, 2, score(r, &MINOR))])
        .max_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(r, kind, _)| Scale { root: r as i32, kind })
}
fn lane(t: &Track) -> Vec<[f32; 2]> {
    let lane = t.native.lanes.iter().find(|v| v.0 == "Pitch");
    lane.map(|v| v.3.clone()).unwrap_or_default()
}
// Distance to the closest note of the scale, in cents.
fn off(key: f32, scale: Scale) -> f32 {
    (key - scale.near(key)) * 100.
}
fn tint(cents: f32) -> Color32 {
    match cents.abs() {
        v if v <= 10. => GREEN,
        v if v <= 25. => ui::rgb(250, 200, 92),
        _ => ui::rgb(240, 104, 112),
    }
}
#[cfg(test)]
fn sing(keys: &[(f32, f32)], hz: u32) -> Vec<project::Frame> {
    // Each note lasts half a second: its pitch and the depth of its vibrato.
    let mut phase = 0f32;
    (0..keys.len() * hz as usize / 2)
        .map(|i| {
            let (key, depth) = keys[i * 2 / hz as usize];
            let bend = depth * (i as f32 * 5.5 * std::f32::consts::TAU / hz as f32).sin();
            phase += 440. * 2f32.powf((key + bend - 69.) / 12.) / hz as f32;
            let w = phase.fract() * std::f32::consts::TAU;
            [(w.sin() + 0.5 * (2. * w).sin() + 0.3 * (3. * w).sin()) * 0.2; 2]
        })
        .collect()
}
#[test]
fn detect() {
    let sung = sing(&[(45.3, 0.), (57., 0.4), (60.2, 0.), (72., 0.)], 48000);
    let tones = analyze(&crate::sung::Voice::find(&sung, 48000), 48000, 0, sung.len(), 0., 120.);
    let keys: Vec<f32> = tones.iter().map(|t| t.key).collect();
    assert_eq!(tones.len(), 4, "{keys:?}");
    for (key, want) in keys.iter().zip([45.3, 57., 60.2, 72.]) {
        assert!((key - want).abs() < 0.12, "{keys:?}");
    }
    assert!((tones[1].a - 4.).abs() < 0.6 && tones[0].b == tones[1].a);
}
#[test]
fn headphones_that_are_gone_do_not_stop_the_editor() {
    let mut p = Project::blank();
    p.tracks.push(Track::sample("Voice".into(), vec![[0.; 2]; 48000], 48000, p.bpm, 0.));
    let clip = p.tracks[0].clips[0].clone();
    let mut editor = Pitch::new(0, &clip, &p.tracks[0], p.bpm);
    let any = Audio::configured(&p, 0, "", "", 0).is_ok();
    assert_eq!(editor.start(&p, "Headphones that are gone", 0).is_ok(), any);
    assert_eq!(editor.active(), any);
}
#[test]
fn center_variation_and_reopening() {
    let hz = 48000;
    let sung = sing(&[(57.3, 0.4), (60.3, 0.)], hz);
    let mut p = Project::blank();
    p.bpm = 120.;
    p.tracks.push(Track::sample("Voice".into(), sung, hz, 120., 0.));
    let clip = p.tracks[0].clips[0].clone();
    let mut editor = Pitch::new(0, &clip, &p.tracks[0], 120.);
    editor.tones = Some(editor.rx.recv().unwrap());
    let tones = editor.tones.as_mut().unwrap();
    assert_eq!(tones.len(), 2);
    (tones[0].center, tones[0].vary) = (1., 0.);
    (tones[1].center, tones[1].shift) = (1., 2.);
    editor.write(&mut p.tracks[0]);

    // What is heard: a steady A3, then D4.
    let mut e = Engine::new(&p, hz);
    let heard: Vec<_> = (0..hz as u64).map(|i| e.frame(i, false)).collect();
    let now = analyze(&crate::sung::Voice::find(&heard, hz), hz, 0, heard.len(), 0., 120.);
    let wobble = |t: &Tone| {
        let mid = &t.line[8..t.line.len() - 8];
        let (lo, hi) = mid.iter().fold((99f32, 0f32), |a, p| (a.0.min(p[1]), a.1.max(p[1])));
        hi - lo
    };
    assert_eq!(now.len(), 2);
    assert!((now[0].key - 57.).abs() < 0.08, "{}", now[0].key);
    assert!((now[1].key - 62.).abs() < 0.08, "{}", now[1].key);
    assert!(wobble(&now[0]) < 0.35, "{}", wobble(&now[0]));

    // Opening the clip again shows the same edits, and a reset clears the lane.
    let mut again = Pitch::new(0, &clip, &p.tracks[0], 120.);
    let mut tones = again.rx.recv().unwrap();
    recall(&mut tones, &lane(&p.tracks[0]), 0., again.step(120.));
    assert_eq!(tones.len(), 2);
    assert!(tones[0].vary < 0.05 && (tones[0].center - 1.).abs() < 0.1);
    assert!((tones[1].shift - 2.).abs() < 0.05 && (tones[1].center - 1.).abs() < 0.1);
    tones.iter_mut().for_each(Tone::reset);
    again.tones = Some(tones);
    again.write(&mut p.tracks[0]);
    assert!(p.tracks[0].native.lanes.is_empty());
}
#[test]
fn a_transposed_voice_stays_smooth() {
    let hz = 48000;
    let sung = sing(&[(57., 0.); 4], hz);
    let mut p = Project::blank();
    p.bpm = 120.;
    let mut t = Track::sample("Voice".into(), sung, hz, 120., 0.);
    t.pitch = 1.5;
    p.tracks.push(t);
    let mut e = Engine::new(&p, hz);
    let heard: Vec<f32> = (0..hz as u64 * 2).map(|i| e.frame(i, false)[0]).collect();
    let power: Vec<f32> = heard[9600..76800]
        .chunks(960)
        .map(|c| (c.iter().map(|v| v * v).sum::<f32>() / 960.).sqrt())
        .collect();
    let (lo, hi) = power.iter().fold((9f32, 0f32), |a, v| (a.0.min(*v), a.1.max(*v)));
    assert!(lo > hi * 0.85, "{lo} {hi}");
}

#[test]
fn isolated_clip_and_tuning() {
    let mut p = Project::blank();
    let rate = 48000;
    let mut vocal = Track::sample(
        "Voice".into(),
        (0..rate)
            .map(|i| [(i as f32 * 440. * std::f32::consts::TAU / rate as f32).sin() * 0.2; 2])
            .collect(),
        rate,
        120.,
        0.,
    );
    p.bpm = 120.;
    let clip = vocal.clips[0].clone();
    vocal.clips.push(clip.clone());
    vocal.mute = true;
    vocal.routing.parent = Some(1);
    vocal
        .native
        .lanes
        .push(("Pitch".into(), -24., 24., vec![[0., 0.75]]));
    p.tracks.push(vocal);
    p.tracks.push(Track::new(Sound::Keys, 1));
    let mut editor = Pitch::new(0, &clip, &p.tracks[0], p.bpm);
    for original in [true, false] {
        editor.original = original;
        let solo = editor.solo(&p);
        assert_eq!(solo.tracks.len(), 1);
        assert_eq!(solo.tracks[0].clips.len(), 1);
        assert!(solo.tracks[0].routing.parent.is_none());
        let mut e = Engine::new(&solo, rate);
        let mut prev = 0.;
        let mut crossings = 0;
        for i in 0..48000 {
            let x = e.frame(i, false)[0];
            if x > 0. && prev <= 0. {
                crossings += 1;
            }
            prev = x;
        }
        assert!(
            (crossings - if original { 440i32 } else { 880i32 }).abs() < 45,
            "{crossings}"
        );
    }
    assert!(p.tracks[0].mute);
}

#[test]
fn the_key_is_found() {
    for (keys, root, kind) in [
        (&[60, 64, 67, 65, 69, 67, 62, 60, 71, 60][..], 0, 1),
        (&[57, 60, 64, 62, 65, 64, 59, 57, 68, 57][..], 9, 2),
        (&[62, 66, 69, 67, 71, 69, 64, 62, 73, 62][..], 2, 1),
    ] {
        let tones: Vec<Tone> = keys
            .iter()
            .enumerate()
            .map(|(i, k)| Tone::new((0..20).map(|n| [i as f32 * 4. + n as f32 * 0.1, *k as f32, 0.1]).collect(), 0.1))
            .collect();
        let s = guess(&tones).unwrap();
        assert_eq!((s.root, s.kind), (root, kind));
    }
    assert!(guess(&[]).is_none());
}

// Puts a piece into a lane. What is outside of it stays as it was.
fn splice(old: &[[f32; 2]], from: f32, to: f32, piece: Vec<[f32; 2]>) -> Vec<[f32; 2]> {
    let around = |x: f32| [x, at(old, x)];
    let mut all: Vec<_> = old.iter().copied().filter(|p| p[0] < from - GAP).collect();
    if !all.is_empty() {
        all.push(around(from - GAP));
    }
    all.extend(piece);
    let right: Vec<_> = old.iter().copied().filter(|p| p[0] > to + GAP).collect();
    if !right.is_empty() {
        all.push(around(to + GAP));
    }
    all.extend(right);
    all.sort_by(|a, b| a[0].total_cmp(&b[0]));
    all
}
impl Project {
    // A tuned recording takes its tuning along when it is moved, copied or put on another
    // track. Says whether anything was carried.
    pub fn carry_tuning(&mut self, before: &Project) -> bool {
        fn line(t: &Track) -> &[[f32; 2]] {
            t.native.lanes.iter().find(|l| l.0 == "Pitch").map_or(&[], |l| &l.3)
        }
        fn sound<'a>(t: &'a Track, c: &'a Clip) -> Option<&'a std::sync::Arc<crate::wave::Wave>> {
            let s = c.source.as_deref().unwrap_or(t);
            (s.sound == Sound::Sample && !s.audio.is_empty()).then_some(&s.audio)
        }
        // The same piece of the same recording, wherever it is.
        fn same(t: &Track, c: &Clip, u: &Track, d: &Clip) -> bool {
            let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
            near(c.len, d.len)
                && near(c.offset, d.offset)
                && matches!((sound(t, c), sound(u, d)), (Some(a), Some(b)) if std::sync::Arc::ptr_eq(a, b))
        }
        if !before.tracks.iter().any(Track::bends) {
            return false;
        }
        let old = |t: &Track| before.tracks.iter().position(|b| b.id == t.id && t.id != 0);
        let gone = |i: usize, j: usize| {
            let (t, c) = (&before.tracks[i], &before.tracks[i].clips[j]);
            let now = self.tracks.iter().find(|n| n.id == t.id && t.id != 0);
            !now.is_some_and(|n| n.clips.iter().any(|d| (c.at - d.at).abs() < 1e-3 && same(t, c, n, d)))
        };
        // Where each recording that is new in its place has come from.
        let mut moves = vec![];
        for (k, t) in self.tracks.iter().enumerate() {
            let home = old(t);
            for (j, c) in t.clips.iter().enumerate() {
                let own = home.map(|i| &before.tracks[i]);
                let from = match own.filter(|o| o.clips.len() <= t.clips.len()).and_then(|o| Some((o, o.clips.get(j)?))) {
                    Some((o, d)) if same(t, c, o, d) => Some((home.unwrap(), j)),
                    _ if own.is_some_and(|o| o.clips.iter().any(|d| (c.at - d.at).abs() < 1e-3 && same(t, c, o, d))) => None,
                    _ => {
                        let all = before.tracks.iter().enumerate().flat_map(|(i, b)| b.clips.iter().enumerate().map(move |(j, d)| (i, j, b, d)));
                        all.filter(|(_, _, b, d)| same(t, c, b, d))
                            .min_by(|a, b| {
                                let rank = |v: &(usize, usize, &Track, &Clip)| (!gone(v.0, v.1), Some(v.0) != home);
                                rank(a).cmp(&rank(b)).then((a.3.at - c.at).abs().total_cmp(&(b.3.at - c.at).abs()))
                            })
                            .map(|v| (v.0, v.1))
                    }
                };
                if let Some((i, n)) = from.filter(|(i, n)| Some(*i) != home || (before.tracks[*i].clips[*n].at - c.at).abs() > 1e-3) {
                    moves.push((i, n, k, c.at, gone(i, n)));
                }
            }
        }
        // A tuning that was changed by hand at the same time is left alone.
        let calm = |k: usize| old(&self.tracks[k]).is_none_or(|i| line(&before.tracks[i]) == line(&self.tracks[k]));
        moves.retain(|m| calm(m.2));
        let inside = |l: &[[f32; 2]], a: f32, b: f32| l.iter().any(|p| p[0] > a + GAP && p[0] < b - GAP);
        let flat = |v: f32| ((v + 24.) / 48.).clamp(0., 1.);
        let mut lines: Vec<Vec<[f32; 2]>> = self.tracks.iter().map(|t| line(t).to_vec()).collect();
        let mut touched = std::collections::BTreeSet::new();
        for (i, n, ..) in moves.iter().filter(|m| m.4) {
            let (b, c) = (&before.tracks[*i], &before.tracks[*i].clips[*n]);
            let Some(k) = self.tracks.iter().position(|t| t.id == b.id) else { continue };
            let (from, to) = (c.at, c.at + c.len);
            if inside(line(b), from, to) {
                lines[k] = splice(&lines[k], from, to, vec![[from, flat(b.pitch)], [to, flat(b.pitch)]]);
                touched.insert(k);
            }
        }
        for &(i, n, k, place, _) in &moves {
            let (b, c) = (&before.tracks[i], &before.tracks[i].clips[n]);
            let (from, to, now) = (c.at, c.at + c.len, flat(self.tracks[k].pitch));
            if !inside(line(b), from, to) && !inside(&lines[k], place, place + c.len) {
                continue;
            }
            let value = |v: f32| (v + now - flat(b.pitch)).clamp(0., 1.);
            let src = line(b);
            let mut piece = vec![];
            if src.is_empty() {
                piece.extend([[place, now], [place + c.len, now]]);
            } else {
                piece.push([place, value(at(src, from))]);
                piece.extend(src.iter().filter(|p| p[0] > from && p[0] < to).map(|p| [p[0] - from + place, value(p[1])]));
                piece.push([place + c.len, value(at(src, to))]);
            }
            lines[k] = splice(&lines[k], place, place + c.len, piece);
            touched.insert(k);
        }
        for &k in &touched {
            let lanes = &mut self.tracks[k].native.lanes;
            let now = std::mem::take(&mut lines[k]);
            match lanes.iter_mut().find(|l| l.0 == "Pitch") {
                Some(l) => l.3 = now,
                None => lanes.push(("Pitch".into(), -24., 24., now)),
            }
        }
        !touched.is_empty()
    }
}
#[test]
fn the_tuning_goes_where_the_recording_goes() {
    let mut p = Project::blank();
    let wave = |f: f32| (0..96000).map(|i| [(i as f32 * f).sin() * 0.3; 2]).collect::<Vec<_>>();
    p.tracks.push(Track::sample("A".into(), wave(0.05), 48000, p.bpm, 0.));
    p.tracks.push(Track::sample("B".into(), wave(0.07), 48000, p.bpm, 0.));
    let len = p.tracks[0].clips[0].len;
    p.tracks[0].native.lanes.push(("Pitch".into(), -24., 24., vec![[0., 0.5], [2., 0.6], [5., 0.7], [len, 0.5]]));
    crate::co::name(&mut p);
    let heard = |p: &Project, t: usize, x: f32| {
        let l = p.tracks[t].native.lanes.iter().find(|l| l.0 == "Pitch");
        l.map_or(0.5, |l| at(&l.3, x))
    };
    let close = |a: f32, b: f32| assert!((a - b).abs() < 1e-3, "{a} {b}");
    // Moved along its track.
    let mut q = p.clone();
    q.tracks[0].clips[0].at = 32.;
    assert!(q.carry_tuning(&p));
    [1., 2., 5., 7.].into_iter().for_each(|x| close(heard(&q, 0, 32. + x), heard(&p, 0, x)));
    close(heard(&q, 0, 2.), 0.5);
    // Back again, and nothing is left behind.
    let mut r = q.clone();
    r.tracks[0].clips[0].at = 0.;
    assert!(r.carry_tuning(&q));
    [1., 2., 5., 7.].into_iter().for_each(|x| close(heard(&r, 0, x), heard(&p, 0, x)));
    close(heard(&r, 0, 37.), 0.5);
    // A copy has it too, and the first one keeps it.
    let mut c = p.clone();
    let mut two = c.tracks[0].clips[0].clone();
    two.at = len;
    c.tracks[0].clips.push(two);
    assert!(c.carry_tuning(&p));
    [2., 5.].into_iter().for_each(|x| (0..2).for_each(|k| close(heard(&c, 0, k as f32 * len + x), heard(&p, 0, x))));
    // On another track.
    let mut m = p.clone();
    m.move_clip(0, 0, 1).unwrap();
    let c = m.tracks[1].clips.last_mut().unwrap();
    c.at = 48.;
    assert!(m.carry_tuning(&p));
    close(heard(&m, 1, 53.), 0.7);
    close(heard(&m, 1, 1.), 0.5);
    close(heard(&m, 0, 5.), 0.5);
    // What stays where it is, or has no tuning, changes nothing.
    let mut s = p.clone();
    assert!(!s.carry_tuning(&p));
    s.tracks[1].clips[0].at = 64.;
    assert!(!s.carry_tuning(&p) && !s.tracks[1].bends());
}
