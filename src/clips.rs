// The Inspector: a window with everything about the selected clip and its track.
// Double-clicking audio in the Playlist, or the name of a track, opens it.
use super::*;
use crate::dialogs::Sheet;
use crate::ui::{dial, rgb, sub, txt, StudioButton, PAL};
use egui::*;
use egui_phosphor::regular as icon;

const WIDE: f32 = 660.;
const ID: &str = "inspector";

#[derive(Default)]
struct Asked {
    change: bool,
    listen: bool,
    tune: bool,
    swap: bool,
    effects: bool,
    synth: bool,
    roll: bool,
    // Track that plays the clip from now on. One past the last makes a new one.
    out: Option<usize>,
}

impl Studio {
    // It always shows the selected clip, so another one can be picked while it is open.
    pub fn inspector(&mut self, ctx: &Context) {
        if !self.inspect && !Sheet::closing(ctx, ID) {
            return;
        }
        let i = self.sel;
        if i >= self.p.tracks.len() {
            self.inspect = false;
            return;
        }
        let mut open = self.inspect;
        let locked = self.recording();
        let (head, bpm) = (self.head, self.p.bpm);
        let peak = self.peaks.get(i).copied().unwrap_or(0.);
        let names: Vec<String> =
            self.p.tracks.iter().enumerate().map(|(k, t)| format!("{}  {}", k + 1, crate::lang::own(&t.name))).collect();
        let off: Vec<bool> = self.p.tracks.iter().map(Track::offstage).collect();
        // Subtracks have no channel, they play through their main track.
        let strips: Vec<usize> = (0..names.len()).filter(|&k| k != i && self.p.has_strip(k)).collect();
        let inside = self.p.tracks[i].routing.parent.is_some();
        let channel = self.p.channel_of(i).unwrap_or(i);
        let mut through = channel;
        let t = &mut self.p.tracks[i];
        let clip = self.clip.filter(|j| *j < t.clips.len());
        let heard = clip.filter(|j| source(t, *j).sound == Sound::Sample);
        let color = crate::backdrop::hue(t.color);
        let (glyph, title, note) = match heard {
            Some(j) => (icon::WAVEFORM, crate::lang::own(&source(t, j).name), crate::lang::own(&t.name)),
            None => (icon::SLIDERS, crate::lang::own(&t.name), format!("Track {:02}", i + 1)),
        };
        let mut ask = Asked::default();
        let (pat, note_at) = (self.pat, self.note);
        Sheet::new(ID, glyph, title)
            .note(if note == crate::lang::own(&t.name) && heard.is_none() { String::new() } else { note })
            .width(if clip.is_some() { WIDE } else { 440. })
            .show(ctx, color, &mut open, |ui| {
                ui.add_enabled_ui(!locked, |ui| {
                    if let Some(j) = heard {
                        ask.change |= wave(ui, t, j, head, bpm, color);
                        ui.add_space(8.);
                        clip_tools(ui, t, j, &mut ask);
                        ui.add_space(8.);
                        ui.horizontal(|ui| {
                            txt(ui, "Track of this clip");
                            let mut to = i;
                            ComboBox::from_id_salt("clip-out")
                                .width(230.)
                                .selected_text(&names[i])
                                .show_ui(ui, |ui| {
                                    for (k, name) in names.iter().enumerate().filter(|n| !off[n.0]) {
                                        ui.choice(&mut to, k, name.as_str());
                                    }
                                    ui.choice(&mut to, names.len(), "New track");
                                })
                                .response
                                .on_hover_text("Moves only this clip to another track");
                            ask.out = (to != i).then_some(to);
                        });
                        ui.add_space(10.);
                    }
                    ask.change |= name_row(ui, t, clip.is_some(), peak, color);
                    ui.add_space(8.);
                    ui.horizontal(|ui| {
                        txt(ui, "Mixer channel");
                        ComboBox::from_id_salt("track-out")
                            .width(230.)
                            .selected_text(if channel == i { "Its own channel" } else { names[channel].as_str() })
                            .show_ui(ui, |ui| {
                                if !inside {
                                    ui.choice(&mut through, i, "Its own channel");
                                }
                                for &k in &strips {
                                    ui.choice(&mut through, k, names[k].as_str());
                                }
                                ui.choice(&mut through, names.len(), "New channel");
                            })
                            .response
                            .on_hover_text("The whole track goes through the effects and the volume of this channel");
                    });
                    ui.add_space(10.);
                    ui.horizontal_top(|ui| {
                        if let Some(j) = clip {
                            group(ui, "THIS CLIP", |ui| {
                                let c = &mut t.clips[j];
                                ask.change |= dial(ui, "Volume", &mut c.gain, 0., 4., 1., color);
                                let len = c.len;
                                ask.change |= dial(ui, "Fade in", &mut c.fade, 0., len, 0., color);
                                ask.change |= dial(ui, "Fade out", &mut c.out, 0., len, 0., color);
                                ask.change |= dial(ui, "Curve", &mut c.curve, 0.2, 4., 1., color);
                            });
                            ui.add_space(8.);
                        }
                        group(ui, "WHOLE TRACK", |ui| {
                            ask.change |= dial(ui, "Volume", &mut t.level, 0., 2., 0.75, color);
                            ask.change |= dial(ui, "Pan", &mut t.pan, -1., 1., 0., color);
                            ask.change |= dial(ui, "Pitch", &mut t.pitch, -24., 24., 0., color);
                            ask.change |= dial(ui, "Swing", &mut t.swing, 0., 0.45, 0., color);
                        });
                    });
                    if heard.is_none() {
                        ui.add_space(8.);
                        let size = t.size;
                        let picked = t.patterns.get_mut(pat).zip(note_at);
                        if let Some(n) = picked.and_then(|(notes, k)| notes.get_mut(k)) {
                            group(ui, "SELECTED NOTE", |ui| {
                                ask.change |= dial(ui, "Velocity", &mut n.vel, 0., 1., 0.8, color);
                                ask.change |= dial(ui, "Pan", &mut n.pan, -1., 1., 0., color);
                                ask.change |= dial(ui, "Length", &mut n.len, 0.125, size, 1., color);
                                ask.change |= dial(ui, "Chance", &mut n.chance, 0., 1., 1., color);
                                ui.vertical(|ui| {
                                    ui.add_space(14.);
                                    txt(ui, "Repeat");
                                    ask.change |= ui
                                        .add(DragValue::new(&mut n.repeat).range(1..=8).suffix(" x"))
                                        .changed();
                                });
                            });
                            ui.add_space(8.);
                        }
                        sound(ui, t, &mut ask, color);
                    }
                });
            });
        self.inspect = open;
        self.changed |= ask.change;
        if through != channel {
            self.choose_channel(i, through);
            return;
        }
        if let Some((to, j)) = ask.out.zip(heard) {
            self.send_clip(i, j, to);
            return;
        }
        if ask.listen {
            self.listen_clip();
        }
        if let (true, Some(j)) = (ask.tune, heard) {
            let t = &self.p.tracks[i];
            self.pitch_editor = Some(crate::pitch::Pitch::new(i, &t.clips[j], source(t, j), bpm));
        }
        if ask.effects || ask.roll {
            self.tab = if ask.roll { 1 } else { 2 };
            self.expanded = false;
            self.fx.master = false;
        }
        if ask.synth {
            self.open_panel(i, crate::panels::SYNTH);
        }
        if ask.swap {
            if let Some(path) = crate::ask::FileDialog::new().pick_file() {
                self.replace_sample(i, path);
            }
        }
    }
    // `to` is the track itself for its own channel, and behind the last one for a new channel.
    pub fn choose_channel(&mut self, i: usize, to: usize) {
        if i >= self.p.tracks.len() {
            return;
        }
        if to >= self.p.tracks.len() {
            let mut t = Track::new(Sound::Keys, self.p.tracks.len() % crate::ui::PAL.len());
            let n = self.p.tracks.iter().filter(|t| t.bus == Some(true)).count() + 1;
            (t.name, t.level, t.bus) = (format!("Bus {n}"), 1., Some(true));
            t.clips.clear();
            self.p.tracks.push(t);
        }
        if self.p.play_through(i, (to != i).then_some(to.min(self.p.tracks.len() - 1))) {
            self.changed = true;
        } else {
            self.notice = Some("Connection blocked to prevent feedback.".into());
        }
    }
    // The clip keeps its time and plays through another track.
    pub fn send_clip(&mut self, i: usize, j: usize, to: usize) {
        if to >= self.p.tracks.len() {
            let mut t = Track::new(Sound::Keys, self.p.tracks.len() % crate::ui::PAL.len());
            t.name = source(&self.p.tracks[i], j).name.clone();
            t.clips.clear();
            t.level = self.p.tracks[i].level;
            self.p.tracks.push(t);
        }
        let to = to.min(self.p.tracks.len() - 1);
        if let Some(k) = self.p.move_clip(i, j, to) {
            self.select(to);
            self.clip = Some(k);
            self.pat = self.p.tracks[to].clips[k].pat;
            self.changed = true;
        }
    }
    // Opens on a track. Audio tracks show their first clip, so there is a picture right away.
    pub fn inspect_track(&mut self, i: usize) {
        let first = self.p.tracks.get(i).filter(|t| t.sound == Sound::Sample && !t.clips.is_empty());
        if first.is_some() && self.clip.is_none() {
            self.clip = Some(0);
        }
        self.inspect = true;
    }
    fn listen_clip(&mut self) {
        let Some((t, j)) = self.p.tracks.get(self.sel).zip(self.clip) else {
            return;
        };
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
}
fn clip_tools(ui: &mut Ui, t: &mut Track, j: usize, ask: &mut Asked) {
    ui.horizontal(|ui| {
        ask.listen = ui.key_button(format!("{}  Listen", icon::PLAY)).clicked();
        ask.tune = ui
            .key_button(format!("{}  Pitch editor", icon::MICROPHONE_STAGE))
            .on_hover_text("See and tune the notes of a voice")
            .clicked();
        // A clip with a sound of its own is not touched by the one of the track.
        if t.clips[j].source.is_none() {
            ask.swap = ui.key_button(format!("{}  Replace…", icon::FOLDER)).clicked();
        }
        if ui
            .key_button(format!("{}  Normalize", icon::ARROWS_OUT_LINE_VERTICAL))
            .on_hover_text("Raise or lower this clip until its highest peak just fits")
            .clicked()
        {
            let s = source(t, j);
            let count = s.audio.len();
            let a = (s.start * count as f32) as usize;
            let z = ((s.end * count as f32) as usize).min(count);
            if a < z {
                let [lo, hi] = s.range(a, z);
                let top = hi.abs().max(lo.abs());
                if top > 1e-4 {
                    t.clips[j].gain = (1. / top).clamp(0., 4.);
                    ask.change = true;
                }
            }
        }
        ask.effects = ui.key_button(format!("{}  Effects", icon::FADERS)).clicked();
        let mut back = source(t, j).rev;
        if crate::ui::check(ui, &mut back, "Reverse").changed() {
            edit(t, j, |s| s.rev = back);
            ask.change = true;
        }
        ask.change |= crate::ui::check(ui, &mut t.clips[j].muted, "Mute").changed();
    });
}
// Name, color and level of the track.
fn name_row(ui: &mut Ui, t: &mut Track, clip: bool, peak: f32, color: Color32) -> bool {
    let mut change = false;
    ui.horizontal(|ui| {
        change |= ui
            .add(TextEdit::singleline(&mut t.name).desired_width(if clip { 210. } else { 150. }).margin(vec2(9., 6.)))
            .on_hover_text("Name of the track")
            .changed();
        ui.add_space(6.);
        for (j, col) in PAL.iter().enumerate() {
            let (r, b) = ui.allocate_exact_size(vec2(20., 22.), Sense::click());
            let on = ui.ctx().animate_bool_with_time(b.id, j == t.color, 0.12);
            let p = ui.painter();
            p.circle_filled(r.center(), 5.5 + 1.5 * on + b.hovered() as u8 as f32, *col);
            p.circle_stroke(r.center(), 9.5, (1.5 * on, ui.visuals().text_color().gamma_multiply(on)));
            if b.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                t.color = j;
                change = true
            }
        }
        ui.add_space(8.);
        let w = ui.available_width();
        crate::ui::meter(ui, peak, w, color);
    });
    change
}
// What an instrument track plays with.
fn sound(ui: &mut Ui, t: &mut Track, ask: &mut Asked, color: Color32) {
    if t.instrument.is_none() && t.sound == Sound::Keys {
        group(ui, "SOUND", |ui| {
            for (k, label) in ["Felt", "FM", "Pad", "Organ"].iter().enumerate() {
                ask.change |= ui.choice(&mut t.patch, k as u8, *label).changed();
            }
        });
        ui.add_space(8.);
    }
    if t.sound == Sound::Sample {
        group(ui, "SAMPLER", |ui| {
            ask.change |= dial(ui, "Start", &mut t.start, 0., t.end - 0.005, 0., color);
            ask.change |= dial(ui, "End", &mut t.end, t.start + 0.005, 1., 1., color);
            ask.change |= crate::ui::check(ui, &mut t.rev, "Reverse").changed();
        });
        ui.add_space(8.);
    }
    ui.horizontal(|ui| {
        if let Some(slot) = &t.instrument {
            if slot.native().is_some() {
                ask.synth = ui.key_button(format!("{}  {}", icon::PIANO_KEYS, slot.name)).clicked();
            } else {
                ui.label(RichText::new(&slot.name).color(sub(ui)));
            }
        }
        if t.sound != Sound::Sample {
            ask.roll = ui.key_button(format!("{}  Piano Roll", icon::PENCIL_SIMPLE)).clicked();
        }
        ask.effects |= ui.key_button(format!("{}  Effects", icon::FADERS)).clicked();
        ask.change |= crate::ui::check(ui, &mut t.mute, "Mute").changed();
        ask.change |= crate::ui::check(ui, &mut t.solo, "Solo").changed();
    });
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
        .corner_radius(8)
        .inner_margin(Margin { left: 12, right: 12, top: 8, bottom: 10 })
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
    p.rect_filled(r, 6, crate::looks::deep(ui));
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
    let (start, end) = (src.start, src.end);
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
        // A reversed sound is turned around in there.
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

#[test]
fn a_reversed_clip_is_drawn_the_way_it_sounds() {
    // Loud at first, then quiet.
    let x: Vec<[f32; 2]> = (0..48000).map(|i| [if i < 12000 { 0.9 } else { 0.05 }; 2]).collect();
    for back in [false, true] {
        let mut t = Track::sample("Voice".into(), x.clone(), 48000, 120., 0.);
        t.rev = back;
        let out = Context::default().run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| wave(ui, &mut t, 0, -1., 120., PAL[0]));
        });
        let mut loud = vec![];
        let mut all = vec![];
        for s in &out.shapes {
            if let Shape::LineSegment { points: [a, b], stroke } = &s.shape {
                if a.x == b.x && stroke.width == 1.5 {
                    all.push(a.x);
                    if (b.y - a.y).abs() > 80. {
                        loud.push(a.x);
                    }
                }
            }
        }
        let mid = (all[0] + all[all.len() - 1]) / 2.;
        assert!(loud.len() > 20 && loud.iter().all(|x| (*x > mid) == back), "{back} {}", loud.len());
    }
}
