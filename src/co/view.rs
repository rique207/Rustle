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
pub fn called(p: &Person) -> String {
    if !p.name.is_empty() {
        p.name.clone()
    } else if p.id == 0 {
        "Host".into()
    } else {
        format!("Friend {}", p.id)
    }
}
// Somebody's place glides to where it was last heard of.
#[derive(Default)]
pub struct Seen {
    pub at: Place,
    shown: Vec2,
    time: f64,
    moved: bool,
}
impl Seen {
    pub fn go(&mut self, at: Place) {
        // In another place there is nothing to glide from.
        if (at.view, at.track, at.sheet) != (self.at.view, self.at.track, self.at.sheet) {
            self.shown = vec2(at.x, at.y);
        }
        self.moved |= (at.x, at.y, at.view) != (self.at.x, self.at.y, self.at.view);
        self.at = at;
    }
    // None once the mouse rested for long.
    fn glide(&mut self, ui: &Ui) -> Option<(Vec2, f32)> {
        let (now, dt) = ui.input(|i| (i.time, i.stable_dt.min(0.1)));
        if std::mem::take(&mut self.moved) || self.time == 0. {
            self.time = now;
        }
        let rest = vec2(self.at.x, self.at.y) - self.shown;
        self.shown += rest * (1. - (-dt * 22.).exp());
        let age = (now - self.time) as f32;
        if age < 0.6 {
            ui.ctx().request_repaint();
        }
        Some((self.shown, 1. - ((age - 20.) / 2.).clamp(0., 0.65)))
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
fn pointer(p: &Painter, at: Pos2, c: Color32, name: &str, fade: f32, rec: bool) {
    let shape = [vec2(0., 0.), vec2(0., 17.), vec2(4.4, 13.2), vec2(7.6, 20.), vec2(10.6, 18.6), vec2(7.5, 12.), vec2(13., 11.6)];
    let pts: Vec<Pos2> = shape.iter().map(|v| at + *v).collect();
    let c = c.gamma_multiply(fade);
    let black = Color32::from_rgb(12, 12, 14).gamma_multiply(fade);
    // The outline is not convex, so it is filled in two parts.
    p.add(Shape::convex_polygon(vec![pts[0], pts[1], pts[2], pts[5], pts[6]], black, Stroke::NONE));
    p.add(Shape::convex_polygon(vec![pts[2], pts[3], pts[4], pts[5]], black, Stroke::NONE));
    p.add(Shape::closed_line(pts, Stroke::new(1.8, c)));
    tag(p, at + vec2(13., 18.), c, name, fade, rec);
}
fn tag(p: &Painter, at: Pos2, c: Color32, name: &str, fade: f32, rec: bool) {
    let text = p.layout_no_wrap(crate::lang::own(name), FontId::proportional(11.5), Color32::WHITE.gamma_multiply(fade));
    let dot = if rec { 11. } else { 0. };
    let r = Rect::from_min_size(at, text.size() + vec2(12. + dot, 4.));
    p.rect(r, 6, Color32::from_rgb(12, 12, 14).gamma_multiply(fade), Stroke::new(1.5, c), StrokeKind::Inside);
    if rec {
        p.circle_filled(r.left_center() + vec2(9., 0.), 3.5, Color32::from_rgb(255, 64, 64).gamma_multiply(fade));
    }
    p.galley(r.min + vec2(6. + dot, 2.), text, Color32::WHITE);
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
        if let Some(m) = mouse {
            // The row under the mouse, and how far down in it.
            let i = (0..l.tops.len()).filter(|&i| l.tops[i] <= m.y && l.tops[i] > -50000.).max_by(|a, b| l.tops[*a].total_cmp(&l.tops[*b]));
            let (track, top) = i.map_or((0, l.body.top()), |i| (self.p.tracks[i].id, l.tops[i]));
            let head = m.x < l.body.left();
            let x = if head { m.x - l.all.left() } else { (m.x - l.start) / l.step };
            self.co.mine = Place { view: 1 + head as u8, track, x, y: (m.y - top) / l.row, ..Default::default() };
        }
        let (all, body) = (ui.painter_at(l.all), ui.painter_at(l.body));
        let top = |s: &Self, t: u64| s.p.tracks.iter().position(|x| x.id == t).and_then(|i| l.tops.get(i)).copied().filter(|y| *y > -50000.);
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
                        tag(&body, pos2(r.left().max(l.body.left()) + 4., r.bottom() - 22.), c, &name, 1., false);
                    }
                }
            }
        }
        for (who, c, name) in self.co_people() {
            let y = self.co.places.get(&who.id).map(|s| if s.at.track == 0 { l.body.top() } else { top(self, s.at.track).unwrap_or(-1e6) });
            let (Some(seen), Some(y)) = (self.co.places.get_mut(&who.id), y) else { continue };
            if !matches!(seen.at.view, 1 | 2) {
                continue;
            }
            if let Some((v, fade)) = seen.glide(ui) {
                let x = if seen.at.view == 2 { l.all.left() + v.x } else { l.start + v.x * l.step };
                let p = if seen.at.view == 2 { &all } else { &body };
                pointer(p, pos2(x, y + v.y * l.row), c, &name, fade, seen.at.recording);
            }
        }
    }
    // `o` is where step 0 of key 0 would be, and `cell` the height of a key.
    pub fn co_notes(&mut self, ui: &Ui, grid: Rect, o: Pos2, dx: f32, cell: f32) {
        let Some(t) = self.p.tracks.get(self.sel).filter(|_| self.co.live()) else { return };
        let Some((sheet, notes)) = self.co.names.0.get(&t.id).and_then(|n| n.patterns.get(self.pat)).cloned() else { return };
        let track = t.id;
        let pos = |x: f32, y: f32| pos2(o.x + x * dx, o.y - y * cell);
        if let Some(m) = ui.input(|i| i.pointer.hover_pos()).filter(|m| grid.contains(*m) && ui.rect_contains_pointer(grid)) {
            self.co.mine = Place { view: 3, track, sheet, x: (m.x - o.x) / dx, y: (o.y - m.y) / cell, ..Default::default() };
        }
        let p = ui.painter_at(grid);
        for (who, c, name) in self.co_people() {
            let Some(seen) = self.co.places.get_mut(&who.id) else { continue };
            for n in seen.at.notes.iter().filter_map(|n| self.p.tracks[self.sel].patterns[self.pat].get(notes.iter().position(|x| x == n)?)) {
                let a = pos(n.at, n.key as f32 + 1.);
                frame(&p, Rect::from_min_size(a, vec2((n.len * dx).max(5.), cell)), c);
            }
            if (seen.at.view, seen.at.track, seen.at.sheet) == (3, track, sheet) {
                if let Some((v, fade)) = seen.glide(ui) {
                    pointer(&p, pos(v.x, v.y), c, &name, fade, seen.at.recording);
                }
            }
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
        for (who, c, name) in self.co_people() {
            let Some(seen) = self.co.places.get_mut(&who.id) else { continue };
            if let Some((_, r)) = strips.iter().find(|(t, _)| *t == seen.at.chosen) {
                p.rect_stroke(r.shrink(1.), 9, Stroke::new(1.5, c.gamma_multiply(0.8)), StrokeKind::Inside);
            }
            if seen.at.view != 4 {
                continue;
            }
            if let Some((_, r)) = strips.iter().find(|(t, _)| *t == seen.at.track) {
                if let Some((v, fade)) = seen.glide(ui) {
                    pointer(&p, r.min + v * r.size(), c, &name, fade, seen.at.recording);
                }
            }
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
            ctx.data_mut(|d| d.insert_temp(Id::new("co-copied"), ctx.input(|i| i.time)));
        }
    }
    // Round initials of everybody who is here.
    pub fn co_faces(&mut self, ui: &mut Ui) {
        if self.co.people.len() < 2 {
            return;
        }
        for p in self.co.people.clone().iter().rev() {
            let (r, b) = ui.allocate_exact_size(vec2(22., 22.), Sense::click());
            let name = called(p);
            let c = color(p);
            ui.painter().circle(r.center(), 10.5, Color32::from_rgb(12, 12, 14), Stroke::new(2., c));
            let first = name.chars().next().unwrap_or('?').to_uppercase().to_string();
            ui.painter().text(r.center(), Align2::CENTER_CENTER, crate::lang::own(&first), FontId::proportional(11.5), Color32::WHITE);
            if b.on_hover_text(crate::lang::own(&name)).clicked() {
                self.co.open = true;
            }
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
    pub fn co_window(&mut self, ctx: &Context) {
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
                if !self.co.online || !self.co.live() {
                    ui.add_space(4.);
                    ui.spinner();
                }
            } else {
                ui.label(RichText::new("Invite a friend").size(15.).strong());
                if self.landing || self.demo {
                    ui.label(RichText::new("Open or create a project first. Each one has its own invite.").color(sub));
                } else if self.prefs.no_coop {
                    ui.label(RichText::new("Co-op is off. Turn it on below.").color(sub));
                } else {
                    for line in ["1.  Copy the invite and send it to your friend", "2.  Your friend pastes it here, in their Rustle", "3.  You say yes, and you are both in the song"] {
                        ui.label(RichText::new(line).color(sub));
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
                }
                ui.add_space(12.);
                ui.separator();
                ui.add_space(6.);
                ui.label(RichText::new("Enter a friend's song").size(15.).strong());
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
            }
            if self.co.people.len() > 1 {
                ui.add_space(10.);
                ui.label(RichText::new("In the song now").size(15.).strong());
                let me = self.co.myself().map(|p| p.id);
                for p in self.co.people.clone() {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(18., 18.), Sense::hover());
                        ui.painter().circle(r.center(), 6.5, Color32::from_rgb(12, 12, 14), Stroke::new(2., color(&p)));
                        ui.label(crate::lang::own(&called(&p)));
                        if Some(p.id) == me {
                            ui.label(RichText::new("You").color(sub));
                        } else if !self.co.guest && ui.key_button("Send away").clicked() {
                            self.co_send_away(p.id);
                        }
                    });
                }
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
                if toggle(ui, &mut on, "Friends with the invite can ask to enter", ac)
                    .on_hover_text("While a project is open, Rustle connects to a free public service that helps the computers find each other. Your music goes straight to your friends, encrypted.")
                    .changed()
                {
                    self.prefs.no_coop = !on;
                }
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
        self.co.pretend(&mut self.p, n);
    }
}
