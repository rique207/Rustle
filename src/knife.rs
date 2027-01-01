// The Slice tool. A click splits a clip, and a drag takes out the part under it. Both stay
// inside the clip where they start, and show what will happen before it does.
use super::*;
use egui::*;
use egui_phosphor::regular as icon;

// What the tool would do now: the clip, and one place or a range inside it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Mark {
    pub clip: (usize, usize),
    pub from: f32,
    pub to: Option<f32>,
}
const SHORT: f32 = 0.001;

fn round(x: f32, grid: f32, free: bool) -> f32 {
    if free {
        x
    } else {
        (x / grid).round() * grid
    }
}
// The nearest line of the grid, or the exact place where a clip is too short to hold one.
pub fn place(c: &Clip, x: f32, grid: f32, free: bool) -> f32 {
    let (a, b) = (c.at + SHORT, c.at + c.len - SHORT);
    let inside = |v: f32| v > a && v < b;
    let near = round(x, grid, free);
    if inside(near) {
        return near;
    }
    let other = if near <= a { near + grid } else { near - grid };
    if inside(other) && (other - x).abs() <= grid {
        other
    } else {
        x.clamp(a, b.max(a))
    }
}
pub fn range(c: &Clip, x: f32, y: f32, grid: f32, free: bool) -> (f32, f32) {
    let end = c.at + c.len;
    let pair = |free: bool| {
        let (a, b) = (round(x.min(y), grid, free), round(x.max(y), grid, free));
        (a.clamp(c.at, end), b.clamp(c.at, end))
    };
    let (a, b) = pair(free);
    if b - a > SHORT {
        (a, b)
    } else {
        pair(true)
    }
}
// What is left of a clip without this range. An empty range only splits it.
fn without(c: &Clip, a: f32, b: f32) -> Vec<Clip> {
    let end = c.at + c.len;
    let mut out = vec![];
    if a - c.at > SHORT {
        let mut l = c.clone();
        l.len = a - c.at;
        l.out = 0.;
        l.fade = l.fade.min(l.len);
        out.push(l);
    }
    if end - b > SHORT {
        let mut r = c.clone();
        r.at = b;
        r.offset += b - c.at;
        r.len = end - b;
        r.fade = 0.;
        r.out = r.out.min(r.len);
        out.push(r);
    }
    out
}
impl Studio {
    pub fn slice(&mut self, m: Mark) {
        let (i, j) = m.clip;
        let Some(t) = self.p.tracks.get_mut(i).filter(|t| j < t.clips.len()) else {
            return;
        };
        let mut parts = without(&t.clips[j], m.from, m.to.unwrap_or(m.from)).into_iter();
        match parts.next() {
            Some(first) => {
                t.clips[j] = first;
                t.clips.extend(parts);
                self.clip = Some(j);
            }
            None => {
                t.clips.remove(j);
                self.clip = None;
            }
        }
        self.status = if m.to.is_some() { "Part cut out  ·  Ctrl Z to undo" } else { "Clip split" }.into();
        self.changed = true;
    }
}
fn label(p: &Painter, at: Pos2, within: Rect, text: String, fill: Color32) {
    let g = p.layout_no_wrap(text, FontId::proportional(12.), Color32::WHITE);
    let size = g.size() + vec2(14., 6.);
    let x = (at.x - size.x * 0.5).clamp(within.left(), (within.right() - size.x).max(within.left()));
    let r = Rect::from_min_size(pos2(x, at.y), size);
    p.rect_filled(r, 6, fill);
    p.galley(r.min + vec2(7., 3.), g, Color32::WHITE);
}
// `r` is the clip on the screen and `x` turns a time into a position.
pub fn draw(p: &Painter, r: Rect, m: Mark, x: impl Fn(f32) -> f32, seconds: f32, ac: Color32) {
    let seen = r.intersect(p.clip_rect());
    if !seen.is_positive() {
        return;
    }
    let line = |at: f32| {
        p.vline(at, r.y_range(), (4., Color32::from_black_alpha(120)));
        p.vline(at, r.y_range(), (1.8, Color32::WHITE));
    };
    let bar = |v: f32| format!("{}.{}", (v / 16.) as usize + 1, (v % 16. / 4.) as usize + 1);
    let Some(to) = m.to else {
        let at = x(m.from);
        // The two clips that a click makes.
        for part in [
            Rect::from_min_max(r.min, pos2(at - 2., r.bottom())),
            Rect::from_min_max(pos2(at + 2., r.top()), r.max),
        ] {
            if part.width() > 2. {
                p.rect_stroke(part, 3, (1.4, ac), StrokeKind::Inside);
            }
        }
        line(at);
        label(p, pos2(at, r.top() + 3.), seen, format!("{}  {}", icon::SCISSORS, bar(m.from)), Color32::from_black_alpha(215));
        return;
    };
    let red = crate::ui::rgb(224, 72, 84);
    let part = Rect::from_min_max(pos2(x(m.from), r.top()), pos2(x(to), r.bottom()));
    p.rect_filled(part, 0, Color32::from_black_alpha(110));
    p.rect_filled(part, 0, red.gamma_multiply(0.38));
    let lined = p.with_clip_rect(part.intersect(p.clip_rect()));
    let mut k = part.left() - part.height();
    while k < part.right() {
        lined.line_segment([pos2(k, part.bottom()), pos2(k + part.height(), part.top())], (1., red.gamma_multiply(0.55)));
        k += 9.;
    }
    line(part.left());
    line(part.right());
    let text = format!("{}  Cut {:.2} s", icon::SCISSORS, (to - m.from) * seconds);
    label(p, pos2(part.center().x, r.top() + 3.), seen, text, red);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn studio() -> Studio {
        let mut s = Studio::new(None);
        s.a = None;
        let mut t = Track::sample("Voice".into(), vec![[0.5; 2]; 48000 * 4], 48000, 120., 8.);
        (t.clips[0].fade, t.clips[0].out) = (1., 2.);
        s.p.tracks = vec![t];
        s
    }
    fn parts(s: &Studio) -> Vec<[f32; 3]> {
        let mut all: Vec<_> = s.p.tracks[0].clips.iter().map(|c| [c.at, c.len, c.offset]).collect();
        all.sort_by(|a, b| a[0].total_cmp(&b[0]));
        all
    }
    #[test]
    fn slices_stay_inside_their_clip() {
        // The clip goes from 8 to 40.
        let mut s = studio();
        s.slice(Mark { clip: (0, 0), from: 16., to: None });
        assert_eq!(parts(&s), [[8., 8., 0.], [16., 24., 8.]]);
        let c = &s.p.tracks[0].clips;
        assert_eq!((c[0].fade, c[0].out, c[1].fade, c[1].out), (1., 0., 0., 2.));

        let mut s = studio();
        let c = s.p.tracks[0].clips[0].clone();
        let (a, b) = range(&c, 22.3, 15.8, 4., false);
        assert_eq!((a, b), (16., 24.));
        s.slice(Mark { clip: (0, 0), from: a, to: Some(b) });
        assert_eq!(parts(&s), [[8., 8., 0.], [24., 16., 16.]]);
        // Far outside is the end of the clip, and over everything nothing is left.
        assert_eq!(range(&c, 30., 900., 1., false), (30., 40.));
        assert_eq!(range(&c, 12., -50., 1., true), (8., 12.));
        let mut s = studio();
        s.slice(Mark { clip: (0, 0), from: 8., to: Some(40.) });
        assert!(s.p.tracks[0].clips.is_empty());
        // A short drag between two lines of the grid still takes what it shows.
        assert_eq!(range(&c, 20.5, 21.25, 16., false), (20.5, 21.25));
    }
    #[test]
    fn a_split_always_finds_a_place() {
        let c = Clip::new(8., 32., 0);
        assert_eq!(place(&c, 17., 4., false), 16.);
        assert_eq!(place(&c, 8.2, 4., false), 12.);
        assert_eq!(place(&c, 39.9, 4., false), 36.);
        assert_eq!(place(&c, 17.3, 4., true), 17.3);
        let short = Clip::new(5., 1., 0);
        assert_eq!(place(&short, 5.4, 16., false), 5.4);
    }
    // The same with a mouse in the Playlist.
    #[test]
    fn the_slice_tool_follows_the_mouse() {
        let mut s = studio();
        (s.p.bars, s.p.bpm) = (4, 120.);
        s.p.tracks.push(s.p.tracks[0].clone());
        (s.tool, s.grid) = (1, 4.);
        let ctx = Context::default();
        let frame = |s: &mut Studio, events: Vec<Event>| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 400.))),
                events,
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                CentralPanel::default().show(ctx, |ui| s.playlist(ui));
            });
            let mut text = vec![];
            fn walk(s: &Shape, out: &mut Vec<(String, Pos2)>) {
                match s {
                    Shape::Text(t) => out.push((t.galley.text().into(), t.pos)),
                    Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                    _ => {}
                }
            }
            out.shapes.iter().for_each(|s| walk(&s.shape, &mut text));
            text
        };
        let knife = |t: &[(String, Pos2)]| t.iter().find(|t| t.0.starts_with(icon::SCISSORS) && t.0.len() > 4).cloned();
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        frame(&mut s, vec![]);
        // Find the clip by where the tool says that it would cut.
        let y = 110.;
        let at = |s: &mut Studio, want: &str| {
            (200..1270).step_by(4).map(|x| pos2(x as f32, y)).find(|p| {
                let t = frame(s, vec![Event::PointerMoved(*p)]);
                knife(&t).is_some_and(|k| k.0.ends_with(want))
            })
        };
        let (a, b) = (at(&mut s, " 2.1").unwrap(), at(&mut s, " 2.3").unwrap());
        assert!(s.p.tracks[0].clips.len() == 1 && !s.changed);
        // Only a click splits.
        frame(&mut s, vec![Event::PointerMoved(a), button(a, true)]);
        assert_eq!(s.p.tracks[0].clips.len(), 1);
        frame(&mut s, vec![button(a, false)]);
        assert_eq!(parts(&s), [[8., 8., 0.], [16., 24., 8.]]);
        // A drag to the other track and back out of the clip stays in this clip.
        let far = pos2(1275., y + 90.);
        frame(&mut s, vec![Event::PointerMoved(b), button(b, true)]);
        let t = frame(&mut s, vec![Event::PointerMoved(far)]);
        assert!(knife(&t).unwrap().0.contains("Cut 2.00 s"), "{:?}", knife(&t));
        assert_eq!(s.p.tracks[0].clips.len(), 2);
        frame(&mut s, vec![button(far, false)]);
        assert_eq!(parts(&s), [[8., 8., 0.], [16., 8., 8.]]);
        assert_eq!(s.p.tracks[1].clips.len(), 1);
        // Escape changes nothing.
        frame(&mut s, vec![Event::PointerMoved(a), button(a, true)]);
        let escape = Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
        frame(&mut s, vec![Event::PointerMoved(b), escape]);
        frame(&mut s, vec![button(b, false)]);
        assert_eq!(s.p.tracks[0].clips.len(), 2);
    }
}
