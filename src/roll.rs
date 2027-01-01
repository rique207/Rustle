// Piano Roll: tools on top, every key on the left, velocities at the bottom.
use super::*;
use crate::editors::{label, playhead, snap};
use crate::ui::{rgb, sub, txt, StudioButton as _};
use egui::*;
use egui_phosphor::regular as icon;

mod tools;

const KEYS: f32 = 66.;
const RULER: f32 = 22.;
const LANE: f32 = 62.;
const NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];
const CHORDS: [(&str, &[u8]); 7] = [
    ("Major", &[4, 7]),
    ("Minor", &[3, 7]),
    ("Major 7", &[4, 7, 11]),
    ("Minor 7", &[3, 7, 10]),
    ("Dominant 7", &[4, 7, 10]),
    ("Sus 4", &[5, 7]),
    ("Octave", &[12]),
];
#[derive(Clone, Copy, PartialEq)]
pub enum Grab {
    Move,
    Resize,
    Velocity,
    Erase,
    View,
}
#[derive(Default)]
pub struct Roll {
    // Top-left corner of the view, in pixels.
    pub scroll: Vec2,
    zoom: f32,
    shown: Option<(usize, usize)>,
    grab: Option<Grab>,
    // 0 draws, 1 selects, 2 moves the view.
    pub tool: usize,
    // The notes under the pointer drag, as they were when it started.
    from: Vec<(usize, Note)>,
    length: f32,
    heard: Option<(u8, usize)>,
    // Where the grid was drawn, and the width of one step.
    pub grid: Option<(Rect, f32)>,
}
fn black(key: i32) -> bool {
    matches!(key.rem_euclid(12), 1 | 3 | 6 | 8 | 10)
}
pub fn key_name(key: i32) -> String {
    format!("{}{}", NAMES[key.rem_euclid(12) as usize], key / 12 - 1)
}
// Steps in a pattern that is written here.
const LONGEST: f32 = 512.;
impl Studio {
    fn hear(&mut self, key: Option<u8>) {
        let next = key.map(|k| (k, self.sel));
        if self.nav.roll.heard == next {
            return;
        }
        if let Some(a) = &self.a {
            if let Some((k, i)) = self.nav.roll.heard {
                a.notes.force_push((k, 0, i));
            }
            if let Some((k, i)) = next {
                a.notes.force_push((k, 100, i));
            }
        }
        self.nav.roll.heard = next;
    }
    // Notes that a tool works on: the selection, or everything when nothing is selected.
    fn chosen(&self) -> Vec<usize> {
        let count = self.p.tracks[self.sel].patterns[self.pat].len();
        let ids: Vec<usize> = self
            .nav
            .note_ids
            .iter()
            .copied()
            .chain(self.note)
            .filter(|&j| j < count)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        if ids.is_empty() {
            (0..count).collect()
        } else {
            ids
        }
    }
    // Make room for notes past the end, one bar at a time, and stretch whole clips with it.
    fn grow_pattern(&mut self) {
        let t = &mut self.p.tracks[self.sel];
        let end = t.patterns[self.pat]
            .iter()
            .map(|n| n.at + n.len)
            .fold(0., f32::max);
        if end <= t.size + 0.001 {
            return;
        }
        let old = t.size;
        t.size = ((end / 16. - 0.001).ceil() * 16.).min(t.size.max(LONGEST));
        for c in &mut t.clips {
            if c.pat == self.pat && c.source.is_none() && c.offset == 0. && c.len == old {
                c.len = t.size;
            }
        }
        self.changed = true;
    }
    fn roll_tools(&mut self, ui: &mut Ui, view: f32) {
        let ids = self.chosen();
        let picked = !self.nav.note_ids.is_empty() || self.note.is_some();
        let (sel, pat) = (self.sel, self.pat);
        let mut wide = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            let t = &mut self.p.tracks[sel];
            ui.add_sized(
                [120., 24.],
                Label::new(RichText::new(crate::lang::own(&t.name)).color(crate::backdrop::hue(t.color)).size(15.)).truncate(),
            );
            let ac = crate::backdrop::hue(t.color);
            for (i, (glyph, hint)) in [
                (icon::PENCIL_SIMPLE, "Draw  ·  Click to add, drag to move"),
                (icon::SELECTION, "Select  ·  Also Ctrl + drag"),
                (icon::HAND, "Move the view  ·  Also by holding the mouse wheel"),
            ]
            .into_iter()
            .enumerate()
            {
                if crate::ui::button(ui, glyph, self.nav.roll.tool == i, ac)
                    .on_hover_text(hint)
                    .clicked()
                {
                    self.nav.roll.tool = i;
                }
            }
            txt(ui, "SNAP");
            ComboBox::from_id_salt("roll-snap")
                .width(58.)
                .selected_text(format!("1/{}", (16. / self.grid) as i32))
                .show_ui(ui, |ui| {
                    for n in [1, 2, 4, 8, 16, 32, 64] {
                        ui.choice(&mut self.grid, 16. / n as f32, format!("1/{n}"));
                    }
                });
            txt(ui, "STEPS");
            // Files of other programs can bring longer ones, which keep their length.
            let t_most = t.size.max(LONGEST);
            self.changed |= ui
                .add(DragValue::new(&mut t.size).range(1.0..=t_most))
                .on_hover_text("Pattern length")
                .changed();
            ui.separator();
            let notes = &mut t.patterns[pat];
            let scope = if picked { "selected notes" } else { "all notes" };
            if ui
                .key_button("Quantize")
                .on_hover_text(format!("Snap {scope} to the grid"))
                .clicked()
            {
                for &j in &ids {
                    notes[j].at = snap(notes[j].at, self.grid);
                }
                self.changed = true;
            }
            if ui
                .key_button("Legato")
                .on_hover_text(format!("Stretch {scope} up to the next one"))
                .clicked()
            {
                let mut starts: Vec<f32> = ids.iter().map(|&j| notes[j].at).collect();
                starts.sort_by(f32::total_cmp);
                for &j in &ids {
                    if let Some(next) = starts.iter().find(|&&x| x > notes[j].at + 0.001) {
                        notes[j].len = (next - notes[j].at).max(0.125);
                    }
                }
                self.changed = true;
            }
            ui.add_enabled_ui(picked, |ui| {
                ui.menu_button(format!("Chord {}", icon::CARET_DOWN), |ui| {
                    for (name, steps) in CHORDS {
                        if ui.key_button(name).clicked() {
                            for &j in &ids {
                                let n = notes[j];
                                for d in steps {
                                    if n.key + d <= 127 {
                                        self.nav.note_ids.insert(notes.len());
                                        notes.push(Note {
                                            key: n.key + d,
                                            ..n
                                        });
                                    }
                                }
                                self.nav.note_ids.insert(j);
                            }
                            self.changed = true;
                            ui.close_menu();
                        }
                    }
                })
                .response
                .on_hover_text("Build a chord on the selected notes");
            });
            ui.menu_button(format!("Tools {}", icon::CARET_DOWN), |ui| {
                for (k, (group, list)) in tools::TOOLS.into_iter().enumerate() {
                    if k > 0 {
                        ui.separator();
                    }
                    ui.label(RichText::new(group).size(11.).color(sub(ui)));
                    for &(tool, name, about) in list {
                        let on = !ids.is_empty();
                        let b = ui.add_enabled(on, Button::new(name).min_size(vec2(170., 0.)));
                        if b.on_hover_text(format!("{about}  ·  {scope}")).clicked() {
                            let old: Vec<Note> = ids.iter().map(|&j| notes[j]).collect();
                            let seed = ui.input(|i| (i.time * 1000.) as u32);
                            let new = tools::work(tool, &old, self.grid, seed);
                            let mut keep = 0..;
                            notes.retain(|_| !ids.contains(&keep.next().unwrap()));
                            self.nav.note_ids.clear();
                            self.note = None;
                            if picked {
                                self.nav.note_ids = (notes.len()..notes.len() + new.len()).collect();
                            }
                            notes.extend(new);
                            wide = true;
                            self.changed = true;
                            ui.close_menu();
                        }
                    }
                }
                ui.separator();
                let mut ghosts = !self.prefs.lonely;
                if crate::ui::check(ui, &mut ghosts, "Show other channels").clicked() {
                    self.prefs.lonely = !ghosts;
                }
            });
            ui.separator();
            for d in [-12, -1, 1, 12] {
                if ui
                    .key_button(format!("{d:+}"))
                    .on_hover_text(format!("Transpose {scope}"))
                    .clicked()
                {
                    for &j in &ids {
                        notes[j].key = (notes[j].key as i32 + d).clamp(0, 127) as u8;
                    }
                    self.changed = true;
                }
            }
            if ui.available_width() > 210. {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .key_button("Show all")
                        .on_hover_text("Fit every note in the view")
                        .clicked()
                    {
                        self.nav.roll.zoom = 1.;
                        let lo = notes.iter().map(|n| n.key).min().unwrap_or(60) as f32;
                        let hi = notes.iter().map(|n| n.key).max().unwrap_or(60) as f32;
                        self.cell = (view / (hi - lo + 5.)).clamp(11., 30.);
                        self.nav.roll.scroll =
                            vec2(0., (127.5 - (lo + hi) / 2.) * self.cell - view / 2.);
                    }
                    ui.spacing_mut().slider_width = 70.;
                    let mut zoom = self.nav.roll.zoom.log2();
                    if ui
                        .add(Slider::new(&mut zoom, 0.0..=5.).show_value(false))
                        .on_hover_text("Zoom  ·  Ctrl + wheel for time, Alt + wheel for keys")
                        .changed()
                    {
                        self.nav.roll.zoom = zoom.exp2();
                    }
                    ui.label(icon::MAGNIFYING_GLASS);
                });
            }
        });
        if wide {
            self.grow_pattern();
        }
    }
    pub fn piano(&mut self, ui: &mut Ui) {
        if self.p.tracks[self.sel].is_audio() {
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() * 0.5 - 60.).max(8.));
                ui.label(RichText::new(icon::WAVEFORM).size(28.).color(self.accent()));
                ui.label(RichText::new("This track holds a recording").size(17.));
                ui.weak("Select a synth track to write notes, or tune the recording instead");
                ui.add_space(8.);
                if ui.key_button("Open the pitch editor").clicked() {
                    let t = &self.p.tracks[self.sel];
                    let clip = self.clip.and_then(|j| t.clips.get(j)).or(t.clips.first());
                    if let Some(c) = clip {
                        let src = c.source.as_deref().unwrap_or(t);
                        self.pitch_editor =
                            Some(crate::pitch::Pitch::new(self.sel, c, src, self.p.bpm));
                    }
                }
            });
            return;
        }
        let whole = ui.available_rect_before_wrap();
        if ui.rect_contains_pointer(whole) && ui.input(|s| s.pointer.any_pressed()) {
            self.nav.track_focus = false;
            self.nav.piano = true;
        }
        if self.nav.roll.zoom < 1. {
            self.nav.roll.zoom = 1.;
        }
        self.cell = self.cell.clamp(10., 40.);
        self.roll_tools(ui, whole.height() - 34. - RULER - LANE - 8.);
        ui.add_space(3.);

        let (r, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let ruler = Rect::from_min_max(
            r.min + vec2(KEYS, 0.),
            pos2(r.right(), r.top() + RULER),
        );
        let lane = Rect::from_min_max(
            pos2(r.left() + KEYS, (r.bottom() - LANE).max(ruler.bottom() + 40.)),
            r.max,
        );
        let grid = Rect::from_min_max(ruler.left_bottom(), pos2(r.right(), lane.top() - 7.));
        let rail = Rect::from_min_max(
            pos2(r.left(), grid.top()),
            pos2(grid.left() - 1., grid.bottom()),
        );
        if !grid.is_positive() {
            return;
        }
        let (sel, pat) = (self.sel, self.pat);
        let size = self.p.tracks[sel].size;
        let fit = grid.width() / size.clamp(16., 128.);
        if self.nav.roll.shown != Some((sel, pat)) {
            // Open on the notes, not on some fixed octave.
            self.nav.roll.shown = Some((sel, pat));
            let notes = &self.p.tracks[sel].patterns[pat];
            let lo = notes.iter().map(|n| n.key).min().unwrap_or(self.key as u8);
            let hi = notes.iter().map(|n| n.key).max().unwrap_or(self.key as u8);
            let mid = (lo as f32 + hi as f32) / 2.;
            self.nav.roll.scroll = vec2(0., (127.5 - mid) * self.cell - grid.height() / 2.);
        }
        let mouse = ui.input(|s| s.pointer.interact_pos()).unwrap_or_default();
        let inside = ui.rect_contains_pointer(r);
        let (m, d) = crate::navigation::wheel(ui);
        if inside && d != 0. {
            let roll = &mut self.nav.roll;
            if m.ctrl {
                let x = mouse.x - grid.left();
                let old = roll.zoom;
                roll.zoom = (old * 1.2f32.powf(d)).clamp(1., 32.);
                roll.scroll.x = (roll.scroll.x + x) * roll.zoom / old - x;
            } else if m.alt {
                let y = mouse.y - grid.top();
                let old = self.cell;
                self.cell = (old * 1.12f32.powf(d)).clamp(10., 40.);
                roll.scroll.y = (roll.scroll.y + y) * self.cell / old - y;
            } else if m.shift {
                roll.scroll.x -= d * 80.;
            } else {
                roll.scroll.y -= d * self.cell * 3.;
            }
        }
        let moving = self.nav.roll.grab == Some(Grab::View);
        // Hold the wheel to move the view, like in the playlist, even past the edges.
        let wheel_drag = ui.input(|s| {
            s.pointer.middle_down() && s.pointer.press_origin().is_some_and(|x| r.contains(x))
        });
        if wheel_drag || moving {
            self.nav.roll.scroll -= ui.input(|s| s.pointer.delta());
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }
        let dx = fit * self.nav.roll.zoom;
        let cell = self.cell;
        // Spare room at the end: writing there makes the pattern longer.
        let total = (size + (grid.width() * 0.55 / dx).max(16.)).min(size.max(LONGEST));
        let limit = vec2(
            (total * dx - grid.width()).max(0.),
            (128. * cell - grid.height()).max(0.),
        );
        // Turn the page when the playhead leaves the view.
        if self.playing() && self.nav.roll.grab.is_none() && !ui.input(|s| s.pointer.any_down()) {
            if let Some(x) = self.pattern_step(sel).map(|at| at * dx) {
                let from = self.nav.roll.scroll.x;
                if x < from || x > from + grid.width() {
                    self.nav.roll.scroll.x = x - 24.;
                }
            }
        }
        self.nav.roll.scroll = self.nav.roll.scroll.clamp(Vec2::ZERO, limit);
        let scroll = self.nav.roll.scroll;
        self.nav.roll.grid = Some((grid, dx));
        let x_of = |at: f32| grid.left() - scroll.x + at * dx;
        let y_of = |key: i32| grid.top() - scroll.y + (127 - key) as f32 * cell;
        let at_of = |x: f32| (x - grid.left() + scroll.x) / dx;
        let key_of = |y: f32| (127 - ((y - grid.top() + scroll.y) / cell).floor() as i32).clamp(0, 127);
        let rect = |n: &Note| {
            Rect::from_min_size(
                pos2(x_of(n.at), y_of(n.key as i32) + 1.),
                vec2((n.len * dx - 1.).max(4.), cell - 2.),
            )
        };

        // Background: keys, bars and beats.
        let col = crate::backdrop::hue(self.p.tracks[sel].color);
        let fg = ui.visuals().text_color();
        let bg = ui.visuals().extreme_bg_color;
        let muted = sub(ui);
        let light = self.prefs.light;
        let p = ui.painter_at(grid);
        let keys = ui.painter_at(rail);
        p.rect_filled(grid, 0, bg);
        let hover_key = (grid.contains(mouse) || rail.contains(mouse)).then(|| key_of(mouse.y));
        let first = key_of(grid.bottom());
        for key in first..=key_of(grid.top()) {
            let y = y_of(key);
            let row = Rect::from_min_size(pos2(grid.left(), y), vec2(grid.width(), cell));
            if !black(key) {
                p.rect_filled(row, 0, fg.gamma_multiply(0.045));
            }
            if key % 12 == 0 || key % 12 == 5 {
                p.hline(grid.x_range(), row.bottom(), (1., fg.gamma_multiply(if key % 12 == 0 { 0.2 } else { 0.08 })));
            }
            let mut tile = Rect::from_min_size(pos2(rail.left(), y), vec2(rail.width(), cell - 1.));
            if black(key) {
                keys.rect_filled(tile, 0, rgb(222, 227, 235));
                tile.max.x -= 22.;
            }
            let held = self.nav.roll.heard.is_some_and(|h| h.0 as i32 == key);
            keys.rect_filled(
                tile,
                2,
                if held || hover_key == Some(key) {
                    col
                } else if black(key) {
                    rgb(35, 39, 47)
                } else {
                    rgb(222, 227, 235)
                },
            );
            if key % 12 == 0 || hover_key == Some(key) {
                keys.text(
                    pos2(rail.right() - 5., y + cell / 2.),
                    Align2::RIGHT_CENTER,
                    key_name(key),
                    FontId::proportional(11.),
                    rgb(24, 27, 33),
                );
            }
        }
        let marks = ui.painter_at(ruler);
        marks.rect_filled(ruler, 0, ui.visuals().widgets.inactive.bg_fill);
        let bars = ui.painter_at(lane);
        bars.rect_filled(lane, 0, bg);
        for k in at_of(grid.left()).floor() as i32..=(at_of(grid.right()).ceil() as i32).min(total as i32) {
            let x = x_of(k as f32);
            let strength = if k % 16 == 0 {
                0.34
            } else if k % 4 == 0 {
                0.18
            } else if dx > 9. {
                0.065
            } else {
                continue;
            };
            let line = Stroke::new(1f32, fg.gamma_multiply(crate::backdrop::grid(strength)));
            p.vline(x, grid.y_range(), line);
            bars.vline(x, lane.y_range(), line);
            if k % 16 == 0 || k % 4 == 0 && dx > 11. {
                marks.vline(x, ruler.y_range(), line);
                let bar = k / 16 + 1;
                label(
                    &marks,
                    pos2(x + 5., ruler.center().y),
                    if k % 16 == 0 {
                        bar.to_string()
                    } else {
                        format!("{bar}.{}", k / 4 % 4 + 1)
                    },
                    if k % 16 == 0 { fg } else { muted },
                    11.,
                );
            }
        }
        let spare = Rect::from_min_max(pos2(x_of(size), grid.top()), grid.max);
        if spare.is_positive() {
            p.rect_filled(spare, 0, Color32::from_black_alpha(if light { 24 } else { 80 }));
            bars.rect_filled(
                Rect::from_x_y_ranges(spare.x_range(), lane.y_range()),
                0,
                Color32::from_black_alpha(if light { 24 } else { 80 }),
            );
        }

        // Input.
        let b = ui.interact(grid, ui.id().with("roll-grid"), Sense::click_and_drag());
        let vb = ui
            .interact(lane, ui.id().with("roll-velocity"), Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::ResizeVertical);
        let kb = ui.interact(rail, ui.id().with("roll-keys"), Sense::click_and_drag());
        let rb = ui
            .interact(ruler, ui.id().with("roll-ruler"), Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text_at_pointer("Drag to move the playhead  ·  Right-drag to scroll");
        // Scroll bars. They come last, so they win over the grid below them.
        let side = Rect::from_min_max(pos2(grid.right() - 11., grid.top()), grid.max);
        let foot = Rect::from_min_max(
            pos2(grid.left(), grid.bottom() - 11.),
            pos2(grid.right() - 11., grid.bottom()),
        );
        let mut hot = [false; 2];
        for (k, (area, on)) in [(foot, limit.x > 0.), (side, limit.y > 0.)]
            .into_iter()
            .enumerate()
        {
            if !on {
                continue;
            }
            let bar = ui
                .interact(area, ui.id().with(("roll-bar", k)), Sense::drag())
                .on_hover_cursor(CursorIcon::Default);
            hot[k] = bar.hovered() || bar.dragged();
            if bar.dragged() {
                let whole = [total * dx, 128. * cell][k];
                let shown = [grid.width(), grid.height()][k];
                self.nav.roll.scroll[k] += bar.drag_delta()[k] * whole / shown;
            }
        }
        let (origin, pressed, down, right, right_down, ctrl, shift, alt) = ui.input(|s| {
            (
                s.pointer.press_origin().unwrap_or_default(),
                s.pointer.primary_pressed(),
                s.pointer.primary_down(),
                s.pointer.secondary_pressed(),
                s.pointer.secondary_down(),
                s.modifiers.ctrl,
                s.modifiers.shift,
                s.modifiers.alt,
            )
        });
        let cells = self.grid;
        let near = |x: f32| {
            if alt {
                x
            } else {
                snap(x, cells)
            }
        };
        if b.hovered() {
            self.nav.note_hover = Some(snap(at_of(mouse.x), self.grid).max(0.));
        }
        if rb.dragged_by(PointerButton::Secondary) {
            self.nav.roll.scroll.x -= rb.drag_delta().x;
        } else if rb.is_pointer_button_down_on() && down {
            if mouse.x > grid.right() - 16. {
                self.nav.roll.scroll.x += 9.;
                ui.ctx().request_repaint();
            } else if mouse.x < grid.left() + 4. {
                self.nav.roll.scroll.x -= 9.;
                ui.ctx().request_repaint();
            }
            self.roll_seek(near(at_of(mouse.x)).clamp(0., size));
        }
        let mut hear = self.nav.roll.heard.map(|h| h.0).filter(|_| down);
        if kb.is_pointer_button_down_on() && down {
            hear = hover_key.map(|k| k as u8);
        }
        let selected = |s: &Self, j: usize| s.nav.note_ids.contains(&j) || s.note == Some(j);
        let mut inspect = false;
        let t = &self.p.tracks[sel];
        let notes = &t.patterns[pat];
        let hit = notes.iter().rposition(|n| rect(n).contains(mouse));
        let edge = hit.is_some_and(|j| {
            let q = rect(&notes[j]);
            q.right() - mouse.x < (q.width() * 0.4).min(8.)
        });
        let tool = self.nav.roll.tool;
        let hand = tool == 2;
        if b.hovered() && hand {
            ui.ctx().set_cursor_icon(if down { CursorIcon::Grabbing } else { CursorIcon::Grab });
        } else if b.hovered() && self.nav.roll.grab.is_none() && !ctrl {
            ui.ctx().set_cursor_icon(match (hit, edge) {
                (Some(_), true) => CursorIcon::ResizeHorizontal,
                (Some(_), false) => CursorIcon::Grab,
                _ => CursorIcon::Crosshair,
            });
        }
        if b.is_pointer_button_down_on() && pressed {
            if hand {
                self.nav.roll.grab = Some(Grab::View);
            } else if ctrl || hit.is_none() && tool == 1 {
                self.nav.note_box = Some(mouse);
                self.nav.roll.grab = None;
            } else if b.double_clicked() && hit.is_some() {
                inspect = true;
            } else if let Some(j) = hit {
                let n = notes[j];
                if !selected(self, j) {
                    self.nav.note_ids = [j].into();
                }
                self.note = Some(j);
                if shift {
                    // Shift drags a copy and leaves the original in place.
                    let ids: Vec<usize> = self.nav.note_ids.iter().copied().collect();
                    let list = &mut self.p.tracks[sel].patterns[pat];
                    let start = list.len();
                    for (k, &i) in ids.iter().enumerate() {
                        list.push(list[i]);
                        if i == j {
                            self.note = Some(start + k);
                        }
                    }
                    self.nav.note_ids = (start..start + ids.len()).collect();
                    self.changed = true;
                }
                self.vel = n.vel;
                self.nav.roll.length = n.len;
                self.nav.roll.grab = Some(if edge { Grab::Resize } else { Grab::Move });
                hear = Some(n.key);
            } else {
                let mut n = Note::new(
                    (at_of(mouse.x) / self.grid).floor() * self.grid,
                    key_of(mouse.y) as u8,
                );
                n.len = if self.nav.roll.length > 0. {
                    self.nav.roll.length
                } else {
                    t.step_len(self.p.bpm).max(self.grid)
                };
                n.vel = self.vel;
                let t = &mut self.p.tracks[sel];
                t.patterns[pat].push(n);
                if t.clips.is_empty() {
                    t.clips.push(Clip::new(0., size, pat));
                }
                let j = t.patterns[pat].len() - 1;
                self.note = Some(j);
                self.nav.note_ids = [j].into();
                self.nav.roll.grab = Some(Grab::Move);
                self.changed = true;
                hear = Some(n.key);
            }
            self.nav.roll.from = self.originals();
        }
        if b.double_clicked() && hit.is_some() {
            inspect = true;
        }
        if b.contains_pointer() && right && self.nav.roll.grab.is_none() {
            self.nav.roll.grab = Some(Grab::Erase);
        }
        if vb.is_pointer_button_down_on() && pressed {
            self.nav.roll.grab = Some(Grab::Velocity);
        }
        match self.nav.roll.grab {
            Some(Grab::View) if down => {}
            Some(Grab::Erase) if right_down => {
                let list = &mut self.p.tracks[sel].patterns[pat];
                if let Some(j) = hit.filter(|&j| j < list.len()) {
                    list.remove(j);
                    self.nav.note_ids.clear();
                    self.note = None;
                    self.changed = true;
                }
            }
            Some(Grab::Velocity) if down => {
                let v = ((lane.bottom() - 4. - mouse.y) / (lane.height() - 12.)).clamp(0.01, 1.);
                let some = !self.nav.note_ids.is_empty();
                let at = at_of(mouse.x);
                let list = &mut self.p.tracks[sel].patterns[pat];
                let near = list
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| !some || self.nav.note_ids.contains(j))
                    .map(|(_, n)| (n.at - at).abs())
                    .fold(f32::MAX, f32::min);
                if near * dx < 14. {
                    for (j, n) in list.iter_mut().enumerate() {
                        if (!some || self.nav.note_ids.contains(&j))
                            && ((n.at - at).abs() - near).abs() < 0.001
                        {
                            n.vel = v;
                        }
                    }
                    self.vel = v;
                    self.changed = true;
                }
            }
            Some(kind @ (Grab::Move | Grab::Resize)) if down => {
                let delta = mouse - origin;
                let from = &self.nav.roll.from;
                let lead = from
                    .iter()
                    .find(|(j, _)| Some(*j) == self.note)
                    .or(from.first())
                    .map(|x| x.1);
                if let Some(lead) = lead.filter(|_| delta.length() > 2.) {
                    let mut moved = false;
                    let list = &mut self.p.tracks[sel].patterns[pat];
                    if kind == Grab::Resize {
                        let least = if alt { 0.05 } else { self.grid.min(lead.len) };
                        let grow = near(lead.len + delta.x / dx).max(least) - lead.len;
                        for (j, n) in from {
                            if let Some(v) = list.get_mut(*j) {
                                let len = (n.len + grow).max(0.05).min(size.max(LONGEST) - n.at).max(0.05);
                                moved |= v.len != len;
                                v.len = len;
                            }
                        }
                        self.nav.roll.length = lead.len + grow;
                    } else {
                        let lo = from.iter().map(|x| x.1.at).fold(f32::MAX, f32::min);
                        let hi = from.iter().map(|x| x.1.at + x.1.len).fold(0., f32::max);
                        let low = from.iter().map(|x| x.1.key).min().unwrap_or(0) as i32;
                        let high = from.iter().map(|x| x.1.key).max().unwrap_or(127) as i32;
                        let time = (near(lead.at + delta.x / dx) - lead.at)
                            .min(size.max(LONGEST) - hi)
                            .max(-lo);
                        let up = (key_of(mouse.y) - key_of(origin.y)).clamp(-low, 127 - high);
                        for (j, n) in from {
                            if let Some(v) = list.get_mut(*j) {
                                let key = (n.key as i32 + up) as u8;
                                moved |= v.at != n.at + time || v.key != key;
                                v.at = n.at + time;
                                v.key = key;
                            }
                        }
                        hear = Some((lead.key as i32 + up) as u8);
                    }
                    self.changed |= moved;
                }
            }
            Some(_) => {
                self.nav.roll.grab = None;
                self.nav.roll.from.clear();
                self.grow_pattern();
            }
            None => {}
        }
        self.hear(hear);

        // Notes and their velocities.
        let notes = &self.p.tracks[sel].patterns[pat];
        if let Some(start) = self.nav.note_box {
            let area = Rect::from_two_pos(start, mouse).intersect(grid);
            if start.distance(mouse) > 3. {
                self.nav.note_ids = notes
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| area.intersects(rect(n)))
                    .map(|(j, _)| j)
                    .collect();
                self.note = self.nav.note_ids.first().copied();
            } else if !down {
                // A click without a drag adds one note to the selection or takes it out.
                self.nav.note_ids.extend(self.note.take());
                match notes.iter().rposition(|n| rect(n).contains(mouse)) {
                    Some(j) if self.nav.note_ids.remove(&j) => {}
                    Some(j) => {
                        self.nav.note_ids.insert(j);
                    }
                    None => self.nav.note_ids.clear(),
                }
            }
            if !down {
                self.nav.note_box = None;
            }
        }
        if !self.prefs.lonely {
            // What the other channels play in this pattern, to write along with it.
            let mut mesh = Mesh::default();
            for (i, t) in self.p.tracks.iter().enumerate() {
                if i == sel || t.mute || t.is_audio() {
                    continue;
                }
                let c = crate::backdrop::hue(t.color).gamma_multiply(0.2);
                for q in t.patterns.get(pat).into_iter().flatten().map(&rect) {
                    if q.intersects(grid) {
                        mesh.add_colored_rect(q.shrink2(vec2(0., 1.)), c);
                    }
                }
            }
            p.add(Shape::mesh(mesh));
        }
        for (j, n) in notes.iter().enumerate() {
            let q = rect(n);
            let on = selected(self, j);
            if q.intersects(grid) {
                let back = ui.visuals().extreme_bg_color;
                p.rect_filled(q, 3, back.lerp_to_gamma(col, 0.5 + n.vel * 0.5));
                p.rect_stroke(
                    q,
                    3,
                    if on {
                        (2., fg)
                    } else {
                        (1., Color32::from_black_alpha(110))
                    },
                    StrokeKind::Inside,
                );
                if q.width() > 30. && cell > 12. {
                    label(
                        &p.with_clip_rect(q.intersect(grid)),
                        pos2(q.left().max(grid.left()) + 5., q.center().y),
                        key_name(n.key as i32),
                        rgb(20, 23, 28),
                        11.,
                    );
                }
            }
            let x = x_of(n.at) + 2.;
            let y = lane.bottom() - 4. - (lane.height() - 12.) * n.vel;
            let ink = if on { fg } else { col };
            bars.vline(x, y..=lane.bottom(), (2.5, ink.gamma_multiply(0.75)));
            bars.circle_filled(pos2(x, y), 3.6, ink);
        }
        let drawn = self.nav.note_box.map(|start| Rect::from_two_pos(start, mouse).intersect(grid));
        if let Some((area, k)) = crate::dialogs::lasso(ui.ctx(), Id::new("roll"), drawn) {
            p.rect_filled(area, 1, col.gamma_multiply(0.16 * k));
            p.rect_stroke(area, 1, (1., col.gamma_multiply(k)), StrokeKind::Inside);
        }
        if notes.is_empty() {
            p.text(
                grid.center(),
                Align2::CENTER_CENTER,
                "Click to add a note  ·  Drag to move  ·  Right-click to delete",
                FontId::proportional(14.),
                muted,
            );
        }
        let corner = Rect::from_min_max(pos2(r.left(), lane.top()), pos2(rail.right(), r.bottom()));
        ui.painter().text(
            corner.center(),
            Align2::CENTER_CENTER,
            "Velocity",
            FontId::proportional(11.),
            muted,
        );
        if let Some(at) = self.cursor_step(sel) {
            let x = x_of(at);
            playhead(&p, x, grid, col);
            marks.add(Shape::convex_polygon(
                vec![
                    pos2(x - 6., ruler.bottom() - 10.),
                    pos2(x + 6., ruler.bottom() - 10.),
                    pos2(x, ruler.bottom()),
                ],
                col,
                Stroke::NONE,
            ));
            if self.playing() {
                ui.ctx().request_repaint();
            }
        }
        // Slim scroll bars show where the view is.
        if limit.y > 0. {
            let h = grid.height() * grid.height() / (128. * cell);
            let y = grid.top() + (grid.height() - h) * scroll.y / limit.y;
            p.rect_filled(
                Rect::from_min_max(
                    pos2(grid.right() - if hot[1] { 9. } else { 6. }, y),
                    pos2(grid.right() - 1., y + h),
                ),
                3,
                muted.gamma_multiply(if hot[1] { 0.9 } else { 0.5 }),
            );
        }
        if limit.x > 0. {
            let w = grid.width() * grid.width() / (total * dx);
            let x = grid.left() + (grid.width() - w) * scroll.x / limit.x;
            p.rect_filled(
                Rect::from_min_max(
                    pos2(x, grid.bottom() - if hot[0] { 9. } else { 6. }),
                    pos2(x + w, grid.bottom() - 1.),
                ),
                3,
                muted.gamma_multiply(if hot[0] { 0.9 } else { 0.5 }),
            );
        }
        self.co_notes(ui, grid, pos2(x_of(0.), y_of(0) + cell), dx, cell);
        if inspect {
            self.inspect = true;
        }
    }
    // Move the playhead to a place in this pattern. In a song that place belongs to a clip;
    // without one the pattern plays on its own.
    fn roll_seek(&mut self, at: f32) {
        if self.taping() {
            return;
        }
        let holds = |c: &&Clip| {
            c.pat == self.pat && c.source.is_none() && at >= c.offset && at < c.offset + c.len
        };
        let clips = &self.p.tracks[self.sel].clips;
        let here = clips
            .iter()
            .filter(holds)
            .find(|c| self.head >= c.at && self.head < c.at + c.len)
            .or(clips.iter().find(holds))
            .map(|c| c.at + at - c.offset);
        let to = match here {
            Some(x) if !self.pattern_mode => x,
            _ => {
                if !self.pattern_mode {
                    self.pattern_mode = true;
                    self.sync = true;
                }
                at.min(self.p.tracks[self.sel].size - 0.01).max(0.)
            }
        };
        self.scrub(to);
        self.head = to;
    }
    fn originals(&self) -> Vec<(usize, Note)> {
        let notes = &self.p.tracks[self.sel].patterns[self.pat];
        self.nav
            .note_ids
            .iter()
            .chain(self.note.as_ref())
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .filter_map(|j| Some((j, *notes.get(j)?)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Hand {
        ctx: Context,
        s: Studio,
        time: f64,
    }
    impl Hand {
        fn new() -> Self {
            let mut s = Studio::new(None);
            s.a = None;
            s.p.tracks = vec![Track::new(Sound::Keys, 0)];
            s.select(0);
            s.tab = 1;
            let mut h = Self {
                ctx: Context::default(),
                s,
                time: 0.,
            };
            h.frame(vec![], Modifiers::NONE);
            h.frame(vec![], Modifiers::NONE);
            h
        }
        fn frame(&mut self, events: Vec<Event>, modifiers: Modifiers) {
            self.time += 0.5;
            let s = &mut self.s;
            let _ = self.ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 500.))),
                    modifiers,
                    events,
                    time: Some(self.time),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| s.piano(ui));
                },
            );
        }
        // Middle of a step on a key.
        fn at(&self, step: f32, key: i32) -> Pos2 {
            let (grid, dx) = self.s.nav.roll.grid.unwrap();
            let c = self.s.cell;
            let v = self.s.nav.roll.scroll;
            pos2(
                grid.left() - v.x + step * dx,
                grid.top() - v.y + (127 - key) as f32 * c + c * 0.5,
            )
        }
        fn drag(&mut self, a: Pos2, b: Pos2, button: PointerButton, modifiers: Modifiers) {
            let press = |pos, pressed| Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers,
            };
            self.frame(vec![Event::PointerMoved(a)], modifiers);
            self.frame(vec![press(a, true)], modifiers);
            self.frame(vec![Event::PointerMoved(b)], modifiers);
            self.frame(vec![press(b, false)], modifiers);
            self.frame(vec![], modifiers);
        }
        fn notes(&self) -> Vec<(f32, u8, f32)> {
            self.s.p.tracks[0].patterns[0]
                .iter()
                .map(|n| (n.at, n.key, n.len))
                .collect()
        }
    }
    #[test]
    fn draw_move_resize_and_erase() {
        use PointerButton::*;
        let none = Modifiers::NONE;
        let mut h = Hand::new();
        h.s.p.tracks[0].patterns[0].clear();
        let a = h.at(2.5, 64);
        h.drag(a, a, Primary, none);
        assert_eq!(h.notes(), [(2., 64, 1.)]);
        // Drag by its left part: two steps later and three keys up.
        let (a, b) = (h.at(2.3, 64), h.at(4.3, 67));
        h.drag(a, b, Primary, none);
        assert_eq!(h.notes(), [(4., 67, 1.)]);
        let (a, b) = (h.at(4.95, 67), h.at(6.95, 67));
        h.drag(a, b, Primary, none);
        assert_eq!(h.notes(), [(4., 67, 3.)]);
        // Shift leaves a copy behind.
        let (a, b) = (h.at(5., 67), h.at(9., 67));
        h.drag(a, b, Primary, Modifiers::SHIFT);
        assert_eq!(h.notes(), [(4., 67, 3.), (8., 67, 3.)]);
        // Both notes move together once they are selected.
        let (a, b) = (h.at(3., 70), h.at(12., 65));
        h.drag(a, b, Primary, Modifiers::CTRL);
        assert_eq!(h.s.nav.note_ids.len(), 2);
        let (a, b) = (h.at(5., 67), h.at(4., 66));
        h.drag(a, b, Primary, none);
        assert_eq!(h.notes(), [(3., 66, 3.), (7., 66, 3.)]);
        let a = h.at(4., 66);
        h.drag(a, a, Secondary, none);
        assert_eq!(h.notes(), [(7., 66, 3.)]);
    }
    #[test]
    fn holding_the_wheel_moves_the_view_and_the_ruler_seeks() {
        use PointerButton::{Middle, Primary};
        let mut h = Hand::new();
        h.s.p.tracks[0].patterns[0] = vec![Note::new(2., 60)];
        h.s.p.tracks[0].clips = vec![Clip::new(32., 8., 0)];
        h.frame(vec![], Modifiers::NONE);
        let before = h.s.nav.roll.scroll;
        let a = h.at(6., 64);
        h.drag(a, a - vec2(120., 40.), Middle, Modifiers::NONE);
        assert_eq!(h.s.nav.roll.scroll - before, vec2(120., 40.));
        assert_eq!(h.notes().len(), 1, "no note appears");
        // Ctrl + click picks notes one by one.
        let a = h.at(2.3, 60);
        h.drag(a, a, Primary, Modifiers::CTRL);
        assert_eq!(h.s.nav.note_ids.len(), 1);
        h.drag(a, a, Primary, Modifiers::CTRL);
        assert!(h.s.nav.note_ids.is_empty());
        let (grid, _) = h.s.nav.roll.grid.unwrap();
        let mark = |h: &Hand, step: f32| pos2(h.at(step, 60).x, grid.top() - 9.);
        let a = mark(&h, 5.);
        h.drag(a, a, Primary, Modifiers::NONE);
        assert!((h.s.head - 37.).abs() < 0.01 && !h.s.pattern_mode);
        assert!((h.s.cursor_step(0).unwrap() - 5.).abs() < 0.01);
        // The clip ends at step 8, so later places play the pattern alone.
        let a = mark(&h, 12.);
        h.drag(a, a, Primary, Modifiers::NONE);
        assert!((h.s.head - 12.).abs() < 0.01 && h.s.pattern_mode);
    }
    #[test]
    fn notes_past_the_end_extend_the_pattern() {
        let mut h = Hand::new();
        let t = &mut h.s.p.tracks[0];
        t.patterns[0] = vec![Note::new(18., 60)];
        t.clips = vec![Clip::new(0., 16., 0), Clip::new(32., 8., 0)];
        h.s.grow_pattern();
        let t = &h.s.p.tracks[0];
        assert_eq!((t.size, t.clips[0].len, t.clips[1].len), (32., 32., 8.));
    }
    #[test]
    fn velocity_lane_sets_the_nearest_note() {
        let mut h = Hand::new();
        h.s.p.tracks[0].patterns[0] = vec![Note::new(1., 60), Note::new(6., 60)];
        let (grid, _) = h.s.nav.roll.grid.unwrap();
        let x = h.at(6., 60).x;
        let y = grid.bottom() + 7. + LANE * 0.5;
        let a = pos2(x, y);
        h.drag(a, a, PointerButton::Primary, Modifiers::NONE);
        let v = &h.s.p.tracks[0].patterns[0];
        assert_eq!(v[0].vel, 0.85);
        assert!((v[1].vel - 0.5).abs() < 0.12, "{}", v[1].vel);
    }
}
#[test]
fn a_long_pattern_keeps_its_length() {
    let mut s = Studio::new(None);
    let mut t = Track::new(crate::project::Sound::Keys, 0);
    t.size = 800.;
    t.patterns[0] = vec![Note::new(799.5, 60)];
    t.clips = vec![crate::project::Clip::new(0., 800., 0)];
    s.p.tracks = vec![t];
    s.select(0);
    s.grow_pattern();
    let ctx = Context::default();
    for _ in 0..3 {
        let _ = ctx.run(Default::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| s.piano(ui));
        });
    }
    assert_eq!((s.p.tracks[0].size, s.p.tracks[0].clips[0].len), (800., 800.));
}
