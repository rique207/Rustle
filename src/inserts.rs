use super::*;
use crate::ui::StudioButton as _;
use egui::*;
use host::Insert;
use ui::*;
#[derive(Default)]
pub struct Rack {
    pub panels: crate::panels::Panels,
    params: Vec<(u32, String, f64)>,
    params_for: Option<(usize, usize, usize)>,
    pub touched: Option<crate::automation::Touched>,
    pub watched: Option<Instant>,
    pub master: bool,
    pub band: usize,
    pub replace: Option<(usize, usize)>,

    pub original: bool,
    pub filter: String,
    pub native: bool,
    pub search: String,
    pub loading: Option<(
        usize,
        String,
        Option<usize>,
        Receiver<project::Result<Insert>>,
    )>,
    pub editing: Option<(usize, usize)>,
    pub window: Option<host::Editor>,
    pub rename: bool,
    pub focus: bool,
    pub selected_fx: usize,
    pub catalog: Vec<PathBuf>,
    pub refreshed: Option<Instant>,
}
fn card(ui: &mut Ui, kind: crate::native::Kind, w: f32) -> Response {
    let (r, b) = ui.allocate_exact_size(vec2(w, 68.), Sense::click());
    let hot = ui
        .ctx()
        .animate_bool_with_time(b.id.with("hot"), b.hovered(), 0.12);
    let c = crate::panels::tint(kind);
    let p = ui.painter_at(r.expand(2.));
    p.rect_filled(r, 7, ui.visuals().extreme_bg_color);
    p.rect_filled(r, 7, c.gamma_multiply(0.05 + 0.13 * hot));
    p.rect_stroke(
        r,
        7,
        (1., c.gamma_multiply(0.18 + 0.6 * hot)),
        StrokeKind::Inside,
    );
    p.text(
        r.left_center() + vec2(23., 0.),
        Align2::CENTER_CENTER,
        crate::panels::icon_of(kind),
        FontId::proportional(22. + 2. * hot),
        c,
    );
    p.text(
        r.left_top() + vec2(44., 12.),
        Align2::LEFT_TOP,
        kind.info().1,
        FontId::proportional(13.5),
        ui.visuals().text_color(),
    );
    let hint = p.layout(
        kind.info().2.into(),
        FontId::proportional(10.5),
        sub(ui),
        w - 50.,
    );
    p.with_clip_rect(r.shrink(3.))
        .galley(r.left_top() + vec2(44., 30.), hint, sub(ui));
    b.on_hover_cursor(CursorIcon::PointingHand)
}
impl Studio {
    pub fn rename_track(&mut self) {
        self.fx.rename = true;
        self.fx.focus = true
    }
    pub fn reorder(&mut self, i: usize, d: isize) {
        if self.recording() {
            return;
        }
        // Trade places with the next track on the same level, not with a hidden subtrack.
        let Some(t) = self.p.tracks.get(i) else { return };
        let level = t.routing.parent;
        let same = |k: &usize| self.p.tracks[*k].routing.parent == level;
        let j = if d < 0 {
            (0..i).rev().find(same)
        } else {
            (i + 1..self.p.tracks.len()).find(same)
        };
        if let Some(j) = j {
            self.pitch_editor = None;
            self.nav.folded.clear();
            self.fx.panels.open.clear();
            self.p.tracks.swap(i, j);
            for t in &mut self.p.tracks {
                t.routing.remap(|k| {
                    Some(if k == i {
                        j
                    } else if k == j {
                        i
                    } else {
                        k
                    })
                });
            }
            self.select(j);
            self.changed = true;
            self.fx.editing = None;
        }
    }
    fn load_insert(&mut self, path: PathBuf, j: Option<usize>) {
        if self.fx.loading.is_some() {
            return;
        }
        let i = if self.fx.master { usize::MAX } else { self.sel };
        self.load_for(i, path, j);
    }
    fn load_for(&mut self, i: usize, path: PathBuf, j: Option<usize>) {
        if self.fx.loading.is_some() {
            return;
        }
        let Some(t) = self.p.channel(i) else { return };
        let data = j
            .and_then(|k| t.inserts.get(k))
            .filter(|x| x.path == path)
            .map(|x| x.data.clone())
            .unwrap_or_default();
        let hz = self.a.as_ref().map_or(self.hz, |a| a.hz);
        let (tx, rx) = channel();
        self.fx.loading = Some((i, t.name.clone(), j, rx));
        self.status = if crate::native::Kind::of(&path).is_some() {
            "Adding effect…".into()
        } else {
            "Opening VST3 in a separate process…".into()
        };
        std::thread::spawn(move || {
            let _ = tx.send(Insert::load(&path, hz, &data));
        });
    }
    fn collect_insert(&mut self) {
        let Some((i, name, j, rx)) = self.fx.loading.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(mut fx)) => {
                let Some(t) = self.p.channel_mut(i).filter(|t| t.name == name) else {
                    self.status = "Track changed while loading".into();
                    return;
                };
                self.status = if fx.native().is_some() {
                    format!("{} added to {}", fx.name, t.name)
                } else {
                    format!("{}  /  {}  /  {} samples", fx.vendor, fx.name, fx.latency)
                };
                let k = if let Some(k) = j {
                    if k >= t.inserts.len() {
                        t.inserts.resize_with(k + 1, Insert::default);
                    }
                    let slot = &mut t.inserts[k];
                    if !slot.path.as_os_str().is_empty() {
                        fx.wet = slot.wet;
                    }
                    if fx.path == slot.path {
                        fx.curves = slot.curves.clone();
                        fx.enabled = slot.enabled;
                    }
                    *slot = fx;
                    k
                } else {
                    if let Some(k) = t.inserts.iter().position(|v| v.path.as_os_str().is_empty()) {
                        t.inserts[k] = fx;
                        k
                    } else {
                        t.inserts.push(fx);
                        t.inserts.len() - 1
                    }
                };
                self.changed = true;
                self.fx.editing = Some((i, k));
                self.fx.original = true;
                self.fx.native = false;
                self.plugins = false;
                self.fx.search.clear();
            }
            Ok(Err(e)) => self.notice = Some(format!("VST3 could not load • {e}")),
            Err(TryRecvError::Empty) => self.fx.loading = Some((i, name, j, rx)),
            Err(_) => self.status = "Failed to load effect".into(),
        }
    }
    pub fn slots(&mut self, ui: &mut Ui, w: f32) {
        let i = if self.fx.master { usize::MAX } else { self.sel };
        let ac = self.accent();

        let mut load = None;
        let mut remove = None;
        let mut move_slot = None;
        let mut transfer = None;
        let targets = self
            .p
            .tracks
            .iter()
            .enumerate()
            .map(|(n, t)| (n, format!("{}  {}", n + 1, t.name)))
            .chain(std::iter::once((usize::MAX, "Master".into())))
            .collect::<Vec<_>>();
        let t = self.p.channel_mut(i).unwrap();
        ui.spacing_mut().item_spacing.y = 2.;
        let count = t
            .inserts
            .iter()
            .filter(|s| !s.path.as_os_str().is_empty())
            .count();
        // One free row after the last effect is always enough to add the next one.
        let capacity = t
            .inserts
            .iter()
            .rposition(|s| !s.path.as_os_str().is_empty())
            .map_or(1, |k| k + 2);
        let (title, _) = ui.allocate_exact_size(vec2(w - 20., 26.), Sense::hover());
        relief(ui.painter(), title);
        ui.painter().text(
            title.left_center() + vec2(7., 0.),
            Align2::LEFT_CENTER,
            format!(
                "Effects   /   {}",
                t.name.chars().take(17).collect::<String>()
            ),
            FontId::proportional(12.),
            ui.visuals().text_color(),
        );
        ui.painter().text(
            title.right_center() - vec2(7., 0.),
            Align2::RIGHT_CENTER,
            if count > 0 {
                count.to_string()
            } else {
                String::new()
            },
            FontId::monospace(11.),
            ac,
        );

        let row_h = 32.;
        ScrollArea::vertical().id_salt("slots").show(ui, |ui| {
            for k in 0..capacity {
                let Some(slot) = t
                    .inserts
                    .get_mut(k)
                    .filter(|s| !s.path.as_os_str().is_empty())
                else {
                    let (rect, resp) = ui.allocate_exact_size(vec2(w - 20., row_h), Sense::click());
                    let hover = resp.hovered();
                    let p = ui.painter_at(rect);
                    let t = ui.ctx().animate_bool_with_time(resp.id, hover, 0.13);
                    p.rect_filled(rect, 5, ac.gamma_multiply(0.05 + 0.12 * t));
                    p.rect_stroke(
                        rect,
                        5,
                        (1., ac.gamma_multiply(0.18 + 0.5 * t)),
                        StrokeKind::Inside,
                    );
                    p.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "+  Add effect",
                        FontId::proportional(13.),
                        if hover { ac } else { sub(ui) },
                    );
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.fx.replace = Some((i, k));
                        self.plugins = true;
                    }
                    continue;
                };
                let j = k;
                let offline = !slot.loaded() || slot.offline.load(Relaxed);
                let native = slot.native();
                ui.push_id(j, |ui| {
                    let r = ui
                        .horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.;
                            let (slot_rect, resp) =
                                ui.allocate_exact_size(vec2(w - 85., 31.), Sense::click());
                            let p = ui.painter_at(slot_rect);
                            p.rect_filled(slot_rect, 3, ui.visuals().extreme_bg_color);

                            p.text(
                                slot_rect.left_center() + vec2(8., 0.),
                                Align2::LEFT_CENTER,
                                if let Some(kind) = native {
                                    format!("{}  {}", crate::panels::icon_of(kind), slot.name)
                                } else if offline {
                                    format!("↻  {}", slot.name)
                                } else {
                                    slot.name.clone()
                                },
                                FontId::proportional(13.),
                                if !offline {
                                    ui.visuals().text_color()
                                } else {
                                    sub(ui)
                                },
                            );
                            resp.context_menu(|ui| {
                                for (label, d) in [("Move up", -1), ("Move down", 1)] {
                                    if ui.key_button(label).clicked() {
                                        move_slot = Some((j, d));
                                        ui.close_menu()
                                    }
                                }
                                ui.menu_button("Move to track", |ui| {
                                    for (dest, label) in &targets {
                                        if *dest != i && ui.key_button(label).clicked() {
                                            transfer = Some((j, *dest));
                                            ui.close_menu()
                                        }
                                    }
                                });
                                if native.is_none()
                                    && ui.key_button("Reload from last snapshot").clicked()
                                {
                                    load = Some((slot.path.clone(), Some(j)));
                                    ui.close_menu();
                                }
                                if ui.key_button("Replace…").clicked() {
                                    self.fx.replace = Some((i, j));
                                    self.plugins = true;
                                    ui.close_menu();
                                }
                                if native.is_none()
                                    && ui.key_button("Parameters and automation").clicked()
                                {
                                    self.fx.editing = Some((i, j));
                                    self.fx.original = false;
                                    self.fx.search.clear();
                                    ui.close_menu();
                                }
                                if ui.key_button("Remove").clicked() {
                                    remove = Some(j);
                                    ui.close_menu();
                                }
                            });
                            if resp
                                .on_hover_text(if offline {
                                    "Click to reactivate • Right-click for options"
                                } else {
                                    "Open editor • Right-click for options"
                                })
                                .clicked()
                            {
                                if offline || slot.disconnected() {
                                    load = Some((slot.path.clone(), Some(j)))
                                } else {
                                    self.fx.editing = Some((i, j));
                                    self.fx.original = true;
                                    self.fx.search.clear();
                                }
                            }
                            let (rect, res) =
                                ui.allocate_exact_size(vec2(31., 31.), Sense::click_and_drag());
                            if res.dragged() {
                                slot.wet = (slot.wet - res.drag_delta().y * 0.008).clamp(0., 1.);
                                self.changed = true;
                            }
                            if res.double_clicked() {
                                slot.wet = 1.;
                                self.changed = true;
                            }
                            res.on_hover_text(format!(
                                "Mix {:.0}% • Drag vertically",
                                slot.wet * 100.
                            ));
                            let center = rect.center();
                            let p = ui.painter();
                            p.circle_filled(center, 12., rgb(18, 19, 21));
                            p.circle_stroke(center, 12., (1., sub(ui)));
                            let angle = 2.35 + 4.72 * slot.wet;
                            p.add(Shape::line(
                                (0..=28)
                                    .map(|k| {
                                        center
                                            + Vec2::angled(2.35 + (angle - 2.35) * k as f32 / 28.)
                                                * 12.
                                    })
                                    .collect(),
                                (2., ac),
                            ));
                            p.line_segment(
                                [center, center + Vec2::angled(angle) * 9.],
                                (2., Color32::WHITE),
                            );
                            let (led, res) = ui.allocate_exact_size(vec2(17., 25.), Sense::click());
                            if res.on_hover_text("Enable effect").clicked() {
                                slot.enabled = !slot.enabled;
                                self.changed = true;
                            }
                            ui.painter().circle_filled(
                                led.center(),
                                4.,
                                if slot.enabled && !offline { rgb(70,208,125) } else { rgb(122,129,140) },
                            );
                        })
                        .response;
                    if r.hovered() || ui.rect_contains_pointer(r.rect) {
                        if let Some(d) = crate::navigation::shift_wheel(ui) {
                            move_slot = Some((j, d))
                        }
                    }
                });
            }
        });
        if self.fx.native {
            let mut open = true;
            let title = ["Equalizer", "Voice", "Dynamics", "Space", "Stereo"][self.fx.selected_fx];
            crate::dialogs::Sheet::new("native-rack", egui_phosphor::regular::SLIDERS, title)
                .note(&t.name)
                .show(ui.ctx(), PAL[t.color], &mut open, |ui| {
                    ui.set_min_width(370.);
                    ui.horizontal(|ui| {
                        for (k, n) in ["EQ", "Voice", "Dynamics", "Space", "Stereo"]
                            .iter()
                            .enumerate()
                        {
                            ui.choice(&mut self.fx.selected_fx, k, *n);
                        }
                    });
                    let tint = PAL[[0, 3, 1, 4, 6][self.fx.selected_fx]];
                    let (r, _) = ui.allocate_exact_size(vec2(370., 80.), Sense::hover());
                    ui.painter().rect_filled(r, 5, rgb(17, 18, 21));
                    let level = if i == usize::MAX {
                        self.meter
                    } else {
                        self.peaks.get(i).copied().unwrap_or_default()
                    };
                    let phase = ui.input(|a| a.time) as f32;
                    let pts = (0..=120)
                        .map(|k| {
                            let x = k as f32 / 120.;
                            let y = match self.fx.selected_fx {
                                0 => {
                                    let b = (x * 2.) as usize;
                                    let v = t.eq[b.min(2)];
                                    let hz = 25. * 720f32.powf(x);
                                    let response = t
                                        .native
                                        .bands
                                        .iter()
                                        .map(|[f, g, q]| g / (1. + ((hz / f - f / hz) * q).powi(2)))
                                        .sum::<f32>();
                                    ((v + (t.eq[(b + 1).min(2)] - v) * (x * 2.).fract() + response)
                                        / 20.)
                                        .clamp(-1., 1.)
                                }
                                2 => 2. * x.powf(1. / (1. + t.comp * 3.)) - 1.,
                                3 => {
                                    (x * 38. + phase * 2.).sin()
                                        * (1. - x).powf(1. + t.room)
                                        * (0.4 + level.min(0.6))
                                }
                                4 => (x * 12. + phase).sin() * t.width * 0.45,
                                _ => {
                                    (x * 24. + phase * 4.).sin() * (x * 3.14).sin() * level.min(1.)
                                }
                            };
                            pos2(r.left() + x * r.width(), r.center().y - y * 34.)
                        })
                        .collect();
                    ui.painter().add(Shape::line(pts, (2., tint)));
                    ui.horizontal_wrapped(|ui| {
                        macro_rules! slider {
                            ($v:expr,$a:expr,$b:expr,$name:expr) => {
                                self.changed |= dial(
                                    ui,
                                    $name,
                                    $v,
                                    $a,
                                    $b,
                                    match $name {
                                        "Cutoff Hz" => 20000.,
                                        "Clipper" | "Width" => 1.,
                                        _ => 0.,
                                    },
                                    tint,
                                )
                            };
                        }
                        match self.fx.selected_fx {
                            0 => {
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        for n in 0..7 {
                                            ui.choice(&mut self.fx.band, n, format!("{}", n + 1));
                                        }
                                    });
                                    let band = &mut t.native.bands[self.fx.band];
                                    self.changed |= ui
                                        .add(
                                            Slider::new(&mut band[0], 25.0..=18000.)
                                                .logarithmic(true)
                                                .suffix(" Hz")
                                                .text("Frequency"),
                                        )
                                        .changed();
                                    self.changed |= ui
                                        .add(
                                            Slider::new(&mut band[1], -18.0..=18.)
                                                .suffix(" dB")
                                                .text("Gain"),
                                        )
                                        .changed();
                                    self.changed |= ui
                                        .add(Slider::new(&mut band[2], 0.25..=10.).text("Q"))
                                        .changed();
                                });
                                ui.end_row();
                                txt(ui, "Tone");
                                for (j, n) in ["Low", "Mid", "High"].into_iter().enumerate() {
                                    slider!(&mut t.eq[j], -18., 18., n);
                                }
                                slider!(&mut t.cutoff, 80., 20000., "Cutoff Hz");
                                if ui.key_button("Reset EQ").clicked() {
                                    t.native.bands = Native::default().bands;
                                    t.eq = [0.; 3];
                                    t.cutoff = 20000.;
                                    self.changed = true
                                }
                            }
                            1 => {
                                txt(ui, "RUSTLE VOICE");
                                slider!(&mut t.tune, 0., 1., "Tuning");
                                slider!(&mut t.deess, 0., 1., "De-esser");
                                slider!(&mut t.gate, 0., 0.25, "Gate");
                                ui.small(
                                    "Experimental chromatic correction for monophonic vocals.",
                                );
                                if ui.key_button("Clean vocal").clicked() {
                                    t.deess = 0.36;
                                    t.gate = 0.006;
                                    t.comp = 0.41;
                                    t.eq = [-2., 1., 1.5];
                                    t.room = 0.09;
                                    self.changed = true
                                }
                            }
                            2 => {
                                txt(ui, "RUSTLE DYNAMICS");
                                slider!(&mut t.comp, 0., 1., "Compressor");
                                slider!(&mut t.drive, 0., 1., "Drive");
                                slider!(&mut t.limit, 0.05, 1., "Clipper");
                                slider!(&mut t.gate, 0., 0.25, "Gate");
                            }
                            3 => {
                                txt(ui, "RUSTLE SPACE");
                                slider!(&mut t.echo, 0., 1., "Delay");
                                slider!(&mut t.room, 0., 1., "Room");
                                slider!(&mut t.native.pulse, 0., 1., "Pulse");
                            }
                            _ => {
                                txt(ui, "RUSTLE STEREO");
                                slider!(&mut t.pan, -1., 1., "Pan");
                                slider!(&mut t.width, 0., 2., "Width");
                                self.changed |=
                                    ui.checkbox(&mut t.flip, "Invert polarity").changed();
                            }
                        }
                    });
                });
            self.fx.native = open;
        }
        if let Some((j, dest)) = transfer {
            self.fx.panels.open.clear();
            let fx = std::mem::take(&mut t.inserts[j]);
            let dest = &mut self.p.channel_mut(dest).unwrap().inserts;
            if let Some(empty) = dest.iter_mut().find(|x| x.path.as_os_str().is_empty()) {
                *empty = fx;
            } else {
                dest.push(fx);
            }
            self.fx.editing = None;
            self.changed = true;
            return;
        }
        if let Some(j) = remove {
            t.inserts[j] = Insert::default();
            self.fx.editing = None;
            self.fx.window = None;
            self.changed = true
        }
        if let Some((j, d)) = move_slot {
            let k = j.saturating_add_signed(d);
            if k == t.inserts.len() {
                t.inserts.push(Insert::default());
            }
            if k < t.inserts.len() {
                t.inserts.swap(j, k);
                self.fx.panels.open.clear();
                self.changed = true;
                self.fx.editing = None
            }
        }
        while t
            .inserts
            .last()
            .is_some_and(|s| s.path.as_os_str().is_empty())
        {
            t.inserts.pop();
        }
        if let Some((path, j)) = load {
            self.load_insert(path, j)
        }
    }
    pub fn fx_dialogs(&mut self, ctx: &Context) {
        self.collect_insert();
        self.native_panels(ctx);
        if self.p.tracks.is_empty() {
            self.fx.master = true;
            self.fx.rename = false;
        }
        let mut open = self.fx.rename;
        if open {
            let t = &mut self.p.tracks[self.sel];
            let mut done = false;
            let c = PAL[t.color];
            crate::dialogs::Sheet::new("track-name", egui_phosphor::regular::TEXT_T, "Track name and color")
                .width(290.)
                .show(ctx, c, &mut open, |ui| {
                    let r = ui.add(
                        TextEdit::singleline(&mut t.name)
                            .margin(vec2(9., 7.))
                            .desired_width(290.),
                    );
                    if self.fx.focus {
                        r.request_focus();
                        self.fx.focus = false
                    }
                    self.changed |= r.changed();
                    ui.horizontal(|ui| {
                        for (i, c) in PAL.iter().enumerate() {
                            let (r, b) = ui.allocate_exact_size(vec2(31., 32.), Sense::click());
                            let on = t.color == i;
                            ui.painter()
                                .circle_filled(r.center(), if on { 11. } else { 9. }, *c);
                            if on {
                                ui.painter().circle_stroke(r.center(), 14., (1.8, *c));
                            }
                            if b.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                t.color = i;
                                self.changed = true
                            }
                        }
                    });
                    done = ui.key_button("Done").clicked()
                        || ui.input(|a| a.key_pressed(Key::Enter) || a.key_pressed(Key::Escape));
                });
            self.fx.rename = open && !done
        }
        let mut open = self.plugins;
        if open {
            if self.fx.refreshed.is_none_or(|d| d.elapsed().as_secs() > 2) {
                self.fx.catalog = fs::read_to_string(home().join("inventory"))
                    .unwrap_or_default()
                    .lines()
                    .map(PathBuf::from)
                    .filter(|x| {
                        x.extension()
                            .is_some_and(|s| s.eq_ignore_ascii_case("vst3"))
                    })
                    .collect();
                self.fx.refreshed = Some(Instant::now())
            }
            let mut choice = None;
            let ac = self.accent();
            let owner = if self.fx.master {
                "Master".to_owned()
            } else {
                self.p.tracks[self.sel].name.clone()
            };
            let tall = (ctx.screen_rect().height() - 220.).clamp(200., 420.);
            crate::dialogs::Sheet::new("picker", egui_phosphor::regular::PLUG, "Add effect")
                .note(format!("to {owner}"))
                .width(560.)
                .show(ctx, ac, &mut open, |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.fx.filter)
                            .hint_text("Search effects or vendors")
                            .margin(vec2(9., 5.))
                            .desired_width(280.),
                    );
                    if ui.key_button("Open VST3…").clicked() {
                        choice = FileDialog::new().add_filter("VST3", &["vst3"]).pick_file()
                    }
                    if ui.key_button("+ Folder").clicked() {
                        if let Some(x) = FileDialog::new().pick_folder() {
                            use std::io::Write;
                            if let Ok(mut f) = fs::OpenOptions::new()
                                .append(true)
                                .create(true)
                                .open(home().join("folders"))
                            {
                                let _ = writeln!(f, "{}", x.display());
                                catalog::launch()
                            }
                        }
                    }
                    if ui.key_button("Scan").clicked() {
                        catalog::launch()
                    }
                });
                if self.fx.loading.is_some() {
                    ui.spinner();
                }
                if self.status != "Ready" {
                    ui.weak(&self.status);
                }
                ScrollArea::vertical()
                    .max_height(tall)
                    .auto_shrink([false, true])
                    .id_salt("catalog")
                    .show(ui, |ui| {
                        let filter = self.fx.filter.to_lowercase();
                        let cards: Vec<_> = crate::native::EFFECTS
                            .into_iter()
                            .filter(|k| {
                                format!("rustle {} {}", k.info().1, k.info().2)
                                    .to_lowercase()
                                    .contains(&filter)
                            })
                            .collect();
                        let w = ((ui.available_width() - 24.) / 3.).max(150.);
                        for row in cards.chunks(3) {
                            ui.horizontal(|ui| {
                                for &kind in row {
                                    if card(ui, kind, w).clicked() {
                                        choice = Some(kind.insert().path);
                                    }
                                }
                            });
                        }
                        ui.add_space(4.);
                        CollapsingHeader::new("Channel strip")
                            .default_open(false)
                            .show(ui, |ui| {
                                for (j, name) in
                                    ["Equalizer", "Voice", "Dynamics", "Space", "Stereo"]
                                        .iter()
                                        .enumerate()
                                {
                                    if format!("rustle {name}")
                                        .to_lowercase()
                                        .contains(&self.fx.filter.to_lowercase())
                                        && ui.tab_button(false, *name).clicked()
                                    {
                                        self.fx.native = true;
                                        self.fx.selected_fx = j;
                                        self.plugins = false;
                                        self.fx.replace = None;
                                    }
                                }
                            });
                        let mut by = std::collections::BTreeMap::new();
                        for x in &self.fx.catalog {
                            if !x
                                .to_string_lossy()
                                .to_lowercase()
                                .contains(&self.fx.filter.to_lowercase())
                            {
                                continue;
                            }
                            let vendor = if host::shell_class(x).is_some() {
                                "Waves".to_owned()
                            } else {
                                x.parent()
                                    .and_then(|p| p.file_name())
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .to_string()
                            };
                            by.entry(if vendor.eq_ignore_ascii_case("vst3") {
                                "Other".into()
                            } else {
                                vendor
                            })
                            .or_insert_with(Vec::new)
                            .push(x);
                        }
                        for (v, list) in by {
                            CollapsingHeader::new(format!("{}    {}", v, list.len()))
                                .default_open(true)
                                .show(ui, |ui| {
                                    for x in list {
                                        if ui
                                            .selectable_label(
                                                false,
                                                x.file_stem().unwrap_or_default().to_string_lossy(),
                                            )
                                            .on_hover_text(x.display().to_string())
                                            .clicked()
                                        {
                                            choice = Some(x.clone())
                                        }
                                    }
                                });
                        }
                    });
            });
            self.plugins &= open;
            if !open {
                self.fx.replace = None;
            }
            if let Some(x) = choice {
                let j = self
                    .fx
                    .replace
                    .take()
                    .filter(|(i, _)| *i == if self.fx.master { usize::MAX } else { self.sel })
                    .map(|(_, j)| j);
                self.load_insert(x, j)
            }
        }
        if let Some((i, j)) = self.fx.editing {
            let Some(slot) = self.p.channel_mut(i).and_then(|t| t.slot_mut(j)) else {
                self.fx.editing = None;
                return;
            };
            if slot.native().is_some() {
                self.fx.editing = None;
                self.fx.original = false;
                self.open_panel(i, j);
                return;
            }
            let Some(live) = slot.live.clone() else {
                self.fx.editing = None;
                return;
            };
            let mut open = true;
            let mut editor = std::mem::take(&mut self.fx.original);
            let mut automate = None;
            crate::dialogs::Sheet::new("parameters", egui_phosphor::regular::SLIDERS_HORIZONTAL, &slot.name)
                .note(format!("{}  ·  Right-click a control to automate it", slot.vendor))
                .width(460.)
                .show(ctx, PAL[0], &mut open, |ui| {
                    ui.horizontal(|ui| {
                        if ui.key_button("Plugin editor").clicked() {
                            editor = true
                        }
                        ui.label(format!("{} samples", slot.latency));
                    });
                    ui.add(
                        TextEdit::singleline(&mut self.fx.search).hint_text("Filter parameters"),
                    );
                    let key = (i, j, std::sync::Arc::as_ptr(&live) as usize);
                    if !editor && self.fx.params_for != Some(key) {
                        if let Ok(plug) = live.try_lock() {
                            if let Ok(list) = plug.get_parameters() {
                                self.fx.params = list
                                    .into_iter()
                                    .filter(|p| !p.is_read_only)
                                    .map(|p| (p.id, p.name, p.value))
                                    .collect();
                                self.fx.params_for = Some(key);
                            }
                        }
                    }
                    let filter = self.fx.search.to_lowercase();
                    ScrollArea::vertical().max_height(380.).show(ui, |ui| {
                        for (id, name, v) in self
                            .fx
                            .params
                            .iter_mut()
                            .filter(|p| p.1.to_lowercase().contains(&filter))
                        {
                            ui.push_id(*id, |ui| {
                                let response = ui.add(Slider::new(v, 0.0..=1.).text(name.as_str()));
                                response.context_menu(|ui| {
                                    if crate::automation::entry(ui) {
                                        automate = Some((*id, name.clone(), *v as f32));
                                    }
                                });
                                if response.changed() {
                                    if let Ok(mut plug) = live.lock() {
                                        if let Err(e) = plug.set_parameter(*id, *v) {
                                            self.notice = Some(err(e));
                                        } else {
                                            self.dirty = true;
                                            slot.data = host::snapshot(&mut plug, &slot.path)
                                                .unwrap_or_else(|_| slot.data.clone());
                                        }
                                    }
                                }
                            });
                        }
                    });
                });
            if let Some((id, name, v)) = automate {
                self.automate_param(i, j, id, &name, v);
                self.fx.editing = None;
            }
            if editor {
                self.fx.params_for = None;
                if self.fx.window.as_ref().is_some_and(|w| w.raise(&live)) {
                    self.fx.editing = None;
                    return;
                }
                self.fx.window = None;
                let Some(slot) = self.p.channel_mut(i).and_then(|t| t.slot_mut(j)) else {
                    self.fx.editing = None;
                    return;
                };
                if slot.disconnected() {
                    let path = slot.path.clone();
                    self.fx.editing = None;
                    if j == crate::panels::SYNTH {
                        self.notice =
                            Some("This instrument stopped. Load it again to continue.".into());
                    } else {
                        self.load_for(i, path, Some(j));
                    }
                    return;
                }
                match host::Editor::open(live.clone()) {
                    Ok(w) => {
                        self.fx.editing = None;
                        self.fx.window = Some(w);
                        self.dirty = true
                    }
                    Err(_) if live.lock().map_or(true, |p| p.isolation_pid().is_none()) => {
                        self.fx.editing = None;
                        self.notice=Some("The plugin closed while opening its editor. Click the insert to restart it from its last snapshot.".into());
                    }
                    Err(e) => self.notice = Some(err(e)),
                }
            }
            if !open {
                self.fx.editing = None;
            }
        }
    }
}

