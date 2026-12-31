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
// The line that ends a bar of tools.
pub fn relief(p: &Painter, r: Rect) {
    p.hline(r.x_range(), r.bottom(), (1., Color32::from_black_alpha(60)));
}
// Fill of something that is switched on. Color is kept for what the eye has to find.
pub fn lit(ui: &Ui) -> Color32 {
    ui.visuals().text_color().gamma_multiply(0.15)
}
// Headings are written like any other text.
pub fn calm(s: &str) -> String {
    if s.len() < 5 || s.chars().any(char::is_lowercase) {
        return s.into();
    }
    if s == "MADE FOR RUSTLE" {
        return "Made for Rustle".into();
    }
    let mut all = s.chars();
    all.next().map(|c| c.to_string() + &all.as_str().to_lowercase()).unwrap_or_default()
}
pub fn sub(ui: &Ui) -> Color32 {
    let c = if ui.visuals().dark_mode {
        rgb(156, 163, 175)
    } else {
        rgb(85, 94, 115)
    };
    crate::backdrop::quiet(c, ui.visuals().text_color())
}
pub fn txt(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(calm(s)).color(sub(ui)).size(12.));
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
        self.selectable_value(val, new, label)
    }
    fn tab_button(&mut self, on: bool, label: impl Into<WidgetText>) -> Response {
        self.selectable_label(on, label)
    }
    fn enabled_button(&mut self, on: bool, button: Button<'_>) -> Response {
        self.add_enabled(on, button)
    }
    fn key_button(&mut self, label: impl Into<WidgetText>) -> Response {
        self.button(label)
    }
}
// A tool. Switched on it is lighter and carries a line in the given color.
pub fn button(ui: &mut Ui, label: &str, on: bool, c: Color32) -> Response {
    let glyph = label.chars().count() == 1;
    let font = FontId::proportional(if glyph { 17. } else { 13. });
    let ink = ui.visuals().text_color();
    let text = ui.painter().layout_no_wrap(label.into(), font, ink);
    let w = if glyph { 28. } else { text.size().x + 16. };
    let (r, response) = ui.allocate_exact_size(vec2(w, 26.), Sense::click());
    let p = ui.painter();
    if on || response.hovered() {
        let fill = if on { lit(ui) } else { ink.gamma_multiply(0.07) };
        p.rect_filled(r, 2, fill);
    }
    if on {
        p.hline(r.x_range().shrink(1.), r.bottom() - 1., (2., c));
    }
    p.galley(r.center() - text.size() / 2., text, ink);
    response.on_hover_cursor(CursorIcon::PointingHand)
}
pub fn level_color(peak: f32) -> Color32 {
    if peak >= 1. {
        rgb(226, 74, 74)
    } else if peak > 0.5 {
        rgb(222, 184, 84)
    } else {
        rgb(104, 184, 122)
    }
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
        self.prefs.color()
    }
    fn top(&mut self, ui: &mut Ui) {
        let ac = self.accent();
        let strip = ui.max_rect().expand2(vec2(9., 3.));
        relief(ui.painter(), strip);
        let width = ui.available_width();
        let ink = ui.visuals().text_color();
        ui.allocate_ui_with_layout(vec2(width, 24.), Layout::left_to_right(Align::Center), |ui| {
            // Menus are words until the pointer is on them.
            let quiet = &mut ui.visuals_mut().widgets.inactive;
            quiet.weak_bg_fill = Color32::TRANSPARENT;
            quiet.bg_stroke = Stroke::NONE;
            ui.spacing_mut().item_spacing.x = 0.;
            ui.spacing_mut().button_padding.y = 3.;
            ui.menu_button("File", |ui| {
                if ui.key_button("New project").clicked() {
                    self.create_project(false);
                    ui.close_menu()
                }
                if ui.key_button("Demo song").clicked() {
                    self.create_project(true);
                    ui.close_menu()
                }
                if ui.key_button(crate::binds::item(&self.prefs.keys, "Open…", "open")).clicked() {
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
                if ui.key_button(crate::binds::item(&self.prefs.keys, "Save", "save")).clicked(){self.save(false);ui.close_menu()}
                if ui.key_button("Save as…").clicked(){self.save(true);ui.close_menu()}
                if ui.key_button(crate::binds::item(&self.prefs.keys, "Export mix…", "export")).clicked(){self.export=true;ui.close_menu()}
                ui.separator();
                if ui.key_button("Settings…").clicked(){self.settings=true;ui.close_menu()}
                if ui.key_button(crate::binds::item(&self.prefs.keys, "Insert effect", "effect")).clicked() {
                    self.plugins = true;
                    ui.close_menu()
                }
            });
            ui.menu_button("Edit",|ui|{
              for (index,title) in [("Undo","undo"),("Redo","redo"),("Rename track","rename")].iter().map(|(text,id)|crate::binds::item(&self.prefs.keys,text,id)).collect::<Vec<_>>().iter().enumerate(){
                 if ui.key_button(title).clicked(){match index{0=>self.undo(false),1=>self.undo(true),_ if !self.p.tracks.is_empty()=>self.rename_track(),_=>{}};ui.close_menu();}
              }
              ui.separator();
              if ui.key_button("Ideas…").clicked(){self.open_ideas();ui.close_menu();}
              for (mode,title) in ["Auto Mix…","Auto Master…"].into_iter().enumerate(){
                 if ui.key_button(title).clicked(){self.open_auto(mode);ui.close_menu();}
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
            if ui.key_button("Settings").clicked(){self.settings=true;self.config_tab=0;}
            if ui.key_button("Help").clicked(){self.nav.guide=true;}
            ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
              let update=match &self.ready{Some((v,..))=>RichText::new(format!("Update to {v}")).color(ac),None=>RichText::new("Updates")};
              if ui.key_button(update).clicked(){self.open_updates()}
              if ui.key_button("Notes").clicked(){self.notepad=!self.notepad;}
              if ui.key_button("Plug-ins").clicked(){self.plugins=true;}
              ui.add_space(14.);
              if width > 760. {
                let star = if self.dirty { "  (not saved)" } else { "" };
                let name = RichText::new(format!("{}{star}", self.p.title)).color(sub(ui));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add_space(18.);
                    ui.add(Label::new(name).truncate());
                });
              }
            });
        });
        ui.allocate_ui_with_layout(vec2(width, 38.), Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                let rec = self.recording();
                let playing = self.playing();
                for (j, hint) in [
                    "Play / Pause • Space",
                    "Stop • return to start",
                    "Record • Ctrl + R • Right-click to choose what",
                ]
                .iter()
                .enumerate()
                {
                    let size = vec2(if j == 0 { 40. } else { 32. }, 30.);
                    let (r, b) = ui.allocate_exact_size(size, Sense::click());
                    let p = ui.painter();
                    let o = r.center();
                    let on = j == 0 && playing || j == 2 && rec;
                    let red = rgb(226, 74, 74);
                    p.rect_filled(r, 2, ui.visuals().widgets.inactive.weak_bg_fill);
                    if on || b.hovered() {
                        let fill = if on && j == 2 { red } else { lit(ui) };
                        p.rect_filled(r, 2, fill);
                    }
                    let fg = if on && j == 0 { ac } else { ink };
                    if j == 1 {
                        p.rect_filled(Rect::from_center_size(o, Vec2::splat(11.)), 0, fg);
                    } else if j == 2 {
                        p.circle_filled(o, 6., if on { Color32::WHITE } else { red });
                    } else if playing {
                        for x in [-3.5, 3.5] {
                            let bar = Rect::from_center_size(o + vec2(x, 0.), vec2(4., 13.));
                            p.rect_filled(bar, 0, fg);
                        }
                    } else {
                        p.add(Shape::convex_polygon(
                            vec![o + vec2(-5., -7.), o + vec2(7., 0.), o + vec2(-5., 7.)],
                            fg,
                            Stroke::NONE,
                        ));
                    }
                    let b = b.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(*hint);
                    if j == 2 && !rec {
                        b.context_menu(|ui| self.record_menu(ui));
                    }
                    if b.clicked() {
                        match j {
                            0 => self.play(),
                            1 => self.stop(),
                            _ => self.record(),
                        }
                    }
                }
                ui.add_enabled_ui(!rec, |ui| {
                    let glyph = [
                        icon::MICROPHONE.to_owned(),
                        icon::PIANO_KEYS.to_owned(),
                        format!("{}{}", icon::MICROPHONE, icon::PIANO_KEYS),
                    ][self.prefs.rec_mode.min(2)]
                    .clone();
                    ui.menu_button(RichText::new(glyph).size(15.), |ui| {
                        self.record_menu(ui)
                    })
                    .response
                    .on_hover_text(format!(
                        "Records: {}",
                        crate::dialogs::RECORDS[self.prefs.rec_mode.min(2)]
                    ));
                });
                if let Some(a) = &self.a {
                    for (label, hint, v) in [
                        (icon::REPEAT, "Loop", &a.state.looping),
                        (icon::METRONOME, "Metronome", &a.state.metro),
                    ] {
                        if button(ui, label, v.load(Relaxed), ac).on_hover_text(hint).clicked() {
                            v.fetch_xor(true, Relaxed);
                        }
                    }
                }
                ui.add_space(10.);
                for (pattern, name) in [(true, "Pattern"), (false, "Song")] {
                    let hit = button(ui, name, self.pattern_mode == pattern, ac)
                        .on_hover_text(if pattern { "Play the open pattern" } else { "Play the Playlist" });
                    if hit.clicked() && !rec && self.pattern_mode != pattern {
                        self.pattern_mode = pattern;
                        self.sync = true;
                        self.seek(0.)
                    }
                }
                ui.add_space(10.);
                let ms = (self.head * 15000. / self.p.bpm) as usize;
                let (r, _) = ui.allocate_exact_size(vec2(196., 30.), Sense::hover());
                let p = ui.painter();
                p.rect_filled(r, 2, ui.visuals().extreme_bg_color);
                let step = self.head as usize;
                p.text(
                    r.left_center() + vec2(10., 0.),
                    Align2::LEFT_CENTER,
                    format!("{:>3}.{}.{}", step / 16 + 1, step / 4 % 4 + 1, step % 4 + 1),
                    FontId::monospace(17.),
                    ink,
                );
                p.text(
                    r.right_center() - vec2(10., 0.),
                    Align2::RIGHT_CENTER,
                    format!("{}:{:02}.{:03}", ms / 60000, ms / 1000 % 60, ms % 1000),
                    FontId::monospace(13.5),
                    sub(ui),
                );
                ui.add_space(4.);
                ui.scope(|ui| {
                    ui.style_mut().override_font_id = Some(FontId::monospace(15.));
                    ui.spacing_mut().interact_size.y = 30.;
                    let tempo = ui
                        .add_enabled(
                            !self.recording(),
                            DragValue::new(&mut self.p.bpm)
                                .range(20.0..=400.)
                                .speed(0.1)
                                .fixed_decimals(1),
                        )
                        .on_hover_text("Tempo");
                    if tempo.changed() {
                        self.pause_for_edit();
                        self.seek(self.head);
                        self.changed = true;
                    }
                });
                txt(ui, " bpm");
                if width > 1000. {
                    ui.add_space(12.);
                    for (glyph, hint, redo) in [
                        (icon::ARROW_U_UP_LEFT, "Undo", false),
                        (icon::ARROW_U_UP_RIGHT, "Redo", true),
                    ] {
                        if button(ui, glyph, false, ac).on_hover_text(hint).clicked() {
                            self.undo(redo)
                        }
                    }
                }
                ui.add_space(12.);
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
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.key_button("Export").clicked() {
                        self.export = true
                    }
                    if width > 960. {
                        ui.add_space(10.);
                        ui.spacing_mut().slider_width = 92.;
                        let r = ui
                            .add(Slider::new(&mut self.p.master, 0.0..=1.5).show_value(false))
                            .on_hover_text("Master output");
                        let n = crate::navigation::turn(&r);
                        if n != 0. {
                            self.p.master = (self.p.master + n * 0.03).clamp(0., 1.5);
                        }
                        self.changed |= r.changed() || n != 0.;
                        // Level of the master, right below its fader.
                        let at = r.rect.left_bottom() + vec2(0., 1.);
                        let bar = Rect::from_min_size(at, vec2(r.rect.width(), 2.));
                        let level = (20. * self.meter.max(1e-5).log10() + 54.) / 54.;
                        let mut on = bar;
                        on.set_width(bar.width() * level.clamp(0., 1.));
                        ui.painter().rect_filled(bar, 0, ui.visuals().extreme_bg_color);
                        ui.painter().rect_filled(on, 0, level_color(self.meter));
                    }
                });
        });
    }
    fn record_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(210.);
        ui.weak("What to record");
        let mode = self.prefs.rec_mode.min(2);
        let mut on = [mode != 1, mode != 0];
        for (k, name) in ["Microphone", "MIDI keyboard notes"].iter().enumerate() {
            if ui.checkbox(&mut on[k], *name).changed() {
                if on == [false; 2] {
                    on[1 - k] = true;
                }
                self.prefs.rec_mode = match on {
                    [true, true] => 2,
                    [false, _] => 1,
                    _ => 0,
                };
                self.persist();
            }
        }
        ui.separator();
        if ui
            .checkbox(&mut self.prefs.click, "Metronome while recording")
            .changed()
        {
            self.persist();
        }
        if ui.key_button("Recording settings…").clicked() {
            self.settings = true;
            self.config_tab = 1;
            ui.close_menu();
        }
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
        let c = crate::backdrop::hue(t.color);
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
            p.rect_filled(rect, 2, ui.visuals().extreme_bg_color);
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
}
impl eframe::App for Studio {
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if self.notes.changed.is_some() {
            self.write_notes();
        }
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
                    let ac = self.accent();
                    crate::dialogs::Sheet::new("video-setup", icon::FILM_STRIP, "Preparing video")
                        .show(ctx, ac, &mut true, |ui| {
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
        self.notes_window(ctx);
        self.midi_tick();
        #[cfg(feature = "png")]
        {
            let i = ctx.cumulative_pass_nr();
            let compare = std::env::var_os("RUSTLE_COMPARE_WAVE").is_some();
            if compare {
                ctx.request_repaint();
            }
            if i == 11 && std::env::var_os("RUSTLE_TOUR").is_some() {
                // Silent output, so that taking pictures makes no sound.
                self.audio_draft.0 = 4;
                let _ = self.apply_audio();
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
                        if tour {
                            i as usize + crate::panels::tour_from() * 40
                        } else if compare {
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
        
        let mut vis = self.prefs.visuals();
        let ink = vis.text_color();
        let tint = |a: f32| ink.gamma_multiply(a);
        vis.window_corner_radius = CornerRadius::same(4);
        vis.menu_corner_radius = CornerRadius::same(3);
        vis.window_shadow = epaint::Shadow {
            offset: [0, 3],
            blur: 12,
            spread: 0,
            color: Color32::from_black_alpha(90),
        };
        vis.popup_shadow = vis.window_shadow;
        for w in [
            &mut vis.widgets.noninteractive,
            &mut vis.widgets.inactive,
            &mut vis.widgets.hovered,
            &mut vis.widgets.active,
            &mut vis.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(2);
            w.expansion = 0.;
        }
        vis.widgets.inactive.bg_stroke = Stroke::NONE;
        vis.widgets.hovered.bg_stroke = Stroke::new(1f32, tint(0.18));
        vis.widgets.active.bg_stroke = Stroke::new(1f32, tint(0.3));
        // Chosen and touched things get lighter; the main color marks only a few.
        vis.selection.bg_fill = tint(0.2);
        vis.selection.stroke = Stroke::new(1f32, ink);
        vis.widgets.hovered.bg_fill = tint(0.16);
        vis.widgets.hovered.weak_bg_fill = tint(0.12);
        vis.widgets.active.bg_fill = tint(0.26);
        vis.widgets.active.weak_bg_fill = tint(0.2);
        vis.slider_trailing_fill = true;
        vis.handle_shape = style::HandleShape::Rect { aspect_ratio: 0.45 };
        ctx.set_visuals(vis);
        ctx.style_mut(|s| {
            s.interaction.selectable_labels = false;
            s.spacing.item_spacing = vec2(5., 5.);
            s.spacing.button_padding = vec2(8., 4.);
            s.spacing.interact_size.y = 24.;
        });
        self.dress(ctx);
        if self.landing {
            self.welcome(ctx);
            crate::panels::pop(ctx);
            ctx.request_repaint_after(Duration::from_millis(250));
            return;
        }
        let held = ctx.input(|i| i.modifiers);
        if (self.rebind.is_some() || !ctx.wants_keyboard_input()) && !self.bind_keys(ctx) {
            self.shortcuts(ctx);
            if ctx.input(|i| i.key_pressed(Key::F5)) {
                self.expanded = !self.expanded
            }
            if self.pitch_editor.is_none() && ctx.input(|i| i.key_pressed(Key::Space)) {
                self.play()
            }
            for (k, cmd) in [(Key::O, 1), (Key::Z, 2), (Key::Y, 3), (Key::E, 4), (Key::S, 5)] {
                if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(k)) {
                    match cmd {
                        1 => {
                            if let Some(x) = open_dialog().pick_file() {
                                self.import(x, 0.)
                            }
                        }
                        2 => self.undo(false),
                        3 => self.undo(true),
                        5 => {
                            self.save(false);
                        }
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
        // A translated shortcut must not change how the mouse behaves in this frame.
        ctx.input_mut(|i| i.modifiers = held);
        TopBottomPanel::top("top")
            .exact_height(70.)
            .show(ctx, |ui| self.top(ui));
        if self.job.is_some() && !self.export {
            // The window was closed while exporting: keep a small, clickable reminder.
            Area::new(Id::new("rendering"))
                .anchor(Align2::CENTER_TOP, [0., 78.])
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
        self.notice_window(ctx);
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
        crate::panels::set_motion(ctx, self.prefs.motion);
        self.carry(ctx);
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

        self.automation_requests(ctx);
        self.watch_editor(ctx);

        if self.changed {
            self.auto.touched();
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
        let turning = crate::navigation::rest_wheel(ctx);
        if !ctx.input(|i| i.pointer.any_down()) && !turning && self.history {
            self.sync |= self.tidy_tracks();
            self.prev = self.p.clone();
            self.history = false
        }
        if self.sync
            && (!self.playing() || !self.history || self.last_sync.elapsed().as_millis() >= 42)
        {
            self.last_sync = std::time::Instant::now();
            let idea = self.idea_project();
            if let Some(a) = &mut self.a {
                self.sync = if let Some(p) = idea {
                    !a.sync(&p)
                } else if self.pattern_mode {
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
    let n = crate::navigation::turn(&r);
    if n != 0. {
        *v = (*v + n * (max - min) * 0.025).clamp(min, max);
    }
    if r.double_clicked() {
        *v = default;
    }
    crate::automation::ask(&r, crate::automation::SHOWN, title, min, max, *v);
    let p = ui.painter();
    let center = rect.center() - vec2(0., 2.);
    let angle = 2.32 + 4.78 * (*v - min) / (max - min);
    let sweep = |to: f32| -> Vec<Pos2> {
        (0..=32).map(|k| center + Vec2::angled(2.32 + (to - 2.32) * k as f32 / 32.) * 19.).collect()
    };
    p.add(Shape::line(sweep(7.1), Stroke::new(2f32, sub(ui).gamma_multiply(0.4))));
    p.add(Shape::line(sweep(angle), Stroke::new(2f32, c)));
    p.circle_filled(center, 15., ui.visuals().widgets.inactive.weak_bg_fill);
    p.line_segment(
        [center + Vec2::angled(angle) * 5., center + Vec2::angled(angle) * 14.],
        (2., ui.visuals().text_color()),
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
        sub(ui),
    );
    r.on_hover_cursor(CursorIcon::ResizeVertical)
        .on_hover_text("Drag • Shift for fine adjustment • Double-click to reset");
    old != *v
}
