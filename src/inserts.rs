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
    // The window that adds an instrument, or changes the one on a track.
    pub adding: bool,
    pub onto: Option<usize>,
    pub synths: (Vec<PathBuf>, Option<Instant>),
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
    // A track preset being read, and the track it goes to.
    pub preset: Option<(usize, String, Receiver<crate::preset::Loaded>)>,
    // Reload in the background without opening the editor.
    pub quiet: bool,
    pub checked: Option<Instant>,
    // Error count per plugin at the last check, and recent restarts per file.
    pub health: std::collections::HashMap<usize, u32>,
    pub restarts: std::collections::HashMap<PathBuf, (u8, Instant)>,
}
fn card(ui: &mut Ui, kind: crate::native::Kind, w: f32) -> Response {
    let (_, name, hint) = kind.info();
    let c = crate::panels::tint(kind);
    tile(ui, w, crate::panels::icon_of(kind), name, hint, c)
}
fn tile(ui: &mut Ui, w: f32, glyph: &str, name: &str, hint: &str, c: Color32) -> Response {
    let (r, b) = ui.allocate_exact_size(vec2(w, 68.), Sense::click());
    let hot = ui
        .ctx()
        .animate_bool_with_time(b.id.with("hot"), b.hovered(), 0.12);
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
        glyph,
        FontId::proportional(22. + 2. * hot),
        c,
    );
    let mut title = text::LayoutJob::simple_singleline(
        name.to_owned(),
        FontId::proportional(13.5),
        ui.visuals().text_color(),
    );
    title.wrap = text::TextWrapping::truncate_at_width(w - 52.);
    let title = p.layout_job(title);
    p.galley(r.left_top() + vec2(44., 11.), title, ui.visuals().text_color());
    let hint = p.layout(
        hint.to_owned(),
        FontId::proportional(10.5),
        sub(ui),
        w - 50.,
    );
    p.with_clip_rect(r.shrink(3.))
        .galley(r.left_top() + vec2(44., 30.), hint, sub(ui));
    b.on_hover_cursor(CursorIcon::PointingHand)
}
fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(5.);
    ui.label(RichText::new(text).size(12.).strong().color(sub(ui)));
}
// Folder of the maker, as shown under a plugin's name.
fn maker(path: &std::path::Path) -> String {
    let name = path
        .parent()
        .and_then(|p| p.file_name())
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    if name.eq_ignore_ascii_case("vst3") {
        "VST3".into()
    } else {
        name
    }
}
type Generator = (Sound, u8, &'static str, &'static str, &'static str);
const GENERATORS: [Generator; 9] = {
    use egui_phosphor::regular as i;
    [
        (Sound::Keys, 0, "Prism Keys", "Soft keys", i::PIANO_KEYS),
        (Sound::Keys, 1, "Prism FM", "Bell-like FM", i::PIANO_KEYS),
        (Sound::Keys, 2, "Prism Pad", "Wide pad", i::PIANO_KEYS),
        (Sound::Keys, 3, "Prism Organ", "Organ", i::PIANO_KEYS),
        (Sound::Bass, 0, "Bass", "Round bass", i::WAVE_SINE),
        (Sound::Pluck, 0, "Pluck", "Short pluck", i::GUITAR),
        (Sound::Kick, 0, "Kick", "Drum", i::RECORD),
        (Sound::Clap, 0, "Clap", "Drum", i::HANDS_CLAPPING),
        (Sound::Hat, 0, "Hat", "Drum", i::DISC),
    ]
};
impl Studio {
    pub fn choose_instrument(&mut self, onto: Option<usize>) {
        self.fx.adding = true;
        self.fx.onto = onto;
        self.fx.filter.clear();
        self.fx.synths.1 = None;
        self.status = "Ready".into();
    }
    // Shows a new channel where the user was looking: the rack stays open if it was in use.
    fn place_channel(&mut self, new: Option<Track>, onto: Option<usize>) -> usize {
        let (rack, pat) = (self.tab == 0, self.pat);
        let i = onto.unwrap_or(self.p.tracks.len());
        if let Some(t) = new {
            self.push(t);
        }
        self.select(i);
        if rack && onto.is_none() {
            self.show_pattern(i, pat);
        } else {
            self.tab = 1;
        }
        self.expanded = false;
        self.changed = true;
        i
    }
    pub fn add_plugin(&mut self, path: PathBuf, onto: Option<usize>) {
        if self.fx.loading.is_some() {
            return;
        }
        let new = onto.is_none().then(|| {
            let mut t = Track::new(Sound::Keys, self.p.tracks.len());
            t.name = path.file_stem().unwrap_or_default().to_string_lossy().into();
            t
        });
        let i = self.place_channel(new, onto);
        self.load_for(i, path, Some(crate::panels::SYNTH));
    }
    pub fn add_generator(&mut self, sound: Sound, patch: u8, name: &str, onto: Option<usize>) {
        let flux = name == "Flux";
        let new = onto.is_none().then(|| {
            let mut t = Track::new(sound, self.p.tracks.len());
            t.name = name.into();
            t
        });
        let i = self.place_channel(new, onto);
        let t = &mut self.p.tracks[i];
        t.sound = sound;
        t.patch = patch;
        t.instrument = flux.then(|| {
            let mut slot = crate::native::Kind::Flux.insert();
            slot.data = crate::native::encode(&crate::native::preset(0));
            slot
        });
        if t.clips.is_empty() {
            t.clips.push(Clip::new(0., t.size, 0));
        }
        if flux {
            self.open_panel(i, crate::panels::SYNTH);
        }
    }
    fn instruments_window(&mut self, ctx: &Context) {
        use egui_phosphor::regular as icon;
        let mut open = self.fx.adding;
        if !open && !crate::dialogs::Sheet::closing(ctx, "instruments") {
            return;
        }
        if self.fx.synths.1.is_none_or(|t| t.elapsed().as_secs() > 1) {
            self.fx.synths = (catalog::instruments(), Some(Instant::now()));
        }
        let ac = self.accent();
        let onto = self.fx.onto.filter(|&i| i < self.p.tracks.len());
        let tall = (ctx.screen_rect().height() - 200.).clamp(200., 470.);
        let (title, note) = match onto {
            Some(i) => ("Change instrument", format!("on {}", self.p.tracks[i].name)),
            None => ("Add instrument", "to a new channel".into()),
        };
        let mut built = None;
        let mut plugin = None;
        let mut samples = vec![];
        crate::dialogs::Sheet::new("instruments", icon::PIANO_KEYS, title)
            .note(note)
            .width(600.)
            .show(ctx, ac, &mut open, |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.fx.filter)
                            .hint_text("Search instruments")
                            .margin(vec2(9., 5.))
                            .desired_width(230.),
                    );
                    if onto.is_none()
                        && ui
                            .key_button(format!("{}  Sample…", icon::WAVEFORM))
                            .on_hover_text("Turn an audio file into a channel")
                            .clicked()
                    {
                        samples = FileDialog::new()
                            .add_filter("Sample", &crate::rack::AUDIO)
                            .pick_files()
                            .unwrap_or_default();
                    }
                    if ui
                        .enabled_button(!catalog::busy(), Button::new("Scan"))
                        .on_hover_text("Look for new plug-ins on this computer")
                        .clicked()
                    {
                        catalog::launch();
                    }
                    if ui
                        .key_button("Other file…")
                        .on_hover_text("Open a VST3 from an unusual place")
                        .clicked()
                    {
                        plugin = FileDialog::new()
                            .set_directory(r"C:\Program Files\Common Files\VST3")
                            .add_filter("VST3 instrument", &["vst3"])
                            .pick_file();
                    }
                });
                let filter = self.fx.filter.to_lowercase();
                ScrollArea::vertical()
                    .max_height(tall)
                    .auto_shrink([false, true])
                    .id_salt("instruments")
                    .show(ui, |ui| {
                        let w = ((ui.available_width() - 24.) / 3.).max(150.);
                        heading(ui, "YOUR PLUG-INS");
                        let found: Vec<_> = self
                            .fx
                            .synths
                            .0
                            .iter()
                            .filter(|p| p.to_string_lossy().to_lowercase().contains(&filter))
                            .collect();
                        for row in found.chunks(3) {
                            ui.horizontal(|ui| {
                                for path in row {
                                    let name = path.file_stem().unwrap_or_default();
                                    let name = name.to_string_lossy();
                                    if tile(ui, w, icon::PLUG, &name, &maker(path), PAL[4])
                                        .on_hover_text(path.display().to_string())
                                        .clicked()
                                    {
                                        plugin = Some(path.to_path_buf());
                                    }
                                }
                            });
                        }
                        if catalog::busy() {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.weak("Looking for VST3 instruments…");
                            });
                        } else if self.fx.synths.0.is_empty() {
                            ui.weak("No VST3 instruments found. Press Scan after installing one.");
                        } else if found.is_empty() {
                            ui.weak("Nothing with that name");
                        }
                        heading(ui, "MADE FOR RUSTLE");
                        let hint = "Synthesizer with 38 ready sounds";
                        let all: Vec<Generator> =
                            std::iter::once((Sound::Keys, 0, "Flux", hint, icon::SPARKLE))
                                .chain(GENERATORS)
                                .filter(|g| {
                                    format!("rustle {} {}", g.2, g.3)
                                        .to_lowercase()
                                        .contains(&filter)
                                })
                                .collect();
                        for row in all.chunks(3) {
                            ui.horizontal(|ui| {
                                for &(sound, patch, name, hint, glyph) in row {
                                    let c = match name {
                                        "Flux" => PAL[0],
                                        _ if hint == "Drum" => PAL[7],
                                        _ => PAL[3],
                                    };
                                    if tile(ui, w, glyph, name, hint, c).clicked() {
                                        built = Some((sound, patch, name));
                                    }
                                }
                            });
                        }
                    });
            });
        if self.recording() {
            return;
        }
        let done = built.is_some() || plugin.is_some() || !samples.is_empty();
        for path in samples {
            self.add_sampler(&path);
        }
        if let Some((sound, patch, name)) = built {
            self.add_generator(sound, patch, name, onto);
        }
        if let Some(path) = plugin {
            self.add_plugin(path, onto);
        }
        self.fx.adding = open && !done;
    }
    pub fn rename_track(&mut self) {
        self.fx.rename = true;
        self.fx.focus = true
    }
    fn load_insert(&mut self, path: PathBuf, j: Option<usize>) {
        if self.fx.loading.is_some() {
            return;
        }
        let i = if self.fx.master { usize::MAX } else { self.sel };
        self.load_for(i, path, j);
    }
    // Restart plugins whose process ended, with their last saved settings.
    fn watch_plugins(&mut self) {
        if self.fx.loading.is_some()
            || self.recording()
            || self.job.is_some()
            || self
                .fx
                .checked
                .is_some_and(|t| t.elapsed().as_millis() < 1000)
        {
            return;
        }
        self.fx.checked = Some(Instant::now());
        let mut dead = None;
        let mut health = std::collections::HashMap::new();
        for i in (0..self.p.tracks.len()).chain([usize::MAX]) {
            let Some(t) = self.p.channel(i) else { continue };
            let slots = t.inserts.iter().enumerate();
            for (j, slot) in slots.chain(t.instrument.iter().map(|s| (crate::panels::SYNTH, s))) {
                let Some(live) = &slot.live else { continue };
                let id = std::sync::Arc::as_ptr(live) as usize;
                let errors = slot.errors.load(Relaxed);
                let before = self.fx.health.get(&id).copied().unwrap_or(errors);
                health.insert(id, errors);
                if errors.wrapping_sub(before) > 20 {
                    // A stuck audio connection is only noticed by the next command.
                    if let Ok(plug) = live.try_lock() {
                        plug.latency_samples();
                    }
                }
                if dead.is_none() && slot.disconnected() {
                    dead = Some((i, j, slot.path.clone(), slot.name.clone()));
                }
            }
        }
        self.fx.health = health;
        let Some((i, j, path, name)) = dead else {
            return;
        };
        let entry = self
            .fx
            .restarts
            .entry(path.clone())
            .or_insert((0, Instant::now()));
        if entry.1.elapsed().as_secs() > 60 {
            *entry = (0, Instant::now());
        }
        // A plugin that keeps failing waits for a click instead of restarting forever.
        if entry.0 >= 2 {
            return;
        }
        entry.0 += 1;
        self.load_for(i, path, Some(j));
        self.fx.quiet = true;
        self.status = format!("{name} stopped. Starting it again…");
    }
    pub fn load_for(&mut self, i: usize, path: PathBuf, j: Option<usize>) {
        if self.fx.loading.is_some() {
            return;
        }
        let Some(t) = self.p.channel(i) else { return };
        let instrument = j == Some(crate::panels::SYNTH);
        let old = if instrument {
            t.instrument.as_ref()
        } else {
            j.and_then(|k| t.inserts.get(k))
        };
        let data = old
            .filter(|x| x.path == path)
            .map(|x| x.data.clone())
            .unwrap_or_default();
        let hz = self.a.as_ref().map_or(self.hz, |a| a.hz);
        let (tx, rx) = channel();
        self.fx.quiet = false;
        self.fx.loading = Some((i, t.name.clone(), j, rx));
        self.status = if crate::native::Kind::of(&path).is_some() {
            "Adding effect…".into()
        } else {
            "Opening VST3 in a separate process…".into()
        };
        std::thread::spawn(move || {
            let _ = tx.send(Insert::load_role(&path, hz, &data, instrument));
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
                let k = if j == Some(crate::panels::SYNTH) {
                    if let Some(old) = t.instrument.as_ref().filter(|s| s.path == fx.path) {
                        fx.curves = old.curves.clone();
                        fx.enabled = old.enabled;
                    }
                    t.sound = Sound::Keys;
                    t.instrument = Some(fx);
                    crate::panels::SYNTH
                } else if let Some(k) = j {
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
                self.wire_sidechain(i);
                let foreign = self
                    .p
                    .channel_mut(i)
                    .and_then(|t| t.slot_mut(k))
                    .is_some_and(|s| s.native().is_none());
                if std::mem::take(&mut self.fx.quiet) {
                    return;
                }
                if foreign && self.prefs.quiet_plugins {
                    self.plugins = false;
                    return;
                }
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
        let mut dropped = None;
        let mut preset = None;
        let carried = crate::moves::dragged::<crate::moves::SlotDrag>(ui.ctx()).filter(|d| d.0 == i);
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
                                ui.allocate_exact_size(vec2(w - 85., 31.), Sense::click_and_drag());
                            resp.dnd_set_drag_payload(crate::moves::SlotDrag(i, j));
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
                                    "Click to open  ·  Drag to move  ·  Right-click for options"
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
                            p.circle_filled(center, 12., crate::looks::deep(ui));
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
                    if let Some(d) = carried.as_ref().filter(|d| d.1 != j) {
                        let at = ui.ctx().pointer_interact_pos().unwrap_or_default();
                        if r.rect.expand(1.).contains(at) {
                            use crate::moves::Spot;
                            let below = at.y > r.rect.center().y;
                            let spot = if below { Spot::After(j) } else { Spot::Before(j) };
                            crate::moves::mark(ui.painter(), r.rect, spot, false, ac);
                            if ui.input(|i| i.pointer.any_released()) {
                                dropped = Some((d.1, j + usize::from(below)));
                            }
                        }
                    }
                    if r.hovered() || ui.rect_contains_pointer(r.rect) {
                        if let Some(d) = crate::navigation::shift_wheel(ui) {
                            move_slot = Some((j, d))
                        }
                    }
                });
            }
            ui.add_space(4.);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.;
                let size = vec2((w - 25.) / 2., 27.);
                for (load, icon, label, hint) in [
                    (
                        false,
                        egui_phosphor::regular::FLOPPY_DISK,
                        "Save preset",
                        "Keeps these effects, the mixer settings and the instrument in an .rst file",
                    ),
                    (
                        true,
                        egui_phosphor::regular::FOLDER_OPEN,
                        "Load preset",
                        "You can also drag an .rst file onto the track",
                    ),
                ] {
                    let text = RichText::new(format!("{icon}  {label}")).size(12.);
                    let button = Button::new(text).min_size(size);
                    if ui.enabled_button(true, button).on_hover_text(hint).clicked() {
                        preset = Some(load);
                    }
                }
            });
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
                    ui.painter().rect_filled(r, 5, crate::looks::deep(ui));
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
        match preset {
            Some(false) => return self.save_preset(i),
            Some(true) => return self.browse_preset(i),
            None => {}
        }
        if let Some((j, dest)) = transfer {
            self.send_slot(i, j, dest);
            return;
        }
        if let Some((from, to)) = dropped {
            self.place_slot(i, from, to);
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
        self.collect_preset();
        self.watch_plugins();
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
        self.instruments_window(ctx);
        let mut open = self.plugins;
        if open || crate::dialogs::Sheet::closing(ctx, "picker") {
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
                        for (title, kinds) in crate::native::GROUPS {
                            let kinds: Vec<_> =
                                kinds.iter().filter(|k| cards.contains(k)).collect();
                            if kinds.is_empty() {
                                continue;
                            }
                            heading(ui, &title.to_uppercase());
                            for row in kinds.chunks(3) {
                                ui.horizontal(|ui| {
                                    for kind in row {
                                        if card(ui, **kind, w).clicked() {
                                            choice = Some(kind.insert().path);
                                        }
                                    }
                                });
                            }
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
                    self.load_for(i, path, Some(j));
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
                        self.notice = Some(
                            "The plugin closed while opening its window. It restarts with its last saved settings."
                                .into(),
                        );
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

#[test]
#[ignore = "VST3 local"]
fn a_late_block_does_not_lose_the_plugin() {
    let path = PathBuf::from(std::env::var("RUSTLE_TEST_FX").unwrap());
    let mut s = Studio::new(None);
    s.a = None;
    s.push(Track::new(Sound::Keys, 0));
    // Force the failure: no plugin answers within a microsecond.
    std::env::set_var("RUSTLE_TEST_LIMIT", "1");
    let mut slot = Insert::load(&path, 48000, &[]).unwrap();
    std::env::remove_var("RUSTLE_TEST_LIMIT");
    slot.wet = 0.37;
    let run = |slot: &Insert| {
        let mut buf = vst3_host::AudioBuffers::new(2, 2, host::N, 48000.);
        for _ in 0..60 {
            slot.process(&mut [[0.1; 2]; host::N], &mut buf, 0.);
        }
        slot.errors.load(Relaxed)
    };
    s.p.tracks[0].inserts.push(slot);
    s.watch_plugins();
    assert!(run(&s.p.tracks[0].inserts[0]) > 20);
    for _ in 0..200 {
        s.watch_plugins();
        s.collect_insert();
        std::thread::sleep(Duration::from_millis(25));
        let slot = &s.p.tracks[0].inserts[0];
        if s.fx.loading.is_none() && slot.errors.load(Relaxed) == 0 && !slot.disconnected() {
            break;
        }
    }
    let slot = &s.p.tracks[0].inserts[0];
    assert!(!slot.disconnected());
    assert_eq!(slot.wet, 0.37);
    assert_eq!(run(slot), 0);
    assert!(s.fx.editing.is_none(), "no window opens by itself");
}

#[test]
#[ignore = "Requires local synth"]
fn a_stopped_instrument_comes_back() {
    let path = PathBuf::from(std::env::var("RUSTLE_SYNTH").unwrap());
    let mut s = Studio::new(None);
    s.a = None;
    s.push(Track::new(Sound::Keys, 0));
    let wait = |s: &mut Studio| {
        for _ in 0..800 {
            s.watch_plugins();
            s.collect_insert();
            let slot = s.p.tracks[0].instrument.as_ref();
            if s.fx.loading.is_none() && slot.is_some_and(|i| !i.disconnected()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        panic!("{:?}", s.notice);
    };
    s.load_for(0, path, Some(crate::panels::SYNTH));
    wait(&mut s);
    assert_eq!(s.fx.editing.take(), Some((0, crate::panels::SYNTH)));
    let pid = {
        let slot = s.p.tracks[0].instrument.as_ref().unwrap();
        let live = slot.live.as_ref().unwrap().lock().unwrap();
        live.isolation_pid().unwrap()
    };
    let ended = std::process::Command::new("taskkill")
        .args(["/F", "/PID", &pid.to_string()])
        .output()
        .unwrap();
    assert!(ended.status.success());
    std::thread::sleep(Duration::from_millis(300));
    s.fx.checked = None;
    let slot = s.p.tracks[0].instrument.as_ref().unwrap();
    assert!(slot.disconnected());
    wait(&mut s);
    assert!(s.fx.editing.is_none());

    let mut note = Note::new(0., 60);
    note.len = 8.;
    s.p.tracks[0].patterns[0].push(note);
    s.p.tracks[0].clips = vec![Clip::new(0., 16., 0)];
    let mut e = engine::Engine::new(&s.p, 48000);
    let peak = (0..24000)
        .map(|i| e.frame(i, false)[0].abs())
        .fold(0., f32::max);
    assert!(peak > 0.001, "the synth plays again: {peak}");
}
