use super::*;
use egui::*;
use egui_phosphor::regular as icon;
#[derive(Default)]
pub struct Navigation {
    pub folded: std::collections::BTreeSet<usize>,
    pub selected: std::collections::BTreeSet<(usize, usize)>,
    pub marquee: Option<Pos2>,
    pub moving: Option<(Pos2, Vec<(usize, usize, f32)>)>,
    pub offset: Vec2,
    pub vertical: f32,
    pub grab: Option<Pos2>,
    pub drag_home: Option<(usize, usize, bool)>,
    pub gesture: Option<(usize, usize, Clip, usize)>,
    // A slice that started in this clip, and what the Slice tool shows.
    pub cut: Option<(usize, usize, f32)>,
    pub knife: Option<crate::knife::Mark>,
    pub hover: f32,
    pub copy: Vec<(usize, Clip, Vec<Note>)>,
    pub dest: Option<usize>,
    pub note_hover: Option<f32>,
    pub note_box: Option<Pos2>,
    pub note_ids: std::collections::BTreeSet<usize>,
    pub note_copy: Vec<Note>,
    pub piano: bool,
    pub track_focus: bool,
    pub roll: crate::roll::Roll,
    pub guide: bool,
    // Selected automation clip, and one the Playlist still has to scroll to.
    pub auto: Option<crate::automation::Key>,
    pub reveal: Option<crate::automation::Key>,
}
pub fn wheel(ui: &Ui) -> (Modifiers, f32) {
    ui.input(|s| {
        let mut n = 0.;
        let mut m = s.modifiers;
        for e in &s.events {
            if let Event::MouseWheel {
                unit,
                delta,
                modifiers,
            } = e
            {
                m = *modifiers;
                let d = if delta.y != 0. { delta.y } else { delta.x };
                n += match unit {
                    MouseWheelUnit::Point => d / 40.,
                    _ => d,
                };
            }
        }
        (m, n.clamp(-4., 4.))
    })
}
// Where the wheel went last: to a knob, or to something that scrolls.
#[derive(Clone, Copy)]
struct Wheel {
    knob: Rect,
    seen: f64,
    turned: f64,
    scrolled: f64,
}
impl Wheel {
    // A list that moves a knob under the pointer keeps the wheel until it rests.
    const REST: f64 = 0.35;
    fn get(ctx: &Context) -> (f64, Self) {
        let none = Self { knob: Rect::NOTHING, seen: -1., turned: -1., scrolled: -1. };
        let w = ctx.data(|d| d.get_temp(Id::new("knob wheel")));
        (ctx.input(|i| i.time), w.unwrap_or(none))
    }
    fn set(self, ctx: &Context) {
        ctx.data_mut(|d| d.insert_temp(Id::new("knob wheel"), self));
    }
}
// Notches of the wheel over a knob: up is more, Shift is ten times finer. The knob takes
// them, so what lies below it does not scroll.
pub fn turn(r: &Response) -> f32 {
    if !r.hovered() || r.dragged() {
        return 0.;
    }
    let ctx = &r.ctx;
    let (now, mut w) = Wheel::get(ctx);
    if now - w.scrolled < Wheel::REST {
        return 0.;
    }
    (w.knob, w.seen) = (r.rect, now);
    let n = ctx.input_mut(|s| {
        if s.modifiers.command || s.modifiers.alt {
            return 0.;
        }
        let mut n = 0.;
        s.events.retain(|e| {
            let Event::MouseWheel { unit, delta, .. } = e else {
                return true;
            };
            let d = if delta.y != 0. { delta.y } else { delta.x };
            n += if *unit == MouseWheelUnit::Point { d / 40. } else { d };
            false
        });
        (s.smooth_scroll_delta, s.raw_scroll_delta) = (Vec2::ZERO, Vec2::ZERO);
        n.clamp(-4., 4.) * if s.modifiers.shift { 0.1 } else { 1. }
    });
    if n != 0. {
        w.turned = now;
        ctx.request_repaint();
    }
    w.set(ctx);
    n
}
// For views that read the wheel before the knobs on them are drawn.
pub fn over_knob(ctx: &Context) -> bool {
    let (now, w) = Wheel::get(ctx);
    now - w.seen < 0.5
        && now - w.scrolled >= Wheel::REST
        && ctx.input(|i| i.pointer.hover_pos()).is_some_and(|p| w.knob.contains(p))
}
// The wheel moves a row of things to the side, also over the knobs on them.
pub fn sideways(ui: &Ui, r: Rect) {
    if !ui.rect_contains_pointer(r) || ui.input(|i| i.modifiers.any()) {
        return;
    }
    let moves = ui.input_mut(|i| {
        let moves = i.smooth_scroll_delta.y != 0. || i.events.iter().any(|e| matches!(e, Event::MouseWheel { .. }));
        for d in [&mut i.smooth_scroll_delta, &mut i.raw_scroll_delta] {
            *d = vec2(d.x + d.y, 0.);
        }
        moves
    });
    if moves {
        let (now, mut w) = Wheel::get(ui.ctx());
        w.scrolled = now;
        w.set(ui.ctx());
    }
}
// Notes at the end of a frame who had the wheel. Returns whether a knob is being turned,
// so that one spin becomes one step of undo.
pub fn rest_wheel(ctx: &Context) -> bool {
    let (now, mut w) = Wheel::get(ctx);
    let left = ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::MouseWheel { .. })));
    if left && !over_knob(ctx) {
        w.scrolled = now;
        w.set(ctx);
    }
    now - w.turned < 0.5
}
pub fn shift_wheel(ui: &Ui) -> Option<isize> {
    let (m, d) = wheel(ui);
    (m.shift && d != 0.).then(|| if d > 0. { -1 } else { 1 })
}
pub const TOOLS: [(&str, &str, Key); 9] = [
    (icon::PENCIL, "Draw", Key::P),
    (icon::SCISSORS, "Slice", Key::C),
    (icon::ERASER, "Erase", Key::D),
    (icon::PAINT_BRUSH, "Paint", Key::B),
    (icon::CURSOR, "Select", Key::E),
    (icon::ARROWS_HORIZONTAL, "Slip", Key::S),
    (icon::SPEAKER_X, "Mute", Key::T),
    (icon::MAGNIFYING_GLASS, "Zoom", Key::Z),
    (icon::PLAY, "Play from here", Key::Y),
];
pub fn handles(r: Rect, c: &Clip, dx: f32) -> [Pos2; 5] {
    let mid = |len: f32, right: bool| {
        if len * dx < 15. {
            return pos2(f32::INFINITY, f32::INFINITY);
        }
        let u = (len * 0.5 / c.len).clamp(0., 1.);
        let a = if right { 1. - u } else { u };
        let g = c.envelope(c.at + a * c.len) / c.gain.max(0.0001);
        pos2(
            r.left() + a * r.width(),
            r.bottom() - 2. - g * (r.height() - 6.),
        )
    };
    [
        pos2(
            (r.left() + c.fade * dx).clamp(r.left() + 3., r.right().max(r.left() + 3.)),
            r.top() + 5.,
        ),
        pos2(
            (r.right() - c.out * dx).clamp(r.left(), (r.right() - 3.).max(r.left())),
            r.top() + 5.,
        ),
        r.center_bottom() - vec2(0., 6.),
        mid(c.fade, false),
        mid(c.out, true),
    ]
}
pub fn edit(
    c: &mut Clip,
    orig: &Clip,
    action: usize,
    delta: Vec2,
    step: f32,
    grid: f32,
    free: bool,
) {
    let dx = delta.x / step;
    let snap = |v: f32| if free { v } else { (v / grid).round() * grid };
    match action {
        0 => c.fade = (orig.fade + dx).clamp(0., orig.len),
        1 => c.out = (orig.out - dx).clamp(0., orig.len),
        2 => c.gain = (orig.gain.max(0.001) * 10f32.powf(-delta.y / 100.)).clamp(0.001, 4.),
        7 | 8 => c.curve = (orig.curve * 2f32.powf(delta.y / 38.)).clamp(0.1, 8.),
        3 => c.at = snap(orig.at + dx).max(0.),
        4 => c.offset = snap(orig.offset - dx).max(0.),
        5 => c.len = snap(orig.len + dx).max(0.0625),
        _ => {
            let shift = snap(dx).clamp(-orig.offset.min(orig.at), (orig.len - 0.0625).max(0.));
            c.at = orig.at + shift;
            c.offset = orig.offset + shift;
            c.len = orig.len - shift;
        }
    }
}
impl Studio {
    pub fn shortcuts(&mut self, ctx: &Context) {
        let pressed = |k| ctx.input(|i| i.key_pressed(k));
        let m = ctx.input(|i| i.modifiers);
        if ctx.input(|s|s.events.iter().any(|e|matches!(e,Event::Key{key:Key::R,pressed:true,repeat:false,modifiers,..} if !modifiers.alt))){self.record();return;}
        if self.p.tracks.is_empty() {
            self.fx.master = true;
            if m.ctrl && pressed(Key::N) {
                self.create_project(false);
            }
            if m.ctrl && pressed(Key::W) {
                self.close_project();
                return;
            }

            if pressed(Key::F10) {
                self.settings = true;
            }
            if pressed(Key::F8) {
                self.plugins = true;
            }
            return;
        }
        let dest = self.nav.dest.take();
        let pointer = self.nav.note_hover.take();
        let copy = m.ctrl && pressed(Key::C)
            || ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Copy)));
        let cut = m.ctrl && pressed(Key::X)
            || ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Cut)));
        let paste = m.ctrl && pressed(Key::V)
            || ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Paste(_))));
        if pressed(Key::Escape) {
            self.nav.note_ids.clear();
            self.nav.note_box = None;
            self.nav.track_focus = false;
        }
        if !self.fx.master
            && (m.ctrl && !self.nav.piano
                || (self.nav.track_focus
                    && self.clip.is_none()
                    && self.note.is_none()
                    && self.nav.selected.is_empty()
                    && !self.nav.piano))
            && ctx.input(|s| {
                s.events.iter().any(|e| {
                    matches!(
                        e,
                        Event::Key {
                            key: Key::Delete,
                            pressed: true,
                            repeat: false,
                            ..
                        }
                    )
                })
            })
        {
            self.delete_track();
            return;
        }
        if pressed(Key::F2) {
            self.rename_track()
        }
        if pressed(Key::F8) {
            self.plugins = true
        }
        if pressed(Key::F10) {
            self.settings = true
        }
        if pressed(Key::F1) {
            self.nav.guide = !self.nav.guide
        }
        if m.alt && (pressed(Key::ArrowLeft) || pressed(Key::ArrowRight)) {
            self.reorder_all(self.sel, if pressed(Key::ArrowLeft) { -1 } else { 1 })
        }
        if !m.ctrl && !m.alt {
            for (i, (_, hint, k)) in TOOLS.into_iter().enumerate() {
                if pressed(k) {
                    self.tool = i;
                    self.status = hint.into()
                }
            }
            if pressed(Key::L) && !self.recording() {
                self.pattern_mode = !self.pattern_mode;
                self.sync = true;
                self.seek(0.)
            }

            if pressed(Key::Home) {
                self.seek(0.);
                self.nav.offset = Vec2::ZERO
            }
            if pressed(Key::Escape) {
                self.tool = 0;
                self.clip = None;
                self.note = None;
                self.plugins = false;
                self.settings = false;
                self.export = false;
                self.nav.guide = false;
                self.fx.editing = None
            }
        }
        if m.ctrl && pressed(Key::N) {
            self.create_project(false);
            return;
        }
        if m.ctrl && pressed(Key::W) {
            self.close_project();
            return;
        }

        let vertical = pressed(Key::ArrowUp) || pressed(Key::ArrowDown);
        // They belong to the notes of the pitch editor while it is open.
        if vertical && self.pitch_editor.is_some() {
            return;
        }
        if m.shift && vertical && self.nav.piano && self.tab == 1 {
            let count = self.p.tracks[self.sel].patterns[self.pat].len();
            self.nav.note_ids.retain(|&j| j < count);
            if self.nav.note_ids.is_empty() {
                self.nav.note_ids.extend(self.note.filter(|&j| j < count));
            }
            self.shift_notes(pressed(Key::ArrowDown));
            return;
        }
        if self.nav.piano && self.tab == 1 {
            let t = &mut self.p.tracks[self.sel];
            let pat = &mut t.patterns[self.pat];
            let ids = &mut self.nav.note_ids;
            ids.retain(|&j| j < pat.len());
            if ids.is_empty() {
                ids.extend(self.note.filter(|&j| j < pat.len()));
            }
            if m.ctrl && pressed(Key::A) {
                *ids = (0..pat.len()).collect();
            }
            if (copy || cut) && !ids.is_empty() {
                self.nav.note_copy = ids.iter().map(|&j| pat[j]).collect();
                ctx.copy_text(format!("Rustle • {} notes", ids.len()));
            }
            if (pressed(Key::Delete) || cut) && !ids.is_empty() {
                for &j in ids.iter().rev() {
                    pat.remove(j);
                }
                ids.clear();
                self.note = None;
                self.changed = true;
            } else if paste || m.ctrl && pressed(Key::B) {
                let notes: Vec<Note> = if paste {
                    self.nav.note_copy.clone()
                } else {
                    ids.iter().map(|&j| pat[j]).collect()
                };
                if notes.is_empty() {
                    return;
                }
                let lo = notes.iter().map(|n| n.at).fold(f32::MAX, f32::min);
                let hi = notes.iter().map(|n| n.at + n.len).fold(0., f32::max);
                let cue = t
                    .clips
                    .iter()
                    .find(|c| c.pat == self.pat && self.head >= c.at && self.head < c.at + c.len)
                    .map_or(0., |c| self.head - c.at + c.offset);
                let at = if paste { pointer.unwrap_or(cue) } else { hi };
                let end = at + hi - lo;
                if end > 512. && end > t.size {
                    self.notice = Some("Selection exceeds the pattern length limit.".into());
                    return;
                }
                ids.clear();
                for mut n in notes {
                    n.at = at + (n.at - lo);
                    ids.insert(pat.len());
                    pat.push(n);
                }
                self.note = ids.first().copied();
                let old = t.size;
                t.size = t.size.max(end.ceil());
                if !t.clips.iter().any(|c| c.pat == self.pat) {
                    t.clips.push(Clip::new(0., t.size, self.pat));
                }
                for c in &mut t.clips {
                    if c.pat == self.pat && c.len == old && c.offset == 0. {
                        c.len = t.size;
                    }
                }
                self.changed = true;
            } else if pressed(Key::ArrowUp) || pressed(Key::ArrowDown) {
                let delta =
                    if m.ctrl { 12 } else { 1 } * if pressed(Key::ArrowUp) { 1 } else { -1 };
                for &j in ids.iter() {
                    pat[j].key = (pat[j].key as i32 + delta).clamp(0, 127) as u8;
                }
                self.changed |= !ids.is_empty();
            }
            return;
        }
        if m.shift && vertical {
            self.shift_clips(pressed(Key::ArrowDown));
            return;
        }
        if let Some(key) = self.nav.auto {
            if pressed(Key::Delete) {
                self.delete_automation(key);
                return;
            }
        }
        if copy && m.ctrl && m.alt {
            if !self.nav.piano {
                self.consolidate(m.shift);
            }
            return;
        }
        if copy || cut {
            let mut ids = self.nav.selected.clone();
            if ids.is_empty() {
                if let Some(j) = self.clip {
                    ids.insert((self.sel, j));
                }
            }
            if !ids.is_empty() {
                self.nav.copy.clear();
                for &(i, j) in &ids {
                    let Some(t) = self.p.tracks.get(i) else {
                        continue;
                    };
                    let Some(mut c) = t.clips.get(j).cloned() else {
                        continue;
                    };
                    let Some(notes) = t.patterns.get(c.pat) else {
                        continue;
                    };
                    if c.source.is_none() && t.sound == Sound::Sample {
                        c.source = Some(t.sample_source(c.pat));
                    }
                    self.nav.copy.push((i, c, notes.clone()));
                }
                ctx.copy_text(format!("Rustle • {} clips", self.nav.copy.len()));
            }
        }
        if paste && !self.nav.copy.is_empty() {
            let lo = self
                .nav
                .copy
                .iter()
                .map(|(_, c, _)| c.at)
                .fold(f32::MAX, f32::min);
            let first = self.nav.copy[0].0;
            let target = dest.unwrap_or(self.sel);
            let at = if dest.is_some() {
                self.nav.hover
            } else {
                self.head
            };
            if self.nav.copy.iter().any(|(i, c, _)| {
                target + i - first >= self.p.tracks.len() || at + c.at - lo + c.len > 65536.
            }) {
                self.notice = Some(
                    "Selection does not fit here. Choose an earlier track or position.".into(),
                );
                return;
            }
            self.select(target);
            for (i, c, notes) in &self.nav.copy {
                let dst = target + *i - first;
                let t = &mut self.p.tracks[dst];
                let mut c = c.clone();
                c.at = at + (c.at - lo);
                if dst != *i || c.pat >= t.patterns.len() {
                    c.pat = t.patterns.len();
                    t.patterns.push(notes.clone());
                }
                self.p.bars = self.p.bars.max(((c.at + c.len) / 16.).ceil() as usize).min(4096);
                if self.nav.copy.len() == 1 {
                    self.clip = Some(t.clips.len());
                    self.pat = c.pat;
                } else {
                    self.nav.selected.insert((dst, t.clips.len()));
                }
                t.clips.push(c);
            }
            self.changed = true;
            return;
        }
        if !self.nav.selected.is_empty() && !self.nav.piano {
            let items = &mut self.nav.selected;
            if pressed(Key::Escape) {
                items.clear();
                self.clip = None;
                return;
            }
            if pressed(Key::Delete) || cut {
                for &(i, j) in items.iter().rev() {
                    if let Some(t) = self.p.tracks.get_mut(i) {
                        if j < t.clips.len() {
                            t.clips.remove(j);
                        }
                    }
                }
                self.clip = None;
                items.clear();
                self.changed = true;
                return;
            }
            if m.ctrl && pressed(Key::B) || pressed(Key::ArrowLeft) || pressed(Key::ArrowRight) {
                let dup = m.ctrl && pressed(Key::B);
                let mut lo = f32::MAX;
                let mut hi = 0f32;
                for &(i, j) in items.iter() {
                    if let Some(c) = self.p.tracks.get(i).and_then(|t| t.clips.get(j)) {
                        lo = lo.min(c.at);
                        hi = hi.max(c.at + c.len);
                    }
                }
                let dx = if dup {
                    hi - lo
                } else if pressed(Key::ArrowLeft) {
                    -self.grid.min(lo)
                } else {
                    self.grid
                };
                let mut next = std::collections::BTreeSet::new();
                for &(i, j) in items.iter() {
                    if let Some(t) = self.p.tracks.get_mut(i) {
                        if let Some(c) = t.clips.get_mut(j) {
                            if dup {
                                let mut b = c.clone();
                                b.at += dx;
                                next.insert((i, t.clips.len()));
                                t.clips.push(b);
                            } else {
                                c.at += dx;
                            }
                        }
                    }
                }
                if dup {
                    *items = next;
                }
                self.p.bars = self.p.bars.max(((hi + dx) / 16.).ceil() as usize).min(4096);
                self.changed = true;
                return;
            }
        }
        let t = &mut self.p.tracks[self.sel];
        if let Some(j) = self.clip.filter(|&j| j < t.clips.len()) {
            if pressed(Key::Delete) || cut {
                t.clips.remove(j);
                self.clip = None;
                self.changed = true
            } else if m.ctrl && pressed(Key::B) {
                let mut c = t.clips[j].clone();
                c.at += c.len;
                self.p.bars = self.p.bars.max(((c.at + c.len) / 16.).ceil() as usize).min(4096);
                t.clips.push(c);
                self.clip = Some(t.clips.len() - 1);
                self.changed = true
            } else if pressed(Key::ArrowRight) || pressed(Key::ArrowLeft) {
                let d = if pressed(Key::ArrowRight) { 1. } else { -1. };
                t.clips[j].at = (t.clips[j].at + d * self.grid).max(0.);
                self.changed = true
            }
        }
    }
    pub fn interact_grid(
        &mut self,
        ui: &Ui,
        r: Rect,
        b: &Response,
        step: f32,
        row: f32,
        left: f32,
        rows: &[usize],
    ) {
        let Some(pos) = ui.input(|i| i.pointer.interact_pos()) else {
            return;
        };
        let origin = self
            .nav
            .grab
            .or_else(|| ui.input(|i| i.pointer.press_origin()))
            .unwrap_or(pos);
        let m = ui.input(|i| i.modifiers);
        let delta = pos - origin;
        let mut local = pos - r.min;
        let inside = local.x >= left;
        if inside {
            local.x += self.nav.offset.x
        }
        if local.y >= 26. {
            local.y += self.nav.offset.y
        }
        let r = r.translate(-self.nav.offset);
        let at = ((local.x - left) / step).max(0.);
        let snap = |x: f32, g: f32| if m.alt { x } else { (x / g).round() * g };
        let visual = ((local.y - 26.) / row).floor() as usize;
        let i = rows.get(visual).copied().unwrap_or(usize::MAX);
        let primary = ui.input(|i| i.pointer.primary_down());
        if !primary && !ui.input(|i| i.pointer.primary_released()) {
            self.nav.gesture = None;
            self.nav.grab = None;
            self.nav.cut = None;
        }
        if let Some((i, j, from)) = self.nav.cut {
            use crate::knife;
            let c = self.p.tracks.get(i).and_then(|t| t.clips.get(j));
            let Some(c) = c.filter(|_| !ui.input(|s| s.key_pressed(Key::Escape))) else {
                self.nav.cut = None;
                return;
            };
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            let mark = if delta.x.abs() > 4. {
                let (a, b) = knife::range(c, from, at, self.grid, m.alt);
                knife::Mark { clip: (i, j), from: a, to: Some(b) }
            } else {
                knife::Mark { clip: (i, j), from: knife::place(c, from, self.grid, m.alt), to: None }
            };
            if primary {
                self.nav.knife = Some(mark);
            } else {
                self.nav.cut = None;
                self.slice(mark);
            }
            return;
        }
        if let Some((i, j, orig, action)) = &self.nav.gesture {
            if let Some(c) = self.p.tracks.get_mut(*i).and_then(|t| t.clips.get_mut(*j)) {
                if matches!(*action, 2 | 7 | 8) {
                    ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
                }
                if delta.length() > 1. {
                    edit(c, orig, *action, delta, step, self.grid, m.alt);
                    self.changed = true;
                    self.status = match action {
                        0 => format!("Fade in  {:.2} steps", c.fade),
                        1 => format!("Fade out  {:.2} steps", c.out),
                        2 => format!("Gain  {:+.1} dB", 20. * c.gain.log10()),
                        _ => format!("Position  {:.2}", c.at),
                    };
                }
            }
            if !primary {
                if matches!(*action, 2 | 7 | 8) {
                    ui.ctx()
                        .send_viewport_cmd(ViewportCommand::CursorPosition(origin));
                }
                self.nav.gesture = None;
                self.nav.grab = None;
            }
            // The second click of a double one ends here too, and has more to do below.
            if primary || !b.double_clicked() {
                return;
            }
        }
        if !b.hovered() && !b.dragged() {
            return;
        }
        if ui.input(|s| s.pointer.middle_down()) {
            return;
        }
        self.nav.hover = snap(at, self.grid);
        if inside && local.y >= 26. && i < self.p.tracks.len() {
            self.nav.dest = Some(i);
        }
        let press = ui.input(|s| s.pointer.primary_pressed());
        if press {
            self.nav.piano = false;
            self.nav.track_focus = false;
            self.nav.auto = None;
        }
        if local.y < 26. {
            if primary && local.x > left && !self.recording() {
                self.scrub(at)
            }
            return;
        }
        if i >= self.p.tracks.len() {
            return;
        }
        if local.x < left {
            return;
        }
        let j = self.p.tracks[i]
            .clips
            .iter()
            .rposition(|c| at >= c.at && at < c.at + c.len);
        let mut handle = None;
        if let Some(j) = j {
            let c = &self.p.tracks[i].clips[j];
            let cr = Rect::from_min_size(
                r.min + vec2(left + c.at * step + 1., 28. + row * visual as f32),
                vec2((c.len * step - 2.).max(2.), row - 5.),
            );
            if self.tool == 0 || self.tool == 4 {
                handle = handles(cr, c, step)
                    .iter()
                    .position(|v| v.distance(pos) < 8.)
                    .map(|k| if k >= 3 { k + 4 } else { k });
                if handle.is_none() && (pos.x - cr.right()).abs() < 5. {
                    handle = Some(5)
                }
                if handle.is_none() && (pos.x - cr.left()).abs() < 5. {
                    handle = Some(6)
                }
                if let Some(k) = handle {
                    ui.ctx().set_cursor_icon(if k == 2 || k >= 7 {
                        CursorIcon::ResizeVertical
                    } else {
                        CursorIcon::ResizeHorizontal
                    });
                    if b.double_clicked() {
                        let c = &mut self.p.tracks[i].clips[j];
                        match k {
                            0 => c.fade = 0.,
                            1 => c.out = 0.,
                            2 => c.gain = 1.,
                            7 | 8 => c.curve = 1.,
                            _ => {}
                        }
                        self.changed = true;
                        return;
                    }
                } else if b.double_clicked() {
                    self.select(i);
                    self.clip = Some(j);
                    self.pat = self.p.tracks[i].clips[j].pat;
                    self.expanded = false;
                    let t = &self.p.tracks[i];
                    let src = t.clips[j].source.as_deref().unwrap_or(t);
                    if src.sound == Sound::Sample {
                        self.inspect = true
                    } else {
                        self.tab = 1
                    }
                    return;
                }
            }
        }
        let slice = ui.input(|s| s.key_pressed(Key::Insert)) && !ui.ctx().wants_keyboard_input();
        if self.tool == 1 {
            if let Some(j) = j.filter(|_| !primary || press) {
                let c = &self.p.tracks[i].clips[j];
                let from = crate::knife::place(c, at, self.grid, m.alt);
                self.nav.knife = Some(crate::knife::Mark { clip: (i, j), from, to: None });
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            }
        }
        let erase = b.secondary_clicked() || primary && self.tool == 2;
        let paint =
            primary && (self.tool == 3 || self.tool == 0 && m.shift && self.nav.gesture.is_none());
        if !press && !erase && !paint && !slice {
            return;
        }
        if press || erase || slice {
            self.nav.selected.clear();
        }
        if self.sel != i {
            self.select(i)
        }
        if self.tool == 8 && press {
            self.seek(at);
            if !self.playing() {
                self.play()
            }
            return;
        }
        if self.tool == 7 && press {
            let old = self.zoom;
            self.zoom = (old * 1.6).min(128.);
            let x = local.x - left;
            self.nav.offset.x = x * self.zoom / old - (x - self.nav.offset.x);
            return;
        }
        let t = &mut self.p.tracks[i];
        if let Some(j) = j {
            if erase {
                t.clips.remove(j);
                self.clip = None;
                self.changed = true;
                return;
            }
            self.clip = Some(j);
            self.pat = t.clips[j].pat;
            self.note = None;
            if self.pattern_mode {
                self.sync = true
            }
            if slice {
                let from = crate::knife::place(&t.clips[j], at, self.grid, m.alt);
                self.slice(crate::knife::Mark { clip: (i, j), from, to: None });
            } else if self.tool == 1 {
                // Done when the button comes up, because a drag takes a part out.
                self.nav.cut = Some((i, j, at));
                self.nav.grab = Some(origin);
            } else if self.tool == 6 {
                t.clips[j].muted ^= true;
                self.changed = true
            } else if press && self.tool != 3 {
                let mut j = j;
                if m.shift {
                    t.clips.push(t.clips[j].clone());
                    j = t.clips.len() - 1;
                    self.clip = Some(j);
                    self.changed = true
                }
                self.nav.drag_home = None;
                self.nav.grab = Some(origin);
                self.nav.gesture = Some((
                    i,
                    j,
                    t.clips[j].clone(),
                    handle.unwrap_or(if self.tool == 5 { 4 } else { 3 }),
                ))
            }
        } else if !erase && !slice && (self.tool == 0 || self.tool == 3) {
            let start = if paint {
                (at / t.size).floor() * t.size
            } else {
                snap(at, self.grid)
            };
            if !t.clips.iter().any(|c| (c.at - start).abs() < 0.001) {
                t.clips.push(Clip::new(start, t.size, self.pat));
                self.clip = Some(t.clips.len() - 1);
                self.changed = true;
                self.p.bars = self
                    .p
                    .bars
                    .max(((start + t.size) / 16.).ceil() as usize)
                    .min(4096);
            }
        } else if self.tool == 4 {
            self.clip = None
        }
    }
}

