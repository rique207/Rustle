// The screen that opens first: projects on cards that show their own arrangement.
use super::*;
use crate::ui::{rgb, sub, StudioButton, PAL};
use egui::*;
use egui_phosphor::regular as icon;

// What a card shows of a project, noted when it is saved or opened.
#[derive(serde::Serialize, serde::Deserialize, Default, Clone)]
#[serde(default)]
pub struct Face {
    path: PathBuf,
    bpm: f32,
    bars: usize,
    tracks: usize,
    // Color, then start and length of each clip as parts of the song.
    rows: Vec<(usize, Vec<[f32; 2]>)>,
}
impl Face {
    pub fn new(path: PathBuf, p: &Project) -> Self {
        let end = p
            .tracks
            .iter()
            .flat_map(|t| &t.clips)
            .map(|c| c.at + c.len)
            .fold(16f32, f32::max);
        Self {
            path,
            bpm: p.bpm,
            bars: (end / 16.).ceil() as usize,
            tracks: p.tracks.len(),
            rows: p
                .tracks
                .iter()
                .filter(|t| !t.clips.is_empty())
                .take(9)
                .map(|t| {
                    let clips = t.clips.iter().take(48);
                    (t.color, clips.map(|c| [c.at / end, c.len / end]).collect())
                })
                .collect(),
        }
    }
}
enum Do {
    Open(PathBuf),
    Show(PathBuf),
    Forget(PathBuf),
}
fn ago(seconds: u64) -> String {
    let (n, unit) = match seconds {
        0..=89 => return "Just now".into(),
        90..=5399 => ((seconds + 30) / 60, "minute"),
        5400..=86399 => ((seconds + 1800) / 3600, "hour"),
        86400..=172799 => return "Yesterday".into(),
        172800..=2678399 => (seconds / 86400, "day"),
        2678400..=31535999 => (seconds / 2629800, "month"),
        _ => (seconds / 31536000, "year"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}
// When the file was last saved. None when it is gone. Asks the disk now and then only.
fn saved(ctx: &Context, path: &Path) -> Option<u64> {
    let id = Id::new(("saved", path));
    let known = ctx.data(|d| d.get_temp::<(Instant, Option<u64>)>(id));
    if let Some((_, v)) = known.filter(|k| k.0.elapsed().as_secs() < 10) {
        return v;
    }
    let v = fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .map(|t| t.elapsed().unwrap_or_default().as_secs());
    ctx.data_mut(|d| d.insert_temp(id, (Instant::now(), v)));
    v
}
fn line(p: &Painter, at: Pos2, text: &str, size: f32, c: Color32, width: f32) -> f32 {
    let mut job = text::LayoutJob::simple_singleline(text.into(), FontId::proportional(size), c);
    job.wrap = text::TextWrapping::truncate_at_width(width.max(1.));
    let g = p.layout_job(job);
    let w = g.size().x;
    p.galley(at, g, c);
    w
}
// The arrangement in small. Projects that were never seen show a note instead.
fn art(ui: &Ui, r: Rect, face: Option<&Face>, round: CornerRadius, c: Color32, fade: f32) {
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    p.rect_filled(r, round, crate::looks::deep(ui));
    p.rect_filled(r, round, c.gamma_multiply(0.07));
    let Some(f) = face.filter(|f| !f.rows.is_empty()) else {
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            icon::MUSIC_NOTES,
            FontId::proportional(34.),
            c.gamma_multiply(0.55 * fade),
        );
        return;
    };
    let inner = r.shrink2(vec2(14., 13.));
    let h = (inner.height() / f.rows.len() as f32).min(17.);
    let top = inner.center().y - h * f.rows.len() as f32 / 2.;
    for (i, (color, clips)) in f.rows.iter().enumerate() {
        for [at, len] in clips {
            p.rect_filled(
                Rect::from_min_size(
                    pos2(inner.left() + at * inner.width(), top + i as f32 * h),
                    vec2((len * inner.width() - 1.5).max(1.5), (h - 2.5).max(1.5)),
                ),
                2,
                PAL[color % 8].gamma_multiply(0.85 * fade),
            );
        }
    }
}
fn about(f: Option<&Face>, age: Option<u64>) -> String {
    let when = age.map_or("File not found".into(), ago);
    match f {
        Some(f) => format!(
            "{when}  ·  {:.0} BPM  ·  {} track{}  ·  {} bar{}",
            f.bpm,
            f.tracks,
            if f.tracks == 1 { "" } else { "s" },
            f.bars,
            if f.bars == 1 { "" } else { "s" },
        ),
        None => when,
    }
}
fn title(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into()
}
fn menu(r: &Response, path: &Path, todo: &mut Option<Do>) {
    r.context_menu(|ui| {
        if ui.key_button("Open").clicked() {
            *todo = Some(Do::Open(path.into()));
            ui.close_menu();
        }
        if ui.key_button("Show in folder").clicked() {
            *todo = Some(Do::Show(path.into()));
            ui.close_menu();
        }
        if ui
            .key_button("Remove from this list")
            .on_hover_text("The project itself is not deleted")
            .clicked()
        {
            *todo = Some(Do::Forget(path.into()));
            ui.close_menu();
        }
    });
}

impl Studio {
    pub fn note_face(&mut self) {
        let Some(path) = self.path.clone() else { return };
        let recent = &self.prefs.recent;
        self.prefs
            .faces
            .retain(|f| f.path != path && recent.contains(&f.path));
        self.prefs.faces.push(Face::new(path, &self.p));
    }
    pub fn welcome(&mut self, ctx: &Context) {
        let ac = self.accent();
        self.launch_rail(ctx, ac);
        let back = ctx.style().visuals.extreme_bg_color;
        let mut todo = None;
        CentralPanel::default()
            .frame(egui::Frame::NONE.fill(back))
            .show(ctx, |ui| {
                let all = ui.max_rect();
                // A breath of the main color from above.
                let mut glow = Mesh::default();
                let bottom = all.top() + 300.;
                for (x, y, c) in [
                    (all.left(), all.top(), ac.gamma_multiply(0.13)),
                    (all.right(), all.top(), ac.gamma_multiply(0.03)),
                    (all.left(), bottom, Color32::TRANSPARENT),
                    (all.right(), bottom, Color32::TRANSPARENT),
                ] {
                    glow.colored_vertex(pos2(x, y), c);
                }
                glow.add_triangle(0, 1, 2);
                glow.add_triangle(1, 2, 3);
                ui.painter().add(glow);
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    let side = if all.width() > 900. { 44. } else { 24. };
                    egui::Frame::NONE
                        .inner_margin(Margin::symmetric(side as i8, 36))
                        .show(ui, |ui| self.launch_page(ui, ac, &mut todo));
                });
            });
        match todo {
            Some(Do::Open(path)) => self.import(path, 0.),
            Some(Do::Show(path)) => library::reveal(&path),
            Some(Do::Forget(path)) => {
                self.prefs.recent.retain(|p| *p != path);
                self.prefs.faces.retain(|f| f.path != path);
                if !cfg!(test) {
                    self.persist();
                }
            }
            None => {}
        }
        self.dialogs(ctx);
    }
    fn launch_rail(&mut self, ctx: &Context, ac: Color32) {
        SidePanel::left("launch")
            .exact_width(236.)
            .resizable(false)
            .show(ctx, |ui| {
                ui.add_space(26.);
                ui.horizontal(|ui| {
                    ui.add_space(10.);
                    let logo = ctx
                        .data_mut(|d| d.get_temp::<TextureHandle>(Id::new("crab")))
                        .unwrap_or_else(|| {
                            let image =
                                ColorImage::from_rgba_unmultiplied([splash::MARK; 2], &splash::crab());
                            let tex = ctx.load_texture("Crab", image, TextureOptions::LINEAR);
                            ctx.data_mut(|d| d.insert_temp(Id::new("crab"), tex.clone()));
                            tex
                        });
                    ui.image((logo.id(), vec2(44., 44.)));
                    ui.add_space(4.);
                    ui.vertical(|ui| {
                        ui.add_space(3.);
                        ui.label(RichText::new("Rustle").strong().size(22.));
                        ui.label(RichText::new(update::VERSION).size(12.).color(sub(ui)));
                    });
                });
                ui.add_space(28.);
                let fresh = self.ready.is_some();
                for (i, (glyph, name)) in [
                    (icon::PLUS, "New project"),
                    (icon::FOLDER_OPEN, "Open project"),
                    (icon::SPARKLE, "Demo song"),
                    (icon::GEAR_SIX, "Settings"),
                    (icon::DOWNLOAD_SIMPLE, "Updates"),
                ]
                .into_iter()
                .enumerate()
                {
                    if i == 3 {
                        ui.add_space(12.);
                    }
                    let main = i == 0;
                    let (r, b) = ui.allocate_exact_size(
                        vec2(ui.available_width(), if main { 44. } else { 38. }),
                        Sense::click(),
                    );
                    let t = ctx.animate_bool_with_time(b.id, b.hovered(), 0.12);
                    let r = r.shrink2(vec2(6., 0.));
                    let p = ui.painter();
                    let ink = if main {
                        p.rect_filled(r, 7, ac.lerp_to_gamma(Color32::WHITE, 0.14 * t));
                        rgb(26, 23, 22)
                    } else {
                        p.rect_filled(r, 7, ac.gamma_multiply(0.16 * t));
                        ui.visuals().text_color()
                    };
                    p.text(
                        r.left_center() + vec2(24., 0.),
                        Align2::CENTER_CENTER,
                        glyph,
                        FontId::proportional(18.),
                        if main { ink } else { sub(ui).lerp_to_gamma(ac, t) },
                    );
                    p.text(
                        r.left_center() + vec2(46., 0.),
                        Align2::LEFT_CENTER,
                        name,
                        FontId::proportional(14.5),
                        ink,
                    );
                    if i == 4 && fresh {
                        p.circle_filled(r.right_center() - vec2(16., 0.), 4., ac);
                    }
                    if b.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        match i {
                            1 => {
                                if let Some(x) = open_dialog().pick_file() {
                                    self.import(x, 0.)
                                }
                            }
                            3 => self.settings = true,
                            4 => self.updates = true,
                            _ => self.create_project(i == 2),
                        }
                    }
                    ui.add_space(3.);
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.add_space(14.);
                    if self.status != "Ready" {
                        ui.horizontal_wrapped(|ui| {
                            ui.add_space(10.);
                            ui.label(RichText::new(&self.status).size(12.).color(sub(ui)));
                        });
                    }
                });
            });
    }
    fn launch_page(&mut self, ui: &mut Ui, ac: Color32, todo: &mut Option<Do>) {
        let ctx = ui.ctx().clone();
        let ink = ui.visuals().text_color();
        let soft = sub(ui);
        let recent = self.prefs.recent.clone();
        let faces = self.prefs.faces.clone();
        let face = |p: &Path| faces.iter().find(|f| f.path == p);
        ui.label(
            RichText::new(if recent.is_empty() { "Welcome to Rustle" } else { "Welcome back" })
                .size(30.)
                .strong(),
        );
        ui.label(
            RichText::new(if recent.is_empty() {
                "Start your first project, or look around in the demo song."
            } else {
                "Pick up where you left off."
            })
            .size(14.5)
            .color(soft),
        );
        ui.add_space(22.);
        let wide = ui.available_width();
        let Some(last) = recent.first() else {
            // Nothing yet: two large ways in.
            let w = (wide - 16.) / 2.;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.;
                for (demo, glyph, name, text) in [
                    (false, icon::PLUS, "New project", "Choose a folder for songs and recordings"),
                    (true, icon::SPARKLE, "Demo song", "A finished song to play with"),
                ] {
                    let (r, b) = ui.allocate_exact_size(vec2(w, 190.), Sense::click());
                    let t = ctx.animate_bool_with_time(b.id, b.hovered(), 0.14);
                    let p = ui.painter();
                    p.rect_filled(r, 10, ui.visuals().panel_fill);
                    p.rect_filled(r, 10, ac.gamma_multiply(0.05 + 0.07 * t));
                    p.rect_stroke(r, 10, (1., ac.gamma_multiply(0.2 + 0.6 * t)), StrokeKind::Inside);
                    let at = r.center() - vec2(0., 32.);
                    p.circle_filled(at, 25., ac);
                    p.text(at, Align2::CENTER_CENTER, glyph, FontId::proportional(23.), rgb(26, 23, 22));
                    p.text(at + vec2(0., 48.), Align2::CENTER_CENTER, name, FontId::proportional(17.), ink);
                    p.text(at + vec2(0., 72.), Align2::CENTER_CENTER, text, FontId::proportional(13.), soft);
                    if b.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.create_project(demo);
                    }
                }
            });
            ui.add_space(20.);
            ui.horizontal(|ui| self.recover(ui));
            return;
        };
        // The last project, large.
        let (r, b) = ui.allocate_exact_size(vec2(wide, 176.), Sense::click());
        let t = ctx.animate_bool_with_time(b.id, b.hovered(), 0.14);
        let age = saved(&ctx, last);
        ui.painter().rect_filled(r, 10, ui.visuals().panel_fill);
        let split = (wide * 0.42).clamp(230., 380.);
        let picture = Rect::from_min_max(pos2(r.left() + split, r.top()), r.max);
        let round = CornerRadius { nw: 0, sw: 0, ne: 10, se: 10 };
        let fade = if age.is_some() { 1. } else { 0.35 };
        art(ui, picture, face(last), round, ac, fade);
        let p = ui.painter();
        p.rect_stroke(r, 10, (1., ac.gamma_multiply(0.12 + 0.7 * t)), StrokeKind::Inside);
        let (x, w) = (r.left() + 22., split - 40.);
        line(p, pos2(x, r.top() + 20.), "LAST PROJECT", 11., ac, w);
        line(p, pos2(x, r.top() + 38.), &title(last), 23., ink, w);
        line(p, pos2(x, r.top() + 71.), &about(face(last), age), 12.5, soft, w);
        let go = Rect::from_min_size(pos2(x, r.bottom() - 58.), vec2(128., 36.));
        if age.is_some() {
            p.rect_filled(go, 7, ac.lerp_to_gamma(Color32::WHITE, 0.14 * t));
            p.text(
                go.center(),
                Align2::CENTER_CENTER,
                format!("{}  Continue", icon::PLAY),
                FontId::proportional(14.),
                rgb(26, 23, 22),
            );
        }
        menu(&b, last, todo);
        if b.on_hover_text(last.display().to_string()).clicked() && age.is_some() {
            *todo = Some(Do::Open(last.clone()));
        }
        ui.add_space(26.);
        let id = Id::new("launch-find");
        let mut find = ctx.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Recent projects").size(18.).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if recent.len() > 4 {
                    ui.add(
                        TextEdit::singleline(&mut find)
                            .hint_text("Search projects…")
                            .margin(vec2(10., 7.))
                            .desired_width(180.)
                            .background_color(ui.visuals().panel_fill),
                    );
                    ui.add_space(8.);
                }
                self.recover(ui);
            });
        });
        ctx.data_mut(|d| d.insert_temp(id, find.clone()));
        ui.add_space(10.);
        let want = find.trim().to_lowercase();
        let shown: Vec<_> = recent
            .iter()
            .skip(want.is_empty() as usize)
            .filter(|p| title(p).to_lowercase().contains(&want))
            .collect();
        if shown.is_empty() {
            ui.add_space(14.);
            ui.label(
                RichText::new(if want.is_empty() {
                    "Your other projects will show up here."
                } else {
                    "No project with that name."
                })
                .color(soft),
            );
        }
        let gap = 16.;
        let columns = ((wide + gap) / (230. + gap)).floor().clamp(1., 5.) as usize;
        let w = (wide - gap * (columns - 1) as f32) / columns as f32;
        for row in shown.chunks(columns) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &path in row {
                    let (r, b) = ui.allocate_exact_size(vec2(w, 176.), Sense::click());
                    let t = ctx.animate_bool_with_time(b.id, b.hovered(), 0.14);
                    let age = saved(&ctx, path);
                    let fade = if age.is_some() { 1. } else { 0.35 };
                    let r = r.translate(vec2(0., -2. * t));
                    ui.painter().rect_filled(r, 9, ui.visuals().panel_fill);
                    let picture = Rect::from_min_size(r.min, vec2(w, 112.));
                    let round = CornerRadius { nw: 9, ne: 9, sw: 0, se: 0 };
                    let f = face(path);
                    art(ui, picture, f, round, ac, fade);
                    let p = ui.painter();
                    p.rect_stroke(r, 9, (1., ac.gamma_multiply(0.8 * t)), StrokeKind::Inside);
                    let ink = ink.gamma_multiply(0.4 + 0.6 * fade);
                    let at = picture.left_bottom() + vec2(14., 11.);
                    line(p, at, &title(path), 15., ink, w - 28.);
                    let mut text = age.map_or("File not found".into(), ago);
                    if let Some(f) = f {
                        text += &format!("  ·  {:.0} BPM", f.bpm);
                    }
                    line(p, at + vec2(0., 23.), &text, 12., soft, w - 28.);
                    menu(&b, path, todo);
                    let b = b.on_hover_text(path.display().to_string());
                    if b.on_hover_cursor(CursorIcon::PointingHand).clicked() && age.is_some() {
                        *todo = Some(Do::Open(path.clone()));
                    }
                }
            });
            ui.add_space(gap - ui.spacing().item_spacing.y);
        }
    }
    // Copies that Rustle keeps by itself. Only the ones that exist are offered.
    fn recover(&mut self, ui: &mut Ui) {
        for (label, name) in [
            ("Recover autosave", "Autosave.rustle"),
            ("Previous autosave", "Autosave.rustle.bak"),
        ] {
            let file = home().join(name);
            let Some(age) = saved(ui.ctx(), &file) else {
                continue;
            };
            let text = format!("{}  {label}", icon::CLOCK_COUNTER_CLOCKWISE);
            if ui.key_button(text).on_hover_text(ago(age)).clicked() {
                self.import(file, 0.);
            }
        }
    }
    // Example projects for the pictures of this screen.
    #[cfg(feature = "png")]
    pub fn show_launch(&mut self) {
        let dir = std::env::temp_dir().join("RustlePictures").join("projects");
        let _ = fs::create_dir_all(&dir);
        self.prefs.recent.clear();
        self.prefs.faces.clear();
        let names = [
            "Neon Light", "Rainy Tape", "Sunday Drive", "Paper Moon", "Low Tide", "Lost Demo",
            "A Very Long Project Name That Does Not Fit On Its Card",
        ];
        for (i, name) in names.into_iter().enumerate() {
            let path = dir.join(format!("{name}.rustle"));
            if i != 5 {
                let _ = fs::write(&path, "");
            }
            let mut f = Face::new(path.clone(), &self.p);
            f.bpm += i as f32 * 7.;
            let n = f.rows.len().max(1);
            f.rows.rotate_left(i % n);
            f.rows.truncate((n - i % 4).max(1));
            if i != 4 {
                self.prefs.faces.push(f);
            }
            self.prefs.recent.push(path);
        }
        self.landing = true;
    }
}

#[test]
fn project_cards() {
    assert_eq!(ago(20), "Just now");
    assert_eq!(ago(90), "2 minutes ago");
    assert_eq!(ago(3600), "60 minutes ago");
    assert_eq!(ago(3 * 3600), "3 hours ago");
    assert_eq!(ago(100000), "Yesterday");
    assert_eq!(ago(40 * 86400), "1 month ago");
    let mut s = Studio::new(None);
    s.p = Project::demo();
    for name in ["a", "b", "a"] {
        s.path = Some(PathBuf::from(format!("{name}.rustle")));
        s.remember();
    }
    assert_eq!(s.prefs.faces.len(), 2);
    let f = &s.prefs.faces[1];
    assert!(f.path == Path::new("a.rustle") && f.tracks == s.p.tracks.len());
    assert!(f.rows.iter().flat_map(|r| &r.1).all(|c| c[0] >= 0. && c[0] + c[1] <= 1.001));
    // The first screen draws at the smallest window with and without projects.
    s.landing = true;
    for _ in 0..2 {
        let ctx = Context::default();
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(888., 600.))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| s.welcome(ctx));
        s.prefs.recent.clear();
    }
}
