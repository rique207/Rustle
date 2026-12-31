use super::*;
use egui::*;
use egui_phosphor::regular as icon;
pub const PAL: [Color32; 8] = [
    rgb(255, 159, 104),
    rgb(241, 130, 113),
    rgb(249, 202, 100),
    rgb(145, 134, 255),
    rgb(89, 190, 255),
    rgb(241, 131, 197),
    rgb(181, 218, 101),
    rgb(229, 105, 125),
];
pub const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
pub fn wash(p: &Painter, r: Rect, top: Color32, bottom: Color32) {
    if !r.is_positive() {
        return;
    }
    let mut mesh = Mesh::default();
    for (pos, c) in [
        (r.left_top(), top),
        (r.right_top(), top),
        (r.right_bottom(), bottom),
        (r.left_bottom(), bottom),
    ] {
        mesh.colored_vertex(pos, c);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));
}
pub fn relief(p: &Painter, r: Rect) {
    wash(
        p,
        r,
        Color32::from_rgba_premultiplied(3, 3, 3, 3),
        Color32::from_black_alpha(14),
    );
    p.hline(
        r.x_range(),
        r.top(),
        (1., Color32::from_rgba_premultiplied(5, 5, 5, 5)),
    );
    p.hline(r.x_range(), r.bottom(), (1., Color32::from_black_alpha(42)));
}
pub fn sub(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        rgb(156, 163, 175)
    } else {
        rgb(85, 94, 115)
    }
}
pub fn txt(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).strong().color(sub(ui)).size(11.));
}
pub fn finish(ui: &Ui, r: Response) -> Response {
    if ui.is_rect_visible(r.rect) {
        let a = Color32::from_rgba_premultiplied(4, 4, 4, 4);
        let b = Color32::from_black_alpha(13);
        let (t, d) = if r.is_pointer_button_down_on() {
            (b, a)
        } else {
            (a, b)
        };
        wash(ui.painter(), r.rect.shrink(1.), t, d);
    }
    r
}
pub trait StudioButton {
    fn choice<T: PartialEq>(
        &mut self,
        val: &mut T,
        new: T,
        label: impl Into<WidgetText>,
    ) -> Response;
    fn tab_button(&mut self, on: bool, label: impl Into<WidgetText>) -> Response;
    fn enabled_button(&mut self, on: bool, button: Button<'_>) -> Response;

    fn key_button(&mut self, label: impl Into<WidgetText>) -> Response;
}
impl StudioButton for Ui {
    fn choice<T: PartialEq>(
        &mut self,
        val: &mut T,
        new: T,
        label: impl Into<WidgetText>,
    ) -> Response {
        let r = self.selectable_value(val, new, label);
        finish(self, r)
    }
    fn tab_button(&mut self, on: bool, label: impl Into<WidgetText>) -> Response {
        let r = self.selectable_label(on, label);
        finish(self, r)
    }
    fn enabled_button(&mut self, on: bool, button: Button<'_>) -> Response {
        let r = self.add_enabled(on, button);
        finish(self, r)
    }
    fn key_button(&mut self, label: impl Into<WidgetText>) -> Response {
        let r = self.button(label);
        finish(self, r)
    }
}
pub fn button(ui: &mut Ui, label: &str, on: bool, c: Color32) -> Response {
    let glyph = label.chars().count() == 1;
    let (r, response) = ui.allocate_exact_size(
        vec2(
            if glyph {
                30.
            } else {
                label.len() as f32 * 7. + 16.
            },
            29.,
        ),
        Sense::click(),
    );
    let p = ui.painter();
    if on || response.hovered() {
        p.rect_filled(
            r,
            6,
            if on {
                c
            } else {
                ui.visuals().widgets.inactive.bg_fill
            },
        );
        relief(p, r.shrink(2.));
    }
    p.text(
        r.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(if glyph { 18. } else { 13. }),
        if on {
            rgb(26, 23, 22)
        } else {
            ui.visuals().text_color()
        },
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}
pub fn meter(ui: &mut Ui, x: f32, w: f32, c: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(w, 6.), Sense::hover());
    ui.painter()
        .rect_filled(r, 2, ui.visuals().extreme_bg_color);
    ui.painter().rect_filled(
        Rect::from_min_size(r.min, vec2(w * x.clamp(0., 1.).sqrt(), 6.)),
        2,
        if x >= 1. { PAL[7] } else { c },
    );
}
impl Studio {
    pub fn accent(&self) -> Color32 {
        PAL[self.prefs.accent % 8]
    }
    fn top(&mut self, ui: &mut Ui) {
        let ac = self.accent();
        let strip = ui.max_rect().expand2(vec2(9., 3.));
        ui.painter().rect_filled(strip, 0, ui.visuals().panel_fill);
        relief(ui.painter(), strip);
        ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        let width = ui.available_width();
        let small = width < 1150.;
        let mid = strip.center().x;
        let y = ui.max_rect().top() + 14.;
        ui.allocate_ui_with_layout(vec2(width,28.),Layout::left_to_right(Align::Center),|ui|{
            ui.add_space(10.);
            ui.menu_button("File", |ui| {
                if ui.key_button("New project").clicked() {
                    self.create_project(false);
                    ui.close_menu()
                }
                if ui.key_button("Neon Light  ·  demo").clicked() {
                    self.create_project(true);
                    ui.close_menu()
                }
                if ui.key_button("Open…    Ctrl O").clicked() {
                    if let Some(x) = open_dialog().pick_file() {
                        self.import(x, 0.)
                    }
                    ui.close_menu()
                }
                if ui.key_button("Recover autosave").clicked() {
                    self.import(home().join("Autosave.rustle"), 0.);
                    ui.close_menu()
                }
                if ui.key_button("Import audio / MIDI").clicked() {
                    self.browse();
                    ui.close_menu()
                }
                if ui.key_button("Export MIDI").clicked() {
                    if let Some(x) = FileDialog::new().add_filter("MIDI", &["mid"]).save_file() {
                        self.status = midi::write(&x, &self.p)
                            .map(|_| "MIDI saved".into())
                            .unwrap_or_else(|e| e)
                    }
                    ui.close_menu()
                }
                ui.separator();
                if ui.key_button("Save    Ctrl S").clicked(){self.save(false);ui.close_menu()}
                if ui.key_button("Save as…").clicked(){self.save(true);ui.close_menu()}
                if ui.key_button("Export mix…    Ctrl E").clicked(){self.export=true;ui.close_menu()}
                ui.separator();
                if ui.key_button("Settings…").clicked(){self.settings=true;ui.close_menu()}
                if ui.key_button("Insert effect    F8").clicked() {
                    self.plugins = true;
                    ui.close_menu()
                }
            });
            ui.menu_button("View", |ui| {
                ui.checkbox(&mut self.notepad, "Project notes");
                if ui.key_button("Video monitor…").clicked() {
                    if self.preparing.is_none(){
                        if let Some(file)=FileDialog::new().set_title("Open reference video").add_filter("Video", &["mp4","mov","mkv","avi","webm","m4v"]).pick_file(){
                          if self.prefs.ffmpeg.is_file() && self.prefs.ffmpeg!=video::backend(){
                            self.video=Some(video::Screen::open(self.prefs.ffmpeg.clone(),file));
                          }else if video::backend().is_file() || confirm("Download video support once? Rustle will download FFmpeg (39 MB from PyPI), verify it and keep it locally for offline use."){
                            let (tx,rx)=channel();self.preparing=Some((file,rx));
                            std::thread::spawn(move||{let _=tx.send(video::prepare());});
                          }
                        }
                    }
                    ui.close_menu();
                }
                ui.checkbox(&mut self.library, "Library");
                ui.checkbox(&mut self.inspect, "Inspector");
                let mut lower = !self.expanded;
                if ui.checkbox(&mut lower, "Editors and mixer").changed() {
                    self.expanded = !lower;
                }
                ui.separator();
                ui.label("Open in separate window");
                for (i, name) in ["Library", "Inspector", "Editors and mixer", "Playlist"]
                    .iter()
                    .enumerate()
                {
                    if ui.checkbox(&mut self.prefs.floating[i], *name).changed() {
                        match i {
                            0 => self.library = true,
                            1 => self.inspect = true,
                            2 => self.expanded = false,
                            _ => {}
                        }
                    }
                }
                ui.separator();
                ui.checkbox(&mut self.prefs.reverse, "Swap side panels");
                ui.checkbox(&mut self.prefs.above, "Editors above Playlist");
                if ui.key_button("Reset layout").clicked() {
                    self.prefs.floating = [false; 4];
                    self.prefs.reverse = false;
                    self.prefs.above = false;
                    self.library = true;
                    self.inspect = false;
                    self.expanded = false;
                    ui.close_menu();
                }
            });
            ui.menu_button("Edit",|ui|{
              for (index,title) in ["Undo        Ctrl Z","Redo        Ctrl Y","Rename track    F2"].iter().enumerate(){
                 if ui.key_button(*title).clicked(){match index{0=>self.undo(false),1=>self.undo(true),_ if !self.p.tracks.is_empty()=>self.rename_track(),_=>{}};ui.close_menu();}
              }
            });
            if ui.key_button("Settings").clicked(){self.settings=true;self.config_tab=0;}
            if ui.key_button("Help").clicked(){self.nav.guide=true;}
            let heading=self.p.title.chars().take((width/28.).min(45.) as usize).collect::<String>();
            if width>860.{ui.painter().text(pos2(mid,y),Align2::CENTER_CENTER,heading,FontId::proportional(15.),ui.visuals().text_color());}
            ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
              ui.add_space(10.);
              if ui.key_button(if self.ready.is_some(){"Update available"}else{"Updates"}).clicked(){self.settings=true;self.config_tab=2;if self.ready.is_none(){self.check_update()}}
              if ui.key_button(format!("{}  Notes",icon::NOTE_PENCIL)).clicked(){self.notepad=!self.notepad;}
              if ui.key_button(format!("{}  Plugins",icon::PLUG)).clicked(){self.plugins=true;}
            });
        });
        let band = Rect::from_min_max(pos2(strip.left(), y + 16.), strip.max);
        ui.painter()
            .rect_filled(band, 0, sub(ui).gamma_multiply(0.085));
        ui.allocate_ui_with_layout(
            vec2(width, 44.),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 3.;
                ui.add_space(8.);
                for (j, (glyph, hint)) in [
                    (icon::FOLDER_OPEN, "Browser"),
                    (icon::GRID_FOUR, "Channel Rack • F6"),
                    (icon::PIANO_KEYS, "Piano Roll • F7"),
                    (icon::FADERS, "Mixer • F9"),
                    (icon::SLIDERS, "Inspector"),
                ]
                .into_iter()
                .enumerate()
                {
                    let active = match j {
                        0 => self.library,
                        4 => self.inspect,
                        _ => !self.expanded && self.tab + 1 == j,
                    };
                    if button(ui, glyph, active, ac).on_hover_text(hint).clicked() {
                        match j {
                            0 => self.library = !self.library,
                            4 => self.inspect = !self.inspect,
                            _ => {
                                self.expanded = active;
                                self.tab = j - 1;
                                self.nav.piano = self.tab == 1;
                            }
                        }
                    }
                }
                if width > 1050. {
                    ui.separator();
                    if button(ui, icon::ARROW_U_UP_LEFT, false, ac)
                        .on_hover_text("Undo")
                        .clicked()
                    {
                        self.undo(false)
                    }
                    if button(ui, icon::ARROW_U_UP_RIGHT, false, ac)
                        .on_hover_text("Redo")
                        .clicked()
                    {
                        self.undo(true)
                    }
                }
                ui.add_space((mid - 295. - ui.cursor().min.x).max(0.));
                ui.spacing_mut().item_spacing.x = 2.;
                let rec = self.recording();
                if !rec
                    && button(
                        ui,
                        if self.pattern_mode { " PAT " } else { "SONG" },
                        self.pattern_mode,
                        ac,
                    )
                    .on_hover_text("Toggle pattern or arrangement")
                    .clicked()
                {
                    self.pattern_mode = !self.pattern_mode;
                    self.sync = true;
                    self.seek(0.)
                }
                let playing = self.playing();
                for (j, hint) in [
                    "Stop • return to start",
                    "Play / Pause • Space",
                    "Record • Ctrl + R",
                ]
                .iter()
                .enumerate()
                {
                    let (r, b) = ui.allocate_exact_size(vec2(40., 38.), Sense::click());
                    let p = ui.painter();
                    let o = r.center();
                    let ink = if j == 1 {
                        rgb(25, 23, 22)
                    } else {
                        ui.visuals().text_color()
                    };
                    p.rect_filled(
                        r.shrink2(vec2(0., 2.)),
                        4,
                        if j == 1 {
                            ac
                        } else if b.hovered() {
                            ui.visuals().widgets.inactive.bg_fill
                        } else {
                            ui.visuals().extreme_bg_color
                        },
                    );
                    if j == 0 {
                        p.rect_filled(Rect::from_center_size(o, Vec2::splat(10.)), 2, ink);
                    } else if j == 2 {
                        p.circle_filled(o, if rec { 11. } else { 6. }, PAL[7]);
                    } else if playing {
                        for x in [-3.5, 3.5] {
                            p.rect_filled(
                                Rect::from_center_size(o + vec2(x, 0.), vec2(4., 14.)),
                                1,
                                ink,
                            );
                        }
                    } else {
                        p.add(Shape::convex_polygon(
                            vec![o + vec2(-4., -8.), o + vec2(8., 0.), o + vec2(-4., 8.)],
                            ink,
                            Stroke::NONE,
                        ));
                    }
                    if b.on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(*hint)
                        .clicked()
                    {
                        match j {
                            0 => self.stop(),
                            1 => self.play(),
                            _ => self.record(),
                        }
                    }
                }
                if let Some(a) = &self.a {
                    for (label, hint, v) in [
                        (icon::REPEAT, "Loop", &a.state.looping),
                        (icon::METRONOME, "Metronome", &a.state.metro),
                    ] {
                        if button(ui, label, v.load(Relaxed), ac)
                            .on_hover_text(hint)
                            .clicked()
                        {
                            v.fetch_xor(true, Relaxed);
                        }
                    }
                }
                ui.add_space(6.);
                ui.scope(|ui| {
                    ui.style_mut().override_font_id = Some(FontId::monospace(17.));
                    let tempo = ui.add_enabled(
                        !self.recording(),
                        DragValue::new(&mut self.p.bpm)
                            .range(20.0..=400.)
                            .speed(0.1)
                            .fixed_decimals(1),
                    );
                    if tempo.changed() {
                        self.pause_for_edit();
                        self.seek(self.head);
                        self.changed = true;
                    }
                });
                txt(ui, "BPM");
                ui.separator();
                let ms = (self.head * 15000. / self.p.bpm) as usize;
                let (r, _) = ui.allocate_exact_size(vec2(166., 44.), Sense::hover());
                let p = ui.painter();
                let fg = ui.visuals().text_color();
                p.text(
                    r.left_center() + vec2(10., -7.),
                    Align2::LEFT_CENTER,
                    format!("{:02}:{:02}", ms / 60000, ms / 1000 % 60),
                    FontId::monospace(25.),
                    fg,
                );
                p.text(
                    r.left_center() + vec2(86., -6.),
                    Align2::LEFT_CENTER,
                    format!(".{:03}", ms % 1000),
                    FontId::monospace(20.),
                    fg,
                );
                p.text(
                    r.left_center() + vec2(12., 13.),
                    Align2::LEFT_CENTER,
                    format!(
                        "BAR  {:03}      BEAT  {}      4/4",
                        self.head as usize / 16 + 1,
                        self.head as usize / 4 % 4 + 1
                    ),
                    FontId::proportional(10.5),
                    sub(ui),
                );
                if !small {
                    ui.label(RichText::new(icon::SPEAKER_HIGH).size(18.));
                    ui.spacing_mut().slider_width = 74.;
                    self.changed |= ui
                        .add(Slider::new(&mut self.p.master, 0.0..=1.5).show_value(false))
                        .on_hover_text("Master output")
                        .changed();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(12.);
                    if button(ui, "  Export  ", true, ac).clicked() {
                        self.export = true
                    }
                });
            },
        );
    }
    pub fn grip(&mut self, ui: &mut Ui, i: usize, title: &str) {
        let floating = ui.ctx().viewport_id() != ViewportId::ROOT;
        let r = ui
            .add(
                Label::new(
                    RichText::new(format!("{}  {title}", icon::DOTS_SIX_VERTICAL))
                        .strong()
                        .size(14.),
                )
                .sense(Sense::click_and_drag()),
            )
            .on_hover_cursor(CursorIcon::Grab)
            .on_hover_text("Drag to detach • Double-click to toggle");
        if r.double_clicked() {
            self.prefs.floating[i] = !floating;
        }
        if r.drag_started() {
            if floating {
                ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
            } else {
                self.prefs.floating[i] = true;
                self.drag_panel = Some(i);
            }
        }
    }
    pub fn audition(&mut self, t: Track) {
        let mut p = Project::blank();
        p.bpm = self.p.bpm;
        p.tracks = vec![t];
        p.master = 0.55;
        if let Some(a) = &self.a {
            let mut e = engine::Engine::new(&p, a.hz);
            let frames = (0..e.len.min(6 * a.hz as u64))
                .map(|n| e.frame(n, false))
                .collect();
            if let Ok(mut preview) = a.audition.lock() {
                *preview = Some((frames, 0));
            }
        }
    }
    fn inspector(&mut self, ui: &mut Ui) {
        if self.p.tracks.is_empty() {
            ui.label("Select a track");
            return;
        }
        self.grip(ui, 1, "Inspector");
        let i = self.sel;

        let mut change = false;
        let t = &mut self.p.tracks[i];
        let c = PAL[t.color];
        ui.add_space(6.);
        ui.horizontal(|ui| {
            txt(ui, &format!("TRACK  {:02}", i + 1));
            ui.label(RichText::new(format!("{:?}", t.sound)).color(c));
        });
        change |= ui.text_edit_singleline(&mut t.name).changed();
        ui.horizontal(|ui| {
            for (j, col) in PAL.iter().enumerate() {
                let (r, b) = ui.allocate_exact_size(vec2(15., 18.), Sense::click());
                ui.painter()
                    .circle_filled(r.center(), if j == t.color { 7. } else { 5. }, *col);
                if b.clicked() {
                    t.color = j;
                    change = true
                }
            }
        });
        ui.add_space(4.);
        meter(
            ui,
            self.peaks.get(i).copied().unwrap_or(0.),
            ui.available_width(),
            c,
        );
        ui.add_space(6.);
        ui.spacing_mut().slider_width = 93.;
        macro_rules! slide {
            ($name:expr,$v:expr,$a:expr,$b:expr) => {{
                ui.horizontal(|ui| {
                    ui.add_sized([57., 20.], Label::new($name));
                    change |= ui.add(Slider::new($v, $a..=$b).max_decimals(2)).changed()
                });
            }};
        }
        ui.horizontal(|ui| {
            change |= dial(ui, "Volume", &mut t.level, 0., 2., 0.75, c);
            change |= dial(ui, "Pan", &mut t.pan, -1., 1., 0., c);
            change |= dial(ui, "Pitch", &mut t.pitch, -24., 24., 0., c);
        });
        slide!("Swing", &mut t.swing, 0., 0.45);
        let mut open_synth = false;
        if let Some(slot) = &t.instrument {
            ui.separator();
            ui.label(RichText::new(&slot.name).color(c).strong());
            open_synth =
                slot.native().is_some() && ui.key_button("Open sounds and controls").clicked();
        } else if t.sound == Sound::Keys {
            ui.separator();
            ui.label(RichText::new("Rustle   /   Prism").color(c).strong());
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 65.), Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, 5, ui.visuals().extreme_bg_color);
            let phase = if self.a.as_ref().is_some_and(|a| a.state.run.load(Relaxed)) {
                ui.input(|s| s.time) as f32 * 2.
            } else {
                0.
            };
            for j in 0..3 {
                p.add(Shape::line(
                    (0..=120)
                        .map(|k| {
                            let a = k as f32 / 120.;
                            let x = phase + 12. * a + j as f32 * 0.15;
                            let y = match t.patch {
                                1 => (x + 2.6 * (2. * x).sin()).sin(),
                                2 => x.sin() * (a * 3.).sin(),
                                3 => 0.65 * x.sin() + 0.3 * (3. * x).sin(),
                                _ => (x.sin() + 0.25 * (2. * x).sin()) * 0.85,
                            };
                            pos2(rect.left() + rect.width() * a, rect.center().y + y * 23.)
                        })
                        .collect(),
                    (1.5, c.gamma_multiply(1. - 0.3 * j as f32)),
                ));
            }
            ui.horizontal_wrapped(|ui| {
                for (k, label) in ["Felt", "FM", "Pad", "Organ"].iter().enumerate() {
                    change |= ui.choice(&mut t.patch, k as u8, *label).changed();
                }
            });
        }
        if t.sound == Sound::Sample {
            ui.separator();
            txt(ui, "SAMPLER");
            slide!("Start", &mut t.start, 0., t.end);
            slide!("End", &mut t.end, t.start, 1.);
            change |= ui.checkbox(&mut t.rev, "Reverse audio").changed();
        }
        if let Some(cl) = self.clip.and_then(|j| t.clips.get(j)) {
            let src = cl.source.as_deref().unwrap_or(t);
            if src.sound == Sound::Sample
                && ui
                    .key_button("Pitch editor…")
                    .on_hover_text("Analyze a monophonic clip and tune notes")
                    .clicked()
            {
                self.pitch_editor = Some(crate::pitch::Pitch::new(i, cl, src, self.p.bpm));
            }
        }
        if let Some(cl) = self.clip.and_then(|j| t.clips.get_mut(j)) {
            ui.separator();
            txt(ui, "CLIP");
            slide!("Gain", &mut cl.gain, 0., 2.);
            slide!("Fade in", &mut cl.fade, 0., cl.len);
            slide!("Fade out", &mut cl.out, 0., cl.len);
            slide!("Curve", &mut cl.curve, 0.2, 4.);
            slide!("Steps", &mut cl.len, 0.25, t.size.max(16.));
        }
        if let Some(n) = self.note.and_then(|k| t.patterns[self.pat].get_mut(k)) {
            ui.separator();
            txt(ui, "NOTE");
            slide!("Velocity", &mut n.vel, 0., 1.);
            slide!("Pan", &mut n.pan, -1., 1.);
            slide!("Length", &mut n.len, 0.125, t.size);
            slide!("Chance", &mut n.chance, 0., 1.);
            change |= ui
                .add(Slider::new(&mut n.repeat, 1..=8).text("Repeat"))
                .changed();
        }
        ui.add_space(8.);
        ui.separator();
        if ui.key_button("Track effects").clicked() {
            self.tab = 2;
            self.expanded = false;
            self.fx.master = false;
        }
        self.changed |= change;
        if open_synth {
            self.open_panel(i, crate::panels::SYNTH);
        }
    }

    pub fn dialogs(&mut self, ctx: &Context) {
        let mut open = self.settings;
        Window::new("Settings")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(ctx.screen_rect().center())
            .show(ctx, |ui| {
                let width=(ctx.screen_rect().width()-64.).clamp(500.,760.);
                let height=(ctx.screen_rect().height()-110.).clamp(300.,530.);
                ui.set_min_size(vec2(width,height));
                ui.horizontal_top(|ui|{
                    ui.vertical(|ui|{
                        ui.set_width(138.);
                        ui.add_space(8.);
                        let ac=PAL[self.prefs.accent%8];
                        use egui_phosphor::regular as icon;
                        for (i,glyph,name) in [(0,icon::SPEAKER_HIGH,"Audio"),(3,icon::PIANO_KEYS,"MIDI"),(5,icon::FOLDER,"Files & plug-ins"),(1,icon::PALETTE,"Appearance"),(2,icon::ARROWS_CLOCKWISE,"Updates")]{
                            let (r,b)=ui.allocate_exact_size(vec2(134.,34.),Sense::click());
                            let t=ctx.animate_bool_with_time(b.id,self.config_tab==i,0.15);
                            let hot=ctx.animate_bool_with_time(b.id.with(1),b.hovered(),0.12);
                            let p=ui.painter();
                            p.rect_filled(r,6,ac.gamma_multiply(0.18*t+0.07*hot));
                            p.rect_filled(Rect::from_center_size(r.left_center()+vec2(2.,0.),vec2(3.,18.*t)),2,ac);
                            let ink=ui.visuals().text_color();
                            p.text(r.left_center()+vec2(21.,0.),Align2::CENTER_CENTER,glyph,FontId::proportional(16.),if t>0.5{ac}else{sub(ui)});
                            p.text(r.left_center()+vec2(37.,0.),Align2::LEFT_CENTER,name,FontId::proportional(13.),ink);
                            if b.on_hover_cursor(CursorIcon::PointingHand).clicked(){self.config_tab=i}
                        }
                        ui.add_space(20.);
                        ui.weak(format!("Rustle {}",update::VERSION));
                    });
                    ui.separator();
                    ui.vertical(|ui|{
                        ui.set_width(width-175.);
                        ScrollArea::vertical().id_salt(("settings",self.config_tab)).max_height(height).show(ui,|ui|{
                        ui.add_space(10.);
                        ui.spacing_mut().item_spacing.y=9.;
                        if matches!(self.config_tab,4|5){
                            ui.heading("Files & plug-ins");
                            ui.label("Effects and VST3 plug-ins");
                            if ui.key_button("Browse and scan plug-ins").clicked(){self.plugins=true;}
                            ui.separator();
                            ui.label("Sample folder");
                            ui.label(self.prefs.folder.display().to_string());
                            if ui.key_button("Choose folder").clicked(){
                                if let Some(dir)=FileDialog::new().pick_folder(){self.prefs.folder=dir;self.refresh();}
                            }
                            ui.separator();
                            ui.label("Converter for MP3 and video (FFmpeg)");
                            if self.prefs.ffmpeg.is_file(){ui.label(self.prefs.ffmpeg.display().to_string());}
                            else if video::backend().is_file(){ui.label("Managed FFmpeg installed");}
                            else{ui.weak("Downloaded and verified on first use.");}
                            ui.horizontal(|ui|{
                                if ui.key_button("Select FFmpeg").clicked(){
                                    if let Some(file)=FileDialog::new().add_filter("FFmpeg",&["exe"]).pick_file(){self.prefs.ffmpeg=file;}
                                }
                                if ui.key_button("Use managed version").clicked(){self.prefs.ffmpeg=PathBuf::new();}
                            });
                            return;
                        }

                if self.config_tab == 3 {
                    ui.heading("MIDI inputs");
                    ui.label("Connected keyboards and controllers");
                    for name in &self.midi.names {
                        ui.label(name);
                    }
                    if self.midi.names.is_empty() {
                        ui.weak("No MIDI devices available.");
                    }
                    ui.checkbox(&mut self.midi.record, "Record notes during playback");
                    return;
                }
                if self.config_tab == 0 {
                    ui.heading("Audio interface");
                    ui.horizontal(|ui|{
                        let prev=self.audio_draft.0;
                        ComboBox::from_id_salt("driver")
                            .width(220.)
                            .selected_text(driver::NAMES[prev])
                            .show_ui(ui,|ui|{
                                for (i,name) in driver::NAMES.iter().enumerate(){
                                    ui.choice(&mut self.audio_draft.0,i,*name);
                                }
                            });
                        if ui.key_button("Refresh devices").clicked() || prev!=self.audio_draft.0 {
                            let backend=self.audio_draft.0;
                            if prev!=backend{self.audio_draft=(backend,String::new(),String::new(),0)}
                            self.inputs=driver::devices(backend,true).unwrap_or_default();
                            self.outputs=driver::devices(backend,false).unwrap_or_else(|e|{self.status=e;vec![]});
                            if backend!=4 && self.outputs.is_empty(){self.status="No compatible outputs. Check your driver and PortAudio installation.".into()}
                            else{self.status="Select your devices, then apply.".into()}
                        }
                    });
                    if let Some(a)=&self.a{
                        ui.colored_label(self.accent(),format!("{}   ·   {}   ·   {} Hz",driver::NAMES[self.prefs.driver],a.name,a.hz));
                        let frames=a.state.block_frames.load(Relaxed);
                        if frames>0{
                            let ms=frames as f32*1000./a.hz as f32;
                            ui.weak(format!("{frames} frames   /   {ms:.2} ms per block   /   {:.2} ms render",a.state.render_us.load(Relaxed) as f32/1000.))
                                .on_hover_text("Processing time for the last block. Hardware and round-trip latency are not included.");
                            let late=a.state.overruns.load(Relaxed);let xruns=a.state.xruns.load(Relaxed);
                            if late>0||xruns>0{ui.colored_label(Color32::from_rgb(235,165,86),format!("{late} late blocks   ·   {xruns} stream dropouts. Try a larger buffer."));}
                        }
                    }
                    if self.audio_draft.0==4 {
                        ui.weak("Silent transport. No hardware input or output.");
                    }else{
                        if self.audio_draft.0==1{ui.weak("Requires optional ASIO-enabled PortAudio. Use one device for both directions.");}
                        if self.audio_draft.0==0{ui.weak("Choose a playback device as input to record system audio. Keep monitoring off.");}
                        for (label,v,list,empty) in [
                            ("Output",&mut self.audio_draft.1,&self.outputs,"Default"),
                            ("Input",&mut self.audio_draft.2,&self.inputs,if self.audio_draft.0==0{"Default"}else{"Off"}),
                        ]{
                            ComboBox::from_label(label).width(340.)
                                .selected_text(if v.is_empty(){empty}else{v.as_str()})
                                .show_ui(ui,|ui|{
                                    ui.choice(v,String::new(),empty);
                                    for d in list{ui.choice(v,d.clone(),d);}
                                });
                        }
                    }
                    ComboBox::from_label("Requested buffer")
                        .selected_text(if self.audio_draft.3 == 0 {
                            "Automatic".into()
                        } else {
                            format!("{}", self.audio_draft.3)
                        })
                        .show_ui(ui, |ui| {
                            for n in [0, 32, 64, 128, 256, 512, 1024, 2048] {
                                ui.choice(
                                    &mut self.audio_draft.3,
                                    n,
                                    if n == 0 {
                                        "Automatic".into()
                                    } else {
                                        format!("{n}")
                                    },
                                );
                            }
                        });
                    ui.add_space(8.);
                    ui.label(RichText::new("Recording").size(15.).strong());
                    ui.checkbox(&mut self.prefs.stereo, "Record stereo");
                    if ui
                        .checkbox(
                            &mut self.prefs.monitor,
                            "Monitor while recording · Use headphones",
                        )
                        .changed()
                    {
                        if let Some(a) = &self.a {
                            a.state.monitor.store(self.prefs.monitor, Relaxed)
                        }
                    }
                    ui.checkbox(
                        &mut self.prefs.wet,
                        "Monitor through selected track effects",
                    );
                    ui.checkbox(&mut self.prefs.print, "Print track effects while recording");
                    ui.add(
                        Slider::new(&mut self.prefs.compensation, 0.0..=250.)
                            .suffix(" ms")
                            .text("Advance recording"),
                    )
                    .on_hover_text("Raise this if recordings land late");
                    if ui
                        .enabled_button(!self.recording(), Button::new("Apply audio settings"))
                        .clicked()
                    {
                        let (driver,out,input,buf)=self.audio_draft.clone();

                        let exclusive=self.prefs.driver==1;
                        if exclusive{self.a=None;}
                        match Audio::configured(&self.p,driver,&out,&input,buf){
                            Ok(a)=>{
                                a.state.monitor.store(self.prefs.monitor,Relaxed);
                                a.state.seek.store((self.head*15.*a.hz as f32/self.p.bpm) as u64+1,Relaxed);
                                self.a=Some(a);
                                self.prefs.driver=driver;
                                self.prefs.output=out;self.prefs.input=input;self.prefs.buf=buf;
                                self.status="Audio settings applied".into();
                                self.persist();
                            }
                            Err(e)=>{
                                self.status=e;
                                if exclusive{
                                    self.a=Audio::configured(&self.p,self.prefs.driver,&self.prefs.output,&self.prefs.input,self.prefs.buf).ok();
                                }
                            }
                        }
                    }
                    ui.label(&self.status);
                    ui.separator();
                } else if self.config_tab == 1 {
                    ui.heading("Appearance");
                    ui.add_space(4.);
                    ui.horizontal(|ui| {
                        for (i, (name, back, dark)) in [
                            ("Graphite", rgb(40, 45, 52), rgb(24, 27, 32)),
                            ("Charcoal", rgb(23, 23, 23), rgb(10, 10, 10)),
                            ("Plum", rgb(39, 31, 45), rgb(22, 16, 30)),
                            ("Light", rgb(240, 241, 243), rgb(214, 217, 223)),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let on = if i == 3 {
                                self.prefs.light
                            } else {
                                !self.prefs.light && self.prefs.theme == i
                            };
                            let (r, b) = ui.allocate_exact_size(vec2(124., 96.), Sense::click());
                            let t = ctx.animate_bool_with_time(b.id, on, 0.16);
                            let ac = PAL[self.prefs.accent % 8];
                            let p = ui.painter();
                            let s = Rect::from_min_size(r.min, vec2(124., 72.));
                            p.rect_filled(s, 8, back);
                            p.rect_filled(
                                Rect::from_min_max(s.min + vec2(30., 14.), s.max - vec2(8., 8.)),
                                4,
                                dark,
                            );
                            for (k, w) in [48., 66., 34.].into_iter().enumerate() {
                                p.rect_filled(
                                    Rect::from_min_size(
                                        s.min + vec2(36. + k as f32 * 5., 21. + k as f32 * 13.),
                                        vec2(w, 9.),
                                    ),
                                    2,
                                    if k == 0 { ac } else { PAL[k * 3 + 1] },
                                );
                            }
                            p.rect_stroke(
                                s,
                                8,
                                (
                                    1. + t,
                                    ac.gamma_multiply(if b.hovered() { 0.5_f32.max(t) } else { t }),
                                ),
                                StrokeKind::Outside,
                            );
                            p.text(
                                r.center_bottom(),
                                Align2::CENTER_BOTTOM,
                                name,
                                FontId::proportional(13.),
                                ui.visuals().text_color(),
                            );
                            if b.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                self.prefs.light = i == 3;
                                self.prefs.theme = i
                            }
                        }
                    });
                    ui.add_space(8.);
                    ui.label("Accent color");
                    ui.horizontal(|ui| {
                        for (i, c) in PAL.iter().enumerate() {
                            let (r, b) = ui.allocate_exact_size(vec2(32., 32.), Sense::click());
                            let on = self.prefs.accent % 8 == i;
                            let t = ctx.animate_bool_with_time(b.id, on || b.hovered(), 0.14);
                            ui.painter().circle_filled(r.center(), 9.5 + 1.5 * t, *c);
                            if on {
                                ui.painter()
                                    .circle_stroke(r.center(), 11. + 3. * t, (1.8, *c));
                            }
                            if b.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                self.prefs.accent = i
                            }
                        }
                    });
                    ui.add_space(8.);
                    let mut zoom = ctx.zoom_factor() / 0.9;
                    if ui
                        .add(
                            Slider::new(&mut zoom, 0.84..=1.66)
                                .fixed_decimals(2)
                                .text("Interface size"),
                        )
                        .changed()
                    {
                        self.prefs.scale = zoom * 0.9;
                        ctx.set_zoom_factor(self.prefs.scale)
                    }
                    ui.separator();
                } else {
                    ui.heading("Updates");
                    ui.weak(format!("Installed  /  Rustle {}", update::VERSION));
                    ui.label(&self.upmsg);
                    ui.checkbox(&mut self.prefs.manual, "Ask before installing updates");
                    if ui.button("Check for updates").clicked() { self.check_update(); }
                    ui.hyperlink_to("Read release notes", "https://github.com/rique207/Rustle/releases");
                }
                        });
                    });
                });
            });
        if !open && self.settings {
            self.persist()
        }
        self.settings = open;
        self.fx_dialogs(ctx);
        Window::new("Keyboard shortcuts")
            .open(&mut self.nav.guide)
            .resizable(false)
            .collapsible(false)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(ctx.screen_rect().center())
            .show(ctx, |ui| {
                ui.set_max_width(700.);
                let half = [
                    [
                        (
                            "Playback",
                            &[
                                ("Space", "Play or stop"),
                                ("Ctrl R", "Record"),
                                ("Ctrl L", "Pattern or song"),
                            ][..],
                        ),
                        (
                            "Windows",
                            &[
                                ("F5", "Playlist only"),
                                ("F6", "Channel Rack"),
                                ("F7", "Piano Roll"),
                                ("F8", "Add effect"),
                                ("F9", "Mixer"),
                                ("Ctrl E", "Export"),
                            ],
                        ),
                        (
                            "Tools",
                            &[
                                ("P  B", "Draw, paint"),
                                ("C  D", "Slice, delete"),
                                ("E  S", "Select, slip"),
                                ("T  Z  Y", "Mute, zoom, play"),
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
                                ("Ctrl B", "Duplicate"),
                                ("Insert", "Split at cursor"),
                                ("Alt + drag", "Move freely"),
                                ("Top corners", "Fade in and out"),
                                ("Bottom handle", "Clip volume"),
                            ],
                        ),
                        (
                            "Tracks",
                            &[
                                ("F2", "Name and color"),
                                ("Alt + arrows", "Reorder"),
                                ("Del", "Remove selected track"),
                                ("Mixer arrow", "Send, right-click for more"),
                            ],
                        ),
                    ],
                ];
                let tall = (ctx.screen_rect().height() - 130.).max(260.);
                ScrollArea::vertical()
                    .max_height(tall)
                    .min_scrolled_height(tall)
                    .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        for side in half {
                            ui.vertical(|ui| {
                                ui.set_width(335.);
                                for (title, rows) in side {
                                    ui.add_space(8.);
                                    ui.label(RichText::new(title).size(15.).strong());
                                    for (key, text) in rows {
                                        ui.horizontal(|ui| {
                                            let (r, _) = ui
                                                .allocate_exact_size(vec2(122., 23.), Sense::hover());
                                            ui.painter().rect_filled(
                                                r,
                                                5,
                                                ui.visuals().extreme_bg_color,
                                            );
                                            ui.painter().text(
                                                r.center(),
                                                Align2::CENTER_CENTER,
                                                *key,
                                                FontId::proportional(12.),
                                                ui.visuals().text_color(),
                                            );
                                            ui.label(*text);
                                        });
                                    }
                                }
                            });
                        }
                    });
                    ui.add_space(8.);
                });
            });

        self.export_window(ctx);
        if let Some((v, x)) = self.ready.clone() {
            let safe = self.saving.is_none()
                && !self.dirty
                && !self.playing()
                && !self.recording()
                && self.job.is_none()
                && !self.changed;
            if !safe {
                self.when = Instant::now()
            }
            let left = 30u64.saturating_sub(self.when.elapsed().as_secs());
            Window::new(format!("Rustle {v} available")).show(ctx, |ui| {
                if !safe {
                    ui.label("Save and stop playback to update.");
                } else if !self.prefs.manual {
                    ui.label(format!("Restarting automatically in {left} s"));
                }
                if ui.enabled_button(safe, Button::new("Update now")).clicked()
                    || safe && !self.prefs.manual && left == 0
                {
                    self.persist();
                    match update::install(&v, &x) {
                        Ok(()) => {
                            self.exit = true;
                            ctx.send_viewport_cmd(ViewportCommand::Close)
                        }
                        Err(e) => {
                            self.status = e;
                            self.ready = None;
                        }
                    }
                }
                if ui.key_button("Later").clicked() {
                    self.ready = None;
                    self.check = Instant::now()
                }
            });
        }
    }
}
impl eframe::App for Studio {
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.persist()
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if matches!(ctx.cumulative_pass_nr(), 1 | 4) {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
        }
        if let Some(editor) = &mut self.fx.window {
            editor.poll();
            ctx.request_repaint_after(Duration::from_millis(32));
        }
        if self.loading(ctx) {
            return;
        }
        self.tick(ctx);
        if let Some((file, rx)) = self.preparing.take() {
            match rx.try_recv() {
                Ok(Ok(bin)) => {
                    self.prefs.ffmpeg = bin.clone();
                    self.video = Some(video::Screen::open(bin, file));
                }
                Ok(Err(e)) => self.notice = Some(e),
                Err(TryRecvError::Empty) => {
                    self.preparing = Some((file, rx));
                    ctx.request_repaint_after(Duration::from_millis(100));
                    Window::new("Preparing video")
                        .collapsible(false)
                        .resizable(false)
                        .show(ctx, |ui| {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label("Setting up the video decoder…");
                            });
                        });
                }
                _ => self.notice = Some("Video setup interrupted.".into()),
            }
        }
        if let Some(v) = &mut self.video {
            if v.show(ctx, self.head * 15. / self.p.bpm, self.a.as_ref()) {
                self.video = None;
            }
        }
        if self.notepad && !self.landing {
            ctx.show_viewport_immediate(
                ViewportId::from_hash_of("notes"),
                ViewportBuilder::default()
                    .with_title("Rustle   /   Notes")
                    .with_always_on_top()
                    .with_inner_size([340., 260.]),
                |ctx, _| {
                    CentralPanel::default().show(ctx, |ui| {
                        ui.colored_label(self.accent(), "SESSION NOTES");
                        if ui
                            .add_sized(
                                ui.available_size(),
                                TextEdit::multiline(&mut self.notes)
                                    .hint_text("Write a cue or mix note…"),
                            )
                            .changed()
                        {
                            if let Some(path) = &self.path {
                                if let Err(e) =
                                    fs::write(path.with_extension("rustle.notes.txt"), &self.notes)
                                {
                                    self.notice = Some(e.to_string())
                                }
                            }
                        }
                    });
                    if ctx.input(|i| i.viewport().close_requested()) {
                        self.notepad = false
                    }
                },
            );
        }

        self.midi_tick();
        #[cfg(feature = "png")]
        {
            let i = ctx.cumulative_pass_nr();
            let compare = std::env::var_os("RUSTLE_COMPARE_WAVE").is_some();
            if compare {
                ctx.request_repaint();
            }
            if i == 12 {
                let mut demo = Project::arrangement();
                if std::env::var_os("RUSTLE_GRID_PREVIEW").is_some() {
                    demo.bars = 133;
                    for k in 0..2 {
                        let rate = 8000;
                        let frames = (0..rate * 60 * (4 - k))
                            .map(|n| {
                                let t = n as f32 / rate as f32;
                                let a =
                                    (t * 4.2).sin().abs() * 0.32 + (t * 0.68).cos().abs() * 0.38;
                                let x = a * (t * 913.).sin() * (t * 0.135 + 1.).sin().abs();
                                [x, x]
                            })
                            .collect();
                        demo.tracks[k] = Track::sample(
                            if k == 0 {
                                "Instrumental".into()
                            } else {
                                "Lead vocal".into()
                            },
                            frames,
                            rate as u32,
                            demo.bpm,
                            0.,
                        );
                        demo.tracks[k].color = if k == 0 { 0 } else { 6 };
                    }
                }
                if std::env::var_os("RUSTLE_GRID_PREVIEW").is_some() {
                    demo.tracks[0].native.lanes.push((
                        "Low".into(),
                        -12.,
                        12.,
                        vec![[32., 0.4], [128., 0.8], [224., 0.35], [480., 0.7]],
                    ));
                    demo.route(0, 2, 2);
                }
                self.replace(demo, None);
                self.dirty = false;
                self.seek(63.);
                self.play()
            }
            if std::env::var_os("RUSTLE_TOUR").is_some() {
                self.tour(ctx, i as usize);
                crate::panels::pop(ctx);
                ctx.request_repaint();
            }
            if i == 47 && std::env::var_os("RUSTLE_GRID_PREVIEW").is_some() {
                self.zoom = 32.;
            }
            if compare && i > 95 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if (compare && matches!(i, 26 | 40 | 55 | 72))
                || (!compare
                    && std::env::var_os("RUSTLE_TOUR").is_none()
                    && matches!(i, 6 | 40 | 55 | 72))
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            for e in ctx.input(|i| i.events.clone()) {
                if let egui::Event::Screenshot { image, .. } = e {
                    let tour = std::env::var_os("RUSTLE_TOUR").is_some();
                    let file = std::fs::File::create(format!(
                        "view{}.png",
                        if compare || tour {
                            i as usize
                        } else if self.pitch_editor.is_some() {
                            4
                        } else if self.p.title == "Untitled" {
                            3
                        } else {
                            self.tab
                        }
                    ))
                    .unwrap();
                    let mut enc =
                        png::Encoder::new(file, image.width() as u32, image.height() as u32);
                    enc.set_color(png::ColorType::Rgba);
                    enc.write_header()
                        .unwrap()
                        .write_image_data(
                            &image
                                .pixels
                                .iter()
                                .flat_map(|x| x.to_array())
                                .collect::<Vec<_>>(),
                        )
                        .unwrap();
                    if tour {
                        continue;
                    }
                    if compare {
                        println!("frame {i} head {} running {}", self.head, self.playing());
                        continue;
                    }
                    if self.p.title == "Untitled" {
                        continue;
                    }
                    if self.pitch_editor.is_some() {
                        ctx.send_viewport_cmd(ViewportCommand::Close)
                    } else if self.tab == 1 {
                        self.tab = 2;
                        let t = &self.p.tracks[0];
                        self.pitch_editor =
                            Some(crate::pitch::Pitch::new(0, &t.clips[0], t, self.p.bpm));
                    } else {
                        self.tab = 1;
                        self.select(7);
                        self.stop();
                    }
                }
            }
        }
        let ac = self.accent();
        let light = self.prefs.light;
        let mut vis = if light {
            Visuals::light()
        } else {
            Visuals::dark()
        };
        if !light {
            vis.panel_fill = rgb(40, 45, 52);
            vis.window_fill = rgb(44, 49, 56);
            vis.extreme_bg_color = rgb(24, 27, 32);
            vis.widgets.inactive.bg_fill = rgb(32, 36, 43);
            vis.widgets.inactive.weak_bg_fill = rgb(32, 36, 43);
            vis.override_text_color = Some(rgb(224, 230, 242));
            vis.widgets.noninteractive.bg_stroke = Stroke::new(1f32, rgb(46, 49, 55));
        }
        if !light {
            match self.prefs.theme {
                1 => {
                    vis.panel_fill = rgb(23, 23, 23);
                    vis.extreme_bg_color = rgb(10, 10, 10);
                    vis.widgets.inactive.weak_bg_fill = rgb(42, 42, 42)
                }
                2 => {
                    vis.panel_fill = rgb(39, 31, 45);
                    vis.extreme_bg_color = rgb(22, 16, 30);
                    vis.widgets.inactive.weak_bg_fill = rgb(63, 47, 74)
                }
                _ => {}
            }
        }
        vis.window_corner_radius = CornerRadius::same(9);
        vis.window_shadow = epaint::Shadow {
            offset: [0, 8],
            blur: 26,
            spread: 1,
            color: Color32::from_black_alpha(115),
        };
        vis.widgets.inactive.corner_radius = CornerRadius::same(4);
        vis.widgets.inactive.bg_stroke =
            Stroke::new(1.0f32, Color32::from_rgba_premultiplied(3, 3, 3, 3));
        vis.selection.bg_fill = ac.gamma_multiply(0.35);
        vis.selection.stroke = Stroke::new(1f32, ac);
        vis.widgets.hovered.bg_fill = ac.gamma_multiply(0.42);
        vis.widgets.hovered.weak_bg_fill = ac.gamma_multiply(0.3);
        vis.widgets.active.bg_fill = ac;
        ctx.set_visuals(vis);
        ctx.style_mut(|s| {
            s.interaction.selectable_labels = false;
            s.spacing.item_spacing = vec2(5., 5.);
            s.spacing.button_padding = vec2(8., 5.);
            s.spacing.interact_size.y = 25.;
        });
        if self.landing {
            self.welcome(ctx);
            crate::panels::pop(ctx);
            ctx.request_repaint_after(Duration::from_millis(250));
            return;
        }
        if !ctx.wants_keyboard_input() {
            self.shortcuts(ctx);
            if ctx.input(|i| i.key_pressed(Key::F5)) {
                self.expanded = !self.expanded
            }
            if self.pitch_editor.is_none() && ctx.input(|i| i.key_pressed(Key::Space)) {
                self.play()
            }
            for (k, cmd) in [(Key::O, 1), (Key::Z, 2), (Key::Y, 3), (Key::E, 4)] {
                if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(k)) {
                    match cmd {
                        1 => {
                            if let Some(x) = open_dialog().pick_file() {
                                self.import(x, 0.)
                            }
                        }
                        2 => self.undo(false),
                        3 => self.undo(true),
                        _ => self.export = true,
                    }
                }
            }
            for (i, k) in [Key::F6, Key::F7, Key::F9].into_iter().enumerate() {
                if ctx.input(|a| a.key_pressed(k)) {
                    self.expanded = false;
                    self.tab = i;
                    self.nav.piano = i == 1;
                }
            }
        }
        TopBottomPanel::top("top")
            .exact_height(89.)
            .show(ctx, |ui| self.top(ui));
        if self.job.is_some() && !self.export {
            // The window was closed while exporting: keep a small, clickable reminder.
            Area::new(Id::new("rendering"))
                .anchor(Align2::CENTER_TOP, [0., 96.])
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        let text = format!("Exporting   {:.0}%", render::done() * 100.);
                        if ui.key_button(text).clicked() {
                            self.export = true;
                        }
                    });
                });
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if let Some(message) = self.notice.clone() {
            Window::new("Rustle Studio")
                .id(Id::new("notice"))
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0., 0.])
                .show(ctx, |ui| {
                    ui.set_max_width(420.);
                    ui.add_space(8.);
                    ui.label(RichText::new(message).size(14.));
                    ui.add_space(12.);
                    ui.vertical_centered(|ui| {
                        if crate::export::wide(ui, "OK".into(), 130., self.accent()).clicked()
                            || ui.input(|i| i.key_pressed(Key::Enter))
                        {
                            self.notice = None;
                        }
                    });
                });
        }
        let f = self.prefs.floating;
        let w = ctx.available_rect().width();
        {
            let shown = self.library && !f[0] && w > 830.;
            (if self.prefs.reverse {
                SidePanel::right("library")
            } else {
                SidePanel::left("library")
            })
            .default_width(226.)
            .width_range(210.0..=520.)
            .show_animated(ctx, shown, |ui| self.library(ui));
        }
        if !self.p.tracks.is_empty() && !f[2] && !f[3] {
            let shown = !self.expanded;
            let h = ctx.available_rect().height();
            (if self.prefs.above {
                TopBottomPanel::top("lower05")
            } else {
                TopBottomPanel::bottom("lower05")
            })
            .resizable(true)
            .default_height((h * 0.425).max(245.))
            .height_range(245.0..=(h * 0.58).max(245.))
            .show_animated(ctx, shown, |ui| self.lower(ui));
        }
        {
            let shown = self.inspect && !f[1];
            (if self.prefs.reverse {
                SidePanel::left("inspect")
            } else {
                SidePanel::right("inspect")
            })
            .default_width(228.)
            .width_range(238.0..=470.)
            .show_animated(ctx, shown, |ui| {
                ScrollArea::vertical().show(ui, |ui| self.inspector(ui));
            });
        }
        CentralPanel::default().show(ctx, |ui| {
            if !f[3] {
                self.playlist(ui)
            } else if !f[2] && !self.expanded && !self.p.tracks.is_empty() {
                self.lower(ui)
            } else if ui.key_button("Dock Playlist").clicked() {
                self.prefs.floating[3] = false;
            }
        });
        let root_rect = ctx.input(|v| v.viewport().outer_rect);
        for (i, title) in ["Library", "Inspector", "Editors and mixer", "Playlist"]
            .iter()
            .enumerate()
        {
            if !f[i]
                || ![
                    self.library,
                    self.inspect,
                    !self.expanded && !self.p.tracks.is_empty(),
                    true,
                ][i]
            {
                continue;
            }
            let id = ViewportId::from_hash_of(("rustle", i));
            let size = if i < 2 { [320., 620.] } else { [1120., 480.] };
            ctx.show_viewport_immediate(
                id,
                ViewportBuilder::default()
                    .with_title(format!("Rustle   /   {title}"))
                    .with_inner_size(size)
                    .with_min_inner_size(if i < 2 { [240., 320.] } else { [850., 320.] }),
                |child, _| {
                    if self.drag_panel == Some(i) {
                        if let Some(p) = ctx
                            .input(|s| s.pointer.latest_pos())
                            .zip(root_rect)
                            .map(|(p, r)| r.min + p.to_vec2())
                        {
                            child.send_viewport_cmd(ViewportCommand::OuterPosition(
                                p - vec2(36., 12.),
                            ));
                        }
                        child.send_viewport_cmd(ViewportCommand::StartDrag);
                        self.drag_panel = None;
                    }
                    if child.input(|a| a.viewport().close_requested()) {
                        self.prefs.floating[i] = false;
                        return;
                    }
                    CentralPanel::default().show(child, |ui| {
                        if let Some((root, panel)) =
                            root_rect.zip(child.input(|v| v.viewport().outer_rect))
                        {
                            let edges = if i < 2 {
                                [
                                    (root.left() - panel.left()).abs(),
                                    (root.right() - panel.right()).abs(),
                                ]
                            } else {
                                [
                                    (root.top() - panel.top()).abs(),
                                    (root.bottom() - panel.bottom()).abs(),
                                ]
                            };
                            if root.intersects(panel) && edges[0].min(edges[1]) < 65. {
                                let first = edges[0] < edges[1];
                                let side = if i < 2 {
                                    if first {
                                        "left"
                                    } else {
                                        "right"
                                    }
                                } else if i == 3 {
                                    "center"
                                } else if first {
                                    "top"
                                } else {
                                    "bottom"
                                };
                                if ui.key_button(format!("Dock • {side}")).clicked() {
                                    self.prefs.floating[i] = false;
                                    if i < 2 {
                                        self.prefs.reverse = (i == 0) != first;
                                    } else if i == 2 {
                                        self.prefs.above = first;
                                    }
                                }
                            }
                        }
                        if ui.small_button("Dock in main window").clicked() {
                            self.prefs.floating[i] = false;
                        }
                        match i {
                            0 => self.library(ui),
                            1 => {
                                ScrollArea::vertical().show(ui, |ui| self.inspector(ui));
                            }
                            2 => self.lower(ui),
                            _ => self.playlist(ui),
                        }
                    });
                },
            );
        }
        self.update_zone();
        self.dialogs(ctx);
        if let Some(mut pitch) = self.pitch_editor.take() {
            let busy = self.recording();
            if let Some(t) = self.p.tracks.get_mut(pitch.track) {
                let original = pitch.original;
                let (keep, changed, toggle) = pitch.show(ctx, t, self.p.bpm, busy);
                if toggle && keep && !busy {
                    if pitch.active() {
                        pitch.silence()
                    } else {
                        self.stop();
                        if let Some(a) = &self.a {
                            if let Ok(mut preview) = a.audition.lock() {
                                *preview = None;
                            }
                        }
                        if let Err(e) = pitch.start(&self.p, &self.prefs.output, self.prefs.driver)
                        {
                            self.notice = Some(e);
                        }
                    }
                } else if changed || pitch.original != original {
                    pitch.refresh(&self.p);
                }

                self.changed |= changed;
                if keep {
                    self.pitch_editor = Some(pitch);
                }
            }
        }

        if let Some((name, min, max, u)) =
            ctx.data_mut(|d| d.remove_temp::<(String, f32, f32, f32)>(Id::new("rustle-automation")))
        {
            let i = if self.fx.master && self.fx.native {
                usize::MAX
            } else {
                self.sel
            };
            let duration = self.p.bars as f32 * 16.;
            if let Some(t) = self.p.channel_mut(i) {
                let id = t
                    .native
                    .lanes
                    .iter()
                    .position(|a| a.0 == name)
                    .unwrap_or_else(|| {
                        let (l, r) = self.zone.unwrap_or((
                            0.,
                            t.clips.iter().map(|c| c.at + c.len).fold(16., f32::max),
                        ));
                        t.native.lanes.push((name, min, max, vec![[l, u], [r, u]]));
                        t.native.lanes.len() - 1
                    });
                if t.native.lanes[id].3.is_empty() {
                    let (l, r) = self.zone.unwrap_or((0., duration));
                    t.native.lanes[id].3 = vec![[l, u], [r, u]];
                }
                self.fx.target = Some((i, usize::MAX, id as u32));
                self.fx.native = false;
                self.changed = true;
            }
        }

        if self.changed {
            if !self.history {
                self.undo.push(self.prev.clone());
                if self.undo.len() > 30 {
                    self.undo.remove(0);
                }
                self.redo.clear();
                self.history = true
            }
            self.dirty = !self.demo;
            self.sync = true;
            self.changed = false
        }
        if !ctx.input(|i| i.pointer.any_down()) && self.history {
            self.prev = self.p.clone();
            self.history = false
        }
        if self.sync
            && (!self.playing() || !self.history || self.last_sync.elapsed().as_millis() >= 42)
        {
            self.last_sync = std::time::Instant::now();
            if let Some(a) = &mut self.a {
                self.sync = if self.pattern_mode {
                    !a.sync(&self.p.pattern(self.sel, self.pat))
                } else {
                    !a.sync(&self.p)
                }
            }
        }
        ctx.request_repaint_after(Duration::from_millis(
            if self.playing() || !self.midi.names.is_empty() || self.opening.is_some() {
                16
            } else {
                150
            },
        ));
        crate::panels::pop(ctx);
    }
}

