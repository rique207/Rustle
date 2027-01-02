// Every pop-up shares one window style: icon and title on top, content below, X or Esc to close.
use super::*;
use crate::export::{segments, toggle, wide};
use crate::ui::{rgb, sub, StudioButton as _, PAL};
use egui::*;
use egui_phosphor::regular as icon;

const HEAD: f32 = 40.;
pub const RECORDS: [&str; 3] = ["Microphone", "MIDI notes", "Both"];
const TABS: [(&str, &str); 7] = [
    (icon::SPEAKER_HIGH, "Audio"),
    (icon::MICROPHONE, "Recording"),
    (icon::PIANO_KEYS, "MIDI"),
    (icon::FOLDER, "Files"),
    (icon::PALETTE, "Appearance"),
    (icon::KEYBOARD, "Shortcuts"),
    (icon::ROBOT, "AI"),
];
fn fade(ctx: &Context, id: Id, open: bool) -> f32 {
    ctx.animate_bool_with_time(id.with("life"), open, 0.15 * crate::panels::motion(ctx))
}
// True in the first moments of a window, when it takes its place in the middle. Its size is
// only known after it was drawn, so one look is not enough.
pub fn opening(ctx: &Context, id: Id, alive: bool) -> bool {
    let (now, id) = (ctx.cumulative_pass_nr(), id.with("opening"));
    let new = ctx.data_mut(|d| {
        let was = d.get_temp::<(u64, u64, bool)>(id).filter(|w| w.1 + 1 >= now && (w.2 || !alive));
        let begun = was.map_or(now, |w| w.0);
        d.insert_temp(id, (begun, now, alive));
        now - begun < 4
    });
    if new {
        ctx.request_repaint();
    }
    new && alive
}
// The box that is drawn around things, and for a moment after it was let go: where it is and
// how much of it is left.
pub fn lasso(ctx: &Context, id: Id, now: Option<Rect>) -> Option<(Rect, f32)> {
    let (id, time) = (id.with("lasso"), ctx.input(|i| i.time));
    if let Some(r) = now {
        ctx.data_mut(|d| d.insert_temp(id, (r, time)));
        return Some((r, 1.));
    }
    let (r, end) = ctx.data(|d| d.get_temp::<(Rect, f64)>(id))?;
    let left = 1. - (time - end) as f32 / (0.28 * crate::panels::motion(ctx)).max(0.001);
    if left <= 0. {
        ctx.data_mut(|d| d.remove::<(Rect, f64)>(id));
        return None;
    }
    ctx.request_repaint();
    Some((r, left * left))
}
// Where a window of its own begins, so that it is in the middle of the main one.
pub fn middle(ctx: &Context, id: Id, size: [f32; 2]) -> Option<Pos2> {
    let main = ctx.input(|i| i.viewport().outer_rect);
    opening(ctx, id, true).then_some(())?;
    Some((main?.center() - Vec2::from(size) / 2.).max(main?.min))
}
pub struct Sheet<'a> {
    pub id: Id,
    pub icon: &'a str,
    pub title: String,
    pub note: String,
    // Zero lets the content decide.
    pub width: f32,
    // How far from the middle it opens.
    pub shift: Vec2,
}
impl<'a> Sheet<'a> {
    pub fn new(id: impl std::hash::Hash, icon: &'a str, title: impl Into<String>) -> Self {
        Self {
            id: Id::new(id),
            icon,
            title: title.into(),
            note: String::new(),
            width: 0.,
            shift: Vec2::ZERO,
        }
    }
    // True while a window that was just closed is still fading away.
    pub fn closing(ctx: &Context, id: &str) -> bool {
        fade(ctx, Id::new(id), false) > 0.
    }
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }
    pub fn shift(mut self, by: Vec2) -> Self {
        self.shift = by;
        self
    }
    pub fn show<R>(
        self,
        ctx: &Context,
        c: Color32,
        open: &mut bool,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> Option<R> {
        let alive = *open;
        let life = fade(ctx, self.id, alive);
        if !alive && life <= 0. {
            return None;
        }
        let life = if alive { 1. } else { life };
        ctx.data_mut(|d| d.insert_temp(self.id.with("shrink"), life));
        let screen = ctx.screen_rect();
        let mut window = Window::new(&self.title)
            .id(self.id)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .interactable(alive)
            .frame(
                egui::Frame::window(&ctx.style())
                    .inner_margin(0.)
                    .multiply_with_opacity(life),
            );
        // Always in the middle, also when it was somewhere else before it was closed.
        let middle = screen.center() + self.shift;
        window = window.pivot(Align2::CENTER_CENTER).default_pos(middle);
        if opening(ctx, self.id, alive) {
            window = window.current_pos(middle);
        }
        let mut close = false;
        let out = window.show(ctx, |ui| {
            ui.multiply_opacity(life);
            let back = ui.painter().add(Shape::Noop);
            ui.spacing_mut().item_spacing.y = 0.;
            ui.add_space(HEAD);
            let out = egui::Frame::NONE
                .inner_margin(Margin {
                    left: 15,
                    right: 15,
                    top: 11,
                    bottom: 13,
                })
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 5.;
                    if self.width > 0. {
                        ui.set_width(self.width);
                    }
                    add(ui)
                })
                .inner;
            let area = ui.min_rect();
            let head = Rect::from_min_size(area.min, vec2(area.width(), HEAD));
            let round = ui.visuals().window_corner_radius;
            ui.painter().set(
                back,
                epaint::RectShape::filled(
                    head,
                    CornerRadius {
                        nw: round.nw,
                        ne: round.ne,
                        sw: 0,
                        se: 0,
                    },
                    ui.visuals().extreme_bg_color.gamma_multiply(0.55),
                ),
            );
            let p = ui.painter();
            let y = head.center().y;
            p.hline(
                head.x_range(),
                head.bottom(),
                (1., ui.visuals().text_color().gamma_multiply(0.08)),
            );
            p.text(
                pos2(head.left() + 23., y),
                Align2::CENTER_CENTER,
                self.icon,
                FontId::proportional(18.),
                c,
            );
            let line = |text: &str, size: f32, ink: Color32, width: f32| {
                let mut job = text::LayoutJob::simple_singleline(
                    text.to_owned(),
                    FontId::proportional(size),
                    ink,
                );
                job.wrap = text::TextWrapping::truncate_at_width(width.max(10.));
                p.layout_job(job)
            };
            let ink = ui.visuals().text_color();
            let title = line(&self.title, 15., ink, head.width() - 90.);
            let end = head.left() + 42. + title.size().x;
            p.galley(
                pos2(head.left() + 42., y - title.size().y / 2.),
                title,
                ink,
            );
            if !self.note.is_empty() && head.right() - end > 90. {
                let note = line(&self.note, 12.5, sub(ui), head.right() - end - 58.);
                p.galley(pos2(end + 12., y - note.size().y / 2. + 1.), note, ink);
            }
            let spot = Rect::from_center_size(pos2(head.right() - 22., y), vec2(28., 28.));
            let x = ui
                .interact(spot, self.id.with("close"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if x.hovered() {
                ui.painter()
                    .rect_filled(spot, 8, PAL[7].gamma_multiply(0.85));
            }
            ui.painter().text(
                spot.center(),
                Align2::CENTER_CENTER,
                icon::X,
                FontId::proportional(14.),
                if x.hovered() { rgb(20, 22, 26) } else { sub(ui) },
            );
            close = x.on_hover_text("Close  ·  Esc").clicked();
            out
        })?;
        let layer = out.response.layer_id;
        let front = ctx.memory(|m| m.areas().top_layer_id(Order::Middle)) == Some(layer);
        if alive
            && front
            && !ctx.memory(|m| m.any_popup_open())
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            close = true;
        }
        *open = alive && !close;
        out.inner
    }
}
// A titled block of related options.
pub fn group<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    if !title.is_empty() {
        ui.add_space(4.);
        ui.label(RichText::new(crate::ui::calm(title)).size(13.).strong());
    }
    let out = egui::Frame::NONE
        .inner_margin(Margin { left: 0, right: 0, top: 3, bottom: 8 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.;
            add(ui)
        })
        .inner;
    ui.add_space(6.);
    out
}
fn all_notes(ui: &mut Ui) {
    ui.hyperlink_to("All release notes", "https://github.com/rique207/Rustle/releases");
}
// Head of the update window: the crab, what is going on, and a soft light in its color.
fn banner(ui: &mut Ui, glyph: &str, c: Color32, title: &str, text: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 104.), Sense::hover());
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    p.rect_filled(r, 12, ui.visuals().text_color().gamma_multiply(0.05));
    let at = pos2(r.left() + 58., r.center().y);
    for k in 1..=14 {
        p.circle_filled(at, 3.6 * k as f32, c.gamma_multiply(0.02));
    }
    let whole = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
    let logo = Rect::from_center_size(at, vec2(64., 64.));
    p.image(crate::launch::crab(ui.ctx(), 64.).id(), logo, whole, Color32::WHITE);
    let badge = at + vec2(27., 25.);
    p.circle_filled(badge, 13., ui.visuals().window_fill.to_opaque());
    p.circle_filled(badge, 11., c);
    p.text(badge, Align2::CENTER_CENTER, glyph, FontId::proportional(13.), rgb(22, 24, 28));
    let wide = r.right() - at.x - 72.;
    let title = p.layout(title.into(), FontId::proportional(25.), ui.visuals().strong_text_color(), wide);
    let text = p.layout(text.into(), FontId::proportional(13.), sub(ui), wide);
    let top = r.center().y - (title.size().y + 3. + text.size().y) / 2.;
    let next = top + title.size().y + 3.;
    p.galley(pos2(at.x + 58., top), title, Color32::WHITE);
    p.galley(pos2(at.x + 58., next), text, Color32::WHITE);
}
// A bar for a download, or one that wanders while its length is unknown.
fn progress(ui: &mut Ui, had: Option<f32>, c: Color32) {
    ui.add_space(6.);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.), Sense::hover());
    let side = if had.is_some() { 44. } else { 0. };
    let bar = Rect::from_center_size(r.center() - vec2(side / 2., 0.), vec2(r.width() - side, 6.));
    let p = ui.painter();
    p.rect_filled(bar, 3, ui.visuals().text_color().gamma_multiply(0.1));
    let (a, z) = match had {
        Some(u) => (0., ui.ctx().animate_value_with_time(ui.id().with("had"), u, 0.2)),
        None => {
            let u = (ui.input(|i| i.time) * 0.7).fract() as f32 * 1.3 - 0.3;
            (u.max(0.), (u + 0.3).min(1.))
        }
    };
    let x = |u: f32| bar.left() + u * bar.width();
    p.rect_filled(Rect::from_x_y_ranges(x(a)..=x(z), bar.y_range()), 3, c);
    if let Some(u) = had {
        let ink = ui.visuals().text_color();
        p.text(r.right_center(), Align2::RIGHT_CENTER, format!("{:.0}%", u * 100.), FontId::proportional(12.), ink);
    }
}
// What a line of release notes is.
#[derive(Debug, PartialEq)]
enum News {
    Part(String),
    Item(String),
    Text(String),
}
fn read_news(notes: &str) -> Vec<News> {
    let mut all = vec![];
    for line in notes.lines().map(str::trim).filter(|l| !l.is_empty()) {
        // The name of the version is on the banner, and the signature is of no use here.
        if line.contains("Authenticode") || line.contains("detached signature") {
            continue;
        }
        let plain = line.replace("**", "").replace('`', "");
        let head = plain.trim_start_matches('#').trim();
        let bold = line.len() > 4 && line.starts_with("**") && line.ends_with("**");
        all.push(if line.starts_with('#') || bold && !line[2..line.len() - 2].contains("**") {
            if head.starts_with("Rustle ") {
                continue;
            }
            News::Part(head.into())
        } else if let Some(item) = plain.strip_prefix("- ").or(plain.strip_prefix("* ")) {
            News::Item(item.into())
        } else {
            News::Text(plain)
        });
    }
    all
}
fn news(ui: &mut Ui, notes: &str, tall: f32, ac: Color32) {
    let all = read_news(notes);
    if all.is_empty() {
        return;
    }
    let ink = ui.visuals().text_color();
    egui::Frame::NONE
        .fill(ink.gamma_multiply(0.04))
        .corner_radius(12)
        .inner_margin(Margin { left: 14, right: 6, top: 10, bottom: 10 })
        .show(ui, |ui| {
            ScrollArea::vertical().max_height(tall).auto_shrink([false, true]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.;
                let width = ui.available_width() - 12.;
                for (k, one) in all.iter().enumerate() {
                    let (glyph, c, text, size) = match one {
                        News::Part(t) => {
                            let (glyph, c) = match t.to_lowercase() {
                                t if t.contains("fix") => (icon::WRENCH, rgb(255, 184, 92)),
                                t if t.contains("improve") => (icon::TREND_UP, rgb(80, 224, 164)),
                                _ => (icon::SPARKLE, ac),
                            };
                            ui.add_space(if k > 0 { 8. } else { 0. });
                            (glyph, c, t, 15.)
                        }
                        News::Item(t) => ("", ink.gamma_multiply(0.45), t, 13.5),
                        News::Text(t) => {
                            ui.add(Label::new(RichText::new(t).color(sub(ui))).wrap());
                            continue;
                        }
                    };
                    let tone = if glyph.is_empty() { ink } else { ui.visuals().strong_text_color() };
                    let text = ui.painter().layout(text.clone(), FontId::proportional(size), tone, width - 30.);
                    let (r, _) = ui.allocate_exact_size(vec2(width, text.size().y.max(18.)), Sense::hover());
                    let p = ui.painter();
                    if glyph.is_empty() {
                        p.circle_filled(r.left_top() + vec2(10., 9.5), 2.2, c);
                    } else {
                        let spot = pos2(r.left() + 10., r.center().y);
                        p.circle_filled(spot, 11., c.gamma_multiply(0.18));
                        p.text(spot, Align2::CENTER_CENTER, glyph, FontId::proportional(13.), c);
                    }
                    p.galley(pos2(r.left() + 30., r.top()), text, ink);
                }
            });
        });
    ui.add_space(8.);
}
#[test]
fn release_notes_are_read() {
    let all = read_news("## Rustle 1.4.1\n\n**Fixed**\n- The **wheel** in `EQ`\n\nPlain **words**\nThe installer has no Windows Authenticode certificate.");
    let want = [News::Part("Fixed".into()), News::Item("The wheel in EQ".into()), News::Text("Plain words".into())];
    assert_eq!(all, want);
}
// Name on the left, control on the right.
pub fn field<R>(ui: &mut Ui, name: &str, hint: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.set_min_height(30.);
        ui.vertical(|ui| {
            ui.set_width((ui.available_width() * 0.42).max(120.));
            ui.spacing_mut().item_spacing.y = 1.;
            ui.add_space(if hint.is_empty() { 6. } else { 0. });
            ui.label(RichText::new(name).size(13.5));
            if !hint.is_empty() {
                ui.label(RichText::new(hint).size(11.5).color(sub(ui)));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), add)
            .inner
    })
    .inner
}
fn pick(ui: &mut Ui, id: &str, value: &mut String, empty: &str, list: &[String]) {
    ComboBox::from_id_salt(id)
        .width(ui.available_width().min(320.) - 12.)
        .truncate()
        .selected_text(if value.is_empty() {
            empty
        } else {
            value.as_str()
        })
        .show_ui(ui, |ui| {
            ui.choice(value, String::new(), empty);
            for d in list {
                ui.choice(value, d.clone(), d);
            }
        });
}
impl Studio {
    pub fn dialogs(&mut self, ctx: &Context) {
        self.inspector(ctx);
        self.settings_window(ctx);
        self.fx_dialogs(ctx);
        self.shortcuts_window(ctx);
        self.export_window(ctx);
        self.online_sounds(ctx);
        self.auto_window(ctx);
        self.updates_window(ctx);
        self.ideas_window(ctx);
        self.co_window(ctx);
        self.question_window(ctx);
        // A hand over the sounds of the browser, and the sign for moving once one is carried.
        if crate::moves::dragged::<std::path::PathBuf>(ctx).is_some() && ctx.input(|i| i.pointer.is_decidedly_dragging()) {
            ctx.set_cursor_icon(CursorIcon::Grabbing);
        }
    }
    fn settings_window(&mut self, ctx: &Context) {
        let ac = self.accent();
        let screen = ctx.screen_rect();
        let width = (screen.width() - 90.).clamp(480., 740.);
        let height = (screen.height() - 150.).clamp(260., 440.);
        let mut open = self.settings;
        Sheet::new("settings", icon::GEAR_SIX, "Settings")
            .width(width)
            .show(ctx, ac, &mut open, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(142.);
                        ui.set_height(height);
                        ui.spacing_mut().item_spacing.y = 3.;
                        self.config_tab = self.config_tab.min(TABS.len() - 1);
                        for (i, (glyph, name)) in TABS.into_iter().enumerate() {
                            let (r, b) = ui.allocate_exact_size(vec2(138., 34.), Sense::click());
                            let on = self.config_tab == i;
                            let t = ctx.animate_bool_with_time(b.id, on, 0.15);
                            let hot =
                                ctx.animate_bool_with_time(b.id.with(1), b.hovered(), 0.12);
                            let p = ui.painter();
                            p.rect_filled(r, 8, ac.gamma_multiply(0.2 * t + 0.08 * hot));
                            p.text(
                                r.left_center() + vec2(20., 0.),
                                Align2::CENTER_CENTER,
                                glyph,
                                FontId::proportional(17.),
                                if on { ac } else { sub(ui) },
                            );
                            p.text(
                                r.left_center() + vec2(38., 0.),
                                Align2::LEFT_CENTER,
                                name,
                                FontId::proportional(13.5),
                                ui.visuals().text_color(),
                            );
                            if b.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                self.config_tab = i
                            }
                        }
                        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(format!("Rustle {}", update::VERSION))
                                            .size(12.)
                                            .color(sub(ui)),
                                    )
                                    .frame(false),
                                )
                                .on_hover_text("Check for updates")
                                .clicked()
                            {
                                self.open_updates();
                            }
                        });
                    });
                    ui.add_space(8.);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        ScrollArea::vertical()
                            .id_salt(("settings", self.config_tab))
                            .max_height(height)
                            .min_scrolled_height(height)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width() - 10.);
                                crate::panels::enter(ui, "settings", self.config_tab, 14.);
                                match self.config_tab {
                                    0 => self.audio_page(ui, ac),
                                    1 => self.recording_page(ui, ac),
                                    2 => self.midi_page(ui, ac),
                                    3 => self.files_page(ui, ac),
                                    4 => self.appearance_page(ui, ac),
                                    5 => self.shortcuts_page(ui, ac),
                                    _ => self.ai_page(ui, ac),
                                }
                            });
                    });
                });
            });
        if !open && self.settings {
            self.persist()
        }
        self.settings = open;
    }
    // The language from the settings, with the letters that it needs.
    pub fn speak(&self, ctx: &Context) {
        let code = self.prefs.language.clone();
        let ctx = ctx.clone();
        // The file may have to come over the network first.
        std::thread::spawn(move || {
            let result = crate::lang::set(&code);
            if result == Ok(false) {
                return;
            }
            if result.is_ok() {
                ctx.set_fonts(crate::fonts(&code));
            }
            ctx.data_mut(|d| d.insert_temp(Id::new("language-problem"), result.err().unwrap_or_default()));
            ctx.request_repaint();
        });
    }
    pub fn language_row(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let mut chosen = None;
        let find = Id::new("language-find");
        field(ui, "Language", "", |ui| {
            let now = &self.prefs.language;
            let known = crate::lang::known();
            let name = known.iter().find(|l| &l.code == now).map_or(now.as_str(), |l| &l.name);
            ComboBox::from_id_salt("language")
                .width(220.)
                .height(320.)
                .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                .selected_text(if name.is_empty() { "English" } else { name })
                .show_ui(ui, |ui| {
                    static ASKED: std::sync::Once = std::sync::Once::new();
                    let ctx = ui.ctx().clone();
                    ASKED.call_once(|| {
                        std::thread::spawn(move || {
                            crate::lang::refresh();
                            ctx.request_repaint();
                        });
                    });
                    let mut query = ui.data(|d| d.get_temp::<String>(find)).unwrap_or_default();
                    ui.add(TextEdit::singleline(&mut query).hint_text("Find a language").desired_width(f32::INFINITY));
                    let q = query.to_lowercase();
                    ui.data_mut(|d| d.insert_temp(find, query));
                    let mut row = |ui: &mut Ui, code: &str, name: &str, english: &str| {
                        if !q.is_empty() && !name.to_lowercase().contains(&q) && !english.to_lowercase().contains(&q) {
                            return;
                        }
                        if ui.tab_button(now == code, name).on_hover_text(english).clicked() {
                            chosen = Some(code.to_owned());
                            ui.close_menu();
                        }
                    };
                    row(ui, "", "English", "English");
                    for l in &known {
                        row(ui, &l.code, &l.name, &l.english);
                    }
                    for own in crate::lang::made(&known) {
                        row(ui, &own, &own, "From your Languages folder");
                    }
                });
            if ui.button(icon::FOLDER_OPEN).on_hover_text("Make your own translation: opens a file with all the words").clicked() {
                let made = crate::lang::template().and_then(|f| {
                    std::process::Command::new("explorer").arg(format!("/select,{}", f.display())).spawn().map_err(crate::project::err)
                });
                if let Err(e) = made {
                    self.notice = Some(e);
                }
            }
        });
        let problem = ui.data(|d| d.get_temp::<String>(Id::new("language-problem"))).unwrap_or_default();
        if !problem.is_empty() {
            ui.colored_label(ui.visuals().warn_fg_color, problem);
        }
        if let Some(code) = chosen {
            self.prefs.language = code;
            self.persist();
            self.speak(&ctx);
        }
    }
    fn audio_page(&mut self, ui: &mut Ui, ac: Color32) {
        group(ui, "NOW PLAYING THROUGH", |ui| {
            let Some(a) = &self.a else {
                ui.colored_label(PAL[7], "No audio device is open. Choose one below.");
                return;
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon::SPEAKER_HIGH).size(18.).color(ac));
                ui.label(RichText::new(&a.name).size(14.));
            });
            let frames = a.state.block_frames.load(Relaxed);
            let mut line = format!("{}  ·  {} Hz", driver::NAMES[self.prefs.driver], a.hz);
            if frames > 0 {
                line += &format!(
                    "  ·  {frames} samples, {:.1} ms",
                    frames as f32 * 1000. / a.hz as f32
                );
            }
            let own = AutoSize::grows(self.prefs.driver, self.prefs.buf);
            ui.weak(line).on_hover_text(format!(
                "Last block rendered in {:.2} ms",
                a.state.render_us.load(Relaxed) as f32 / 1000.
            ));
            let lost = a.state.xruns.load(Relaxed);
            let size = if self.auto_size.step > 0 { driver::sizes(self.prefs.driver)[self.auto_size.step] } else { 0 };
            if own && self.auto_size.stuck {
                ui.colored_label(
                    rgb(235, 165, 86),
                    "The sound still drops out with the largest buffer. Freeze some tracks to lighten the song.",
                );
            } else if own && size > 0 {
                ui.weak(format!("Automatic chose {size} samples, because shorter ones dropped out."));
            } else if !own && lost > 0 {
                ui.colored_label(
                    rgb(235, 165, 86),
                    format!("{lost} dropouts. Try a larger buffer, or Automatic."),
                );
            }
        });
        let mut scan = false;
        group(ui, "DEVICE", |ui| {
            let before = self.audio_draft.0;
            field(ui, "Driver", "", |ui| {
                scan = ui
                    .key_button(icon::ARROW_CLOCKWISE)
                    .on_hover_text("Look for devices again")
                    .clicked();
                ComboBox::from_id_salt("driver")
                    .width(ui.available_width().min(286.) - 12.)
                    .selected_text(driver::NAMES[before])
                    .show_ui(ui, |ui| {
                        for (i, name) in driver::NAMES.iter().enumerate() {
                            ui.choice(&mut self.audio_draft.0, i, *name);
                        }
                    });
            });
            let backend = self.audio_draft.0;
            if scan || before != backend {
                if before != backend {
                    self.audio_draft = (backend, String::new(), String::new(), 0)
                }
                self.inputs = driver::devices(backend, true).unwrap_or_default();
                self.outputs = driver::devices(backend, false).unwrap_or_default();
            }
            if backend == 4 {
                ui.weak("No sound comes out. Lasts until Rustle is closed.");
            } else {
                field(ui, "Output", "", |ui| {
                    pick(
                        ui,
                        "output",
                        &mut self.audio_draft.1,
                        "Default",
                        &self.outputs,
                    )
                });
                let hint = match backend {
                    0 => "A playback device records system audio",
                    1 => "ASIO uses one device for both",
                    _ => "",
                };
                field(ui, "Input", hint, |ui| {
                    pick(
                        ui,
                        "input",
                        &mut self.audio_draft.2,
                        if backend == 0 { "Default" } else { "Off" },
                        &self.inputs,
                    )
                });
            }
            field(ui, "Buffer", "Automatic finds the shortest without dropouts", |ui| {
                let name = |n: usize| {
                    if n == 0 {
                        "Automatic".into()
                    } else {
                        format!("{n} samples")
                    }
                };
                ComboBox::from_id_salt("buffer")
                    .width(130.)
                    .selected_text(name(self.audio_draft.3 as usize))
                    .show_ui(ui, |ui| {
                        for n in [0, 32, 64, 128, 256, 512, 1024, 2048] {
                            ui.choice(&mut self.audio_draft.3, n, name(n as usize));
                        }
                    });
            });
        });
        self.settle_audio(scan);
        if self.recording() {
            ui.weak("Stop recording to change the audio device.");
        } else if let Some(e) = &self.audio_error {
            ui.colored_label(PAL[7], e);
        }
    }
    // Every change is used at once. One that does not work goes back to the last that did.
    pub fn settle_audio(&mut self, retry: bool) {
        let prefs = (
            self.prefs.driver,
            self.prefs.output.clone(),
            self.prefs.input.clone(),
            self.prefs.buf,
        );
        if self.audio_draft == prefs && !(retry && self.a.is_none()) {
            return;
        }
        if self.recording() {
            self.audio_draft = prefs;
            return;
        }
        let d = &mut self.audio_draft;
        if d.0 == 1 && !d.2.is_empty() {
            // ASIO needs one device for both directions.
            if d.1 != prefs.1 {
                d.2 = d.1.clone();
            } else if d.2 != prefs.2 {
                d.1 = d.2.clone();
            }
        }
        let name = driver::NAMES[self.audio_draft.0];
        self.audio_error = self
            .apply_audio()
            .err()
            .map(|e| format!("{name} could not be used: {e}"));
        if self.audio_error.is_some() {
            if self.audio_draft.0 != prefs.0 {
                self.inputs = driver::devices(prefs.0, true).unwrap_or_default();
                self.outputs = driver::devices(prefs.0, false).unwrap_or_default();
            }
            self.audio_draft = prefs;
        }
    }
    // Headphones that are switched off, or that Windows moves to a call, take the sound with
    // them without a word. The playhead follows the sound and would stand still for good.
    pub fn revive_audio(&mut self, now: std::time::Instant) {
        let beat = &mut self.pulse;
        // A window that rested, or a computer that slept, says nothing about the sound.
        let passed = beat.last.replace(now).map_or(0., |t| (now - t).as_secs_f32()).min(0.1);
        if let Some(a) = &self.a {
            let count = a.state.count.load(Relaxed);
            if count != beat.seen {
                (beat.seen, beat.still) = (count, 0.);
                if beat.back > 0. {
                    beat.back -= passed;
                    if beat.back <= 0. {
                        beat.wait = 0.;
                    }
                }
            } else {
                beat.still += passed;
            }
            // Until then the playhead can at least be moved.
            if beat.still > 0.5 {
                let to = a.state.seek.load(Relaxed);
                if to > 0 {
                    a.state.pos.store(to - 1, Relaxed);
                }
            }
        }
        if self.recording() {
            return;
        }
        if self.a.is_some() && self.pulse.still > 1.2 + self.pulse.wait {
            // One that fails again and again is tried less often.
            (self.pulse.still, self.pulse.back) = (0., 5.);
            self.pulse.wait = (self.pulse.wait * 2. + 2.).min(30.);
            let chosen = self.pulse.away.clone().unwrap_or_else(|| self.prefs.output.clone());
            if self.reopen_audio(chosen.clone()) {
                self.pulse.away = None;
                self.status = "The sound is back".into();
            } else if !chosen.is_empty() && self.reopen_audio(String::new()) {
                // The choice stays, for when the device returns.
                self.prefs.output = chosen.clone();
                self.pulse.away = Some(chosen);
                self.status = "Your sound device is gone. Rustle plays through the one of Windows".into();
            }
            return;
        }
        let Some(chosen) = self.pulse.away.clone() else { return };
        if self.prefs.output != chosen {
            self.pulse.away = None;
            return;
        }
        match self.pulse.search.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(there)) => {
                self.pulse.search = None;
                if there && !self.playing() && self.reopen_audio(chosen) {
                    self.pulse.away = None;
                    self.status = "The sound is back".into();
                }
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => self.pulse.search = None,
            Some(_) => {}
            None if self.pulse.asked.is_none_or(|t| (now - t).as_secs() >= 4) => {
                self.pulse.asked = Some(now);
                let (tx, rx) = std::sync::mpsc::channel();
                self.pulse.search = Some(rx);
                let driver = self.prefs.driver;
                std::thread::spawn(move || tx.send(driver::devices(driver, false).is_ok_and(|l| l.contains(&chosen))));
            }
            None => {}
        }
    }
    fn reopen_audio(&mut self, output: String) -> bool {
        let draft = self.audio_draft.clone();
        self.audio_draft = (self.prefs.driver, output, self.prefs.input.clone(), self.prefs.buf);
        let done = self.apply_audio().is_ok();
        self.audio_draft = draft;
        self.pulse.seen = 0;
        done
    }
    // With the buffer on Automatic, a song that drops out gets the next larger one.
    pub fn tend_audio(&mut self, now: std::time::Instant) {
        let Some(a) = &self.a else { return };
        let lost = a.state.xruns.load(Relaxed);
        let steady = AutoSize::grows(self.prefs.driver, self.prefs.buf) && self.playing() && !self.recording();
        if !self.auto_size.hears(lost, steady, now) {
            return;
        }
        let (before, draft) = (self.auto_size.step, self.audio_draft.clone());
        if before + 1 >= driver::sizes(self.prefs.driver).len() {
            self.auto_size.stuck = true;
            return;
        }
        self.audio_draft = (self.prefs.driver, self.prefs.output.clone(), self.prefs.input.clone(), self.prefs.buf);
        self.auto_size.step += 1;
        if self.apply_audio().is_err() {
            self.auto_size.step = before;
            self.auto_size.stuck = true;
            if self.a.is_none() {
                let _ = self.apply_audio();
            }
        } else {
            let way = way(&self.prefs);
            self.prefs.steps.retain(|s| s.0 != way);
            self.prefs.steps.push((way, self.auto_size.step));
            if !cfg!(test) {
                self.persist();
            }
        }
        self.audio_draft = draft;
    }
    pub fn apply_audio(&mut self) -> project::Result<()> {
        let (driver, out, input, buf) = self.audio_draft.clone();
        let exclusive = self.prefs.driver == 1;
        // The new output carries on where the old one was.
        let old = self.a.as_ref().map(|a| {
            let s = &a.state;
            (
                s.run.load(Relaxed),
                s.looping.load(Relaxed),
                s.metro.load(Relaxed),
                s.origin.load(Relaxed) as f64 / a.hz as f64,
            )
        });
        if exclusive {
            self.a = None;
        }
        // Another device is listened to from the start.
        if (driver, &out, buf) != (self.prefs.driver, &self.prefs.output, self.prefs.buf) {
            self.auto_size = Default::default();
        }
        let size = self.auto_size.of(driver, buf);
        let before = self.prefs.output.clone();
        match Audio::configured(&self.p, driver, &out, &input, size) {
            Ok(a) => {
                a.state.monitor.store(self.prefs.monitor, Relaxed);
                a.state.seek.store(
                    (self.head * 15. * a.hz as f32 / self.p.bpm) as u64 + 1,
                    Relaxed,
                );
                if let Some((run, looping, metro, origin)) = old {
                    a.state.looping.store(looping, Relaxed);
                    a.state.metro.store(metro, Relaxed);
                    a.state.origin.store((origin * a.hz as f64) as u64, Relaxed);
                    a.state.run.store(run, Relaxed);
                }
                self.a = Some(a);
                self.sync = true;
                self.prefs.driver = driver;
                self.prefs.output = out;
                let other = (&self.prefs.input, &before) != (&input, &self.prefs.output);
                self.prefs.input = input;
                self.prefs.buf = buf;
                if other {
                    self.recall_delay();
                }
                if !cfg!(test) {
                    self.persist();
                }
                Ok(())
            }
            Err(e) => {
                if exclusive {
                    self.a = Audio::configured(
                        &self.p,
                        self.prefs.driver,
                        &self.prefs.output,
                        &self.prefs.input,
                        self.auto_size.of(self.prefs.driver, self.prefs.buf),
                    )
                    .ok();
                }
                Err(e)
            }
        }
    }
    fn recording_page(&mut self, ui: &mut Ui, ac: Color32) {
        group(ui, "RECORD BUTTON", |ui| {
            field(ui, "What it records", "Also in the menu next to the button", |ui| {
                let w = ui.available_width().min(290.);
                if let Some(i) = segments(ui, &RECORDS, self.prefs.rec_mode.min(2), w, ac) {
                    if !self.recording() {
                        self.prefs.rec_mode = i;
                    }
                }
            });
            toggle(ui, &mut self.prefs.click, "Play the metronome while recording", ac);
            toggle(ui, &mut self.prefs.nested, "Put each recording inside the selected track", ac);
        });
        group(ui, "MICROPHONE", |ui| {
            toggle(ui, &mut self.prefs.stereo, "Record in stereo", ac);
            toggle(
                ui,
                &mut self.prefs.print,
                "Record with the track effects applied",
                ac,
            );
            field(ui, "Shift recordings earlier", "Found out by itself. Raise it if takes still land late", |ui| {
                let own = self.guessed_delay();
                ui.add(
                    DragValue::new(&mut self.prefs.compensation)
                        .range(0.0..=700.)
                        .custom_formatter(move |v, _| if v > 0. { format!("{v:.0} ms") } else { format!("Automatic, {own:.0} ms") })
                        .custom_parser(|t| {
                            let n: String = t.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
                            if t.contains(',') { Some(0.) } else { n.parse().ok() }
                        }),
                );
            });
            field(ui, "Measure the delay", "Hold the headphones against the microphone. You hear six clicks", |ui| {
                let busy = self.measures_delay();
                if ui.add_enabled(!busy && !self.recording(), Button::new(if busy { "Listening…" } else { "Measure" })).clicked() {
                    self.delay_said.clear();
                    self.measure_delay();
                }
            });
            if !self.delay_said.is_empty() {
                ui.label(&self.delay_said);
            }
        });
        group(ui, "HEAR YOURSELF", |ui| {
            if toggle(
                ui,
                &mut self.prefs.monitor,
                "Monitor while recording",
                ac,
            )
            .on_hover_text("Use headphones to avoid feedback")
            .clicked()
            {
                if let Some(a) = &self.a {
                    a.state.monitor.store(self.prefs.monitor, Relaxed)
                }
            }
            toggle(
                ui,
                &mut self.prefs.wet,
                "Hear the track effects while monitoring",
                ac,
            );
        });
    }
    fn midi_page(&mut self, ui: &mut Ui, ac: Color32) {
        group(ui, "CONNECTED", |ui| {
            for name in &self.midi.names {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icon::PIANO_KEYS).size(17.).color(ac));
                    ui.label(name);
                });
            }
            if self.midi.names.is_empty() {
                ui.label("No keyboard or controller found");
                ui.weak("Connect one by USB. It shows up here by itself.");
            }
        });
        group(ui, "PLAYING", |ui| {
            let to = self.midi_track();
            let hint = match to {
                Some(i) if i == self.sel => "The selected channel",
                Some(_) => "The selected track has no instrument, so the nearest one plays",
                None => "Add an instrument to hear the keyboard",
            };
            let to = to.map_or("Nothing".into(), |i| crate::lang::own(&self.p.tracks[i].name));
            field(ui, "Keyboard plays", hint, |ui| ui.label(to));
            let recent = self.midi.seen.as_ref().map(|s| s.1.elapsed().as_secs_f32());
            field(ui, "Last input", "Press a key to test", |ui| {
                let (r, _) = ui.allocate_exact_size(vec2(12., 12.), Sense::hover());
                let on = recent.map_or(0., |t| (1. - t / 0.6).clamp(0., 1.));
                ui.painter()
                    .circle_filled(r.center(), 4., sub(ui).gamma_multiply(0.4));
                ui.painter()
                    .circle_filled(r.center(), 5., ac.gamma_multiply(on));
                if on > 0. {
                    ui.ctx().request_repaint();
                }
                ui.label(self.midi.seen.as_ref().map_or("Nothing yet", |s| &s.0));
            });
        });
        group(ui, "KEYBOARD", |ui| {
            field(ui, "Octave", "Shifts every key you play", |ui| {
                let name = |n: i32| if n == 0 { "Normal".into() } else { format!("{n:+}") };
                ComboBox::from_id_salt("octave")
                    .width(120.)
                    .selected_text(name(self.prefs.octave))
                    .show_ui(ui, |ui| {
                        for n in -3..=3 {
                            ui.choice(&mut self.prefs.octave, n, name(n));
                        }
                    });
            });
            field(ui, "Touch", "How hard you need to play", |ui| {
                ComboBox::from_id_salt("touch")
                    .width(120.)
                    .selected_text(keys::TOUCH[self.prefs.touch.min(3)])
                    .show_ui(ui, |ui| {
                        for (i, name) in keys::TOUCH.iter().enumerate() {
                            ui.choice(&mut self.prefs.touch, i, *name);
                        }
                    });
            });
        });
        group(ui, "RECORDED NOTES", |ui| {
            field(ui, "Fix timing", "Moves recorded notes to the grid", |ui| {
                ComboBox::from_id_salt("fix-timing")
                    .width(120.)
                    .selected_text(keys::GRIDS[self.prefs.fix_timing.min(4)].0)
                    .show_ui(ui, |ui| {
                        for (i, (name, _)) in keys::GRIDS.iter().enumerate() {
                            ui.choice(&mut self.prefs.fix_timing, i, *name);
                        }
                    });
            });
            if self.prefs.rec_mode == 0 {
                ui.horizontal(|ui| {
                    ui.weak("The record button only takes the microphone now.");
                    if ui.key_button("Include MIDI").clicked() {
                        self.prefs.rec_mode = 2;
                    }
                });
            }
        });
    }
    fn files_page(&mut self, ui: &mut Ui, ac: Color32) {
        group(ui, "SAMPLES", |ui| {
            let folder = if self.prefs.folder.as_os_str().is_empty() {
                "Not chosen yet".to_owned()
            } else {
                self.prefs.folder.display().to_string()
            };
            field(ui, "Browser folder", &folder, |ui| {
                if ui.key_button("Choose…").clicked() {
                    if let Some(dir) = FileDialog::new().pick_folder() {
                        self.prefs.folder = dir;
                        self.refresh();
                    }
                }
            });
        });
        group(ui, "PLUG-INS", |ui| {
            field(ui, "Effects and VST3", "Search, scan and add folders", |ui| {
                if ui.key_button("Open list").clicked() {
                    self.plugins = true;
                }
            });
            let mut show = !self.prefs.quiet_plugins;
            toggle(ui, &mut show, "Open the plug-in window when I add one", ac);
            self.prefs.quiet_plugins = !show;
        });
        group(ui, "MP3 AND VIDEO", |ui| {
            let state = if self.prefs.ffmpeg.is_file() {
                self.prefs.ffmpeg.display().to_string()
            } else if video::backend().is_file() {
                "Installed by Rustle".into()
            } else {
                "Installed when you first need it".into()
            };
            field(ui, "FFmpeg converter", &state, |ui| {
                if ui.key_button("Choose…").clicked() {
                    if let Some(file) = FileDialog::new()
                        .add_filter("FFmpeg", &["exe"])
                        .pick_file()
                    {
                        self.prefs.ffmpeg = file;
                    }
                }
                if self.prefs.ffmpeg.is_file() && ui.key_button("Use Rustle's").clicked() {
                    self.prefs.ffmpeg = PathBuf::new();
                }
            });
        });
        self.updates_group(ui, ac);
    }
    fn ai_page(&mut self, ui: &mut Ui, ac: Color32) {
        group(ui, "CONTROL", |ui| {
            let mut on = !self.prefs.no_ai;
            toggle(ui, &mut on, "Let AI apps work in Rustle", ac);
            self.prefs.no_ai = !on;
            ui.weak("An AI app that you connect can make music, mix and use everything here, over MCP. It only works on this computer, and every change can be undone.");
            if let Some(t) = self.ai.last {
                let m = t.elapsed().as_secs() / 60;
                ui.weak(if m == 0 { "An AI worked here just now.".into() } else { format!("An AI last worked here {m} min ago.") });
            }
        });
        let id = Id::new("ai-apps");
        let stored = ui.data(|d| d.get_temp::<(Instant, Vec<crate::mcp::connect::App>)>(id));
        let (at, mut apps) = stored
            .filter(|s| s.0.elapsed().as_secs() < 3)
            .unwrap_or_else(|| (Instant::now(), crate::mcp::connect::apps()));
        group(ui, "YOUR APPS", |ui| {
            if apps.is_empty() {
                ui.weak("No known AI app was found. The setup below works in any app that supports MCP.");
            }
            for app in &mut apps {
                let hint = if app.on { "Connected, also when Rustle is closed" } else { "Connect once, it stays that way" };
                field(ui, app.name, hint, |ui| {
                    if ui.key_button(if app.on { "Disconnect" } else { "Connect" }).clicked() {
                        let on = !app.on;
                        self.status = match app.set(on) {
                            Ok(()) if on => format!("Close {} completely and open it again once", app.name),
                            Ok(()) => format!("{} is disconnected", app.name),
                            Err(e) => {
                                self.notice = Some(format!("{}: {e}", app.name));
                                String::new()
                            }
                        };
                    }
                });
            }
            if apps.iter().any(|a| a.on) {
                ui.weak("After connecting, close the AI app completely and open it again once.");
            }
        });
        ui.data_mut(|d| d.insert_temp(id, (at, apps)));
        group(ui, "ANY OTHER APP", |ui| {
            field(ui, "Setup as JSON", "For the MCP settings of an app", |ui| {
                if ui.key_button("Copy").clicked() {
                    ui.ctx().copy_text(crate::mcp::recipe());
                }
            });
            field(ui, "Command for Claude Code", "Run it once in a terminal", |ui| {
                if ui.key_button("Copy").clicked() {
                    ui.ctx().copy_text(crate::mcp::command());
                }
            });
        });
    }
    fn updates_group(&mut self, ui: &mut Ui, ac: Color32) {
        group(ui, "UPDATES", |ui| {
            let mut look = !self.prefs.skip_updates;
            toggle(ui, &mut look, "Look for new versions by itself", ac);
            self.prefs.skip_updates = !look;
        });
    }
    fn shortcuts_window(&mut self, ctx: &Context) {
        let ac = self.accent();
        let mut open = self.nav.guide;
        Sheet::new("shortcuts", icon::KEYBOARD, "Keyboard shortcuts")
            .width(700.)
            .show(ctx, ac, &mut open, |ui| {
                let half = [
                    [
                        (
                            "Playback",
                            &[
                                ("@play", "Play or stop"),
                                ("@record", "Record"),
                                ("@mode", "Pattern or song"),
                            ][..],
                        ),
                        (
                            "Windows",
                            &[
                                ("@wide", "Playlist only"),
                                ("@rack", "Channel Rack"),
                                ("@roll", "Piano Roll"),
                                ("@effect", "Add effect"),
                                ("@mixer", "Mixer"),
                                ("@export", "Export"),
                            ],
                        ),
                        (
                            "Tools",
                            &[
                                ("@draw", "Draw"),
                                ("@paint", "Paint"),
                                ("@slice", "Slice"),
                                ("@erase", "Erase"),
                                ("@select", "Select"),
                                ("@slip", "Slip"),
                                ("@mute", "Mute"),
                                ("@zoom", "Zoom"),
                                ("@from", "Play from here"),
                            ],
                        ),
                        (
                            "Piano Roll",
                            &[
                                ("Shift + drag", "Copy notes"),
                                ("Ctrl + drag", "Select notes"),
                                ("Ctrl + click", "Add a note to the selection"),
                                ("Hold the wheel", "Move the view"),
                                ("Up  Down", "Transpose, Ctrl for an octave"),
                                ("Shift + Up/Down", "Move notes to another track"),
                                ("Alt + wheel", "Key height"),
                                ("Tools menu", "Strum, arpeggio, chop, flip"),
                            ],
                        ),
                    ],
                    [
                        (
                            "Moving around",
                            &[
                                ("Ctrl + wheel", "Zoom"),
                                ("Shift + wheel", "Scroll sideways, reorder tracks"),
                                ("Middle drag", "Move the view"),
                                ("Right drag", "Mark a range to loop or export"),
                                ("Right-click ruler", "Clear the range"),
                            ],
                        ),
                        (
                            "Clips",
                            &[
                                ("Ctrl + drag", "Select several"),
                                ("Shift + Up/Down", "Move to another track"),
                                ("@again", "Duplicate"),
                                ("Insert", "Split at cursor"),
                                ("Slice + click", "Split a clip"),
                                ("Slice + drag", "Cut a part out of a clip"),
                                ("Ctrl + Alt + C", "Consolidate to one audio clip"),
                                ("Alt + drag", "Move freely"),
                                ("Top corners", "Fade in and out"),
                                ("Bottom handle", "Clip volume"),
                                ("Double-click", "Open the Inspector or the notes"),
                            ],
                        ),
                        (
                            "Tracks",
                            &[
                                ("@rename", "Name and color"),
                                ("Double-click", "Open the Inspector"),
                                ("Alt + arrows", "Reorder"),
                                ("@delete", "Remove selected track"),
                                ("Mixer arrow", "Send, right-click for more"),
                            ],
                        ),
                        (
                            "Automation",
                            &[("Right-click", "Any knob or fader: create a clip")],
                        ),
                    ],
                ];
                let tall = (ctx.screen_rect().height() - 150.).clamp(240., 720.);
                ScrollArea::vertical().max_height(tall).min_scrolled_height(tall).show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        for side in half {
                            ui.vertical(|ui| {
                                ui.set_width(340.);
                                for (title, rows) in side {
                                    ui.label(RichText::new(title).size(15.).strong());
                                    for (key, text) in rows {
                                        ui.horizontal(|ui| {
                                            let (r, _) = ui.allocate_exact_size(
                                                vec2(122., 23.),
                                                Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                r,
                                                5,
                                                ui.visuals().extreme_bg_color,
                                            );
                                            ui.painter().text(
                                                r.center(),
                                                Align2::CENTER_CENTER,
                                                crate::binds::label(&self.prefs.keys, key),
                                                FontId::proportional(12.),
                                                ui.visuals().text_color(),
                                            );
                                            ui.label(*text);
                                        });
                                    }
                                    ui.add_space(9.);
                                }
                            });
                        }
                    });
                });
            });
        self.nav.guide = open;
    }
    pub fn open_updates(&mut self) {
        self.updates = true;
        if self.ready.is_none() {
            self.check_update();
        }
    }
    // Everything about updates happens in this one window.
    fn updates_window(&mut self, ctx: &Context) {
        let ac = self.accent();
        let mut open = self.updates;
        let mut later = false;
        Sheet::new("updates", icon::DOWNLOAD_SIMPLE, "Updates")
            .width(480.)
            .show(ctx, ac, &mut open, |ui| {
                let busy = self.up.is_some() && self.ready.is_none();
                let coming = update::COMING.lock().unwrap().clone().filter(|_| busy);
                let good = rgb(80, 224, 164);
                let (glyph, c, title, text) = if let Some((v, ..)) = &self.ready {
                    let text = format!("Downloaded and verified. You have {}.", update::VERSION);
                    (icon::ARROW_UP, ac, format!("Rustle {v}"), text)
                } else if let Some(v) = &coming {
                    (icon::DOWNLOAD_SIMPLE, ac, format!("Rustle {v}"), "Downloading. You can keep working.".into())
                } else if busy {
                    let text = "Looking for a newer version…".to_owned();
                    (icon::ARROWS_CLOCKWISE, ac, format!("Rustle {}", update::VERSION), text)
                } else if let Some(e) = &self.uperr {
                    (icon::WARNING, PAL[7], "Could not update".into(), e.clone())
                } else {
                    (icon::CHECK, good, format!("Rustle {}", update::VERSION), self.upmsg.clone())
                };
                banner(ui, glyph, c, &title, &text);
                if busy {
                    let had = update::ARRIVED.load(Relaxed) as f32 / 1000.;
                    progress(ui, coming.as_ref().map(|_| had), ac);
                    ui.ctx().request_repaint();
                }
                ui.add_space(8.);
                let notes = match &self.ready {
                    Some((_, _, notes)) => notes.clone(),
                    None if busy || self.uperr.is_some() => String::new(),
                    None => update::NOTES.lock().unwrap().clone(),
                };
                let tall = (ui.ctx().screen_rect().height() - 330.).clamp(90., 300.);
                news(ui, &notes, tall, ac);
                let Some((v, path, _)) = self.ready.clone() else {
                    ui.horizontal(|ui| {
                        let again = Button::new(format!("{}  Check again", icon::ARROWS_CLOCKWISE));
                        if ui.add_enabled(!busy, again.min_size(vec2(130., 32.))).clicked() {
                            self.check_update();
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), all_notes);
                    });
                    return;
                };
                let wait = if self.recording() {
                    Some("Finish the recording first")
                } else if self.job.is_some() {
                    Some("Finish the export first")
                } else if self.saving.is_some() {
                    Some("Saving the project…")
                } else {
                    None
                };
                if let Some(text) = wait {
                    ui.vertical_centered(|ui| ui.weak(text));
                }
                let unsaved = self.dirty || self.changed;
                let label = if unsaved {
                    "Save, update and restart"
                } else {
                    "Update and restart"
                };
                ui.add_enabled_ui(wait.is_none(), |ui| {
                    if wide(ui, label.into(), ui.available_width(), ac).clicked() {
                        if self.playing() {
                            self.stop();
                        }
                        if unsaved && !self.save(false) {
                            return;
                        }
                        self.persist();
                        match update::install(&v, &path) {
                            Ok(()) => {
                                self.exit = true;
                                ctx.send_viewport_cmd(ViewportCommand::Close)
                            }
                            Err(e) => {
                                self.uperr = Some(e);
                                self.ready = None;
                            }
                        }
                    }
                });
                ui.add_space(4.);
                ui.horizontal(|ui| {
                    later = ui
                        .add(Button::new("Later").frame(false))
                        .on_hover_text("The Update button stays at the top")
                        .clicked();
                    ui.with_layout(Layout::right_to_left(Align::Center), all_notes);
                });
            });
        self.updates = open && !later;
    }
    pub fn notice_window(&mut self, ctx: &Context) {
        let Some(message) = self.notice.clone() else {
            return;
        };
        let ac = self.accent();
        let mut open = true;
        Sheet::new("notice", icon::INFO, "Rustle")
            .width(400.)
            .show(ctx, ac, &mut open, |ui| {
                ui.add_space(4.);
                ui.label(RichText::new(message).size(14.));
                ui.add_space(12.);
                ui.vertical_centered(|ui| {
                    if wide(ui, "OK".into(), 130., ac).clicked()
                        || ui.input(|i| i.key_pressed(Key::Enter))
                    {
                        self.notice = None;
                    }
                });
            });
        if !open {
            self.notice = None;
        }
    }
}

