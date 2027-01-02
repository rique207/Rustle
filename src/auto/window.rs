// The window of Auto Mix and Auto Master: ask, work, report.
use super::tempo::Tempo;
use super::*;
use crate::dialogs::{group, Sheet};
use crate::export::{segments, toggle, wide};
use crate::ui::{sub, StudioButton as _, PAL};
use egui::*;
use egui_phosphor::regular as icon;

// The settings of a track that a run may change.
#[derive(Clone)]
struct Side {
    level: f32,
    pan: f32,
    inserts: Vec<Insert>,
    sends: Vec<(usize, f32, bool)>,
}
impl Side {
    fn of(t: &Track) -> Self {
        Self {
            level: t.level,
            pan: t.pan,
            inserts: t.inserts.clone(),
            sends: t.routing.sends.clone(),
        }
    }
    fn put(&self, t: &mut Track) {
        t.level = self.level;
        t.pan = self.pan;
        t.inserts = self.inserts.clone();
        t.routing.sends = self.sends.clone();
    }
    fn fits(&self, t: &Track) -> bool {
        self.level == t.level
            && self.pan == t.pan
            && self.sends == t.routing.sends
            && self.inserts.len() == t.inserts.len()
            && self.inserts.iter().zip(&t.inserts).all(|(a, b)| {
                // A plug-in writes its own settings at any time. That is not an edit here.
                let same = a.native().is_none() || a.data == b.data;
                same && a.path == b.path && a.wet == b.wet && a.enabled == b.enabled
            })
    }
}
// Everything a run touched, by track. The master comes last with its fader.
#[derive(Clone)]
struct Sides(Vec<(usize, String, Side)>, f32, Side, f32);
impl Sides {
    fn of(p: &Project, tracks: &BTreeSet<usize>) -> Self {
        let one = |&i: &usize| (i, p.tracks[i].name.clone(), Side::of(&p.tracks[i]));
        Self(tracks.iter().map(one).collect(), p.master, Side::of(&p.bus), p.bpm)
    }
    fn put(&self, p: &mut Project) {
        for (i, _, side) in &self.0 {
            side.put(&mut p.tracks[*i]);
        }
        p.master = self.1;
        self.2.put(&mut p.bus);
    }
    fn fits(&self, p: &Project) -> bool {
        self.0.iter().all(|(i, name, side)| {
            p.tracks.get(*i).is_some_and(|t| t.name == *name && side.fits(t))
        }) && self.1 == p.master
            && self.3 == p.bpm
            && self.2.fits(&p.bus)
    }
}
struct Report {
    mode: usize,
    out: Outcome,
    sides: [Sides; 2],
    // The tempo before the run.
    bpm: f32,
    // Something else was edited since, so the last undo step is no longer this one.
    mixed: bool,
}
struct Run {
    job: Arc<Job>,
    lend: bool,
    rx: Receiver<Result<Outcome>>,
    names: Vec<String>,
}
#[derive(Default)]
pub struct Auto {
    open: bool,
    // Runs without playing the song.
    silent: bool,
    // 0 Auto Mix, 1 Auto Master.
    mode: usize,
    wishes: Wishes,
    names: Vec<String>,
    run: Option<Run>,
    report: Option<Report>,
    error: Option<String>,
    // What plays as soon as the plug-ins are free again.
    later: Option<(f32, f32)>,
    // The loop and the playhead before the window started the song, and the loop it set.
    zone: Option<(Option<(f32, f32)>, f32, (f32, f32), f32)>,
}
impl Auto {
    // The song was edited in another way.
    pub fn touched(&mut self) {
        if let Some(r) = &mut self.report {
            r.mixed = true;
        }
    }
}
fn lufs(v: f32) -> String {
    if v < -65. { "silent".into() } else { format!("{v:.1}") }
}
fn names(p: &Project) -> Vec<String> {
    p.tracks.iter().map(|t| t.name.clone()).collect()
}

