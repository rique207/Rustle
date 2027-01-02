use super::*;
use crate::ui::StudioButton as _;
use egui::*;
use egui_phosphor::regular as icon;
use ui::*;
// One bar is 16 sequencer steps. Keep divisions aligned to musical boundaries.
fn ruler_spacing(bar: f32, min: f32) -> f32 {
    (min / bar.max(0.001)).log2().ceil().clamp(-6., 16.).exp2()
}
fn ruler(p: &Painter, r: Rect, bar: f32, offset: f32, bars: usize, muted: Color32) {
    let label_gap = ruler_spacing(bar, if bars >= 1000 { 78. } else { 60. });
    let tick = ruler_spacing(bar, 14.);
    let stride = (label_gap / tick).round() as usize;
    let dx = bar * tick;
    let start = (offset / dx).floor().max(0.) as usize;
    let end = (((offset + r.width()) / dx).ceil() as usize).min((bars as f32 / tick) as usize);
    let p = p.with_clip_rect(p.clip_rect().intersect(r));
    for n in start..end {
        let x = r.left() + n as f32 * dx - offset;
        let part = n as f32 * tick;
        let major = n % stride == 0;
        let whole = part.fract() == 0.;
        let beat = (part * 4.).fract() == 0.;
        if major && (n / stride) % 2 == 0 && label_gap >= 1. {
            p.rect_filled(
                Rect::from_min_size(pos2(x, r.top()), vec2(bar * label_gap, r.height())),
                0,
                muted.gamma_multiply(0.028),
            );
        }
        let alpha = if major && whole {
            0.28
        } else if whole {
            0.17
        } else if beat {
            0.115
        } else {
            0.055
        };
        p.vline(
            x,
            r.top() + if major { 0. } else { 21. }..=r.bottom(),
            (1., muted.gamma_multiply(crate::backdrop::grid(alpha))),
        );
        if major && x >= r.left() - 1. && x + 20. < r.right() {
            let measure = part as usize + 1;
            let pulse = (part.fract() * 4.) as usize + 1;
            let text = if whole {
                measure.to_string()
            } else if beat {
                format!("{measure}.{pulse}")
            } else {
                let subdivision = ((part * 4.).fract() / (label_gap * 4.)).round() as usize + 1;
                format!("{measure}.{pulse}.{subdivision}")
            };
            label(
                &p,
                pos2(x + 5., r.top() + 13.),
                text,
                if whole {
                    muted
                } else {
                    muted.gamma_multiply(0.85)
                },
                12.,
            );
        }
    }
}
#[test]
fn timeline_density() {
    for w in [0.35, 5., 12., 44., 110., 250., 800., 6000.] {
        let gap = ruler_spacing(w, 78.);
        let tick = ruler_spacing(w, 14.);
        assert!(w * gap >= 78. && w * tick >= 14.);
        assert!(gap >= tick && (gap / tick).fract() == 0.);
    }
}
pub fn boxr(o: Pos2, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(o + vec2(x, y), vec2(w, h))
}
pub fn label(p: &Painter, v: Pos2, s: impl ToString, c: Color32, size: f32) {
    p.text(v, Align2::LEFT_CENTER, s, FontId::proportional(size), c);
}
pub fn playhead(p: &Painter, x: f32, r: Rect, c: Color32) {
    if x >= r.left() && x <= r.right() {
        p.vline(x, r.y_range(), (1.5, c));
        p.add(Shape::convex_polygon(
            vec![
                pos2(x - 5., r.top()),
                pos2(x + 5., r.top()),
                pos2(x, r.top() + 7.),
            ],
            c,
            Stroke::NONE,
        ));
    }
}
pub fn snap(v: f32, g: f32) -> f32 {
    (v / g).round() * g
}
#[derive(Clone, Copy)]
pub(crate) enum TrackCommand {
    Rename,
    Duplicate,
    Child,
    Inspect,
    SavePreset,
    LoadPreset,
    Up,
    Down,
    Delete,
    // Shown in the Playlist, or only in the Mixer.
    Stage(bool),
}
// `stage` is set for a track without content: whether the Playlist shows it.
pub(crate) fn track_menu(head: &Response, recording: bool, stage: Option<bool>) -> Option<TrackCommand> {
    use TrackCommand::*;
    let mut result = None;
    head.context_menu(|ui| {
        ui.set_min_width(148.);
        for (label, cmd, key) in [
            ("Rename", Rename, "F2"),
            ("Inspector", Inspect, ""),
            ("Add subtrack", Child, ""),
            ("Duplicate", Duplicate, ""),
            ("Save preset…", SavePreset, ""),
            ("Load preset…", LoadPreset, ""),
            ("Move up", Up, ""),
            ("Move down", Down, ""),
            ("Delete track", Delete, "Del"),
        ] {
            if matches!(cmd, Delete) {
                ui.separator();
            }
            if ui
                .add_enabled(
                    !recording || matches!(cmd, Inspect),
                    Button::new(label).shortcut_text(key),
                )
                .clicked()
            {
                result = Some(cmd);
                ui.close_menu();
            }
            if let (Down, Some(on)) = (cmd, stage) {
                let name = if on { "Only in the Mixer" } else { "Show in Playlist" };
                let hint = "For a bus or a reverb track, where no clips go";
                if ui.add_enabled(!recording, Button::new(name)).on_hover_text(hint).clicked() {
                    result = Some(Stage(!on));
                    ui.close_menu();
                }
            }
        }
    });
    result
}
fn open_button() -> Button<'static> {
    let text = format!("{}  Open instrument", icon::ARROW_SQUARE_OUT);
    Button::new(text)
}
impl Studio {
    pub fn focus_track(&mut self, i: usize) {
        self.select(i);
        self.nav.track_focus = true;
        self.nav.piano = false;
    }
    pub fn track_command(&mut self, i: usize, cmd: TrackCommand) {
        use TrackCommand::*;
        if i >= self.p.tracks.len() {
            return;
        }
        self.focus_track(i);
        match cmd {
            Rename => self.rename_track(),
            Inspect => self.inspect_track(self.sel),
            Duplicate => {
                let t = &mut self.p.tracks[i];
                // The copy starts with the settings that are heard now.
                for slot in t.instrument.iter_mut().chain(&mut t.inserts) {
                    let _ = slot.capture();
                }
                let mut t = t.clone();
                t.name.push_str(" copy");
                (t.used, t.rec) = (false, false);
                t.instrument.iter_mut().chain(&mut t.inserts).for_each(host::Insert::part);
                self.push(t);
                self.fx.wake = true;
            }
            Child => self.add_child(i),
            SavePreset => self.save_preset(i),
            LoadPreset => self.browse_preset(i),
            Up => self.reorder(i, -1),
            Down => self.reorder(i, 1),
            Stage(on) => {
                self.p.tracks[i].bus = Some(!on);
                self.changed = true;
                self.status = if on { "Shown in the Playlist" } else { "Only in the Mixer now" }.into();
            }
            Delete => self.delete_track(),
        }
    }
    // From the Mixer. It gets no row in the Playlist.
    pub fn bus_track(&mut self) {
        let mut t = Track::new(Sound::Keys, self.p.tracks.len());
        let n = self.p.tracks.iter().filter(|t| t.bus == Some(true)).count() + 1;
        t.name = format!("Bus {n}");
        t.level = 1.;
        t.clips.clear();
        t.bus = Some(true);
        self.push(t);
    }
    pub fn empty_track(&mut self) {
        let mut t = Track::new(Sound::Keys, self.p.tracks.len());
        t.name = format!("Audio {}", self.p.tracks.len() + 1);
        t.level = 1.;
        t.clips.clear();
        self.push(t);
    }
    pub fn replace_sample(&mut self, i: usize, path: PathBuf) {
        let sample = match library::decode(&path, self.p.bpm, 0.) {
            Ok(t) => t,
            Err(e) => {
                self.notice = Some(e);
                return;
            }
        };
        let t = &mut self.p.tracks[i];
        let single = t.sound == Sound::Sample
            && t.patterns.len() == 1
            && t.patterns[0].len() == 1
            && t.clips.len() == 1
            && t.clips[0].source.is_none()
            && (t.clips[0].len - t.size).abs() < 0.0001
            && t.clips[0].offset == 0.;
        if single || t.clips.is_empty() && t.patterns.iter().all(Vec::is_empty) {
            let at = t.clips.first().map_or(0., |c| c.at);
            t.size = sample.size;
            t.patterns = sample.patterns;
            if single {
                t.clips[0].len = t.size;
            } else {
                t.clips = sample.clips;
            }
            self.p.bars = self
                .p
                .bars
                .max(((at + t.size) / 16.).ceil() as usize)
                .min(4096);
        }
        t.instrument = None;
        t.sound = Sound::Sample;
        t.audio = sample.audio;
        t.hz = sample.hz;
        t.peaks = sample.peaks;
        t.voice = sample.voice;
        t.name = sample.name;
        t.start = 0.;
        t.end = 1.;
        t.rev = false;
        self.select(i);
        self.changed = true;
    }
    pub fn playlist(&mut self, ui: &mut Ui) {
        let ac = self.accent();
        ui.horizontal(|ui| {
            self.grip(ui, 3, "Playlist");
            if ui
                .key_button("+ Audio")
                .on_hover_text("New empty audio track")
                .clicked()
            {
                self.empty_track();
            }
            ui.menu_button(format!("Add {}",icon::CARET_DOWN), |ui| {
                for (j, name) in ["Audio", "Subtrack", "Instrument", "Group"]
                    .iter()
                    .enumerate()
                {
                    if j == 2 {
                        if ui.key_button("Instrument…").clicked() {
                            self.choose_instrument(None);
                            ui.close_menu();
                        }
                        continue;
                    }
                    if j == 1 && self.p.tracks.is_empty() {
                        continue;
                    }
                    if ui.key_button(*name).clicked() {
                        ui.close_menu();
                        if j == 1 {
                            self.add_child(self.sel);
                            continue;
                        }
                        let mut t = Track::new(Sound::Keys, self.p.tracks.len());
                        t.clips.clear();
                        t.level = 1.;
                        t.name = format!("{} {}", name, self.p.tracks.len() + 1);
                        self.push(t);
                    }
                }
                ui.separator();
                if ui.key_button("Remove empty tracks").clicked() {
                    self.remove_empty_tracks();
                    ui.close_menu();
                }
            })
            .response
            .on_hover_text("New track");
            if self.zone.is_some()
                && ui
                    .key_button("Loop  ×")
                    .on_hover_text("Clear selection")
                    .clicked()
            {
                self.zone = None;
            }
            ui.spacing_mut().item_spacing.x = 3.;
            for (i, (glyph, hint, _)) in crate::navigation::TOOLS.into_iter().enumerate() {
                if button(ui, glyph, self.tool == i, ac)
                    .on_hover_text(crate::binds::hint(&self.prefs.keys, hint))
                    .clicked()
                {
                    self.tool = i
                }
            }
            ui.separator();
            if ui.available_width() > 560. {
                txt(ui, "BARS");
            }
            self.changed |= ui
                .add(DragValue::new(&mut self.p.bars).range(1..=4096))
                .changed();
            ui.separator();
            txt(ui, "SNAP");
            ComboBox::from_id_salt("snap")
                .width(59.)
                .selected_text(format!("1/{}", (16. / self.grid) as i32))
                .show_ui(ui, |ui| {
                    for n in [1, 2, 4, 8, 16, 32, 64] {
                        ui.choice(&mut self.grid, 16. / n as f32, format!("1/{n}"));
                    }
                });
            self.bounce_button(ui);
            if ui.available_width() > 100. {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    for (glyph, mul) in [
                        (icon::MAGNIFYING_GLASS_PLUS, 1.3),
                        (icon::MAGNIFYING_GLASS_MINUS, 1. / 1.3),
                    ] {
                        if button(ui, glyph, false, ac).clicked() {
                            let old = self.zoom;
                            self.zoom = (old * mul).clamp(1., 128.);
                            self.nav.offset.x *= self.zoom / old;
                        }
                    }
                });
            }
        });
        if self.p.tracks.is_empty() {
            self.fx.master = true;
            let bounds = ui.available_rect_before_wrap();
            let drop = ui.interact(bounds, ui.id().with("drop"), Sense::hover());
            let p = ui.painter_at(bounds);
            let muted = sub(ui);
            let bars = self.p.bars.max(1);
            let step = bounds.width() / bars as f32;
            p.rect_filled(bounds, 0, ui.visuals().extreme_bg_color);
            p.rect_filled(
                Rect::from_min_size(bounds.min, vec2(bounds.width(), 26.)),
                0,
                ui.visuals().widgets.inactive.bg_fill,
            );
            ruler(&p, bounds, step, 0., bars, muted);
            let center = bounds.center();
            p.text(
                center - vec2(0., 39.),
                Align2::CENTER_CENTER,
                icon::WAVEFORM,
                FontId::proportional(34.),
                ac,
            );
            p.text(
                center,
                Align2::CENTER_CENTER,
                "Drop audio or MIDI here",
                FontId::proportional(18.),
                ui.visuals().text_color(),
            );
            if ui
                .put(
                    Rect::from_center_size(center + vec2(0., 39.), vec2(128., 31.)),
                    Button::new("Import file…"),
                )
                .clicked()
            {
                self.browse();
            }
            let at = ui
                .input(|s| s.pointer.hover_pos())
                .filter(|pos| bounds.contains(*pos))
                .map_or(0., |pos| {
                    snap((pos.x - bounds.left()) * 16. / step, self.grid)
                });
            if let Some(path) = drop.dnd_release_payload::<PathBuf>() {
                self.import((*path).clone(), at);
                return;
            }
            let files = ui.input(|i| i.raw.dropped_files.clone());
            self.import_all(files.into_iter().filter_map(|f| f.path).collect(), at, None);
            return;
        }
        let size = ui.available_size().max(vec2(300., 90.));
        let (r, b) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let left = 232.;
        // A recording may go on past the last bar.
        let now = if self.recording() && !self.pattern_mode { (self.head / 16.) as usize + 1 } else { 0 };
        let bars = if now > self.p.bars { now.next_multiple_of(8).min(4096) } else { self.p.bars };
        let mut drop = None;
        let base = ((size.x - left) / (bars * 16) as f32).max(0.35);
        let n = self.p.tracks.len();
        let mut children = vec![false; n];
        for i in 0..n {
            children[i] = self.p.has_children(i) || !self.p.automation(i).is_empty();
        }
        // Every row is a track, or an automation clip right below its track.
        // `lanes` holds the tracks alone and `owners` the track that each row belongs to.
        let mut keys = vec![];
        let mut rows = Vec::with_capacity(n);
        let mut owners = Vec::with_capacity(n);
        let mut lanes = Vec::with_capacity(n);
        let mut visual = vec![-100000f32; n];
        let mut depth = vec![0usize; n];
        for (i, d) in self.p.rows(&self.nav.folded) {
            visual[i] = rows.len() as f32;
            depth[i] = d;
            lanes.push(i);
            rows.push(i);
            owners.push(i);
            if !self.nav.folded.contains(&i) {
                for key in self.p.automation(i) {
                    rows.push(crate::automation::ROW + keys.len());
                    owners.push(i);
                    keys.push((key, rows.len() - 1));
                }
            }
        }
        // The automation of a track that is only in the Mixer.
        for i in (0..n).filter(|&i| self.p.tracks[i].offstage()) {
            for key in self.p.automation(i) {
                rows.push(crate::automation::ROW + keys.len());
                owners.push(usize::MAX);
                keys.push((key, rows.len() - 1));
            }
        }
        for key in self.p.automation(usize::MAX) {
            rows.push(crate::automation::ROW + keys.len());
            owners.push(usize::MAX);
            keys.push((key, rows.len() - 1));
        }
        let drag = self.nav.gesture.as_ref().is_some_and(|g| g.3 == 3);
        let temp = drag && self.nav.drag_home.is_some_and(|v| v.2);
        let base_row = ((size.y - 33.) / rows.len().saturating_sub(temp as usize).max(1) as f32)
            .clamp(61., 96.);
        if self.nav.vertical == 0. {
            self.nav.vertical = 1.
        }
        let mouse = ui.input(|s| s.pointer.interact_pos()).unwrap_or_default();
        let (m, d) = if crate::navigation::over_knob(ui.ctx()) {
            Default::default()
        } else {
            crate::navigation::wheel(ui)
        };
        if b.contains_pointer() && d != 0. {
            let px = mouse.x - r.left() - left;
            if m.ctrl {
                let old = self.zoom;
                self.zoom = (old * 1.22f32.powf(d)).clamp(1., 128.);
                self.nav.offset.x = (self.nav.offset.x + px) * self.zoom / old - px;
            } else if m.shift && px < 0. {
                let i = ((mouse.y - r.top() - 26. + self.nav.offset.y)
                    / (base_row * self.nav.vertical))
                    .floor() as usize;
                if let Some(&i) = rows.get(i).filter(|&&i| i < n) {
                    self.reorder(i, if d > 0. { -1 } else { 1 })
                }
            } else if m.shift || ui.input(|i| i.raw_scroll_delta.x != 0.) {
                self.nav.offset.x -= d * 94.
            } else if m.alt {
                self.nav.vertical = (self.nav.vertical * 1.15f32.powf(d)).clamp(0.65, 4.)
            } else {
                self.nav.offset.y -= d * 48.
            }
        }
        if b.dragged_by(PointerButton::Middle)
            || ui.input(|s| {
                s.pointer.middle_down() && s.pointer.press_origin().is_some_and(|x| r.contains(x))
            })
        {
            self.nav.offset -= ui.input(|i| i.pointer.delta());
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }
        let row = base_row * self.nav.vertical;
        let step = base * self.zoom;
        let content = bars as f32 * 16. * step;
        let view = size.x - left;
        let max_x = (content - view + view * 0.55).max(0.);
        self.nav.offset.x = self.nav.offset.x.clamp(0., max_x);
        let extra = if drag && !temp { 1 } else { 0 };
        if drag && ui.input(|s| s.pointer.primary_down()) {
            if mouse.y > r.bottom() - 23. {
                self.nav.offset.y += 10.;
                ui.ctx().request_repaint();
            }
            if mouse.y < r.top() + 37. {
                self.nav.offset.y -= 10.;
                ui.ctx().request_repaint();
            }
        }
        if self.taping() {
            if let Some(&v) = visual.get(self.recording_lane) {
                self.nav.offset.y = self
                    .nav
                    .offset
                    .y
                    .max(row * (v + 1.) + 33. - size.y)
                    .min(row * v);
            }
        }
        if let Some(key) = self.nav.reveal.take() {
            if let Some(&(_, v)) = keys.iter().find(|k| k.0 == key) {
                self.nav.offset.y = self
                    .nav
                    .offset
                    .y
                    .max(row * (v + 1) as f32 + 33. - size.y)
                    .min(row * v as f32);
            }
        }
        self.nav.offset.y = self.nav.offset.y.clamp(
            0.,
            (row * (rows.len() + extra).max(1) as f32 + 33. - size.y).max(0.),
        );
        let ox = self.nav.offset.x;
        let oy = self.nav.offset.y;
        let p = ui.painter_at(r);
        let o = r.min;
        let body = Rect::from_min_max(o + vec2(left, 26.), r.max - vec2(0., 7.));
        let grid = p
            .with_clip_rect(Rect::from_min_max(o + vec2(left, 0.), r.max).intersect(p.clip_rect()));
        let bg = ui.visuals().extreme_bg_color;
        let fg = ui.visuals().text_color();
        let muted = sub(ui);
        p.rect_filled(r, 6, bg);
        label(
            &p,
            o + vec2(12., 13.),
            format!("{n} tracks"),
            muted,
            11.,
        );
        ruler(
            &grid,
            Rect::from_min_max(o + vec2(left, 0.), r.max),
            16. * step,
            ox,
            bars,
            muted,
        );
        for &i in &lanes {
            let t = &self.p.tracks[i];
            let y = 26. + row * visual[i] - oy;
            let p = ui.painter_at(Rect::from_min_max(o + vec2(0., 26.), r.max - vec2(0., 7.)));
            let col = crate::backdrop::hue(t.color);
            let header = boxr(o, 0., y, left - 2., row - 2.);
            if !ui.is_rect_visible(header) && !ui.is_rect_visible(boxr(o, left, y, r.width(), row))
            {
                continue;
            }
            let indent = depth[i].min(4) as f32 * 8.;
            let group = children[i];
            let cy = header.center().y;
            let x = o.x;
            let dense = row < 54.;
            p.rect_filled(header, 0, ui.visuals().panel_fill);
            if self.sel == i {
                p.rect_filled(header, 0, fg.gamma_multiply(0.09));
            }
            p.rect_filled(boxr(o, left - 6., y, 4., row - 2.), 0, col);
            for (j, on) in [t.mute, t.solo].into_iter().enumerate() {
                let tile = boxr(
                    o,
                    0.,
                    y + j as f32 * (row - 2.) * 0.5,
                    29.,
                    (row - 3.) * 0.5,
                );
                p.rect_filled(
                    tile.shrink(1.),
                    5,
                    if on {
                        if j == 0 {
                            PAL[7]
                        } else {
                            PAL[2]
                        }
                    } else {
                        bg
                    },
                );
                p.text(
                    tile.center(),
                    Align2::CENTER_CENTER,
                    if j == 0 { "M" } else { "S" },
                    FontId::proportional(12.),
                    if on { Color32::BLACK } else { fg },
                );
            }
            let glyph = if group {
                if self.nav.folded.contains(&i) {
                    icon::CARET_RIGHT
                } else {
                    icon::CARET_DOWN
                }
            } else {
                crate::badge::glyph(t.icon).unwrap_or_else(|| crate::badge::usual(t))
            };
            // The arrow of a group stays, and its own symbol comes after it.
            let own = crate::badge::glyph(t.icon).filter(|_| group);
            let title_y = cy - if dense { 8. } else { 13. };
            p.text(
                pos2(x + 46. + indent, title_y),
                Align2::CENTER_CENTER,
                glyph,
                FontId::proportional(17.),
                col,
            );
            if let Some(parent) = t.routing.parent {
                p.vline(
                    x + 30. + indent * 0.5,
                    header.y_range(),
                    (2., crate::backdrop::hue(self.p.tracks[parent].color)),
                );
            }
            if let Some(g) = own {
                p.text(pos2(x + 69. + indent, title_y), Align2::CENTER_CENTER, g, FontId::proportional(16.), col);
            }
            // Only a track of its own can hold recordings.
            let main = t.routing.parent.is_none();
            let room = if own.is_some() { 20. } else { 0. };
            if main {
                let c = pos2(x + 212., title_y);
                let red = Color32::from_rgb(232, 48, 56);
                // Gray until it is on, and then only the dot is red.
                p.circle_stroke(c, 7., (1.2, muted.gamma_multiply(0.8)));
                p.circle_filled(c, 3., if t.rec { red.gamma_multiply(0.7) } else { muted.gamma_multiply(0.6) });
            }
            label(
                &p,
                pos2(x + 62. + indent + room, title_y),
                crate::lang::own(&t.name)
                    .chars()
                    .take(((136. - indent - room) / 7.) as usize)
                    .collect::<String>(),
                if t.mute { muted } else { fg },
                14.,
            );
            let line = cy + if dense { 8. } else { 12. };
            let from = x + 44. + indent;
            let to = x + 164.;
            let level = from + (to - from) * (t.level / 2.).clamp(0., 1.).sqrt();
            p.line_segment([pos2(from, line), pos2(to, line)], (3., bg));
            p.line_segment([pos2(from, line), pos2(level, line)], (3., muted));
            p.circle_filled(pos2(level, line), 5., fg);
            let knob = pos2(x + 199., line);
            p.circle_filled(knob, if dense { 7. } else { 10. }, bg);
            let a = Vec2::angled(-std::f32::consts::FRAC_PI_2 + t.pan * 2.35);
            p.line_segment([knob, knob + a * 8.], (2., fg));
            if !dense {
                label(&p, knob - vec2(18., 0.), "L", muted, 9.);
                label(&p, knob + vec2(13., 0.), "R", muted, 9.);
            }
            let peak = self
                .peaks
                .get(i)
                .copied()
                .unwrap_or_default()
                .clamp(0., 1.)
                .sqrt();
            p.vline(
                x + left - 4.,
                header.bottom() - header.height() * peak..=header.bottom(),
                (3., fg),
            );
            p.hline(
                r.x_range(),
                o.y + y + row - 1.,
                (1., muted.gamma_multiply(0.12)),
            );
            for (j, c) in t.clips.iter().enumerate() {
                let x = left + c.at * step - ox;
                let cr = boxr(o, x + 1., y + 2., (c.len * step - 2.).max(2.), row - 5.);
                if !body.intersects(cr) || !ui.is_rect_visible(cr) {
                    continue;
                }
                let pc = p.with_clip_rect(cr.intersect(p.clip_rect()).intersect(body));
                let color = if t.mute || c.muted { muted } else { col };
                let over = b.hover_pos().is_some_and(|v| cr.contains(v));
                let hover =
                    ui.ctx()
                        .animate_bool_with_time(ui.id().with(("clip", i, j)), over, 0.12);
                let selected = self.sel == i && self.clip == Some(j);
                let src = c.source.as_deref().unwrap_or(t);
                let sample = src.sound == Sound::Sample;
                // Sound, notes and automation share one look: the name on a colored strip
                // and the contents in the same color on a see-through ground.
                pc.rect_filled(cr, 3, color.gamma_multiply(0.105 + hover * 0.055));
                pc.rect_stroke(cr, 3, (1., color.gamma_multiply(0.6)), StrokeKind::Inside);
                pc.rect_filled(
                    Rect::from_min_size(cr.min, vec2(cr.width(), 16.)),
                    CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 },
                    color.gamma_multiply(0.84 + hover * 0.12),
                );
                if selected {
                    pc.rect_stroke(cr, 3, (2., fg), StrokeKind::Inside);
                }
                label(
                    &pc,
                    cr.min + vec2(5., 8.),
                    if cr.width() > 95. {
                        format!(
                            "{}  ·  {}",
                            crate::lang::own(&src.name)
                                .chars()
                                .take(((cr.width() - 29.) / 6.) as usize)
                                .collect::<String>(),
                            c.pat + 1
                        )
                    } else if cr.width() > 49. {
                        format!(
                            "{} {}",
                            crate::lang::own(&src.name)
                                .split_whitespace()
                                .next()
                                .unwrap_or("")
                                .chars()
                                .take(((cr.width() - 18.) / 6.2) as usize)
                                .collect::<String>(),
                            c.pat + 1
                        )
                    } else {
                        format!("{}", c.pat + 1)
                    },
                    rgb(17, 19, 24),
                    11.5,
                );
                if !sample && self.playing() && self.head >= c.at && self.head < c.at + c.len {
                    pc.rect_filled(cr, 3, color.gamma_multiply(0.12));
                }
                let mid = cr.center().y + 7.;
                let h = cr.height() - 19.;
                if let Some((text, part)) = self.co_arriving(&src.audio) {
                    // What can be seen of the clip, so that it is also read far into a long one.
                    let seen = cr.intersect(body);
                    let at = pos2(seen.left() + 8., mid - 4.);
                    label(&pc, at, text, fg, 12.);
                    let bar = Rect::from_min_size(pos2(at.x, mid + 7.), vec2((seen.width() - 16.).clamp(0., 220.), 4.));
                    pc.rect_filled(bar, 2, color.gamma_multiply(0.3));
                    let fill = part.map_or_else(
                        || {
                            // How long it takes is not known, so a piece of it runs along.
                            let u = (ui.input(|i| i.time) as f32 * 0.6).fract();
                            Rect::from_min_size(bar.min + vec2(bar.width() * 0.75 * u, 0.), vec2(bar.width() * 0.25, 4.))
                        },
                        |u| bar.with_max_x(bar.left() + bar.width() * u),
                    );
                    pc.rect_filled(fill, 2, color);
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
                } else if src.sound == Sound::Sample {
                    let count = src.audio.len();
                    let scale = src.hz as f32 * 15. / self.p.bpm / step;
                    // Anchor bins to the clip, never to the viewport. A one-pixel
                    // scroll must not select different source samples for every peak.
                    let ppp = ui.ctx().pixels_per_point();
                    let pixel = |x: f32| (x * ppp).round() / ppp;
                    let mid = pixel(mid);
                    let a = (pc.clip_rect().left() - cr.left()).max(0.) as usize;
                    let z = (pc.clip_rect().right() - cr.left()).max(0.) as usize;
                    pc.hline(cr.x_range(), mid, (1. / ppp, color.gamma_multiply(0.82)));
                    let mut mesh = Mesh::default();
                    let stride = 5usize;
                    // One extra bin seeds a finite two-tap filter at the left edge.
                    let begin = (a / stride).saturating_sub(1) * stride;
                    mesh.reserve_vertices(((z.saturating_sub(begin)) / stride + 3) * 2);
                    let mut prev = None;
                    for k in (begin..=z + stride).step_by(stride) {
                        let n = ((k as f64 / step as f64 + c.offset as f64) * src.hz as f64 * 15.
                            / self.p.bpm as f64
                            + src.start as f64 * count as f64)
                            as usize;
                        if n >= count || n as f32 >= src.end * count as f32 {
                            break;
                        }
                        let end = n
                            .saturating_add((scale * stride as f32).ceil() as usize)
                            .min(count)
                            .max(n + 1);
                        let [lo, hi] = src.range(n, end);
                        let pos = c.at + k as f32 / step;
                        let gain = c.envelope(pos) * t.gain(pos) * t.level;
                        let raw = (hi.abs().max(lo.abs()) * gain).clamp(0., 1.) * h.max(0.) * 0.49;
                        let amp = if raw < 0.4 {
                            0.
                        } else {
                            pixel(raw * 0.68 + prev.unwrap_or(raw) * 0.32)
                        };
                        prev = Some(raw);
                        let x = pixel(cr.left() + k as f32);

                        let j = mesh.vertices.len() as u32;
                        mesh.colored_vertex(pos2(x, mid - amp), color);
                        mesh.colored_vertex(pos2(x, mid + amp), color);
                        if j >= 2 {
                            mesh.add_triangle(j - 2, j - 1, j);
                            mesh.add_triangle(j, j - 1, j + 1);
                        }
                    }
                    pc.add(Shape::mesh(mesh));
                } else {
                    let notes = &t.patterns[c.pat];
                    let low = notes.iter().map(|n| n.key).min().unwrap_or(0);
                    let high = notes.iter().map(|n| n.key).max().unwrap_or(0);
                    // One mesh for all notes: a song shows thousands of them.
                    let ppp = ui.ctx().pixels_per_point();
                    let pixel = |x: f32| (x * ppp).round() / ppp;
                    let mut mesh = Mesh::default();
                    let mut put = |x: f32, y: f32, w: f32, h: f32| {
                        let (x, y) = (pixel(x), pixel(y));
                        let size = vec2(pixel(w).max(1. / ppp), pixel(h).max(1. / ppp));
                        mesh.add_colored_rect(Rect::from_min_size(pos2(x, y), size), color);
                    };
                    let sight = pc.clip_rect();
                    for n in notes {
                        let xx = o.x + x + (n.at - c.offset) * step;
                        if xx > sight.right() || xx + (n.len * step).max(12.) < sight.left() {
                            continue;
                        }
                        let yy = if high == low {
                            mid
                        } else {
                            mid + h * (0.39 - 0.78 * (n.key - low) as f32 / (high - low) as f32)
                        };
                        if matches!(t.sound, Sound::Kick | Sound::Clap | Sound::Hat) {
                            let amp = h * 0.46 * n.vel;
                            for a in 0..5 {
                                let d = amp * (1. - a as f32 / 5.);
                                put(xx + 2.4 + a as f32 * 1.6, yy - d, 1., 2. * d);
                            }
                        } else {
                            put(xx + 2., yy - 1.5, (n.len * step - 2.).max(2.), 3.);
                        }
                    }
                    pc.add(Shape::mesh(mesh));
                }
                if c.fade > 0. || c.out > 0. {
                    let mut pts = vec![];
                    for (start, len) in [(0., c.fade), (c.len - c.out, c.out)] {
                        if len <= 0. {
                            continue;
                        }
                        for k in 0..=48 {
                            let u = start + len * k as f32 / 48.;
                            let g = c.envelope(c.at + u) / c.gain.max(0.0001);
                            pts.push(pos2(
                                cr.left() + u / c.len * cr.width(),
                                cr.bottom() - 2. - g * (cr.height() - 6.),
                            ));
                        }
                        pc.add(Shape::line(
                            std::mem::take(&mut pts),
                            Stroke::new(1.5f32, Color32::WHITE),
                        ));
                    }
                }
                if over
                    || self.sel == i && self.clip == Some(j)
                    || self
                        .nav
                        .gesture
                        .as_ref()
                        .is_some_and(|g| g.0 == i && g.1 == j)
                {
                    for (k, v) in crate::navigation::handles(cr, c, step)
                        .into_iter()
                        .enumerate()
                    {
                        if !v.is_finite() {
                            continue;
                        }
                        let rad = if k == 2 { 4.5 } else { 3.8 };
                        pc.circle_filled(v, rad + 1.3, Color32::BLACK);
                        pc.circle_filled(
                            v,
                            rad,
                            if mouse.distance(v) < 8. {
                                ac
                            } else {
                                Color32::WHITE
                            },
                        );
                    }
                    if cr.width() > 100. {
                        label(
                            &pc,
                            cr.center_bottom() + vec2(8., -7.),
                            format!("{:+.1} dB", 20. * c.gain.max(0.001).log10()),
                            Color32::WHITE,
                            10.,
                        );
                    }
                }
            }
        }
        if let Some(a) = &self.a {
            if let Some((_, _, frames, at)) = &a.rec {
                let x = o.x + left + *at * step - ox;
                let y =
                    o.y + 28. + row * visual.get(self.recording_lane).copied().unwrap_or(0.) - oy;
                let scale = a.hz as f32 * 15. / self.p.bpm / step;
                let w = frames.len() as f32 / scale;
                let cr = Rect::from_min_size(pos2(x, y), vec2(w.max(2.), row - 5.));
                let live = grid.with_clip_rect(body.intersect(cr));
                live.rect_filled(cr, 3, rgb(92, 35, 42));
                live.rect_filled(Rect::from_min_size(cr.min, vec2(w, 14.)), 2, PAL[7]);
                live.text(
                    cr.min + vec2(4., 1.),
                    Align2::LEFT_TOP,
                    "REC",
                    FontId::monospace(11.),
                    Color32::BLACK,
                );
                let mid = cr.center().y + 6.;
                let h = (cr.height() - 16.).max(2.) * 0.49;
                for k in ((body.left() - x).max(0.) as usize)
                    ..((body.right() - x).min(w).max(0.) as usize)
                {
                    let first = (k as f32 * scale / 64.) as usize;
                    let end = (((k + 1) as f32 * scale / 64.).ceil() as usize)
                        .min(self.record_peaks.len());
                    if first >= end {
                        continue;
                    }
                    let [lo, hi] = self.record_peaks[first..end]
                        .iter()
                        .fold([0f32; 2], |q, f| [q[0].min(f[0]), q[1].max(f[1])]);
                    live.vline(
                        ((x + k as f32) * ui.ctx().pixels_per_point()).round()
                            / ui.ctx().pixels_per_point(),
                        mid - h * hi.max(0.01)..=mid - h * lo.min(-0.01),
                        (1.2, rgb(255, 195, 181)),
                    );
                }
            }
        }
        for &(key, v) in &keys {
            let rect = boxr(o, 0., 26. + row * v as f32 - oy, size.x, row);
            self.automation_row(ui, key, rect, body, left, step);
        }
        let track = Rect::from_min_size(r.left_bottom() + vec2(left, -6.), vec2(view, 5.));
        p.rect_filled(track, 2, bg);
        let width = view * view / (view + max_x);
        p.rect_filled(
            Rect::from_min_size(
                track.min + vec2((view - width) * ox / max_x.max(1.), 0.),
                vec2(width, 5.),
            ),
            2,
            muted,
        );
        playhead(
            &p,
            o.x + left + self.head * step - ox,
            Rect::from_min_max(o + vec2(left, 0.), r.max),
            ac,
        );
        let (origin, pressed, down, ctrl, right) = ui.input(|s| {
            (
                s.pointer.press_origin(),
                s.pointer.primary_pressed(),
                s.pointer.primary_down(),
                s.modifiers.ctrl,
                s.pointer.secondary_down(),
            )
        });
        let mut group = false;
        let mut action = None;
        for &i in &lanes {
            let rect = boxr(o, 0., 26. + row * visual[i] - oy, left - 2., row - 2.).intersect(
                Rect::from_min_max(pos2(o.x, body.top()), pos2(o.x + left, body.bottom())),
            );
            if !rect.is_positive() {
                continue;
            }
            let head = ui
                .interact(rect, ui.id().with(("track-header", i)), Sense::click_and_drag())
                .on_hover_cursor(CursorIcon::PointingHand);
            if head.clicked() || head.secondary_clicked() {
                self.focus_track(i);
                if head.clicked() {
                    let x = mouse.x - o.x;
                    let t = &mut self.p.tracks[i];
                    if x < 30. {
                        if mouse.y < o.y + 26. + row * (visual[i] + 0.5) - oy {
                            t.mute = !t.mute;
                        } else {
                            t.solo = !t.solo;
                        }
                        self.changed = true;
                        self.nav.track_focus = false;
                    } else if children[i] && x < 58. + 8. * depth[i].min(4) as f32 {
                        if !self.nav.folded.remove(&i) {
                            self.nav.folded.insert(i);
                        }
                    } else if head.double_clicked() {
                        self.inspect_track(i)
                    }
                }
            }
            let cy = o.y + 26. + row * visual[i] - oy + (row - 2.) * 0.5;
            let line = cy + if row < 54. { 8. } else { 12. };
            let first = o.x + 44. + 8. * depth[i].min(4) as f32;
            for (k, (start, end)) in [(first, o.x + 164.), (o.x + 185., o.x + 213.)]
                .into_iter()
                .enumerate()
            {
                let area =
                    Rect::from_min_max(pos2(start - 4., line - 9.), pos2(end + 4., line + 9.))
                        .intersect(rect);
                if !area.is_positive() {
                    continue;
                }
                let b = ui
                    .interact(
                        area,
                        ui.id().with(("channel-control", i, k)),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(if k == 0 {
                        CursorIcon::ResizeHorizontal
                    } else {
                        CursorIcon::ResizeVertical
                    });
                let t = &mut self.p.tracks[i];
                let n = crate::navigation::turn(&b);
                if n != 0. {
                    if k == 0 {
                        t.level = 2. * ((t.level / 2.).sqrt() + n * 0.02).clamp(0., 1.).powi(2);
                    } else {
                        t.pan = (t.pan + n * 0.05).clamp(-1., 1.);
                    }
                    self.changed = true;
                }
                if b.double_clicked() {
                    if k == 0 {
                        t.level = 1.;
                    } else {
                        t.pan = 0.;
                    }
                    self.changed = true;
                } else if k == 0 && (b.clicked() || b.dragged()) {
                    if let Some(pos) = b.interact_pointer_pos() {
                        t.level = 2. * ((pos.x - start) / (end - start)).clamp(0., 1.).powi(2);
                        self.changed = true;
                    }
                } else if k == 1 && b.dragged() {
                    let d = b.drag_delta();
                    t.pan = (t.pan + (d.x - d.y) * 0.012).clamp(-1., 1.);
                    self.changed = true;
                }
                if k == 0 {
                    crate::automation::ask(&b, i, "Volume", 0., 2., t.level);
                } else {
                    crate::automation::ask(&b, i, "Pan", -1., 1., t.pan);
                }
                b.on_hover_text(if k == 0 {
                    format!("Volume  {:+.1} dB", 20. * t.level.max(0.00001).log10())
                } else {
                    format!("Pan  {:+.0}%", 100. * t.pan)
                });
            }
            if self.p.tracks[i].routing.parent.is_none() {
                let title = cy - if row < 54. { 8. } else { 13. };
                let spot = Rect::from_center_size(pos2(o.x + 212., title), vec2(20., 20.)).intersect(rect);
                if spot.is_positive() {
                    let b = ui
                        .interact(spot, ui.id().with(("record-here", i)), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Recording channel: recordings go inside it, and it stays when it is empty");
                    if b.clicked() {
                        self.arm_track(i);
                    }
                }
            }
            if let Some(cmd) = track_menu(&head, self.recording(), self.p.stage(i)) {
                action = Some((i, cmd))
            }
        }
        if let Some((i, cmd)) = action {
            self.track_command(i, cmd);
            return;
        }

        if pressed && b.is_pointer_button_down_on() {
            let anchor = origin.unwrap_or(mouse);
            if body.contains(anchor) {
                self.nav.track_focus = false;
                self.nav.piano = false;
                if ctrl {
                    self.nav.marquee = Some(anchor);
                    self.nav.gesture = None;
                    // One that was just clicked belongs to those that follow.
                    if let Some(j) = self.clip.take().filter(|_| self.nav.selected.is_empty()) {
                        self.nav.selected.insert((self.sel, j));
                    }
                } else if !self.nav.selected.is_empty() {
                    let mut originals = vec![];
                    let mut hit = false;
                    for &(i, j) in &self.nav.selected {
                        if let Some(c) = self.p.tracks.get(i).and_then(|t| t.clips.get(j)) {
                            hit |= boxr(
                                o,
                                left + c.at * step - ox,
                                26. + row * visual[i] - oy,
                                c.len * step,
                                row,
                            )
                            .contains(anchor);
                            originals.push((i, j, c.at));
                        }
                    }
                    if hit {
                        self.nav.moving = Some((anchor, originals));
                    } else {
                        self.nav.selected.clear();
                    }
                }
            }
        }
        let mut drawn = None;
        if let Some(start) = self.nav.marquee {
            group = true;
            let rect = Rect::from_two_pos(start, mouse).intersect(body);
            // A click without a drag adds one clip or takes it out, and a drag takes all it touches.
            let wide = start.distance(mouse) > 3.;
            if wide {
                self.nav.selected.clear();
            }
            let mut under = None;
            for &i in &lanes {
                let t = &self.p.tracks[i];
                for (j, c) in t.clips.iter().enumerate() {
                    if rect.expand(0.5).intersects(boxr(
                        o,
                        left + c.at * step - ox,
                        26. + row * visual[i] - oy,
                        c.len * step,
                        row,
                    )) {
                        if wide {
                            self.nav.selected.insert((i, j));
                        }
                        under = Some((i, j));
                    }
                }
            }
            drawn = wide.then_some(rect);
            if !down {
                if let Some(c) = under.filter(|_| !wide) {
                    if !self.nav.selected.remove(&c) {
                        self.nav.selected.insert(c);
                    }
                }
                self.nav.marquee = None;
            }
        }
        if let Some((rect, k)) = crate::dialogs::lasso(ui.ctx(), Id::new("playlist"), drawn) {
            grid.rect_filled(rect, 1, ac.gamma_multiply(0.16 * k));
            grid.rect_stroke(rect, 1, (1., ac.gamma_multiply(k)), StrokeKind::Inside);
        }
        if let Some((start, items)) = &self.nav.moving {
            group = true;
            let min = items.iter().map(|x| x.2).fold(f32::MAX, f32::min);
            let dx = snap((mouse.x - start.x) / step, self.grid).max(-min);
            for &(i, j, at) in items {
                if let Some(c) = self.p.tracks.get_mut(i).and_then(|t| t.clips.get_mut(j)) {
                    if c.at != at + dx {
                        c.at = at + dx;
                        self.changed = true;
                    }
                }
            }
            if !down {
                self.nav.moving = None;
            }
        }
        for &(i, j) in &self.nav.selected {
            if let Some(c) = self.p.tracks.get(i).and_then(|t| t.clips.get(j)) {
                let rect = boxr(
                    o,
                    left + c.at * step - ox,
                    28. + row * visual[i] - oy,
                    c.len * step,
                    row - 5.,
                )
                .intersect(body);
                if rect.is_positive() {
                    grid.rect_stroke(rect, 3, (2., ac), StrokeKind::Inside);
                }
            }
        }
        let zone_drag =
            b.dragged_by(PointerButton::Secondary) || b.drag_stopped_by(PointerButton::Secondary);
        if zone_drag {
            if let Some(anchor) = ui.input(|s| s.pointer.press_origin()) {
                if anchor.x >= o.x + left {
                    let time = |x: f32| {
                        snap((x - o.x - left + ox) / step, self.grid).clamp(0., bars as f32 * 16.)
                    };
                    let (l, r) = (time(anchor.x.min(mouse.x)), time(anchor.x.max(mouse.x)));
                    if r > l {
                        self.zone = Some((l, r));
                        if !self.playing() {
                            self.seek(l);
                        }
                    }
                }
            }
        }
        if b.secondary_clicked() && mouse.y < o.y + 26. {
            self.zone = None;
        }
        if let Some((l, h)) = self.zone {
            let a = o.x + left + l * step - ox;
            let z = o.x + left + h * step - ox;
            grid.rect_filled(
                Rect::from_min_max(pos2(a, o.y), pos2(z, r.bottom())),
                0,
                ac.gamma_multiply(0.105),
            );
            grid.rect_filled(
                Rect::from_min_max(pos2(a, o.y), pos2(z, o.y + 25.)),
                0,
                ac.gamma_multiply(0.28),
            );
            for x in [a, z] {
                grid.vline(x, r.y_range(), (1.5, ac));
            }
        }
        if drag && !zone_drag && !group && !right && mouse.x >= body.left() && mouse.y >= body.top()
        {
            let v = ((mouse.y.min(body.bottom() - 1.) - body.top() + oy) / row) as usize;
            let over = owners.get(v).copied().filter(|&i| i < n);
            if let Some(to) = over.or_else(|| (!temp).then_some(n)) {
                self.drag_channel(to);
            }
        }
        if !down {
            self.nav.drag_home = None;
        }
        if zone_drag || group || right {
        } else if !drag && self.nav.cut.is_none() && mouse.y >= r.bottom() - 9. && b.is_pointer_button_down_on() {
            self.nav.offset.x = ((mouse.x - track.left() - width * 0.5) / (view - width).max(1.))
                .clamp(0., 1.)
                * max_x
        } else {
            self.interact_grid(ui, r, &b, step, row, left, &rows);
        }
        #[cfg(feature = "png")]
        if self.hold.is_some() {
            self.nav.knife = self.hold;
        }
        if let Some(m) = self.nav.knife.take() {
            let (i, j) = m.clip;
            if let Some(c) = self.p.tracks.get(i).and_then(|t| t.clips.get(j)) {
                let x = |v: f32| o.x + left + v * step - ox;
                let shown = Rect::from_min_max(
                    pos2(x(c.at), o.y + 28. + row * visual[i] - oy),
                    pos2(x(c.at + c.len), o.y + 23. + row * (visual[i] + 1.) - oy),
                );
                let inside = ui.painter_at(body);
                crate::knife::draw(&inside, shown, m, x, 15. / self.p.bpm, ac);
            }
        }
        let target = if body.contains(mouse) {
            let i = ((mouse.y - body.top() + oy) / row) as usize;
            owners.get(i).copied().filter(|&i| i < n)
        } else {
            None
        };
        if let Some(i) = target {
            if b.dnd_hover_payload::<PathBuf>().is_some()
                || self
                    .nav
                    .gesture
                    .as_ref()
                    .is_some_and(|g| g.3 == 3 && g.0 != i)
            {
                grid.rect_stroke(
                    boxr(o, left, 26. + visual[i] * row - oy, view, row),
                    3,
                    (2., ac),
                    StrokeKind::Inside,
                );
            }
        }
        if let Some(d) = crate::moves::dragged::<crate::moves::TrackDrag>(ui.ctx()) {
            use crate::moves::Spot;
            let at = ui.ctx().pointer_interact_pos().unwrap_or_default();
            let from = d.0;
            if r.contains(at) && at.y > body.top() && from < n {
                if at.y > r.bottom() - 26. {
                    self.nav.offset.y += 8.;
                    ui.ctx().request_repaint();
                } else if at.y < r.top() + 44. {
                    self.nav.offset.y -= 8.;
                    ui.ctx().request_repaint();
                }
                let line = (at.y - body.top() + oy) / row;
                let over = owners.get(line as usize).copied().filter(|&j| j < n);
                let spot = match over {
                    // Automation rows belong to the track above them.
                    Some(j) => self.p.spot(from, j, (line - visual[j]).min(0.99)),
                    None => (0..n)
                        .rev()
                        .find(|&j| {
                            let t = &self.p.tracks[j];
                            t.routing.parent.is_none() && j != from && !t.offstage()
                        })
                        .map(Spot::After),
                };
                if let Some(spot) = spot {
                    let (Spot::Before(j) | Spot::After(j) | Spot::Into(j)) = spot;
                    let mut frame = boxr(o, 0., 26. + visual[j] * row - oy, r.width(), row);
                    if let Spot::After(_) = spot {
                        let last = owners
                            .iter()
                            .rposition(|&k| k < n && (k == j || self.p.root(k) == j))
                            .unwrap_or(visual[j] as usize);
                        frame.max.y = o.y + 26. + (last + 1) as f32 * row - oy;
                    }
                    let clip = Rect::from_min_max(o + vec2(0., 26.), r.max);
                    crate::moves::mark(&ui.painter_at(clip), frame, spot, false, ac);
                    if ui.input(|i| i.pointer.any_released()) {
                        self.place_track(from, spot);
                        return;
                    }
                }
            }
        }
        // Effects let go over a track, on its name or on its clips.
        let at = ui.ctx().pointer_interact_pos().unwrap_or_default();
        if r.contains(at) && at.y > body.top() {
            let over = owners.get(((at.y - body.top() + oy) / row) as usize).copied().filter(|&j| j < n);
            if let Some((j, from)) = over.and_then(|j| Some((j, crate::moves::fx_over(ui.ctx(), j)?))) {
                let frame = boxr(o, 0., 26. + visual[j] * row - oy, r.width(), row);
                let clip = Rect::from_min_max(o + vec2(0., 26.), r.max);
                crate::moves::mark(&ui.painter_at(clip), frame, crate::moves::Spot::Into(j), false, ac);
                if ui.input(|i| i.pointer.any_released()) {
                    let whole = ui.input(|i| i.modifiers.alt);
                    self.drop_fx(from, j, whole);
                    return;
                }
            }
        }
        self.co_lanes(
            ui,
            crate::co::Lanes {
                all: Rect::from_min_max(o + vec2(0., 26.), r.max),
                start: o.x + left - ox,
                step,
                body,
                tops: visual.iter().map(|v| o.y + 26. + v * row - oy).collect(),
                row,
            },
        );
        if let Some(x) = b.dnd_release_payload::<PathBuf>() {
            drop = Some((*x).clone())
        }
        if let Some(x) = drop {
            self.import_at(
                x,
                snap(((mouse.x - body.left() + ox) / step).max(0.), self.grid),
                target,
            )
        }
        let files = ui.input(|i| i.raw.dropped_files.clone());
        if body.contains(mouse) && !files.is_empty() {
            let at = snap(((mouse.x - body.left() + ox) / step).max(0.), self.grid);
            self.import_all(files.into_iter().filter_map(|f| f.path).collect(), at, target);
        }
    }
    // Patterns have the same number on every channel.
    fn pattern_picker(&mut self, ui: &mut Ui) {
        let sel = self.sel;
        let count = self
            .p
            .tracks
            .iter()
            .enumerate()
            .filter(|(i, t)| *i == sel || t.is_channel())
            .map(|(_, t)| t.patterns.len())
            .max()
            .unwrap_or(1);
        let mut pick = None;
        ComboBox::from_id_salt("pat")
            .width(92.)
            .selected_text(format!("Pattern {}", self.pat + 1))
            .show_ui(ui, |ui| {
                for i in 0..count {
                    if ui
                        .selectable_label(self.pat == i, format!("Pattern {}", i + 1))
                        .clicked()
                    {
                        pick = Some(i);
                    }
                }
            });
        if ui.key_button("+").on_hover_text("New pattern").clicked() {
            pick = Some(count);
            self.changed = true;
        }
        if let Some(pat) = pick {
            self.nav.note_ids.clear();
            self.note = None;
            self.show_pattern(sel, pat);
        }
    }
    pub fn lower(&mut self, ui: &mut Ui) {
        let ac = self.accent();
        let old_pat = self.pat;
        self.tab = self.tab.min(2);
        let none = self.p.tracks.is_empty();
        relief(
            ui.painter(),
            Rect::from_min_size(ui.max_rect().min, vec2(ui.available_width(), 34.)),
        );
        ui.add_space(4.);
        ui.horizontal(|ui| {
            self.grip(ui, 2, "");
            for (i, s) in ["Channel Rack", "Piano Roll", "Mixer"]
                .iter()
                .enumerate()
            {
                let active = self.tab == i;
                let tab_button = ui.add(
                    Button::new(RichText::new(*s).size(14.).color(if active {
                        ui.visuals().text_color()
                    } else {
                        sub(ui)
                    }))
                    .frame(false)
                    .min_size(vec2(76., 30.)),
                );
                let amount = ui.ctx().animate_bool_with_time(
                    tab_button.id.with("focus"),
                    self.tab == i,
                    0.16,
                );
                if amount > 0. {
                    let center = tab_button.rect.center().x;
                    let radius = tab_button.rect.width() * 0.48 * amount;
                    ui.painter().hline(
                        center - radius..=center + radius,
                        tab_button.rect.bottom(),
                        (1.5, ac.gamma_multiply(amount)),
                    );
                }
                if tab_button.clicked() {
                    self.nav.piano = i == 1;
                    self.tab = i
                }
            }
            if self.tab == 2 {
                ui.separator();
                for (mode, glyph, name, hint) in [
                    (0, egui_phosphor::regular::FADERS, "Auto Mix", "Mixes the whole song for you: levels, tone, voices and space"),
                    (1, egui_phosphor::regular::GAUGE, "Auto Master", "Makes the whole song loud and balanced, ready to post"),
                ] {
                    let text = RichText::new(format!("{glyph}  {name}")).size(13.).color(ac);
                    let button = Button::new(text).stroke((1., ac.gamma_multiply(0.6))).min_size(vec2(108., 24.));
                    // In the middle of the bar, which begins above this row.
                    egui::Frame::NONE.outer_margin(Margin { bottom: 4, ..Margin::ZERO }).show(ui, |ui| {
                        if ui.add_enabled(!none, button).on_hover_text(hint).clicked() {
                            self.open_auto(mode);
                        }
                    });
                }
            }
            if self.tab >= 2 || none {
                return;
            }
            ui.separator();
            if self.tab == 0 {
                self.pattern_picker(ui);
                if crate::ideas::entry(ui, self.accent()) {
                    self.open_ideas();
                }
                if ui.available_width() > 163. {
                    txt(ui, "SWING");
                    ui.spacing_mut().slider_width = 72.;
                    self.changed |= ui.add(Slider::new(&mut self.p.swing, 0.0..=0.45)).changed()
                }
                return;
            }
            if self.p.tracks[self.sel].is_audio() {
                return;
            }
            let t = &mut self.p.tracks[self.sel];
            let current = t
                .instrument
                .as_ref()
                .map(|s| match s.native() {
                    Some(crate::native::Kind::Vault) => {
                        let v = crate::native::Kind::Vault.values(&s.data);
                        let i = v[crate::native::vault::INSTRUMENT] as usize;
                        crate::native::shelf::SHELF.get(i).map_or_else(
                            || {
                                crate::native::vault::patch(&s.data)
                                    .map_or("Your samples".into(), |p| p.name)
                            },
                            |m| m.name.into(),
                        )
                    }
                    Some(kind) => {
                        let v = kind.values(&s.data);
                        let i = v.last().map_or(0, |v| *v as usize);
                        crate::native::PRESETS
                            .get(i)
                            .map_or(s.name.clone(), |p| p.name.into())
                    }
                    None => s.name.clone(),
                })
                .unwrap_or_else(|| {
                    if t.sound == Sound::Keys {
                        ["Keys", "FM", "Pad", "Organ"][t.patch.min(3) as usize].to_string()
                    } else {
                        format!("{:?}", t.sound)
                    }
                });
            let live = t.instrument.as_ref().and_then(|s| s.live.clone());
            let flux = t.instrument.as_ref().is_some_and(|s| s.native().is_some());
            if ui
                .key_button(format!("{current} {}", icon::CARET_DOWN))
                .on_hover_text("Change the instrument of this channel")
                .clicked()
            {
                self.choose_instrument(Some(self.sel));
            }
            if flux && ui.add(open_button()).clicked() {
                self.open_panel(self.sel, crate::panels::SYNTH);
            }
            if let Some(live) = live {
                let _ = live;
                if ui.add(open_button()).clicked() {
                    // Raises the open window, or restarts a plugin that stopped.
                    self.fx.editing = Some((self.sel, crate::panels::SYNTH));
                    self.fx.original = true;
                    self.fx.search.clear();
                }
                if ui
                    .key_button("Parameters")
                    .on_hover_text("Every control of this instrument, ready to automate")
                    .clicked()
                {
                    self.fx.editing = Some((self.sel, crate::panels::SYNTH));
                    self.fx.original = false;
                    self.fx.search.clear();
                }
            }
            self.pattern_picker(ui);
            if crate::ideas::entry(ui, self.accent()) {
                self.open_ideas();
            }
            let t = &mut self.p.tracks[self.sel];
            if let Some(j) = self.clip.filter(|&j| j < t.clips.len()) {
                if t.clips[j].pat != self.pat && ui.key_button("Apply to clip").clicked() {
                    t.clips[j].pat = self.pat;
                    self.changed = true
                }
            }
        });
        ui.add_space(4.);
        if self.pat != old_pat && self.pattern_mode {
            self.sync = true
        }
        crate::panels::enter(ui, "lower", self.tab, 0.);
        match self.tab {
            0 => self.rack(ui),
            1 if none => {
                ui.vertical_centered(|ui| {
                    ui.add_space((ui.available_height() * 0.5 - 40.).max(8.));
                    ui.label(RichText::new(icon::PIANO_KEYS).size(28.).color(ac));
                    ui.label(RichText::new("Add a synthesizer to write notes").size(17.));
                    ui.add_space(6.);
                    if ui
                        .key_button(format!("{}   Add instrument", icon::PLUS))
                        .clicked()
                    {
                        self.choose_instrument(None);
                    }
                });
            }
            1 => self.piano(ui),
            2 => self.console(ui),
            _ => self.console(ui),
        }
    }
}

