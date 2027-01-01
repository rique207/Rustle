// The Ideas window: choose, look, listen, insert.
use super::*;
use crate::dialogs::Sheet;
use crate::export::{segments, toggle};
use crate::ui::{button, sub, txt, StudioButton as _, PAL};
use egui::*;
use egui_phosphor::regular as icon;

// Everything that decides what is heard. A difference means the engine needs a new copy.
type Cue = (Setup, Around, Target, (usize, usize), f32, [bool; 4]);
pub struct Panel {
    pub open: bool,
    pub set: Setup,
    past: Vec<Setup>,
    // The next idea has to be one that nobody saw here yet.
    draw: bool,
    seen: std::collections::HashSet<u64>,
    pub target: Target,
    pub(super) keep: [bool; 2],
    follow: bool,
    pub(super) with_song: bool,
    // First bar of a new channel, counted from zero.
    pub bar: usize,
    ready: bool,
    // The key was chosen by hand, or already used for an idea.
    tuned: bool,
    // While listening: whether this window started the playback, and where to go back to.
    pub(super) listen: Option<(bool, f32)>,
    cue: Option<Cue>,
    around: Around,
    pub notes: Vec<Note>,
    // The settings of the other way of working: new ideas, or changes to own notes.
    spare: Setup,
}
impl Default for Panel {
    fn default() -> Self {
        Self {
            open: false,
            set: Setup::default(),
            past: vec![],
            draw: false,
            seen: Default::default(),
            target: Target::New,
            keep: [false; 2],
            follow: true,
            with_song: true,
            bar: 0,
            ready: false,
            tuned: false,
            listen: None,
            cue: None,
            around: Default::default(),
            notes: vec![],
            spare: Setup { variation: 0.35, ..Default::default() },
        }
    }
}
impl Panel {
    pub fn listening(&self) -> bool {
        self.listen.is_some()
    }
    // The next number, except for the half that is kept.
    pub fn another(&mut self) {
        self.past.push(self.set.clone());
        if self.past.len() > 100 {
            self.past.remove(0);
        }
        let (beat, notes) = self.set.numbers();
        self.set.seed = fresh();
        self.draw = true;
        self.set.rhythm = self.keep[0].then_some(beat);
        self.set.notes = self.keep[1].then_some(notes);
    }
    pub fn aim(&mut self, target: Target) {
        if (self.target == Target::Mine) != (target == Target::Mine) {
            let key = (self.set.key, self.set.scale);
            std::mem::swap(&mut self.set, &mut self.spare);
            (self.set.key, self.set.scale) = key;
            self.past.clear();
        }
        self.target = target;
    }
    pub fn back(&mut self) {
        if let Some(s) = self.past.pop() {
            self.set = s;
        }
    }
}
fn slide(ui: &mut Ui, name: &str, hint: &str, v: &mut f32, w: f32) {
    ui.allocate_ui_with_layout(vec2(w, 26.), Layout::left_to_right(Align::Center), |ui| {
        ui.set_width(w);
        let (r, _) = ui.allocate_exact_size(vec2(68., 20.), Sense::hover());
        let ink = ui.visuals().text_color();
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, name, FontId::proportional(13.), ink);
        // Room for 100%, so that both columns end on the same line.
        ui.spacing_mut().interact_size.x = 47.;
        ui.spacing_mut().slider_width = w - 125.;
        ui.add(
            Slider::new(v, 0.0..=1.)
                .custom_formatter(|v, _| format!("{:.0}%", v * 100.))
                .custom_parser(|s| s.trim().trim_end_matches('%').trim().parse::<f64>().ok().map(|v| v / 100.)),
        );
    })
    .response
    .on_hover_text(hint);
}
fn tint(part: Part) -> Color32 {
    PAL[match part {
        Part::Melody => 4,
        Part::Chords => 3,
        Part::Bass => 2,
        Part::Drums => 0,
        Part::Arp => 5,
    }]
}
fn preview(ui: &mut Ui, set: &Setup, notes: &[Note], chords: &[Chord], now: Option<f32>, w: f32, h: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let p = ui.painter_at(r);
    let fg = ui.visuals().text_color();
    let muted = sub(ui);
    let c = tint(set.part);
    p.rect_filled(r, 6, ui.visuals().extreme_bg_color);
    let drums = set.part == Part::Drums;
    let steps = set.steps() as f32;
    let side = if drums { 78. } else { 0. };
    let grid = Rect::from_min_max(r.min + vec2(side + 1., 20.), r.max - vec2(1., 6.));
    let x = |at: f32| grid.left() + at / steps * grid.width();
    let small = FontId::proportional(11.);
    for k in 0..set.bars * 4 {
        let bar = k % 4 == 0;
        if bar || set.bars < 8 {
            let from = if bar { r.top() } else { grid.top() };
            p.vline(x(k as f32 * 4.), from..=r.bottom(), (1., fg.gamma_multiply(if bar { 0.16 } else { 0.06 })));
        }
    }
    if drums {
        for b in 0..set.bars {
            p.text(pos2(x(b as f32 * 16.) + 6., r.top() + 11.), Align2::LEFT_CENTER, b + 1, small.clone(), muted);
        }
    } else {
        for ch in chords.iter().filter(|c| c.at < steps) {
            p.text(pos2(x(ch.at) + 6., r.top() + 11.), Align2::LEFT_CENTER, chord_name(ch), small.clone(), muted);
        }
    }
    let mut rows: Vec<u8> = notes.iter().map(|n| n.key).collect();
    rows.sort();
    rows.dedup();
    if let (Some(&lo), Some(&hi)) = (rows.first(), rows.last()) {
        let count = if drums { rows.len() } else { (hi - lo) as usize + 1 }.max(if drums { 5 } else { 12 });
        let cell = grid.height() / count as f32;
        let row = |key: u8| if drums { rows.iter().position(|k| *k == key).unwrap() } else { (key - lo) as usize };
        let pad = (count - if drums { rows.len() } else { (hi - lo) as usize + 1 }) as f32 * cell / 2.;
        let y = |key: u8| grid.bottom() - pad - (row(key) as f32 + 1.) * cell;
        if drums {
            use crate::native::shelf::{PADS, SHELF};
            let names = SHELF.iter().find(|m| m.name == set.voice()).map_or(PADS, |m| m.pads());
            for &k in &rows {
                let name = names.iter().rev().find(|p| p.0 <= k).map_or("", |p| p.1);
                p.text(pos2(r.left() + 10., y(k) + cell / 2.), Align2::LEFT_CENTER, name, small.clone(), muted);
            }
        } else {
            for k in (lo..=hi).filter(|k| k % 12 == set.key) {
                let line = Rect::from_min_size(pos2(grid.left(), y(k)), vec2(grid.width(), cell));
                p.rect_filled(line, 0, fg.gamma_multiply(0.05));
            }
        }
        for n in notes {
            let len = if drums && n.repeat == 1 { 0.7 } else { n.len };
            let one = len / n.repeat as f32;
            for k in 0..n.repeat {
                let a = x(n.at + k as f32 * one);
                let size = vec2((x(one) - x(0.) - 1.).max(2.), (cell - 1.).clamp(2., 11.));
                let at = pos2(a, y(n.key) + (cell - size.y) / 2.);
                p.rect_filled(Rect::from_min_size(at, size), 1, c.gamma_multiply(0.35 + 0.65 * n.vel));
            }
        }
    }
    if let Some(now) = now {
        p.vline(x(now), r.y_range(), (1.5, fg));
    }
}
impl Studio {
    // The bar that a new channel starts at: where the open pattern plays, or the playhead.
    fn idea_bar(&self) -> usize {
        let t = self.p.tracks.get(self.sel).filter(|_| self.tab < 2 && !self.fx.master);
        let clip = t.and_then(|t| {
            let own = self.clip.and_then(|j| t.clips.get(j));
            own.or(t.clips.iter().find(|c| c.pat == self.pat && c.source.is_none()))
        });
        (clip.map_or(self.head, |c| c.at) / 16.).max(0.) as usize
    }
    pub fn open_ideas(&mut self) {
        let bar = self.idea_bar();
        let t = self.p.tracks.get(self.sel).filter(|t| !self.fx.master && !t.is_audio());
        let blank = t.filter(|t| t.patterns.get(self.pat).is_none_or(|p| p.is_empty()));
        let (drums, empty) = (t.is_some_and(kit), blank.is_some());
        let mine = self.idea_has_notes();
        let quiet = self.p.swing == 0.;
        let key = find_key(&self.p);
        let s = &mut self.ideas;
        s.open = true;
        s.bar = bar;
        // Nobody gets the idea of somebody else, and nobody gets the same one twice.
        s.set.seed = fresh();
        s.draw = true;
        s.spare.seed = fresh();
        if !s.ready {
            s.ready = true;
            s.set.swing = if quiet { s.set.look().swing } else { 0. };
        }
        if let Some((key, scale)) = key.filter(|_| !s.tuned) {
            (s.set.key, s.set.scale) = (key, scale);
        }
        s.aim(if mine {
            Target::Mine
        } else if empty {
            Target::Here
        } else {
            Target::New
        });
        if drums && s.set.part != Part::Drums && !mine {
            s.set.part = Part::Drums;
        }
    }
    // The open pattern has notes to change. The master can still be chosen in the Mixer
    // while the Piano Roll is open.
    fn idea_has_notes(&self) -> bool {
        (self.tab < 2 || !self.fx.master)
            && self.p.tracks.get(self.sel).is_some_and(|t| {
                !t.is_audio() && t.patterns.get(self.pat).is_some_and(|p| !p.is_empty())
            })
    }
    // The open channel can take this part.
    fn idea_fits_here(&self) -> bool {
        self.p.tracks.get(self.sel).is_some_and(|t| {
            let drums = self.ideas.set.part == Part::Drums;
            let foreign = t.instrument.as_ref().is_some_and(|s| s.native().is_none());
            !self.fx.master && !t.is_audio() && if drums { kit(t) || foreign } else { !kit(t) && drum(t).is_none() }
        })
    }
    pub(super) fn idea_target(&self) -> Target {
        match self.ideas.target {
            Target::Mine if self.idea_has_notes() => Target::Mine,
            // Its notes are gone, so there is only room for new ones.
            Target::Mine => Target::Here,
            Target::Here if self.idea_fits_here() => Target::Here,
            Target::Spread if self.ideas.set.part == Part::Drums && self.p.tracks.iter().any(|t| drum(t).is_some()) => Target::Spread,
            _ => Target::New,
        }
    }
    // Where the idea goes: selected channel and pattern, and the step where it starts.
    fn idea_spot(&self) -> ((usize, usize), f32) {
        let bar = self.ideas.bar as f32 * 16.;
        let first = |t: &Track| t.clips.iter().find(|c| c.pat == self.pat && c.source.is_none()).map(|c| c.at);
        match self.idea_target() {
            Target::New => {
                let pat = if self.tab == 0 || self.pattern_mode { self.pat } else { 0 };
                ((self.sel, pat), bar)
            }
            Target::Here | Target::Mine if self.sel >= self.p.tracks.len() => ((self.sel, self.pat), bar),
            Target::Here | Target::Mine => {
                let t = &self.p.tracks[self.sel];
                let own = self.clip.and_then(|j| t.clips.get(j)).filter(|c| c.pat == self.pat).map(|c| c.at);
                ((self.sel, self.pat), own.or(first(t)).unwrap_or(bar))
            }
            Target::Spread => {
                let at = self.p.tracks.iter().filter(|t| drum(t).is_some()).find_map(first);
                ((self.sel, self.pat), at.unwrap_or(bar))
            }
        }
    }
    // Steps that play in a loop while listening.
    pub fn idea_range(&self) -> Option<(f32, f32)> {
        self.ideas.listen?;
        let at = if self.pattern_mode { 0. } else { self.idea_spot().1 };
        Some((at, at + self.ideas.set.steps() as f32))
    }
    // What the engine plays while listening: the song with the idea already in place.
    pub fn idea_project(&self) -> Option<Project> {
        self.ideas.listen?;
        let (spot, at) = self.idea_spot();
        let mut p = self.p.clone();
        let got = place(&mut p, &self.ideas.set, &self.ideas.notes, self.idea_target(), spot, at)?;
        let solo = p.tracks.iter().any(|t| t.solo) || !self.ideas.with_song;
        for (i, t) in p.tracks.iter_mut().enumerate() {
            if got.contains(&i) {
                (t.mute, t.solo) = (false, solo);
            } else if !self.ideas.with_song {
                t.solo = false;
            }
        }
        Some(if self.pattern_mode { p.pattern(got[0], spot.1) } else { p })
    }
    fn send_idea(&mut self) {
        let p = self.idea_project();
        if let (Some(p), Some(a)) = (p, &mut self.a) {
            self.sync = !a.sync(&p);
        }
    }
    pub fn hear_idea(&mut self, on: bool) {
        if on == self.ideas.listening() || self.a.is_none() {
            return;
        }
        if on {
            let started = !self.playing();
            self.ideas.listen = Some((started, self.head));
            self.send_idea();
            self.update_zone();
            self.seek(self.idea_range().unwrap().0);
            if let Some(a) = self.a.as_ref().filter(|_| started) {
                // Stop, from any button, then returns to where the playhead was.
                let home = self.head * 15. * a.hz as f32 / self.p.bpm;
                a.state.origin.store(home as u64, Relaxed);
                self.tell_plugins(true);
                a.state.run.store(true, Relaxed);
            }
            return;
        }
        let (started, home) = self.ideas.listen.take().unwrap();
        self.ideas.cue = None;
        self.update_zone();
        self.sync = true;
        if started && self.playing() {
            self.tell_plugins(false);
            if let Some(a) = &self.a {
                a.state.run.store(false, Relaxed);
            }
            self.seek(home);
        }
    }
    pub fn refresh_idea(&mut self) {
        let ((sel, pat), at) = self.idea_spot();
        let target = self.idea_target();
        let skip = (target == Target::Here).then_some(sel);
        let view = if self.pattern_mode { View::Pattern(pat) } else { View::Song(at) };
        let own = self.p.tracks.get(sel).filter(|_| target == Target::Mine).map(|t| {
            let notes = t.patterns[pat].clone();
            let end = notes.iter().map(|n| n.at + n.len).fold(t.size, f32::max);
            vary::Own { notes, steps: end, fixed: rhythmic(t) }
        });
        let s = &mut self.ideas;
        if let Some(own) = &own {
            s.set.bars = ((own.steps / 16.).ceil() as usize).clamp(1, 256);
            s.set.part = if own.fixed { Part::Drums } else { Part::Melody };
        }
        s.around = around(&self.p, view, s.set.steps(), skip);
        let none = Around::default();
        let around = if s.follow { &s.around } else { &none };
        // An idea that was here before, or the tune as it is, is thrown away for another one.
        // Only right after the click: this runs on every frame, and the idea has to stay.
        let draw = std::mem::take(&mut s.draw);
        for left in (0..if draw { 16 } else { 1 }).rev() {
            s.notes = match &own {
                Some(own) => vary::vary(own, &s.set, around, s.keep),
                None => generate(&s.set, around),
            };
            let print = |notes: &[Note]| {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                notes.iter().for_each(|n| (n.at.to_bits(), n.key).hash(&mut h));
                h.finish()
            };
            let now = print(&s.notes);
            let same = own.as_ref().is_some_and(|o| print(&o.notes) == now);
            if !draw || left == 0 || !same && s.seen.insert(now) {
                break;
            }
            s.set.seed = fresh();
        }
    }
    // One change to the project, so a single undo takes it back.
    pub fn insert_idea(&mut self) {
        self.hear_idea(false);
        let target = self.idea_target();
        let ((sel, pat), at) = self.idea_spot();
        let Some(got) = place(&mut self.p, &self.ideas.set, &self.ideas.notes, target, (sel, pat), at) else {
            return;
        };
        let i = if target == Target::Spread && self.tab == 0 { sel } else { got[0] };
        self.select(i);
        self.show_pattern(i, pat);
        if self.tab > 1 {
            self.tab = 1;
            self.nav.piano = true;
        }
        self.expanded = false;
        self.changed = true;
        self.ideas.tuned = true;
        let name = PARTS.iter().find(|p| p.0 == self.ideas.set.part).unwrap().1;
        self.status = match target {
            Target::Mine => "Notes changed".into(),
            _ => format!("{name} inserted"),
        };
    }
    pub fn ideas_window(&mut self, ctx: &Context) {
        if self.ideas.listening() && (!self.playing() || self.recording()) {
            // Stopped from somewhere else.
            self.ideas.listen = Some((false, 0.));
            self.hear_idea(false);
        }
        let mut open = self.ideas.open;
        if !open && !Sheet::closing(ctx, "ideas") {
            return;
        }
        self.refresh_idea();
        let ac = self.accent();
        let w = 610f32.min(ctx.screen_rect().width() - 60.);
        let look = self.ideas.set.look();
        let ratio = self.p.bpm / look.bpm as f32;
        let near = |r: f32| (0.86..1.16).contains(&r);
        let mine = self.idea_target() == Target::Mine;
        let note = if mine || near(ratio) || near(ratio * 2.) || near(ratio / 2.) {
            String::new()
        } else {
            format!("{} is usually near {} bpm", look.name, look.bpm)
        };
        let target = self.idea_target();
        let ((sel, pat), at) = self.idea_spot();
        let here = self.idea_fits_here();
        let own = self.idea_has_notes();
        let spread = self.p.tracks.iter().any(|t| drum(t).is_some());
        let place = self.p.tracks.get(sel).map(|t| {
            let full = t.patterns.get(pat).is_some_and(|p| !p.is_empty());
            (t.name.clone(), full)
        });
        let now = self.idea_range().map(|(l, r)| (self.head - l).rem_euclid(r - l));
        let audio = self.a.is_some() && !self.recording();
        // Vault builds an instrument the first time it plays.
        let loading = now.is_some() && instrument(self.ideas.set.voice()).is_some_and(|s| {
            use crate::native::{vault, Kind};
            s.native() == Some(Kind::Vault) && vault::fetch(&s.data).bank().is_none()
        });
        let quiet = self.p.swing == 0.;
        let (mut hear, mut insert, mut again) = (None, false, false);
        let s = &mut self.ideas;
        Sheet::new("ideas", icon::DICE_FIVE, "Ideas").note(note).width(w).show(ctx, ac, &mut open, |ui| {
            if mine {
                ui.label("Keeps your tune and changes a part of it, in the same channel.");
            } else {
                let names = PARTS.map(|p| p.1);
                let on = PARTS.iter().position(|p| p.0 == s.set.part).unwrap();
                if let Some(i) = segments(ui, &names, on, w, ac) {
                    s.set.part = PARTS[i].0;
                }
            }
            let drums = s.set.part == Part::Drums;
            ui.add_space(4.);
            ui.horizontal(|ui| {
                let old = s.set.style;
                if !mine {
                    #[cfg(feature = "png")]
                    if std::env::var_os("RUSTLE_STYLES").is_some() {
                        let id = ui.make_persistent_id(Id::new("idea-style")).with("popup");
                        ui.memory_mut(|m| m.open_popup(id));
                    }
                    ComboBox::from_id_salt("idea-style").width(112.).height(420.).selected_text(look.name).show_ui(ui, |ui| {
                        for (group, names) in &GROUPS {
                            ui.add_space(3.);
                            ui.weak(*group);
                            for name in *names {
                                let i = LOOKS.iter().position(|l| l.name == *name).unwrap();
                                ui.choice(&mut s.set.style, i, *name);
                            }
                        }
                    });
                }
                if s.set.style != old {
                    if quiet {
                        s.set.swing = s.set.look().swing;
                    }
                    // As with a feeling: the chords of a song decide before the style does.
                    let bound = s.follow && !s.around.chords.is_empty();
                    if let Some(scale) = s.set.look().scale.filter(|_| !bound && s.set.feel == 0) {
                        s.set.scale = scale;
                        s.tuned = true;
                    }
                }
                if !drums {
                    let old = (s.set.key, s.set.scale);
                    ComboBox::from_id_salt("idea-key")
                        .width(50.)
                        .selected_text(crate::native::KEYS[s.set.key as usize])
                        .show_ui(ui, |ui| {
                            for (i, k) in crate::native::KEYS.iter().enumerate() {
                                ui.choice(&mut s.set.key, i as u8, *k);
                            }
                        });
                    ComboBox::from_id_salt("idea-scale")
                        .width(136.)
                        .selected_text(SCALES[s.set.scale].0)
                        .show_ui(ui, |ui| {
                            for (i, k) in SCALES.iter().enumerate() {
                                ui.choice(&mut s.set.scale, i, k.0);
                            }
                        });
                    s.tuned |= old != (s.set.key, s.set.scale);
                }
                if mine {
                    return;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let on = [1, 2, 4, 8].iter().position(|b| *b == s.set.bars).unwrap_or(2);
                    if let Some(i) = segments(ui, &["1 bar", "2 bars", "4 bars", "8 bars"], on, 224., ac) {
                        s.set.bars = [1, 2, 4, 8][i];
                    }
                });
            });
            if !drums {
                ui.add_space(3.);
                let names = FEELS.each_ref().map(|f| f.name);
                if let Some(i) = segments(ui, &names, s.set.feel, w, ac) {
                    s.set.feel = i;
                    // A song that already has chords keeps its scale. Own notes move to the new one.
                    let bound = !mine && s.follow && !s.around.chords.is_empty();
                    if let Some(scale) = FEELS[i].scale.filter(|_| !bound) {
                        s.set.scale = scale;
                        s.tuned = true;
                    }
                }
                ui.weak(format!("Feeling: {}", FEELS[s.set.feel].hint));
            }
            ui.add_space(3.);
            let none = Around::default();
            let chords = if mine { s.around.chords.clone() } else { s.set.harmony(if s.follow { &s.around } else { &none }) };
            let tall = (ctx.screen_rect().height() - if drums { 420. } else { 470. }).clamp(110., 170.);
            preview(ui, &s.set, &s.notes, &chords, now, w, tall);
            ui.add_space(3.);
            let half = (w - 19.) / 2.;
            ui.horizontal(|ui| {
                slide(ui, "Density", "How many notes", &mut s.set.density, half);
                ui.add_space(14.);
                let (name, hint) = if mine {
                    ("Change", "How much of your tune changes")
                } else {
                    ("Variation", "How far it moves away from the plain pattern")
                };
                slide(ui, name, hint, &mut s.set.variation, half);
            });
            ui.horizontal(|ui| {
                if mine {
                    return;
                }
                slide(ui, "Swing", "Delays every second sixteenth", &mut s.set.swing, half);
                ui.add_space(14.);
                slide(ui, "Humanize", "Small differences in timing and force", &mut s.set.human, half);
            });
            ui.horizontal(|ui| {
                let labels = if mine {
                    [("Keep rhythm", "Changes only which notes play"), ("Keep notes", "Changes only when they play")]
                } else if drums {
                    [("Keep kick and snare", "Another changes only hats, percussion and fills"),
                     ("Keep hats and fills", "Another changes only the kick and the snare")]
                } else {
                    [("Keep rhythm", "Another changes only the notes"),
                     ("Keep notes", "Another changes only the rhythm. The tune follows its new beats")]
                };
                for (on, (label, hint)) in s.keep.iter_mut().zip(labels) {
                    toggle(ui, on, label, ac).on_hover_text(hint);
                }
                let found = if s.set.part == Part::Bass { s.around.chords.len() + s.around.kicks.len() } else { s.around.chords.len() };
                if !drums && !mine && found > 0 {
                    toggle(ui, &mut s.follow, "Follow the song", ac).on_hover_text(
                        "Use the chords that already play in these bars. A bass follows the kick as well",
                    );
                }
                if !drums && !mine {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(DragValue::new(&mut s.set.octave).range(-2..=2).speed(0.03).custom_formatter(|v, _| if v == 0. { "0".into() } else { format!("{v:+.0}") }))
                            .on_hover_text("Octaves up or down");
                        txt(ui, "OCTAVE");
                    });
                }
            });
            ui.add_space(2.);
            ui.horizontal(|ui| {
                let mut list = vec![(Target::New, "New channel")];
                if own {
                    list.insert(0, (Target::Mine, "My notes"));
                }
                if here || mine {
                    list.push((Target::Here, if own { "Replace them" } else { "This pattern" }));
                }
                if drums && spread {
                    list.push((Target::Spread, "Drum channels"));
                }
                let on = list.iter().position(|t| t.0 == target).unwrap_or(0);
                let names: Vec<&str> = list.iter().map(|t| t.1).collect();
                if let Some(i) = segments(ui, &names, on, 112. * names.len() as f32, ac) {
                    s.aim(list[i].0);
                }
                ui.add_space(4.);
                match target {
                    Target::New => {
                        ui.weak(format!("{}{}, from bar", if loading { "Loading " } else { "" }, s.set.voice()));
                        // A project ends at bar 4096.
                        let last = 4097 - s.set.bars;
                        let mut bar = (s.bar + 1).min(last);
                        ui.add(DragValue::new(&mut bar).range(1..=last).speed(0.05));
                        s.bar = bar - 1;
                    }
                    Target::Mine => {
                        let name = place.clone().unwrap_or_default().0;
                        ui.add(Label::new(RichText::new(format!("Changes pattern {} of {name}", pat + 1)).weak()).truncate());
                    }
                    Target::Here => {
                        let (name, full) = place.clone().unwrap_or_default();
                        let text = if full { "Replaces" } else { "Writes to" };
                        ui.add(Label::new(RichText::new(format!("{text} pattern {} of {name}", pat + 1)).weak()).truncate());
                    }
                    Target::Spread => {
                        ui.weak(format!("Replaces pattern {}, bar {}", pat + 1, (at / 16.) as usize + 1));
                    }
                }
            });
            ui.add_space(6.);
            ui.separator();
            ui.add_space(3.);
            ui.horizontal(|ui| {
                let on = s.listen.is_some();
                let label = if on { format!("{}  Stop", icon::STOP) } else { format!("{}  Listen", icon::PLAY) };
                if ui.enabled_button(audio, Button::new(label).min_size(vec2(78., 29.)))
                    .on_disabled_hover_text("Needs an audio output, and no recording running")
                    .clicked()
                {
                    hear = Some(!on);
                }
                toggle(ui, &mut s.with_song, "With the song", ac).on_hover_text("Off plays the idea alone");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    insert = button(ui, if mine { "  Apply  " } else { "  Insert  " }, true, ac).clicked();
                    ui.add_space(4.);
                    let both = s.keep == [true; 2];
                    if ui
                        .enabled_button(!both, Button::new("Another").min_size(vec2(70., 29.)))
                        .on_disabled_hover_text("Rhythm and notes are both kept")
                        .clicked()
                    {
                        s.another();
                        again = true;
                    }
                    if ui
                        .enabled_button(!s.past.is_empty(), Button::new("Back").min_size(vec2(50., 29.)))
                        .on_hover_text("The idea before this one")
                        .clicked()
                    {
                        s.back();
                        again = true;
                    }
                    let mut seed = s.set.seed;
                    ui.add(DragValue::new(&mut seed).prefix("No. ").range(1..=u32::MAX).speed(0.1))
                        .on_hover_text("Number of this idea. The same number and settings always give the same notes");
                    if seed != s.set.seed {
                        let (beat, notes) = s.set.numbers();
                        s.set.seed = seed;
                        s.set.rhythm = s.keep[0].then_some(beat);
                        s.set.notes = s.keep[1].then_some(notes);
                    }
                });
            });
        });
        self.ideas.open = open;
        self.refresh_idea();
        if insert && open {
            self.insert_idea();
            self.ideas.open = false;
            return;
        }
        if !open {
            hear = Some(false);
        }
        if let Some(on) = hear {
            self.hear_idea(on);
        }
        if self.ideas.listening() {
            let ((sel, pat), at) = self.idea_spot();
            let s = &self.ideas;
            let cue = (s.set.clone(), s.around.clone(), self.idea_target(), (sel, pat), at, [s.follow, s.with_song, mine && s.keep[0], mine && s.keep[1]]);
            let ready = s.cue.as_ref() == Some(&cue);
            // Not on every step of a slider that is being dragged.
            if !ready && !ctx.input(|i| i.pointer.any_down()) {
                let first = s.cue.is_none();
                self.ideas.cue = Some(cue);
                if !first {
                    self.send_idea();
                    self.update_zone();
                    let (l, r) = self.idea_range().unwrap();
                    // Moving the playhead lets go of notes that the new idea does not have.
                    let stay = !again && (l..r).contains(&self.head);
                    self.seek(if stay { self.head } else { l });
                }
            }
        }
    }
}
// The way in, for the header of the Channel Rack and the Piano Roll.
pub fn entry(ui: &mut Ui, ac: Color32) -> bool {
    let wide = ui.available_width() > 150.;
    let text = format!("{}  {}", icon::MUSIC_NOTES_PLUS, if wide { "Melody ideas" } else { "Ideas" });
    ui.add(Button::new(RichText::new(text).size(13.).color(ac)).stroke((1., ac.gamma_multiply(0.6))))
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Writes melodies, chords, bass and drums, or changes the notes that are already here")
        .clicked()
}
