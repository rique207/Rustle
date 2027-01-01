// What is seen of the others: their cursors, what they selected, and the window for inviting.
use super::net::{Person, Place};
use crate::{
    dialogs::Sheet,
    export::toggle,
    launch::main_button,
    ui::StudioButton,
    Studio,
};
use eframe::egui::{self, *};
use egui_phosphor::regular as icon;

const COLORS: [Color32; 8] = [
    Color32::from_rgb(255, 146, 43),
    Color32::from_rgb(64, 214, 122),
    Color32::from_rgb(255, 82, 96),
    Color32::from_rgb(66, 165, 255),
    Color32::from_rgb(196, 112, 255),
    Color32::from_rgb(255, 212, 59),
    Color32::from_rgb(38, 217, 217),
    Color32::from_rgb(255, 120, 200),
];
pub fn color(p: &Person) -> Color32 {
    COLORS[p.color as usize % 8]
}
// A lighter plate around what belongs together.
fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let fill = ui.visuals().text_color().gamma_multiply(0.045);
    egui::Frame::new().fill(fill).corner_radius(10).inner_margin(12.).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        add(ui)
    });
}
pub fn called(p: &Person) -> String {
    if !p.name.is_empty() {
        p.name.clone()
    } else if p.id == 0 {
        "Host".into()
    } else {
        format!("Friend {}", p.id)
    }
}
// Another person, as they are seen here.
#[derive(Default)]
pub struct Seen {
    pub at: Place,
    // Their pointer on this screen. One for the whole window, so that it glides from
    // the Playlist to the Mixer instead of jumping.
    shown: Pos2,
    // Where it should be. Nothing while that place is not to be seen here.
    target: Option<Pos2>,
    there: f32,
    time: f64,
    moved: bool,
}
impl Seen {
    pub fn go(&mut self, at: Place) {
        self.moved |= (at.x, at.y, at.view) != (self.at.x, self.at.y, self.at.view);
        self.at = at;
    }
    #[cfg(test)]
    pub fn aim(&mut self, to: Option<Pos2>) {
        self.target = to;
    }
    // Where the pointer is now, and how well it is seen.
    pub fn glide(&mut self, now: f64, dt: f32) -> (Pos2, f32, bool) {
        if std::mem::take(&mut self.moved) || self.time == 0. {
            self.time = now;
        }
        let target = self.target.take();
        if let Some(to) = target {
            if self.there < 0.02 {
                // It was not to be seen, so there is nothing to glide from.
                self.shown = to;
            }
            self.shown += (to - self.shown) * (1. - (-dt * 18.).exp());
        }
        let rest = target.map_or(0., |to| to.distance(self.shown));
        let goal = target.is_some() as u8 as f32;
        self.there += (goal - self.there) * (1. - (-dt * 12.).exp());
        let age = (now - self.time) as f32;
        let busy = rest > 0.3 || (goal - self.there).abs() > 0.02 || age < 0.3;
        (self.shown, self.there * (1. - ((age - 20.) / 2.).clamp(0., 0.65)), busy)
    }
}

