// The window of Vault: a library on the left, the instrument in the middle and a whole
// keyboard below.
use super::*;
use crate::native::{
    shelf::SHELF,
    vault::{self, Patch, Zone},
};
#[derive(Default)]
pub struct Shelf {
    pub page: usize,
    zone: usize,
    search: String,
}
#[derive(Default)]
pub struct Played {
    pub notes: Vec<(u8, u8)>,
    // Samples to put into the instrument, or a message when that failed.
    pub patch: Option<crate::project::Result<Patch>>,
}
const LOW: i32 = 21;
const HIGH: i32 = 108;
fn is_black(n: i32) -> bool {
    matches!(n.rem_euclid(12), 1 | 3 | 6 | 8 | 10)
}
// Place of a key on the keyboard, counted in white keys.
fn white(n: i32) -> f32 {
    let w = |n: i32| [0, 0, 1, 1, 2, 3, 3, 4, 4, 5, 5, 6][n.rem_euclid(12) as usize] + n.div_euclid(12) * 7;
    (w(n) - w(LOW)) as f32
}
fn hue(group: &str) -> Color32 {
    match group {
        "Piano" => rgb(236, 190, 120),
        "Guitar and harp" => rgb(226, 146, 84),
        "Organ and reeds" => rgb(232, 176, 96),
        "Bass" => rgb(214, 104, 92),
        "Orchestra" => rgb(204, 120, 110),
        "Voices" => rgb(166, 150, 232),
        "Mallets" => rgb(112, 200, 176),
        "Drums" => rgb(122, 170, 236),
        _ => rgb(160, 206, 110),
    }
}
impl View<'_> {
    pub fn vault(&mut self, ui: &mut Ui, state: &mut Shelf, data: &[u8], key: &mut Option<u8>) -> Played {
        let mut out = Played::default();
        let chosen = self.v[vault::INSTRUMENT] as usize;
        let made = SHELF.get(chosen);
        let own = made.is_none();
        let slot = vault::fetch(data);
        let bank = slot.bank().cloned();
        let patch = if own { vault::patch(data) } else { None };
        self.c = hue(made.map_or("", |m| m.group));
        let name = made.map_or_else(
            || patch.as_ref().map_or("Your samples".into(), |p| p.name.clone()),
            |m| m.name.to_string(),
        );
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(196.);
                self.library(ui, state, &mut out, vault::split(data).1.is_some());
            });
            ui.add_space(8.);
            ui.vertical(|ui| {
                let (r, p) = self.stage(ui, 640., 118.);
                self.portrait(ui, &p, r, made.map_or("", |m| m.group));
                p.text(r.left_top() + vec2(16., 14.), Align2::LEFT_TOP, &name, FontId::proportional(25.), rgb(244, 244, 246));
                let note = match (&bank, made) {
                    (None, _) => format!("Preparing the samples… {:.0}%", slot.progress() * 100.),
                    (Some(b), _) if !b.missing.is_empty() && vault::AWAITED.load(std::sync::atomic::Ordering::Relaxed) > 0 => {
                        format!("Receiving the samples of a friend… {} left", vault::AWAITED.load(std::sync::atomic::Ordering::Relaxed))
                    }
                    (Some(b), _) if !b.missing.is_empty() => {
                        let first = Path::new(&b.missing[0]).file_name().unwrap_or_default().to_string_lossy();
                        format!("{} not found: {first}", b.missing.len())
                    }
                    (Some(b), Some(m)) => format!("{}  ·  {} samples", m.hint, b.zones.len()),
                    (Some(b), None) if b.zones.is_empty() => "Open a folder of samples or an SFZ file".into(),
                    (Some(b), None) if b.full => format!("{} samples, the first 30 minutes of sound", b.zones.len()),
                    (Some(b), None) => format!("{} samples", b.zones.len()),
                };
                p.text(r.left_top() + vec2(17., 46.), Align2::LEFT_TOP, note, FontId::proportional(12.), Color32::from_white_alpha(150));
                if bank.is_none() {
                    let bar = Rect::from_min_size(r.left_bottom() - vec2(0., 3.), vec2(r.width() * slot.progress(), 3.));
                    p.rect_filled(bar, 0, self.c);
                }
                ui.add_space(5.);
                ui.horizontal(|ui| {
                    for (i, name) in ["Play", "Shape", "Effects", "Samples"].iter().enumerate() {
                        ui.choice(&mut state.page, i, *name);
                    }
                });
                ui.add_space(4.);
                ui.push_id(state.page, |ui| {
                    ui.set_min_height(222.);
                    match state.page {
                        0 => self.play_page(ui, bank.as_deref(), &mut out),
                        1 => {
                            self.knobs(ui, &[(vault::ATTACK, "Attack"), (vault::DECAY, "Decay"), (vault::SUSTAIN, "Sustain"), (vault::RELEASE, "Release"), (vault::START, "Start")], 54.);
                            ui.add_space(4.);
                            self.knobs(ui, &[(vault::CUTOFF, "Cutoff"), (vault::RESONANCE, "Resonance"), (vault::SWEEP, "Filter env"), (vault::SWEEP_TIME, "Filter decay"), (vault::TOUCH, "Touch")], 54.);
                        }
                        2 => {
                            self.knobs(ui, &[(vault::DRIVE, "Drive"), (vault::CHORUS, "Chorus"), (vault::TREMOLO, "Tremolo"), (vault::DELAY, "Delay"), (vault::REVERB, "Reverb")], 60.);
                            ui.add_space(6.);
                            ui.label(RichText::new("Space").size(12.).color(sub(ui)));
                            self.tabs(ui, vault::SPACE, 420.);
                        }
                        _ => self.zones(ui, state, bank.as_deref(), patch.as_ref(), &mut out),
                    }
                });
            });
        });
        ui.add_space(6.);
        self.keyboard(ui, bank.as_deref(), key, &mut out.notes);
        out
    }
    fn library(&mut self, ui: &mut Ui, state: &mut Shelf, out: &mut Played, held: bool) {
        ui.add(TextEdit::singleline(&mut state.search).hint_text("Search").margin(vec2(8., 5.)).desired_width(180.));
        ui.add_space(3.);
        let find = state.search.to_lowercase();
        let chosen = self.v[vault::INSTRUMENT] as usize;
        let row = |ui: &mut Ui, on: bool, name: &str, c: Color32| {
            let (r, b) = ui.allocate_exact_size(vec2(ui.available_width() - 8., 25.), Sense::click());
            let p = ui.painter();
            if on {
                p.rect_filled(r, 4, c.gamma_multiply(0.22));
                p.rect_filled(Rect::from_min_size(r.min, vec2(3., r.height())), 1, c);
            } else if b.hovered() {
                p.rect_filled(r, 4, ui.visuals().widgets.hovered.weak_bg_fill.gamma_multiply(0.5));
            }
            p.text(r.left_center() + vec2(12., 0.), Align2::LEFT_CENTER, name, FontId::proportional(13.), ui.visuals().text_color());
            b.on_hover_cursor(CursorIcon::PointingHand).clicked()
        };
        let mut pick = None;
        ScrollArea::vertical().id_salt("library").max_height(272.).auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.;
            let mut last = "";
            // Newer instruments join the group of the older ones.
            let mut groups: Vec<&str> = vec![];
            for m in SHELF {
                if !groups.contains(&m.group) {
                    groups.push(m.group);
                }
            }
            let mut list: Vec<_> = SHELF.iter().enumerate().collect();
            list.sort_by_key(|(_, m)| groups.iter().position(|g| *g == m.group));
            for (i, m) in list {
                if !format!("{} {}", m.name, m.group).to_lowercase().contains(&find) {
                    continue;
                }
                if m.group != last {
                    last = m.group;
                    ui.add_space(6.);
                    ui.label(RichText::new(last).size(11.).color(sub(ui)));
                }
                if row(ui, chosen == i, m.name, hue(m.group)) {
                    pick = Some(i);
                }
            }
            if held || chosen >= SHELF.len() {
                ui.add_space(6.);
                ui.label(RichText::new("Yours").size(11.).color(sub(ui)));
                if row(ui, chosen >= SHELF.len(), "Your samples", hue("")) && chosen < SHELF.len() {
                    pick = Some(vault::OWN);
                }
            }
        });
        if let Some(i) = pick {
            let volume = self.v[vault::VOLUME];
            *self.v = vault::ready(i);
            self.v[vault::VOLUME] = volume.max(0.05);
            state.zone = 0;
            self.act = Act::Changed;
        }
        ui.add_space(5.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            if ui.key_button("Folder…").on_hover_text("Builds an instrument from samples named by note, like Piano C3 v2.wav").clicked() {
                if let Some(dir) = FileDialog::new().set_title("Choose a folder of samples").pick_folder() {
                    out.patch = Some(vault::folder(&dir));
                }
            }
            if ui.key_button("Files…").on_hover_text("Open samples or an SFZ instrument").clicked() {
                let mut kinds = crate::rack::AUDIO.to_vec();
                kinds.push("sfz");
                if let Some(files) = FileDialog::new().add_filter("Samples and SFZ", &kinds).pick_files() {
                    let sfz = files.iter().find(|f| f.extension().is_some_and(|x| x.eq_ignore_ascii_case("sfz")));
                    out.patch = Some(match sfz {
                        Some(f) => vault::sfz(f),
                        None => Ok(vault::arrange(vault::title(&files[0]), files)),
                    });
                }
            }
        });
    }
    // A drawing of the kind of instrument, moved by its sound.
    fn portrait(&self, ui: &Ui, p: &Painter, r: Rect, group: &str) {
        let time = ui.input(|i| i.time) as f32;
        let hit = self.level().min(1.).sqrt();
        let c = self.c;
        let area = Rect::from_min_max(pos2(r.right() - 330., r.top()), r.max);
        match group {
            "Piano" => {
                for k in 0..15 {
                    let x = area.left() + 20. + k as f32 * 21.;
                    let key = Rect::from_min_size(pos2(x, r.top() + 34.), vec2(19., 100.));
                    p.rect_filled(key, 2, c.gamma_multiply(0.20 + 0.012 * k as f32 + 0.12 * hit));
                }
                for k in (0..14).filter(|k| ![2, 6, 9, 13].contains(k)) {
                    let x = area.left() + 33. + k as f32 * 21.;
                    p.rect_filled(Rect::from_min_size(pos2(x, r.top() + 34.), vec2(12., 48.)), 2, rgb(18, 18, 21));
                }
            }
            "Guitar and harp" | "Bass" | "Orchestra" => {
                let n = if group == "Bass" { 4 } else { 6 };
                let hole = pos2(area.center().x + 30., r.center().y);
                p.circle_filled(hole, 52., Color32::from_black_alpha(120));
                p.circle_stroke(hole, 56., (2., c.gamma_multiply(0.35)));
                p.circle_stroke(hole, 61., (1., c.gamma_multiply(0.2)));
                for k in 0..n {
                    let y = r.center().y + (k as f32 - (n - 1) as f32 / 2.) * if n == 4 { 17. } else { 12. };
                    let swing = hit * (7. - k as f32 * 0.7);
                    let line = (0..=60)
                        .map(|i| {
                            let u = i as f32 / 60.;
                            let a = (u * PI).sin() * (time * (31. + 5. * k as f32)).sin() * swing;
                            pos2(area.left() + u * area.width(), y + a)
                        })
                        .collect();
                    p.add(Shape::line(line, (2.4 - k as f32 * 0.28, c.gamma_multiply(0.75))));
                }
            }
            "Voices" => {
                for k in 0..7 {
                    let y = r.center().y + (k as f32 - 3.) * 11.;
                    let line = (0..=70)
                        .map(|i| {
                            let u = i as f32 / 70.;
                            let a = (u * 9. + time * (0.7 + 0.13 * k as f32) + k as f32).sin();
                            pos2(area.left() + u * area.width(), y + a * (4. + 14. * hit) * (u * PI).sin())
                        })
                        .collect();
                    p.add(Shape::line(line, (1.5, c.gamma_multiply(0.3 + 0.07 * k as f32))));
                }
            }
            "Mallets" => {
                for k in 0..13 {
                    let h = 92. - k as f32 * 4.6;
                    let at = pos2(area.left() + 24. + k as f32 * 24., r.center().y);
                    p.rect_filled(Rect::from_center_size(at, vec2(18., h)), 3, c.gamma_multiply(0.32 + 0.02 * k as f32 + 0.25 * hit));
                    p.circle_filled(at - vec2(0., h * 0.32), 1.8, Color32::from_black_alpha(130));
                    p.circle_filled(at + vec2(0., h * 0.32), 1.8, Color32::from_black_alpha(130));
                }
            }
            "Drums" => {
                for (x, y, s) in [(0.2, 0.62, 40.), (0.5, 0.42, 33.), (0.76, 0.66, 45.), (0.95, 0.24, 28.)] {
                    let at = area.min + area.size() * vec2(x, y);
                    p.circle_filled(at, s, c.gamma_multiply(0.14 + 0.22 * hit));
                    p.circle_stroke(at, s, (2., c.gamma_multiply(0.6)));
                    p.circle_stroke(at, s * (0.55 + 0.1 * hit), (1., c.gamma_multiply(0.3)));
                }
            }
            _ => {
                let x = self.scope.read();
                let line = (0..=200)
                    .map(|k| {
                        let v = x[(k * 9).min(SCOPE - 1)].clamp(-1., 1.);
                        pos2(area.left() + k as f32 / 200. * area.width(), r.center().y - v * 46.)
                    })
                    .collect();
                p.add(Shape::line(line, (1.6, c)));
            }
        }
    }
    fn play_page(&mut self, ui: &mut Ui, bank: Option<&vault::Bank>, out: &mut Played) {
        let pads = bank.is_some_and(|b| !b.zones.is_empty() && b.zones.iter().all(|z| z.0.once));
        if pads {
            let bank = bank.unwrap();
            let own = self.v[vault::INSTRUMENT] as usize >= SHELF.len();
            let list: Vec<(u8, String)> = if own {
                bank.zones.iter().take(18).map(|z| (z.0.root, vault::title(Path::new(&z.0.file)))).collect()
            } else {
                SHELF[self.v[vault::INSTRUMENT] as usize].pads().iter().map(|p| (p.0, p.1.to_string())).collect()
            };
            Grid::new("pads").spacing(vec2(5., 5.)).show(ui, |ui| {
                for (i, (key, name)) in list.iter().enumerate() {
                    let (r, b) = ui.allocate_exact_size(vec2(100., 38.), Sense::click_and_drag());
                    let lit = self.scope.bands[*key as usize / 32].load(Relaxed) >> (key % 32) & 1 == 1;
                    let t = ui.ctx().animate_bool_with_time(b.id, lit, 0.12);
                    let p = ui.painter();
                    p.rect_filled(r, 5, ui.visuals().widgets.inactive.bg_fill);
                    p.rect_filled(r, 5, self.c.gamma_multiply(0.08 + 0.75 * t + if b.hovered() { 0.1 } else { 0. }));
                    p.with_clip_rect(r.shrink(3.)).text(
                        r.center(), Align2::CENTER_CENTER, name, FontId::proportional(12.),
                        if t > 0.6 { rgb(20, 22, 26) } else { ui.visuals().text_color() },
                    );
                    if b.drag_started() || b.clicked() && !b.dragged() {
                        out.notes.push((*key, 110));
                    }
                    if b.drag_stopped() || b.clicked() {
                        out.notes.push((*key, 0));
                    }
                    if i % 6 == 5 {
                        ui.end_row();
                    }
                }
            });
            ui.add_space(8.);
            self.knobs(ui, &[(vault::TUNE, "Tune"), (vault::RELEASE, "Release"), (vault::CUTOFF, "Cutoff"), (vault::DRIVE, "Drive"), (vault::REVERB, "Reverb"), (vault::VOLUME, "Volume")], 46.);
            return;
        }
        self.knobs(ui, &[(vault::CUTOFF, "Brightness"), (vault::ATTACK, "Attack"), (vault::RELEASE, "Release"), (vault::REVERB, "Reverb"), (vault::WIDTH, "Width"), (vault::VOLUME, "Volume")], 62.);
        ui.add_space(6.);
        ui.horizontal(|ui| {
            self.knobs(ui, &[(vault::TUNE, "Tune"), (vault::FINE, "Fine"), (vault::VIBRATO, "Vibrato"), (vault::RATE, "Rate"), (vault::VELOCITY, "Velocity"), (vault::HUMAN, "Human")], 40.);
            ui.vertical(|ui| {
                ui.add_space(6.);
                self.tabs(ui, vault::PLAY, 170.);
                ui.add_space(5.);
                self.tabs(ui, vault::REVERSE, 170.);
            });
            if self.v[vault::PLAY] > 0.5 {
                self.knob(ui, vault::GLIDE, "Glide", 40.);
            }
        });
    }
    // Which sample answers to which key and velocity.
    fn zones(&mut self, ui: &mut Ui, state: &mut Shelf, bank: Option<&vault::Bank>, patch: Option<&Patch>, out: &mut Played) {
        let (r, b, p) = canvas(ui, 640., 128.);
        let list: Vec<&Zone> = match patch {
            Some(p) => p.zones.iter().collect(),
            None => bank.into_iter().flat_map(|b| b.zones.iter().map(|z| &z.0)).collect(),
        };
        let spot = |z: &Zone| {
            let x = |k: f32| r.left() + k / 128. * r.width();
            let y = |v: f32| r.bottom() - v / 128. * r.height();
            // Turns share a place, so each takes a slice of it.
            let (a, h) = (y(z.vhi as f32 + 1.), (z.vhi.max(z.vlo) - z.vlo + 1) as f32 / 128. * r.height() / z.turns.max(1) as f32);
            Rect::from_min_size(pos2(x(z.lo as f32), a + h * z.turn as f32), vec2((z.hi.max(z.lo) - z.lo + 1) as f32 / 128. * r.width(), h))
        };
        let under = b.interact_pointer_pos().filter(|_| b.clicked());
        for (i, z) in list.iter().enumerate() {
            let at = spot(z).shrink(0.6);
            if under.is_some_and(|q| at.contains(q)) {
                state.zone = i;
            }
            let on = state.zone == i;
            p.rect_filled(at, 1, self.c.gamma_multiply(if on { 0.8 } else { 0.16 + 0.12 * ((z.root + z.turn) % 2) as f32 }));
            p.rect_stroke(at, 1, (1., self.c.gamma_multiply(if on { 1. } else { 0.4 })), StrokeKind::Inside);
        }
        if list.is_empty() {
            p.text(r.center(), Align2::CENTER_CENTER, "Every sample shows here as a block: keys from left to right, loudness upwards", FontId::proportional(12.), Color32::from_white_alpha(120));
            return;
        }
        state.zone = state.zone.min(list.len() - 1);
        let z = list[state.zone];
        ui.add_space(5.);
        let (r, _, p) = canvas(ui, 640., 42.);
        let sound = bank.and_then(|b| b.zones.iter().find(|x| x.0 == *z));
        if let Some((_, s)) = sound {
            let n = s.frames.len();
            for x in 0..r.width() as usize {
                let (a, b) = (x * n / r.width() as usize, ((x + 1) * n / r.width() as usize).min(n));
                let top = s.frames[a..b.max(a + 1).min(n)].iter().step_by(((b - a) / 40).max(1)).fold(0f32, |m, f| m.max(f[0].abs()));
                p.vline(r.left() + x as f32, r.center().y - top * 20.0..=r.center().y + top * 20. + 0.6, (1., self.c.gamma_multiply(0.8)));
            }
            if let Some([a, b]) = z.looped {
                let x = |v: u32| r.left() + v as f32 / n as f32 * r.width();
                p.rect_filled(Rect::from_x_y_ranges(x(a)..=x(b), r.y_range()), 0, Color32::from_white_alpha(18));
            }
        }
        ui.add_space(3.);
        let Some(patch) = patch else {
            let vel = if z.vlo > 0 || z.vhi < 127 { format!("  ·  velocity {} to {}", z.vlo, z.vhi) } else { "".into() };
            ui.weak(format!("{}  ·  keys {} to {}{vel}", z.file, note_name(z.lo as i32), note_name(z.hi as i32)));
            return;
        };
        let mut z = z.clone();
        let old = z.clone();
        let mut remove = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            let key = |ui: &mut Ui, name: &str, v: &mut u8, notes: bool| {
                ui.label(RichText::new(name).size(11.5).color(sub(ui)));
                let d = DragValue::new(v).range(0..=127).speed(0.25);
                ui.add(if notes { d.custom_formatter(|n, _| note_name(n as i32)) } else { d });
            };
            key(ui, "Root", &mut z.root, true);
            key(ui, "Keys", &mut z.lo, true);
            key(ui, "to", &mut z.hi, true);
            key(ui, "Velocity", &mut z.vlo, false);
            key(ui, "to", &mut z.vhi, false);
            ui.label(RichText::new("Tune").size(11.5).color(sub(ui)));
            ui.add(DragValue::new(&mut z.tune).range(-1200.0..=1200.).suffix(" c"));
            ui.label(RichText::new("Gain").size(11.5).color(sub(ui)));
            ui.add(DragValue::new(&mut z.gain).range(-40.0..=24.).speed(0.1).suffix(" dB"));
        });
        ui.horizontal(|ui| {
            let mut on = z.looped.is_some();
            if crate::ui::check(ui, &mut on, "Loop").changed() {
                let n = sound.map_or(0, |s| s.1.frames.len()) as u32;
                z.looped = (on && n > 64).then_some([n / 3, n - 1]);
            }
            if let Some([a, b]) = &mut z.looped {
                let n = sound.map_or(u32::MAX, |s| s.1.frames.len() as u32);
                ui.add(DragValue::new(a).range(0..=b.saturating_sub(32)).speed(40.));
                ui.add(DragValue::new(b).range(*a + 32..=n).speed(40.));
            }
            crate::ui::check(ui, &mut z.once, "Play to the end");
            remove = ui.key_button("Remove").clicked();
            ui.weak(vault::title(Path::new(&z.file)));
        });
        if z != old || remove {
            let mut next = patch.clone();
            if remove {
                next.zones.remove(state.zone);
            } else {
                next.zones[state.zone] = z;
            }
            out.patch = Some(Ok(next));
        }
    }
    fn keyboard(&mut self, ui: &mut Ui, bank: Option<&vault::Bank>, key: &mut Option<u8>, notes: &mut Vec<(u8, u8)>) {
        let (r, b, p) = canvas(ui, 848., 70.);
        let w = r.width() / (white(HIGH) + 1.);
        let rect = |n: i32| {
            let x = r.left() + white(n) * w;
            if is_black(n) {
                Rect::from_min_size(pos2(x + w * 0.68, r.top()), vec2(w * 0.64, 43.))
            } else {
                Rect::from_min_size(pos2(x + 0.5, r.top()), vec2(w - 1., 69.))
            }
        };
        let under = b
            .interact_pointer_pos()
            .filter(|_| b.is_pointer_button_down_on())
            .and_then(|q| {
                let n = (LOW..=HIGH).filter(|&n| rect(n).contains(q)).max_by_key(|&n| is_black(n))?;
                // Lower on the key is louder, like closer to its edge.
                let depth = ((q.y - r.top()) / rect(n).height()).clamp(0., 1.);
                Some((n as u8, (40. + 87. * depth) as u8))
            });
        if under.map(|u| u.0) != *key {
            if let Some(k) = key.take() {
                notes.push((k, 0));
            }
            notes.extend(under);
            *key = under.map(|u| u.0);
        }
        let range = SHELF.get(self.v[vault::INSTRUMENT] as usize).map(|m| m.keys);
        for dark in [false, true] {
            for n in (LOW..=HIGH).filter(|&n| is_black(n) == dark) {
                let on = *key == Some(n as u8) || self.scope.bands[n as usize / 32].load(Relaxed) >> (n % 32) & 1 == 1;
                let used = match range {
                    Some((lo, hi)) => (lo as i32..=hi as i32).contains(&n),
                    None => bank.is_some_and(|b| b.zones.iter().any(|z| (z.0.lo as i32..=z.0.hi as i32).contains(&n))),
                };
                let base = if dark { rgb(34, 36, 41) } else { rgb(222, 222, 220) };
                let c = if on { self.c } else if used { base } else { base.lerp_to_gamma(rgb(90, 92, 96), 0.62) };
                p.rect_filled(rect(n), CornerRadius { nw: 0, ne: 0, sw: 2, se: 2 }, c);
                if n % 12 == 0 && !dark {
                    p.text(rect(n).center_bottom() - vec2(0., 3.), Align2::CENTER_BOTTOM, format!("C{}", n / 12 - 1), FontId::proportional(9.), rgb(96, 98, 104));
                }
            }
        }
    }
}
