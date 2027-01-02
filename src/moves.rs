// Moving tracks and effects by dragging them.
use super::*;
use egui::*;

// What is being dragged: a track, or an effect slot of a channel.
pub struct TrackDrag(pub usize);
pub struct SlotDrag(pub usize, pub usize);
// All effects of a channel.
pub struct ChainDrag(pub usize);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spot {
    Before(usize),
    After(usize),
    Into(usize),
}
pub fn dragged<T: Send + Sync + 'static>(ctx: &Context) -> Option<std::sync::Arc<T>> {
    DragAndDrop::payload::<T>(ctx)
}
// Effects held over the channel `dest`: where they come from, and which one (None: all of them).
pub fn fx_over(ctx: &Context, dest: usize) -> Option<(usize, Option<usize>)> {
    let held = dragged::<ChainDrag>(ctx).map(|d| (d.0, None)).or_else(|| dragged::<SlotDrag>(ctx).map(|d| (d.0, Some(d.1))));
    held.filter(|d| d.0 != dest)
}
// A label that follows the pointer while something is dragged.
pub fn ghost(ctx: &Context, text: &str, c: Color32) {
    let Some(pos) = ctx.pointer_interact_pos() else {
        return;
    };
    ctx.set_cursor_icon(CursorIcon::Grabbing);
    let p = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("carried")));
    let ink = Color32::from_rgb(18, 21, 26);
    let text = p.layout_no_wrap(text.to_owned(), FontId::proportional(13.), ink);
    let r = Rect::from_min_size(pos + vec2(14., 10.), text.size() + vec2(20., 12.));
    p.rect_filled(r.translate(vec2(0., 2.)), 6, Color32::from_black_alpha(90));
    p.rect_filled(r, 6, c);
    p.galley(r.min + vec2(10., 6.), text, ink);
}
// Shows where the drop lands: a line between two items, or a frame around the new parent.
pub fn mark(p: &Painter, r: Rect, spot: Spot, across: bool, c: Color32) {
    let line = |at: f32| {
        if across {
            p.vline(at, r.y_range(), (3., c));
        } else {
            p.hline(r.x_range(), at, (3., c));
        }
    };
    let (lo, hi) = if across {
        (r.left() + 1., r.right() - 1.)
    } else {
        (r.top() + 1., r.bottom() - 1.)
    };
    match spot {
        Spot::Before(_) => line(lo),
        Spot::After(_) => line(hi),
        Spot::Into(_) => {
            p.rect(
                r,
                5,
                c.gamma_multiply(0.18),
                (2., c),
                StrokeKind::Inside,
            );
        }
    }
}
impl Project {
    fn can_hold(&self, parent: usize, child: usize) -> bool {
        parent != child
            && self.tracks[parent].routing.parent.is_none()
            && !self.has_children(child)
            && self.tracks[child].routing.parent != Some(parent)
    }
    // `f` is how far across the target the pointer is, from 0 to 1.
    pub fn spot(&self, from: usize, to: usize, f: f32) -> Option<Spot> {
        if from == to || self.tracks.get(to)?.routing.parent == Some(from) {
            return None;
        }
        Some(if (0.28..0.72).contains(&f) && self.can_hold(to, from) {
            Spot::Into(to)
        } else if f < 0.5 {
            Spot::Before(to)
        } else {
            Spot::After(to)
        })
    }
}
impl Studio {
    // Keeps everything that remembers a track by its number on the same track.
    pub fn remap_tracks(&mut self, map: impl Fn(usize) -> Option<usize>) {
        for t in &mut self.p.tracks {
            t.routing.remap(&map);
        }
        let fx = &mut self.fx;
        fx.panels.open = std::mem::take(&mut fx.panels.open)
            .into_iter()
            .filter_map(|(i, j)| Some((map(i)?, j)))
            .collect();

        fx.editing = fx.editing.and_then(|(i, j)| Some((map(i)?, j)));
        fx.replace = fx.replace.and_then(|(i, j)| Some((map(i)?, j)));
        fx.loading = fx
            .loading
            .take()
            .and_then(|(i, name, j, rx)| Some((map(i)?, name, j, rx)));
        fx.preset = fx.preset.take().and_then(|(i, name, rx)| Some((map(i)?, name, rx)));
        if let Some(b) = &mut self.bounce {
            b.clips = std::mem::take(&mut b.clips).into_iter().filter_map(|(i, c)| Some((map(i)?, c))).collect();
        }
        self.ai.held = self.ai.held.and_then(&map);
        let nav = &mut self.nav;
        nav.folded = nav.folded.iter().filter_map(|&i| map(i)).collect();
        nav.selected = nav
            .selected
            .iter()
            .filter_map(|&(i, j)| Some((map(i)?, j)))
            .collect();
        self.fx.touched = None;
        nav.auto = nav.auto.and_then(|(i, j, id)| Some((map(i)?, j, id)));
        // Copied clips look for their notes in the track they came from.
        for (i, c, _) in &mut nav.copy {
            match map(*i) {
                Some(k) => *i = k,
                None => c.pat = usize::MAX,
            }
        }
        nav.copy.sort_by_key(|x| x.0);
        nav.reveal = None;
        nav.gesture = None;
        nav.drag_home = None;
        nav.dest = None;
        nav.moving = None;
        self.pitch_editor = self.pitch_editor.take().and_then(|mut p| {
            p.track = map(p.track)?;
            Some(p)
        });
        // A take whose track is gone gets one of its own when it ends.
        self.recording_lane = map(self.recording_lane).unwrap_or(usize::MAX);
        match map(self.sel) {
            Some(i) => self.sel = i,
            None => {
                let master = self.fx.master;
                self.select(self.sel.min(self.p.tracks.len().saturating_sub(1)));
                self.fx.master |= master;
            }
        }
    }
    // Moves a track next to another one, or inside it. Returns its new number.
    pub fn place_track(&mut self, i: usize, spot: Spot) -> Option<usize> {
        let n = self.p.tracks.len();
        let (Spot::Before(j) | Spot::After(j) | Spot::Into(j)) = spot;
        if self.recording() || i >= n || j >= n || i == j {
            return None;
        }
        let parent = match spot {
            Spot::Into(j) => Some(j),
            _ => self.p.tracks[j].routing.parent,
        };
        if parent == Some(i) {
            return None;
        }
        if let Some(k) = parent {
            if self.p.has_children(i) || self.p.tracks[k].routing.parent.is_some() {
                self.notice =
                    Some("Subtracks have one level. A track with subtracks stays on top.".into());
                return None;
            }
        }
        let old = self.p.tracks[i].routing.clone();
        let r = &mut self.p.tracks[i].routing;
        r.parent = parent;
        r.sends.retain(|s| Some(s.0) != parent);
        if self.p.order().is_none() {
            self.p.tracks[i].routing = old;
            self.notice = Some("Connection blocked to prevent feedback.".into());
            return None;
        }
        let mut order: Vec<usize> = (0..n).filter(|&k| k != i).collect();
        let find = |order: &[usize], k: usize| order.iter().position(|&v| v == k).unwrap();
        let at = match spot {
            Spot::Before(j) => find(&order, j),
            Spot::After(j) => find(&order, j) + 1,
            Spot::Into(j) => {
                let inside = |k: &usize| self.p.tracks[*k].routing.parent == Some(j);
                order.iter().rposition(inside).unwrap_or(find(&order, j)) + 1
            }
        };
        order.insert(at, i);
        let mut new = vec![0; n];
        for (k, &from) in order.iter().enumerate() {
            new[from] = k;
        }
        let mut tracks: Vec<_> = std::mem::take(&mut self.p.tracks)
            .into_iter()
            .map(Some)
            .collect();
        self.p.tracks = order.iter().map(|&k| tracks[k].take().unwrap()).collect();
        self.remap_tracks(|k| if k < n { Some(new[k]) } else { Some(k) });
        if let Some(k) = parent {
            self.nav.folded.remove(&new[k]);
        }
        if old.parent != parent {
            let name = |k: usize| self.p.tracks[new[k]].name.clone();
            self.status = match parent {
                Some(k) => format!("{} is now inside {}", name(i), name(k)),
                None => format!("{} is a main track again", name(i)),
            };
        }
        self.changed = true;
        self.select(new[i]);
        Some(new[i])
    }
    pub fn reorder(&mut self, i: usize, d: isize) {
        self.shift_track(i, d, false)
    }
    // Also past tracks that only the Mixer shows.
    pub fn reorder_all(&mut self, i: usize, d: isize) {
        self.shift_track(i, d, true)
    }
    fn shift_track(&mut self, i: usize, d: isize, all: bool) {
        // The next track on the same level, not a hidden subtrack.
        let Some(t) = self.p.tracks.get(i) else { return };
        let level = t.routing.parent;
        let off = t.offstage();
        let same = |k: &usize| {
            let o = &self.p.tracks[*k];
            o.routing.parent == level && (all || off || !o.offstage())
        };
        let spot = if d < 0 {
            (0..i).rev().find(same).map(Spot::Before)
        } else {
            (i + 1..self.p.tracks.len()).find(same).map(Spot::After)
        };
        if let Some(spot) = spot {
            self.place_track(i, spot);
        }
    }
    // The label of a dragged track. Call once per frame.
    pub fn carry(&self, ctx: &Context) {
        if let Some(d) = dragged::<TrackDrag>(ctx) {
            if let Some(t) = self.p.tracks.get(d.0) {
                ghost(ctx, &t.name, crate::backdrop::hue(t.color));
            }
        } else if let Some(d) = dragged::<ChainDrag>(ctx) {
            if let Some(t) = self.p.channel(d.0) {
                let n = t.inserts.iter().filter(|x| !x.path.as_os_str().is_empty()).count();
                let sign = if ctx.input(|i| i.modifiers.alt) { egui_phosphor::regular::ARROW_RIGHT } else { egui_phosphor::regular::COPY };
                let name = if d.0 == usize::MAX { "Master".to_owned() } else { crate::lang::own(&t.name) };
                let color = if d.0 == usize::MAX { self.accent() } else { crate::backdrop::hue(t.color) };
                ghost(ctx, &format!("{sign}  FX  ·  {name}  ·  {n}"), color);
            }
        } else if let Some(d) = dragged::<SlotDrag>(ctx) {
            let slot = self.p.channel(d.0).and_then(|t| t.inserts.get(d.1));
            if let Some(s) = slot {
                let sign = if ctx.input(|i| i.modifiers.alt) { egui_phosphor::regular::ARROW_RIGHT } else { egui_phosphor::regular::COPY };
                ghost(ctx, &format!("{sign}  {}", s.name), self.accent());
            }
        }
    }
    // Moves an effect inside its channel, before the slot `to`.
    pub fn place_slot(&mut self, i: usize, from: usize, to: usize) {
        let Some(t) = self.p.channel_mut(i) else { return };
        if from >= t.inserts.len() || to > t.inserts.len() || to == from || to == from + 1 {
            return;
        }
        let slot = t.inserts.remove(from);
        let at = to - usize::from(to > from);
        t.inserts.insert(at, slot);
        let map = |k: usize| {
            if k == from {
                at
            } else {
                let k = if k > from && k < crate::panels::SYNTH { k - 1 } else { k };
                if k >= at && k < crate::panels::SYNTH { k + 1 } else { k }
            }
        };
        let open = &mut self.fx.panels.open;
        *open = std::mem::take(open)
            .into_iter()
            .map(|(a, j)| (a, if a == i { map(j) } else { j }))
            .collect();
        // The marked automation stays the one of the same effect.
        if let Some(key) = self.nav.auto.as_mut().filter(|k| k.0 == i) {
            key.1 = map(key.1);
        }
        self.fx.editing = None;
        self.changed = true;
    }
    // Effects let go over another channel: copies, or with Alt the effects themselves.
    pub fn drop_fx(&mut self, (i, slot): (usize, Option<usize>), dest: usize, whole: bool) {
        match slot {
            None => self.send_chain(i, dest, whole),
            Some(j) if whole => {
                self.send_slot(i, j, dest);
                self.status = "Effect moved".into();
            }
            Some(j) => self.copy_slot(i, j, dest),
        }
    }
    // A copy of one effect, with its settings, goes behind those of another channel.
    pub fn copy_slot(&mut self, i: usize, j: usize, dest: usize) {
        if i == dest || self.p.channel(dest).is_none() {
            return;
        }
        let Some(x) = self.p.channel_mut(i).and_then(|t| t.inserts.get_mut(j)) else { return };
        if x.path.as_os_str().is_empty() {
            return;
        }
        // The copy starts with what the knobs say right now.
        let failed = x.capture().err();
        let mut fx = x.clone();
        fx.part();
        let list = &mut self.p.channel_mut(dest).unwrap().inserts;
        match list.iter_mut().find(|x| x.path.as_os_str().is_empty()) {
            Some(empty) => *empty = fx,
            None => list.push(fx),
        }
        self.fx.wake = true;
        self.changed = true;
        self.status = failed.unwrap_or_else(|| "Effect copied".into());
    }
    // All effects of a channel take the place of those of another one: copies, or the effects
    // themselves.
    pub fn send_chain(&mut self, i: usize, dest: usize, whole: bool) {
        if i == dest || self.p.channel(dest).is_none() || self.p.channel(i).is_none() {
            return;
        }
        let real = |x: &host::Insert| !x.path.as_os_str().is_empty();
        if !self.p.channel(i).is_some_and(|t| t.inserts.iter().any(real)) {
            return;
        }
        let old = std::mem::take(&mut self.p.channel_mut(dest).unwrap().inserts);
        if self.fx.window.as_ref().is_some_and(|w| old.iter().filter_map(|x| x.live.as_ref()).any(|l| std::sync::Arc::ptr_eq(l, &w.0))) {
            self.fx.window = None;
        }
        self.fx.panels.open.retain(|k| k.0 != dest || k.1 == crate::panels::SYNTH);
        self.nav.auto = self.nav.auto.filter(|k| k.0 != dest || k.1 == crate::panels::SYNTH);
        self.fx.editing = None;
        if whole {
            let n = self.p.channel(i).map_or(0, |t| t.inserts.len());
            for j in 0..n {
                if self.p.channel(i).is_some_and(|t| real(&t.inserts[j])) {
                    self.send_slot(i, j, dest);
                }
            }
            if let Some(t) = self.p.channel_mut(i) {
                t.inserts.clear();
            }
            self.status = "Effects moved".into();
            return;
        }
        // The copies start with what the knobs say right now.
        if let Some(t) = self.p.channel_mut(i) {
            for x in &mut t.inserts {
                if let Err(e) = x.capture() {
                    self.status = e;
                }
            }
        }
        let mut all: Vec<_> = self.p.channel(i).map_or(vec![], |t| t.inserts.iter().filter(|x| real(x)).cloned().collect());
        all.iter_mut().for_each(host::Insert::part);
        self.p.channel_mut(dest).unwrap().inserts = all;
        self.fx.wake = true;
        self.changed = true;
        self.status = "Effects copied".into();
    }
    // Moves an effect to the end of another channel.
    pub fn send_slot(&mut self, i: usize, j: usize, dest: usize) {
        if i == dest || self.p.channel(dest).is_none() {
            return;
        }
        let Some(slot) = self.p.channel_mut(i).and_then(|t| t.inserts.get_mut(j)) else {
            return;
        };
        let fx = std::mem::take(slot);
        let list = &mut self.p.channel_mut(dest).unwrap().inserts;
        match list.iter_mut().find(|x| x.path.as_os_str().is_empty()) {
            Some(empty) => *empty = fx,
            None => list.push(fx),
        }
        self.fx.panels.open.retain(|k| *k != (i, j));
        self.nav.auto = self.nav.auto.filter(|k| (k.0, k.1) != (i, j));
        self.fx.editing = None;
        self.changed = true;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn studio(names: &[(&str, Option<usize>)]) -> Studio {
        let mut s = Studio::new(None);
        s.a = None;
        s.p.tracks = names
            .iter()
            .map(|(name, parent)| {
                let mut t = Track::new(Sound::Keys, 0);
                t.name = name.to_string();
                t.routing.parent = *parent;
                t
            })
            .collect();
        s
    }
    #[test]
    fn all_effects_go_to_another_channel() {
        use crate::native::Kind;
        let mut s = studio(&[("A", None), ("B", None)]);
        let mut fx = Kind::Reverb.insert();
        fx.wet = 0.3;
        s.p.tracks[0].inserts = vec![fx, host::Insert::default(), Kind::Delay.insert()];
        s.p.tracks[1].inserts = vec![Kind::Compressor.insert(), host::Insert::default()];
        let names = |s: &Studio, i: usize| s.p.channel(i).unwrap().inserts.iter().map(|x| x.name.clone()).collect::<Vec<_>>();
        let [r, d] = [Kind::Reverb, Kind::Delay].map(|k| k.insert().name);
        s.send_chain(0, 1, false);
        // Nothing of the old ones is left.
        assert_eq!(names(&s, 1), [r.clone(), d.clone()]);
        assert_eq!((names(&s, 0).len(), s.p.tracks[1].inserts[0].wet, s.changed), (3, 0.3, true));
        // The copies have pictures of their own.
        assert!(!std::sync::Arc::ptr_eq(&s.p.tracks[0].inserts[0].scope, &s.p.tracks[1].inserts[0].scope));
        s.send_chain(1, usize::MAX, true);
        let bus = names(&s, usize::MAX);
        assert!(s.p.tracks[1].inserts.is_empty() && bus == [r, d]);
        s.send_chain(0, 0, false);
        assert_eq!(names(&s, 0).len(), 3);
    }
    // The hand on the FX button of one channel, let go over another one.
    #[test]
    fn the_fx_button_is_dragged() {
        for alt in [false, true] {
            let mut s = studio(&[("A", None), ("B", None)]);
            s.p.bus.inserts.clear();
            s.p.tracks[0].inserts = vec![crate::native::Kind::Reverb.insert(), crate::native::Kind::Delay.insert()];
            let ctx = Context::default();
            let mut time = 0.;
            let mut show = |s: &mut Studio, events: Vec<Event>| {
                time += 0.05;
                let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1400., 420.)));
                let modifiers = Modifiers { alt, ..Default::default() };
                let out = ctx.run(RawInput { screen_rect, time: Some(time), events, modifiers, ..Default::default() }, |ctx| {
                    CentralPanel::default().show(ctx, |ui| s.console(ui));
                    s.carry(ctx);
                });
                out.shapes.into_iter().filter_map(|c| if let Shape::Text(t) = c.shape { Some((t.galley.text().to_owned(), t.visual_bounding_rect().center())) } else { None }).collect::<Vec<_>>()
            };
            show(&mut s, vec![]);
            let all = show(&mut s, vec![]);
            // The master, A and B.
            let fx: Vec<Pos2> = all.iter().filter(|t| t.0 == "FX").map(|t| t.1).collect();
            assert_eq!(fx.len(), 3, "{all:?}");
            let press = |pos: Pos2, pressed: bool| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers { alt, ..Default::default() } };
            show(&mut s, vec![Event::PointerMoved(fx[1])]);
            show(&mut s, vec![press(fx[1], true)]);
            show(&mut s, vec![Event::PointerMoved(fx[1] + vec2(20., 0.))]);
            show(&mut s, vec![Event::PointerMoved(fx[2])]);
            let all = show(&mut s, vec![]);
            assert!(all.iter().any(|t| t.0.contains("FX  ·  A  ·  2")), "{all:?}");
            show(&mut s, vec![press(fx[2], false)]);
            show(&mut s, vec![]);
            let count = [0, 1].map(|i| s.p.tracks[i].inserts.len());
            assert_eq!(count, if alt { [0, 2] } else { [2, 2] });
            assert!(!s.p.tracks[0].bypass && !s.p.tracks[1].bypass, "a drag is no click");
        }
    }
    // One effect of the Inserter, let go over a channel of the Mixer and over a track of the Playlist.
    #[test]
    fn one_effect_is_dragged_to_another_track() {
        for (alt, mixer) in [(false, true), (true, true), (false, false), (true, false)] {
            let mut s = studio(&[("Aa", None), ("Bb", None)]);
            s.p.bus.inserts.clear();
            let mut fx = crate::native::Kind::Delay.insert();
            fx.wet = 0.3;
            let name = fx.name.clone();
            s.p.tracks[0].inserts = vec![crate::native::Kind::Reverb.insert(), fx];
            s.p.tracks[1].inserts = vec![crate::native::Kind::Compressor.insert()];
            s.select(0);
            let ctx = Context::default();
            let mut time = 0.;
            let modifiers = Modifiers { alt, ..Default::default() };
            let mut show = |s: &mut Studio, events: Vec<Event>| {
                time += 0.05;
                let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1500., 460.)));
                let out = ctx.run(RawInput { screen_rect, time: Some(time), events, modifiers, ..Default::default() }, |ctx| {
                    // The Mixer has the Inserter beside its channels.
                    if !mixer {
                        SidePanel::right("fx").exact_width(300.).show(ctx, |ui| s.slots(ui, 280.));
                    }
                    CentralPanel::default().show(ctx, |ui| if mixer { s.console(ui) } else { s.playlist(ui) });
                    s.carry(ctx);
                });
                out.shapes.into_iter().filter_map(|c| if let Shape::Text(t) = c.shape { Some((t.galley.text().to_owned(), t.visual_bounding_rect().center())) } else { None }).collect::<Vec<_>>()
            };
            show(&mut s, vec![]);
            let all = show(&mut s, vec![]);
            let at = |want: &str, side: bool| all.iter().find(|t| t.0.contains(want) && (t.1.x > 900.) == side).unwrap_or_else(|| panic!("{want} {all:?}")).1;
            let (from, to) = (at(&name, true), at("Bb", false));
            let press = |pos: Pos2, pressed: bool| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers };
            show(&mut s, vec![Event::PointerMoved(from)]);
            // The hint finds its place.
            (0..3).for_each(|_| drop(show(&mut s, vec![])));
            show(&mut s, vec![press(from, true)]);
            show(&mut s, vec![Event::PointerMoved(from - vec2(20., 0.))]);
            show(&mut s, vec![Event::PointerMoved(to)]);
            let sign = if alt { egui_phosphor::regular::ARROW_RIGHT } else { egui_phosphor::regular::COPY };
            let held = show(&mut s, vec![]);
            assert!(held.iter().any(|t| t.0 == format!("{sign}  {name}")), "{held:?}");
            show(&mut s, vec![press(to, false)]);
            show(&mut s, vec![]);
            show(&mut s, vec![]);
            let count = [0, 1].map(|i| s.p.tracks[i].inserts.iter().filter(|x| !x.path.as_os_str().is_empty()).count());
            assert_eq!(count, if alt { [1, 2] } else { [2, 2] }, "alt {alt} mixer {mixer}");
            let new = &s.p.tracks[1].inserts[1];
            assert_eq!((&new.name, new.wet, s.p.tracks.len()), (&name, 0.3, 2));
            if !alt {
                assert!(!std::sync::Arc::ptr_eq(&s.p.tracks[0].inserts[1].scope, &new.scope));
            }
        }
    }
    // The wheel over the channels goes along the Mixer, also over a fader, and changes no volume.
    #[test]
    fn the_wheel_moves_the_mixer_sideways() {
        let names: Vec<String> = (0..30).map(|i| format!("T{i}")).collect();
        let list: Vec<_> = names.iter().map(|n| (n.as_str(), None)).collect();
        for (count, moves) in [(30, true), (3, false)] {
            let mut s = studio(&list[..count]);
            s.p.bus.inserts.clear();
            s.select(0);
            let ctx = Context::default();
            let mut time = 0.;
            let mut show = |s: &mut Studio, events: Vec<Event>| {
                time += 0.05;
                let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1500., 460.)));
                let out = ctx.run(RawInput { screen_rect, time: Some(time), events, ..Default::default() }, |ctx| {
                    CentralPanel::default().show(ctx, |ui| s.console(ui));
                    crate::navigation::rest_wheel(ctx);
                });
                let place = |c: egui::epaint::ClippedShape| if let Shape::Text(t) = c.shape { Some((t.galley.text().to_owned(), t.visual_bounding_rect().center())) } else { None };
                out.shapes.into_iter().filter_map(place).collect::<Vec<_>>()
            };
            let find = |all: &[(String, Pos2)], name: &str| all.iter().find(|t| t.0 == name).map(|t| t.1);
            show(&mut s, vec![]);
            let before = find(&show(&mut s, vec![]), "T2").unwrap();
            let gains: Vec<(f32, f32)> = s.p.tracks.iter().map(|t| (t.level, t.pan)).collect();
            let spin = |y: f32| Event::MouseWheel { unit: MouseWheelUnit::Line, delta: vec2(0., y), modifiers: Modifiers::default() };
            // Over every height of a channel, so also over its fader and its pan.
            for k in 1..12 {
                show(&mut s, vec![Event::PointerMoved(pos2(before.x, 30. * k as f32))]);
                show(&mut s, vec![spin(-1.)]);
            }
            (0..20).for_each(|_| drop(show(&mut s, vec![])));
            let now = find(&show(&mut s, vec![]), "T2");
            if moves {
                assert!(now.is_none_or(|p| p.x < before.x - 100. && (p.y - before.y).abs() < 1.), "{before:?} {now:?}");
                assert_eq!(gains, s.p.tracks.iter().map(|t| (t.level, t.pan)).collect::<Vec<_>>());
                (0..60).for_each(|_| drop(show(&mut s, vec![spin(3.)])));
                (0..20).for_each(|_| drop(show(&mut s, vec![])));
                let back = find(&show(&mut s, vec![]), "T2").unwrap();
                assert!((back.x - before.x).abs() < 1., "{before:?} {back:?}");
            } else {
                assert_eq!(now, Some(before));
            }
        }
    }
    #[test]
    fn copied_clips_follow_their_track() {
        let mut s = studio(&[("A", None), ("B", None), ("C", None)]);
        let clip = |t: &Track| t.clips[0].clone();
        s.nav.copy = vec![(0, clip(&s.p.tracks[0]), vec![]), (2, clip(&s.p.tracks[2]), vec![])];
        s.place_track(0, Spot::After(2));
        assert_eq!(s.nav.copy.iter().map(|c| c.0).collect::<Vec<_>>(), [1, 2]);
        s.drop_track(1);
        assert!(s.nav.copy[0].1.pat == usize::MAX && s.nav.copy[1].1.pat == 0);
    }
    fn names(s: &Studio) -> String {
        s.p.rows(&Default::default())
            .iter()
            .map(|(i, d)| format!("{}{}", ">".repeat(*d), s.p.tracks[*i].name))
            .collect::<Vec<_>>()
            .join(" ")
    }
    #[test]
    fn dragging_tracks_moves_and_nests_them() {
        let mut s = studio(&[("A", None), ("B", None), ("C", None), ("c", Some(2))]);
        s.p.tracks[0].routing.sends.push((3, 0.5, false));
        s.nav.folded = [2].into();
        s.place_track(0, Spot::After(2)).unwrap();
        assert_eq!(names(&s), "B C >c A");
        assert_eq!(s.p.tracks[s.sel].name, "A");
        let c = s.p.tracks.iter().position(|t| t.name == "c").unwrap();
        assert_eq!(s.p.tracks[s.sel].routing.sends[0].0, c);
        let group = s.p.tracks.iter().position(|t| t.name == "C").unwrap();
        assert!(s.nav.folded.contains(&group));

        // Dropped in the middle of another one: it becomes a child.
        let (b, a) = (0, s.sel);
        assert_eq!(s.p.spot(b, a, 0.5), Some(Spot::Into(a)));
        s.place_track(b, Spot::Into(a)).unwrap();
        assert_eq!(names(&s), "C >c A >B");
        // A group never goes inside another track.
        let (group, a) = (0, s.p.tracks.iter().position(|t| t.name == "A").unwrap());
        assert_ne!(s.p.spot(group, a, 0.5), Some(Spot::Into(a)));
        assert!(s.place_track(group, Spot::Into(a)).is_none());
        // And a child leaves by being dropped next to a main track.
        let b = s.p.tracks.iter().position(|t| t.name == "B").unwrap();
        s.place_track(b, Spot::Before(0)).unwrap();
        assert_eq!(names(&s), "B C >c A");
        let a = s.p.tracks.iter().position(|t| t.name == "A").unwrap();
        s.reorder(a, -1);
        assert_eq!(names(&s), "B A C >c");
    }
    #[test]
    fn dragging_effects_changes_their_order() {
        let mut s = studio(&[("A", None), ("B", None)]);
        for k in [0, 1, 2] {
            let fx = crate::native::EFFECTS[k].insert();
            s.p.tracks[0].inserts.push(fx);
        }
        let list = |s: &Studio, i: usize| {
            let on = s.p.tracks[i].inserts.iter().filter(|x| !x.path.as_os_str().is_empty());
            on.map(|x| x.name.clone()).collect::<Vec<_>>()
        };
        let old = list(&s, 0);
        s.fx.panels.open.push((0, 0));
        s.nav.auto = Some((0, 0, 5));
        s.place_slot(0, 0, 3);
        assert_eq!(s.nav.auto, Some((0, 2, 5)));
        assert_eq!(list(&s, 0), [&old[1], &old[2], &old[0]].map(|x| x.clone()));
        assert!(s.fx.panels.open.contains(&(0, 2)));
        s.send_slot(0, 0, 1);
        assert_eq!(list(&s, 1), [old[1].clone()]);
        assert_eq!(list(&s, 0).len(), 2);
    }
}
#[test]
fn the_mixer_has_tracks_of_its_own() {
    let mut s = Studio::new(None);
    s.p = Project::blank();
    for name in ["Lead", "Double"] {
        s.push(Track::sample(name.into(), vec![[0.1; 2]; 48000], 48000, s.p.bpm, 0.));
    }
    let shown = |s: &Studio| s.p.rows(&Default::default()).iter().map(|r| r.0).collect::<Vec<_>>();
    s.bus_track();
    s.empty_track();
    assert_eq!(shown(&s), [0, 1, 3], "the bus has no row");
    // An empty track that gets a send turns into one. A sidechain changes nothing.
    assert!(s.p.route(0, 3, 2) && s.p.make_bus(3));
    assert_eq!(shown(&s), [0, 1]);
    // Voices inside a bus stay in the Playlist, on the first level.
    assert!(s.p.route(0, 2, 1) && s.p.route(1, 2, 1));
    assert!(s.p.rows(&[2].into()).iter().all(|r| r.1 == 0) && shown(&s) == [0, 1]);
    // Saved and opened again, and also from a file without the mark.
    let file = std::env::temp_dir().join(format!("rustle-bus-{}.rustle", std::process::id()));
    s.p.save(&file).unwrap();
    let back = Project::load(&file).unwrap();
    assert_eq!(back.tracks.iter().map(|t| t.bus).collect::<Vec<_>>(), [None, None, Some(true), Some(true)]);
    assert!(back.tracks.iter().all(|t| t.native.lanes.is_empty()));
    s.p.tracks[3].bus = None;
    s.p.tracks[2].bus = Some(false);
    s.p.save(&file).unwrap();
    let back = Project::load(&file).unwrap();
    assert_eq!((back.tracks[2].bus, back.tracks[3].bus), (Some(false), Some(true)));
    std::fs::remove_file(&file).unwrap();
    // Moving steps over what is not shown, and the sound goes through the bus as before.
    s.p.tracks[2].bus = Some(true);
    assert_eq!(s.p.stage(2), Some(false));
    assert_eq!(s.p.stage(0), None, "a track with clips is always shown");
    s.track_command(2, crate::editors::TrackCommand::Stage(true));
    assert!(shown(&s).contains(&2));
    // Content brings a track back by itself.
    s.p.tracks[3].bus = Some(true);
    let clip = s.p.tracks[0].clips[0].clone();
    s.p.tracks[3].clips.push(clip);
    assert!(shown(&s).contains(&3));
}
