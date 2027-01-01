// Settings, Appearance.
use super::*;
use crate::dialogs::field;
use crate::export::segments;
use crate::looks::{OWN, PICKED, THEMES};
use crate::ui::{rgb, sub, StudioButton as _, PAL};

#[derive(Clone, Default)]
struct Desk {
    rename: Option<(usize, String)>,
    note: Option<String>,
    before: Option<Look>,
    lone: bool,
}
impl Look {
    fn of(p: &Prefs, name: &str) -> Self {
        Self { name: name.into(), theme: p.look(), accent: p.accent, tint: p.tint, skin: p.skin.clone() }
    }
    fn put_on(&self, p: &mut Prefs) {
        p.wear(self.theme.min(THEMES.len() - 1));
        p.accent = self.accent.min(PICKED);
        p.tint = self.tint;
        p.skin = self.skin.safe();
    }
    // One file, plus the picture beside it when it is wanted.
    pub fn write(&self, path: &Path, picture: bool) -> std::result::Result<(), String> {
        let mut look = self.clone();
        let image = folder().join(&look.skin.image);
        if look.skin.source != PICTURE || !picture {
            look.skin.image.clear();
        } else if let Some(to) = path.parent().map(|d| d.join(&look.skin.image)) {
            if to != image {
                fs::copy(&image, to).map_err(|e| format!("The picture could not be copied: {e}"))?;
            }
        }
        let text = serde_json::to_vec_pretty(&look).map_err(|e| e.to_string())?;
        fs::write(path, text).map_err(|e| format!("The file could not be written: {e}"))
    }
    // The look and, when its picture did not come along, a word about it.
    pub fn read(path: &Path) -> std::result::Result<(Self, Option<String>), String> {
        let bad = || "This file is not a Rustle look.".to_string();
        let text = fs::read(path).map_err(|_| bad())?;
        let value: serde_json::Value = serde_json::from_slice(&text).map_err(|_| bad())?;
        if !value.get("skin").is_some_and(|s| s.is_object()) {
            return Err(bad());
        }
        let mut look: Self = serde_json::from_value(value).map_err(|_| bad())?;
        look.skin = look.skin.safe();
        if look.name.trim().is_empty() {
            look.name = path.file_stem().unwrap_or_default().to_string_lossy().into();
        }
        look.name = look.name.chars().take(40).collect();
        let mut note = None;
        if look.skin.source == PICTURE {
            let beside = path.with_file_name(&look.skin.image);
            match picture::adopt(&beside) {
                Ok(name) if !look.skin.image.is_empty() => look.skin.image = name,
                _ => {
                    (look.skin.source, look.skin.image) = (NONE, String::new());
                    note = Some("The look came without its picture.".into());
                }
            }
        }
        Ok((look, note))
    }
}
fn section(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    ui.add_space(12.);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, (1., ui.visuals().text_color().gamma_multiply(0.12)));
    ui.add_space(7.);
    ui.label(RichText::new(title).size(13.5).strong());
    ui.add_space(3.);
    ui.spacing_mut().item_spacing.y = 4.;
    add(ui);
}
// A plain slider: line, handle, number. Double-click brings the usual value back.
fn level(ui: &mut Ui, v: &mut f32, max: f32, usual: f32, unit: &str, c: Color32) -> bool {
    let old = *v;
    let w = ui.available_width().min(270.);
    let (r, b) = ui.allocate_exact_size(vec2(w, 24.), Sense::click_and_drag());
    let rail = Rect::from_min_max(r.min + vec2(6., 0.), r.max - vec2(62., 0.));
    if b.double_clicked() {
        *v = usual;
    } else if let Some(p) = b.interact_pointer_pos().filter(|_| b.dragged() || b.clicked()) {
        *v = ((p.x - rail.left()) / rail.width()).clamp(0., 1.) * max;
        // The usual value holds the handle for a moment.
        if (*v - usual).abs() < max * 0.012 {
            *v = usual;
        }
    }
    let p = ui.painter();
    let ink = ui.visuals().text_color();
    let y = r.center().y;
    let x = rail.left() + rail.width() * (*v / max).clamp(0., 1.);
    p.hline(rail.x_range(), y, (2., ink.gamma_multiply(0.2)));
    p.hline(rail.left()..=x, y, (2., c));
    let handle = Rect::from_center_size(pos2(x, y), vec2(6., 14.));
    p.rect_filled(handle, 1, if b.hovered() || b.dragged() { ink } else { ink.gamma_multiply(0.85) });
    let shown = if unit == "%" { *v * 100. } else { *v };
    p.text(r.right_center() - vec2(4., 0.), Align2::RIGHT_CENTER, format!("{shown:.0} {unit}"), FontId::monospace(12.), ink);
    b.on_hover_cursor(CursorIcon::ResizeHorizontal);
    old != *v
}
// The theme as flat steps of its own colors.
fn swatch(ui: &mut Ui, look: &looks::Theme, on: bool, w: f32, ac: Color32) -> bool {
    let (r, b) = ui.allocate_exact_size(vec2(w, 60.), Sense::click());
    let p = ui.painter();
    let s = Rect::from_min_size(r.min, vec2(w, 40.)).shrink(2.);
    p.rect_filled(s, 6, look.panel);
    p.rect_filled(Rect::from_min_max(s.min + vec2(s.width() * 0.3, 8.), s.max), 0, look.back);
    p.rect_filled(Rect::from_min_size(s.min + vec2(5., 13.), vec2(s.width() * 0.3 - 10., 5.)), 0, look.button);
    p.rect_filled(Rect::from_min_size(s.min + vec2(s.width() * 0.3 + 6., 14.), vec2(s.width() * 0.34, 6.)), 0, look.accent);
    p.rect_filled(Rect::from_min_size(s.min + vec2(s.width() * 0.3 + 14., 23.), vec2(s.width() * 0.44, 6.)), 0, look.ink.gamma_multiply(0.5));
    let line = if on { ac } else { ui.visuals().text_color().gamma_multiply(if b.hovered() { 0.5 } else { 0.16 }) };
    p.rect_stroke(s, 6, (if on { 2. } else { 1. }, line), StrokeKind::Outside);
    let ink = if on || b.hovered() { ui.visuals().text_color() } else { sub(ui) };
    p.text(pos2(s.left(), r.bottom() - 1.), Align2::LEFT_BOTTOM, look.name, FontId::proportional(12.), ink);
    b.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

impl Skin {
    // Good values for the picture that was just chosen: what it shows stays recognizable, and
    // the more there is to see, the quieter it gets.
    fn start(&mut self, light: bool) {
        let Ok(c) = picture::load(&folder().join(&self.image), 160) else { return };
        let f = picture::facts(&c);
        // How far the picture is from the brightness of the theme.
        let off = if light { 1. - f.light } else { f.light };
        self.dim = ((off - 0.25).max(0.) * 0.5 * 20.).round() / 20.;
        self.blur = (f.busy * 5.).round();
        self.frost = 5. + (f.busy * 7.).round();
        self.color = 1.;
        self.clear[0] = 0.45 - 0.15 * f.busy;
        self.clear[1] = 0.35 - 0.1 * f.busy;
        (self.fit, self.at) = (0, [0.5; 2]);
    }
}
impl Prefs {
    fn wear_picture(&mut self, f: &picture::Facts) {
        if let Some(c) = f.accent {
            (self.accent, self.tint) = (PICKED, c);
        }
        (self.skin.wash, self.skin.washed) = (f.mean, 0.5);
    }
}

impl Studio {
    pub fn dress(&mut self, ctx: &Context) {
        // On this page a dropped picture is a background and not something to import.
        if self.settings && self.config_tab == 4 {
            let mut taken = None;
            ctx.input_mut(|i| {
                i.raw.dropped_files.retain(|f| {
                    let hit = f.path.as_ref().filter(|p| picture::is_picture(p));
                    taken = hit.cloned().or(taken.take());
                    hit.is_none()
                })
            });
            if let Some(path) = taken {
                self.use_picture(ctx, &path);
            }
        }
        dress(ctx, &self.prefs);
    }
    pub fn use_picture(&mut self, ctx: &Context, path: &Path) {
        let id = Id::new("look desk");
        let mut desk: Desk = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
        match picture::adopt(path) {
            Ok(name) => {
                self.prefs.skin.source = PICTURE;
                self.prefs.skin.image = name;
                self.prefs.skin.at = [0.5; 2];
                self.prefs.skin.start(self.prefs.light);
                desk.note = None;
                self.tidy_pictures(&desk);
            }
            Err(e) => desk.note = Some(e),
        }
        ctx.data_mut(|d| d.insert_temp(id, desk));
    }
    // Deletes our copies of pictures that no look uses any more.
    fn tidy_pictures(&self, desk: &Desk) {
        let used = |name: &str| {
            let looks = self.prefs.looks.iter().chain(&desk.before);
            name == self.prefs.skin.image || looks.into_iter().any(|l| l.skin.image == name)
        };
        for f in fs::read_dir(folder()).into_iter().flatten().flatten() {
            let name = f.file_name().to_string_lossy().to_string();
            let own = name.split('.').next().is_some_and(|n| n.len() == 16 && n.bytes().all(|b| b.is_ascii_hexdigit()));
            if own && !used(&name) {
                let _ = fs::remove_file(f.path());
            }
        }
    }
    pub fn appearance_page(&mut self, ui: &mut Ui, ac: Color32) {
        let ctx = ui.ctx().clone();
        let id = Id::new("look desk");
        let mut desk: Desk = ctx.data_mut(|d| d.remove_temp(id)).unwrap_or_default();
        self.preview(ui, ac, &desk);
        self.theme_part(ui, ac);
        section(ui, "Background", |ui| self.background_part(ui, ac, &mut desk));
        section(ui, "Glass", |ui| self.glass_part(ui, ac));
        section(ui, "Shape and size", |ui| self.shape_part(ui, ac));
        section(ui, "My looks", |ui| self.looks_part(ui, &mut desk));
        ui.add_space(10.);
        ctx.data_mut(|d| d.insert_temp(id, desk));
    }
    // A small arrangement on the real surfaces. The picture can be moved here.
    fn preview(&mut self, ui: &mut Ui, ac: Color32, desk: &Desk) {
        let (r, b) = ui.allocate_exact_size(vec2(ui.available_width(), 158.), Sense::drag());
        let skin = &mut self.prefs.skin;
        let movable = skin.source == PICTURE;
        if movable && b.dragged() {
            // The picture follows the hand, except where it is smaller than the window.
            let way = if matches!(skin.fit, 1 | 3) { 1. } else { -1. };
            let d = b.drag_delta() / r.size() * way * 1.4;
            skin.at = [skin.at[0] + d.x, skin.at[1] + d.y].map(|v| v.clamp(0., 1.));
        }
        let shared = stage(ui.ctx());
        let st = shared.lock().unwrap();
        let vis = ui.visuals();
        let (ink, muted) = (vis.text_color(), sub(ui));
        let fills = [vis.panel_fill, vis.extreme_bg_color, vis.window_fill];
        let live = st.glass.is_some();
        let p = ui.painter_at(r);
        let fill = |rect: Rect, k: usize| {
            let shape = RectShape::filled(rect, 0, fills[k]);
            p.add(match &st.tex[k] {
                Some(t) if st.fits[k] && (k < 2 || !live) => {
                    let uv = spot(rect, r, t.size_vec2());
                    RectShape::filled(rect, 0, Color32::WHITE).with_texture(t.id(), uv)
                }
                _ => shape,
            });
        };
        let small = FontId::proportional(11.5);
        let top = Rect::from_min_size(r.min, vec2(r.width(), 24.));
        let side = Rect::from_min_max(pos2(r.left(), top.bottom()), pos2(r.left() + 104., r.bottom()));
        let work = Rect::from_min_max(side.right_top(), r.max);
        fill(top, 0);
        fill(side, 0);
        fill(work, 1);
        p.text(top.left_center() + vec2(10., 0.), Align2::LEFT_CENTER, "File   Edit   View", small.clone(), ink);
        p.text(top.right_center() - vec2(10., 0.), Align2::RIGHT_CENTER, "5.1.00   120.00", FontId::monospace(11.5), ink);
        let line = ink.gamma_multiply(0.12);
        p.hline(r.x_range(), top.bottom(), (1., line));
        p.vline(side.right(), side.y_range(), (1., line));
        for k in 1..16 {
            let x = work.left() + work.width() * k as f32 / 16.;
            p.vline(x, work.y_range(), (1., muted.gamma_multiply(grid(if k % 4 == 0 { 0.28 } else { 0.11 }))));
        }
        let row = work.height() / 4.;
        for (k, (name, color, clips)) in [
            ("Drums", 0, [(0., 4.), (4., 8.)]),
            ("Bass", 3, [(2., 4.), (6., 3.)]),
            ("Keys", 4, [(0., 6.), (8., 6.)]),
            ("Voice", 6, [(4., 7.), (12., 3.)]),
        ]
        .into_iter()
        .enumerate()
        {
            let y = work.top() + row * k as f32;
            let c = hue(color);
            p.rect_filled(Rect::from_min_size(pos2(side.left(), y + 1.), vec2(3., row - 2.)), 0, c);
            p.text(pos2(side.left() + 12., y + row / 2.), Align2::LEFT_CENTER, name, small.clone(), if k == 1 { muted } else { ink });
            for (at, len) in clips {
                let one = work.width() / 16.;
                let clip = Rect::from_min_size(pos2(work.left() + at * one, y + 2.), vec2(len * one - 1., row - 4.));
                p.rect_filled(clip, 6, c.gamma_multiply(0.72));
                p.rect_filled(Rect::from_min_size(clip.min, vec2(clip.width(), 3.)), 0, c);
            }
        }
        let x = work.left() + work.width() * 0.32;
        p.vline(x, work.y_range(), (1.5, ac));
        // The window comes last, so that its glass has all of this under it.
        let w = Rect::from_min_size(r.right_bottom() - vec2(214., 116.), vec2(196., 100.));
        p.add(RectShape::new(w, 4, fills[2], (1., ink.gamma_multiply(0.18)), StrokeKind::Inside));
        p.text(w.min + vec2(12., 15.), Align2::LEFT_CENTER, "Reverb", FontId::proportional(13.), ink);
        for (k, (name, value)) in [("Size", "2.40 s"), ("Damping", "6.2 kHz"), ("Mix", "35 %")].into_iter().enumerate() {
            let y = w.top() + 40. + k as f32 * 20.;
            p.text(pos2(w.left() + 12., y), Align2::LEFT_CENTER, name, small.clone(), muted);
            p.text(pos2(w.right() - 12., y), Align2::RIGHT_CENTER, value, FontId::monospace(11.5), ink);
        }
        let hover = ui.input(|i| !i.raw.hovered_files.is_empty());
        if hover {
            p.rect_filled(r, 0, fills[1].gamma_multiply(0.86));
            p.text(r.center(), Align2::CENTER_CENTER, "Drop the picture to use it", FontId::proportional(14.), ink);
        }
        let (width, c) = if hover { (2., ac) } else { (1., ink.gamma_multiply(0.2)) };
        ui.painter().rect_stroke(r, 0, (width, c), StrokeKind::Outside);
        if movable {
            b.on_hover_cursor(CursorIcon::Grab).on_hover_text("Drag to move the picture");
        }
        if let Some(t) = desk.note.clone().or(st.trouble.clone()) {
            ui.add_space(3.);
            ui.label(RichText::new(t).size(12.5).color(warn(ui)));
        }
    }
    fn theme_part(&mut self, ui: &mut Ui, ac: Color32) {
        section(ui, "Theme", |ui| {
            let gap = 8.;
            let w = (ui.available_width() - gap * 4.) / 5.;
            let now = self.prefs.look();
            for row in 0..3 {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for i in row * 5..row * 5 + 5 {
                        if swatch(ui, &THEMES[i], i == now, w, ac) {
                            self.prefs.wear(i);
                        }
                    }
                });
            }
        });
        section(ui, "Colors", |ui| {
            field(ui, "Accent", "", |ui| {
                ui.spacing_mut().item_spacing.x = 1.;
                // Laid out from the right, so go backwards to keep the usual order.
                let mut tint = if self.prefs.accent == PICKED {
                    self.prefs.tint
                } else {
                    let c = self.prefs.color();
                    [c.r(), c.g(), c.b()]
                };
                if ui.color_edit_button_srgb(&mut tint).on_hover_text("Any other color").changed() {
                    self.prefs.tint = tint;
                    self.prefs.accent = PICKED;
                }
                ui.add_space(6.);
                let own = THEMES[self.prefs.look()].accent;
                for (i, c) in PAL.iter().chain([&own]).enumerate().collect::<Vec<_>>().into_iter().rev() {
                    let (r, b) = ui.allocate_exact_size(vec2(24., 24.), Sense::click());
                    let on = self.prefs.accent == i;
                    ui.painter().rect_filled(r.shrink(4.), 6, *c);
                    if on || b.hovered() {
                        let line = ui.visuals().text_color().gamma_multiply(if on { 1. } else { 0.4 });
                        ui.painter().rect_stroke(r.shrink(2.), 3, (1.5, line), StrokeKind::Middle);
                    }
                    let b = if i == OWN { b.on_hover_text("Color of the theme") } else { b };
                    if b.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.prefs.accent = i
                    }
                }
            });
            let s = &mut self.prefs.skin;
            field(ui, "Panel tint", "", |ui| {
                if ui.color_edit_button_srgb(&mut s.wash).changed() && s.washed == 0. {
                    s.washed = 0.4;
                }
                ui.add_space(6.);
                level(ui, &mut s.washed, 1., 0., "%", ac);
            });
            field(ui, "Track colors", "", |ui| {
                level(ui, &mut s.vivid, 1.6, 1., "%", ac);
            });
            field(ui, "Grid lines", "", |ui| {
                level(ui, &mut s.grid, 2., 1., "%", ac);
            });
        });
    }
    fn background_part(&mut self, ui: &mut Ui, ac: Color32, desk: &mut Desk) {
        let ctx = ui.ctx().clone();
        let wide = ui.available_width().min(380.);
        ui.horizontal(|ui| {
            if ui.key_button("Choose picture…").on_hover_text("jpg, png, bmp or webp. Rustle keeps its own copy.").clicked() {
                self.choose_picture(&ctx, desk);
            }
            ui.label(RichText::new("or drop one on this window").size(12.).color(sub(ui)));
        });
        ui.add_space(4.);
        if let Some(i) = segments(ui, &["None", "Color", "Built in", "Picture"], self.prefs.skin.source.min(3), wide, ac) {
            desk.note = None;
            if i == PICTURE && self.prefs.skin.image.is_empty() {
                self.choose_picture(&ctx, desk);
            } else {
                self.prefs.skin.source = i;
            }
        }
        let usual = Skin::default();
        match self.prefs.skin.source {
            NONE => return,
            PLAIN => {
                field(ui, "Color", "", |ui| ui.color_edit_button_srgb(&mut self.prefs.skin.plain));
            }
            SCENE => self.scenes_part(ui, ac),
            _ => {
                field(ui, "Theme colors", "", |ui| {
                    if ui.key_button("Take from picture").on_hover_text("Sets the accent and the panel tint").clicked() {
                        match picture::load(&folder().join(&self.prefs.skin.image), 160) {
                            Ok(c) => self.prefs.wear_picture(&picture::facts(&c)),
                            Err(e) => desk.note = Some(e),
                        }
                    }
                });
                let s = &mut self.prefs.skin;
                field(ui, "Size", "", |ui| {
                    if let Some(i) = segments(ui, &["Fill", "Fit", "Tile", "Center"], s.fit.min(3), 270., ac) {
                        s.fit = i;
                    }
                });
                field(ui, "Left to right", "", |ui| level(ui, &mut s.at[0], 1., 0.5, "%", ac));
                field(ui, "Top to bottom", "", |ui| level(ui, &mut s.at[1], 1., 0.5, "%", ac));
            }
        }
        let s = &mut self.prefs.skin;
        if s.source != PLAIN {
            field(ui, "Colors", "", |ui| {
                let on = if s.color == 1. { 0 } else if s.color == 0. { 1 } else { 9 };
                if let Some(i) = segments(ui, &["Original", "Black and white"], on, 270., ac) {
                    s.color = 1. - i as f32;
                }
            });
            field(ui, "Blur", "", |ui| level(ui, &mut s.blur, 60., usual.blur, "px", ac));
            field(ui, "Saturation", "", |ui| level(ui, &mut s.color, 2., usual.color, "%", ac));
        }
        field(ui, "Dim", "", |ui| level(ui, &mut s.dim, 0.9, usual.dim, "%", ac));
    }
    fn choose_picture(&mut self, ctx: &Context, desk: &mut Desk) {
        if let Some(path) = FileDialog::new().add_filter("Pictures", &picture::KINDS).pick_file() {
            ctx.data_mut(|d| d.insert_temp(Id::new("look desk"), desk.clone()));
            self.use_picture(ctx, &path);
            *desk = ctx.data_mut(|d| d.remove_temp(Id::new("look desk"))).unwrap_or_default();
        }
    }
    fn scenes_part(&mut self, ui: &mut Ui, ac: Color32) {
        let shared = stage(ui.ctx());
        let mut st = shared.lock().unwrap();
        st.thumbs(ui.ctx(), self.prefs.light);
        let gap = 8.;
        let w = (ui.available_width() - gap * 3.) / 4.;
        for row in 0..2 {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for i in row * 4..row * 4 + 4 {
                    let (r, b) = ui.allocate_exact_size(vec2(w, w * 0.56 + 20.), Sense::click());
                    let s = Rect::from_min_size(r.min, vec2(w, w * 0.56)).shrink(2.);
                    let on = self.prefs.skin.scene == i;
                    let p = ui.painter();
                    let shape = RectShape::filled(s, 2, ui.visuals().extreme_bg_color);
                    p.add(match st.small.get(i) {
                        Some(Some(t)) => RectShape { fill: Color32::WHITE, ..shape }.with_texture(t.id(), spot(s, s, t.size_vec2())),
                        _ => shape,
                    });
                    let ink = ui.visuals().text_color();
                    let line = if on { ac } else { ink.gamma_multiply(if b.hovered() { 0.5 } else { 0.16 }) };
                    p.rect_stroke(s, 6, (if on { 2. } else { 1. }, line), StrokeKind::Outside);
                    p.text(pos2(s.left(), r.bottom() - 1.), Align2::LEFT_BOTTOM, scenes::NAMES[i], FontId::proportional(12.), if on { ink } else { sub(ui) });
                    if b.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.prefs.skin.scene = i;
                    }
                }
            });
        }
        ui.add_space(4.);
    }
    fn glass_part(&mut self, ui: &mut Ui, ac: Color32) {
        let s = &mut self.prefs.skin;
        let ready: [([f32; 3], f32, f32); 3] = [([0.; 3], 20., 0.), ([0.3, 0.25, 0.3], 28., 0.), ([0.4, 0.3, 0.4], 20., 0.8)];
        let now = ready.iter().position(|r| (s.clear, s.rim) == (r.0, r.2) && (r.0[2] == 0. || s.frost == r.1));
        let wide = ui.available_width().min(380.);
        if let Some(i) = segments(ui, &["Solid", "Frosted", "Liquid glass"], now.unwrap_or(9), wide, ac) {
            (s.clear, s.frost, s.rim) = ready[i];
        }
        let usual = Skin::default();
        ui.add_space(2.);
        let open = s.source != NONE;
        let hint = if open { "" } else { "Needs a background" };
        for (k, name) in ["Panels", "Work areas", "Windows and menus"].into_iter().enumerate() {
            let on = k == 2 || open;
            ui.add_enabled_ui(on, |ui| {
                field(ui, name, if on { "" } else { hint }, |ui| level(ui, &mut s.clear[k], CLEAREST[k], usual.clear[k], "%", ac))
            });
        }
        field(ui, "Glass blur", "", |ui| level(ui, &mut s.frost, 60., usual.frost, "px", ac));
        ui.add_enabled_ui(s.clear[2] > 0.01, |ui| {
            field(ui, "Liquid edge", if s.clear[2] > 0.01 { "" } else { "Needs clear windows" }, |ui| level(ui, &mut s.rim, 1., 0., "%", ac))
        });
        if s.clear[2] > 0.01 && glass::broken() {
            ui.label(RichText::new("The graphics driver cannot blur windows. They use the background instead.").size(12.).color(sub(ui)));
        }
    }
    fn shape_part(&mut self, ui: &mut Ui, ac: Color32) {
        let ctx = ui.ctx().clone();
        let s = &mut self.prefs.skin;
        for (name, names, v) in [
            ("Corners", ["Sharp", "Standard", "Round"], &mut s.corners),
            ("Spacing", ["Compact", "Standard", "Wide"], &mut s.density),
            ("Animations", ["Full", "Quick", "Off"], &mut self.prefs.motion),
        ] {
            field(ui, name, "", |ui| {
                if let Some(i) = segments(ui, &names, (*v).min(2), 270., ac) {
                    *v = i;
                }
            });
        }
        self.language_row(ui);
        field(ui, "Interface size", "", |ui| {
            let now = (ctx.zoom_factor() / 0.9 * 100.).round() as i32;
            ComboBox::from_id_salt("size").width(100.).selected_text(format!("{now}%")).show_ui(ui, |ui| {
                for size in [75, 80, 90, 100, 110, 125, 150, 175, 200] {
                    if ui.tab_button(now == size, format!("{size}%")).clicked() {
                        self.prefs.scale = size as f32 / 100. * 0.9;
                        ctx.set_zoom_factor(self.prefs.scale);
                    }
                }
            });
        });
    }
    fn looks_part(&mut self, ui: &mut Ui, desk: &mut Desk) {
        let mut gone = None;
        let mut wear = None;
        for i in 0..self.prefs.looks.len() {
            if let Some((k, text)) = desk.rename.as_mut().filter(|r| r.0 == i) {
                let k = *k;
                let r = ui.add(TextEdit::singleline(text).char_limit(40).desired_width(220.));
                r.request_focus();
                if ui.input(|i| i.key_pressed(Key::Enter)) || r.clicked_elsewhere() {
                    if !text.trim().is_empty() {
                        self.prefs.looks[k].name = text.trim().into();
                    }
                    desk.rename = None;
                }
                continue;
            }
            let look = &self.prefs.looks[i];
            ui.horizontal(|ui| {
                ui.set_min_height(28.);
                let t = &THEMES[look.theme.min(THEMES.len() - 1)];
                let (r, _) = ui.allocate_exact_size(vec2(18., 18.), Sense::hover());
                ui.painter().rect_filled(r, 1, t.panel);
                ui.painter().rect_filled(Rect::from_min_max(pos2(r.left(), r.bottom() - 5.), r.max), 0, t.accent);
                ui.painter().rect_stroke(r, 1, (1., ui.visuals().text_color().gamma_multiply(0.25)), StrokeKind::Outside);
                ui.label(&look.name);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.key_button("Delete").clicked() {
                        gone = Some(i);
                    }
                    if ui.key_button("Export").clicked() {
                        let name = format!("{}.json", look.name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], " "));
                        if let Some(path) = FileDialog::new().add_filter("Rustle look", &["json"]).set_file_name(name).save_file() {
                            desk.note = look.write(&path, !desk.lone).err();
                        }
                    }
                    if ui.key_button("Rename").clicked() {
                        desk.rename = Some((i, look.name.clone()));
                    }
                    if ui.key_button("Use").clicked() {
                        wear = Some(i);
                    }
                });
            });
        }
        if let Some(i) = wear {
            self.prefs.looks[i].clone().put_on(&mut self.prefs);
        }
        if let Some(i) = gone {
            self.prefs.looks.remove(i);
            desk.rename = None;
        }
        ui.add_space(2.);
        ui.horizontal(|ui| {
            if ui.key_button("Save this look").clicked() {
                let mut n = self.prefs.looks.len() + 1;
                let mut name = format!("Look {n}");
                while self.prefs.looks.iter().any(|l| l.name == name) {
                    n += 1;
                    name = format!("Look {n}");
                }
                desk.rename = Some((self.prefs.looks.len(), name.clone()));
                self.prefs.looks.push(Look::of(&self.prefs, &name));
            }
            if ui.key_button("Import…").clicked() {
                if let Some(path) = FileDialog::new().add_filter("Rustle look", &["json"]).pick_file() {
                    match Look::read(&path) {
                        Ok((look, note)) => {
                            look.put_on(&mut self.prefs);
                            self.prefs.looks.push(look);
                            desk.note = note;
                        }
                        Err(e) => desk.note = Some(e),
                    }
                }
            }
            let mut with = !desk.lone;
            if crate::ui::check(ui, &mut with, "Export with the picture").changed() {
                desk.lone = !with;
            }
        });
        ui.add_space(12.);
        ui.horizontal(|ui| {
            if ui.key_button("Reset appearance").clicked() {
                desk.before = Some(Look::of(&self.prefs, ""));
                desk.note = None;
                Look { accent: OWN, ..Default::default() }.put_on(&mut self.prefs);
            }
            if let Some(old) = &desk.before {
                if ui.key_button("Undo reset").clicked() {
                    old.put_on(&mut self.prefs);
                    desk.before = None;
                }
            }
        });
    }
}
fn warn(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode { rgb(255, 176, 120) } else { rgb(150, 60, 20) }
}
impl Stage {
    // Small versions of the built-in backgrounds, drawn aside the first time they are shown.
    fn thumbs(&mut self, ctx: &Context, light: bool) {
        let n = scenes::NAMES.len();
        if self.small.is_empty() || self.small_light != light {
            self.small = vec![None; n];
            self.small_light = light;
            let (tx, rx) = channel();
            self.small_done = Some(rx);
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                for i in 0..n {
                    let c = scenes::draw(i, 640, 360, light).shrink(320, 180);
                    if tx.send((i, image(&c, |c| c))).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
        }
        while let Some(Ok((i, img))) = self.small_done.as_ref().map(|rx| rx.try_recv()) {
            self.small[i] = Some(ctx.load_texture("background", img, TextureOptions::LINEAR));
        }
    }
}
// Pictures for judging the design. They use no more than the settings page can set.
#[cfg(feature = "png")]
pub fn scene(s: &mut Studio, n: usize, ctx: &Context) {
    let photo = std::env::var_os("RUSTLE_TOUR_PICTURE").map(PathBuf::from);
    // What the glass of the scene before this one took, in milliseconds per frame.
    let cost = std::mem::take(&mut *glass::COST.lock().unwrap());
    let sum = |k: usize| cost.iter().map(|c| c[k]).sum::<f32>() / 40.;
    let line = format!("{}: {} steps, graphics {:.3}, processor {:.3}\n", n as i32 - 1, cost.len() / 40, sum(0), sum(1));
    let old = fs::read_to_string("glass-cost.txt").unwrap_or_default();
    let _ = fs::write("glass-cost.txt", old + &line);
    let mut skin = Skin::default();
    let frosted = ([0.3, 0.25, 0.3], 28., 0.);
    let liquid = ([0.4, 0.3, 0.4], 20., 0.8);
    let most = (CLEAREST, 0., 1.);
    let open = |s: &mut Studio, k| {
        s.sel = 1;
        s.p.tracks[1].inserts = vec![crate::native::Kind::Reverb.insert(), crate::native::Kind::Eq.insert()];
        s.changed = true;
        s.open_panel(1, k);
    };
    // Theme, background, glass, what is open.
    let (theme, scene, glass, view) = [
        (0, 4, frosted, 0),
        (0, 9, most, 1),
        (3, 9, most, 1),
        (0, 13, most, 5),
        (3, 14, most, 5),
        (11, 10, most, 3),
        (12, 10, most, 5),
        (3, 7, frosted, 0),
        // A drawing as it is after choosing it, in grey, and with its own colors.
        (0, 10, frosted, 5),
        (0, 11, frosted, 2),
        (0, 12, frosted, 3),
        (12, 10, frosted, 5),
        (0, 8, frosted, 1),
        (9, 13, most, 5),
        // A small window.
        (0, 10, liquid, 6),
        (3, 4, liquid, 6),
    ][n.min(15)];
    (skin.clear, skin.frost, skin.rim) = glass;
    skin.scene = scene.min(7);
    skin.source = if scene == 8 { NONE } else { SCENE };
    s.prefs.wear(theme);
    s.prefs.skin = skin;
    s.settings = false;
    s.tab = 2;
    s.export = false;
    if n == 14 {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(888., 600.)));
    }
    if scene >= 9 {
        let drawn = |name| PathBuf::from(std::env::var_os("RUSTLE_TOUR_DRAWN").unwrap()).with_file_name(name);
        s.use_picture(ctx, &match scene {
            9 => photo.unwrap(),
            13 => drawn("white.png"),
            14 => drawn("black.png"),
            _ => drawn("drawn.png"),
        });
        if n < 7 || n == 13 {
            (s.prefs.skin.clear, s.prefs.skin.frost, s.prefs.skin.dim, s.prefs.skin.blur) = (glass.0, glass.1, 0., 0.);
        }
        if scene == 11 {
            s.prefs.skin.color = 0.;
        }
        if scene == 12 {
            let c = picture::load(&folder().join(&s.prefs.skin.image), 160).unwrap();
            s.prefs.wear_picture(&picture::facts(&c));
        }
    }
    match view {
        0 => s.settings = true,
        1 => open(s, 0),
        2 => {
            s.settings = true;
            s.prefs.skin.corners = 2;
        }
        3 => {
            s.tab = 1;
            s.prefs.skin.corners = 0;
        }
        5 => {}
        _ => s.settings = true,
    }
    s.config_tab = 4;
}