#[test]
fn update_window_covers_every_state() {
    let mut s = Studio::new(None);
    s.a = None;
    s.updates = true;
    let ctx = Context::default();
    let frame = |s: &mut Studio, events: Vec<Event>| {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 620.))),
                events,
                ..Default::default()
            },
            |ctx| s.dialogs(ctx),
        );
        ctx.memory(|m| m.area_rect(Id::new("updates")))
    };
    let (_tx, rx) = channel();
    s.up = Some(rx);
    assert!(frame(&mut s, vec![]).is_some());
    s.up = None;
    s.uperr = Some("Offline".into());
    frame(&mut s, vec![]);
    s.ready = Some((
        "9.9.9".into(),
        PathBuf::from("missing.exe"),
        "## New\n- One\n- Two".into(),
    ));
    for _ in 0..3 {
        frame(&mut s, vec![]);
    }
    let r = frame(&mut s, vec![]).unwrap();
    assert!(Rect::from_min_size(Pos2::ZERO, vec2(900., 620.)).contains_rect(r));
    assert!(s.updates && s.ready.is_some(), "nothing installs by itself");
    // Escape closes the window and keeps the update for later.
    frame(
        &mut s,
        vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    assert!(!s.updates && s.ready.is_some());
}
// Tells whether the sound card still asks for sound.
#[derive(Default)]
pub struct Pulse {
    seen: u64,
    still: f32,
    last: Option<std::time::Instant>,
    wait: f32,
    back: f32,
    // The device that somebody chose and that is gone.
    away: Option<String>,
    search: Option<std::sync::mpsc::Receiver<bool>>,
    asked: Option<std::time::Instant>,
}
// The output a step belongs to. Steps of versions before 1.6.8 came from the first play after
// opening a song, which waited for the memory of all plug-ins, so they do not count.
fn way(prefs: &crate::Prefs) -> String {
    format!("b|{}|{}", prefs.driver, prefs.output)
}
// How far Automatic has gone with the buffer, and what it heard lately.
#[derive(Default)]
pub struct AutoSize {
    pub step: usize,
    pub stuck: bool,
    seen: u32,
    since: Option<std::time::Instant>,
    heard: u32,
}
impl AutoSize {
    pub fn of(&self, driver: usize, buf: u32) -> u32 {
        let own = driver::sizes(driver)[self.step];
        if buf == 0 {
            own
        } else if self.step > 0 && Self::grows(driver, buf) {
            buf.max(own)
        } else {
            buf
        }
    }
    // Windows never goes below about 20 ms on its own outputs. A smaller size that somebody
    // chose there gains nothing, so it is the least and not a rule.
    pub fn grows(driver: usize, buf: u32) -> bool {
        buf == 0 || matches!(driver, 0 | 2 | 3)
    }
    // A song that needed a larger buffer yesterday crackles again today, until it grew anew.
    pub fn recall(prefs: &crate::Prefs) -> Self {
        let way = way(prefs);
        let step = prefs.steps.iter().find(|s| s.0 == way).map_or(0, |s| s.1.min(2));
        Self { step, ..Default::default() }
    }
    // Whether the sound dropped out again and again. One gap, as when a plug-in loads, does
    // not count, nor does the first second of playing.
    fn hears(&mut self, lost: u32, steady: bool, now: std::time::Instant) -> bool {
        let new = lost.saturating_sub(self.seen);
        self.seen = lost;
        if !steady || self.stuck {
            self.since = None;
            self.heard = 0;
            return false;
        }
        let since = *self.since.get_or_insert(now);
        let passed = now.duration_since(since).as_secs_f32();
        if passed < 1. {
            return false;
        }
        if passed > 11. {
            (self.since, self.heard) = (Some(now - std::time::Duration::from_secs(1)), 0);
        }
        self.heard += new.min(1);
        let again = self.heard >= 3;
        if again {
            (self.since, self.heard, self.seen) = (None, 0, 0);
        }
        again
    }
}
#[test]
fn automatic_buffer_grows_only_when_the_sound_drops_out() {
    use std::time::{Duration, Instant};
    let mut s = Studio::new(None);
    s.audio_draft = (4, String::new(), String::new(), 0);
    s.settle_audio(false);
    assert!(s.audio_error.is_none());
    let size = |s: &Studio| s.auto_size.of(s.prefs.driver, s.prefs.buf);
    let gap = |s: &Studio| s.a.as_ref().unwrap().state.xruns.fetch_add(1, Relaxed);
    let t = Instant::now();
    let at = |ms: u64| t + Duration::from_millis(ms);
    // Gaps of a stopped song, of the start and a single one change nothing.
    gap(&s);
    s.tend_audio(at(0));
    s.a.as_ref().unwrap().state.run.store(true, Relaxed);
    s.a.as_ref().unwrap().state.looping.store(true, Relaxed);
    for ms in [0, 300, 600, 2000] {
        gap(&s);
        s.tend_audio(at(ms));
    }
    for k in 0..30 {
        s.tend_audio(at(2100 + k * 1000));
    }
    assert_eq!(size(&s), 0);
    // Again and again does, and the song plays on.
    let mut ms = 40000;
    for want in [2048, 3072, 4096, 6144] {
        for _ in 0..5 {
            ms += 700;
            if size(&s) != want {
                gap(&s);
            }
            s.tend_audio(at(ms));
        }
        assert_eq!((size(&s), s.playing(), s.prefs.buf), (want, true, 0));
    }
    for _ in 0..8 {
        ms += 700;
        gap(&s);
        s.tend_audio(at(ms));
    }
    assert!(s.auto_size.stuck && size(&s) == 6144);
    // The next start begins where the sound was whole, but never with the largest ones.
    assert_eq!(AutoSize::recall(&s.prefs).step, 2);
    // On the outputs of Windows, a size of your own is only the least.
    assert!(AutoSize::grows(0, 32) && !AutoSize::grows(1, 32));
    let grown = AutoSize { step: 1, ..Default::default() };
    assert_eq!((grown.of(0, 32), grown.of(0, 4096), grown.of(1, 32), AutoSize::default().of(0, 32)), (2048, 4096, 32, 32));
    // With a driver of its own it is never changed.
    s.audio_draft.3 = 256;
    s.settle_audio(false);
    for _ in 0..8 {
        ms += 700;
        gap(&s);
        s.tend_audio(at(ms));
    }
    assert_eq!((size(&s), s.prefs.buf), (256, 256));
}
// Opens the microphone for a second and only counts. Names in RUSTLE_OUT and RUSTLE_IN.
#[test]
#[ignore = "Uses the real sound devices"]
fn a_take_starts_on_these_devices() {
    let var = |n: &str| std::env::var(n).unwrap_or_default();
    for driver in [0, 2, 3] {
        let p = Project::blank();
        let mut a = match Audio::configured(&p, driver, &var("RUSTLE_OUT"), &var("RUSTLE_IN"), 0) {
            Ok(a) => a,
            Err(e) => {
                println!("{}: {e}", driver::NAMES[driver]);
                continue;
            }
        };
        let r = a.record(&var("RUSTLE_IN"), true, 0., &p.bus, p.bpm, false, false);
        let t = std::time::Instant::now();
        let mut first = 0.;
        while t.elapsed().as_millis() < 2000 {
            std::thread::sleep(std::time::Duration::from_millis(5));
            a.drain();
            let n = a.rec.as_ref().map_or(0, |r| r.2.len());
            if n > 0 && first == 0. {
                first = t.elapsed().as_secs_f32();
            }
        }
        let n = a.rec.as_ref().map_or(0, |r| r.2.len()) as f32;
        let gaps = a.state.xruns.load(Relaxed);
        println!("the microphone is ahead by {:?} ms", crate::engine::ahead(a.state.mic_at.load(Relaxed), a.state.song_at.load(Relaxed)));
        println!("{} {} Hz: {r:?}, {:.0} frames a second, {gaps} gaps", driver::NAMES[driver], a.hz, n / (2. - first));
    }
}
#[test]
fn a_window_always_opens_in_the_middle() {
    let ctx = Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 800.));
    let mut time = 0.;
    let mut frame = |open: &mut bool, events: Vec<Event>| {
        time += 0.05;
        let _ = ctx.run(RawInput { screen_rect: Some(screen), time: Some(time), events, ..Default::default() }, |ctx| {
            Sheet::new("middle", "", "Test").width(300.).show(ctx, Color32::RED, open, |ui| ui.allocate_space(vec2(300., 220.)));
        });
        ctx.memory(|m| m.area_rect(Id::new("middle"))).unwrap()
    };
    let centred = |r: Rect| (r.center() - screen.center()).length() < 2.;
    let mut open = true;
    let r = (0..6).map(|_| frame(&mut open, vec![])).last().unwrap();
    assert!(centred(r), "{r:?}");
    // Dragged away it stays there.
    let at = r.left_top() + vec2(120., 15.);
    let to = at + vec2(-250., 130.);
    let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    frame(&mut open, vec![Event::PointerMoved(at)]);
    frame(&mut open, vec![button(at, true)]);
    frame(&mut open, vec![Event::PointerMoved(at + vec2(-90., 40.))]);
    frame(&mut open, vec![Event::PointerMoved(to)]);
    frame(&mut open, vec![button(to, false)]);
    let r = (0..6).map(|_| frame(&mut open, vec![])).last().unwrap();
    assert!((r.center() - screen.center() - vec2(-250., 130.)).length() < 3., "{r:?}");
    // Opened again it is in the middle, also when it was still fading away.
    for wait in [30, 1] {
        open = false;
        (0..wait).for_each(|_| drop(frame(&mut open, vec![])));
        open = true;
        let r = (0..6).map(|_| frame(&mut open, vec![])).last().unwrap();
        assert!(centred(r), "{r:?}");
    }
}
#[test]
fn the_box_fades_when_it_is_let_go() {
    let ctx = Context::default();
    let look = |time: f64, now| {
        let mut out = None;
        let _ = ctx.run(RawInput { time: Some(time), ..Default::default() }, |ctx| out = lasso(ctx, Id::new("x"), now));
        out
    };
    let r = Rect::from_min_size(pos2(10., 10.), vec2(50., 40.));
    assert_eq!(look(1., Some(r)), Some((r, 1.)));
    let k: Vec<f32> = [1.05, 1.12, 1.2].map(|t| look(t, None).unwrap().1).into();
    assert!(k[0] < 1. && k.windows(2).all(|w| w[1] < w[0]) && k[2] > 0., "{k:?}");
    assert!(look(1.3, None).is_none() && look(1.31, None).is_none());
    // A new one is whole at once.
    assert_eq!(look(1.4, Some(r)), Some((r, 1.)));
}
