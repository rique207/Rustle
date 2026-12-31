// Every pop-up shares one window style: icon and title on top, content below, X or Esc to close.
use crate::looks::{Theme, OWN, PICKED, THEMES};
use super::*;
use crate::export::{segments, toggle, wide};
use crate::ui::{rgb, sub, StudioButton as _, PAL};
use egui::*;
use egui_phosphor::regular as icon;

const HEAD: f32 = 40.;
pub const RECORDS: [&str; 3] = ["Microphone", "MIDI notes", "Both"];
const TABS: [(&str, &str); 6] = [
    (icon::SPEAKER_HIGH, "Audio"),
    (icon::MICROPHONE, "Recording"),
    (icon::PIANO_KEYS, "MIDI"),
    (icon::FOLDER, "Files"),
    (icon::PALETTE, "Appearance"),
    (icon::KEYBOARD, "Shortcuts"),
];
fn fade(ctx: &Context, id: Id, open: bool) -> f32 {
    ctx.animate_bool_with_time(id.with("life"), open, 0.15 * crate::panels::motion(ctx))
}
pub struct Sheet<'a> {
    pub id: Id,
    pub icon: &'a str,
    pub title: String,
    pub note: String,
    // Zero lets the content decide.
    pub width: f32,
    pub at: Option<Pos2>,
}
impl<'a> Sheet<'a> {
    pub fn new(id: impl std::hash::Hash, icon: &'a str, title: impl Into<String>) -> Self {
        Self {
            id: Id::new(id),
            icon,
            title: title.into(),
            note: String::new(),
            width: 0.,
            at: None,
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
    pub fn at(mut self, pos: Pos2) -> Self {
        self.at = Some(pos);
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
        window = match self.at {
            Some(pos) => window.default_pos(pos),
            None => window
                .pivot(Align2::CENTER_CENTER)
                .default_pos(screen.center()),
        };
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
                    .rect_filled(spot, 6, PAL[7].gamma_multiply(0.85));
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
        ui.label(RichText::new(title).size(12.).strong().color(sub(ui)));
    }
    let out = egui::Frame::NONE
        .fill(ui.visuals().extreme_bg_color.gamma_multiply(0.6))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.;
            add(ui)
        })
        .inner;
    ui.add_space(6.);
    out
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
// A small picture of the app in that theme. True when it was clicked.
fn theme_card(ui: &mut Ui, look: &Theme, on: bool, w: f32, ac: Color32) -> bool {
    let (r, b) = ui.allocate_exact_size(vec2(w, 88.), Sense::click());
    let t = ui.ctx().animate_bool_with_time(b.id, on, 0.16);
    let p = ui.painter();
    let s = Rect::from_min_size(r.min, vec2(w, 66.)).shrink(2.);
    p.rect_filled(s, 7, look.panel);
    let body = Rect::from_min_max(s.min + vec2(s.width() * 0.26, 12.), s.max - vec2(6., 6.));
    p.rect_filled(body, 4, look.back);
    p.circle_filled(s.min + vec2(s.width() * 0.13, 17.), 4., look.accent);
    for k in 0..3 {
        let at = s.min + vec2(s.width() * 0.07, 28. + k as f32 * 9.);
        p.rect_filled(Rect::from_min_size(at, vec2(s.width() * 0.12, 3.)), 1, look.button);
    }
    for (k, part) in [0.6, 0.82, 0.4].into_iter().enumerate() {
        let at = body.min + vec2(6. + k as f32 * 4., 6. + k as f32 * 13.);
        let size = vec2((body.width() - 20.) * part, 8.);
        let c = if k == 0 { look.accent } else { PAL[k * 3 + 1] };
        p.rect_filled(Rect::from_min_size(at, size), 2, c);
    }
    let edge = if b.hovered() { 0.5_f32.max(t) } else { t };
    p.rect_stroke(s, 7, (1. + t, ac.gamma_multiply(edge)), StrokeKind::Outside);
    p.text(
        r.center_bottom(),
        Align2::CENTER_BOTTOM,
        look.name,
        FontId::proportional(13.),
        ui.visuals().text_color(),
    );
    b.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
impl Studio {
    pub fn dialogs(&mut self, ctx: &Context) {
        self.clip_window(ctx);
        self.settings_window(ctx);
        self.fx_dialogs(ctx);
        self.shortcuts_window(ctx);
        self.export_window(ctx);
        self.updates_window(ctx);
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
                            p.rect_filled(r, 6, ac.gamma_multiply(0.2 * t + 0.08 * hot));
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
                                    4 => self.look_page(ui, ac),
                                    _ => self.shortcuts_page(ui, ac),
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
            ui.weak(line).on_hover_text(format!(
                "Last block rendered in {:.2} ms",
                a.state.render_us.load(Relaxed) as f32 / 1000.
            ));
            let late = a.state.overruns.load(Relaxed);
            let lost = a.state.xruns.load(Relaxed);
            if late > 0 || lost > 0 {
                ui.colored_label(
                    rgb(235, 165, 86),
                    format!("{late} late blocks, {lost} dropouts. Try a larger buffer."),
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
            field(ui, "Buffer", "Smaller reacts faster, larger is safer", |ui| {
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
        match Audio::configured(&self.p, driver, &out, &input, buf) {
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
                self.prefs.input = input;
                self.prefs.buf = buf;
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
                        self.prefs.buf,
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
        });
        group(ui, "MICROPHONE", |ui| {
            toggle(ui, &mut self.prefs.stereo, "Record in stereo", ac);
            toggle(
                ui,
                &mut self.prefs.print,
                "Record with the track effects applied",
                ac,
            );
            field(ui, "Shift recordings earlier", "Raise it if takes land late", |ui| {
                ui.add(
                    DragValue::new(&mut self.prefs.compensation)
                        .range(0.0..=250.)
                        .suffix(" ms"),
                );
            });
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
            let to = to.map_or("Nothing".into(), |i| self.p.tracks[i].name.clone());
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
    fn updates_group(&mut self, ui: &mut Ui, ac: Color32) {
        group(ui, "UPDATES", |ui| {
            let mut look = !self.prefs.skip_updates;
            toggle(ui, &mut look, "Look for new versions by itself", ac);
            self.prefs.skip_updates = !look;
        });
    }
    fn look_page(&mut self, ui: &mut Ui, ac: Color32) {
        let ctx = ui.ctx().clone();
        group(ui, "THEME", |ui| {
            let gap = 10.;
            let w = (ui.available_width() - gap * 4.) / 5.;
            let now = self.prefs.look();
            ui.spacing_mut().item_spacing.y = 8.;
            for row in 0..3 {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for i in row * 5..row * 5 + 5 {
                        if theme_card(ui, &THEMES[i], i == now, w, ac) {
                            self.prefs.wear(i);
                        }
                    }
                });
            }
        });
        group(ui, "COLOR AND SIZE", |ui| {
            field(ui, "Accent color", "", |ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                // Laid out from the right, so go backwards to keep the usual order.
                let mut tint = if self.prefs.accent == PICKED { self.prefs.tint } else {
                    let c = self.prefs.color();
                    [c.r(), c.g(), c.b()]
                };
                let picker = ui.color_edit_button_srgb(&mut tint).on_hover_text("Any other color");
                if picker.changed() {
                    self.prefs.tint = tint;
                    self.prefs.accent = PICKED;
                }
                ui.add_space(6.);
                let own = THEMES[self.prefs.look()].accent;
                for (i, c) in PAL.iter().chain([&own]).collect::<Vec<_>>().into_iter().enumerate().rev() {
                    let (r, b) = ui.allocate_exact_size(vec2(30., 30.), Sense::click());
                    let on = self.prefs.accent == i;
                    let t = ctx.animate_bool_with_time(b.id, on || b.hovered(), 0.14);
                    ui.painter()
                        .circle_filled(r.center(), 8.5 + 1.5 * t, *c);
                    if on {
                        ui.painter()
                            .circle_stroke(r.center(), 10. + 3. * t, (1.8, *c));
                    }
                    let b = if i == OWN { b.on_hover_text("Color of the theme") } else { b };
                    if i == OWN && !on {
                        ui.painter().circle_stroke(r.center(), 11.5, (1., sub(ui)));
                    }
                    if b.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.prefs.accent = i
                    }
                }
            });
            field(ui, "Interface size", "Changes everything on the screen", |ui| {
                let now = (ctx.zoom_factor() / 0.9 * 100.).round() as i32;
                ComboBox::from_id_salt("size")
                    .width(120.)
                    .selected_text(format!("{now}%"))
                    .show_ui(ui, |ui| {
                        for size in [75, 80, 90, 100, 110, 125, 150, 175, 200] {
                            if ui.tab_button(now == size, format!("{size}%")).clicked() {
                                self.prefs.scale = size as f32 / 100. * 0.9;
                                ctx.set_zoom_factor(self.prefs.scale);
                            }
                        }
                    });
            });
            field(ui, "Animations", "", |ui| {
                let names = ["Full", "Quick", "Off"];
                if let Some(i) = segments(ui, &names, self.prefs.motion.min(2), 230., ac) {
                    self.prefs.motion = i;
                }
            });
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
                                ("Alt + drag", "Move freely"),
                                ("Top corners", "Fade in and out"),
                                ("Bottom handle", "Clip volume"),
                                ("Double-click", "Open the audio or the notes"),
                            ],
                        ),
                        (
                            "Tracks",
                            &[
                                ("@rename", "Name and color"),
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
            .note(format!("Installed: {}", update::VERSION))
            .width(430.)
            .show(ctx, ac, &mut open, |ui| {
                let busy = self.up.is_some();
                let (glyph, c, title, text) = if let Some((v, ..)) = &self.ready {
                    (
                        icon::SPARKLE,
                        ac,
                        format!("Rustle {v} is ready"),
                        "Downloaded and verified. Installing takes a few seconds.".to_owned(),
                    )
                } else if busy {
                    (
                        icon::ARROWS_CLOCKWISE,
                        ac,
                        "Looking for updates".into(),
                        "A new version downloads here by itself.".into(),
                    )
                } else if let Some(e) = &self.uperr {
                    (
                        icon::WARNING_CIRCLE,
                        PAL[7],
                        "Could not check for updates".into(),
                        e.clone(),
                    )
                } else {
                    (
                        icon::CHECK_CIRCLE,
                        rgb(80, 224, 164),
                        "Rustle is up to date".into(),
                        self.upmsg.clone(),
                    )
                };
                ui.add_space(12.);
                ui.vertical_centered(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(58., 58.), Sense::hover());
                    let p = ui.painter();
                    p.circle_filled(r.center(), 29., c.gamma_multiply(0.16));
                    if busy && self.ready.is_none() {
                        let t = ui.input(|i| i.time) as f32 * 4.;
                        p.add(Shape::line(
                            (0..=30)
                                .map(|k| r.center() + Vec2::angled(t + k as f32 * 0.14) * 27.)
                                .collect(),
                            Stroke::new(2.5f32, c),
                        ));
                        ui.ctx().request_repaint();
                    }
                    p.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        glyph,
                        FontId::proportional(28.),
                        c,
                    );
                    ui.add_space(6.);
                    ui.label(RichText::new(title).size(20.).strong());
                    ui.weak(text);
                });
                ui.add_space(12.);
                let Some((v, path, notes)) = self.ready.clone() else {
                    ui.vertical_centered(|ui| {
                        if ui
                            .enabled_button(!busy, Button::new("Check again"))
                            .clicked()
                        {
                            self.check_update();
                        }
                        ui.hyperlink_to(
                            "All release notes",
                            "https://github.com/rique207/Rustle/releases",
                        );
                    });
                    return;
                };
                if !notes.trim().is_empty() {
                    group(ui, "WHAT'S NEW", |ui| {
                        ScrollArea::vertical().max_height(210.).show(ui, |ui| {
                            for line in notes.lines().map(str::trim).filter(|l| !l.is_empty()) {
                                let plain = line.replace("**", "").replace('`', "");
                                let head = plain.trim_start_matches('#');
                                if head.len() < plain.len() {
                                    ui.add_space(3.);
                                    ui.strong(head.trim());
                                } else if let Some(item) =
                                    plain.strip_prefix("- ").or(plain.strip_prefix("* "))
                                {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.colored_label(ac, "•");
                                        ui.label(item);
                                    });
                                } else {
                                    ui.label(plain);
                                }
                            }
                        });
                    });
                }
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
                ui.vertical_centered(|ui| {
                    later = ui
                        .add(Button::new("Later").frame(false))
                        .on_hover_text("The Update button stays at the top")
                        .clicked();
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
