// Moving tracks and effects by dragging them.
use super::*;
use crate::ui::PAL;
use egui::*;

// What is being dragged: a track, or an effect slot of a channel.
pub struct TrackDrag(pub usize);
pub struct SlotDrag(pub usize, pub usize);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spot {
    Before(usize),
    After(usize),
    Into(usize),
}
pub fn dragged<T: Send + Sync + 'static>(ctx: &Context) -> Option<std::sync::Arc<T>> {
    DragAndDrop::payload::<T>(ctx)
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
        let nav = &mut self.nav;
        nav.folded = nav.folded.iter().filter_map(|&i| map(i)).collect();
        nav.selected = nav
            .selected
            .iter()
            .filter_map(|&(i, j)| Some((map(i)?, j)))
            .collect();
        self.fx.touched = None;
        nav.auto = nav.auto.and_then(|(i, j, id)| Some((map(i)?, j, id)));
        nav.reveal = None;
        nav.gesture = None;
        nav.drag_home = None;
        nav.dest = None;
        nav.moving = None;
        self.pitch_editor = self.pitch_editor.take().and_then(|mut p| {
            p.track = map(p.track)?;
            Some(p)
        });
        self.recording_lane = map(self.recording_lane).unwrap_or(0);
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
        // The next track on the same level, not a hidden subtrack.
        let Some(t) = self.p.tracks.get(i) else { return };
        let level = t.routing.parent;
        let same = |k: &usize| self.p.tracks[*k].routing.parent == level;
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
                ghost(ctx, &t.name, PAL[t.color]);
            }
        } else if let Some(d) = dragged::<SlotDrag>(ctx) {
            let slot = self.p.channel(d.0).and_then(|t| t.inserts.get(d.1));
            if let Some(s) = slot {
                ghost(ctx, &s.name, self.accent());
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
        self.fx.editing = None;
        self.changed = true;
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
        s.place_slot(0, 0, 3);
        assert_eq!(list(&s, 0), [&old[1], &old[2], &old[0]].map(|x| x.clone()));
        assert!(s.fx.panels.open.contains(&(0, 2)));
        s.send_slot(0, 0, 1);
        assert_eq!(list(&s, 1), [old[1].clone()]);
        assert_eq!(list(&s, 0).len(), 2);
    }
}
