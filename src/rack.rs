// Channel Rack: one row for each sampler or synth, all playing the same pattern number.
use super::*;
use crate::editors::boxr;
use crate::ui::{rgb, sub, StudioButton as _, PAL};
use egui::*;
use egui_phosphor::regular as icon;

pub const AUDIO: [&str; 4] = ["wav", "ogg", "mp3", "flac"];
// Space for mute, pan, volume and the name before the first step.
pub const SIDE: f32 = 254.;

enum Edit {
    Step(usize, bool),
    Mute,
    Pan(f32),
    Level(f32),
    Name,
    Roll,
}
enum Job {
    Replace(PathBuf),
    Browse,
    Instrument,
    Fill(usize),
    Clear,
    Effects,
}
fn small_knob(ui: &Ui, center: Pos2, u: f32, zero: f32, c: Color32, id: Id) -> Response {
    let r = ui
        .interact(
            Rect::from_center_size(center, vec2(24., 26.)),
            id,
            Sense::click_and_drag(),
        )
        .on_hover_cursor(CursorIcon::ResizeVertical);
    let p = ui.painter();
    let (a, z) = (2.35, 7.07);
    let arc = |from: f32, to: f32, c: Color32| {
        p.add(Shape::line(
            (0..=20)
                .map(|k| center + Vec2::angled(from + (to - from) * k as f32 / 20.) * 9.5)
                .collect(),
            Stroke::new(2f32, c),
        ));
    };
    p.circle_filled(center, 8., ui.visuals().widgets.inactive.bg_fill);
    arc(a, z, sub(ui).gamma_multiply(0.35));
    let at = a + (z - a) * u;
    arc(a + (z - a) * zero, at, c);
    p.line_segment(
        [center + Vec2::angled(at) * 2., center + Vec2::angled(at) * 7.],
        (1.6, ui.visuals().text_color()),
    );
    r
}
use crate::moves::{dragged, Spot, TrackDrag};
impl Studio {
    pub fn add_sampler(&mut self, path: &std::path::Path) {
        match library::decode(path, self.p.bpm, 0.) {
            Ok(t) => {
                let mut t = Track::sampler(t);
                t.color = self.p.tracks.len() % PAL.len();
                let pat = self.pat;
                self.push(t);
                self.show_pattern(self.p.tracks.len() - 1, pat);
                self.tab = 0;
                self.status = "Sample added to the Channel Rack".into();
            }
            Err(e) => self.notice = Some(e),
        }
    }
    // Select a channel without leaving the pattern that is on screen.
    pub fn show_pattern(&mut self, i: usize, pat: usize) {
        if self.sel != i || self.fx.master {
            self.select(i);
        }
        let t = &mut self.p.tracks[i];
        if t.patterns.len() <= pat {
            t.patterns.resize_with(pat + 1, Vec::new);
        }
        self.pat = pat;
    }
    pub fn rack(&mut self, ui: &mut Ui) {
        let channels: Vec<usize> = (0..self.p.tracks.len())
            .filter(|&i| self.p.tracks[i].is_channel())
            .collect();
        let bounds = ui.available_rect_before_wrap();
        // A sample dropped anywhere outside a channel becomes a new one.
        let area = ui.interact(bounds, ui.id().with("rack-drop"), Sense::hover());
        let mut dropped: Vec<PathBuf> = vec![];
        if let Some(path) = area.dnd_release_payload::<PathBuf>() {
            dropped.push((*path).clone());
        }
        if area.contains_pointer() {
            dropped.extend(
                ui.input(|s| s.raw.dropped_files.clone())
                    .into_iter()
                    .filter_map(|f| f.path),
            );
        }
        dropped.retain(|p| {
            p.extension()
                .is_some_and(|e| AUDIO.iter().any(|a| e.eq_ignore_ascii_case(a)))
                || crate::preset::is_preset(p)
        });
        if channels.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space((bounds.height() * 0.5 - 74.).max(8.));
                ui.label(
                    RichText::new(icon::SQUARES_FOUR)
                        .size(30.)
                        .color(self.accent()),
                );
                ui.label(RichText::new("Add a sound to start a beat").size(17.));
                ui.weak("Drop a sample here, or choose one below");
                ui.add_space(8.);
                if ui.key_button(format!("{}   Add channel", icon::PLUS)).clicked() {
                    self.choose_instrument(None);
                }
            });
            for path in dropped {
                if crate::preset::is_preset(&path) {
                self.load_preset(path, None);
            } else {
                self.add_sampler(&path);
            }
            }
            return;
        }

        let steps = |t: &Track| (t.size.ceil() as usize).max(1);
        let most = channels
            .iter()
            .map(|&i| steps(&self.p.tracks[i]))
            .max()
            .unwrap();
        let h = 40.;
        let w = ((bounds.width() - 14. - SIDE) / 16.).clamp(20., 74.);
        let mut edit = None;
        let mut job = None;
        let mut command = None;
        let mut place = None;
        let mut hovered = false;
        ScrollArea::both()
            .auto_shrink([false, false])
            .id_salt("steps")
            .drag_to_scroll(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.;
                for &i in &channels {
                    let t = &self.p.tracks[i];
                    let c = crate::backdrop::hue(t.color);
                    let fg = ui.visuals().text_color();
                    let muted = sub(ui);
                    let (r, _) =
                        ui.allocate_exact_size(vec2(SIDE + most as f32 * w, h), Sense::hover());
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let id = ui.id().with(("channel", i));
                    let o = r.min;
                    let mid = r.center().y;
                    let on = i == self.sel && !self.fx.master;
                    let p = ui.painter_at(r);
                    p.rect_filled(
                        r,
                        5,
                        if on {
                            c.gamma_multiply(0.1)
                        } else {
                            ui.visuals().extreme_bg_color.gamma_multiply(0.5)
                        },
                    );

                    let lamp = pos2(o.x + 16., mid);
                    let led = ui
                        .interact(
                            Rect::from_center_size(lamp, vec2(26., 28.)),
                            id.with("mute"),
                            Sense::click(),
                        )
                        .on_hover_text(if t.mute { "Unmute" } else { "Mute" });
                    p.circle_filled(lamp, 6., if t.mute { rgb(58, 62, 70) } else { c });
                    if led.hovered() {
                        p.circle_stroke(lamp, 8., (1., fg));
                    }
                    if led.clicked() {
                        edit = Some((i, Edit::Mute));
                    }
                    let pan = small_knob(
                        ui,
                        pos2(o.x + 47., mid),
                        t.pan * 0.5 + 0.5,
                        0.5,
                        c,
                        id.with("pan"),
                    );
                    automation::ask(&pan, i, "Pan", -1., 1., t.pan);
                    let level = small_knob(
                        ui,
                        pos2(o.x + 76., mid),
                        (t.level / 2.).clamp(0., 1.).sqrt(),
                        0.,
                        c,
                        id.with("level"),
                    );
                    automation::ask(&level, i, "Volume", 0., 2., t.level);
                    if pan.dragged() {
                        let v = t.pan - pan.drag_delta().y * 0.012;
                        edit = Some((i, Edit::Pan(v.clamp(-1., 1.))));
                    } else if let n @ (..0. | 0.0001..) = crate::navigation::turn(&pan) {
                        edit = Some((i, Edit::Pan((t.pan + n * 0.05).clamp(-1., 1.))));
                    } else if pan.double_clicked() {
                        edit = Some((i, Edit::Pan(0.)));
                    }
                    if level.dragged() {
                        let u = (t.level / 2.).sqrt() - level.drag_delta().y * 0.006;
                        edit = Some((i, Edit::Level(2. * u.clamp(0., 1.).powi(2))));
                    } else if let n @ (..0. | 0.0001..) = crate::navigation::turn(&level) {
                        let u = (t.level / 2.).sqrt() + n * 0.02;
                        edit = Some((i, Edit::Level(2. * u.clamp(0., 1.).powi(2))));
                    } else if level.double_clicked() {
                        edit = Some((i, Edit::Level(1.)));
                    }
                    pan.on_hover_text(format!("Pan  {:+.0}%", t.pan * 100.));
                    level.on_hover_text(format!(
                        "Volume  {:+.1} dB",
                        20. * t.level.max(0.00001).log10()
                    ));

                    let plate = boxr(o, 96., 4., SIDE - 106., h - 8.);
                    let name = ui
                        .interact(plate, id.with("name"), Sense::click_and_drag())
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Click to select  ·  Double-click for the Piano Roll  ·  Right-click for options");
                    name.dnd_set_drag_payload(TrackDrag(i));
                    p.rect_filled(
                        plate,
                        5,
                        if name.hovered() {
                            ui.visuals().widgets.hovered.bg_fill
                        } else {
                            ui.visuals().widgets.inactive.bg_fill
                        },
                    );
                    p.rect_filled(boxr(plate.min, 0., 0., 4., plate.height()), 2, c);
                    let glyph = if t.instrument.is_none() && t.sound == Sound::Sample {
                        icon::WAVEFORM
                    } else if matches!(t.sound, Sound::Kick | Sound::Clap | Sound::Hat) {
                        icon::GRID_FOUR
                    } else {
                        icon::PIANO_KEYS
                    };
                    p.text(
                        pos2(plate.left() + 18., mid),
                        Align2::CENTER_CENTER,
                        glyph,
                        FontId::proportional(15.),
                        c,
                    );
                    let mut text = text::LayoutJob::simple_singleline(
                        t.name.clone(),
                        FontId::proportional(13.),
                        if t.mute { muted } else { fg },
                    );
                    text.wrap = text::TextWrapping::truncate_at_width(plate.width() - 38.);
                    let text = p.layout_job(text);
                    p.galley(pos2(plate.left() + 32., mid - text.size().y / 2.), text, fg);
                    if name.double_clicked() {
                        edit = Some((i, Edit::Roll));
                    } else if name.clicked() || name.secondary_clicked() {
                        edit = Some((i, Edit::Name));
                    }
                    name.context_menu(|ui| {
                        use crate::editors::TrackCommand as C;
                        ui.set_min_width(180.);
                        let pick = |ui: &mut Ui, label: &str| {
                            let hit = ui.key_button(label).clicked();
                            if hit {
                                ui.close_menu();
                            }
                            hit
                        };
                        if pick(ui, "Piano Roll") {
                            edit = Some((i, Edit::Roll));
                        }
                        if pick(ui, "Effects") {
                            job = Some((i, Job::Effects));
                        }
                        if pick(ui, "Change instrument…") {
                            job = Some((i, Job::Instrument));
                        }
                        if pick(ui, "Load another sample…") {
                            job = Some((i, Job::Browse));
                        }
                        ui.separator();
                        for n in [2, 4, 8] {
                            if pick(ui, &format!("Fill every {n} steps")) {
                                job = Some((i, Job::Fill(n)));
                            }
                        }
                        if pick(ui, "Clear pattern") {
                            job = Some((i, Job::Clear));
                        }
                        ui.separator();
                        for (label, cmd) in [
                            ("Rename", C::Rename),
                            ("Duplicate", C::Duplicate),
                            ("Save preset…", C::SavePreset),
                            ("Load preset…", C::LoadPreset),
                            ("Move up", C::Up),
                            ("Move down", C::Down),
                            ("Delete channel", C::Delete),
                        ] {
                            if pick(ui, label) {
                                command = Some((i, cmd));
                            }
                        }
                    });

                    let grid = boxr(o, SIDE, 0., steps(t) as f32 * w, h);
                    let b = ui.interact(grid, id.with("steps"), Sense::click());
                    let empty = vec![];
                    let notes = t.patterns.get(self.pat).unwrap_or(&empty);
                    let now = self.pattern_step(i);
                    let key = t.key();
                    let melodic = notes
                        .iter()
                        .any(|n| n.key != key || n.at.fract() != 0. || n.repeat > 1);
                    if melodic {
                        // Melodies are drawn as notes: a row of steps cannot show them.
                        p.rect_filled(grid.shrink2(vec2(2., 4.)), 4, crate::looks::deep(ui));
                        let lo = notes.iter().map(|n| n.key).min().unwrap() as f32;
                        let hi = notes.iter().map(|n| n.key).max().unwrap() as f32;
                        for n in notes {
                            let y = grid.bottom()
                                - 10.
                                - (n.key as f32 - lo) / (hi - lo).max(1.) * (h - 20.);
                            let x = grid.left() + n.at * w;
                            let len = (n.len * w - 1.).max(3.);
                            p.rect_filled(
                                Rect::from_min_size(pos2(x + 2., y - 1.5), vec2(len, 3.))
                                    .intersect(grid),
                                1,
                                c,
                            );
                        }
                        if let Some(x) = now {
                            p.vline(grid.left() + x * w, grid.y_range(), (1.5, fg));
                        }
                        if b.clicked() {
                            edit = Some((i, Edit::Roll));
                        }
                        b.clone().on_hover_text("Click to open the Piano Roll");
                    } else {
                        for k in 0..steps(t) {
                            let rect = boxr(o, SIDE + k as f32 * w + 2., 5., w - 4., h - 10.);
                            if !ui.is_rect_visible(rect) {
                                continue;
                            }
                            let note = notes.iter().find(|n| n.at as usize == k);
                            let fill = if let Some(n) = note {
                                c.gamma_multiply(0.5 + n.vel * 0.5)
                            } else if k / 4 % 2 == 0 {
                                if self.prefs.light {
                                    rgb(188, 196, 209)
                                } else {
                                    rgb(66, 73, 85)
                                }
                            } else if self.prefs.light {
                                rgb(212, 218, 228)
                            } else {
                                rgb(50, 55, 65)
                            };
                            p.rect_filled(rect, 4, fill);
                            if b.hover_pos().is_some_and(|v| rect.contains(v))
                                || now.is_some_and(|x| x as usize == k)
                            {
                                p.rect_stroke(rect, 4, (1.5, fg), StrokeKind::Inside);
                            }
                        }
                        if b.clicked() || b.secondary_clicked() {
                            if let Some(pos) = b.interact_pointer_pos() {
                                let k = ((pos.x - grid.left()) / w) as usize;
                                edit = Some((i, Edit::Step(k, b.secondary_clicked())));
                            }
                        }
                    }
                    if let Some(d) = dragged::<TrackDrag>(ui.ctx()).filter(|d| d.0 != i) {
                        let at = ui.ctx().pointer_interact_pos().unwrap_or_default();
                        if r.contains(at) {
                            let below = at.y > r.center().y;
                            let spot = if below { Spot::After(i) } else { Spot::Before(i) };
                            crate::moves::mark(&p, r, spot, false, c);
                            if ui.input(|i| i.pointer.any_released()) {
                                place = Some((d.0, spot));
                            }
                        }
                    }
                    let over = ui.rect_contains_pointer(r);
                    hovered |= over;
                    if over && DragAndDrop::has_payload_of_type::<PathBuf>(ui.ctx()) {
                        p.rect_stroke(r, 5, (2., c), StrokeKind::Inside);
                    }
                    if over && !dropped.is_empty() {
                        job = Some((i, Job::Replace(dropped.remove(0))));
                    }
                }
                ui.horizontal(|ui| {
                    ui.add_space(96.);
                    if ui
                        .key_button(format!("{}   Add channel", icon::PLUS))
                        .on_hover_text("Sample, synthesizer or VST3 instrument")
                        .clicked()
                    {
                        self.choose_instrument(None);
                    }
                    ui.weak("or drop samples here");
                });
            });
        if area.dnd_hover_payload::<PathBuf>().is_some() && !hovered {
            ui.painter()
                .rect_stroke(bounds, 6, (2., self.accent()), StrokeKind::Inside);
        }
        for path in dropped {
            if crate::preset::is_preset(&path) {
                self.load_preset(path, None);
            } else {
                self.add_sampler(&path);
            }
        }
        if let Some((i, spot)) = place {
            self.place_track(i, spot);
            return;
        }
        if let Some((i, cmd)) = command {
            self.track_command(i, cmd);
            return;
        }
        if let Some((i, edit)) = edit {
            self.edit_channel(i, edit);
        }
        if let Some((i, job)) = job {
            let pat = self.pat;
            self.show_pattern(i, pat);
            match job {
                Job::Replace(path) if crate::preset::is_preset(&path) => {
                    self.load_preset(path, Some(i))
                }
                Job::Replace(path) => self.replace_sample(i, path),
                Job::Instrument => self.choose_instrument(Some(i)),
                Job::Browse => {
                    if let Some(path) = FileDialog::new()
                        .add_filter("Sample", &AUDIO)
                        .pick_file()
                    {
                        self.replace_sample(i, path);
                    }
                }
                Job::Effects => {
                    self.tab = 2;
                    self.expanded = false;
                }
                Job::Clear | Job::Fill(_) => {
                    let (bpm, vel) = (self.p.bpm, self.vel);
                    let t = &mut self.p.tracks[i];
                    let len = t.step_len(bpm);
                    let key = t.key();
                    t.patterns[pat].clear();
                    if let Job::Fill(n) = job {
                        for k in (0..steps(t)).step_by(n) {
                            let mut note = Note::new(k as f32, key);
                            note.len = len;
                            note.vel = vel;
                            t.patterns[pat].push(note);
                        }
                    }
                    self.nav.note_ids.clear();
                    self.note = None;
                    self.changed = true;
                }
            }
        }
    }
    // Position inside the pattern while it plays, in steps.
    pub fn pattern_step(&self, i: usize) -> Option<f32> {
        self.playing().then(|| self.cursor_step(i))?
    }
    // Where the playhead sits inside the pattern, also while stopped.
    pub fn cursor_step(&self, i: usize) -> Option<f32> {
        let t = &self.p.tracks[i];
        if self.pattern_mode {
            return Some(self.head % t.size.max(1.));
        }
        t.clips
            .iter()
            .find(|c| {
                c.source.is_none()
                    && c.pat == self.pat
                    && self.head >= c.at
                    && self.head < c.at + c.len
            })
            .map(|c| self.head - c.at + c.offset)
    }
    fn edit_channel(&mut self, i: usize, edit: Edit) {
        let pat = self.pat;
        self.show_pattern(i, pat);
        self.nav.track_focus = false;
        self.nav.piano = false;
        let (bpm, vel) = (self.p.bpm, self.vel);
        let t = &mut self.p.tracks[i];
        match edit {
            Edit::Name => {
                self.nav.track_focus = true;
                return;
            }
            Edit::Roll => {
                self.tab = 1;
                self.expanded = false;
                self.nav.piano = true;
                return;
            }
            Edit::Mute => t.mute = !t.mute,
            Edit::Pan(v) => t.pan = v,
            Edit::Level(v) => t.level = v,
            Edit::Step(k, right) => {
                let (key, len) = (t.key(), t.step_len(bpm));
                let notes = &mut t.patterns[pat];
                let before = notes.len();
                notes.retain(|n| n.at as usize != k);
                self.nav.note_ids.clear();
                self.note = None;
                if notes.len() == before {
                    if right {
                        return;
                    }
                    let mut n = Note::new(k as f32, key);
                    n.vel = vel;
                    n.len = len;
                    notes.push(n);
                    if t.clips.is_empty() {
                        t.clips.push(Clip::new(0., t.size, pat));
                    }
                }
            }
        }
        self.changed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn channels_share_the_pattern_number() {
        let mut s = Studio::new(None);
        s.a = None;
        s.p.tracks = vec![Track::new(Sound::Kick, 0), Track::new(Sound::Hat, 1)];
        s.pat = 0;
        s.show_pattern(0, 1);
        s.edit_channel(0, Edit::Step(0, false));
        s.edit_channel(1, Edit::Step(4, false));
        assert_eq!((s.sel, s.pat), (1, 1));
        assert!(s.p.tracks.iter().all(|t| t.patterns[0].is_empty()));
        assert!(s.p.tracks.iter().all(|t| t.patterns[1].len() == 1));
        // Pattern playback carries both channels.
        let p = s.p.pattern(1, 1);
        assert!(p.tracks.iter().all(|t| t.clips.len() == 1 && t.clips[0].pat == 1));
        s.edit_channel(1, Edit::Step(4, false));
        assert!(s.p.tracks[1].patterns[1].is_empty());
        s.edit_channel(1, Edit::Step(4, true));
        assert!(s.p.tracks[1].patterns[1].is_empty());
        s.p.validate().unwrap();
    }
    #[test]
    fn a_sample_becomes_a_playable_channel() {
        let dir = std::env::temp_dir().join(format!("rustle-rack-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("hit.wav");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        for i in 0..4800 {
            w.write_sample(((i as f32 * 0.1).sin() * 20000.) as i16).unwrap();
        }
        w.finalize().unwrap();
        let mut s = Studio::new(None);
        s.a = None;
        s.add_sampler(&path);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(s.p.tracks.len(), 1);
        assert!(s.p.tracks[0].is_channel());
        s.edit_channel(0, Edit::Step(8, false));
        let mut e = Engine::new(&s.p, 48000);
        // Step 8 starts half a bar in.
        let step = 48000. * 15. / s.p.bpm;
        let loud = |e: &mut Engine, from: f32| {
            (0..2400)
                .map(|i| e.frame((from * step) as u64 + i, false)[0].abs())
                .fold(0., f32::max)
        };
        assert!(loud(&mut e, 0.) < 0.001);
        assert!(loud(&mut e, 8.) > 0.1);
    }
}