impl Studio {
    // Keep only one tentative destination and undo its appended pattern on every crossing.
    pub fn drag_channel(&mut self, to: usize) {
        let Some((from, j, original, 3)) = self.nav.gesture.clone() else {
            return;
        };
        if from == to || to > self.p.tracks.len() || self.recording() {
            return;
        }
        let (home, index, temporary) = self.nav.drag_home.unwrap_or((from, j, false));
        let Some(c) = self.p.tracks.get(from).and_then(|t| t.clips.get(j)) else {
            return;
        };
        let at = c.at;
        if home >= self.p.tracks.len() || temporary && to == self.p.tracks.len() {
            return;
        }
        if from != home {
            let last = from + 1 == self.p.tracks.len();
            let lane = &mut self.p.tracks[from];
            let moved = lane.clips.remove(j);
            if moved.pat + 1 == lane.patterns.len()
                && !lane.clips.iter().any(|c| c.pat == moved.pat)
            {
                lane.patterns.pop();
            }
            if temporary && last && lane.clips.is_empty() {
                self.p.tracks.pop();
            }
            self.p.tracks[home].clips.insert(
                index,
                Clip {
                    at,
                    ..original.clone()
                },
            );
        }
        let create = to == self.p.tracks.len();
        if create {
            let lane = self.p.tracks[home].lane_like(to + 1);
            self.p.tracks.push(lane);
        }
        let k = if home == to {
            index
        } else {
            self.p.move_clip(home, index, to).unwrap()
        };
        self.select(to);
        self.clip = Some(k);
        self.pat = self.p.tracks[to].clips[k].pat;
        self.nav.drag_home = Some((home, index, create));
        self.nav.gesture = Some((to, k, original, 3));
        self.changed = true;
    }
}
#[test]
fn live_channel_crossings() {
    let mut s = Studio::new(None);
    s.a = None;
    s.p.tracks = vec![
        Track::sample("Voice".into(), vec![[0.25, 0.5]; 48000], 48000, 120., 0.),
        Track::new(Sound::Keys, 1),
    ];
    s.nav.gesture = Some((0, 0, s.p.tracks[0].clips[0].clone(), 3));
    s.drag_channel(1);
    assert_eq!(s.p.tracks[1].clips.len(), 2);
    s.drag_channel(2);
    assert_eq!(s.p.tracks.len(), 3);
    assert_eq!(s.p.tracks[1].patterns.len(), 1);
    s.drag_channel(0);
    assert_eq!(s.p.tracks.len(), 2);
    assert_eq!(s.p.tracks[0].clips[0].pat, 0);
    assert!(s.p.tracks[0].clips[0].source.is_none());
}
#[test]
fn a_clip_never_begins_before_the_song() {
    let mut orig = Clip::new(4., 16., 0);
    orig.offset = 40.;
    let mut c = orig.clone();
    // The left edge, pulled far to the left: it stops at the start of the song.
    edit(&mut c, &orig, 6, vec2(-400., 0.), 8., 1., false);
    assert_eq!((c.at, c.offset, c.len), (0., 36., 20.));
}