#[test]
fn slot_position_survives_reload() {
    let mut s = Studio::new(None);
    s.a = None;
    s.push(Track::new(Sound::Keys, 0));
    let (tx, rx) = channel();
    let mut fx = Insert::default();
    fx.path = PathBuf::from("PositionTest.vst3");
    fx.enabled = true;
    fx.wet = 1.;
    tx.send(Ok(fx)).unwrap();
    s.fx.loading = Some((0, s.p.tracks[0].name.clone(), Some(4), rx));
    s.collect_insert();
    let dir = std::env::temp_dir().join(format!("rustle-slots-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("slots.rustle");
    s.p.save(&path).unwrap();
    let p = Project::load(&path).unwrap();
    let chain = &p.tracks[0].inserts;
    assert_eq!(chain.len(), 5);
    assert!(chain[..4]
        .iter()
        .all(|s| s.path.as_os_str().is_empty() && !s.enabled));
    assert_eq!(chain[4].path, PathBuf::from("PositionTest.vst3"));
    assert_eq!(chain[4].wet, 1.);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
#[ignore]
fn restore_effect() {
    let mut s = Studio::new(None);
    s.a = None;
    s.push(Track::new(Sound::Keys, 0));
    let path = PathBuf::from(std::env::var("RUSTLE_TEST_FX").unwrap());
    let mut slot = Insert::load(&path, 48000, &[]).unwrap();
    slot.wet = 0.37;
    slot.curves.push((1, "Test".into(), vec![[1., 0.4]]));
    slot.offline.store(true, Relaxed);
    assert!(slot.disconnected());
    let data = slot.data.clone();
    slot.capture().unwrap();
    assert_eq!(data, slot.data);
    s.p.tracks[0].inserts.push(slot);
    s.load_for(0, path, Some(0));
    for _ in 0..800 {
        s.collect_insert();
        if s.fx.loading.is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let slot = &s.p.tracks[0].inserts[0];
    assert!(!slot.disconnected());
    assert_eq!(slot.wet, 0.37);
    assert_eq!(slot.curves.len(), 1);
}
