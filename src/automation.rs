// Automation clips. They live in the Playlist, under the track that they control.
use super::*;
use crate::ui::{rgb, sub, StudioButton as _, PAL};
use egui::*;
use egui_phosphor::regular as icon;

// Track (or the master), effect slot, parameter.
pub type Key = (usize, usize, u32);
pub const LANE: usize = usize::MAX;
pub const VOLUME: usize = usize::MAX - 1;
pub const SYNTH: usize = usize::MAX - 2;
// Playlist rows above this value are automation rows instead of tracks.
pub const ROW: usize = 1 << 40;

pub struct Curve<'a> {
    pub name: String,
    pub points: &'a mut Vec<[f32; 2]>,
    pub max: f32,
    text: Unit,
}
enum Unit {
    Range(f32, f32),
    Gain,
    Native(crate::native::Kind, u32),
}
impl Unit {
    fn text(&self, u: f32) -> String {
        match self {
            Unit::Range(lo, hi) => {
                let v = lo + (hi - lo) * u;
                if (hi - lo).abs() > 100. {
                    format!("{v:.0}")
                } else if *lo == 0. && *hi == 1. {
                    format!("{:.0}%", v * 100.)
                } else {
                    format!("{v:.2}")
                }
            }
            Unit::Gain => format!("{:+.1} dB", 20. * u.max(0.0001).log10()),
            Unit::Native(kind, id) => {
                let p = &kind.params()[*id as usize];
                p.text(p.value(u))
            }
        }
    }
}
impl Track {
    pub fn slot_mut(&mut self, j: usize) -> Option<&mut host::Insert> {
        if j == SYNTH {
            self.instrument.as_mut()
        } else {
            self.inserts.get_mut(j)
        }
    }
}
impl Project {
    pub fn automation(&self, i: usize) -> Vec<Key> {
        let Some(t) = self.channel(i) else {
            return vec![];
        };
        let mut keys = Vec::new();
        if i != usize::MAX && !t.auto.is_empty() {
            keys.push((i, VOLUME, 0));
        }
        for (n, lane) in t.native.lanes.iter().enumerate() {
            if !lane.3.is_empty() {
                keys.push((i, LANE, n as u32));
            }
        }
        let slots = t.inserts.iter().enumerate();
        for (j, slot) in slots.chain(t.instrument.iter().map(|s| (SYNTH, s))) {
            for (id, _, points) in &slot.curves {
                if !points.is_empty() {
                    keys.push((i, j, *id));
                }
            }
        }
        keys
    }
    pub fn curve(&mut self, (i, j, id): Key) -> Option<Curve<'_>> {
        let t = self.channel_mut(i)?;
        let slot = match j {
            LANE => {
                let (name, lo, hi, points) = t.native.lanes.get_mut(id as usize)?;
                return Some(Curve {
                    name: name.clone(),
                    points,
                    max: 1.,
                    text: Unit::Range(*lo, *hi),
                });
            }
            VOLUME => {
                return Some(Curve {
                    name: "Volume envelope".into(),
                    points: &mut t.auto,
                    max: 1.5,
                    text: Unit::Gain,
                })
            }
            j => t.slot_mut(j)?,
        };
        let text = match slot.native() {
            Some(kind) if (id as usize) < kind.params().len() => Unit::Native(kind, id),
            _ => Unit::Range(0., 1.),
        };
        let lane = slot.curves.iter_mut().find(|l| l.0 == id)?;
        Some(Curve {
            name: format!("{}  /  {}", slot.name, lane.1),
            points: &mut lane.2,
            max: 1.,
            text,
        })
    }
}
fn snap(v: f32, g: f32) -> f32 {
    (v / g).round() * g
}
#[allow(clippy::too_many_arguments)]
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
        // The last point stays: removing the whole clip has its own command.
        if let Some(i) = nearest(pos).filter(|_| points.len() > 1) {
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
// A control asks for its clip here. The request runs at the end of the frame.
#[derive(Clone, Default)]
pub struct Request {
    pub track: usize,
    name: String,
    min: f32,
    max: f32,
    value: f32,
}
// Stands for the track that the inspector or the effect rack is showing.
pub const SHOWN: usize = usize::MAX - 1;
// The menu shared by every knob, fader and slider.
pub fn ask(r: &Response, track: usize, name: &str, min: f32, max: f32, v: f32) {
    r.context_menu(|ui| {
        if entry(ui) {
            let request = Request {
                track,
                name: name.to_owned(),
                min,
                max,
                value: ((v - min) / (max - min)).clamp(0., 1.),
            };
            ui.ctx()
                .data_mut(|d| d.insert_temp(Id::new("rustle-automation"), request));
        }
    });
}
pub fn entry(ui: &mut Ui) -> bool {
    let hit = ui
        .key_button(format!("{}   Create automation clip", icon::WAVE_SINE))
        .clicked();
    if hit {
        ui.close_menu();
    }
    hit
}
// The control last moved inside the open VST3 editor: its slot, name and value.
pub struct Touched {
    at: (usize, usize),
    id: u32,
    name: String,
    value: f32,
}
impl Studio {
    // VST3 editors are separate windows, so their knobs cannot get our menu. Moving a control
    // offers its automation clip in the main window instead.
    pub fn watch_editor(&mut self, ctx: &Context) {
        let Some(live) = self.fx.window.as_ref().map(|w| w.0.clone()) else {
            self.fx.touched = None;
            return;
        };
        let due = self
            .fx
            .watched
            .is_none_or(|t| t.elapsed().as_millis() >= 250);
        if due {
            self.fx.watched = Some(Instant::now());
            let moved = live.try_lock().ok().and_then(|mut plug| {
                let edit = plug
                    .take_parameter_edits()
                    .into_iter()
                    .rev()
                    .find(|e| e.value.is_some())?;
                Some((edit.id, edit.value? as f32))
            });
            if let Some((id, value)) = moved {
                let known = self.fx.touched.as_ref().filter(|t| t.id == id);
                let name = known.map(|t| t.name.clone()).or_else(|| {
                    let list = live.try_lock().ok()?.get_parameters().ok()?;
                    list.into_iter()
                        .find(|p| p.id == id && !p.is_read_only)
                        .map(|p| p.name)
                });
                let at = self
                    .p
                    .tracks
                    .iter()
                    .enumerate()
                    .chain([(usize::MAX, &self.p.bus)])
                    .find_map(|(i, t)| {
                        let slots = t.inserts.iter().enumerate();
                        slots
                            .chain(t.instrument.iter().map(|s| (SYNTH, s)))
                            .find(|(_, s)| {
                                s.live.as_ref().is_some_and(|l| std::sync::Arc::ptr_eq(l, &live))
                            })
                            .map(|(j, _)| (i, j))
                    });
                if let (Some(name), Some(at)) = (name, at) {
                    self.fx.touched = Some(Touched {
                        at,
                        id,
                        name,
                        value,
                    });
                }
            }
        }
        let Some(t) = &self.fx.touched else { return };
        if self.p.automation(t.at.0).contains(&(t.at.0, t.at.1, t.id)) {
            return;
        }
        let mut create = false;
        let mut dismiss = false;
        Area::new(Id::new("touched-control"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_BOTTOM, vec2(0., -46.))
            .show(ctx, |ui| {
                egui::Frame::window(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(icon::SLIDERS_HORIZONTAL).size(16.));
                        ui.weak("Last moved");
                        ui.strong(&t.name);
                        create = ui
                            .key_button(format!("{}   Create automation clip", icon::WAVE_SINE))
                            .clicked();
                        dismiss = ui.key_button(icon::X).clicked();
                    });
                });
            });
        if create {
            let t = self.fx.touched.take().unwrap();
            self.automate_param(t.at.0, t.at.1, t.id, &t.name, t.value);
        } else if dismiss {
            self.fx.touched = None;
        }
    }
    pub fn automation_requests(&mut self, ctx: &Context) {
        let Some(r) = ctx.data_mut(|d| d.remove_temp::<Request>(Id::new("rustle-automation")))
        else {
            return;
        };
        let track = match r.track {
            SHOWN if self.fx.master && self.fx.native => usize::MAX,
            SHOWN => self.sel,
            i => i,
        };
        self.automate_control(track, &r.name, r.min, r.max, r.value);
    }
    // New clips cover the marked range, or the whole song.
    fn automation_span(&self) -> (f32, f32) {
        self.zone.unwrap_or((0., self.p.bars as f32 * 16.))
    }
    pub fn automate_control(&mut self, i: usize, name: &str, min: f32, max: f32, u: f32) {
        let (l, r) = self.automation_span();
        let Some(t) = self.p.channel_mut(i) else {
            return;
        };
        let lanes = &mut t.native.lanes;
        let id = lanes.iter().position(|a| a.0 == name).unwrap_or_else(|| {
            lanes.push((name.into(), min, max, vec![]));
            lanes.len() - 1
        });
        if lanes[id].3.is_empty() {
            lanes[id].3 = vec![[l, u], [r, u]];
        }
        self.show_automation((i, LANE, id as u32));
    }
    pub fn automate_param(&mut self, i: usize, j: usize, id: u32, name: &str, u: f32) {
        let (l, r) = self.automation_span();
        let Some(slot) = self.p.channel_mut(i).and_then(|t| t.slot_mut(j)) else {
            return;
        };
        if !slot.curves.iter().any(|c| c.0 == id && !c.2.is_empty()) {
            slot.baseline.insert(id, u);
            slot.curves.retain(|c| c.0 != id);
            slot.curves
                .push((id, name.into(), vec![[l, u], [r, u]]));
        }
        self.show_automation((i, j, id));
    }
    fn show_automation(&mut self, key: Key) {
        self.changed = true;
        self.nav.folded.remove(&key.0);
        if key.0 != usize::MAX {
            let root = self.p.root(key.0);
            self.nav.folded.remove(&root);
        }
        self.nav.auto = Some(key);
        self.nav.reveal = Some(key);
        self.status = "Automation clip created in the Playlist".into();
    }
    pub fn delete_automation(&mut self, key @ (i, j, id): Key) {
        self.nav.auto = None;
        let Some(t) = self.p.channel_mut(i) else {
            return;
        };
        match j {
            LANE if (id as usize) < t.native.lanes.len() => {
                t.native.lanes.remove(id as usize);
            }
            LANE => return,
            VOLUME => t.auto.clear(),
            _ => {
                let Some(slot) = t.slot_mut(j) else { return };
                slot.curves.retain(|c| c.0 != id);
                // Put a plugin control back where it was before the automation.
                if let (Some(live), Some(&v)) = (&slot.live, slot.baseline.get(&id)) {
                    if let Ok(mut plug) = live.lock() {
                        let _ = plug.set_parameter(id, v as f64);
                    }
                }
            }
        }
        if self.nav.reveal == Some(key) {
            self.nav.reveal = None;
        }
        self.changed = true;
        self.status = "Automation clip deleted  ·  Ctrl Z to undo".into();
    }
    pub fn automation_row(&mut self, ui: &mut Ui, key: Key, r: Rect, body: Rect, left: f32, step: f32) {
        let total = self.p.bars as f32 * 16.;
        let origin = r.left() + left - self.nav.offset.x;
        let area = Rect::from_min_max(pos2(r.left(), body.top()), body.max).intersect(r);
        if !area.is_positive() {
            return;
        }
        let (head, grid) = (self.head, self.grid);
        let selected = self.nav.auto == Some(key);
        let Some(t) = self.p.channel(key.0) else {
            return;
        };
        let c = PAL[t.color];
        let owner = t.name.clone();
        let Some(curve) = self.p.curve(key) else {
            return;
        };
        let Some(&first) = curve.points.first() else {
            return;
        };
        let (start, single) = (first[0], curve.points.len() == 1);
        let end = if single {
            total
        } else {
            curve.points.last().unwrap()[0]
        };
        let fg = ui.visuals().text_color();
        let muted = sub(ui);
        let id = ui.id().with(("automation", key));
        let mut delete = false;

        // Name on the left, like a track, but quieter.
        let rail = Rect::from_min_size(r.min, vec2(left - 2., r.height() - 2.));
        let p = ui.painter_at(rail.intersect(area));
        p.rect_filled(rail, 0, ui.visuals().panel_fill);
        p.rect_filled(rail, 0, c.gamma_multiply(if selected { 0.16 } else { 0.05 }));
        p.vline(rail.left() + 38., rail.y_range(), (1.5, c.gamma_multiply(0.5)));
        p.text(
            pos2(rail.left() + 54., rail.center().y),
            Align2::CENTER_CENTER,
            icon::WAVE_SINE,
            FontId::proportional(17.),
            c,
        );
        let line = |text: String, size: f32, ink: Color32| {
            let mut job = text::LayoutJob::simple_singleline(text, FontId::proportional(size), ink);
            job.wrap = text::TextWrapping::truncate_at_width(left - 104.);
            p.layout_job(job)
        };
        let name = line(curve.name.clone(), 13., fg);
        p.galley(pos2(rail.left() + 70., rail.center().y - 17.), name, fg);
        let k = curve.points.partition_point(|a| a[0] <= head);
        let now = if crate::project::outside_clip(curve.points, head) {
            String::new()
        } else {
            let a = curve.points[k.saturating_sub(1)];
            let b = curve.points[k.min(curve.points.len() - 1)];
            let u = if a[0] >= b[0] {
                a[1]
            } else {
                a[1] + (b[1] - a[1]) * (head - a[0]) / (b[0] - a[0])
            };
            format!("   ·   {}", curve.text.text(u))
        };
        let detail = line(format!("{owner}{now}"), 11., muted);
        p.galley(pos2(rail.left() + 70., rail.center().y + 2.), detail, muted);
        let rail_hit = ui.interact(rail.intersect(area), id.with("rail"), Sense::click());
        let cross = Rect::from_center_size(rail.right_center() - vec2(17., 0.), vec2(22., 22.));
        let close = ui
            .interact(cross.intersect(area), id.with("close"), Sense::click())
            .on_hover_text("Delete automation clip");
        if rail_hit.hovered() || close.hovered() {
            p.text(
                cross.center(),
                Align2::CENTER_CENTER,
                icon::X,
                FontId::proportional(13.),
                if close.hovered() { PAL[7] } else { muted },
            );
        }
        delete |= close.clicked();

        let x = |t: f32| origin + step * t;
        let view = body.intersect(r);
        let p = ui.painter_at(view);
        let clip = Rect::from_min_max(
            pos2(x(start), r.top() + 2.),
            pos2(x(end).max(x(start) + 4.), r.bottom() - 3.),
        );
        let bar = Rect::from_min_size(clip.min, vec2(clip.width(), 16.));
        p.rect_filled(clip, 3, c.gamma_multiply(0.11));
        p.rect_filled(bar, 3, c.gamma_multiply(0.62));
        p.rect_stroke(
            clip,
            3,
            if selected {
                (2., fg)
            } else {
                (1., c.gamma_multiply(0.5))
            },
            StrokeKind::Inside,
        );
        // Keep the name readable while the start of the clip is scrolled away.
        p.with_clip_rect(view.intersect(bar)).text(
            pos2(bar.left().max(view.left()) + 6., bar.center().y),
            Align2::LEFT_CENTER,
            format!("{}  {}", icon::WAVE_SINE, curve.name),
            FontId::proportional(11.),
            rgb(17, 19, 24),
        );
        let graph = Rect::from_min_max(
            pos2(clip.left(), bar.bottom() + 6.),
            clip.max - vec2(0., 6.),
        );
        let max = curve.max;
        let pt = |a: [f32; 2]| pos2(x(a[0]), graph.bottom() - graph.height() * a[1] / max);
        let mut line: Vec<Pos2> = curve.points.iter().map(|&a| pt(a)).collect();
        if single {
            line.push(pos2(clip.right(), line[0].y));
        }
        let mut mesh = Mesh::default();
        for (i, v) in line.iter().enumerate() {
            let i = i as u32 * 2;
            mesh.colored_vertex(*v, c.gamma_multiply(0.24));
            mesh.colored_vertex(pos2(v.x, clip.bottom()), c.gamma_multiply(0.05));
            if i > 0 {
                mesh.add_triangle(i - 2, i - 1, i);
                mesh.add_triangle(i, i - 1, i + 1);
            }
        }
        p.add(Shape::mesh(mesh));
        p.add(Shape::line(line, (1.8, c)));
        let mouse = ui.input(|s| s.pointer.latest_pos());
        let mut hint = None;
        for &a in curve.points.iter() {
            let at = pt(a);
            let hot = mouse.is_some_and(|m| m.distance(at) < 10. && view.contains(m));
            if hot {
                hint = Some(curve.text.text(a[1]));
            }
            p.circle_filled(at, if hot { 6. } else { 4.5 }, c);
            p.circle_stroke(at, if hot { 6. } else { 4.5 }, (1.3, rgb(17, 19, 24)));
        }

        let handle = ui
            .interact(bar.intersect(view), id.with("move"), Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::Grab)
            .on_hover_text("Drag to move  ·  Right-click for options  ·  Del removes it");
        let dots = ui
            .interact(
                graph.expand(5.).intersect(view),
                id.with("points"),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::Crosshair);
        let mut changed = false;
        if handle.dragged_by(PointerButton::Primary) {
            let base = id.with("base");
            let from = ui.ctx().data_mut(|d| {
                if handle.drag_started() {
                    d.insert_temp(base, start)
                }
                d.get_temp::<f32>(base).unwrap_or(start)
            });
            let delta = ui.input(|s| {
                s.pointer
                    .interact_pos()
                    .zip(s.pointer.press_origin())
                    .map_or(0., |(b, a)| (b.x - a.x) / step)
            });
            let shift = (snap(from + delta, grid) - start)
                .max(-start)
                .min(total - curve.points.last().unwrap()[0]);
            if shift != 0. {
                for a in curve.points.iter_mut() {
                    a[0] += shift;
                }
                changed = true;
            }
        }
        changed |= point_editor(
            ui,
            &dots,
            graph,
            origin,
            step,
            (0., total),
            grid,
            max,
            curve.points,
        );
        let points = curve.points;
        for r in [&handle, &rail_hit] {
            r.context_menu(|ui| {
                ui.set_min_width(170.);
                let mut close = false;
                if ui.key_button("Fit to the whole song").clicked() {
                    let (a, z) = (points[0][0], points.last().unwrap()[0]);
                    for p in points.iter_mut() {
                        p[0] = if z > a { (p[0] - a) / (z - a) * total } else { 0. };
                    }
                    (changed, close) = (true, true);
                }
                if ui.key_button("Flip upside down").clicked() {
                    for p in points.iter_mut() {
                        p[1] = max - p[1];
                    }
                    (changed, close) = (true, true);
                }
                if ui.key_button("Make it a straight line").clicked() {
                    let (a, z) = (points[0], *points.last().unwrap());
                    *points = if z[0] > a[0] { vec![a, z] } else { vec![a] };
                    (changed, close) = (true, true);
                }
                ui.separator();
                if ui
                    .add(Button::new("Delete automation clip").shortcut_text("Del"))
                    .clicked()
                {
                    (delete, close) = (true, true);
                }
                if close {
                    ui.close_menu();
                }
            });
        }
        if let Some(text) = hint {
            dots.clone().on_hover_text_at_pointer(text);
        }
        if ui.input(|s| s.pointer.any_pressed())
            && [&handle, &rail_hit, &dots]
                .iter()
                .any(|r| r.contains_pointer())
        {
            self.nav.auto = Some(key);
            self.nav.selected.clear();
            self.clip = None;
            self.nav.piano = false;
            self.nav.track_focus = false;
        }
        self.changed |= changed;
        if delete {
            self.delete_automation(key);
        }
    }
}

