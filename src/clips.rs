// The window of an audio clip. Double-clicking audio in the Playlist opens it.
use super::*;
use crate::dialogs::Sheet;
use crate::ui::{dial, rgb, txt, StudioButton};
use egui::*;
use egui_phosphor::regular as icon;

const WIDE: f32 = 620.;

impl Studio {
    pub fn open_clip(&mut self) {
        self.clip_window = true;
    }
    // It always shows the selected clip, so another one can be picked while it is open.
    pub fn clip_window(&mut self, ctx: &Context) {
        if !self.clip_window && !Sheet::closing(ctx, "clip-window") {
            return;
        }
        let i = self.sel;
        let found = self.clip.and_then(|j| {
            let t = self.p.tracks.get(i)?;
            let c = t.clips.get(j)?;
            (c.source.as_deref().unwrap_or(t).sound == Sound::Sample).then_some(j)
        });
        let Some(j) = found else {
            // Nothing to show: let it go without closing animation.
            self.clip_window = false;
            return;
        };
        let mut open = self.clip_window;
        let locked = self.recording();
        let t = &mut self.p.tracks[i];
        let color = crate::backdrop::hue(t.color);
        let title = {
            let c = &t.clips[j];
            c.source.as_deref().unwrap_or(t).name.clone()
        };
        let head = self.head;
        let bpm = self.p.bpm;
        let mut change = false;
        let (mut listen, mut tune, mut swap, mut effects) = (false, false, false, false);
        Sheet::new("clip-window", icon::WAVEFORM, title)
            .note(&t.name)
            .width(WIDE)
            .show(ctx, color, &mut open, |ui| {
                ui.add_enabled_ui(!locked, |ui| {
                    change |= wave(ui, t, j, head, bpm, color);
                    ui.add_space(8.);
                    ui.horizontal(|ui| {
                        listen = ui.key_button(format!("{}  Listen", icon::PLAY)).clicked();
                        tune = ui
                            .key_button(format!("{}  Pitch editor", icon::MICROPHONE_STAGE))
                            .on_hover_text("See and tune the notes of a voice")
                            .clicked();
                        // A clip with a sound of its own is not touched by the one of the track.
                        if t.clips[j].source.is_none() {
                            swap = ui.key_button(format!("{}  Replace…", icon::FOLDER)).clicked();
                        }
                        effects = ui
                            .key_button(format!("{}  Track effects", icon::FADERS))
                            .clicked();
                        let mut back = source(t, j).rev;
                        if ui.checkbox(&mut back, "Reverse").changed() {
                            edit(t, j, |s| s.rev = back);
                            change = true;
                        }
                        let c = &mut t.clips[j];
                        change |= ui.checkbox(&mut c.muted, "Mute").changed();
                    });
                    ui.add_space(10.);
                    ui.horizontal_top(|ui| {
                        group(ui, "THIS CLIP", |ui| {
                            let c = &mut t.clips[j];
                            change |= dial(ui, "Volume", &mut c.gain, 0., 4., 1., color);
                            let len = c.len;
                            change |= dial(ui, "Fade in", &mut c.fade, 0., len, 0., color);
                            change |= dial(ui, "Fade out", &mut c.out, 0., len, 0., color);
                            change |= dial(ui, "Curve", &mut c.curve, 0.2, 4., 1., color);
                        });
                        ui.add_space(8.);
                        group(ui, "WHOLE TRACK", |ui| {
                            change |= dial(ui, "Volume", &mut t.level, 0., 2., 0.75, color);
                            change |= dial(ui, "Pan", &mut t.pan, -1., 1., 0., color);
                            change |= dial(ui, "Pitch", &mut t.pitch, -24., 24., 0., color);
                        });
                    });
                });
            });
        self.clip_window = open;
        self.changed |= change;
        if listen {
            let t = &self.p.tracks[i];
            let mut clip = t.clips[j].clone();
            let mut only = source(t, j).clone();
            only.patterns = vec![t.patterns.get(clip.pat).cloned().unwrap_or_default()];
            only.level = t.level;
            only.pan = t.pan;
            only.pitch = t.pitch;
            (only.mute, only.solo) = (false, false);
            only.inserts.clear();
            only.routing = Default::default();
            only.native = Default::default();
            (clip.at, clip.pat, clip.source, clip.muted) = (0., 0, None, false);
            only.clips = vec![clip];
            self.audition(only);
        }
        if tune {
            let t = &self.p.tracks[i];
            self.pitch_editor = Some(crate::pitch::Pitch::new(i, &t.clips[j], source(t, j), bpm));
        }
        if effects {
            self.tab = 2;
            self.expanded = false;
            self.fx.master = false;
        }
        if swap {
            if let Some(path) = rfd::FileDialog::new().pick_file() {
                self.replace_sample(i, path);
            }
        }
    }
}
fn source(t: &Track, j: usize) -> &Track {
    t.clips[j].source.as_deref().unwrap_or(t)
}
// Changes the sound that this clip plays, which may be its own or the one of the track.
fn edit(t: &mut Track, j: usize, f: impl FnOnce(&mut Track)) {
    match &mut t.clips[j].source {
        Some(own) => f(std::sync::Arc::make_mut(own)),
        None => f(t),
    }
}
fn group(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    egui::Frame::NONE
        .fill(ui.visuals().extreme_bg_color)
        .corner_radius(7)
        .inner_margin(10.)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                txt(ui, title);
                ui.add_space(6.);
                ui.horizontal(add);
            });
        });
}
// The whole recording. The bright part is what the clip plays. Its edges can be dragged.
fn wave(ui: &mut Ui, t: &mut Track, j: usize, head: f32, bpm: f32, color: Color32) -> bool {
    let (r, b) = ui.allocate_exact_size(vec2(WIDE, 170.), Sense::click_and_drag());
    let p = ui.painter_at(r);
    p.rect_filled(r, 7, crate::looks::deep(ui));
    let src = source(t, j);
    let count = src.audio.len();
    if count == 0 || src.hz == 0 {
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            "This clip has no audio",
            FontId::proportional(13.),
            rgb(150, 156, 168),
        );
        return false;
    }
    let c = &t.clips[j];
    let (start, end, rev) = (src.start, src.end, src.rev);
    // Steps of the song for the whole recording.
    let whole = count as f32 / src.hz as f32 * bpm / 15.;
    let from = start + c.offset / whole;
    let to = (from + c.len / whole).min(end);
    let area = r.shrink2(vec2(8., 14.));
    let x = |u: f32| area.left() + u * area.width();
    let lit = Rect::from_x_y_ranges(x(from.min(1.))..=x(to.clamp(0., 1.)), r.y_range());
    p.rect_filled(lit, 0, color.gamma_multiply(0.08));
    let columns = (area.width() / 2.) as usize;
    let mid = area.center().y;
    for k in 0..columns {
        let u = k as f32 / columns as f32;
        let a = ((u * count as f32) as usize).min(count - 1);
        let z = (((k + 1) as f32 / columns as f32 * count as f32) as usize).clamp(a + 1, count);
        let (a, z) = if rev { (count - z, count - a) } else { (a, z) };
        let [lo, hi] = src.range(a, z);
        let inside = u >= from && u < to;
        let shape = if inside {
            c.envelope(c.at + (u - from) * whole)
        } else {
            1.
        };
        let h = (hi.abs().max(lo.abs()) * shape).min(1.) * area.height() * 0.5;
        p.vline(
            x(u),
            mid - h.max(0.5)..=mid + h.max(0.5),
            (1.5, color.gamma_multiply(if inside { 1. } else { 0.25 })),
        );
    }
    // The volume over the clip, with its fades.
    if to > from {
        let top = c.gain.max(1.);
        let line = (0..=80)
            .map(|k| {
                let u = k as f32 / 80.;
                let v = c.envelope(c.at + u * (to - from) * whole * 0.9999) / top;
                pos2(x(from + u * (to - from)), area.bottom() - v * area.height())
            })
            .collect();
        p.add(Shape::line(line, (1.6, Color32::from_white_alpha(150))));
    }
    if (c.at..c.at + c.len).contains(&head) {
        let u = from + (head - c.at) / whole;
        p.vline(x(u), r.y_range(), (1.5, rgb(240, 244, 250)));
        ui.ctx().request_repaint_after(Duration::from_millis(32));
    }
    for (u, right) in [(start, false), (end, true)] {
        let at = x(u);
        p.vline(at, r.y_range(), (2., color));
        let s = if right { -1. } else { 1. };
        p.add(Shape::convex_polygon(
            vec![
                pos2(at, r.top()),
                pos2(at + 11. * s, r.top()),
                pos2(at, r.top() + 11.),
            ],
            color,
            Stroke::NONE,
        ));
    }
    let seconds = |u: f32| u * count as f32 / src.hz as f32;
    p.text(
        r.right_bottom() - vec2(16., 5.),
        Align2::RIGHT_BOTTOM,
        format!("{:.2} s  of  {:.2} s", seconds(end - start), seconds(1.)),
        FontId::proportional(11.),
        rgb(150, 156, 168),
    );
    // The edge that was grabbed stays in hand until the button is let go.
    let id = b.id.with("edge");
    let near = |pos: Pos2| (pos.x - x(start)).abs() < 10. || (pos.x - x(end)).abs() < 10.;
    if b.hover_pos().is_some_and(near) {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }
    if b.drag_started() {
        let at = ui.input(|i| i.pointer.press_origin());
        let edge = at.filter(|pos| near(*pos)).map(|pos| {
            (pos.x - x(end)).abs() < (pos.x - x(start)).abs()
        });
        ui.data_mut(|d| d.insert_temp(id, edge));
    }
    let mut change = false;
    if b.dragged() {
        let edge = ui.data(|d| d.get_temp::<Option<bool>>(id)).flatten();
        if let (Some(right), Some(pos)) = (edge, b.interact_pointer_pos()) {
            let u = ((pos.x - area.left()) / area.width()).clamp(0., 1.);
            edit(t, j, |s| {
                if right {
                    s.end = u.max(s.start + 0.005).min(1.);
                } else {
                    s.start = u.min(s.end - 0.005).max(0.);
                }
            });
            change = true;
        }
    }
    b.on_hover_text("Drag the marked edges to cut the start or the end");
    change
}
