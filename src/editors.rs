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
            (1., muted.gamma_multiply(alpha)),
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
    assert_eq!(ruler_spacing(12., 60.), 8.);
    assert_eq!(ruler_spacing(240., 60.), 0.25);
}
type AutomationKey = (usize, usize, u32);
fn automation_rows(p: &Project) -> Vec<AutomationKey> {
    let mut keys = Vec::new();
    for (i, t) in p
        .tracks
        .iter()
        .enumerate()
        .chain(std::iter::once((usize::MAX, &p.bus)))
    {
        for (n, lane) in t.native.lanes.iter().enumerate() {
            if !lane.3.is_empty() {
                keys.push((i, usize::MAX, n as u32));
            }
        }
        for (j, slot) in t.inserts.iter().enumerate() {
            for (id, _, points) in &slot.curves {
                if !points.is_empty() {
                    keys.push((i, j, *id));
                }
            }
        }
        if i != usize::MAX && !t.auto.is_empty() {
            keys.push((i, usize::MAX - 1, 0));
        }
    }
    keys
}
fn point_editor(
    ui: &Ui,
    b: &Response,
    rect: Rect,
    origin: f32,
    step: f32,
    range: (f32, f32),
    grid: f32,
    max: f32,
    points: &mut Vec<[f32; 2]>,
) -> bool {
    let id = b.id.with("drag-node");
    let (press, mouse, down, alt) = ui.input(|s| {
        (
            s.pointer.press_origin(),
            s.pointer.interact_pos(),
            s.pointer.primary_down(),
            s.modifiers.alt,
        )
    });
    let Some(pos) = mouse else { return false };
    let project = |p: [f32; 2]| {
        pos2(
            origin + p[0] * step,
            rect.bottom() - p[1] / max * rect.height(),
        )
    };
    let nearest = |at: Pos2| {
        points
            .iter()
            .enumerate()
            .map(|(i, &a)| (i, project(a).distance(at)))
            .filter(|(_, d)| *d < 10.)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|x| x.0)
    };
    if b.hovered() && nearest(pos).is_none() && !down {
        let time = (pos.x - origin) / step;
        let k = points.partition_point(|p| p[0] <= time);
        if k > 0 && (k < points.len() || points.len() == 1) {
            let a = points[k - 1];
            let z = points.get(k).copied().unwrap_or(a);
            let u = ((time - a[0]) / (z[0] - a[0]).max(0.00001)).clamp(0., 1.);
            let center = project([time, a[1] + u * (z[1] - a[1])]);
            if center.distance(pos) < 9. {
                let p = ui.painter();
                p.circle_filled(center, 7., ui.visuals().extreme_bg_color);
                let ink = ui.visuals().text_color();
                p.hline(center.x - 4.0..=center.x + 4., center.y, (1.6, ink));
                p.vline(center.x, center.y - 4.0..=center.y + 4., (1.6, ink));
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
        }
    }
    if b.secondary_clicked() {
        if let Some(i) = nearest(pos) {
            points.remove(i);
            return true;
        }
        return false;
    }
    let mut index = if b.drag_started_by(PointerButton::Primary) || b.clicked() {
        nearest(press.unwrap_or(pos))
    } else if b.dragged_by(PointerButton::Primary) || b.drag_stopped_by(PointerButton::Primary) {
        ui.ctx().data(|d| d.get_temp::<usize>(id))
    } else {
        return false;
    };
    let time = (pos.x - origin) / step;
    let x = if alt { time } else { snap(time, grid) }.clamp(range.0, range.1);
    let value = ((rect.bottom() - pos.y) / rect.height() * max).clamp(0., max);
    if index.is_none() {
        index = points.iter().position(|a| (a[0] - x).abs() < 0.001);
    }
    let i = if let Some(i) = index.filter(|i| *i < points.len()) {
        let lo = if i == 0 {
            range.0
        } else {
            points[i - 1][0] + 0.0001
        };
        let hi = points.get(i + 1).map_or(range.1, |p| p[0] - 0.0001);
        if hi >= lo {
            points[i][0] = x.clamp(lo, hi);
        }
        points[i][1] = value;
        i
    } else {
        let i = points.partition_point(|p| p[0] < x);
        points.insert(i, [x, value]);
        i
    };
    ui.ctx().data_mut(|d| {
        if down {
            d.insert_temp(id, i)
        } else {
            d.remove::<usize>(id)
        }
    });
    true
}
impl Studio {
    fn automation_rows_ui(
        &mut self,
        ui: &mut Ui,
        keys: &[AutomationKey],
        left: f32,
        step: f32,
        ox: f32,
    ) {
        let total = self.p.bars as f32 * 16.;
        let mut select = None;
        ScrollArea::vertical()
            .id_salt("playlist-automation")
            .auto_shrink([false, false])
            .drag_to_scroll(false)
            .show(ui, |ui| {
                for &key @ (i, j, id) in keys {
                    let (r, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 68.), Sense::hover());
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let Some(t) = self.p.channel_mut(i) else {
                        continue;
                    };
                    let c = PAL[t.color];
                    let (name, points, max) = if j == usize::MAX {
                        let lane = &mut t.native.lanes[id as usize];
                        (format!("Rustle  /  {}", lane.0), &mut lane.3, 1.)
                    } else if j == usize::MAX - 1 {
                        ("Volume".to_string(), &mut t.auto, 1.5)
                    } else {
                        let slot = &mut t.inserts[j];
                        let Some(lane) = slot.curves.iter_mut().find(|l| l.0 == id) else {
                            continue;
                        };
                        (format!("{}  /  {}", slot.name, lane.1), &mut lane.2, 1.)
                    };
                    let start = points[0][0];
                    let end = if points.len() == 1 {
                        total
                    } else {
                        points.last().unwrap()[0]
                    };
                    let origin = r.left() + left - ox;
                    let x = |t: f32| origin + step * t;
                    let rail = Rect::from_min_size(r.min, vec2(left - 2., r.height()));
                    let title = ui.painter_at(rail);
                    title.rect_filled(rail, 2, c.gamma_multiply(0.085));
                    label(
                        &title,
                        rail.min + vec2(12., 18.),
                        format!("{}   {}", icon::SLIDERS, t.name),
                        c,
                        13.,
                    );
                    label(
                        &title,
                        rail.min + vec2(12., 43.),
                        &name,
                        ui.visuals().text_color(),
                        12.,
                    );
                    if ui
                        .interact(rail, ui.id().with(("lane", key)), Sense::click())
                        .on_hover_text("Open automation editor")
                        .clicked()
                    {
                        select = Some(key);
                    }
                    let view = Rect::from_min_max(r.min + vec2(left, 0.), r.max);
                    let p = ui.painter_at(view);
                    p.rect_filled(view, 1, ui.visuals().extreme_bg_color);
                    let clip = Rect::from_min_max(
                        pos2(x(start), r.top()),
                        pos2(x(end).max(x(start) + 4.), r.bottom()),
                    );
                    let head = Rect::from_min_size(clip.min, vec2(clip.width(), 16.));
                    p.rect_filled(clip, 2, c.gamma_multiply(0.1));
                    p.rect_filled(head, 2, c.gamma_multiply(0.73));
                    label(
                        &p.with_clip_rect(p.clip_rect().intersect(head)),
                        head.left_center() + vec2(6., 0.),
                        name,
                        rgb(17, 19, 24),
                        11.,
                    );
                    let graph = Rect::from_min_max(
                        pos2(clip.left(), head.bottom() + 4.),
                        clip.max - vec2(0., 5.),
                    );
                    let pt =
                        |a: [f32; 2]| pos2(x(a[0]), graph.bottom() - graph.height() * a[1] / max);
                    let mut prev = pt(points[0]);
                    for &point in points.iter() {
                        let now = pt(point);
                        p.line_segment([prev, now], (1.7, c));
                        p.circle_filled(now, 4., c);
                        prev = now;
                    }
                    if points.len() == 1 {
                        p.hline(prev.x..=clip.right(), prev.y, (1.7, c));
                    }
                    playhead(&p, x(self.head), view, c);
                    let bar = ui
                        .interact(
                            head.intersect(view),
                            ui.id().with(("move-lane", key)),
                            Sense::click_and_drag(),
                        )
                        .on_hover_cursor(CursorIcon::Grab)
                        .on_hover_text("Drag to move automation • Double-click to edit");
                    if bar.double_clicked() {
                        select = Some(key);
                    }
                    if bar.dragged() {
                        let id = bar.id.with("base");
                        let first = ui.ctx().data_mut(|d| {
                            if bar.drag_started() {
                                d.insert_temp(id, start)
                            }
                            d.get_temp::<f32>(id).unwrap_or(start)
                        });
                        let delta = ui.input(|s| {
                            s.pointer
                                .interact_pos()
                                .zip(s.pointer.press_origin())
                                .map_or(0., |(b, a)| (b.x - a.x) / step)
                        });
                        let shift = (snap(first + delta, self.grid) - start)
                            .max(-start)
                            .min(total - points.last().unwrap()[0]);
                        for a in points.iter_mut() {
                            a[0] += shift;
                        }
                        self.changed = true;
                    }
                    let b = ui
                        .interact(
                            graph.expand(5.).intersect(view),
                            ui.id().with(("points", key)),
                            Sense::click_and_drag(),
                        )
                        .on_hover_cursor(CursorIcon::Crosshair);
                    self.changed |= point_editor(
                        ui,
                        &b,
                        graph,
                        origin,
                        step,
                        (0., total),
                        self.grid,
                        max,
                        points,
                    );
                }
            });
        if let Some((i, j, id)) = select {
            if i != usize::MAX {
                self.select(i);
            }
            self.fx.target = if j == usize::MAX - 1 {
                None
            } else {
                Some((i, j, id))
            };
            self.tab = 3;
            self.expanded = false;
        }
    }
}
fn boxr(o: Pos2, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(o + vec2(x, y), vec2(w, h))
}
fn label(p: &Painter, v: Pos2, s: impl ToString, c: Color32, size: f32) {
    p.text(v, Align2::LEFT_CENTER, s, FontId::proportional(size), c);
}
fn playhead(p: &Painter, x: f32, r: Rect, c: Color32) {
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
fn snap(v: f32, g: f32) -> f32 {
    (v / g).round() * g
}
pub(crate) enum TrackCommand {
    Rename,
    Duplicate,
    Child,
    Inspect,
    Delete,
}
pub(crate) fn track_menu(head: &Response, recording: bool) -> Option<TrackCommand> {
    use TrackCommand::*;
    let mut result = None;
    head.context_menu(|ui| {
        ui.set_min_width(148.);
        for (label, cmd, key) in [
            ("Rename", Rename, "F2"),
            ("Inspector", Inspect, ""),
            ("Add child track", Child, ""),
            ("Duplicate", Duplicate, ""),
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
        }
    });
    result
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
            Inspect => self.inspect = true,
            Duplicate => {
                let mut t = self.p.tracks[i].clone();
                t.name.push_str(" copy");
                for slot in &mut t.inserts {
                    slot.live = None;
                    if let Some(kind) = slot.native() {
                        slot.scope = kind.insert().scope;
                    }
                }
                self.push(t)
            }
            Child => {
                let mut t = Track::new(Sound::Keys, self.p.tracks[i].color);
                t.clips.clear();
                t.level = 1.;
                t.name = format!("Child {}", self.p.tracks.len() + 1);
                t.routing.parent = Some(i);
                self.push(t)
            }
            Delete => self.delete_track(),
        }
    }
    pub fn empty_track(&mut self) {
        let mut t = Track::new(Sound::Keys, self.p.tracks.len());
        t.name = format!("Audio {}", self.p.tracks.len() + 1);
        t.level = 1.;
        t.clips.clear();
        self.push(t);
    }
    fn choose_generator(&mut self, ui: &mut Ui, dst: Option<usize>) {
        let mut preset = None;
        ui.set_min_width(190.);
        if ui
            .key_button(format!("{}   Flux synthesizer", icon::PIANO_KEYS))
            .on_hover_text("Ready-made sounds with quick controls")
            .clicked()
        {
            let mut slot = crate::native::Kind::Flux.insert();
            slot.data = crate::native::encode(&crate::native::preset(0));
            preset = Some((Sound::Keys, 0, "Flux".to_string(), Some(slot)));
            ui.close_menu();
        }
        ui.separator();
        for (i, label) in [
            "Prism Keys",
            "Prism FM",
            "Prism Pad",
            "Prism Organ",
            "Bass",
            "Pluck",
            "Kick",
            "Clap",
            "Hat",
        ]
        .iter()
        .enumerate()
        {
            if ui.key_button(*label).clicked() {
                let sound = match i {
                    4 => Sound::Bass,
                    5 => Sound::Pluck,
                    6 => Sound::Kick,
                    7 => Sound::Clap,
                    8 => Sound::Hat,
                    _ => Sound::Keys,
                };
                preset = Some((
                    sound,
                    if i < 4 { i as u8 } else { 0 },
                    label.to_string(),
                    None,
                ));
                ui.close_menu();
            }
        }
        ui.separator();
        if ui.key_button("VST3 instrument…").clicked() {
            ui.close_menu();
            if let Some(path) = FileDialog::new()
                .set_directory(r"C:\Program Files\Common Files\VST3")
                .add_filter("VST3 instrument", &["vst3"])
                .pick_file()
            {
                let hz = self.a.as_ref().map_or(48000, |a| a.hz);
                match host::Insert::load_role(&path, hz, &[], true) {
                    Ok(slot) => preset = Some((Sound::Keys, 0, slot.name.clone(), Some(slot))),
                    Err(e) => self.notice = Some(e),
                }
            }
        }
        if let Some((sound, patch, name, slot)) = preset {
            let i = dst.unwrap_or(self.p.tracks.len());
            if dst.is_none() {
                self.push(Track::new(sound, i));
            }
            self.select(i);
            let t = &mut self.p.tracks[i];
            t.sound = sound;
            t.patch = patch;
            let flux = slot.as_ref().is_some_and(|s| s.native().is_some());
            t.instrument = slot;
            if dst.is_none() {
                t.name = name;
            }
            if t.clips.is_empty() {
                t.clips.push(Clip::new(0., t.size, 0));
            }
            if flux {
                self.open_panel(i, crate::panels::SYNTH);
            }
            self.tab = 1;
            self.expanded = false;
            self.changed = true;
        }
    }
    fn replace_sample(&mut self, i: usize, path: PathBuf) {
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
                for (j, name) in ["Audio", "Child track", "Instrument", "Group"]
                    .iter()
                    .enumerate()
                {
                    if j == 2 {
                        ui.menu_button("Instrument", |ui| self.choose_generator(ui, None));
                        continue;
                    }
                    if j == 1 && self.p.tracks.is_empty() {
                        continue;
                    }
                    if ui.key_button(*name).clicked() {
                        let mut t = Track::new(Sound::Keys, self.p.tracks.len());
                        t.clips.clear();
                        t.level = 1.;
                        t.name = format!("{} {}", name, self.p.tracks.len() + 1);
                        if j == 1 {
                            t.routing.parent = Some(self.sel);
                            t.color = self.p.tracks[self.sel].color;
                        }
                        self.push(t);
                        if j == 2 {
                            self.tab = 1;
                            self.expanded = false;
                            self.inspect = true;
                        }
                        ui.close_menu();
                    }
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
                    .on_hover_text(hint)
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
            for x in ui.input(|i| i.raw.dropped_files.clone()) {
                if let Some(path) = x.path {
                    self.import(path, at);
                }
            }
            return;
        }
        let keys = automation_rows(&self.p);
        let auto_height = (keys.len() as f32 * 73.).min(ui.available_height() * 0.38);
        let size = (ui.available_size() - vec2(0., auto_height)).max(vec2(300., 90.));
        let (r, b) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let left = 232.;
        let bars = self.p.bars;
        let mut drop = None;
        let base = ((size.x - left) / (bars * 16) as f32).max(0.35);
        let n = self.p.tracks.len();
        let mut children = vec![vec![]; n + 1];
        for (i, t) in self.p.tracks.iter().enumerate() {
            children[t.routing.parent.unwrap_or(n)].push(i);
        }
        let mut stack: Vec<_> = children[n].iter().rev().map(|&i| (i, 0usize)).collect();
        let mut rows = Vec::with_capacity(n);
        let mut visual = vec![-100000f32; n];
        let mut depth = vec![0usize; n];
        while let Some((i, d)) = stack.pop() {
            visual[i] = rows.len() as f32;
            rows.push(i);
            depth[i] = d;
            if !self.nav.folded.contains(&i) {
                stack.extend(children[i].iter().rev().map(|&k| (k, d + 1)));
            }
        }
        let drag = self.nav.gesture.as_ref().is_some_and(|g| g.3 == 3);
        let temp = drag && self.nav.drag_home.is_some_and(|v| v.2);
        let base_row = ((size.y - 33.) / rows.len().saturating_sub(temp as usize).max(1) as f32)
            .clamp(61., 96.);
        if self.nav.vertical == 0. {
            self.nav.vertical = 1.
        }
        let mouse = ui.input(|s| s.pointer.interact_pos()).unwrap_or_default();
        let (m, d) = crate::navigation::wheel(ui);
        if b.hovered() && d != 0. {
            let px = mouse.x - r.left() - left;
            if m.ctrl {
                let old = self.zoom;
                self.zoom = (old * 1.22f32.powf(d)).clamp(1., 128.);
                self.nav.offset.x = (self.nav.offset.x + px) * self.zoom / old - px;
            } else if m.shift && px < 0. {
                let i = ((mouse.y - r.top() - 26. + self.nav.offset.y)
                    / (base_row * self.nav.vertical))
                    .floor() as usize;
                if let Some(&i) = rows.get(i) {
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
        if self.recording() {
            if let Some(&v) = visual.get(self.recording_lane) {
                self.nav.offset.y = self
                    .nav
                    .offset
                    .y
                    .max(row * (v + 1.) + 33. - size.y)
                    .min(row * v);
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
        p.rect_filled(r, 5, bg);
        label(
            &p,
            o + vec2(12., 13.),
            format!("TRACKS     {:02}", n),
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
        for &i in &rows {
            let t = &self.p.tracks[i];
            let y = 26. + row * visual[i] - oy;
            let p = ui.painter_at(Rect::from_min_max(o + vec2(0., 26.), r.max - vec2(0., 7.)));
            let col = PAL[t.color];
            let header = boxr(o, 0., y, left - 2., row - 2.);
            if !ui.is_rect_visible(header) && !ui.is_rect_visible(boxr(o, left, y, r.width(), row))
            {
                continue;
            }
            let indent = depth[i].min(4) as f32 * 8.;
            let group = !children[i].is_empty();
            let audio = t.sound == Sound::Sample || t.clips.iter().any(|c| c.source.is_some());
            let cy = header.center().y;
            let x = o.x;
            let dense = row < 54.;
            p.rect_filled(header, 0, ui.visuals().panel_fill);
            if self.sel == i {
                p.rect_filled(header, 0, col.gamma_multiply(0.13));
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
                    tile,
                    0,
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
                    "▶"
                } else {
                    "▼"
                }
            } else if audio {
                icon::WAVEFORM
            } else if matches!(t.sound, Sound::Kick | Sound::Clap | Sound::Hat) {
                icon::GRID_FOUR
            } else {
                icon::PIANO_KEYS
            };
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
                    (2., PAL[self.p.tracks[parent].color]),
                );
            }
            label(
                &p,
                pos2(x + 62. + indent, title_y),
                t.name
                    .chars()
                    .take(((136. - indent) / 7.) as usize)
                    .collect::<String>(),
                if t.mute { muted } else { fg },
                14.,
            );
            p.text(
                pos2(x + 210., title_y),
                Align2::CENTER_CENTER,
                format!("{:02}", i + 1),
                FontId::monospace(11.),
                muted,
            );
            let line = cy + if dense { 8. } else { 12. };
            let from = x + 44. + indent;
            let to = x + 164.;
            let level = from + (to - from) * (t.level / 2.).clamp(0., 1.).sqrt();
            p.line_segment([pos2(from, line), pos2(to, line)], (5., bg));
            p.line_segment([pos2(from, line), pos2(level, line)], (4., col));
            p.circle_filled(pos2(level, line), 4.7, fg);
            let knob = pos2(x + 199., line);
            p.circle_filled(knob, if dense { 7. } else { 10. }, bg);
            let a = Vec2::angled(-std::f32::consts::FRAC_PI_2 + t.pan * 2.35);
            p.line_segment([knob, knob + a * 8.], (2., col));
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
                if sample {
                    pc.rect_filled(cr, 3, color.gamma_multiply(0.105 + hover * 0.055));
                    pc.rect_stroke(cr, 3, (1., color.gamma_multiply(0.6)), StrokeKind::Inside);
                    let head = Rect::from_min_size(cr.min, vec2(cr.width(), 16.));
                    pc.rect_filled(
                        head,
                        CornerRadius {
                            nw: 3,
                            ne: 3,
                            sw: 0,
                            se: 0,
                        },
                        color.gamma_multiply(0.84 + hover * 0.12),
                    );
                } else {
                    let block = if t.mute || c.muted {
                        muted.gamma_multiply(0.46)
                    } else {
                        color.gamma_multiply(0.91 + hover * 0.07)
                    };
                    pc.rect_filled(cr, 5, block);
                    wash(
                        &pc,
                        cr.shrink(2.),
                        Color32::from_rgba_premultiplied(5, 5, 5, 5),
                        Color32::from_black_alpha(14),
                    );
                }
                if selected {
                    pc.rect_stroke(cr, 3, (2., fg), StrokeKind::Inside);
                }
                let color = if sample {
                    color
                } else {
                    rgb(21, 24, 31).gamma_multiply(0.8)
                };
                label(
                    &pc,
                    cr.min + vec2(5., 8.),
                    if cr.width() > 95. {
                        format!(
                            "{}  ·  {}",
                            src.name
                                .chars()
                                .take(((cr.width() - 29.) / 6.) as usize)
                                .collect::<String>(),
                            c.pat + 1
                        )
                    } else if cr.width() > 49. {
                        format!(
                            "{} {}",
                            src.name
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
                if src.sound == Sound::Sample {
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
                    for n in notes {
                        let xx = o.x + x + (n.at - c.offset) * step;
                        let yy = if high == low {
                            mid
                        } else {
                            mid + h * (0.39 - 0.78 * (n.key - low) as f32 / (high - low) as f32)
                        };
                        if matches!(t.sound, Sound::Kick | Sound::Clap | Sound::Hat) {
                            let amp = h * 0.46 * n.vel;
                            for a in 0..5 {
                                let d = amp * (1. - a as f32 / 5.);
                                pc.vline(xx + 3. + a as f32 * 1.6, yy - d..=yy + d, (1.2, color));
                            }
                        } else {
                            pc.rect_filled(
                                Rect::from_min_size(
                                    pos2(xx + 2., yy - 1.6),
                                    vec2((n.len * step - 2.).max(2.), 3.2),
                                ),
                                1,
                                color,
                            );
                        }
                    }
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
        if !keys.is_empty() {
            ui.allocate_ui_with_layout(
                vec2(size.x, (auto_height - 5.).max(1.)),
                Layout::top_down(Align::Min),
                |ui| self.automation_rows_ui(ui, &keys, left, step, ox),
            );
        }
        let mut action = None;
        for &i in &rows {
            let rect = boxr(o, 0., 26. + row * visual[i] - oy, left - 2., row - 2.).intersect(
                Rect::from_min_max(pos2(o.x, body.top()), pos2(o.x + left, body.bottom())),
            );
            if !rect.is_positive() {
                continue;
            }
            let head = ui
                .interact(rect, ui.id().with(("track-header", i)), Sense::click())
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
                    } else if !children[i].is_empty() && x < 58. + 8. * depth[i].min(4) as f32 {
                        if !self.nav.folded.remove(&i) {
                            self.nav.folded.insert(i);
                        }
                    } else if head.double_clicked() {
                        self.rename_track()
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
                b.on_hover_text(if k == 0 {
                    format!("Volume  {:+.1} dB", 20. * t.level.max(0.00001).log10())
                } else {
                    format!("Pan  {:+.0}%", 100. * t.pan)
                });
            }
            if let Some(cmd) = track_menu(&head, self.recording()) {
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
                    self.clip = None;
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
        if let Some(start) = self.nav.marquee {
            group = true;
            let rect = Rect::from_two_pos(start, mouse).intersect(body);
            self.nav.selected.clear();
            for &i in &rows {
                let t = &self.p.tracks[i];
                for (j, c) in t.clips.iter().enumerate() {
                    if rect.intersects(boxr(
                        o,
                        left + c.at * step - ox,
                        26. + row * visual[i] - oy,
                        c.len * step,
                        row,
                    )) {
                        self.nav.selected.insert((i, j));
                    }
                }
            }
            grid.rect_filled(rect, 1, ac.gamma_multiply(0.16));
            grid.rect_stroke(rect, 1, (1., ac), StrokeKind::Inside);
            if !down {
                self.nav.marquee = None;
            }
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
            if let Some(to) = rows.get(v).copied().or_else(|| (!temp).then_some(n)) {
                self.drag_channel(to);
            }
        }
        if !down {
            self.nav.drag_home = None;
        }
        if zone_drag || group || right {
        } else if !drag && mouse.y >= r.bottom() - 9. && b.is_pointer_button_down_on() {
            self.nav.offset.x = ((mouse.x - track.left() - width * 0.5) / (view - width).max(1.))
                .clamp(0., 1.)
                * max_x
        } else {
            self.interact_grid(ui, r, &b, step, row, left, &rows);
        }
        let target = if body.contains(mouse) {
            let i = ((mouse.y - body.top() + oy) / row) as usize;
            rows.get(i).copied()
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
        for f in ui.ctx().input(|i| {
            if body.contains(mouse) {
                i.raw.dropped_files.clone()
            } else {
                vec![]
            }
        }) {
            if let Some(x) = f.path {
                self.import_at(
                    x,
                    snap(((mouse.x - body.left() + ox) / step).max(0.), self.grid),
                    target,
                )
            }
        }
    }
    pub fn lower(&mut self, ui: &mut Ui) {
        if self.p.tracks.is_empty() {
            return;
        }
        let ac = self.accent();
        let old_pat = self.pat;
        relief(
            ui.painter(),
            Rect::from_min_size(ui.max_rect().min, vec2(ui.available_width(), 34.)),
        );
        ui.add_space(4.);
        ui.horizontal(|ui| {
            self.grip(ui, 2, "");
            for (i, s) in ["Channel Rack", "Piano Roll", "Mixer", "Automation"]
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
            if self.tab >= 2 {
                return;
            }
            ui.separator();
            let t = &mut self.p.tracks[self.sel];
            let current = t
                .instrument
                .as_ref()
                .map(|s| match s.native() {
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
            ui.menu_button(format!("{current} {}",icon::CARET_DOWN), |ui| {
                self.choose_generator(ui, Some(self.sel))
            });
            if flux && ui.key_button("Open").clicked() {
                self.open_panel(self.sel, crate::panels::SYNTH);
            }
            if let Some(live) = live {
                if ui.key_button("Open").clicked() {
                    self.fx.window = None;
                    match host::Editor::open(live) {
                        Ok(editor) => self.fx.window = Some(editor),
                        Err(e) => self.notice = Some(e),
                    }
                }
            }
            let t = &mut self.p.tracks[self.sel];
            ComboBox::from_id_salt("pat")
                .width(85.)
                .selected_text(format!("Pattern {}", self.pat + 1))
                .show_ui(ui, |ui| {
                    for i in 0..t.patterns.len() {
                        if ui
                            .selectable_value(&mut self.pat, i, format!("Pattern {}", i + 1))
                            .clicked()
                        {
                            self.nav.note_ids.clear();
                            self.note = None
                        }
                    }
                });
            if ui
                .key_button("+")
                .on_hover_text("New pattern on selected track")
                .clicked()
            {
                t.patterns.push(vec![]);
                self.pat = t.patterns.len() - 1;
                self.nav.note_ids.clear();
                self.note = None;
                self.changed = true
            }
            if let Some(j) = self.clip {
                if t.clips[j].pat != self.pat && ui.key_button("Apply to clip").clicked() {
                    t.clips[j].pat = self.pat;
                    self.changed = true
                }
            }
            if self.tab == 0 && ui.available_width() > 163. {
                txt(ui, "SWING");
                ui.spacing_mut().slider_width = 72.;
                self.changed |= ui.add(Slider::new(&mut self.p.swing, 0.0..=0.45)).changed()
            }
        });
        ui.add_space(4.);
        if self.pat != old_pat && self.pattern_mode {
            self.sync = true
        }
        match self.tab {
            0 => self.rack(ui),
            1 => self.piano(ui),
            2 => self.console(ui),
            _ => self.automation(ui),
        }
    }
    fn rack(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.menu_button("+ Channel", |ui| {
                if ui.key_button("Sampler…").clicked() {
                    ui.close_menu();
                    if let Some(x) = FileDialog::new()
                        .add_filter("Sample", &["wav", "ogg", "mp3", "flac"])
                        .pick_file()
                    {
                        self.import_at(x, 0., None);
                    }
                }
                self.choose_generator(ui, None);
            });
            if ui.key_button("Mixer effects").clicked() {
                self.fx.master = false;
                self.tab = 2;
                self.expanded = false;
            }
            ui.weak("Drop audio or right-click a channel to replace its sample");
        });

        let width = ui.available_width() - 12.;
        let h = ((ui.available_height() - 5.) / self.p.tracks.len() as f32).clamp(32., 48.);
        let mut select = None;
        let mut toggle = None;
        let mut replacement = None;
        ScrollArea::both()
            .auto_shrink([false, false])
            .id_salt("steps")
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                for (i, t) in self.p.tracks.iter().enumerate() {
                    let pat = if i == self.sel { self.pat } else { 0 };
                    let notes = &t.patterns[pat];
                    let cols = if t.sound == Sound::Sample {
                        16
                    } else {
                        t.size.ceil() as usize
                    };
                    let w = ((width - 174.) / 16.).max(19.);
                    let (r, b) =
                        ui.allocate_exact_size(vec2(174. + cols as f32 * w, h), Sense::click());
                    if let Some(path) = b.dnd_release_payload::<PathBuf>() {
                        replacement = Some((i, (*path).clone()));
                    }
                    if b.contains_pointer() {
                        if let Some(path) =
                            ui.input(|s| s.raw.dropped_files.first().and_then(|f| f.path.clone()))
                        {
                            replacement = Some((i, path));
                        }
                    }
                    if b.secondary_clicked()
                        && b.interact_pointer_pos()
                            .is_some_and(|p| p.x < r.left() + 174.)
                    {
                        if let Some(path) = FileDialog::new()
                            .add_filter("Replace sample", &["wav", "ogg", "mp3", "flac"])
                            .pick_file()
                        {
                            replacement = Some((i, path));
                        }
                    }
                    let p = ui.painter_at(r);
                    let c = PAL[t.color];
                    let fg = ui.visuals().text_color();
                    let bg = ui.visuals().extreme_bg_color;
                    let o = r.min;
                    let y = h / 2.;
                    if i == self.sel {
                        p.rect_filled(r, 5, c.gamma_multiply(0.08));
                    }
                    p.circle_filled(o + vec2(12., y), 4., if t.mute { sub(ui) } else { c });
                    label(&p, o + vec2(26., y), format!("{:02}", i + 1), sub(ui), 11.);
                    label(
                        &p,
                        o + vec2(52., y),
                        t.name.chars().take(15).collect::<String>(),
                        fg,
                        13.,
                    );
                    if t.sound == Sound::Sample {
                        label(
                            &p,
                            o + vec2(180., y),
                            "Audio   •   Edit in the Inspector",
                            c,
                            12.,
                        );
                    } else {
                        for k in 0..cols {
                            let rect = boxr(
                                o,
                                174. + k as f32 * w + (if k % 4 == 0 { 4. } else { 1. }),
                                5.,
                                w - if k % 4 == 0 { 7. } else { 4. },
                                h - 10.,
                            );
                            let on = notes.iter().find(|n| n.at.floor() as usize == k);
                            let color = if let Some(n) = on {
                                c.gamma_multiply(0.55 + n.vel * 0.45)
                            } else if k / 4 % 2 == 0 {
                                ui.visuals().widgets.inactive.bg_fill
                            } else if self.prefs.light {
                                rgb(207, 213, 225)
                            } else {
                                rgb(55, 59, 76)
                            };
                            p.rect_filled(rect, 4, color);
                            if on.is_some() {
                                p.hline(
                                    rect.shrink(5.).x_range(),
                                    rect.bottom() - 4.,
                                    (1., bg.gamma_multiply(0.36)),
                                );
                            }
                            if b.hover_pos().is_some_and(|v| rect.contains(v))
                                || self.playing() && k == (self.head % t.size) as usize
                            {
                                p.rect_stroke(rect, 4, (1.5, fg), StrokeKind::Inside);
                            }
                        }
                    }
                    if let Some(pos) = b.interact_pointer_pos() {
                        if b.clicked() || b.secondary_clicked() {
                            select = Some(i);
                            let x = pos.x - o.x;
                            if x < 22. {
                                toggle = Some((i, None, false))
                            } else if x >= 174. && t.sound != Sound::Sample {
                                toggle = Some((
                                    i,
                                    Some(((x - 174.) / w) as usize),
                                    b.secondary_clicked(),
                                ))
                            }
                            if b.double_clicked() && x < 174. {
                                self.expanded = false;
                                self.tab = 1
                            }
                        }
                    }
                }
            });
        if let Some(i) = select {
            if i != self.sel {
                self.select(i)
            }
        }
        if let Some((i, path)) = replacement {
            self.replace_sample(i, path);
            return;
        }
        if let Some((i, k, right)) = toggle {
            let t = &mut self.p.tracks[i];
            if let Some(k) = k {
                let key = t.key();
                let v = &mut t.patterns[self.pat];
                if let Some(j) = v.iter().position(|n| n.at.floor() as usize == k) {
                    if right {
                        self.inspect = true;
                        self.note = Some(j);
                        return;
                    }
                    v.retain(|n| n.at.floor() as usize != k);
                    self.nav.note_ids.clear();
                    self.note = None
                } else {
                    let mut n = Note::new(k as f32, key);
                    n.vel = self.vel;
                    v.push(n);
                    if t.clips.is_empty() {
                        t.clips.push(Clip::new(0., t.size, self.pat))
                    }
                    self.note = Some(v.len() - 1)
                }
            } else {
                t.mute = !t.mute
            }
            self.changed = true
        }
    }

    fn piano(&mut self, ui: &mut Ui) {
        if ui.rect_contains_pointer(ui.available_rect_before_wrap()) {
            if ui.input(|s| s.pointer.any_pressed()) {
                self.nav.track_focus = false;
                self.nav.piano = true;
            }
            let (m, d) = crate::navigation::wheel(ui);
            if m.ctrl && d != 0. {
                self.cell = (self.cell * 1.12f32.powf(d)).clamp(10., 70.)
            } else if !m.shift && d != 0. {
                self.key = (self.key + (d * 3.) as i32).clamp(0, 127)
            }
            if ui.input(|a| a.pointer.middle_down()) {
                self.nav.pscroll.x =
                    (self.nav.pscroll.x - ui.input(|a| a.pointer.delta().x)).max(0.);
            }
        }

        let t = &mut self.p.tracks[self.sel];
        let col = PAL[t.color];
        let notes = &mut t.patterns[self.pat];
        let bounds = ui.available_rect_before_wrap();
        let tools = Rect::from_min_size(bounds.min, vec2(174., bounds.height()));
        ui.painter().rect_filled(tools, 0, ui.visuals().panel_fill);
        ui.scope_builder(UiBuilder::new().max_rect(tools.shrink(5.)), |ui| {
            ScrollArea::vertical().id_salt("note-tools").show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(4., 4.);
                ui.spacing_mut().slider_width = 96.;
                ui.add(Label::new(RichText::new(&t.name).color(col).size(15.)).truncate());
                ui.horizontal(|ui| {
                    txt(ui, "STEPS");
                    if t.sound != Sound::Sample {
                        self.changed |= ui
                            .add(DragValue::new(&mut t.size).range(1.0..=512.))
                            .changed()
                    }
                });
                let velocity = ui.add(
                    Slider::new(&mut self.vel, 0.01..=1.)
                        .show_value(false)
                        .text("Velocity"),
                );
                if velocity.changed() {
                    for (j, n) in notes.iter_mut().enumerate() {
                        if self.nav.note_ids.contains(&j) || self.note == Some(j) {
                            n.vel = self.vel;
                            self.changed = true;
                        }
                    }
                }
                ui.horizontal(|ui| {
                    for d in [-12, -1, 1, 12] {
                        if ui
                            .add_sized([34., 24.], Button::new(format!("{d:+}")))
                            .on_hover_text("Transpose selection")
                            .clicked()
                        {
                            for (j, n) in notes.iter_mut().enumerate() {
                                if self.nav.note_ids.contains(&j) || self.note == Some(j) {
                                    n.key = (n.key as i32 + d).clamp(0, 127) as u8;
                                    self.changed = true;
                                }
                            }
                        }
                    }
                });
                egui::Grid::new("tools")
                    .num_columns(2)
                    .spacing(vec2(3., 4.))
                    .show(ui, |ui| {
                        if ui.add_sized([77., 25.], Button::new("Quantize")).clicked() {
                            for n in notes.iter_mut() {
                                n.at = snap(n.at, self.grid)
                            }
                            self.changed = true
                        }
                        if ui.add_sized([77., 25.], Button::new("Legato")).clicked() {
                            notes.sort_by(|a, b| a.at.total_cmp(&b.at));
                            for j in 1..notes.len() {
                                notes[j - 1].len = (notes[j].at - notes[j - 1].at).max(0.125)
                            }
                            self.nav.note_ids.clear();
                            self.note = None;
                            self.changed = true
                        }
                        ui.end_row();
                        if ui
                            .add_sized([77., 25.], Button::new("Chord"))
                            .on_hover_text("Minor triad on selected note")
                            .clicked()
                        {
                            if let Some(n) = self.note.and_then(|i| notes.get(i)).copied() {
                                for d in [3, 7] {
                                    if n.key <= 127 - d {
                                        notes.push(Note {
                                            key: n.key + d,
                                            ..n
                                        })
                                    }
                                }
                                self.changed = true
                            }
                        }
                        if ui.add_sized([77., 25.], Button::new("Fit notes")).clicked() {
                            if let (Some(lo), Some(hi)) = (
                                notes.iter().map(|n| n.key).min(),
                                notes.iter().map(|n| n.key).max(),
                            ) {
                                self.key = (lo as i32 + hi as i32) / 2;
                                self.cell = (ui.available_height() / ((hi - lo) as f32 + 5.))
                                    .clamp(12., 32.);
                                self.nav.pscroll = Vec2::ZERO;
                            }
                        }
                        ui.end_row();
                        if ui.add_sized([77., 25.], Button::new("Octave +")).clicked() {
                            self.key = (self.key + 12).min(120)
                        }
                        if ui.add_sized([77., 25.], Button::new("Octave −")).clicked() {
                            self.key = (self.key - 12).max(6)
                        }
                    });
                ui.spacing_mut().slider_width = 101.;
                ui.add(
                    Slider::new(&mut self.cell, 12.0..=35.)
                        .show_value(false)
                        .text("Zoom"),
                );
            });
        });
        let keys = Rect::from_min_max(bounds.min + vec2(180., 0.), bounds.max);
        ui.scope_builder(UiBuilder::new().max_rect(keys), |ui| {
            let w = ui.available_width() - 10.;
            let h = ui.available_height() - 34.;
            let rows = (h / self.cell).floor().max(3.) as i32;
            let top = (self.key + rows / 2).min(127).max(rows - 1);
            let dx = ((w - 52.) / t.size).max(self.cell * 1.6);
            let (ruler, _) = ui.allocate_exact_size(vec2(w, 18.), Sense::hover());
            let marks = ui.painter_at(ruler);
            marks.rect_filled(ruler, 0, ui.visuals().extreme_bg_color);
            for beat in 0..=(t.size / 4.) as usize {
                let x = ruler.left() + 52. + beat as f32 * 4. * dx - self.nav.pscroll.x;
                if x < ruler.left() + 50. || x > ruler.right() {
                    continue;
                }
                marks.vline(x, ruler.y_range(), (1., sub(ui).gamma_multiply(0.35)));
                marks.text(
                    pos2(x + 5., ruler.center().y),
                    Align2::LEFT_CENTER,
                    format!("{}.{}", beat / 4 + 1, beat % 4 + 1),
                    FontId::proportional(11.),
                    sub(ui),
                );
            }
            let piano_output = ScrollArea::both()
                .scroll_offset(self.nav.pscroll)
                .auto_shrink([false, false])
                .id_salt("notes")
                .show(ui, |ui| {
                    let (r, b) = ui.allocate_exact_size(
                        vec2(52. + t.size * dx, rows as f32 * self.cell),
                        Sense::click_and_drag(),
                    );
                    let o = r.min;
                    let p = ui.painter_at(r);
                    let fg = ui.visuals().text_color();
                    let bg = ui.visuals().extreme_bg_color;
                    for j in 0..rows {
                        let key = top - j;
                        let pc = key % 12;
                        let y = j as f32 * self.cell;
                        let black = matches!(pc, 1 | 3 | 6 | 8 | 10);
                        p.rect_filled(
                            boxr(o, 0., y, r.width(), self.cell - 1.),
                            0,
                            if black {
                                bg
                            } else {
                                ui.visuals().widgets.inactive.bg_fill
                            },
                        );
                        p.rect_filled(
                            boxr(o, 0., y, 51., self.cell - 1.),
                            2,
                            if black {
                                rgb(34, 39, 50)
                            } else {
                                rgb(207, 215, 226)
                            },
                        );
                        label(
                            &p,
                            o + vec2(8., y + self.cell / 2.),
                            format!(
                                "{}{}",
                                ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]
                                    [pc as usize],
                                key / 12 - 1
                            ),
                            if black {
                                Color32::WHITE
                            } else {
                                Color32::BLACK
                            },
                            11.,
                        );
                    }
                    for k in 0..t.size.ceil() as usize {
                        p.vline(
                            o.x + 52. + k as f32 * dx,
                            r.y_range(),
                            (1., fg.gamma_multiply(if k % 4 == 0 { 0.25 } else { 0.075 })),
                        );
                    }
                    let rect = |n: &Note| {
                        boxr(
                            o,
                            52. + n.at * dx,
                            (top - n.key as i32) as f32 * self.cell + 1.,
                            (n.len * dx - 1.).max(3.),
                            self.cell - 2.,
                        )
                    };
                    let (mouse, start, down, ctrl) = ui.input(|a| {
                        (
                            a.pointer.interact_pos(),
                            a.pointer.primary_pressed(),
                            a.pointer.primary_down(),
                            a.modifiers.ctrl,
                        )
                    });
                    if let Some(pos) = mouse.filter(|pos| b.hovered() && pos.x >= o.x + 52.) {
                        self.nav.note_hover =
                            Some(snap((pos.x - o.x - 52.) / dx, self.grid).max(0.));
                        if start && ctrl {
                            self.nav.note_box = Some(pos);
                            self.ndrag = None;
                        }
                    }
                    let selecting = self.nav.note_box.is_some();
                    if let Some(origin) = self.nav.note_box {
                        let area = Rect::from_two_pos(origin, mouse.unwrap_or(origin)).intersect(r);
                        self.nav.note_ids = notes
                            .iter()
                            .enumerate()
                            .filter(|(_, n)| area.intersects(rect(n)))
                            .map(|(i, _)| i)
                            .collect();
                        self.note = self.nav.note_ids.first().copied();
                        p.rect_filled(area, 1, col.gamma_multiply(0.16));
                        p.rect_stroke(area, 1, (1., col), StrokeKind::Inside);
                        if !down {
                            self.nav.note_box = None;
                        }
                    }
                    for (i, n) in notes.iter().enumerate() {
                        let rr = rect(n);
                        p.rect_filled(rr, 2, col.gamma_multiply(0.62 + n.vel * 0.38));
                        if rr.width() > 38. {
                            label(
                                &p,
                                rr.left_center() + vec2(4., 0.),
                                format!(
                                    "{}{}",
                                    [
                                        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#",
                                        "B"
                                    ][n.key as usize % 12],
                                    n.key as i32 / 12 - 1
                                ),
                                rgb(23, 26, 31),
                                10.,
                            );
                        }
                        if self.nav.note_ids.contains(&i) || self.note == Some(i) {
                            p.rect_stroke(rr, 3, (1.5, fg), StrokeKind::Inside);
                        }
                        p.vline(
                            rr.right() - 4.,
                            rr.shrink(4.).y_range(),
                            (1., Color32::BLACK),
                        );
                    }
                    if let Some(c) = t.clips.iter().find(|c| {
                        c.pat == self.pat && self.head >= c.at && self.head < c.at + c.len
                    }) {
                        playhead(&p, o.x + 52. + (self.head - c.at + c.offset) * dx, r, col)
                    }
                    if let Some(pos) = b.interact_pointer_pos().filter(|_| !selecting) {
                        let at = (pos.x - o.x - 52.) / dx;
                        let key = (top - ((pos.y - o.y) / self.cell) as i32).clamp(0, 127) as u8;
                        if b.clicked() || b.secondary_clicked() || b.drag_started() {
                            self.nav.note_ids.clear();
                            let start = ui.input(|a| a.pointer.press_origin()).unwrap_or(pos);
                            if let Some(j) = notes.iter().rposition(|n| rect(n).contains(start)) {
                                let n = notes[j];
                                if b.secondary_clicked() {
                                    notes.remove(j);
                                    self.nav.note_ids.clear();
                                    self.note = None;
                                    self.changed = true
                                } else {
                                    self.note = Some(j);
                                    self.inspect = true;
                                    self.vel = n.vel;
                                    self.ndrag = Some((
                                        j,
                                        n.at,
                                        n.len,
                                        n.key,
                                        rect(&n).right() - start.x < 8.,
                                    ))
                                }
                            } else if !b.secondary_clicked() && at >= 0. {
                                let mut n = Note::new((at / self.grid).floor() * self.grid, key);
                                n.len = self.grid;
                                n.vel = self.vel;
                                notes.push(n);
                                if t.clips.is_empty() {
                                    t.clips.push(Clip::new(0., t.size, self.pat))
                                }
                                self.note = Some(notes.len() - 1);
                                self.changed = true;
                                self.ndrag = Some((notes.len() - 1, n.at, n.len, n.key, true))
                            }
                        }
                        if b.dragged() {
                            if let Some((j, x, l, k, resize)) = self.ndrag {
                                if let Some(n) = notes.get_mut(j) {
                                    let d = ui.input(|a| {
                                        a.pointer.interact_pos().unwrap_or_default()
                                            - a.pointer.press_origin().unwrap_or_default()
                                    });
                                    if resize {
                                        n.len = snap(l + d.x / dx, self.grid).max(self.grid)
                                    } else {
                                        n.at = snap(x + d.x / dx, self.grid).max(0.);
                                        n.key = (k as i32 - (d.y / self.cell).round() as i32)
                                            .clamp(0, 127)
                                            as u8
                                    }
                                    self.changed = true
                                }
                            }
                        }
                    }
                    if b.drag_stopped() {
                        self.ndrag = None
                    }
                });
            self.nav.pscroll = piano_output.state.offset;
        });
    }
    fn automation(&mut self, ui: &mut Ui) {
        let mut target = self.fx.target;
        ui.horizontal(|ui| {
            ui.menu_button("Automation", |ui| {
                if ui.key_button("Track volume").clicked() {
                    target = None;
                    ui.close_menu();
                }
                for i in [self.sel, usize::MAX] {
                    if let Some(track) = self.p.channel(i) {
                        for (id, (name, _, _, _)) in track.native.lanes.iter().enumerate() {
                            if ui
                                .key_button(format!("{} / Rustle / {}", track.name, name))
                                .clicked()
                            {
                                target = Some((i, usize::MAX, id as u32));
                                ui.close_menu();
                            }
                        }
                        for (j, slot) in track.inserts.iter().enumerate() {
                            for (id, name, _) in &slot.curves {
                                if ui
                                    .key_button(format!(
                                        "{} / {} / {}",
                                        track.name, slot.name, name
                                    ))
                                    .clicked()
                                {
                                    target = Some((i, j, *id));
                                    ui.close_menu();
                                }
                            }
                        }
                    }
                }
            });
            ui.label("Click to add a point   ·   Drag to move   ·   Right-click to remove");
        });
        self.fx.target = target;
        let i = target.map_or(self.sel, |x| x.0);
        let total = (self.p.bars * 16) as f32;
        let Some(t) = self.p.channel_mut(i) else {
            self.fx.target = None;
            return;
        };
        let c = PAL[t.color];
        let (points, max) = if let Some((_, usize::MAX, id)) = target {
            let Some((name, low, high, points)) = t.native.lanes.get_mut(id as usize) else {
                self.fx.target = None;
                return;
            };
            ui.horizontal(|ui| {
                ui.colored_label(
                    c,
                    format!("{}  /  {}    {:.1} … {:.1}", t.name, name, low, high),
                );
                if let Some(first) = points.first() {
                    let mut start = first[0];
                    if ui
                        .add(
                            DragValue::new(&mut start)
                                .range(0.0..=total)
                                .prefix("Start  "),
                        )
                        .changed()
                    {
                        let d = start - first[0];
                        for p in points.iter_mut() {
                            p[0] += d;
                        }
                        self.changed = true;
                    }
                }
                if ui.key_button("Clear").clicked() {
                    points.clear();
                    self.changed = true;
                }
            });
            (points, 1.)
        } else if let Some((_, j, id)) = target {
            let Some(slot) = t.inserts.get_mut(j) else {
                self.fx.target = None;
                return;
            };
            let Some((_, name, points)) = slot.curves.iter_mut().find(|x| x.0 == id) else {
                self.fx.target = None;
                return;
            };
            ui.colored_label(c, format!("{}  /  {}  /  {}", t.name, slot.name, name));
            (points, 1.0)
        } else {
            ui.colored_label(c, format!("{}  /  Volume", t.name));
            (&mut t.auto, 1.5)
        };
        let (r, b) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let p = ui.painter_at(r);
        p.rect_filled(r, 5, ui.visuals().extreme_bg_color);

        if let Some((_, usize::MAX, id)) = target {
            if let Some((first, last)) = points.first().zip(points.last()) {
                p.rect_filled(
                    Rect::from_min_max(
                        pos2(r.left() + first[0] / total * r.width(), r.top()),
                        pos2(r.left() + last[0] / total * r.width(), r.bottom()),
                    ),
                    2,
                    c.gamma_multiply(0.1),
                );
            }
            let _ = id;
        }
        let pt = |a: [f32; 2]| {
            r.left_bottom() + vec2(a[0] / total * r.width(), -a[1] * r.height() / max)
        };
        for k in 0..(total as usize / 16) {
            p.vline(
                pt([k as f32 * 16., 0.]).x,
                r.y_range(),
                (1., sub(ui).gamma_multiply(0.25)),
            );
        }
        let mut prev = pt(points.first().copied().unwrap_or([0., 1.]));
        for &a in points.iter() {
            p.line_segment([prev, pt(a)], (2., c));
            p.circle_filled(pt(a), 5., c);
            prev = pt(a)
        }
        if points.len() < 2 {
            p.line_segment(
                [prev, pt([total, points.last().map_or(1., |p| p[1])])],
                (2., c),
            );
        }
        playhead(&p, pt([self.head, 0.]).x, r, c);
        self.changed |= point_editor(
            ui,
            &b,
            r,
            r.left(),
            r.width() / total,
            (0., total),
            self.grid,
            max,
            points,
        );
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
    s.key = 60;
    s.cell = 20.;
    s.p.tracks[1].size = 16.;
    s.p.tracks[1].patterns[0] = vec![Note::new(1., 60), Note::new(3., 62), Note::new(13., 61)];
    let mut draw = |events: Vec<Event>| {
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
    let a = pos2(257., 90.);
    let b = pos2(510., 425.);
    draw(vec![]);
    draw(vec![Event::PointerMoved(a), pt(a, true)]);
    draw(vec![Event::PointerMoved(b)]);
    draw(vec![pt(b, false)]);
    assert_eq!(s.nav.note_ids.len(), 2);
    send(&mut s, Event::Copy);
    s.nav.note_hover = Some(6.);
    send(&mut s, Event::Paste("Rustle".into()));
    let notes = &s.p.tracks[1].patterns[0];
    assert_eq!(notes.len(), 5);
    assert_eq!((notes[3].at, notes[4].at, notes[4].key), (6., 8., 62));
}