#[test]
fn synth_automation_survives_saving() {
    let mut s = Studio::new(None);
    s.a = None;
    let mut t = Track::new(Sound::Keys, 0);
    t.instrument = Some(crate::native::Kind::Flux.insert());
    s.p.tracks.push(t);
    s.automate_param(0, SYNTH, 9, "Cutoff", 0.25);
    s.automate_control(0, "Pan", -1., 1., 0.5);
    // Asking again keeps the clip that is already there.
    s.p.tracks[0].native.lanes[0].3[1][1] = 0.9;
    s.automate_control(0, "Pan", -1., 1., 0.1);
    assert_eq!(s.p.automation(0), [(0, LANE, 0), (0, SYNTH, 9)]);
    let path = std::env::temp_dir().join(format!("rustle-synth-auto-{}.rustle", std::process::id()));
    s.p.save(&path).unwrap();
    let mut p = Project::load(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(p.automation(0), [(0, LANE, 0), (0, SYNTH, 9)]);
    assert_eq!(*p.curve((0, LANE, 0)).unwrap().points, [[0., 0.5], [128., 0.9]]);
    assert_eq!(p.curve((0, SYNTH, 9)).unwrap().points[1], [128., 0.25]);
    s.delete_automation((0, SYNTH, 9));
    s.delete_automation((0, LANE, 0));
    assert!(s.p.automation(0).is_empty());
}
#[test]
fn synth_automation_changes_the_sound() {
    let mut p = Project::blank();
    let mut t = Track::new(Sound::Keys, 0);
    t.instrument = Some(crate::native::Kind::Flux.insert());
    let mut n = Note::new(0., 60);
    n.len = 8.;
    t.patterns[0].push(n);
    p.tracks.push(t);
    let energy = |p: &Project| {
        let mut e = Engine::new(p, 48000);
        (0..24000)
            .map(|i| e.frame(i, false)[0].powi(2))
            .sum::<f32>()
    };
    let open = energy(&p);
    let slot = p.tracks[0].instrument.as_mut().unwrap();
    // Parameter 24 is the output volume.
    slot.curves
        .push((24, "Volume".into(), vec![[0., 0.], [16., 0.]]));
    assert!(open > 0.01 && energy(&p) < open * 0.1);
}