impl Studio {
    pub fn open_auto(&mut self, mode: usize) {
        if self.auto.run.is_none() && self.auto.mode != mode {
            self.auto.mode = mode;
            self.auto.report = None;
            self.auto.error = None;
        }
        self.auto.open = true;
    }
    fn auto_start(&mut self) {
        if self.recording() || self.auto.run.is_some() {
            return;
        }
        if let Err(e) = self.p.capture() {
            self.auto.error = Some(e);
            return;
        }
        self.auto.error = None;
        // A repeated run starts from the song as it was before the last one.
        let mut p = self.p.clone();
        if let Some(r) = &self.auto.report {
            if r.sides[1].fits(&p) || r.sides[0].fits(&p) {
                r.sides[0].put(&mut p);
            }
        }
        // Starting all plug-ins of a big song a second time takes long and a lot of memory. The
        // master only has to hear the tracks once, so it borrows the ones that run, and the
        // song plays after that.
        let rate = self.a.as_ref().map_or(0, |a| a.hz);
        let lend = self.auto.mode == 1
            && matches!(rate, 44100 | 48000)
            && p.tracks.iter().flat_map(|t| t.instrument.iter().chain(&t.inserts)).any(|s| s.live.is_some());
        let part = part(&p, LISTEN).filter(|_| !self.auto.silent);
        self.auto.later = None;
        if lend {
            if self.playing() {
                self.stop();
            }
            self.tell_plugins(true);
            self.auto.later = part;
        } else if let Some(part) = part {
            self.auto_play(part);
        }
        let (tx, rx) = channel();
        let job = Arc::new(Job::default());
        let (mode, mut wishes, inner) = (self.auto.mode, self.auto.wishes.clone(), job.clone());
        wishes.rate = rate;
        wishes.lend = lend;
        wishes.plugs = if wishes.keep_plain { vec![] } else { super::outside::installed() };
        self.auto.run = Some(Run { job, rx, names: names(&p), lend });
        std::thread::spawn(move || {
            let work = if mode == 0 { mix } else { master };
            let hz = if wishes.lend { wishes.rate } else { 48000 };
            let _ = tx.send(work(&p, &wishes, hz, LISTEN, &inner));
        });
    }
    // For those who ask without the window. The result comes from `auto_result`.
    pub fn auto_begin(&mut self, mode: usize, style: Option<usize>, keep_tempo: bool, plain: bool) -> Result<()> {
        if self.recording() || self.auto.run.is_some() || self.auto.open {
            return Err("Auto Mix or Auto Master is in use by the user.".into());
        }
        if self.auto.mode != mode {
            self.auto.report = None;
        }
        self.auto.mode = mode;
        let w = &mut self.auto.wishes;
        w.style = style.unwrap_or(w.style);
        (w.keep_tempo, w.keep_plain) = (keep_tempo, plain);
        self.auto.silent = true;
        self.auto_start();
        self.auto.silent = false;
        self.auto.error.take().map_or(Ok(()), Err)
    }
    pub fn auto_result(&mut self) -> Option<Result<serde_json::Value>> {
        use serde_json::json;
        if self.auto.run.is_some() {
            return None;
        }
        if let Some(e) = self.auto.error.take() {
            return Some(Err(e));
        }
        let Some(r) = &self.auto.report else {
            return Some(Err("It was stopped.".into()));
        };
        let o = &r.out;
        let rows: Vec<_> = o.rows.iter().filter(|r| !r.idle).map(|r| json!({
            "track": r.name, "taken_for": r.role.name(), "lufs_before": lufs(r.before), "lufs_after": lufs(r.after), "done": r.text,
        })).collect();
        Some(Ok(json!({
            "lufs_and_peak_before": o.before.map(lufs), "lufs_and_peak_after": o.after.map(lufs),
            "tracks": rows, "done": o.lines, "warning": o.warn, "styles": STYLES.iter().map(|s| s.name).collect::<Vec<_>>(),
            "note": "undo takes all of it back",
        })))
    }
    // Loops the part that is measured. A song that already plays is left alone.
    fn auto_play(&mut self, part: (f32, f32)) {
        if self.a.is_none() || self.playing() {
            return;
        }
        if self.pattern_mode {
            self.pattern_mode = false;
            self.sync = true;
        }
        if self.auto.zone.is_none_or(|z| Some(z.2) != self.zone) {
            self.auto.zone = Some((self.zone, self.head, part, self.p.bpm));
        }
        self.auto.zone.as_mut().unwrap().2 = part;
        self.zone = Some(part);
        self.update_zone();
        self.seek(part.0);
        self.play();
    }
    // Auto Master plays the plug-ins of the song right now, so nobody else can.
    pub fn lent(&self) -> bool {
        self.auto.run.as_ref().is_some_and(|r| r.lend && !r.job.heard.load(Relaxed))
    }
    fn auto_poll(&mut self, ctx: &Context) {
        let Some(run) = &self.auto.run else {
            return;
        };
        ctx.request_repaint_after(Duration::from_millis(50));
        if run.lend && run.job.heard.load(Relaxed) && !run.job.stop.load(Relaxed) {
            if let Some(part) = self.auto.later.take() {
                self.auto_play(part);
            }
        }
        let Some(run) = &self.auto.run else {
            return;
        };
        // Never in the middle of a drag or a take.
        if self.changed
            || self.history
            || self.recording()
            || ctx.input(|i| i.pointer.any_down())
        {
            return;
        }
        let result = match run.rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(_) => Err("The analysis stopped because of a problem in an effect.".into()),
        };
        let same = run.names == names(&self.p);
        if run.lend && !self.playing() {
            self.tell_plugins(false);
        }
        self.auto.run = None;
        match result {
            Ok(_) if !same => {
                self.auto.error = Some("The tracks changed in the meantime. Run it again.".into())
            }
            Ok(out) => self.auto_apply(out),
            Err(e) if e == STOPPED => {}
            Err(e) => self.auto.error = Some(e),
        }
    }
    fn auto_apply(&mut self, out: Outcome) {
        let before = match self.auto.report.take() {
            Some(old) => self.auto_rewind(&old),
            None => self.p.clone(),
        };
        out.apply(&mut self.p, &self.auto.wishes.skip);
        self.auto_commit(before, out);
    }
    // A second run replaces the first one, also in the undo history. Returns the song that
    // undo goes back to.
    fn auto_rewind(&mut self, old: &Report) -> Project {
        let mut before = self.p.clone();
        if old.sides.iter().any(|s| s.fits(&self.p)) {
            old.sides[0].put(&mut self.p);
            if !old.mixed {
                // Also without the tracks that the run added.
                before = self.undo.pop().unwrap_or_else(|| self.p.clone());
            }
        }
        before
    }
    fn auto_commit(&mut self, before: Project, out: Outcome) {
        let tracks: BTreeSet<usize> =
            out.edits.iter().flat_map(|e| [Some(e.track), e.key]).flatten().collect();
        // Taking back an older sidechain can also change the track that drove it.
        let tracks = (0..before.tracks.len().min(self.p.tracks.len()))
            .filter(|i| {
                let [a, b] = [&before, &self.p].map(|p| &p.tracks[*i].routing.sends);
                tracks.contains(i) || a != b
            })
            .collect();
        // Before and after differ in the mix. The tempo goes back with the whole run.
        let mut sides = [Sides::of(&before, &tracks), Sides::of(&self.p, &tracks)];
        sides[0].3 = self.p.bpm;
        let bpm = before.bpm;
        if self.p.bpm != self.prev.bpm {
            // The loop and the playhead stay on the same sound.
            let old = self.head * self.p.bpm / self.prev.bpm;
            if self.auto.zone.is_some_and(|z| Some(z.2) == self.zone) {
                self.auto.zone.as_mut().unwrap().2 = out.part;
                self.zone = Some(out.part);
            }
            self.update_zone();
            self.head = old;
            self.seek(old);
        }
        self.auto.report = Some(Report { mode: self.auto.mode, out, sides, bpm, mixed: false });
        self.undo.push(before);
        // The shared tracks that were added are part of the result.
        self.auto.names = names(&self.p);
        if self.sel >= self.p.tracks.len() {
            self.select(0);
        }
        if self.undo.len() > 30 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.auto_settle();
    }
    // The song now differs without an undo step of its own.
    fn auto_settle(&mut self) {
        super::outside::tell(&self.prev, &self.p);
        self.prev = self.p.clone();
        self.dirty = !self.demo;
        self.sync = true;
    }
    fn auto_side(&mut self, after: bool) {
        if let Some(r) = &self.auto.report {
            r.sides[after as usize].put(&mut self.p);
            self.auto_settle();
        }
    }
    fn auto_undo(&mut self) {
        let Some(r) = self.auto.report.take() else {
            return;
        };
        if r.mixed {
            if !r.sides[0].fits(&self.p) {
                let old = self.p.clone();
                r.sides[0].put(&mut self.p);
                super::outside::tell(&old, &self.p);
                self.changed = true;
            }
        } else {
            // Redo brings the result back.
            r.sides[1].put(&mut self.p);
            self.undo(false);
        }
    }
    // What is heard when the window closes is what stays.
    fn auto_close(&mut self) {
        if self.auto.report.as_ref().is_some_and(|r| r.sides[0].fits(&self.p)) {
            self.auto_undo();
        }
        self.auto.report = None;
        self.auto.error = None;
        if let Some(run) = &self.auto.run {
            run.job.stop.store(true, Relaxed);
        }
        if let Some((old, head, own, bpm)) = self.auto.zone.take() {
            let u = self.p.bpm / bpm;
            let (old, head) = (old.map(|z| (z.0 * u, z.1 * u)), head * u);
            if self.zone == Some(own) && !self.recording() {
                self.zone = old;
                if self.playing() {
                    self.stop();
                }
                self.seek(head);
            }
        }
        self.auto.open = false;
    }
    pub fn auto_window(&mut self, ctx: &Context) {
        self.auto_poll(ctx);
        let mut open = self.auto.open;
        if !open && !Sheet::closing(ctx, "auto") {
            return;
        }
        // Roles and choices belong to tracks. Others in their place start fresh.
        if self.auto.names != names(&self.p) {
            self.auto.names = names(&self.p);
            self.auto.wishes.roles.clear();
            self.auto.wishes.skip.clear();
            self.auto.wishes.bpm = None;
            if self.auto.run.is_none() {
                self.auto.report = None;
            }
        }
        let ac = self.accent();
        let w = 620f32.min(ctx.screen_rect().width() - 60.);
        let (glyph, title) = [(icon::FADERS, "Auto Mix"), (icon::GAUGE, "Auto Master")][self.auto.mode];
        Sheet::new("auto", glyph, title).width(w).show(ctx, ac, &mut open, |ui| {
            if self.auto.run.is_some() {
                self.auto_progress(ui, w, ac);
            } else if self.auto.report.is_some() {
                self.auto_report(ui, w, ac);
            } else {
                self.auto_ask(ui, w, ac);
            }
        });
        if self.auto.open && !open {
            self.auto_close();
        }
    }
    fn auto_ask(&mut self, ui: &mut Ui, w: f32, ac: Color32) {
        let part = part(&self.p, LISTEN);
        let mixing = self.auto.mode == 0;
        ui.add_space(2.);
        ui.label(if mixing {
            "Finds the beat, the lead, the doubles and the ad-libs, then mixes them. Effects that \
             are already there get new settings instead of a second one."
        } else {
            "Measures the whole mix, then adds effects on the master to reach the \
             loudness you choose."
        });
        ui.add_space(6.);
        let wishes = &mut self.auto.wishes;
        if mixing {
            group(ui, "", |ui| {
                ui.weak("Levels are always set.");
                for (keep, name) in [
                    (&mut wishes.keep_pan, "Pan tracks that sit in the center"),
                    (&mut wishes.keep_tone, "Equalizer and compression"),
                    (&mut wishes.keep_space, "Reverb and echo on tracks of their own"),
                    (&mut wishes.keep_tune, "Autotune in the key of the song"),
                ] {
                    let mut on = !*keep;
                    toggle(ui, &mut on, name, ac);
                    *keep = !on;
                }
                if !wishes.keep_tune {
                    key_row(ui, &mut wishes.key);
                }
                tempo_toggle(ui, &mut wishes.keep_tempo, ac);
                plugs_toggle(ui, &mut wishes.keep_plain, ac);
            });
        } else {
            wishes.style = wishes.style.min(STYLES.len() - 1);
            let list: Vec<&str> = STYLES.iter().map(|s| s.name).collect();
            if let Some(k) = segments(ui, &list, wishes.style, w, ac) {
                wishes.style = k;
            }
            ui.weak(STYLES[wishes.style].hint);
            ui.add_space(6.);
            group(ui, "", |ui| {
                tempo_toggle(ui, &mut wishes.keep_tempo, ac);
                plugs_toggle(ui, &mut wishes.keep_plain, ac);
            });
        }
        if let Some(e) = &self.auto.error {
            ui.colored_label(PAL[7], e);
            ui.add_space(4.);
        }
        match part {
            Some((a, b)) => {
                ui.weak(format!(
                    "Listens to bars {} to {}, the fullest {:.0} seconds of the song.",
                    a as usize / 16 + 1,
                    b as usize / 16,
                    (b - a) * 15. / self.p.bpm
                ));
                ui.add_space(6.);
                if wide(ui, "Analyse".into(), w, ac).clicked() {
                    self.auto_start();
                }
            }
            None => {
                ui.weak(EMPTY);
            }
        }
        ui.add_space(2.);
    }
    fn auto_progress(&mut self, ui: &mut Ui, w: f32, ac: Color32) {
        let Some(run) = &self.auto.run else {
            return;
        };
        let u = f32::from_bits(run.job.done.load(Relaxed));
        let step = run.job.step.lock().map(|s| s.clone()).unwrap_or_default();
        let stopping = run.job.stop.load(Relaxed);
        ui.add_space(14.);
        ui.horizontal(|ui| {
            ui.set_width(w);
            ui.label(if stopping { "Stopping" } else { &step });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.weak(format!("{:.0}%", u * 100.));
            });
        });
        ui.add_space(4.);
        let (r, b) = ui.allocate_exact_size(vec2(w, 6.), Sense::hover());
        let shown = ui.ctx().animate_value_with_time(b.id, u, 0.2);
        ui.painter().rect_filled(r, 3, ui.visuals().extreme_bg_color);
        let bar = Rect::from_min_size(r.min, vec2(w * shown.clamp(0.01, 1.), 6.));
        ui.painter().rect_filled(bar, 3, ac);
        ui.add_space(10.);
        if ui.enabled_button(!stopping, Button::new("Cancel")).clicked() {
            run.job.stop.store(true, Relaxed);
        }
        ui.add_space(4.);
    }
    fn auto_report(&mut self, ui: &mut Ui, w: f32, ac: Color32) {
        let Some(r) = &self.auto.report else {
            return;
        };
        let now = [1, 0].into_iter().find(|&k| r.sides[k].fits(&self.p));
        let [before, after] = [r.out.before, r.out.after];
        ui.add_space(2.);
        ui.horizontal(|ui| {
            ui.set_width(w);
            for (name, k, unit) in [("Loudness", 0, "LUFS"), ("Highest peak", 1, "dB")] {
                ui.weak(name);
                ui.label(format!("{}  {}  {} {unit}", lufs(before[k]), egui_phosphor::regular::ARROW_RIGHT, lufs(after[k])));
                ui.add_space(14.);
            }
        });
        let again = tempo_row(ui, r.out.tempo, r.bpm, now.is_some());
        if let Some(warn) = &r.out.warn {
            // The yellow of the palette is hard to read on a light theme.
            let dark = ui.visuals().dark_mode;
            ui.colored_label(if dark { PAL[2] } else { crate::ui::rgb(140, 88, 0) }, warn);
        }
        ui.add_space(4.);
        let mut act = None;
        if again.is_some() {
            self.auto.wishes.bpm = again;
            act = Some(Act::Again);
        }
        let tall = (ui.ctx().screen_rect().height() - 320.).clamp(160., 380.);
        if r.mode == 1 {
            group(ui, "", |ui| {
                for line in &r.out.lines {
                    ui.label(line);
                }
            });
        } else {
            let wishes = &mut self.auto.wishes;
            ScrollArea::vertical().id_salt("rows").max_height(tall).show(ui, |ui| {
                for row in &r.out.rows {
                    auto_row(ui, row, self.p.tracks.get(row.track), wishes, now.is_some(), &mut act);
                }
            });
        }
        ui.add_space(6.);
        if let Some(k) = now {
            ui.horizontal(|ui| {
                let on = self.playing();
                let label = if on { icon::STOP } else { icon::PLAY };
                let b = ui.add_sized([44., 32.], Button::new(RichText::new(label).size(15.)));
                if b.on_hover_text("Play the part that was measured").clicked() {
                    act = Some(Act::Play);
                }
                if let Some(k) = segments(ui, &["Before", "After"], k, w - 52., ac) {
                    act = Some(Act::Side(k == 1));
                }
            });
        } else {
            ui.weak("You changed the result by hand. Your changes stay.");
        }
        ui.add_space(4.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            let size = [92., 42.];
            if wide(ui, "Keep".into(), 130., ac).clicked() {
                act = Some(Act::Keep);
            }
            let undo = ui.add_enabled_ui(now.is_some(), |ui| ui.add_sized(size, Button::new("Undo")));
            if undo.inner.clicked() {
                act = Some(Act::Undo);
            }
            if ui
                .add_sized([size[0] + 10., size[1]], Button::new("Run again"))
                .on_hover_text("Uses the roles and the tracks chosen above")
                .clicked()
            {
                act = Some(Act::Again);
            }
            if r.mode == 0
                && ui
                    .add_sized([118., size[1]], Button::new("Auto Master"))
                    .on_hover_text("Keeps this mix and goes on with the master")
                    .clicked()
            {
                act = Some(Act::Master);
            }
            if r.mode == 1 {
                let mut style = self.auto.wishes.style;
                ComboBox::from_id_salt("style").selected_text(STYLES[style].name).show_ui(ui, |ui| {
                    for (k, s) in STYLES.iter().enumerate() {
                        ui.choice(&mut style, k, s.name).on_hover_text(s.hint);
                    }
                });
                self.auto.wishes.style = style;
            }
        });
        if let Some(e) = &self.auto.error {
            ui.colored_label(PAL[7], e);
        }
        ui.add_space(2.);
        match act {
            Some(Act::Play) if self.playing() => self.stop(),
            Some(Act::Play) => {
                let part = self.auto.report.as_ref().unwrap().out.part;
                self.auto_play(part);
            }
            Some(Act::Side(after)) => self.auto_side(after),
            Some(Act::Keep) => {
                self.auto_side_if(now, true);
                self.auto_close();
            }
            Some(Act::Master) => {
                self.auto_side_if(now, true);
                self.auto_close();
                self.open_auto(1);
            }
            Some(Act::Undo) => {
                self.auto_undo();
                self.auto_close();
            }
            Some(Act::Again) => self.auto_start(),
            Some(Act::Skip) => {
                // Goes back to the start and applies what is still chosen.
                let old = self.auto.report.take().unwrap();
                let before = self.auto_rewind(&old);
                old.out.apply(&mut self.p, &self.auto.wishes.skip);
                self.auto_commit(before, old.out);
            }
            None => {}
        }
    }
    // Keeping always means the new version, unless it was edited by hand.
    fn auto_side_if(&mut self, now: Option<usize>, after: bool) {
        if now.is_some_and(|k| k != after as usize) {
            self.auto_side(after);
        }
    }
}
enum Act {
    Play,
    Side(bool),
    Keep,
    Master,
    Undo,
    Again,
    Skip,
}
// FabFilter, Valhalla, Auto-Tune and others, when they are on this computer.
fn plugs_toggle(ui: &mut Ui, keep: &mut bool, ac: Color32) {
    let mut on = !*keep;
    toggle(ui, &mut on, "Use my own plug-ins before the built-in effects", ac);
    *keep = !on;
}
fn tempo_toggle(ui: &mut Ui, keep: &mut bool, ac: Color32) {
    let mut on = !*keep;
    toggle(ui, &mut on, "Tempo of the song from the beat", ac);
    *keep = !on;
}
// Gives the tempo that was chosen instead.
fn tempo_row(ui: &mut Ui, tempo: Tempo, was: f32, can: bool) -> Option<f32> {
    let mut out = None;
    let show = |v: f32| format!("{}", (v * 100.).round() / 100.);
    ui.horizontal(|ui| {
        if tempo != Tempo::Off {
            ui.weak("Tempo");
        }
        match tempo {
            Tempo::Off => {}
            Tempo::Own => {
                ui.label(format!("{} bpm, kept for the notes you wrote", show(was)));
            }
            Tempo::Unclear => {
                ui.label(format!("{} bpm, no steady beat was found", show(was)));
            }
            Tempo::Found(v) => {
                ui.label(if (v - was).abs() < 0.005 {
                    format!("{} bpm, already right", show(v))
                } else {
                    format!("{}  {}  {} bpm", show(was), icon::ARROW_RIGHT, show(v))
                });
                for (name, v) in [("Half", v / 2.), ("Double", v * 2.)] {
                    if (40. ..=300.).contains(&v)
                        && ui
                            .add_enabled(can, Button::new(name).small())
                            .on_hover_text(format!("Use {} bpm instead", show(v)))
                            .clicked()
                    {
                        out = Some(v);
                    }
                }
            }
        }
    });
    out
}
fn key_row(ui: &mut Ui, key: &mut Option<super::voices::Tonality>) {
    use super::voices::Tonality;
    ui.horizontal(|ui| {
        ui.weak("Key");
        let shown = key.map_or("Find it by listening".into(), |k| k.name());
        ComboBox::from_id_salt("auto-key").width(190.).selected_text(shown).show_ui(ui, |ui| {
            ui.choice(key, None, "Find it by listening");
            for scale in 0..2 {
                for root in 0..12 {
                    let k = Tonality { key: root, scale };
                    ui.choice(key, Some(k), k.name());
                }
            }
        });
    });
}
fn auto_row(
    ui: &mut Ui,
    row: &Row,
    track: Option<&Track>,
    wishes: &mut Wishes,
    free: bool,
    act: &mut Option<Act>,
) {
    let w = ui.available_width() - 26.;
    let i = row.track;
    ui.spacing_mut().item_spacing.y = 1.;
    ui.spacing_mut().interact_size.y = 25.;
    ui.horizontal(|ui| {
        ui.set_width(w);
        let mut on = !row.idle && !wishes.skip.contains(&i);
        let b = ui.add_enabled(!row.idle && free, Checkbox::without_text(&mut on));
        if b.on_hover_text("Change this track").changed() {
            if on {
                wishes.skip.remove(&i);
            } else {
                wishes.skip.insert(i);
            }
            *act = Some(Act::Skip);
        }
        let (r, _) = ui.allocate_exact_size(vec2(8., 20.), Sense::hover());
        if let Some(t) = track {
            ui.painter().rect_filled(r.shrink2(vec2(2., 2.)), 1, PAL[t.color]);
        }
        let (r, b) = ui.allocate_exact_size(vec2(170., 22.), Sense::hover());
        let mut job = text::LayoutJob::simple_singleline(
            row.name.clone(),
            FontId::proportional(13.5),
            ui.visuals().text_color(),
        );
        job.wrap = text::TextWrapping::truncate_at_width(r.width() - 4.);
        let name = ui.painter().layout_job(job);
        ui.painter().galley(r.left_center() - vec2(0., name.size().y / 2.), name, sub(ui));
        b.on_hover_text(&row.name);
        if row.idle {
            return;
        }
        let was = wishes.roles.get(&i).copied().unwrap_or(row.role);
        let mut role = was;
        ComboBox::from_id_salt(("role", i)).width(132.).selected_text(role.name()).show_ui(
            ui,
            |ui| {
                for r in ROLES {
                    ui.choice(&mut role, r, r.name());
                }
            },
        );
        if role != was {
            wishes.roles.insert(i, role);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let text = if wishes.skip.contains(&i) {
                format!("{} LUFS", lufs(row.before))
            } else {
                format!("{}  {}  {} LUFS", lufs(row.before), egui_phosphor::regular::ARROW_RIGHT, lufs(row.after))
            };
            ui.label(RichText::new(text).size(12.5));
        });
    });
    ui.spacing_mut().interact_size.y = 14.;
    ui.horizontal_top(|ui| {
        ui.set_width(w);
        ui.add_space(36.);
        let changed = wishes.roles.get(&i).is_some_and(|r| *r != row.role);
        let text = if wishes.skip.contains(&i) && !row.idle {
            "Left out"
        } else if changed {
            "New role. Press Run again to use it."
        } else {
            &row.text
        };
        ui.add(Label::new(RichText::new(text).size(12.).color(sub(ui))).wrap());
    });
    ui.add_space(9.);
}

