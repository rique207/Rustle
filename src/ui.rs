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
// The tempo of the last taps. A pause starts over.
fn tapped(taps: &mut Vec<f64>, now: f64) -> Option<f32> {
    if taps.last().is_some_and(|t| now - t > 2.5) {
        taps.clear();
    }
    taps.push(now);
    if taps.len() > 9 {
        taps.remove(0);
    }
    let beats = taps.len() - 1;
    let span = now - taps[0];
    // Two taps are too few to tell a tempo from a double-click.
    (beats >= 2 && span > 0.).then(|| {
        let bpm = 60. * beats as f64 / span;
        ((bpm * 2.).round() / 2.).clamp(20., 400.) as f32
    })
}
#[test]
fn taps_give_the_tempo() {
    let mut taps = vec![];
    let list: Vec<_> = (0..12).map(|i| tapped(&mut taps, i as f64 * 0.5 + (i % 2) as f64 * 0.004)).collect();
    assert_eq!(list[..2], [None, None]);
    assert!(list[4..].iter().all(|v| (v.unwrap() - 120.).abs() <= 0.5));
    assert_eq!(tapped(&mut taps, 60.), None);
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
        p.rect_filled(r, 8, fill);
    }
    if on {
        p.hline(r.x_range().shrink(r.width() * 0.28), r.bottom() - 1.5, (2., c));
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
// A box with a check mark. The one of egui turns into a circle with round corners.
pub fn check(ui: &mut Ui, on: &mut bool, label: impl Into<String>) -> Response {
    let ink = ui.visuals().text_color();
    let room = (ui.available_width() - 24.).max(20.);
    let text = ui.painter().layout(label.into(), TextStyle::Button.resolve(ui.style()), ink, room);
    let (r, mut b) =
        ui.allocate_exact_size(vec2(text.size().x + 26., text.size().y.max(24.)), Sense::click());
    if b.clicked() {
        *on = !*on;
        b.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(b.id, *on, 0.12);
    let fade = if ui.is_enabled() { 1. } else { 0.4 };
    let c = ui.visuals().hyperlink_color.gamma_multiply(fade);
    let p = ui.painter();
    let s = Rect::from_center_size(r.left_center() + vec2(9., 0.), Vec2::splat(16.));
    p.rect_filled(s, 5, ui.visuals().extreme_bg_color);
    let edge = ink.gamma_multiply(if b.hovered() { 0.55 } else { 0.28 } * (1. - t) * fade);
    p.rect_stroke(s, 5, (1., edge), StrokeKind::Inside);
    p.rect_filled(s, 5, c.gamma_multiply(t));
    if t > 0. {
        let o = s.center();
        let mark = vec![o + vec2(-3.6, 0.2), o + vec2(-1., 2.9), o + vec2(3.8, -2.7)];
        p.add(Shape::line(mark, (1.8, rgb(26, 23, 22).gamma_multiply(t * fade))));
    }
    p.galley(pos2(r.left() + 24., r.center().y - text.size().y / 2.), text, ink.gamma_multiply(fade));
    b.on_hover_cursor(CursorIcon::PointingHand)
}
pub fn meter(ui: &mut Ui, x: f32, w: f32, c: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(w, 6.), Sense::hover());
    ui.painter()
        .rect_filled(r, 3, ui.visuals().extreme_bg_color);
    ui.painter().rect_filled(
        Rect::from_min_size(r.min, vec2(w * x.clamp(0., 1.).sqrt(), 6.)),
        3,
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
                ui.separator();
                if ui.key_button(crate::binds::item(&self.prefs.keys, "Save", "save")).clicked(){self.save(false);ui.close_menu()}
                if ui.key_button("Save as…").clicked(){self.save(true);ui.close_menu()}
                if ui.key_button(crate::binds::item(&self.prefs.keys, "Close project", "close")).on_hover_text("Back to the start page with your recent projects").clicked() {
                    self.close_project();
                    ui.close_menu()
                }
                ui.separator();
                if ui.key_button(crate::binds::item(&self.prefs.keys, "Export…", "export")).clicked(){self.export=true;ui.close_menu()}
                if ui.key_button("Export MIDI").clicked() {
                    if let Some(x) = FileDialog::new().add_filter("MIDI", &["mid"]).save_file() {
                        self.status = midi::write(&x, &self.p)
                            .map(|_| "MIDI saved".into())
                            .unwrap_or_else(|e| e)
                    }
                    ui.close_menu()
                }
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
              self.bounce_menu(ui);
              ui.separator();
              if ui.key_button("Ideas…").clicked(){self.open_ideas();ui.close_menu();}
              for (mode,title) in ["Auto Mix…","Auto Master…"].into_iter().enumerate(){
                 if ui.key_button(title).clicked(){self.open_auto(mode);ui.close_menu();}
              }
            });
            ui.menu_button("View", |ui| {
                crate::ui::check(ui, &mut self.notepad, "Project notes");
                if ui.key_button("Video monitor…").clicked() {
                    if self.preparing.is_none(){
                        if let Some(file)=FileDialog::new().set_title("Open reference video").add_filter("Video", &["mp4","mov","mkv","avi","webm","m4v"]).pick_file(){
                          if self.prefs.ffmpeg.is_file() && self.prefs.ffmpeg!=video::backend(){
                            self.video=Some(video::Screen::open(self.prefs.ffmpeg.clone(),file));
                          }else if video::backend().is_file(){
                            let (tx,rx)=channel();self.preparing=Some((file,rx));
                            std::thread::spawn(move||{let _=tx.send(video::prepare());});
                          }else{
                            let text="Download video support once? Rustle will download FFmpeg (39 MB from PyPI), verify it and keep it locally for offline use.";
                            self.ask(text.into(),"Download",None,crate::question::Then::Video(file));
                          }
                        }
                    }
                    ui.close_menu();
                }
                crate::ui::check(ui, &mut self.library, "Library");
                let mut lower = !self.expanded;
                if crate::ui::check(ui, &mut lower, "Editors and mixer").changed() {
                    self.expanded = !lower;
                }
                ui.separator();
                ui.label("Open in separate window");
                for (i, name) in [(0, "Library"), (2, "Editors and mixer"), (3, "Playlist")] {
                    if crate::ui::check(ui, &mut self.prefs.floating[i], name).changed() {
                        match i {
                            0 => self.library = true,
                            2 => self.expanded = false,
                            _ => {}
                        }
                    }
                }
                ui.separator();
                crate::ui::check(ui, &mut self.prefs.reverse, "Swap side panels");
                crate::ui::check(ui, &mut self.prefs.above, "Editors above Playlist");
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
            self.co_menu(ui);
            if ui.key_button("Settings").clicked(){self.settings=true;self.config_tab=0;}
            if ui.key_button("Help").clicked(){self.nav.guide=true;}
            ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
              let update=match &self.ready{Some((v,..))=>RichText::new(format!("Update to {v}")).color(ac),None=>RichText::new("Updates")};
              if ui.key_button(update).clicked(){self.open_updates()}
              if ui.key_button("Notes").clicked(){self.notepad=!self.notepad;}
              if ui.key_button("Plug-ins").clicked(){self.plugins=true;}
              ui.add_space(8.);
              self.co_faces(ui);
              ui.add_space(6.);
              if width > 760. {
                let star = match self.dirty {
                    // A big song waits up to a minute for it, which looked as if nothing was kept.
                    true if self.path.is_some() && !self.save_failed => "  (saves by itself)",
                    true => "  (not saved)",
                    false => "",
                };
                let name = RichText::new(format!("{}{star}", crate::lang::own(&self.p.title))).color(sub(ui));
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
                    p.rect_filled(r, 8, ui.visuals().widgets.inactive.weak_bg_fill);
                    if on || b.hovered() {
                        let fill = if on && j == 2 { red } else { lit(ui) };
                        p.rect_filled(r, 8, fill);
                    }
                    let fg = if on && j == 0 { ac } else { ink };
                    if j == 1 {
                        p.rect_filled(Rect::from_center_size(o, Vec2::splat(11.)), 1, fg);
                    } else if j == 2 {
                        p.circle_filled(o, 6., if on { Color32::WHITE } else { red });
                    } else if playing {
                        for x in [-3.5, 3.5] {
                            let bar = Rect::from_center_size(o + vec2(x, 0.), vec2(4., 13.));
                            p.rect_filled(bar, 1, fg);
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
                p.rect_filled(r, 8, ui.visuals().extreme_bg_color);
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
                    // Lengths of recordings follow the tempo that is chosen in the end, not
                    // every one on the way.
                    let id = Id::new("tempo-on-the-way");
                    let mut bpm = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(self.p.bpm);
                    let tempo = ui
                        .add_enabled(
                            !self.recording(),
                            DragValue::new(&mut bpm)
                                .range(20.0..=400.)
                                .speed(0.1)
                                .update_while_editing(false)
                                .fixed_decimals(1),
                        )
                        .on_hover_text("Tempo");
                    if tempo.dragged() {
                        ui.data_mut(|d| d.insert_temp(id, bpm));
                    } else {
                        ui.data_mut(|d| d.remove::<f32>(id));
                    }
                    if !tempo.dragged() && bpm != self.p.bpm {
                        self.p.set_tempo(bpm);
                        self.pause_for_edit();
                        self.seek(self.head);
                        self.changed = true;
                    }
                });
                let word = Label::new(RichText::new(" bpm").color(sub(ui)).size(12.)).sense(Sense::click());
                let tap = ui
                    .add(word)
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("Click here in time with the music to set the tempo");
                if tap.clicked() && !self.recording() {
                    let now = ui.input(|i| i.time);
                    let id = Id::new("tap-tempo");
                    let mut taps = ui.data(|d| d.get_temp::<Vec<f64>>(id)).unwrap_or_default();
                    if let Some(bpm) = tapped(&mut taps, now) {
                        self.p.set_tempo(bpm);
                        self.pause_for_edit();
                        self.seek(self.head);
                        self.changed = true;
                    }
                    ui.data_mut(|d| d.insert_temp(id, taps));
                }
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
                if width > 1180. {
                    self.load_meter(ui);
                }
        });
    }
    // How much of its time the audio engine needs, like the CPU meter of other programs.
    // Milliseconds between two pictures of a song that plays. A processor that is busy with
    // the sound draws less often, so that the sound does not stop.
    fn rhythm(&self) -> u64 {
        let Some(a) = self.a.as_ref().filter(|_| self.playing()) else { return 16 };
        let load = a.state.busy.load(Relaxed) as f32 / 1000.;
        match load {
            v if v > 0.8 => 48,
            v if v > 0.5 => 32,
            _ => 16,
        }
    }
    fn load_meter(&self, ui: &mut Ui) {
        let Some(a) = &self.a else { return };
        let now = if self.playing() { a.state.busy.load(Relaxed) as f32 / 1000. } else { 0. };
        let id = Id::new("audio-load");
        // Quick to rise and slow to fall, so that a short peak can be read.
        let old = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.);
        let v = old + (now - old) * if now > old { 0.2 } else { 0.04 };
        ui.data_mut(|d| d.insert_temp(id, v));
        ui.add_space(12.);
        let (r, b) = ui.allocate_exact_size(vec2(92., 30.), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, 8, ui.visuals().extreme_bg_color);
        let c = level_color(if v > 0.85 { 1. } else if v > 0.6 { 0.7 } else { 0. });
        p.text(r.left_center() + vec2(9., 0.), Align2::LEFT_CENTER, "CPU", FontId::proportional(10.5), sub(ui));
        let rail = Rect::from_center_size(pos2(r.left() + 45., r.center().y), vec2(20., 5.));
        p.rect_filled(rail, 2, sub(ui).gamma_multiply(0.25));
        if v > 0.02 {
            p.rect_filled(rail.with_max_x(rail.left() + rail.width() * v.min(1.)), 2, c);
        }
        p.text(
            r.right_center() - vec2(8., 0.),
            Align2::RIGHT_CENTER,
            format!("{:.0}%", (v * 100.).min(100.)),
            FontId::monospace(11.),
            ui.visuals().text_color(),
        );
        let late = a.state.overruns.load(Relaxed);
        let text = format!(
            "Time the sound needs of what it has  ·  {late} late blocks\nIf it gets close to 100%, freeze some tracks or raise the buffer in Settings > Audio"
        );
        b.on_hover_ui(|ui| {
            ui.label(text);
            if self.pattern_mode || !self.playing() {
                return;
            }
            // What is worth freezing.
            let mut all: Vec<_> = self.p.tracks.iter().zip(&a.costs).map(|(t, c)| (f32::from_bits(c.load(Relaxed)) * 100., t)).collect();
            all.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (v, t) in all.iter().take(4).filter(|x| x.0 >= 0.5) {
                ui.monospace(format!("{v:4.0}%  {}", crate::lang::own(&t.name)));
            }
        });
    }
    fn record_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(210.);
        ui.weak("What to record");
        let mode = self.prefs.rec_mode.min(2);
        let mut on = [mode != 1, mode != 0];
        for (k, name) in ["Microphone", "MIDI keyboard notes"].iter().enumerate() {
            if crate::ui::check(ui, &mut on[k], *name).changed() {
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
        if crate::ui::check(ui, &mut self.prefs.click, "Metronome while recording")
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
        self.audition_at(t, 0);
    }
    // Goes on from a place in it.
    pub fn audition_at(&mut self, t: Track, at: usize) {
        let mut p = Project::blank();
        p.bpm = self.p.bpm;
        p.tracks = vec![t];
        p.master = 0.55;
        self.audition_from(p, at)
    }
    fn audition_from(&mut self, p: Project, at: usize) {
        if let Some(a) = &self.a {
            let mut e = engine::Engine::new(&p, a.hz);
            e.free = true;
            let len = e.len.min(6 * a.hz as u64);
            let mut frames: Vec<project::Frame> = (0..len).map(|n| e.frame(n, false)).collect();
            // A longer sound fades out where the preview ends.
            let fade = (a.hz / 20) as usize;
            if e.len > len && frames.len() > fade {
                let from = frames.len() - fade;
                for (k, f) in frames[from..].iter_mut().enumerate() {
                    *f = f.map(|v| v * (1. - k as f32 / fade as f32));
                }
            }
            let at = at.min(frames.len());
            a.hear(Some((frames, at)));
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
    // Windows sends no mouse movement while files are dragged in from another program, so the
    // place where they are dropped has to be asked for.
    fn raw_input_hook(&mut self, ctx: &Context, raw: &mut RawInput) {
        // An AI that works in the interface.
        if self.ai.hands.busy() {
            self.ai.hands.inject(raw);
            return;
        }
        #[link(name = "user32")]
        extern "system" {
            fn GetCursorPos(at: *mut [i32; 2]) -> i32;
        }
        if raw.dropped_files.is_empty() {
            return;
        }
        let view = raw.viewport();
        let mut at = [0; 2];
        if let (Some(inner), Some(px)) = (view.inner_rect, view.native_pixels_per_point) {
            let k = px * ctx.zoom_factor();
            if unsafe { GetCursorPos(&mut at) } != 0 {
                let pos = (pos2(at[0] as f32, at[1] as f32) / k - inner.min).to_pos2();
                raw.events.push(Event::PointerMoved(pos));
            }
        }
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        // A mouse that moves asks for a picture each time, which is 180 a second on a fast
        // screen and keeps the graphics card busy for nothing.
        // While the song plays, the sound goes first.
        let least = if self.playing() { self.rhythm().min(32) } else { 9 };
        if !cfg!(test) {
            std::thread::sleep(Duration::from_millis(least).saturating_sub(self.drawn.elapsed()));
            self.drawn = std::time::Instant::now();
        }
        #[cfg(feature = "png")]
        let _clock = bench::Clock::start(ctx);
        // Pictures are taken beside the screen, and a window that fills it would come back.
        if matches!(ctx.cumulative_pass_nr(), 1 | 4) && !cfg!(feature = "png") {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
        }
        self.tend_editor(ctx);
        if self.loading(ctx) {
            return;
        }
        self.tick(ctx);
        self.ai_tick(ctx);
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
        self.keep_notes();
        self.midi_tick(ctx);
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
                if let Some(song) = std::env::var_os("RUSTLE_BENCH_SONG") {
                    // The window alone is measured, so plug-ins of others stay closed.
                    demo = Project::load(song.as_ref()).unwrap();
                    demo.bus.inserts.retain(|v| v.native().is_some());
                    for t in &mut demo.tracks {
                        t.inserts.retain(|v| v.native().is_some());
                        t.instrument.take_if(|v| v.native().is_none());
                    }
                }
                self.replace(demo, None);
                self.dirty = false;
                if std::env::var_os("RUSTLE_BENCH").is_some() {
                    self.audio_draft.0 = 4;
                    let _ = self.apply_audio();
                    self.tab = std::env::var("RUSTLE_BENCH").map_or(0, |v| v.parse().unwrap_or(0));
                }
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
                    && std::env::var_os("RUSTLE_SHOTS").is_some()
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
        vis.hyperlink_color = self.accent();
        vis.window_corner_radius = CornerRadius::same(14);
        vis.menu_corner_radius = CornerRadius::same(10);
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
            w.corner_radius = CornerRadius::same(7);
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
        vis.handle_shape = style::HandleShape::Circle;
        ctx.set_visuals(vis);
        ctx.style_mut(|s| {
            s.interaction.selectable_labels = false;
            s.spacing.item_spacing = vec2(5., 5.);
            s.spacing.button_padding = vec2(8., 4.);
            s.spacing.interact_size.y = 24.;
        });
        self.dress(ctx);
        if self.landing {
            #[cfg(feature = "png")]
            if self.status.starts_with("3/5") {
                self.wait_screen(ctx, &self.status);
                return;
            }
            self.welcome(ctx);
            self.co_step(ctx);
            self.co_window(ctx);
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
        for (i, title) in ["Library", "", "Editors and mixer", "Playlist"]
            .iter()
            .enumerate()
        {
            // The Inspector is always a window of its own kind.
            if i == 1
                || !f[i]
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
            let mut builder = ViewportBuilder::default();
            // One that is being dragged out follows the mouse instead.
            if let Some(at) = crate::dialogs::middle(ctx, Id::new(("apart", i)), size).filter(|_| self.drag_panel.is_none()) {
                builder = builder.with_position(at);
            }
            ctx.show_viewport_immediate(
                id,
                builder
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
                let crate::pitch::Said { open: keep, changed, toggle, hear } = pitch.show(ctx, t, self.p.bpm, busy);
                if toggle && keep && !busy {
                    if pitch.plays() {
                        pitch.silence()
                    } else {
                        self.stop();
                        if let Some(a) = &self.a {
                            a.hear(None);
                        }
                        if let Err(e) = pitch.start(&self.p, &self.prefs.output, self.prefs.driver)
                        {
                            self.notice = Some(e);
                        }
                    }
                } else if changed || pitch.original != original {
                    pitch.refresh(&self.p);
                }
                // While the song plays, the note is heard in it.
                if let Some(span) = hear.filter(|_| keep && !busy && !self.playing()) {
                    if let Err(e) = pitch.listen(&self.p, &self.prefs.output, self.prefs.driver, span) {
                        self.status = e;
                    }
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
                // With friends, the list of the song does that. Whole songs would only keep every
                // plug-in running that was replaced since.
                let most = if self.co.live() { 1 } else { 30 };
                while self.undo.len() > most {
                    self.undo.remove(0);
                }
                self.redo.clear();
                self.rest_old();
                self.history = true
            }
            (self.dirty, self.unkept) = (!self.demo, true);
            self.sync = true;
            self.co.stirred = true;
            self.changed = false
        }
        let turning = crate::navigation::rest_wheel(ctx);
        if !ctx.input(|i| i.pointer.any_down()) && !turning && self.history {
            self.sync |= self.tidy_tracks();
            crate::co::name(&mut self.p);
            self.sync |= self.p.carry_tuning(&self.prev);
            self.prev = self.p.clone();
            self.history = false;
            self.co.due = true;
        }
        self.co_step(ctx);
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
        #[cfg(feature = "png")]
        if std::env::var_os("RUSTLE_CAUSES").is_some() {
            let now = ctx.input(|i| i.time);
            println!("{now:.3} {:?} {:?}", ctx.repaint_causes(), ctx.cumulative_pass_nr());
        }
        // For measuring what playing costs.
        #[cfg(feature = "png")]
        if ctx.cumulative_pass_nr() > 60 && !self.playing() && self.opening.is_none() && std::env::var_os("RUSTLE_PLAY").is_some() {
            self.play();
        }
        ctx.request_repaint_after(Duration::from_millis(
            if ctx.input(|i| i.viewport().minimized == Some(true)) {
                // Nobody sees it, and the sound runs by itself.
                120
            } else if (self.playing() || self.opening.is_some()) && !ctx.input(|i| i.focused || cfg!(feature = "png") && std::env::var_os("RUSTLE_BENCH").is_some()) {
                // Another program is being used.
                40
            } else if self.playing() || self.opening.is_some() {
                // Counted from the start of this picture. From its end, the next one would miss
                // the screen and come a whole turn later, now and then.
                self.rhythm().saturating_sub(self.drawn.elapsed().as_millis() as u64 + 1)
            } else if self.meter > 0.001 {
                // The meters are still falling.
                40
            } else {
                250
            },
        ));
        crate::panels::pop(ctx);
        self.arriving(ctx);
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
// RUSTLE_BENCH=1: where the time of the window goes while a song plays, once every 240 pictures.
#[cfg(feature = "png")]
mod bench {
    use std::time::Instant;
    #[derive(Default)]
    struct Sum {
        n: u32,
        own: [f64; 2],
        rest: [f64; 2],
        last: Option<(Instant, f64)>,
        begun: Option<Instant>,
        gaps: Vec<f64>,
    }
    static SUM: std::sync::Mutex<Option<Sum>> = std::sync::Mutex::new(None);
    pub struct Clock(Instant, f64);
    // Milliseconds that this thread really worked.
    fn worked() -> f64 {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentThread() -> isize;
            fn QueryThreadCycleTime(t: isize, n: *mut u64) -> i32;
        }
        let mut n = 0;
        unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut n) };
        n as f64 / 3_300_000.
    }
    impl Clock {
        pub fn start(ctx: &eframe::egui::Context) -> Option<Self> {
            std::env::var_os("RUSTLE_BENCH")?;
            if std::env::var_os("RUSTLE_FAST").is_some() {
                ctx.request_repaint();
            }
            let now = (Instant::now(), worked());
            let mut all = SUM.lock().unwrap();
            let s = all.get_or_insert_default();
            if let Some(b) = s.begun.replace(now.0) {
                s.gaps.push((now.0 - b).as_secs_f64() * 1000.);
            }
            if let Some((t, w)) = s.last.take() {
                s.n += 1;
                s.rest[0] += (now.0 - t).as_secs_f64() * 1000.;
                s.rest[1] += now.1 - w;
            }
            if s.n == 240 {
                let n = s.n as f64;
                s.gaps.sort_by(f64::total_cmp);
                let at = |u: f64| s.gaps.get((u * s.gaps.len() as f64) as usize).copied().unwrap_or(0.);
                println!("between two pictures: 5% {:.1} ms, half {:.1}, 95% {:.1}, 99% {:.1}, longest {:.1}", at(0.05), at(0.5), at(0.95), at(0.99), s.gaps.last().unwrap_or(&0.));
                println!("pictures a second {:.0}  |  own code {:.2} ms (busy {:.2})  |  drawing and waiting {:.2} ms (busy {:.2})  |  glass {:?}", 1000. * n / (s.own[0] + s.rest[0]), s.own[0] / n, s.own[1] / n, s.rest[0] / n, s.rest[1] / n, crate::backdrop::glass_cost(n as f32));
                *s = Sum::default();
            }
            Some(Self(now.0, now.1))
        }
    }
    impl Drop for Clock {
        fn drop(&mut self) {
            let mut all = SUM.lock().unwrap();
            let s = all.get_or_insert_default();
            s.own[0] += self.0.elapsed().as_secs_f64() * 1000.;
            s.own[1] += worked() - self.1;
            s.last = Some((Instant::now(), worked()));
        }
    }
}