#[test]
fn editor_clipboard() {
    let mut s = Studio::new(None);
    s.p.tracks = vec![
        Track::sample("Voice".into(), vec![[0.25, 0.5]; 48000], 48000, 120., 0.),
        Track::new(Sound::Keys, 1),
    ];
    s.select(0);
    s.clip = Some(0);
    let ctx = Context::default();
    let send = |s: &mut Studio, event: Event| {
        let _ = ctx.run(
            RawInput {
                events: vec![event],
                ..Default::default()
            },
            |ctx| s.shortcuts(ctx),
        );
    };
    send(&mut s, Event::Copy);
    s.nav.dest = Some(1);
    s.nav.hover = 13.;
    send(&mut s, Event::Paste("Rustle".into()));
    let c = s.p.tracks[1].clips.last().unwrap();
    assert_eq!(c.at, 13.);
    assert_eq!(c.source.as_ref().unwrap().audio[0], [0.25, 0.5]);
    s.select(1);
    s.tab = 1;

    s.p.tracks[1].size = 16.;
    s.p.tracks[1].patterns[0] = vec![Note::new(1., 60), Note::new(3., 62), Note::new(13., 61)];
    let draw = |s: &mut Studio, events: Vec<Event>| {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 500.))),
                modifiers: Modifiers::CTRL,
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| s.piano(ui));
            },
        );
    };
    let pt = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::CTRL,
    };
    draw(&mut s, vec![]);
    let (grid, dx) = s.nav.roll.grid.unwrap();
    let a = grid.min + vec2(dx * 0.5, 3.);
    let b = pos2(grid.left() + dx * 5., grid.bottom() - 9.);
    draw(&mut s, vec![Event::PointerMoved(a), pt(a, true)]);
    draw(&mut s, vec![Event::PointerMoved(b)]);
    draw(&mut s, vec![pt(b, false)]);
    assert_eq!(s.nav.note_ids.len(), 2);
    send(&mut s, Event::Copy);
    s.nav.note_hover = Some(6.);
    send(&mut s, Event::Paste("Rustle".into()));
    let notes = &s.p.tracks[1].patterns[0];
    assert_eq!(notes.len(), 5);
    assert_eq!((notes[3].at, notes[4].at, notes[4].key), (6., 8., 62));
}