#[test]
fn auto_window_is_one_undo_step() {
    const HZ: u32 = 24000;
    let mut s = Studio::new(None);
    s.p = Project::demo();
    s.prev = s.p.clone();
    let ctx = Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(888., 600.));
    let frame = |s: &mut Studio| {
        for _ in 0..3 {
            let input = RawInput { screen_rect: Some(screen), ..Default::default() };
            let out = ctx.run(input, |ctx| s.auto_window(ctx));
            assert!(!out.shapes.is_empty());
            let r = ctx.memory(|m| m.area_rect(Id::new("auto"))).unwrap();
            assert!(screen.contains_rect(r), "{r:?}");
        }
    };
    let levels = |p: &Project| p.tracks.iter().map(|t| t.level).collect::<Vec<_>>();
    let old = levels(&s.p);
    for mode in 0..2 {
        s.open_auto(mode);
        frame(&mut s);
        let work = if mode == 0 { mix } else { master };
        let wishes = s.auto.wishes.clone();
        let out = work(&s.p, &wishes, HZ, 4., &Job::default()).unwrap();
        s.auto_apply(out);
        frame(&mut s);
        assert_eq!(s.undo.len(), 1);
        assert!(!s.changed);
        let new = (levels(&s.p), s.p.bus.inserts.len());
        assert_ne!(new, (old.clone(), 0));
        s.auto_side(false);
        frame(&mut s);
        assert!(s.auto.report.is_some(), "the report stays open");
        // Shared tracks stay, without a sound, until the run is undone.
        assert_eq!((&levels(&s.p)[..old.len()], s.p.bus.inserts.len()), (&old[..], 0));
        assert!(s.p.tracks[..old.len()].iter().all(|t| t.routing.sends.is_empty()));
        s.auto_side(true);
        assert_eq!((levels(&s.p), s.p.bus.inserts.len()), new);
        // A second run takes the place of the first in the history.
        let out = work(&s.p, &wishes, HZ, 4., &Job::default()).unwrap();
        s.auto_apply(out);
        assert_eq!(s.undo.len(), 1);
        s.undo(false);
        assert_eq!((levels(&s.p), s.p.bus.inserts.len()), (old.clone(), 0));
        assert!(s.p.tracks.iter().all(|t| t.pan == 0. && t.routing.sends.is_empty()));
        frame(&mut s);
        s.auto_close();
        assert!(s.undo.is_empty() && !s.changed);
        assert_eq!(levels(&s.p), old, "mode {mode} closed");
    }
    // The whole way, with the work in the background and the song playing.
    s.open_auto(1);
    s.auto_start();
    assert!(s.playing() && s.zone.is_some());
    frame(&mut s);
    s.auto.run.as_ref().unwrap().job.stop.store(true, Relaxed);
    let start = Instant::now();
    while s.auto.run.is_some() && start.elapsed().as_secs() < 20 {
        std::thread::sleep(Duration::from_millis(10));
        frame(&mut s);
    }
    assert!(s.auto.run.is_none() && s.auto.report.is_none() && s.auto.error.is_none());
    s.auto_close();
    assert!(s.zone.is_none() && !s.playing());
    s.stop();
}
