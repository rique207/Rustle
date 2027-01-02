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
    pub master: bool,
    pub replace: Option<(usize, usize)>,

    pub original: bool,
    // The window that adds an instrument, or changes the one on a track.
    pub adding: bool,
    pub onto: Option<usize>,
    pub synths: (Vec<PathBuf>, Option<Instant>),
    pub filter: String,
    pub search: String,
    pub loading: Option<(
        usize,
        String,
        Option<usize>,
        Receiver<project::Result<Insert>>,
    )>,
    pub editing: Option<(usize, usize)>,
    pub window: Option<host::Editor>,
    // A window that is being opened, and whose.
    pub coming: Option<(std::sync::Arc<host::Live>, Receiver<project::Result<host::Editor>>)>,
    // Plug-ins whose window was open since their settings were last read.
    pub opened: Vec<std::sync::Arc<host::Live>>,
    pub rename: bool,
    pub focus: bool,
    pub catalog: Vec<PathBuf>,
    pub refreshed: Option<Instant>,
    // A track preset being read, and the track it goes to.
    pub preset: Option<(usize, String, Receiver<crate::preset::Loaded>)>,
    // Reload in the background without opening the editor.
    pub quiet: bool,
    // Plug-ins that came with a copy of a track, or back with an undo, are not running yet.
    pub wake: bool,
    pub checked: Option<Instant>,
    // Recent restarts per file.
    pub restarts: std::collections::HashMap<PathBuf, (u8, Instant)>,
    // Files that would not start by themselves. They wait for a click.
    refused: std::collections::HashSet<PathBuf>,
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
    p.rect_filled(r, 10, ui.visuals().extreme_bg_color);
    p.rect_filled(r, 10, ui.visuals().text_color().gamma_multiply(0.09 * hot));
    // The color of the effect stays on one side, behind its picture.
    let side = Rect::from_min_size(r.min, vec2(46., r.height()));
    let round = CornerRadius { nw: 10, sw: 10, ne: 0, se: 0 };
    p.rect_filled(side, round, c.gamma_multiply(0.14 + 0.08 * hot));
    p.text(
        r.left_center() + vec2(23., 0.),
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(22.),
        c,
    );
    let mut title = text::LayoutJob::simple_singleline(
        name.to_owned(),
        FontId::proportional(13.5),
        ui.visuals().text_color(),
    );
    title.wrap = text::TextWrapping::truncate_at_width(w - 66.);
    let title = p.layout_job(title);
    p.galley(r.left_top() + vec2(57., 11.), title, ui.visuals().text_color());
    let hint = p.layout(
        hint.to_owned(),
        FontId::proportional(10.5),
        sub(ui),
        w - 65.,
    );
    p.with_clip_rect(r.shrink(3.))
        .galley(r.left_top() + vec2(57., 30.), hint, sub(ui));
    b.on_hover_cursor(CursorIcon::PointingHand)
}
fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(5.);
    ui.label(RichText::new(crate::ui::calm(text)).size(13.).strong());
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
// Picture, short description and color for a plugin, going by its name.
fn guess(name: &str) -> (&'static str, &'static str, usize) {
    use egui_phosphor::regular as i;
    let name = name.to_lowercase();
    let list: [(&[&str], &str, &str, usize); 10] = [
        (&["verb", "room", "plate", "hall", "shimmer", "pro-r", "supermassive"], i::WAVES, "Reverb", 3),
        (&["delay", "echo", "timeless"], i::REPEAT, "Delay", 0),
        (&["tune", "melodyne", "vocal", "voice", "vox", "nectar"], i::MICROPHONE_STAGE, "Voice", 5),
        (&["pro-ds", "deess", "de-ess", "sibil"], i::MICROPHONE, "De-esser", 5),
        (&["limit", "pro-l", "maxim", "l1", "l2", "l3"], i::ALIGN_TOP, "Limiter", 7),
        (&["comp", "pro-c", "pro-mb", "1176", "la-2a", "cla-", "kotelnikov"], i::ARROWS_IN_LINE_VERTICAL, "Dynamics", 6),
        (&["eq", "pro-q", "soothe"], i::WAVE_SINE, "Equalizer", 4),
        (&["gate", "pro-g"], i::DOOR, "Gate", 6),
        (&["satur", "distort", "tape", "drive", "decap", "clip"], i::FIRE, "Saturation", 1),
        (&["chorus", "phaser", "flang", "mod", "volcano", "filter"], i::SPIRAL, "Movement", 3),
    ];
    list.into_iter()
        .find(|l| l.0.iter().any(|w| name.contains(w)))
        .map_or((i::PLUG, "VST3 effect", 4), |l| (l.1, l.2, l.3))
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
        use crate::native::{encode, preset, vault, Kind};
        let built = match name {
            "Flux" => Some((Kind::Flux, encode(&preset(0)))),
            "Vault" => Some((Kind::Vault, encode(&vault::ready(0)))),
            _ => None,
        };
        let panel = built.is_some();
        let new = onto.is_none().then(|| {
            let mut t = Track::new(sound, self.p.tracks.len());
            t.name = name.into();
            t
        });
        let i = self.place_channel(new, onto);
        let t = &mut self.p.tracks[i];
        t.sound = sound;
        t.patch = patch;
        t.instrument = built.map(|(kind, data)| {
            let mut slot = kind.insert();
            slot.data = data;
            slot
        });
        if t.clips.is_empty() {
            t.clips.push(Clip::new(0., t.size, 0));
        }
        if panel {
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
            Some(i) => ("Change instrument", format!("on {}", crate::lang::own(&self.p.tracks[i].name))),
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
                        let hint = "Synthesizer with over 80 ready sounds";
                        let all: Vec<Generator> =
                            [(Sound::Keys, 0, "Flux", hint, icon::WAVEFORM), (Sound::Keys, 0, "Vault", "117 instruments and drum kits, or your own samples", icon::VAULT)]
                                .into_iter()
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
                                        "Vault" => PAL[2],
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
        for i in (0..self.p.tracks.len()).chain([usize::MAX]) {
            let Some(t) = self.p.channel(i) else { continue };
            let slots = t.inserts.iter().enumerate();
            for (j, slot) in slots.chain(t.instrument.iter().map(|s| (crate::panels::SYNTH, s))) {
                if slot.live.is_none() { continue; }
                if dead.is_none() && slot.disconnected() {
                    dead = Some((i, j, slot.path.clone(), slot.name.clone()));
                }
            }
        }
        let Some((i, j, path, name)) = dead else {
            if self.fx.wake && !self.co.live() {
                self.wake_plugin();
            }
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
    // Starts the next plug-in that is on this computer and does not run.
    fn wake_plugin(&mut self) {
        let next = (0..self.p.tracks.len()).chain([usize::MAX]).find_map(|i| {
            let t = self.p.channel(i)?;
            let slots = t.inserts.iter().enumerate().chain(t.instrument.iter().map(|s| (crate::panels::SYNTH, s)));
            let asleep = |s: &Insert| !s.loaded() && !s.path.as_os_str().is_empty() && !self.fx.refused.contains(&s.path) && s.path.exists();
            slots.filter(|(_, s)| asleep(s)).map(|(j, s)| (i, j, s.path.clone())).next()
        });
        self.fx.wake = next.is_some();
        if let Some((i, j, path)) = next {
            self.load_for(i, path, Some(j));
            self.fx.quiet = true;
        }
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
            let real = crate::catalog::here(&path, false).unwrap_or(path);
            let _ = tx.send(Insert::load_role(&real, hz, &data, instrument));
        });
    }
    fn collect_insert(&mut self) {
        let Some((i, name, j, rx)) = self.fx.loading.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(mut fx)) => {
                self.fx.refused.remove(&fx.path);
                let Some(t) = self.p.channel_mut(i).filter(|t| t.name == name) else {
                    self.status = "Track changed while loading".into();
                    return;
                };
                self.status = if fx.native().is_some() {
                    format!("{} added to {}", fx.name, crate::lang::own(&t.name))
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
                    // One that is started again goes back to its own place, also when the
                    // effects were moved or taken away in the meantime.
                    let k = if self.fx.quiet {
                        let own = |s: &Insert| s.path.file_name() == fx.path.file_name() && !s.path.as_os_str().is_empty();
                        let gone = |s: &Insert| own(s) && (!s.loaded() || s.disconnected());
                        let list = &t.inserts;
                        match list.get(k).filter(|s| gone(s)).map(|_| k).or_else(|| list.iter().position(gone)) {
                            Some(k) => k,
                            None => return,
                        }
                    } else {
                        k
                    };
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
                self.plugins = false;
                self.fx.search.clear();
            }
            Ok(Err(e)) => {
                let text = format!("VST3 could not load • {e}");
                // Nobody asked for this one, so it only gets a line.
                if self.fx.wake {
                    self.status = text;
                    // The others still get their turn.
                    let slot = j.and_then(|j| self.p.channel_mut(i)?.slot_mut(j).map(|s| s.path.clone()));
                    match slot {
                        Some(path) => drop(self.fx.refused.insert(path)),
                        None => self.fx.wake = false,
                    }
                } else {
                    self.notice = Some(text);
                }
            }
            Err(TryRecvError::Empty) => self.fx.loading = Some((i, name, j, rx)),
            Err(_) => self.status = "Failed to load effect".into(),
        }
    }
    pub fn slots(&mut self, ui: &mut Ui, w: f32) {
        let i = if self.fx.master { usize::MAX } else { self.sel };
        let ac = self.accent();
        let head = self.head;
        let mut mixed = None;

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
            .map(|(n, t)| (n, format!("{}  {}", n + 1, crate::lang::own(&t.name))))
            .chain(std::iter::once((usize::MAX, "Master".into())))
            .collect::<Vec<_>>();
        let waiting = self.fx.loading.is_some();
        let t = self.p.channel_mut(i).unwrap();
        // Older songs can hold gaps between effects.
        let empty = |s: &Insert| s.path.as_os_str().is_empty();
        if !waiting && t.inserts.iter().any(empty) {
            t.inserts.retain(|s| !empty(s));
            self.fx.panels.open.retain(|o| o.0 != i || o.1 == crate::panels::SYNTH);
            self.fx.editing = None;
            self.changed = true;
        }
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
                "Effects on {}",
                crate::lang::own(&t.name).chars().take(20).collect::<String>()
            ),
            FontId::proportional(13.),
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
            sub(ui),
        );

        ui.add_space(3.);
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
                    let ink = ui.visuals().text_color();
                    p.rect_filled(rect, 10, ink.gamma_multiply(0.03 + 0.07 * t));
                    p.text(
                        rect.left_center() + vec2(12., 0.),
                        Align2::LEFT_CENTER,
                        "Add effect",
                        FontId::proportional(13.),
                        if hover { ink } else { sub(ui) },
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
                // Not on this computer: it stays silent, and the song goes on without it.
                let missing = native.is_none() && !slot.loaded() && (self.co.lacks(t.id, j) || !self.co.live() && !slot.path.exists());
                let red = Color32::from_rgb(255, 92, 92);
                ui.push_id(j, |ui| {
                    let r = ui
                        .horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.;
                            let (slot_rect, resp) =
                                ui.allocate_exact_size(vec2(w - 85., 31.), Sense::click_and_drag());
                            resp.dnd_set_drag_payload(crate::moves::SlotDrag(i, j));
                            let p = ui.painter_at(slot_rect);
                            p.rect_filled(slot_rect, 3, ui.visuals().extreme_bg_color);
                            if missing {
                                p.rect(slot_rect, 3, red.gamma_multiply(0.16), (1., red.gamma_multiply(0.7)), StrokeKind::Inside);
                            }

                            p.text(
                                slot_rect.left_center() + vec2(8., 0.),
                                Align2::LEFT_CENTER,
                                if let Some(kind) = native {
                                    format!("{}  {}", crate::panels::icon_of(kind), slot.name)
                                } else if missing {
                                    format!("{}  {}", egui_phosphor::regular::PROHIBIT, slot.name)
                                } else if offline {
                                    format!("{}  {}", egui_phosphor::regular::ARROW_CLOCKWISE, slot.name)
                                } else {
                                    slot.name.clone()
                                },
                                FontId::proportional(13.),
                                if missing {
                                    red
                                } else if !offline {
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
                                .on_hover_text(if missing {
                                    "This plug-in is not installed on this computer, so it makes no sound here. The rest of the song plays."
                                } else if offline {
                                    "Click to reactivate • Right-click for options"
                                } else {
                                    "Click to open  ·  Right-click for options\nDrag to change the order, or onto another track to copy it (Alt moves it)"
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
                            let n = crate::navigation::turn(&res);
                            if n != 0. {
                                slot.wet = (slot.wet + n * 0.025).clamp(0., 1.);
                                self.changed = true;
                            }
                            if res.double_clicked() {
                                slot.wet = 1.;
                                self.changed = true;
                            }
                            res.context_menu(|ui| {
                                if crate::automation::entry(ui) {
                                    mixed = Some((j, slot.wet));
                                }
                            });
                            let wet = slot.mix(head);
                            res.on_hover_text(format!(
                                "Mix {:.0}%  ·  Drag vertically  ·  Right-click to automate it",
                                wet * 100.
                            ));
                            let center = rect.center();
                            let p = ui.painter();
                            p.circle_filled(center, 12., crate::looks::deep(ui));
                            p.circle_stroke(center, 12., (1., sub(ui)));
                            let angle = 2.35 + 4.72 * wet;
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
            // The channel strip is gone. Songs that used it keep their sound until it is
            // taken away here.
            if t.old_strip() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Old channel strip").size(12.).color(sub(ui)))
                        .on_hover_text("Tone settings from an earlier version still color this track");
                    if ui.key_button("Remove").clicked() {
                        t.clear_strip();
                        self.changed = true;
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
            t.inserts.remove(j);
            // The windows of the effects behind it follow their effect.
            let synth = crate::panels::SYNTH;
            self.fx.panels.open = std::mem::take(&mut self.fx.panels.open)
                .into_iter()
                .filter(|o| *o != (i, j))
                .map(|(a, k)| (a, if a == i && k > j && k < synth { k - 1 } else { k }))
                .collect();
            self.nav.auto = None;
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
        if let Some((j, wet)) = mixed {
            self.automate_param(i, j, crate::automation::MIX, "Mix", wet);
        }
    }
    // Takes the window of a plug-in that is ready by now.
    pub fn tend_editor(&mut self, ctx: &Context) {
        if let Some((live, rx)) = self.fx.coming.take() {
            match rx.try_recv() {
                Ok(Ok(w)) => {
                    self.fx.window = Some(w);
                    self.fx.opened.push(live);
                    self.status = String::new();
                    self.dirty = true
                }
                Ok(Err(e)) => {
                    let gone = live.control.lock().map_or(true, |p| p.isolation_pid().is_none());
                    self.notice = Some(if gone {
                        "The plugin closed while opening its window. It restarts with its last saved settings.".into()
                    } else {
                        err(e)
                    });
                }
                Err(TryRecvError::Empty) => {
                    self.fx.coming = Some((live, rx));
                    ctx.request_repaint_after(Duration::from_millis(32));
                }
                Err(_) => {}
            }
        }
        if let Some(editor) = &mut self.fx.window {
            editor.poll();
            ctx.request_repaint_after(Duration::from_millis(32));
        }
    }
    pub fn fx_dialogs(&mut self, ctx: &Context) {
        self.collect_insert();
        self.collect_preset();
        self.watch_plugins();
        self.native_panels(ctx);
        self.notes_window(ctx);
        if self.p.tracks.is_empty() {
            self.fx.master = true;
            self.fx.rename = false;
        }
        self.badge_window(ctx);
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
                crate::lang::own(&self.p.tracks[self.sel].name)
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
                let side = Id::new("picker side");
                let mut which = ui.data(|d| d.get_temp::<usize>(side)).unwrap_or(0);
                ui.horizontal(|ui| {
                    for (i, name) in ["All", "Rustle", "Your plug-ins"].into_iter().enumerate() {
                        ui.choice(&mut which, i, name);
                    }
                });
                ui.data_mut(|d| d.insert_temp(side, which));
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
                                which != 2
                                    && format!("rustle {} {}", k.info().1, k.info().2)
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
                        let mut by = std::collections::BTreeMap::new();
                        for x in self.fx.catalog.iter().filter(|_| which != 1) {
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
                            heading(ui, &format!("{}   {}", v.to_uppercase(), list.len()));
                            for row in list.chunks(3) {
                                ui.horizontal(|ui| {
                                    for x in row {
                                        let name = x.file_stem().unwrap_or_default();
                                        let name = name.to_string_lossy();
                                        let (glyph, hint, c) = guess(&name);
                                        if tile(ui, w, glyph, &name, hint, PAL[c])
                                            .on_hover_text(x.display().to_string())
                                            .clicked()
                                        {
                                            choice = Some(x.to_path_buf());
                                        }
                                    }
                                });
                            }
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
                .note(format!("{}  ·  Right-click a control to automate it", crate::auto::maker(slot)))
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
                        if let Ok(mut plug) = live.control.try_lock() {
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
                                    if let Ok(mut plug) = live.control.lock() {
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
                let old = self.fx.window.take();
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
                self.fx.editing = None;
                if self.fx.coming.as_ref().is_some_and(|c| std::sync::Arc::ptr_eq(&c.0, &live)) {
                    return;
                }
                // Some plug-ins need seconds to draw themselves. The program goes on meanwhile.
                let (tx, rx) = channel();
                let (owner, one) = (host::active_window(), live.clone());
                std::thread::spawn(move || {
                    drop(old);
                    let _ = tx.send(host::Editor::open_over(one, owner));
                });
                self.fx.coming = Some((live.clone(), rx));
                self.status = "Opening VST3 in a separate process…".into();
            }
            if !open {
                self.fx.editing = None;
            }
        }
    }
}

#[test]
fn a_restarted_plugin_finds_its_own_place() {
    let slot = |name: &str, wet: f32| Insert { path: PathBuf::from(name), enabled: true, wet, ..Default::default() };
    let mut s = Studio::new(None);
    s.a = None;
    s.push(Track::new(Sound::Keys, 0));
    // It was first when it stopped. Another effect was moved there since.
    s.p.tracks[0].inserts = vec![crate::native::Kind::Limiter.insert(), slot("A.vst3", 0.3)];
    let back = |s: &mut Studio| {
        let (tx, rx) = channel();
        tx.send(Ok(slot("A.vst3", 1.))).unwrap();
        s.fx.loading = Some((0, s.p.tracks[0].name.clone(), Some(0), rx));
        s.fx.quiet = true;
        s.collect_insert();
        s.p.tracks[0].inserts.iter().map(|x| (x.native().is_some(), x.wet)).collect::<Vec<_>>()
    };
    let before = s.p.tracks[0].inserts[0].wet;
    assert_eq!(back(&mut s), [(true, before), (false, 0.3)]);
    // Taken away in the meantime: it does not come back.
    s.p.tracks[0].inserts.pop();
    assert_eq!(back(&mut s), [(true, before)]);
}

#[test]
fn a_copied_track_has_plugins_of_its_own() {
    let mut s = Studio::new(None);
    s.a = None;
    s.push(Track::new(Sound::Keys, 0));
    let slot = || Insert { path: PathBuf::from("A.vst3"), enabled: true, wet: 0.4, data: vec![7], ..Default::default() };
    s.p.tracks[0].instrument = Some(slot());
    s.p.tracks[0].inserts = vec![slot()];
    s.track_command(0, crate::editors::TrackCommand::Duplicate);
    let all = |t: &Track| t.instrument.iter().chain(&t.inserts).cloned().collect::<Vec<_>>();
    for (a, b) in all(&s.p.tracks[0]).iter().zip(&all(&s.p.tracks[1])) {
        assert!(!std::sync::Arc::ptr_eq(&a.offline, &b.offline) && b.live.is_none());
        assert_eq!((b.wet, &b.data), (0.4, &a.data));
    }
    // There is no such file, so nothing is started and the search ends.
    assert!(s.fx.wake);
    s.wake_plugin();
    assert!(!s.fx.wake && s.fx.loading.is_none());
}

#[test]
fn one_plugin_that_fails_does_not_keep_the_others_asleep() {
    // Files that are there, but hold no plug-in.
    let file = |n: &str| std::env::temp_dir().join(format!("rustle-{n}-{}.vst3", std::process::id()));
    let (a, b) = (file("a"), file("b"));
    [&a, &b].iter().for_each(|f| std::fs::write(f, "none").unwrap());
    let mut s = Studio::new(None);
    s.a = None;
    s.push(Track::new(Sound::Keys, 0));
    let slot = |path: &PathBuf| Insert { path: path.clone(), enabled: true, ..Default::default() };
    s.p.tracks[0].inserts = vec![slot(&a), slot(&b)];
    s.fx.wake = true;
    let fail = |s: &mut Studio| {
        s.wake_plugin();
        let j = s.fx.loading.as_ref().and_then(|l| l.2);
        if j.is_some() {
            let (tx, rx) = channel();
            tx.send(Err("No".into())).unwrap();
            s.fx.loading.as_mut().unwrap().3 = rx;
            s.collect_insert();
        }
        (j, s.fx.wake)
    };
    assert_eq!([fail(&mut s), fail(&mut s), fail(&mut s)], [(Some(0), true), (Some(1), true), (None, false)]);
    assert!(s.notice.is_none());
    [&a, &b].iter().for_each(|f| std::fs::remove_file(f).unwrap());
}

// RUSTLE_TEST_PLUGINS are plug-ins, divided by |. They stay open for RUSTLE_TEST_WAIT seconds.
#[test]
#[ignore = "VST3 local"]
fn a_deleted_plugin_ends_and_undo_knows_its_settings() {
    let mut s = Studio::new(None);
    s.a = None;
    s.push(Track::new(Sound::Keys, 0));
    let paths = std::env::var("RUSTLE_TEST_PLUGINS").unwrap();
    s.p.tracks[0].inserts = paths.split('|').map(|p| Insert::load(std::path::Path::new(p), 48000, &[]).unwrap()).collect();
    if let Ok(n) = std::env::var("RUSTLE_TEST_WAIT") {
        println!("open");
        std::thread::sleep(std::time::Duration::from_secs(n.parse().unwrap()));
    }
    let live = s.p.tracks[0].inserts[0].live.clone().unwrap();
    let id = live.control.lock().unwrap().get_parameters().unwrap().iter().find(|p| !p.is_read_only && p.step_count == 0).unwrap().id;
    live.control.lock().unwrap().set_parameter(id, 0.31).unwrap();
    let end = std::sync::Arc::downgrade(&live);
    drop(live);
    s.undo.push(s.p.clone());
    s.p.tracks[0].inserts.remove(0);
    s.prev = s.p.clone();
    for k in 0..3 {
        assert_eq!(end.upgrade().is_some(), k < 2, "step {k}");
        s.undo.push(s.p.clone());
        s.rest_old();
    }
    let kept = s.undo[0].tracks[0].inserts[0].clone();
    assert!(!kept.loaded() && s.undo[0].tracks[0].inserts[1].loaded());
    let again = Insert::load(&kept.path, 48000, &kept.data).unwrap();
    let all = again.live.as_ref().unwrap().control.lock().unwrap().get_parameters().unwrap();
    assert!((all.iter().find(|p| p.id == id).unwrap().value - 0.31).abs() < 0.002);
}
#[test]
#[ignore = "VST3 local"]
fn a_copied_plugin_starts_by_itself() {
    let path = PathBuf::from(std::env::var("RUSTLE_TEST_FX").unwrap());
    let mut s = Studio::new(None);
    s.a = None;
    s.push(Track::new(Sound::Keys, 0));
    let mut slot = Insert::load(&path, 48000, &[]).unwrap();
    slot.wet = 0.37;
    s.p.tracks[0].inserts.push(slot);
    s.track_command(0, crate::editors::TrackCommand::Duplicate);
    for _ in 0..1200 {
        s.watch_plugins();
        s.collect_insert();
        if s.p.tracks[1].inserts[0].live.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let [a, b] = [0, 1].map(|i| s.p.tracks[i].inserts[0].clone());
    assert!(!a.disconnected() && !b.disconnected() && b.wet == 0.37);
    assert!(!std::sync::Arc::ptr_eq(a.live.as_ref().unwrap(), b.live.as_ref().unwrap()));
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
    // A terminal IPC deadline now marks the insert offline on the first failure.
    // Later blocks must pass through without repeatedly calling the dead helper.
    let timed_out = &s.p.tracks[0].inserts[0];
    assert_eq!(run(timed_out), 1);
    assert!(timed_out.disconnected());
    assert_eq!(run(timed_out), 1);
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
        let live = slot.live.as_ref().unwrap().control.lock().unwrap();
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