// Where the Playlist put everything in this frame.
#[derive(Default)]
pub struct Sight {
    pub mixer: Vec<(u64, Rect)>,
}
pub struct Lanes {
    pub all: Rect,
    // The first step and the width of one.
    pub start: f32,
    pub step: f32,
    pub body: Rect,
    // Top of each track by its number, and the height of a row.
    pub tops: Vec<f32>,
    pub row: f32,
}
// What somebody does, next to their name.
#[derive(Clone, Copy, PartialEq)]
enum Sign {
    None,
    Playing,
    Recording,
}
fn pointer(p: &Painter, at: Pos2, c: Color32, name: &str, fade: f32, sign: Sign) {
    let shape = [vec2(0., 0.), vec2(0., 17.), vec2(4.4, 13.2), vec2(7.6, 20.), vec2(10.6, 18.6), vec2(7.5, 12.), vec2(13., 11.6)];
    let pts: Vec<Pos2> = shape.iter().map(|v| at + *v).collect();
    let c = c.gamma_multiply(fade);
    let black = Color32::from_rgb(12, 12, 14).gamma_multiply(fade);
    // The outline is not convex, so it is filled in two parts.
    p.add(Shape::convex_polygon(vec![pts[0], pts[1], pts[2], pts[5], pts[6]], black, Stroke::NONE));
    p.add(Shape::convex_polygon(vec![pts[2], pts[3], pts[4], pts[5]], black, Stroke::NONE));
    p.add(Shape::closed_line(pts, Stroke::new(1.8, c)));
    tag(p, at + vec2(13., 18.), c, name, fade, sign);
}
fn tag(p: &Painter, at: Pos2, c: Color32, name: &str, fade: f32, sign: Sign) {
    let text = p.layout_no_wrap(crate::lang::own(name), FontId::proportional(11.5), Color32::WHITE.gamma_multiply(fade));
    let dot = match sign {
        Sign::None => 0.,
        Sign::Playing => 14.,
        Sign::Recording => 11.,
    };
    let r = Rect::from_min_size(at, text.size() + vec2(12. + dot, 4.));
    p.rect(r, 6, Color32::from_rgb(12, 12, 14).gamma_multiply(fade), Stroke::new(1.5, c), StrokeKind::Inside);
    match sign {
        Sign::None => {}
        Sign::Playing => {
            p.text(r.left_center() + vec2(12., 0.), Align2::CENTER_CENTER, icon::HEADPHONES, FontId::proportional(13.), c);
        }
        Sign::Recording => {
            p.circle_filled(r.left_center() + vec2(9., 0.), 3.5, Color32::from_rgb(255, 64, 64).gamma_multiply(fade));
        }
    }
    p.galley(r.min + vec2(6. + dot, 2.), text, Color32::WHITE);
}
// The box somebody is drawing around things.
fn lasso(p: &Painter, who: (u32, bool), now: Option<(Pos2, Pos2)>, c: Color32) {
    let now = now.map(|(a, b)| Rect::from_two_pos(a, b));
    if let Some((r, k)) = crate::dialogs::lasso(p.ctx(), Id::new(who), now) {
        p.rect(r, 2, c.gamma_multiply(0.14 * k), Stroke::new(1.5, c.gamma_multiply(k)), StrokeKind::Inside);
    }
}
fn frame(p: &Painter, r: Rect, c: Color32) {
    p.rect(r, 5, c.gamma_multiply(0.10), Stroke::new(2., c), StrokeKind::Inside);
}
impl Studio {
    fn co_people(&self) -> Vec<(Person, Color32, String)> {
        self.co.others().map(|p| (p.clone(), color(p), called(p))).collect()
    }
    pub fn co_lanes(&mut self, ui: &Ui, l: Lanes) {
        if !self.co.live() {
            return;
        }
        let mouse = ui.input(|i| i.pointer.hover_pos()).filter(|m| l.all.contains(*m) && ui.rect_contains_pointer(l.all));
        let begun = self.nav.marquee;
        // While a box is drawn the mouse may leave, and the box goes on along the edge.
        let mouse = if begun.is_some() { ui.input(|i| i.pointer.latest_pos()).map(|m| l.body.clamp(m)) } else { mouse };
        // The row at a height, and where it begins.
        let row = |y: f32| {
            let i = (0..l.tops.len()).filter(|&i| l.tops[i] <= y && l.tops[i] > -50000.).max_by(|a, b| l.tops[*a].total_cmp(&l.tops[*b]));
            i.map_or((0, l.body.top()), |i| (self.p.tracks[i].id, l.tops[i]))
        };
        if let Some(m) = mouse {
            let (track, top) = row(m.y);
            let corner = begun.map(|b| {
                let (track, top) = row(b.y);
                (track, (b.x - l.start) / l.step, (b.y - top) / l.row)
            });
            let head = m.x < l.body.left();
            let x = if head { m.x - l.all.left() } else { (m.x - l.start) / l.step };
            self.co.mine = Place { view: 1 + head as u8, track, x, y: (m.y - top) / l.row, corner, ..Default::default() };
        }
        let (all, body) = (ui.painter_at(l.all), ui.painter_at(l.body));
        let top = |s: &Self, t: u64| s.p.tracks.iter().position(|x| x.id == t).and_then(|i| l.tops.get(i)).copied().filter(|y| *y > -50000.);
        self.co_tapes(ui, &l);
        for (who, c, name) in self.co_people() {
            let Some(seen) = self.co.places.get(&who.id) else { continue };
            if let Some(y) = top(self, seen.at.chosen) {
                all.rect_filled(Rect::from_min_size(pos2(l.all.left(), y + 2.), vec2(3., l.row - 5.)), 2, c);
            }
            let mut first = true;
            for (t, clip) in &seen.at.clips {
                let Some(i) = self.p.tracks.iter().position(|x| x.id == *t) else { continue };
                let Some(j) = self.co.names.0.get(t).and_then(|n| n.clips.iter().position(|x| x == clip)) else { continue };
                let (Some(k), Some(y)) = (self.p.tracks[i].clips.get(j), top(self, *t)) else { continue };
                let r = Rect::from_min_size(pos2(l.start + k.at * l.step, y + 1.), vec2((k.len * l.step).max(4.), l.row - 3.));
                if r.intersects(l.body) {
                    frame(&body, r, c);
                    // The pointer has the name already when it is there.
                    let busy = top(self, seen.at.track) == Some(y) && (k.at..k.at + k.len).contains(&seen.at.x);
                    if std::mem::take(&mut first) && !busy {
                        tag(&body, pos2(r.left().max(l.body.left()) + 4., r.bottom() - 22.), c, &name, 1., Sign::None);
                    }
                }
            }
        }
        for (who, c, _) in self.co_people() {
            let high = |t: u64| if t == 0 { l.body.top() } else { top(self, t).unwrap_or(-1e6) };
            let y = self.co.places.get(&who.id).map(|s| high(s.at.track));
            let from = self.co.places.get(&who.id).and_then(|s| s.at.corner).map(|(t, x, y)| pos2(l.start + x * l.step, high(t) + y * l.row)).filter(|p| p.y > -5e5);
            let (Some(seen), Some(y)) = (self.co.places.get_mut(&who.id), y) else { continue };
            if !matches!(seen.at.view, 1 | 2) {
                lasso(&body, (who.id, false), None, c);
                continue;
            }
            let x = if seen.at.view == 2 { l.all.left() + seen.at.x } else { l.start + seen.at.x * l.step };
            let to = pos2(x, y + seen.at.y * l.row);
            let area = if seen.at.view == 2 { l.all } else { l.body };
            seen.target = area.expand(2.).contains(to).then_some(to);
            let end = if seen.target.is_some() && seen.there > 0.5 { seen.shown } else { to };
            lasso(&body, (who.id, false), from.filter(|_| seen.at.view == 1).map(|a| (a, end)), c);
        }
    }
    // `o` is where step 0 of key 0 would be, and `cell` the height of a key.
    pub fn co_notes(&mut self, ui: &Ui, grid: Rect, o: Pos2, dx: f32, cell: f32) {
        let Some(t) = self.p.tracks.get(self.sel).filter(|_| self.co.live()) else { return };
        let Some((sheet, notes)) = self.co.names.0.get(&t.id).and_then(|n| n.patterns.get(self.pat)).cloned() else { return };
        let track = t.id;
        let pos = |x: f32, y: f32| pos2(o.x + x * dx, o.y - y * cell);
        let begun = self.nav.note_box;
        let mouse = if begun.is_some() {
            ui.input(|i| i.pointer.latest_pos()).map(|m| grid.clamp(m))
        } else {
            ui.input(|i| i.pointer.hover_pos()).filter(|m| grid.contains(*m) && ui.rect_contains_pointer(grid))
        };
        if let Some(m) = mouse {
            let corner = begun.map(|b| (track, (b.x - o.x) / dx, (o.y - b.y) / cell));
            self.co.mine = Place { view: 3, track, sheet, x: (m.x - o.x) / dx, y: (o.y - m.y) / cell, corner, ..Default::default() };
        }
        let p = ui.painter_at(grid);
        for (who, c, _) in self.co_people() {
            let Some(seen) = self.co.places.get_mut(&who.id) else { continue };
            for n in seen.at.notes.iter().filter_map(|n| self.p.tracks[self.sel].patterns[self.pat].get(notes.iter().position(|x| x == n)?)) {
                let a = pos(n.at, n.key as f32 + 1.);
                frame(&p, Rect::from_min_size(a, vec2((n.len * dx).max(5.), cell)), c);
            }
            let mut drawn = None;
            if (seen.at.view, seen.at.track, seen.at.sheet) == (3, track, sheet) {
                let to = pos(seen.at.x, seen.at.y);
                seen.target = grid.expand(2.).contains(to).then_some(to);
                if let Some((_, x, y)) = seen.at.corner {
                    drawn = Some((pos(x, y), if seen.target.is_some() && seen.there > 0.5 { seen.shown } else { to }));
                }
            }
            lasso(&p, (who.id, true), drawn, c);
        }
    }
    pub fn co_strips(&mut self, ui: &Ui, clip: Rect) {
        let strips = std::mem::take(&mut self.co.sight.mixer);
        if !self.co.live() {
            return;
        }
        if let Some(m) = ui.input(|i| i.pointer.hover_pos()).filter(|m| clip.contains(*m) && ui.rect_contains_pointer(clip)) {
            if let Some((t, r)) = strips.iter().find(|(_, r)| r.contains(m)) {
                let v = (m - r.min) / r.size();
                self.co.mine = Place { view: 4, track: *t, x: v.x, y: v.y, ..Default::default() };
            }
        }
        let p = ui.painter_at(clip);
        for (who, c, _) in self.co_people() {
            let Some(seen) = self.co.places.get_mut(&who.id) else { continue };
            if let Some((_, r)) = strips.iter().find(|(t, _)| *t == seen.at.chosen) {
                p.rect_stroke(r.shrink(1.), 9, Stroke::new(1.5, c.gamma_multiply(0.8)), StrokeKind::Inside);
            }
            if seen.at.view != 4 {
                continue;
            }
            if let Some((_, r)) = strips.iter().find(|(t, _)| *t == seen.at.track) {
                let to = r.min + vec2(seen.at.x, seen.at.y) * r.size();
                seen.target = clip.expand(2.).contains(to).then_some(to);
            }
        }
    }
    // The pointers of the others, above everything.
    pub fn co_pointers(&mut self, ctx: &Context) {
        if !self.co.live() || self.co.places.is_empty() && self.co.people.len() < 2 {
            return;
        }
        let all = ctx.screen_rect();
        let (mouse, now, dt) = ctx.input(|i| (i.pointer.hover_pos(), i.time, i.stable_dt.min(0.1)));
        // Between the parts that have places of their own, a place in the window has to do.
        if let Some(m) = mouse.filter(|m| all.contains(*m) && self.co.mine.view == 0) {
            let v = (m - all.min) / all.size();
            self.co.mine = Place { x: v.x.max(1e-4), y: v.y, ..Default::default() };
        }
        let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("co-pointers")));
        let mut busy = false;
        for (who, c, name) in self.co_people() {
            let Some(seen) = self.co.places.get_mut(&who.id) else { continue };
            if seen.at.view == 0 && seen.at.x > 0. {
                seen.target = Some(all.min + vec2(seen.at.x, seen.at.y) * all.size());
            }
            let (at, fade, more) = seen.glide(now, dt);
            busy |= more;
            if fade > 0.02 {
                // Recording also plays, and says more.
                let sign = match &seen.at {
                    a if a.recording => Sign::Recording,
                    a if a.playing => Sign::Playing,
                    _ => Sign::None,
                };
                pointer(&p, at, c, &name, fade, sign);
            }
        }
        if busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
    }
    pub fn co_menu(&mut self, ui: &mut Ui) {
        ui.menu_button("Project", |ui| {
            if ui.key_button(format!("{}   Co-op…", icon::USERS_THREE)).clicked() {
                self.co.open = true;
                ui.close_menu();
            }
            ui.separator();
            ui.add_enabled_ui(self.co.code().is_some(), |ui| {
                if ui.key_button("Copy invite").clicked() {
                    self.co_copy(ui.ctx());
                    ui.close_menu();
                }
            });
            if ui.key_button("Enter a friend's song…").clicked() {
                self.co.open = true;
                ui.close_menu();
            }
        });
    }
    fn co_copy(&mut self, ctx: &Context) {
        if let Some(c) = self.co.code() {
            ctx.copy_text(c);
            self.status = "Invite copied. Send it to your friend.".into();
            // Asked before, because inside of data_mut it would wait for itself forever.
            let now = ctx.input(|i| i.time);
            ctx.data_mut(|d| d.insert_temp(Id::new("co-copied"), now));
        }
    }
    // Round initials of everybody who is here.
    pub fn co_faces(&mut self, ui: &mut Ui) {
        if self.co.people.len() < 2 {
            return;
        }
        let people = self.co.people.clone();
        let (dot, gap) = (11., 6.);
        let size = vec2(people.len() as f32 * (dot + gap) - gap + 18., 20.);
        let (plate, b) = ui.allocate_exact_size(size, Sense::click());
        let card = ui.make_persistent_id("co-people");
        let open = ui.memory(|m| m.is_popup_open(card));
        let ink = ui.visuals().text_color();
        ui.painter().rect_filled(plate, 10, ink.gamma_multiply(if open || b.hovered() { 0.14 } else { 0.07 }));
        for (k, p) in people.iter().enumerate() {
            let at = pos2(plate.left() + 9. + dot / 2. + k as f32 * (dot + gap), plate.center().y);
            ui.painter().circle_filled(at, dot / 2., color(p));
        }
        let b = b.on_hover_cursor(CursorIcon::PointingHand);
        if b.clicked() {
            ui.memory_mut(|m| m.toggle_popup(card));
        }
        popup::popup_below_widget(ui, card, &b, PopupCloseBehavior::CloseOnClickOutside, |ui| {
            ui.set_min_width(210.);
            ui.add_space(4.);
            ui.label(RichText::new("In the song now").size(14.).strong());
            ui.add_space(4.);
            self.co_list(ui, false);
            ui.add_space(4.);
            ui.separator();
            if ui.key_button(format!("{}   Co-op…", icon::USERS_THREE)).clicked() {
                self.co.open = true;
                ui.memory_mut(|m| m.close_popup());
            }
        });
        ui.add_space(8.);
    }
    // Everybody with their color, their name and where they are.
    fn co_list(&mut self, ui: &mut Ui, manage: bool) {
        let sub = crate::ui::sub(ui);
        let me = self.co.myself().map(|p| p.id);
        for p in self.co.people.clone() {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(18., 30.), Sense::hover());
                ui.painter().circle_filled(r.center(), 6., color(&p));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    ui.label(RichText::new(crate::lang::own(&called(&p))).size(13.5));
                    let at = self.co.places.get(&p.id).map(|s| &s.at);
                    let place = match at {
                        _ if Some(p.id) == me => "You",
                        Some(a) if a.recording => "Recording",
                        Some(a) if a.playing => "Playing the song",
                        Some(a) => ["Looking around", "Playlist", "Playlist", "Piano Roll", "Mixer"][(a.view as usize).min(4)],
                        None => "Looking around",
                    };
                    ui.label(RichText::new(place).size(11.).color(sub));
                });
                if manage && Some(p.id) != me && !self.co.guest {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.key_button("Send away").clicked() {
                            self.co_send_away(p.id);
                        }
                    });
                }
            });
        }
    }
    // Somebody is at the door.
    fn co_door(&mut self, ctx: &Context) {
        let Some((who, name)) = self.co.knocking.first().cloned() else { return };
        let ac = self.accent();
        let mut answer = None;
        Area::new(Id::new("co-door")).order(Order::Foreground).anchor(Align2::CENTER_TOP, vec2(0., 74.)).show(ctx, |ui| {
            egui::Frame::window(ui.style()).inner_margin(14.).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icon::USER_PLUS).size(22.).color(ac));
                    let name = if name.is_empty() { "Your friend".to_string() } else { crate::lang::about(&name) };
                    ui.label(RichText::new(format!("{name} wants to enter the song")).size(14.5));
                    ui.add_space(10.);
                    if main_button(ui, "Let in", 92., true, ac).clicked() {
                        answer = Some(true);
                    }
                    if ui.key_button("No").clicked() {
                        answer = Some(false);
                    }
                });
            });
        });
        if let Some(yes) = answer {
            self.co_answer(who, yes);
        }
    }
    // How far the connection is, and for how long it still goes on.
    fn co_way(&mut self, ui: &mut Ui) {
        let (guest, waiting, trouble, ac) = (self.co.guest, self.co.waiting, !self.co.trouble.is_empty(), self.accent());
        let Some(w) = &mut self.co.way else { return };
        let (k, left) = w.look(guest);
        let coming = w.coming.is_some();
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.), Sense::hover());
        ui.painter().rect_filled(r, 4, ui.visuals().extreme_bg_color);
        ui.painter().rect_filled(r.with_max_x(r.left() + (r.width() * k).max(8.)), 4, ac);
        ui.horizontal(|ui| {
            ui.label(crate::lang::own(&format!("{:.0}%", k * 100.)));
            let text = if waiting && !coming {
                "Connected. Only the yes of your friend is missing".to_string()
            } else if let Some(s) = left.filter(|_| !trouble || coming) {
                format!("About {} s left", s.ceil().max(1.))
            } else {
                "This takes longer than usual…".into()
            };
            ui.label(RichText::new(text).color(crate::ui::sub(ui)));
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    }
    pub fn co_window(&mut self, ctx: &Context) {
        self.co_pointers(ctx);
        self.co_door(ctx);
        let ac = self.accent();
        let mut open = self.co.open;
        let mut join = None;
        Sheet::new("co-op", icon::USERS_THREE, "Co-op").width(430.).show(ctx, ac, &mut open, |ui| {
            let sub = crate::ui::sub(ui);
            ui.horizontal(|ui| {
                ui.label("Your name");
                let b = ui.add(TextEdit::singleline(&mut self.prefs.nick).hint_text("How friends see you").char_limit(24).desired_width(230.));
                if b.lost_focus() {
                    self.co_rename();
                }
            });
            ui.add_space(8.);
            if self.co.guest {
                let text = if self.co.live() && self.co.online {
                    "You are in the song of your friend. Everything you change appears there."
                } else if self.co.live() {
                    "The connection is gone. You can go on, and it is sent as soon as your friend is back."
                } else if self.co.waiting {
                    "Waiting for your friend to let you in…"
                } else if self.co.trouble.is_empty() {
                    "Looking for your friend…"
                } else {
                    "Your friend is not there yet. The song has to be open on the other computer. Trying again…"
                };
                ui.label(RichText::new(text).size(14.));
                if !self.co.live() {
                    ui.add_space(6.);
                    self.co_way(ui);
                } else if !self.co.online {
                    ui.add_space(4.);
                    ui.spinner();
                }
            } else {
                card(ui, |ui| {
                ui.label(RichText::new("Invite a friend").size(15.).strong());
                ui.add_space(4.);
                if self.landing || self.demo {
                    ui.label(RichText::new("Open or create a project first. Each one has its own invite.").color(sub));
                } else if self.prefs.no_coop {
                    ui.label(RichText::new("Co-op is off. Turn it on below.").color(sub));
                } else {
                    for (k, line) in ["Copy the invite and send it to your friend", "Your friend pastes it here, in their Rustle", "You say yes, and you are both in the song"].iter().enumerate() {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(22., 22.), Sense::hover());
                            ui.painter().circle_filled(r.center(), 9.5, ac.gamma_multiply(0.22));
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, k + 1, FontId::proportional(11.5), ac);
                            ui.label(*line);
                        });
                    }
                    ui.add_space(6.);
                    let now = ui.input(|i| i.time);
                    let fresh = ui.data(|d| d.get_temp::<f64>(Id::new("co-copied"))).is_some_and(|t| now - t < 2.5);
                    let text = if fresh { "Copied!" } else { "Copy invite" };
                    ui.horizontal(|ui| {
                        if main_button(ui, text, 190., true, ac).clicked() {
                            self.co_copy(ui.ctx());
                        }
                        let (dot, text) = if self.co.online {
                            (Color32::from_rgb(64, 214, 122), "Ready")
                        } else {
                            (Color32::from_rgb(255, 196, 60), "Connecting…")
                        };
                        ui.label(RichText::new("●").color(dot).size(10.));
                        ui.label(RichText::new(text).color(sub));
                    });
                    if !self.co.online {
                        ui.add_space(6.);
                        self.co_way(ui);
                    }
                }
                });
                ui.add_space(8.);
                card(ui, |ui| {
                ui.label(RichText::new("Enter a friend's song").size(15.).strong());
                ui.add_space(4.);
                ui.horizontal(|ui| {
                    let b = ui.add(TextEdit::singleline(&mut self.co.typed).hint_text("Paste the invite here").desired_width(270.));
                    if ui.key_button(format!("{}   Paste", icon::CLIPBOARD_TEXT)).clicked() {
                        b.request_focus();
                        ui.ctx().send_viewport_cmd(ViewportCommand::RequestPaste);
                    }
                    if b.changed() && !self.co.typed.trim().is_empty() {
                        join = Some(std::mem::take(&mut self.co.typed));
                    }
                });
                if !self.co.trouble.is_empty() && self.co.net.is_none() || self.co.trouble.starts_with("This is") {
                    ui.label(RichText::new(self.co.trouble.clone()).color(Color32::from_rgb(255, 170, 80)));
                }
                });
            }
            if self.co.people.len() > 1 {
                ui.add_space(10.);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("In the song now").size(15.).strong());
                    ui.label(RichText::new(crate::lang::own(&format!("{}/{}", self.co.people.len(), super::net::SEATS))).color(sub));
                });
                self.co_list(ui, true);
            }
            if !self.co.hollow.is_empty() {
                ui.label(RichText::new(format!("{} recordings on their way…", self.co.hollow.len())).color(sub));
            }
            let mut lacking: Vec<&String> = self.co.lacking.values().filter(|n| !n.is_empty()).collect();
            lacking.sort();
            lacking.dedup();
            for name in lacking {
                ui.label(RichText::new(format!("{} is not installed here, so it stays silent for you", crate::lang::about(name))).color(sub));
            }
            ui.add_space(8.);
            if self.co.guest {
                if ui.key_button(if self.co.live() { "Leave the song" } else { "Cancel" }).clicked() {
                    if self.co.live() {
                        self.co_ask_to_leave();
                    } else {
                        self.co_leave();
                    }
                }
            } else {
                ui.separator();
                let mut on = !self.prefs.no_coop;
                toggle(ui, &mut on, "Friends with the invite can ask to enter", ac)
                    .on_hover_text("While a project is open, Rustle connects to a free public service that helps the computers find each other. Your music goes straight to your friends, encrypted.");
                self.prefs.no_coop = !on;
                if self.co.code().is_some() && ui.key_button("Make a new invite").on_hover_text("The old one stops working").clicked() {
                    self.co_renew();
                }
            }
        });
        self.co.open = open;
        if let Some(text) = join {
            if !self.co_join(&text, ctx) {
                self.co.trouble = "This is not a whole invite. Copy it again.".into();
            }
        }
    }
}

// Friends that are not there, for pictures of the interface.
#[cfg(feature = "png")]
impl Studio {
    pub fn co_pretend(&mut self, n: usize) {
        self.fx.panels.open.clear();
        self.fx.master = false;
        self.sel = 2;
        self.tab = if n == 2 { 1 } else { 2 };
        self.nav.piano = n == 2;
        self.p.tracks[3].routing.cut = true;
        if n == 0 {
            self.p.tracks[3].clips.clear();
        }
        self.co.pretend(&mut self.p, n);
        if n == 3 {
            self.co.waiting_to_enter();
        }
    }
}