pub fn dial(
    ui: &mut Ui,
    title: &str,
    v: &mut f32,
    min: f32,
    max: f32,
    default: f32,
    c: Color32,
) -> bool {
    let old = *v;
    let (rect, r) = ui.allocate_exact_size(vec2(64., 78.), Sense::click_and_drag());
    if r.dragged() {
        let scale = if ui.input(|s| s.modifiers.shift) {
            0.0007
        } else {
            0.006
        };
        *v = (*v - r.drag_delta().y * (max - min) * scale).clamp(min, max);
    }
    if r.double_clicked() {
        *v = default;
    }
    r.context_menu(|ui| {
        if ui.key_button("Create automation clip").clicked() {
            ui.ctx().data_mut(|d| {
                d.insert_temp(
                    Id::new("rustle-automation"),
                    (title.to_owned(), min, max, (*v - min) / (max - min)),
                )
            });
            ui.close_menu();
        }
    });
    let p = ui.painter();
    let center = rect.center() - vec2(0., 2.);
    let angle = 2.32 + 4.78 * (*v - min) / (max - min);
    p.circle_filled(center, 18., rgb(18, 19, 21));
    p.circle_stroke(center, 20., (2., rgb(68, 68, 71)));
    p.add(Shape::line(
        (0..=40)
            .map(|k| center + Vec2::angled(2.32 + (angle - 2.32) * k as f32 / 40.) * 20.)
            .collect(),
        (2.5, c),
    ));
    p.line_segment(
        [
            center + Vec2::angled(angle) * 7.,
            center + Vec2::angled(angle) * 15.,
        ],
        (2., Color32::WHITE),
    );
    p.text(
        rect.center_top(),
        Align2::CENTER_TOP,
        title,
        FontId::proportional(11.),
        ui.visuals().text_color(),
    );
    p.text(
        rect.center_bottom(),
        Align2::CENTER_BOTTOM,
        format!("{:.2}", v),
        FontId::monospace(11.),
        c,
    );
    r.on_hover_cursor(CursorIcon::ResizeVertical)
        .on_hover_text("Drag • Shift for fine adjustment • Double-click to reset");
    old != *v
}
