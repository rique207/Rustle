// Editors for the built-in effects and the Flux synthesizer, plus the shared pop animation.
use super::*;
use crate::native::{self, Kind, Param, Scale, PRESETS, SCOPE};
use crate::ui::{rgb, sub, txt, StudioButton as _, PAL};
use egui::*;
use egui_phosphor::regular as icon;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2 as PI_2, PI, TAU};

mod motion;
mod vault;
// Slot index used for a track's instrument.
pub use crate::automation::SYNTH;
#[derive(Default)]
pub struct Panels {
    pub open: Vec<(usize, usize)>,
    traces: HashMap<(usize, usize), Vec<f32>>,
    group: String,
    page: usize,
    key: Option<u8>,
    shelf: vault::Shelf,
}
// A preset of the user: effect, name and settings.
pub type Saved = (String, String, Vec<f32>);
enum Act {
    None,
    Changed,
    Automate(usize),
}

pub fn icon_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Eq => icon::WAVE_SINE,
        Kind::Compressor => icon::ARROWS_IN_LINE_VERTICAL,
        Kind::Limiter => icon::ALIGN_TOP,
        Kind::Clip => icon::SCISSORS,
        Kind::Glow => icon::SPARKLE,
        Kind::Tune => icon::MICROPHONE_STAGE,
        Kind::Delay => icon::REPEAT,
        Kind::Reverb => icon::WAVES,
        Kind::Chorus => icon::USERS_THREE,
        Kind::Flux => icon::PIANO_KEYS,
        Kind::Vault => icon::VAULT,
        Kind::Opto => icon::LIGHTBULB,
        Kind::Fet => icon::LIGHTNING,
        Kind::Glue => icon::STACK,
        Kind::TubeEq => icon::SLIDERS_HORIZONTAL,
        Kind::Warp => icon::CLOCK_COUNTER_CLOCKWISE,
        Kind::Tape => icon::CASSETTE_TAPE,
        Kind::Deess => icon::MICROPHONE,
        Kind::Gate => icon::DOOR,
        Kind::Width => icon::ARROWS_OUT_LINE_HORIZONTAL,
        Kind::Crush => icon::GAME_CONTROLLER,
        Kind::Phaser => icon::SPIRAL,
        Kind::Flanger => icon::AIRPLANE_TAKEOFF,
        Kind::Orbit => icon::PLANET,
        Kind::Filter => icon::FUNNEL,
        Kind::Sway => icon::METRONOME,
        Kind::Shift => icon::ARROWS_DOWN_UP,
        Kind::Multi => icon::CHART_BAR,
        Kind::Drive => icon::FIRE,
        Kind::Punch => icon::HAMMER,
        Kind::Robot => icon::ROBOT,
    }
}
pub fn tint(kind: Kind) -> Color32 {
    PAL[match kind {
        Kind::Eq => 4,
        Kind::Compressor => 6,
        Kind::Limiter => 7,
        Kind::Clip => 1,
        Kind::Glow => 2,
        Kind::Tune => 5,
        Kind::Delay => 0,
        Kind::Reverb => 3,
        Kind::Chorus => 4,
        Kind::Flux => 0,
        Kind::Vault => 2,
        Kind::Opto => 2,
        Kind::Fet => 4,
        Kind::Glue => 3,
        Kind::TubeEq => 0,
        Kind::Tape => 1,
        Kind::Deess => 5,
        Kind::Gate => 6,
        Kind::Width => 4,
        Kind::Crush => 7,
        Kind::Phaser => 3,
        Kind::Warp => 6,
        Kind::Flanger => 4,
        Kind::Orbit => 3,
        Kind::Filter => 2,
        Kind::Sway => 5,
        Kind::Shift => 6,
        Kind::Multi => 0,
        Kind::Drive => 1,
        Kind::Punch => 7,
        Kind::Robot => 5,
    }]
}

// Length of every animation: 1 is normal, 0 turns them off.
pub fn motion(ctx: &Context) -> f32 {
    ctx.data(|d| d.get_temp(Id::new("motion"))).unwrap_or(1.)
}
pub fn set_motion(ctx: &Context, choice: usize) {
    let speed = [1f32, 0.5, 0.][choice.min(2)];
    if speed != motion(ctx) {
        ctx.data_mut(|d| d.insert_temp(Id::new("motion"), speed));
        ctx.all_styles_mut(|s| s.animation_time = 0.1 * speed);
    }
}
// First scene of the tour of pictures.
#[cfg(feature = "png")]
pub fn tour_from() -> usize {
    std::env::var("RUSTLE_TOUR_FROM").ok().and_then(|v| v.parse().ok()).unwrap_or(0)
}
// Fades and slides a page in whenever its key changes.
pub fn enter(ui: &mut Ui, id: &str, key: usize, slide: f32) {
    let time = 0.2 * motion(ui.ctx()) as f64;
    let now = ui.input(|i| i.time);
    let id = Id::new(("enter", id));
    let (last, since) = ui
        .data(|d| d.get_temp::<(usize, f64)>(id))
        .unwrap_or((key, f64::MIN));
    let since = if last == key { since } else { now };
    ui.data_mut(|d| d.insert_temp(id, (key, since)));
    if now - since < time {
        let u = 1. - (1. - ((now - since) / time) as f32).powi(3);
        ui.multiply_opacity(u);
        ui.add_space(slide * (1. - u));
        ui.ctx().request_repaint();
    }
}

// Windows, menus and popups grow into place. One pass covers all of them, so new
// dialogs are animated without extra code.
pub fn pop(ctx: &Context) {
    let now = ctx.input(|i| i.time);
    let frame = ctx.cumulative_pass_nr();
    let id = Id::new("pop-in");
    let speed = motion(ctx) as f64;
    let mut seen: HashMap<LayerId, (f64, u64)> =
        ctx.data_mut(|d| d.remove_temp(id)).unwrap_or_default();
    let layers: Vec<_> = ctx.memory(|m| {
        m.areas()
            .visible_layer_ids()
            .into_iter()
            .filter(|l| matches!(l.order, Order::Middle | Order::Foreground))
            .filter_map(|l| m.area_rect(l.id).map(|r| (l, r)))
            .collect()
    });
    for (layer, rect) in layers {
        let (start, last) = seen.entry(layer).or_insert((now, frame));
        if frame > *last + 1 {
            *start = now;
        }
        *last = frame;
        let menu = layer.order == Order::Foreground;
        let time = speed * if menu { 0.13 } else { 0.24 };
        let u = if time > 0. {
            ((now - *start) / time).clamp(0., 1.) as f32
        } else {
            1.
        };
        let ease = 1. - (1. - u).powi(3);
        // Windows rise, pass their final size by a hair and settle. Menus unroll from the corner.
        let spring = 1. + 2.2 * (u - 1.).powi(3) + 1.2 * (u - 1.).powi(2);
        let life: f32 = ctx
            .data(|d| d.get_temp(layer.id.with("shrink")))
            .unwrap_or(1.);
        let (scale, slide) = if menu {
            (0.9 + 0.1 * ease, -7. * (1. - ease))
        } else {
            (
                (0.86 + 0.14 * spring) * (0.93 + 0.07 * life),
                26. * (1. - ease) + 12. * (1. - life),
            )
        };
        let scale = if u >= 1. && life >= 1. { 1. } else { scale };
        let pivot = if menu {
            rect.left_top()
        } else {
            rect.center()
        };
        ctx.set_transform_layer(
            layer,
            emath::TSTransform::new(
                pivot.to_vec2() * (1. - scale) + vec2(0., slide),
                scale,
            ),
        );
        if u < 1. {
            ctx.request_repaint();
        }
    }
    seen.retain(|_, v| v.1 == frame);
    ctx.data_mut(|d| d.insert_temp(id, seen));
}

fn arc(p: &Painter, c: Pos2, r: f32, from: f32, to: f32, stroke: Stroke) {
    p.add(Shape::line(
        (0..=36)
            .map(|k| c + Vec2::angled(from + (to - from) * k as f32 / 36.) * r)
            .collect(),
        stroke,
    ));
}
fn knob(ui: &mut Ui, spec: &Param, title: &str, v: &mut f32, c: Color32, size: f32) -> Act {
    let mut act = Act::None;
    let (rect, r) = ui.allocate_exact_size(vec2(size + 30., size + 38.), Sense::click_and_drag());
    let id = r.id.with("raw");
    let mut u = spec.normal(*v);
    if r.drag_started() {
        ui.data_mut(|d| d.insert_temp(id, u));
    }
    if r.dragged() {
        // Accumulate unrounded travel so stepped controls respond to slow drags.
        let fine = if ui.input(|i| i.modifiers.shift) {
            0.1
        } else {
            1.
        };
        let raw = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(u);
        let next = (raw - r.drag_delta().y * 0.006 * fine).clamp(0., 1.);
        ui.data_mut(|d| d.insert_temp(id, next));
        let value = spec.value(next);
        if value != *v {
            *v = value;
            act = Act::Changed;
        }
        u = spec.normal(*v);
    }
    let n = crate::navigation::turn(&r);
    if n != 0. {
        // Controls with few steps move by one of them at least.
        let next = (1..=80).map(|k| spec.value(u + n * 0.025 * k as f32)).find(|x| x != v);
        if let Some(next) = next {
            *v = next;
            u = spec.normal(next);
            act = Act::Changed;
        }
    }
    if r.double_clicked() {
        *v = spec.default;
        act = Act::Changed;
    }
    r.context_menu(|ui| {
        if crate::automation::entry(ui) {
            act = Act::Automate(0);
        }
        if ui.key_button("Reset").clicked() {
            *v = spec.default;
            act = Act::Changed;
            ui.close_menu();
        }
    });
    let hot = ui
        .ctx()
        .animate_bool_with_time(r.id.with("hot"), r.hovered() || r.dragged(), 0.12);
    let shown = ui.ctx().animate_value_with_time(
        r.id.with("angle"),
        u,
        if r.dragged() { 0. } else { 0.14 },
    );
    let p = ui.painter();
    let center = pos2(rect.center().x, rect.top() + 17. + size / 2.);
    let radius = size / 2.;
    let (a, z) = (2.35, 7.07);
    let bipolar = spec.min < 0. && spec.max > 0.;
    let zero = if bipolar {
        a + (z - a) * spec.normal(0.)
    } else {
        a
    };
    let angle = a + (z - a) * shown;
    p.circle_filled(center + vec2(0., 2.), radius - 4., Color32::from_black_alpha(70));
    p.circle_filled(center, radius - 5., rgb(47, 52, 61));
    p.circle_stroke(
        center,
        radius - 5.,
        (1., Color32::from_white_alpha(10 + (18. * hot) as u8)),
    );
    arc(p, center, radius, a, z, Stroke::new(3f32, rgb(17, 20, 24)));
    arc(p, center, radius, zero, angle, Stroke::new(3. + hot * 0.7, c));
    p.line_segment(
        [
            center + Vec2::angled(angle) * (radius * 0.28),
            center + Vec2::angled(angle) * (radius - 8.),
        ],
        (2.4, rgb(236, 240, 246)),
    );
    p.text(
        rect.center_top(),
        Align2::CENTER_TOP,
        title,
        FontId::proportional(11.),
        sub(ui),
    );
    p.text(
        rect.center_bottom(),
        Align2::CENTER_BOTTOM,
        spec.text(*v),
        FontId::proportional(12.),
        ui.visuals().text_color(),
    );
    r.on_hover_cursor(CursorIcon::ResizeVertical);
    act
}
fn picker(ui: &mut Ui, id: impl std::hash::Hash, spec: &Param, v: &mut f32) -> bool {
    let Scale::Choice(names) = spec.scale else {
        return false;
    };
    let old = *v;
    ComboBox::from_id_salt(id)
        .width(92.)
        .selected_text(spec.text(*v))
        .show_ui(ui, |ui| {
            for (i, name) in names.iter().enumerate() {
                ui.choice(v, i as f32, *name);
            }
        });
    old != *v
}
fn canvas(ui: &mut Ui, w: f32, h: f32) -> (Rect, Response, Painter) {
    let (r, b) = ui.allocate_exact_size(vec2(w, h), Sense::click_and_drag());
    let p = ui.painter_at(r);
    p.rect_filled(r, 8, crate::looks::deep(ui));
    (r, b, p)
}
fn fill_under(p: &Painter, points: &[Pos2], base: f32, c: Color32) {
    let mut mesh = Mesh::default();
    for (i, v) in points.iter().enumerate() {
        let i = i as u32 * 2;
        mesh.colored_vertex(*v, c);
        mesh.colored_vertex(pos2(v.x, base), c.gamma_multiply(0.15));
        if i > 0 {
            mesh.add_triangle(i - 2, i - 1, i);
            mesh.add_triangle(i, i - 1, i + 1);
        }
    }
    p.add(Shape::mesh(mesh));
}
// In-place radix-2 transform. Returns magnitudes in dB for the first half.
fn spectrum(x: &[f32]) -> Vec<f32> {
    let n = x.len();
    let bits = n.trailing_zeros();
    let mut re = vec![0f32; n];
    let mut im = vec![0f32; n];
    for (i, v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (TAU * i as f32 / n as f32).cos();
        re[i.reverse_bits() >> (usize::BITS - bits)] = v * w;
    }
    let mut len = 2;
    while len <= n {
        for k in 0..len / 2 {
            let (s, c) = (-TAU * k as f32 / len as f32).sin_cos();
            for a in (k..n).step_by(len) {
                let b = a + len / 2;
                let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                re[a] += x;
                im[a] += y;
            }
        }
        len *= 2;
    }
    (0..n / 2)
        .map(|i| 20. * ((re[i].hypot(im[i]) * 4. / n as f32).max(1e-6)).log10())
        .collect()
}

fn note_name(n: i32) -> String {
    format!("{}{}", native::KEYS[n.rem_euclid(12) as usize], n.div_euclid(12) - 1)
}
// The major or minor key whose usual balance of notes is closest to what was sung.
fn guess_key(sung: &[f32; 12]) -> Option<(usize, bool)> {
    const MAJOR: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MINOR: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.6, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    // A few seconds and more than two different notes say something about the key.
    let all: f32 = sung.iter().sum();
    if all < 150. || sung.iter().filter(|v| **v > all * 0.04).count() < 3 {
        return None;
    }
    let fit = |root: usize, usual: &[f32; 12]| {
        let (a, b) = (all / 12., usual.iter().sum::<f32>() / 12.);
        let (mut xy, mut yy) = (0., 0.);
        for k in 0..12 {
            let y = usual[k] - b;
            xy += (sung[(root + k) % 12] - a) * y;
            yy += y * y;
        }
        xy / yy.sqrt()
    };
    (0..12)
        .flat_map(|k| [(k, false, fit(k, &MAJOR)), (k, true, fit(k, &MINOR))])
        .max_by(|a, b| a.2.total_cmp(&b.2))
        .map(|v| (v.0, v.1))
}

struct View<'a> {
    v: &'a mut Vec<f32>,
    spec: &'static [Param],
    c: Color32,
    scope: &'a native::Scope,
    trace: &'a mut Vec<f32>,
    hz: f32,
    bpm: f32,
    act: Act,
}
impl View<'_> {
    fn knobs(&mut self, ui: &mut Ui, list: &[(usize, &str)], size: f32) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            for &(i, title) in list {
                self.knob(ui, i, title, size);
            }
        });
    }
    fn knob(&mut self, ui: &mut Ui, i: usize, title: &str, size: f32) {
        ui.push_id(i, |ui| {
            match knob(ui, &self.spec[i], title, &mut self.v[i], self.c, size) {
                Act::None => {}
                Act::Automate(_) => self.act = Act::Automate(i),
                Act::Changed => self.act = Act::Changed,
            }
        });
    }
    fn pick(&mut self, ui: &mut Ui, i: usize) {
        if picker(ui, i, &self.spec[i], &mut self.v[i]) {
            self.act = Act::Changed;
        }
    }
    fn level(&self) -> f32 {
        f32::from_bits(self.scope.level.load(Relaxed))
    }
    // Row of equal buttons for short lists.
    fn tabs(&mut self, ui: &mut Ui, i: usize, width: f32) {
        let Scale::Choice(names) = self.spec[i].scale else {
            return;
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            let w = (width - 3. * (names.len() - 1) as f32) / names.len() as f32;
            for (k, name) in names.iter().enumerate() {
                let on = self.v[i] as usize == k;
                let (r, b) = ui.allocate_exact_size(vec2(w, 27.), Sense::click());
                let t = ui.ctx().animate_bool_with_time(b.id, on, 0.14);
                let p = ui.painter();
                p.rect_filled(r, 8, if ui.visuals().dark_mode { ui.visuals().widgets.inactive.bg_fill } else { ui.visuals().extreme_bg_color });
                p.rect_filled(r, 8, ui.visuals().text_color().gamma_multiply(0.15 * t));
                p.hline(r.x_range().shrink(r.width() * 0.32), r.bottom() - 1.5, (2., self.c.gamma_multiply(t)));
                if b.hovered() && !on {
                    p.rect_filled(r, 8, Color32::from_white_alpha(9));
                }
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    *name,
                    FontId::proportional(12.),
                    ui.visuals().text_color(),
                );
                if b.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.v[i] = k as f32;
                    self.act = Act::Changed;
                }
            }
        });
    }

    // Name of the preset between two arrows, and the list behind it. True when the presets
    // of the user changed.
    fn presets(&mut self, ui: &mut Ui, kind: Kind, own: &mut Vec<Saved>) -> bool {
        let starts = native::starts(kind);
        let id = kind.info().0;
        let mine: Vec<usize> = (0..own.len()).filter(|k| own[*k].0 == id).collect();
        let total = starts.len() + mine.len();
        let is = |v: &[f32], k: usize| match k.checked_sub(starts.len()) {
            None => native::wears(kind, v, starts[k].1),
            Some(m) => {
                let mut want = v.to_vec();
                native::recall(kind, &mut want, &own[mine[m]].2);
                want.iter().zip(v).all(|(a, b)| (a - b).abs() < 1e-4 * a.abs().max(1.))
            }
        };
        let now = (0..total).find(|k| is(self.v, *k));
        let name = match now {
            Some(k) if k < starts.len() => starts[k].0,
            Some(k) => own[mine[k - starts.len()]].1.as_str(),
            None => "Presets",
        };
        let name = format!("{name}  {}", icon::CARET_DOWN);
        let (mut next, mut changed, mut gone) = (None, false, None);
        ui.spacing_mut().item_spacing.x = 3.;
        if ui.button(icon::CARET_RIGHT).on_hover_text("Next preset").clicked() {
            next = Some(now.map_or(0, |k| (k + 1) % total));
        }
        let typed = Id::new(("preset name", id));
        ui.menu_button(name, |ui| {
            ui.set_min_width(190.);
            ScrollArea::vertical().max_height(340.).show(ui, |ui| {
                for (k, s) in starts.iter().enumerate() {
                    if ui.tab_button(now == Some(k), s.0).clicked() {
                        next = Some(k);
                        ui.close_menu();
                    }
                }
                if !mine.is_empty() {
                    ui.separator();
                    txt(ui, "Yours");
                }
                for (m, k) in mine.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.tab_button(now == Some(starts.len() + m), &own[*k].1).clicked() {
                            next = Some(starts.len() + m);
                            ui.close_menu();
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button(icon::TRASH).on_hover_text("Delete this preset").clicked() {
                                gone = Some(*k);
                            }
                        });
                    });
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                let mut text = ui.data(|d| d.get_temp::<String>(typed)).unwrap_or_default();
                let b = ui.add(TextEdit::singleline(&mut text).hint_text("Name of your preset").desired_width(130.));
                let enter = b.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                let can = !text.trim().is_empty();
                if ui.enabled_button(can, Button::new("Save")).clicked() || enter && can {
                    let name = text.trim().to_owned();
                    own.retain(|s| s.0 != id || s.1 != name);
                    own.push((id.into(), name, self.v.clone()));
                    changed = true;
                    text.clear();
                    ui.close_menu();
                }
                ui.data_mut(|d| d.insert_temp(typed, text));
            });
        });
        if ui.button(icon::CARET_LEFT).on_hover_text("Previous preset").clicked() {
            next = Some(now.map_or(total - 1, |k| (k + total - 1) % total));
        }
        if let Some(k) = next {
            match k.checked_sub(starts.len()) {
                None => native::apply(kind, self.v, starts[k].1),
                Some(m) => native::recall(kind, self.v, &own[mine[m]].2),
            }
            self.act = Act::Changed;
        }
        if let Some(k) = gone {
            own.remove(k);
            changed = true;
        }
        changed
    }
    fn eq(&mut self, ui: &mut Ui) {
        use native::eq::{self, BANDS};
        self.tabs(ui, eq::MODE, 220.);
        ui.add_space(4.);
        let advanced = eq::advanced(self.v);
        let (width, height) = if advanced {
            (
                880f32.min(ui.ctx().screen_rect().width() - 90.),
                (ui.ctx().screen_rect().height() - 400.).clamp(230., 340.),
            )
        } else {
            (640., 250.)
        };
        let (r, b, p) = canvas(ui, width, height);
        let x_of = |hz: f32| r.left() + (hz / 20.).ln() / 1000f32.ln() * r.width();
        let hz_of = |x: f32| 20. * 1000f32.powf(((x - r.left()) / r.width()).clamp(0., 1.));
        let y_of = |db: f32| r.center().y - db / 20. * r.height() * 0.5;
        let ink = Color32::from_white_alpha(12);
        for hz in [50., 100., 200., 500., 1000., 2000., 5000., 10000.] {
            p.vline(x_of(hz), r.y_range(), (1., ink));
            p.text(
                pos2(x_of(hz) + 3., r.bottom() - 3.),
                Align2::LEFT_BOTTOM,
                if hz >= 1000. {
                    format!("{}k", hz / 1000.)
                } else {
                    format!("{hz}")
                },
                FontId::proportional(10.),
                rgb(150, 158, 170).gamma_multiply(0.75),
            );
        }
        for db in [-12., -6., 0., 6., 12.] {
            p.hline(
                r.x_range(),
                y_of(db),
                (1., if db == 0. { ink.gamma_multiply(2.2) } else { ink }),
            );
            p.text(
                pos2(r.right() - 4., y_of(db) - 1.),
                Align2::RIGHT_BOTTOM,
                format!("{db:+.0}"),
                FontId::proportional(10.),
                rgb(150, 158, 170).gamma_multiply(0.75),
            );
        }
        let bins = spectrum(&self.scope.read());
        let count = 160;
        self.trace.resize(count, -100.);
        let points: Vec<_> = (0..count)
            .map(|k| {
                let x = r.left() + k as f32 / (count - 1) as f32 * r.width();
                let bin = |x: f32| hz_of(x) * SCOPE as f32 / self.hz;
                let (a, z) = (bin(x), bin(x + r.width() / count as f32));
                let a = (a as usize).min(bins.len() - 1);
                let z = (z.ceil() as usize).clamp(a + 1, bins.len());
                // Tilt by 3 dB per octave so music reads roughly level.
                let db = bins[a..z].iter().copied().fold(-120f32, f32::max)
                    + 3. * (hz_of(x) / 1000.).log2();
                let t = &mut self.trace[k];
                *t += (db - *t) * if db > *t { 0.5 } else { 0.12 };
                let u = ((*t + 84.) / 84.).clamp(0., 1.);
                pos2(x, r.bottom() - u * r.height() * 0.9)
            })
            .collect();
        fill_under(&p, &points, r.bottom(), self.c.gamma_multiply(0.22));

        let color = |i: usize| PAL[[7, 0, 2, 6, 4, 3, 5, 1][i % 8]];
        let live: [f32; BANDS] =
            std::array::from_fn(|i| f32::from_bits(self.scope.bands[i].load(Relaxed)));
        let shape = |v: &[f32], i: usize| v[eq::core(i)] as usize;
        let node = |v: &[f32], i: usize| {
            let c = eq::core(i);
            let flat = (3..=5).contains(&shape(v, i));
            pos2(x_of(v[c + 1]), y_of(if flat { 0. } else { v[c + 2] }))
        };
        let id = b.id.with("band");
        let mut band = ui
            .data(|d| d.get_temp::<usize>(id))
            .unwrap_or(3)
            .min(BANDS - 1);
        if !eq::is_on(self.v, band) {
            band = (0..BANDS).find(|&i| eq::is_on(self.v, i)).unwrap_or(band);
        }
        let mut near = None;
        if let Some(pos) = b.hover_pos().or(b.interact_pointer_pos()) {
            near = (0..BANDS)
                .filter(|&i| eq::is_on(self.v, i))
                .map(|i| (i, node(self.v, i).distance(pos)))
                .filter(|v| v.1 < 22.)
                .min_by(|a, z| a.1.total_cmp(&z.1))
                .map(|v| v.0);
            if let (true, Some(i)) = (ui.input(|i| i.pointer.any_pressed()), near) {
                band = i;
            }
            let grabbed = id.with("grab");
            if b.drag_started() {
                let start = ui.input(|i| i.pointer.press_origin()).unwrap_or(pos);
                let hit = !advanced || node(self.v, band).distance(start) < 24.;
                ui.data_mut(|d| d.insert_temp(grabbed, hit));
            }
            let c = eq::core(band);
            let on = eq::is_on(self.v, band);
            if b.dragged_by(PointerButton::Primary)
                && on
                && ui.data(|d| d.get_temp(grabbed)).unwrap_or(true)
            {
                if advanced && ui.input(|i| i.modifiers.alt) {
                    // Alt sets how far the band may move by itself.
                    let m = eq::more(band) + eq::RANGE;
                    let d = b.drag_delta().y / (r.height() * 0.5) * 20.;
                    self.v[m] = (self.v[m] - d).clamp(-24., 24.);
                } else {
                    self.v[c + 1] = self.spec[c + 1].value(self.spec[c + 1].normal(hz_of(pos.x)));
                    if !(3..=5).contains(&shape(self.v, band)) {
                        let db = (r.center().y - pos.y) / (r.height() * 0.5) * 20.;
                        self.v[c + 2] = if db.abs() < 0.35 { 0. } else { db.clamp(-18., 18.) };
                    }
                }
                self.act = Act::Changed;
            }
            if b.double_clicked() {
                if let Some(i) = near {
                    self.v[eq::core(i) + 2] = 0.;
                    self.act = Act::Changed;
                } else if advanced {
                    if let Some(i) = (0..BANDS).find(|&i| !eq::is_on(self.v, i)) {
                        self.add_band(i, hz_of(pos.x), (r.center().y - pos.y) / r.height() * 40.);
                        band = i;
                    }
                }
            }
            // The wheel opens and closes the band under the pointer, or the selected one.
            let wheel = crate::navigation::turn(&b);
            if wheel != 0. {
                band = near.unwrap_or(band);
                if eq::is_on(self.v, band) {
                    let q = &mut self.v[eq::core(band) + 3];
                    *q = (*q * 1.14f32.powf(-wheel)).clamp(0.2, 12.);
                    // Read first: asking for it inside data_mut waits for itself forever.
                    let now = ui.input(|i| i.time);
                    ui.data_mut(|d| d.insert_temp(id.with("turned"), now));
                    self.act = Act::Changed;
                }
            }
        }
        if b.secondary_clicked() {
            if let (true, Some(i)) = (advanced, near) {
                self.v[eq::more(i) + eq::ON] = 0.;
                self.act = Act::Changed;
            }
        }
        let line = |f: &dyn Fn(f32) -> f32| {
            (0..=240)
                .map(|k| {
                    let x = r.left() + k as f32 / 240. * r.width();
                    pos2(x, y_of(f(hz_of(x))).clamp(r.top(), r.bottom()))
                })
                .collect::<Vec<_>>()
        };
        let (v, sr) = (&*self.v, self.hz);
        if advanced && eq::is_on(v, band) {
            // The selected band alone, and how far its dynamics can take it.
            let c = color(band);
            let own = line(&|hz| eq::band_curve(v, band, 0., hz, sr));
            fill_under(&p, &own, y_of(0.), c.gamma_multiply(0.2));
            let range = v[eq::more(band) + eq::RANGE];
            if range.abs() > 0.05 && !(3..=5).contains(&shape(v, band)) {
                let far = line(&|hz| eq::band_curve(v, band, range, hz, sr));
                p.extend(Shape::dashed_line(&far, Stroke::new(1.3f32, c.gamma_multiply(0.8)), 4., 4.));
            }
        }
        let still = line(&|hz| eq::curve(v, &[0.; BANDS], hz, sr));
        fill_under(&p, &still, y_of(0.), self.c.gamma_multiply(0.10));
        if advanced && live.iter().any(|d| d.abs() > 0.05) {
            p.add(Shape::line(still, (1.2, self.c.gamma_multiply(0.45))));
            let now = line(&|hz| eq::curve(v, &live, hz, sr));
            p.add(Shape::line(now, (2.2, self.c)));
        } else {
            p.add(Shape::line(still, (2.2, self.c)));
        }
        // How wide the band is, even while its gain is still zero.
        let turned = ui.data(|d| d.get_temp::<f64>(id.with("turned"))).unwrap_or(-9.);
        let fresh = ui.input(|i| i.time) - turned < 1.2;
        let seen = ui.ctx().animate_bool_with_time(
            id.with("wide"),
            eq::is_on(v, band) && (fresh || near == Some(band) || b.dragged()),
            0.16,
        );
        if seen > 0. {
            let c = color(band);
            let at = node(v, band);
            let core = eq::core(band);
            let half = (0.5 / v[core + 3]).asinh() / std::f32::consts::LN_2;
            let (lo, hi) = (x_of(v[core + 1] * 2f32.powf(-half)), x_of(v[core + 1] * half.exp2()));
            let (lo, hi) = (lo.max(r.left()), hi.min(r.right()));
            let mut m = Mesh::default();
            for (x, a) in [(lo, 0.03), (at.x, 0.2), (hi, 0.03)] {
                m.colored_vertex(pos2(x, r.top()), c.gamma_multiply(a * seen));
                m.colored_vertex(pos2(x, r.bottom()), c.gamma_multiply(a * seen));
            }
            for k in [0, 2] {
                m.add_triangle(k, k + 1, k + 2);
                m.add_triangle(k + 1, k + 2, k + 3);
            }
            p.add(m);
            for x in [lo, hi] {
                p.vline(x, r.y_range(), (1., c.gamma_multiply(0.5 * seen)));
            }
            let text = format!(
                "{}   {}   Q {:.2}",
                self.spec[core + 1].text(v[core + 1]),
                self.spec[core + 2].text(v[core + 2]),
                v[core + 3]
            );
            let text = p.layout_no_wrap(text, FontId::proportional(11.5), rgb(236, 240, 246).gamma_multiply(seen));
            let size = text.size() + vec2(16., 8.);
            let y = if at.y - 26. - size.y < r.top() + 4. { at.y + 22. } else { at.y - 22. - size.y };
            let tag = Rect::from_min_size(
                pos2(
                    (at.x - size.x / 2.).clamp(r.left() + 4., r.right() - size.x - 4.),
                    y.clamp(r.top() + 4., r.bottom() - size.y - 4.),
                ),
                size,
            );
            p.rect_filled(tag, 5, rgb(18, 21, 26).gamma_multiply(0.88 * seen));
            p.galley(tag.min + vec2(8., 4.), text, Color32::WHITE);
        }
        for i in (0..BANDS).filter(|&i| eq::is_on(v, i)) {
            let at = node(v, i).clamp(r.min + vec2(9., 9.), r.max - vec2(9., 9.));
            let c = color(i);
            let t = ui
                .ctx()
                .animate_bool_with_time(id.with(i), band == i, 0.14);
            p.circle_filled(at, 15. * t, c.gamma_multiply(0.22));
            if advanced && v[eq::more(i) + eq::RANGE].abs() > 0.05 {
                // A ring marks a dynamic band. It fills with the movement.
                let u = (live[i] / 24.).clamp(-1., 1.);
                p.circle_stroke(at, 12.5, (1.5, c.gamma_multiply(0.55)));
                arc(&p, at, 12.5, -PI_2, -PI_2 + u * TAU, Stroke::new(3f32, rgb(240, 244, 250)));
            }
            p.circle_filled(at, 8.5 + t, c);
            p.text(
                at,
                Align2::CENTER_CENTER,
                i + 1,
                FontId::proportional(11.),
                rgb(18, 21, 26),
            );
        }
        ui.data_mut(|d| d.insert_temp(id, band));
        ui.add_space(6.);
        let c = eq::core(band);
        if !advanced {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(196.);
                    ui.add_space(12.);
                    ui.label(RichText::new(format!("Band {}", band + 1)).size(16.).strong());
                    self.pick(ui, c);
                    ui.weak("Drag a point   ·   Wheel: width");
                });
                self.knob(ui, c + 1, "Frequency", 42.);
                self.knob(ui, c + 2, "Gain", 42.);
                self.knob(ui, c + 3, "Q", 42.);
                ui.add_space(24.);
                self.knob(ui, 28, "Output", 42.);
            });
            return;
        }
        let m = eq::more(band);
        let some = eq::is_on(self.v, band);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(212.);
                ui.add_space(4.);
                ui.horizontal(|ui| {
                    let title = if some {
                        format!("Band {}", band + 1)
                    } else {
                        "No bands".into()
                    };
                    ui.label(RichText::new(title).size(16.).strong().color(color(band)));
                    let full = (0..BANDS).all(|i| eq::is_on(self.v, i));
                    if ui
                        .enabled_button(!full, Button::new(icon::PLUS))
                        .on_hover_text("Add a band  ·  Or double-click the graph")
                        .clicked()
                    {
                        if let Some(i) = (0..BANDS).find(|&i| !eq::is_on(self.v, i)) {
                            self.add_band(i, 1000., 0.);
                            ui.data_mut(|d| d.insert_temp(id, i));
                        }
                    }
                    if ui
                        .enabled_button(some, Button::new(icon::TRASH))
                        .on_hover_text("Remove this band  ·  Or right-click its point")
                        .clicked()
                    {
                        self.v[m + eq::ON] = 0.;
                        self.act = Act::Changed;
                    }
                    let ear = ui
                        .enabled_button(some, Button::new(icon::HEADPHONES))
                        .on_hover_text("Hold to hear only this band");
                    let heard = if ear.is_pointer_button_down_on() {
                        band as f32 + 1.
                    } else {
                        0.
                    };
                    if self.v[eq::LISTEN] != heard {
                        self.v[eq::LISTEN] = heard;
                        self.act = Act::Changed;
                    }
                });
                ui.add_enabled_ui(some, |ui| {
                    ui.horizontal(|ui| {
                        self.pick(ui, c);
                        if matches!(shape(self.v, band), 3 | 4) {
                            self.pick(ui, m + eq::SLOPE);
                        }
                    });
                    ui.horizontal(|ui| self.pick(ui, m + eq::PLACE));
                });
            });
            // One row for all, so every knob sits at the same height.
            let can = some && !(3..=5).contains(&shape(self.v, band));
            let on = can && self.v[m + eq::RANGE].abs() > 0.05;
            let own = on && self.v[m + eq::FOLLOW] < 0.5;
            for (i, name, active) in [
                (c + 1, "Frequency", some),
                (c + 2, "Gain", some),
                (c + 3, "Q", some),
                (m + eq::RANGE, "Dynamic", can),
                (m + eq::THRESHOLD, "Threshold", own),
                (m + eq::ATTACK, "Attack", on),
                (m + eq::RELEASE, "Release", on),
            ] {
                ui.scope(|ui| {
                    if !active {
                        ui.disable();
                    }
                    self.knob(ui, i, name, 42.)
                });
            }
            self.knob(ui, 28, "Output", 42.);
        });
        ui.horizontal(|ui| {
            for (i, text, hint) in [
                (
                    m + eq::FOLLOW,
                    "Automatic threshold",
                    "The band reacts to what stands out from its usual level",
                ),
                (eq::AUTO, "Auto gain", "Keeps the loudness while you equalize"),
            ] {
                let mut on = self.v[i] > 0.5;
                if crate::ui::check(ui, &mut on, text).on_hover_text(hint).changed() {
                    self.v[i] = on as u8 as f32;
                    self.act = Act::Changed;
                }
            }
            ui.weak("Double-click: new band  ·  Alt + drag: dynamic  ·  Wheel: width");
        });
    }
    fn add_band(&mut self, i: usize, hz: f32, gain: f32) {
        use native::eq;
        let (c, m) = (eq::core(i), eq::more(i));
        for k in (c..c + 4).chain(m..m + 8) {
            self.v[k] = self.spec[k].default;
        }
        self.v[c] = 0.;
        self.v[c + 1] = hz;
        self.v[c + 2] = if gain.abs() < 0.8 { 0. } else { gain.clamp(-18., 18.) };
        self.v[c + 3] = 1.;
        self.v[m + eq::ON] = 1.;
        self.act = Act::Changed;
    }
    // Moving picture of the signal with gain reduction hanging from the top.
    fn history(&mut self, ui: &mut Ui, w: f32, h: f32, ceiling: Option<f32>) {
        let (r, _, p) = canvas(ui, w, h);
        let samples = self.scope.read();
        let peak = samples[SCOPE - 1024..]
            .iter()
            .fold(0f32, |m, v| m.max(v.abs()));
        let reduction = self.level().min(0.);
        if self.trace.len() != 400 {
            *self.trace = vec![0.; 400];
        }
        self.trace.rotate_left(2);
        self.trace[398] = peak;
        self.trace[399] = reduction;
        let x = |k: usize| r.left() + k as f32 / 199. * r.width();
        let level = |v: f32| ((20. * v.max(1e-5).log10() + 48.) / 48.).clamp(0., 1.);
        let wave: Vec<_> = (0..200)
            .map(|k| pos2(x(k), r.bottom() - level(self.trace[k * 2]) * (r.height() - 12.)))
            .collect();
        fill_under(&p, &wave, r.bottom(), self.c.gamma_multiply(0.38));
        p.add(Shape::line(
            (0..200)
                .map(|k| {
                    let gr = (-self.trace[k * 2 + 1] / 24.).clamp(0., 1.);
                    pos2(x(k), r.top() + 6. + gr * (r.height() - 12.))
                })
                .collect(),
            (2., rgb(240, 244, 250)),
        ));
        // The track that drives the sidechain, over the sound that it pushes down.
        let key = f32::from_bits(self.scope.bands[0].load(Relaxed));
        if ceiling.is_some() {
            let id = ui.id().with("key");
            let mut past = ui.data(|d| d.get_temp::<Vec<f32>>(id)).unwrap_or_default();
            past.resize(200, 0.);
            past.rotate_left(1);
            past[199] = key;
            if past.iter().any(|v| *v > 0.) {
                let line = (0..200)
                    .map(|k| pos2(x(k), r.bottom() - level(past[k]) * (r.height() - 12.)))
                    .collect();
                p.add(Shape::line(line, (1.6, PAL[2])));
            }
            ui.data_mut(|d| d.insert_temp(id, past));
        }
        if let Some(db) = ceiling {
            let y = r.bottom() - level(10f32.powf(db / 20.)) * (r.height() - 12.);
            p.extend(Shape::dashed_line(
                &[pos2(r.left(), y), pos2(r.right(), y)],
                Stroke::new(1f32, PAL[7]),
                5.,
                4.,
            ));
        }
        p.text(
            r.right_top() + vec2(-9., 9.),
            Align2::RIGHT_TOP,
            format!("{reduction:.1} dB"),
            FontId::proportional(13.),
            rgb(240, 244, 250),
        );
    }
    fn transfer(&self, ui: &mut Ui, size: f32, f: impl Fn(f32) -> f32) {
        let (r, _, p) = canvas(ui, size, size);
        for k in 1..4 {
            let u = k as f32 / 4.;
            p.vline(r.left() + u * size, r.y_range(), (1., Color32::from_white_alpha(10)));
            p.hline(r.x_range(), r.top() + u * size, (1., Color32::from_white_alpha(10)));
        }
        p.line_segment(
            [r.left_bottom(), r.right_top()],
            (1., Color32::from_white_alpha(26)),
        );
        let line: Vec<_> = (0..=90)
            .map(|k| {
                let u = k as f32 / 90.;
                pos2(
                    r.left() + u * size,
                    r.bottom() - f(u).clamp(0., 1.) * size,
                )
            })
            .collect();
        fill_under(&p, &line, r.bottom(), self.c.gamma_multiply(0.15));
        p.add(Shape::line(line, (2.4, self.c)));
    }
    fn show(&mut self, ui: &mut Ui, kind: Kind) {
        let time = ui.input(|i| i.time) as f32;
        match kind {
            Kind::Eq => self.eq(ui),
            Kind::Compressor => {
                ui.horizontal(|ui| {
                    let v = self.v.clone();
                    self.transfer(ui, 150., |u| {
                        let x = u * 60. - 60.;
                        (x + native::compressor_gain(&v, x) + v[5] + 60.) / 60.
                    });
                    self.history(ui, 330., 150., None);
                });
                ui.add_space(6.);
                self.knobs(
                    ui,
                    &[
                        (0, "Threshold"),
                        (1, "Ratio"),
                        (2, "Attack"),
                        (3, "Release"),
                        (4, "Knee"),
                        (5, "Makeup"),
                    ],
                    46.,
                );
            }
            Kind::Limiter => {
                let ceiling = self.v[1];
                self.history(ui, 400., 150., Some(ceiling));
                ui.add_space(6.);
                ui.horizontal(|ui| {
                    ui.add_space(62.);
                    self.knobs(ui, &[(0, "Gain"), (1, "Ceiling"), (2, "Release")], 58.);
                });
            }
            Kind::Clip => {
                ui.horizontal(|ui| {
                    let (drive, soft) = (10f32.powf(self.v[0] / 20.), self.v[1] as f64);
                    self.transfer(ui, 170., |u| {
                        native::clip_curve((u * 1.4 * drive) as f64, soft) as f32
                    });
                    ui.add_space(8.);
                    self.knobs(ui, &[(0, "Drive"), (1, "Softness"), (2, "Output")], 54.);
                });
            }
            Kind::Glow => {
                let level = self.scope.read()[SCOPE - 1024..]
                    .iter()
                    .fold(0f32, |m, v| m.max(v.abs()));
                let (r, _) = ui.allocate_exact_size(vec2(300., 4.), Sense::hover());
                ui.painter().rect_filled(
                    Rect::from_center_size(
                        r.center(),
                        vec2(r.width() * level.clamp(0.02, 1.), 3.),
                    ),
                    2,
                    self.c,
                );
                ui.horizontal(|ui| {
                    ui.add_space(75.);
                    self.knob(ui, 0, "Amount", 120.);
                });
                ui.add_space(8.);
                self.tabs(ui, 1, 300.);
            }
            Kind::Tune => self.tune(ui),
            Kind::Delay => self.echo(ui, time),
            Kind::Reverb => self.hall(ui, time),
            Kind::Chorus => {
                let (r, _, p) = canvas(ui, 340., 100.);
                for j in 0..3 {
                    let line = (0..=80)
                        .map(|k| {
                            let u = k as f32 / 80.;
                            let y = (TAU * (u * 1.5 + time * self.v[0] * 0.5 + j as f32 / 3.))
                                .sin();
                            pos2(
                                r.left() + u * r.width(),
                                r.center().y + y * self.v[1] * 36. + (j as f32 - 1.) * 5.,
                            )
                        })
                        .collect();
                    p.add(Shape::line(
                        line,
                        Stroke::new(2.2f32, self.c.gamma_multiply(1. - j as f32 * 0.27)),
                    ));
                }
                ui.add_space(6.);
                self.knobs(
                    ui,
                    &[(0, "Rate"), (1, "Depth"), (2, "Feedback"), (3, "Mix")],
                    50.,
                );
            }
            Kind::Flux | Kind::Vault => {}
            Kind::Warp => self.warp(ui),
            Kind::Flanger
            | Kind::Orbit
            | Kind::Filter
            | Kind::Sway
            | Kind::Shift
            | Kind::Multi
            | Kind::Drive
            | Kind::Punch
            | Kind::Robot => self.moving(ui, kind),
            _ => {
                match kind {
                    Kind::Opto | Kind::Fet | Kind::Glue => self.needle(ui, 400., 120.),
                    Kind::Deess | Kind::Gate => self.history(ui, 400., 120., None),
                    Kind::TubeEq => self.tube(ui, 520., 130.),
                    _ => self.wave(ui, 400., 90.),
                }
                ui.add_space(8.);
                let (mut turns, mut lists) = (vec![], vec![]);
                for (i, p) in self.spec.iter().enumerate() {
                    if matches!(p.scale, Scale::Choice(_)) {
                        lists.push(i);
                    } else {
                        turns.push((i, p.name));
                    }
                }
                let width = if kind == Kind::TubeEq { 520. } else { 400. };
                for i in lists {
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [96., 27.],
                            Label::new(RichText::new(self.spec[i].name).color(sub(ui))),
                        );
                        self.tabs(ui, i, width - 104.);
                    });
                }
                ui.add_space(6.);
                let size = (width / turns.len() as f32 - 36.).clamp(38., 62.);
                ui.horizontal(|ui| {
                    let used = turns.len() as f32 * (size + 34.);
                    ui.add_space(((width - used) / 2.).max(0.));
                    self.knobs(ui, &turns, size);
                });
            }
        }
    }
    // Needle that rests at zero and falls back by the amount of gain taken away.
    fn needle(&mut self, ui: &mut Ui, w: f32, h: f32) {
        let (r, b, p) = canvas(ui, w, h);
        let pull = ui
            .ctx()
            .animate_value_with_time(b.id.with("needle"), self.level().clamp(-24., 0.), 0.09);
        let hub = pos2(r.center().x, r.bottom() + 74.);
        let turn = |db: f32| -PI_2 + 0.72 * (1. - 2. * (-db / 24f32).powf(0.62));
        let reach = h + 36.;
        p.rect_filled(r.shrink(3.), 0, self.c.gamma_multiply(0.09));
        let ink = rgb(226, 230, 238);
        for db in [0., 1., 3., 5., 7., 10., 15., 20.] {
            let a = turn(-db);
            p.line_segment(
                [hub + Vec2::angled(a) * reach, hub + Vec2::angled(a) * (reach + 9.)],
                (1.6, ink.gamma_multiply(0.7)),
            );
            p.text(
                hub + Vec2::angled(a) * (reach + 19.),
                Align2::CENTER_CENTER,
                format!("{db}"),
                FontId::proportional(11.),
                ink.gamma_multiply(0.75),
            );
        }
        let a = turn(pull);
        arc(&p, hub, reach, turn(-20.), turn(0.), Stroke::new(1.4f32, ink.gamma_multiply(0.45)));
        arc(&p, hub, reach - 5., a, turn(0.), Stroke::new(4f32, self.c));
        p.line_segment([hub, hub + Vec2::angled(a) * (reach + 4.)], (2., ink));
        p.text(
            r.left_bottom() + vec2(10., -8.),
            Align2::LEFT_BOTTOM,
            format!("{:.1} dB", self.level().min(0.)),
            FontId::proportional(13.),
            ink,
        );
    }
    // Small title over a few knobs that belong together.
    fn bunch(&mut self, ui: &mut Ui, title: &str, list: &[(usize, &str)], size: f32) {
        ui.vertical(|ui| {
            let w = list.len() as f32 * (size + 34.) - 4.;
            let (r, _) = ui.allocate_exact_size(vec2(w, 20.), Sense::hover());
            let p = ui.painter();
            let name = p.text(
                r.left_center() + vec2(8., 0.),
                Align2::LEFT_CENTER,
                title,
                FontId::proportional(10.5),
                self.c,
            );
            p.hline(
                name.right() + 8.0..=r.right() - 6.,
                r.center().y,
                (1., self.c.gamma_multiply(0.25)),
            );
            self.knobs(ui, list, size);
        });
    }
    // A wide key with a lamp on it.
    fn switch(&mut self, ui: &mut Ui, i: usize, glyph: &str, name: &str, hint: &str) {
        let (r, b) = ui.allocate_exact_size(vec2(96., 34.), Sense::click());
        let t = ui.ctx().animate_bool_with_time(b.id, self.v[i] > 0.5, 0.15);
        let p = ui.painter();
        let ink = rgb(214, 219, 228);
        p.rect_filled(r, 8, crate::looks::deep(ui));
        p.rect_filled(r, 8, ink.gamma_multiply(0.06 + 0.1 * t + 0.05 * b.hovered() as u8 as f32));
        p.hline(r.x_range().shrink(r.width() * 0.32), r.bottom() - 1.5, (2., self.c.gamma_multiply(t)));
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            format!("{glyph}  {name}"),
            FontId::proportional(13.5),
            ink,
        );
        if b.on_hover_text(hint).on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.v[i] = 1. - self.v[i];
            self.act = Act::Changed;
        }
    }
    // Dark picture lit in the color of the current mode.
    fn stage(&self, ui: &mut Ui, w: f32, h: f32) -> (Rect, Painter) {
        let (r, _, p) = canvas(ui, w, h);
        let mut m = Mesh::default();
        for (x, y, k) in [(0., 0., 0.05), (1., 0., 0.16), (0., 1., 0.22), (1., 1., 0.05)] {
            let at = r.min + r.size() * vec2(x, y);
            m.colored_vertex(at, self.c.gamma_multiply(k));
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(1, 2, 3);
        p.add(m);
        (r, p)
    }
    fn seen(&self, i: usize) -> f32 {
        f32::from_bits(self.scope.bands[i].load(Relaxed))
    }
    // Eases a level so that pictures swell instead of flickering.
    fn swell(&self, ui: &Ui, i: usize) -> f32 {
        let id = ui.id().with(("swell", i));
        let old = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.);
        let new = self.seen(i).min(1.5).sqrt();
        let v = old + (new - old) * if new > old { 0.45 } else { 0.07 };
        ui.data_mut(|d| d.insert_temp(id, v));
        v
    }
    fn hall(&mut self, ui: &mut Ui, time: f32) {
        use native::space::{hall::*, MODES};
        const WIDE: f32 = 760.;
        self.c = [
            rgb(255, 176, 96),
            rgb(240, 132, 104),
            rgb(104, 214, 226),
            rgb(158, 142, 255),
            rgb(102, 152, 255),
            rgb(94, 222, 170),
            rgb(246, 124, 178),
        ][self.v[MODE] as usize];
        self.tabs(ui, MODE, WIDE);
        ui.add_space(6.);
        let (r, p) = self.stage(ui, WIDE, 186.);
        let (dry, wet) = (self.swell(ui, 0), self.swell(ui, 1));
        let frozen = self.v[FREEZE] > 0.5;
        let decay = self.v[DECAY];
        let late = self.v[PRE] * 0.001;
        let span = (decay * 1.15 + late).max(0.6);
        let (left, right) = (r.left() + 34., r.right() - 10.);
        let x = |s: f32| left + s / span * (right - left);
        let mid = r.center().y;
        let tall = r.height() * 0.43;
        let step = [0.1, 0.25, 0.5, 1., 2., 5.]
            .into_iter()
            .find(|s| span / s <= 8.)
            .unwrap_or(5.);
        for k in 1..=(span / step) as usize {
            let s = k as f32 * step;
            p.vline(x(s), r.y_range(), (1., Color32::from_white_alpha(9)));
            p.text(
                pos2(x(s) + 4., r.bottom() - 5.),
                Align2::LEFT_BOTTOM,
                if step < 1. { format!("{s:.2} s") } else { format!("{s:.0} s") },
                FontId::proportional(10.),
                Color32::from_white_alpha(70),
            );
        }
        // Lows, middle and highs each fade at their own pace, as moving sheets of light.
        let grown = 0.55 + 0.45 * self.v[SIZE];
        let rise = if self.v[MODE] == 5. { 0.22 } else { 0.012 };
        for (layer, (last, high, light)) in [
            (decay * self.v[BASS], 1., 0.16),
            (decay, 0.8, 0.26),
            (decay * 0.24 * (self.v[DAMP] / 6500.).sqrt().clamp(0.4, 4.), 0.56, 0.42),
        ]
        .into_iter()
        .enumerate()
        {
            let n = 150;
            let edge: Vec<(f32, f32)> = (0..=n)
                .map(|k| {
                    let s = late + k as f32 / n as f32 * (span - late);
                    let age = s - late;
                    let fall = if frozen { 1. } else { 10f32.powf(-1.35 * age / last.max(0.05)) };
                    let env = fall * (1. - (-age / rise).exp());
                    let l = layer as f32;
                    let speed = 0.5 + self.v[RATE].sqrt() * 1.6;
                    let wave = (age / span * (19. + l * 11.) - time * speed * (1. + l * 0.4)).sin()
                        + 0.6 * (age / span * (43. + l * 17.) + time * speed * 1.7 + l).sin();
                    let live = 0.62 + 0.5 * wet + wave * (0.05 + 0.13 * self.v[DEPTH] + 0.12 * wet);
                    (x(s), env * high * grown * live * tall)
                })
                .collect();
            let c = if layer == 2 { self.c.lerp_to_gamma(Color32::WHITE, 0.45) } else { self.c };
            for side in [-1., 1.] {
                let line: Vec<_> = edge.iter().map(|e| pos2(e.0, mid + side * e.1)).collect();
                fill_under(&p, &line, mid, c.gamma_multiply(light));
                p.add(Shape::line(line, (1.3, c.gamma_multiply(light + 0.3))));
            }
        }
        // First reflections.
        let far = [0.024, 0.034, 0.006, 0.062, 0.098, 0., 0.045][self.v[MODE] as usize];
        if far > 0. && self.v[EARLY] > 0. {
            for (k, at) in [0.11, 0.25, 0.37, 0.55, 0.68, 0.81, 1.].into_iter().enumerate() {
                let h = self.v[EARLY] * tall * (0.95 - k as f32 * 0.11);
                let at = x(late + at * far * self.v[SIZE]);
                p.vline(at, mid - h..=mid + h, (1.6, Color32::from_white_alpha(120)));
            }
        }
        // The sound that goes in.
        let h = tall * (0.5 + 0.5 * dry);
        let at = Rect::from_center_size(pos2(left - 13., mid), vec2(5., h * 2.));
        p.rect_filled(at.expand(4.), 8, Color32::from_white_alpha((12. + 34. * dry) as u8));
        p.rect_filled(at, 3, rgb(236, 240, 246));
        p.text(
            r.right_top() + vec2(-14., 10.),
            Align2::RIGHT_TOP,
            if frozen { "∞".into() } else { self.spec[DECAY].text(decay) },
            FontId::proportional(25.),
            Color32::from_white_alpha(225),
        );
        p.text(
            r.right_top() + vec2(-14., 41.),
            Align2::RIGHT_TOP,
            MODES[self.v[MODE] as usize],
            FontId::proportional(12.),
            self.c,
        );
        ui.add_space(8.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            self.knob(ui, MIX, "Mix", 84.);
            self.knob(ui, DECAY, "Decay", 84.);
            self.knob(ui, SIZE, "Size", 84.);
            self.knob(ui, PRE, "Pre-delay", 84.);
            ui.add_space(8.);
            self.knob(ui, SHIMMER, "Shimmer", 56.);
            self.knob(ui, DUCK, "Duck", 56.);
            self.switch(ui, FREEZE, icon::SNOWFLAKE, "Freeze", "Holds the tail for as long as this is on");
        });
        ui.add_space(6.);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            self.bunch(
                ui,
                "TONE",
                &[(LOW, "Low cut"), (HIGH, "High cut"), (DAMP, "Damping"), (BASS, "Bass decay"), (CROSS, "Bass below")],
                40.,
            );
            self.bunch(ui, "SPACE", &[(EARLY, "Early"), (DIFFUSE, "Diffusion"), (WIDTH, "Width")], 40.);
            self.bunch(ui, "MOVEMENT", &[(RATE, "Rate"), (DEPTH, "Depth")], 40.);
        });
    }
    fn echo(&mut self, ui: &mut Ui, time: f32) {
        use native::space::echo::*;
        const WIDE: f32 = 760.;
        let style = self.v[STYLE] as usize;
        self.c = [
            rgb(98, 204, 240),
            rgb(255, 164, 92),
            rgb(238, 116, 108),
            rgb(176, 214, 96),
            rgb(190, 138, 255),
        ][style];
        self.tabs(ui, STYLE, WIDE);
        ui.add_space(6.);
        let (r, p) = self.stage(ui, WIDE, 168.);
        let (dry, wet) = (self.swell(ui, 0), self.swell(ui, 1));
        let free = self.v[FREE] > 0.5;
        let beat = 60. / self.bpm;
        let gap = if free {
            self.v[MILLIS] * 0.001
        } else {
            [0.5, 1., 1.3333, 1.5, 2., 2.6667, 3., 4., 6., 8., 16.][self.v[TIME] as usize] * beat / 4.
        };
        let span = gap * 8.6;
        let x = |s: f32| r.left() + 26. + s / span * (r.width() - 40.);
        let mid = r.center().y;
        let mut lines = beat;
        while span / lines > 16. {
            lines *= 4.;
        }
        for k in 0..=(span / lines) as usize {
            let on = k % 4 == 0;
            p.vline(x(k as f32 * lines), r.y_range(), (1., Color32::from_white_alpha(if on { 20 } else { 9 })));
        }
        p.hline(r.x_range(), mid, (1., Color32::from_white_alpha(22)));
        for (y, name) in [(r.top() + 11., "L"), (r.bottom() - 11., "R")] {
            p.text(pos2(r.left() + 9., y), Align2::CENTER_CENTER, name, FontId::proportional(10.), Color32::from_white_alpha(90));
        }
        // A light runs along the repeats, one after the other.
        let run = (time / gap.max(0.06)) % 9.;
        let hold = self.v[HOLD] > 0.5;
        for k in 0..=8 {
            let n = k as f32;
            let level = if k == 0 {
                0.9
            } else if hold {
                0.75
            } else {
                0.95 * self.v[FEEDBACK].powf(n - 1.) * (0.4 + 0.6 * self.v[MIX].sqrt())
            };
            if level < 0.015 {
                break;
            }
            let lit = (1. - (run - n).abs() * 1.6).clamp(0., 1.) * (0.35 + wet.min(1.) * 0.65);
            let c = if k == 0 {
                rgb(236, 240, 246)
            } else {
                // Every round is darker, or dirtier.
                self.c.lerp_to_gamma(rgb(70, 62, 78), (n * if style == 2 { 0.075 } else { 0.035 }).min(0.6))
            };
            let pong = self.v[PONG] > 0.5 && k > 0;
            for side in [0, 1] {
                if pong && (k % 2 == 1) != (side == 0) {
                    continue;
                }
                let late = if side == 1 { 1. + self.v[SPREAD] * 0.12 } else { 1. };
                let sway = if k > 0 { (time * (1. + self.v[RATE]) + n * 1.3).sin() * self.v[DEPTH] * 5. } else { 0. };
                let at = x(n * gap * late) + sway;
                let swell = if k == 0 { 0.75 + 0.25 * dry } else { 0.9 + 0.2 * lit };
                let h = level * (r.height() * 0.5 - 14.) * swell;
                let sign = if side == 0 { -1. } else { 1. };
                let smear = if k > 0 { self.v[DIFFUSE] * (5. + n * 5.) } else { 0. };
                // Soft halo, wider for smeared repeats.
                for ring in (1..=4).rev() {
                    let w = 3. + ring as f32 * (2.5 + smear * 0.6);
                    let hh = h * (1. - ring as f32 * 0.07);
                    p.rect_filled(
                        Rect::from_two_pos(pos2(at - w, mid), pos2(at + w, mid + sign * hh)),
                        w.min(12.),
                        c.gamma_multiply(0.05 + 0.09 * lit),
                    );
                }
                let core = 3.5 - (smear * 0.05).min(1.5);
                if style == 4 && k > 0 {
                    // Backwards: each repeat grows and stops.
                    let w = (gap / span * (r.width() - 40.) * 0.62).min(42.);
                    p.add(Shape::convex_polygon(
                        vec![pos2(at - w, mid), pos2(at + 2., mid + sign * h), pos2(at + 2., mid)],
                        c.gamma_multiply(0.45 + 0.45 * lit),
                        Stroke::NONE,
                    ));
                } else if style == 3 && k > 0 {
                    let blocks = (h / 8.).ceil().max(1.) as usize;
                    for b in 0..blocks {
                        let y = mid + sign * (b as f32 * 8. + 4.5);
                        p.rect_filled(
                            Rect::from_center_size(pos2(at, y), vec2(9., 6.)),
                            1,
                            c.gamma_multiply(0.6 + 0.4 * lit),
                        );
                    }
                } else {
                    p.rect_filled(
                        Rect::from_two_pos(pos2(at - core, mid), pos2(at + core, mid + sign * h)),
                        3,
                        c.gamma_multiply(0.7 + 0.3 * lit),
                    );
                }
            }
        }
        p.text(
            r.right_top() + vec2(-14., 9.),
            Align2::RIGHT_TOP,
            if free { self.spec[MILLIS].text(self.v[MILLIS]) } else { self.spec[TIME].text(self.v[TIME]) },
            FontId::proportional(25.),
            Color32::from_white_alpha(225),
        );
        if !free {
            p.text(
                r.right_top() + vec2(-14., 40.),
                Align2::RIGHT_TOP,
                format!("{:.0} ms", gap * 1000.),
                FontId::proportional(12.),
                self.c,
            );
        }
        ui.add_space(8.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            self.knob(ui, MIX, "Mix", 84.);
            self.knob(ui, if free { MILLIS } else { TIME }, "Time", 84.);
            self.knob(ui, FEEDBACK, "Feedback", 84.);
            ui.add_space(6.);
            ui.vertical(|ui| {
                ui.add_space(16.);
                self.tabs(ui, FREE, 164.);
                ui.add_space(7.);
                self.tabs(ui, PONG, 164.);
            });
            ui.add_space(6.);
            self.knob(ui, DUCK, "Duck", 56.);
            self.switch(ui, HOLD, icon::INFINITY, "Hold", "Repeats what is in the delay for as long as this is on");
        });
        ui.add_space(6.);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            self.bunch(ui, "TONE", &[(LOW, "Low cut"), (HIGH, "High cut"), (DRIVE, "Drive")], 56.);
            self.bunch(ui, "SPACE", &[(DIFFUSE, "Diffusion"), (SPREAD, "Spread"), (WIDTH, "Width")], 56.);
            self.bunch(ui, "MOVEMENT", &[(RATE, "Rate"), (DEPTH, "Depth")], 56.);
        });
    }
    fn tune(&mut self, ui: &mut Ui) {
        use native::tune::{self, *};
        const WIDE: f32 = 760.;
        const POINTS: usize = 360;
        const LEFT: f32 = 40.;
        let [sung, out, goal]: [f32; 3] =
            std::array::from_fn(|i| f32::from_bits(self.scope.bands[i].load(Relaxed)));
        // The song's key, guessed from what was sung so far.
        let id = ui.id().with("sung");
        let mut tally = ui
            .data(|d| d.get_temp::<[f32; 12]>(id))
            .unwrap_or_default();
        if sung > 0. {
            tally[(sung.round() as i32).rem_euclid(12) as usize] += 1.;
        }
        ui.data_mut(|d| d.insert_temp(id, tally));
        ui.horizontal(|ui| {
            let old = [self.v[KEY], self.v[SCALE]];
            ui.label("Key");
            self.pick(ui, KEY);
            ui.add_space(6.);
            ui.label("Scale");
            self.pick(ui, SCALE);
            if old != [self.v[KEY], self.v[SCALE]] {
                self.v[NOTES..NOTES + 12].fill(0.);
            }
            ui.add_space(6.);
            ui.label("Range");
            self.pick(ui, VOICE);
            ui.add_space(6.);
            self.tabs(ui, STYLE, 160.);
            if let Some((key, minor)) = guess_key(&tally) {
                let scale = if minor { 2. } else { 1. };
                if [self.v[KEY], self.v[SCALE]] != [key as f32, scale] {
                    let name = format!(
                        "Use {} {}",
                        native::KEYS[key],
                        if minor { "minor" } else { "major" }
                    );
                    if ui
                        .button(RichText::new(name).color(self.c))
                        .on_hover_text("The key that fits what was sung so far")
                        .clicked()
                    {
                        self.v[KEY] = key as f32;
                        self.v[SCALE] = scale;
                        self.v[NOTES..NOTES + 12].fill(0.);
                        self.act = Act::Changed;
                    }
                }
            }
        });
        ui.add_space(6.);
        // The voice over the last seconds: thin as it was sung, thick as it comes out.
        if self.trace.len() != POINTS * 3 {
            *self.trace = vec![0.; POINTS * 3];
        }
        self.trace.rotate_left(3);
        self.trace[POINTS * 3 - 3..].copy_from_slice(&[sung, out, goal]);
        let (r, _, p) = canvas(ui, WIDE, 190.);
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for v in self.trace.chunks(3).filter(|v| v[0] > 0.) {
            lo = lo.min(v[0]).min(v[1]);
            hi = hi.max(v[0]).max(v[1]);
        }
        let middle = if lo > hi { 60. } else { (lo + hi) * 0.5 };
        let span = if lo > hi { 0. } else { hi - lo };
        let middle = ui.ctx().animate_value_with_time(id.with("middle"), middle, 0.4);
        let rows = ui
            .ctx()
            .animate_value_with_time(id.with("rows"), (span + 3.).clamp(9., 30.), 0.4);
        let row = r.height() / rows;
        let y = |note: f32| r.center().y - (note - middle) * row;
        let first = (middle - rows * 0.5).floor() as i32 - 1;
        for n in first..=first + rows as i32 + 3 {
            let band = Rect::from_min_max(
                pos2(r.left() + LEFT, y(n as f32 + 0.5)),
                pos2(r.right(), y(n as f32 - 0.5)),
            );
            let on = tune::allowed(self.v, n);
            if on {
                p.rect_filled(band, 0, Color32::from_white_alpha(7));
            }
            p.hline(band.x_range(), band.bottom(), (1., Color32::from_white_alpha(9)));
            let live = goal > 0. && goal.round() as i32 == n;
            if live {
                p.rect_filled(band, 0, self.c.gamma_multiply(0.14));
            }
            if row > 10. || n.rem_euclid(12) == 0 {
                p.text(
                    pos2(r.left() + LEFT - 7., y(n as f32)),
                    Align2::RIGHT_CENTER,
                    note_name(n),
                    FontId::proportional(11.),
                    if live {
                        self.c
                    } else {
                        rgb(150, 156, 168).gamma_multiply(if on { 1. } else { 0.4 })
                    },
                );
            }
        }
        let x = |k: usize| r.left() + LEFT + k as f32 / (POINTS - 1) as f32 * (r.width() - LEFT - 14.);
        for (which, stroke) in [
            (0, Stroke::new(1.4f32, rgb(150, 156, 168))),
            (1, Stroke::new(3f32, self.c)),
        ] {
            let mut line: Vec<Pos2> = vec![];
            for k in 0..=POINTS {
                let v = (k < POINTS).then(|| &self.trace[k * 3..k * 3 + 3]);
                match v.filter(|v| v[0] > 0.) {
                    Some(v) => line.push(pos2(x(k), y(v[which]))),
                    None if line.len() > 1 => {
                        p.add(Shape::line(std::mem::take(&mut line), stroke));
                    }
                    None => line.clear(),
                }
            }
        }
        if sung > 0. {
            p.circle_filled(pos2(x(POINTS - 1), y(out)), 5., self.c);
        } else if lo > hi {
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                "Play the vocal to see its notes",
                FontId::proportional(13.),
                rgb(130, 136, 148),
            );
        }
        ui.add_space(6.);
        // Click a key to take that note in or out.
        let (r, b, p) = canvas(ui, WIDE, 62.);
        let w = r.width() / 12.;
        let over = b
            .hover_pos()
            .map(|pos| (((pos.x - r.left()) / w) as usize).min(11));
        for n in 0..12usize {
            let black = [1, 3, 6, 8, 10].contains(&n);
            let cell = Rect::from_min_size(r.min + vec2(n as f32 * w, 0.), vec2(w, r.height()))
                .shrink2(vec2(2., 4.));
            let on = tune::allowed(self.v, n as i32);
            let t = ui.ctx().animate_bool_with_time(b.id.with(n), on, 0.12);
            let live = goal > 0. && (goal.round() as i32).rem_euclid(12) as usize == n;
            let base = if black { rgb(52, 57, 67) } else { rgb(204, 209, 218) };
            p.rect_filled(cell, 8, rgb(30, 34, 41));
            p.rect_filled(cell, 8, if live { self.c } else { base.gamma_multiply(0.12 + 0.88 * t) });
            if over == Some(n) {
                p.rect_stroke(cell, 8, (1.5, self.c), StrokeKind::Inside);
            }
            let ink = if live || !black && on { rgb(20, 23, 28) } else { rgb(200, 205, 214) };
            p.text(
                cell.center(),
                Align2::CENTER_CENTER,
                native::KEYS[n],
                FontId::proportional(14.),
                ink.gamma_multiply(0.45 + 0.55 * t),
            );
        }
        if let Some(n) = over.filter(|_| b.clicked()) {
            let on = tune::allowed(self.v, n as i32);
            self.v[NOTES + n] = 0.;
            if tune::allowed(self.v, n as i32) == on {
                self.v[NOTES + n] = if on { 1. } else { 2. };
            }
            self.act = Act::Changed;
        }
        b.on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Click to choose the notes your voice can land on");
        ui.add_space(8.);
        ui.horizontal(|ui| {
            self.knob(ui, RETUNE, "Retune speed", 118.);
            ui.add_space(6.);
            ui.vertical(|ui| {
                self.knobs(
                    ui,
                    &[
                        (HUMAN, "Humanize"),
                        (FLEX, "Flex"),
                        (KEEP, "Keep vibrato"),
                        (AMOUNT, "Amount"),
                        (SHIFT, "Shift"),
                        (THROAT, "Throat"),
                    ],
                    38.,
                );
                self.knobs(
                    ui,
                    &[
                        (VIB, "Add vibrato"),
                        (VIB_RATE, "Rate"),
                        (VIB_DELAY, "Delay"),
                        (TRACK, "Tracking"),
                    ],
                    38.,
                );
            });
            // Tuner: how far the voice is from its note, and where it ends up.
            let (r, _) = ui.allocate_exact_size(vec2(150., 150.), Sense::hover());
            let p = ui.painter();
            let hub = r.center() + vec2(0., 22.);
            let (from, to) = (PI * 1.15, PI * 1.85);
            arc(p, hub, 62., from, to, Stroke::new(5f32, rgb(17, 20, 24)));
            for k in -2..=2 {
                let a = Vec2::angled(PI * 1.5 + k as f32 / 2. * PI * 0.35);
                p.line_segment([hub + a * 69., hub + a * 74.], (1.2, sub(ui)));
            }
            let cents = |note: f32| ((note - goal) * 100.).clamp(-60., 60.);
            for (note, c, width) in [(sung, rgb(150, 156, 168), 1.6), (out, self.c, 3.)] {
                let to = if sung > 0. { cents(note) } else { 0. };
                let shown = ui
                    .ctx()
                    .animate_value_with_time(id.with((width * 10.) as i32), to, 0.08);
                if sung > 0. {
                    let a = Vec2::angled(PI * 1.5 + shown / 50. * PI * 0.35);
                    p.line_segment([hub + a * 30., hub + a * 64.], (width, c));
                }
            }
            let (name, note) = if sung > 0. {
                (note_name(goal.round() as i32), format!("{:+.0} cents", (sung - goal) * 100.))
            } else {
                ("–".into(), String::new())
            };
            p.text(hub, Align2::CENTER_CENTER, name, FontId::proportional(26.), self.c);
            p.text(
                hub + vec2(0., 26.),
                Align2::CENTER_CENTER,
                note,
                FontId::proportional(12.),
                sub(ui),
            );
        });
    }
    fn warp(&mut self, ui: &mut Ui) {
        use native::warp::{self, Dot, LEVELS, LINE, REACH, SOFT, STEP, TIMES};
        // What the hand holds: a point, or the line behind one.
        #[derive(Clone, Copy, PartialEq)]
        enum Grip {
            Dot(usize),
            Line(usize),
        }
        let id = ui.id().with("pen");
        let mut pen = ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0);
        let pens = [
            (SOFT, "Curve", icon::WAVE_SINE, "New points are joined by a soft curve"),
            (LINE, "Straight", icon::LINE_SEGMENT, "New points are joined by a straight line"),
            (STEP, "Chopped", icon::STAIRS, "Every point holds its height up to the next one"),
        ];
        ui.horizontal(|ui| {
            self.tabs(ui, warp::LENGTH, 150.);
            ui.add_space(10.);
            for (k, (_, name, sign, help)) in pens.iter().enumerate() {
                if ui.tab_button(pen == k, format!("{sign}  {name}")).on_hover_text(*help).clicked() {
                    pen = k;
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(id, pen));
        ui.weak("Click to add a point  ·  Drag the small ring to bend  ·  Right-click to delete");
        let cells = warp::length(self.v) as f32;
        let now = self.level();
        for (volume, title, list) in [(false, "Time", &TIMES[..]), (true, "Volume", &LEVELS[..])] {
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui| {
                ui.set_max_width(740.);
                ui.spacing_mut().item_spacing.x = 3.;
                ui.label(RichText::new(title).strong());
                ui.add_space(4.);
                for (name, look) in list {
                    let mut same = self.v.clone();
                    warp::fill(&mut same, volume, *look);
                    let on = warp::dots(&same, volume) == warp::dots(self.v, volume);
                    if ui.tab_button(on, RichText::new(*name).size(12.)).clicked() {
                        *self.v = same;
                        self.act = Act::Changed;
                    }
                }
            });
            let (all_r, b, p) = canvas(ui, 740., if volume { 130. } else { 150. });
            // Room for points at the edges.
            let r = all_r.shrink2(vec2(9., 11.));
            let max = if volume { 1. } else { REACH };
            // Time runs down: the lower the line, the older the sound.
            let (wide, high) = (r.width() / cells, r.height());
            let x_of = |x: f32| r.left() + x * wide;
            let y_of = |v: f32| r.top() + if volume { 1. - v } else { v / max } * high;
            let value_of = |y: f32| {
                let u = ((y - r.top()) / high).clamp(0., 1.);
                if volume { 1. - u } else { u * max }
            };
            let free = ui.input(|i| i.modifiers.shift);
            let snap_x = |x: f32| ((if free { x } else { (x * 2.).round() / 2. }).clamp(0., cells) * 100.).round() / 100.;
            let snap_v = |v: f32| if free { v } else if volume { (v * 20.).round() / 20. } else { (v * 2.).round() / 2. };
            let mut dots = warp::dots(self.v, volume);
            let ring = |d: &[Dot], k: usize| {
                let (a, z) = (d[k], *d.get(k + 1)?);
                let bends = a[2] != STEP && (z[1] - a[1]).abs() * high / max > 5. && (z[0] - a[0]) * wide > 24.;
                bends.then(|| pos2(x_of((a[0] + z[0]) / 2.), y_of(a[1] + (z[1] - a[1]) * warp::way(a[2], 0.5))))
            };
            let near = |d: &[Dot], m: Pos2| {
                let by = |list: Vec<(f32, Grip)>, reach: f32| list.into_iter().filter(|v| v.0 < reach).min_by(|a, b| a.0.total_cmp(&b.0)).map(|v| v.1);
                by(d.iter().enumerate().map(|(k, d)| (m.distance(pos2(x_of(d[0]), y_of(d[1]))), Grip::Dot(k))).collect(), 12.)
                    .or_else(|| by((0..d.len()).filter_map(|k| Some((m.distance(ring(d, k)?), Grip::Line(k)))).collect(), 10.))
            };
            let hold = b.id.with("hold");
            let menu = b.id.with("menu");
            let mut grip = ui.data(|d| d.get_temp::<Option<Grip>>(hold)).flatten();
            let mouse = b.interact_pointer_pos().or(b.hover_pos());
            let over = mouse.and_then(|m| near(&dots, m));
            let press = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.secondary_pressed()));
            let before = dots.clone();
            if let Some(m) = mouse.filter(|_| b.hovered() && press.0) {
                grip = over.or_else(|| {
                    if dots.len() >= warp::MOST {
                        return None;
                    }
                    let x = snap_x((m.x - r.left()) / wide);
                    let k = dots.iter().rposition(|d| d[0] <= x).unwrap_or(0).min(dots.len() - 2);
                    // Both sides of the new point go the chosen way.
                    dots[k][2] = pens[pen].0;
                    dots.insert(k + 1, [x, snap_v(value_of(m.y)), pens[pen].0]);
                    Some(Grip::Dot(k + 1))
                });
            }
            if !press.1 {
                grip = None;
            }
            if b.double_clicked() {
                if let Some(Grip::Line(k)) = over {
                    dots[k][2] = LINE;
                    grip = None;
                }
            }
            if let (Some(m), Some(g)) = (mouse, grip.filter(|_| b.dragged() || press.0)) {
                match g {
                    Grip::Dot(k) if k < dots.len() => {
                        // The ends stay at the ends, the others between their neighbours.
                        if k > 0 && k + 1 < dots.len() {
                            let x = snap_x((m.x - r.left()) / wide);
                            dots[k][0] = x.clamp(dots[k - 1][0], dots[k + 1][0]);
                        }
                        dots[k][1] = snap_v(value_of(m.y));
                    }
                    Grip::Line(k) if k + 1 < dots.len() && b.drag_delta() != Vec2::ZERO => {
                        let (a, z) = (dots[k][1], dots[k + 1][1]);
                        if a != z {
                            dots[k][2] = warp::bend((value_of(m.y) - a) / (z - a));
                        }
                    }
                    _ => (),
                }
            }
            if let Some(m) = mouse.filter(|_| b.hovered() && press.2) {
                let x = (m.x - r.left()) / wide;
                let line = dots.iter().rposition(|d| d[0] <= x).unwrap_or(0).min(dots.len() - 2);
                let spot = match over {
                    Some(Grip::Dot(k)) => {
                        if k > 0 && k + 1 < dots.len() {
                            dots.remove(k);
                        }
                        None
                    }
                    Some(Grip::Line(k)) => Some(k),
                    None => Some(line),
                };
                ui.data_mut(|d| d.insert_temp(menu, spot));
            }
            if let Some(k) = ui.data(|d| d.get_temp::<Option<usize>>(menu)).flatten().filter(|k| k + 1 < dots.len()) {
                b.context_menu(|ui| {
                    for (shape, name, sign, _) in pens {
                        if ui.key_button(format!("{sign}  {name}")).clicked() {
                            dots[k][2] = shape;
                            ui.close_menu();
                        }
                    }
                });
            }
            ui.data_mut(|d| d.insert_temp(hold, grip));
            if dots != before {
                warp::store(self.v, volume, &dots);
                self.act = Act::Changed;
            }
            let over = grip.or(mouse.filter(|_| b.hovered()).and_then(|m| near(&dots, m)));
            let b = b.on_hover_cursor(match over {
                Some(Grip::Dot(_)) => CursorIcon::Grab,
                Some(Grip::Line(_)) => CursorIcon::ResizeVertical,
                None => CursorIcon::Crosshair,
            });
            for k in 0..=cells as usize {
                let soft = if k % 16 == 0 { 40 } else if k % 4 == 0 { 26 } else { 9 };
                p.vline(x_of(k as f32), all_r.y_range(), (1., Color32::from_white_alpha(soft)));
            }
            for k in 0..=4 {
                p.hline(all_r.x_range(), y_of(max * k as f32 / 4.), (1., Color32::from_white_alpha(11)));
            }
            let mut path = vec![];
            for w in dots.windows(2) {
                let ([x, v, shape], [to, next, _]) = (w[0], w[1]);
                path.push(pos2(x_of(x), y_of(v)));
                if shape == STEP {
                    path.push(pos2(x_of(to), y_of(v)));
                } else if shape != LINE {
                    let n = (((to - x) * wide / 5.) as usize).clamp(4, 48);
                    path.extend((1..n).map(|k| k as f32 / n as f32).map(|u| pos2(x_of(x + (to - x) * u), y_of(v + (next - v) * warp::way(shape, u)))));
                }
                path.push(pos2(x_of(to), y_of(next)));
            }
            fill_under(&p, &path, y_of(0.), self.c.gamma_multiply(0.3));
            p.add(Shape::line(path, Stroke::new(2.4_f32, self.c)));
            let head = now % cells;
            let level = y_of(warp::at(self.v, volume, head));
            p.vline(x_of(head), all_r.y_range(), (1.4, Color32::from_white_alpha(120)));
            p.circle_filled(pos2(x_of(head), level), 8., self.c.gamma_multiply(0.3));
            p.circle_filled(pos2(x_of(head), level), 3.6, Color32::WHITE);
            for k in 0..dots.len() {
                if let Some(at) = ring(&dots, k) {
                    let hot = over == Some(Grip::Line(k));
                    p.circle(at, if hot { 5.5 } else { 3.6 }, crate::looks::deep(ui), (1.5, if hot { Color32::WHITE } else { self.c.gamma_multiply(0.8) }));
                }
            }
            for (k, d) in dots.iter().enumerate() {
                let (at, hot) = (pos2(x_of(d[0]), y_of(d[1])), over == Some(Grip::Dot(k)));
                let size = ui.ctx().animate_value_with_time(b.id.with(("dot", k)), if hot { 7.5 } else { 5. }, 0.08 * motion(ui.ctx()));
                p.circle(at, size, if hot { Color32::WHITE } else { self.c }, (1.6, Color32::from_black_alpha(190)));
            }
            let value = match over {
                Some(Grip::Dot(k)) => dots.get(k).map(|d| d[1]),
                _ => mouse.filter(|_| b.hovered()).map(|m| warp::at(self.v, volume, ((m.x - r.left()) / wide).clamp(0., cells - 0.01))),
            };
            if let Some(v) = value {
                let text = if volume {
                    format!("{:.0}%", v * 100.)
                } else if v < 0.01 {
                    "Now".into()
                } else {
                    format!("{v:.1} steps back")
                };
                let text = p.layout_no_wrap(text, FontId::proportional(12.), rgb(226, 230, 238));
                let at = match over.and(mouse) {
                    Some(m) => pos2((m.x + 14.).min(all_r.right() - text.size().x - 8.), (m.y - 24.).max(all_r.top() + 5.)),
                    None => all_r.right_top() + vec2(-8. - text.size().x, 7.),
                };
                p.rect_filled(Rect::from_min_size(at, text.size()).expand2(vec2(6., 3.)), 5, Color32::from_black_alpha(190));
                p.galley(at, text, Color32::WHITE);
            }
        }
        ui.add_space(6.);
        self.knob(ui, warp::SMOOTH, "Smooth", 42.);
    }
    fn tube(&mut self, ui: &mut Ui, w: f32, h: f32) {
        let (r, _, p) = canvas(ui, w, h);
        let x_of = |hz: f32| r.left() + (hz / 20.).ln() / 1000f32.ln() * r.width();
        for hz in [100., 1000., 10000.] {
            p.vline(x_of(hz), r.y_range(), (1., Color32::from_white_alpha(14)));
        }
        p.hline(r.x_range(), r.center().y, (1., Color32::from_white_alpha(24)));
        let line: Vec<_> = (0..=130)
            .map(|k| {
                let u = k as f32 / 130.;
                let db = native::tube_curve(self.v, 20. * 1000f32.powf(u), self.hz);
                pos2(
                    r.left() + u * r.width(),
                    (r.center().y - db / 20. * r.height() * 0.5).clamp(r.top(), r.bottom()),
                )
            })
            .collect();
        fill_under(&p, &line, r.center().y, self.c.gamma_multiply(0.16));
        p.add(Shape::line(line, (2.4, self.c)));
    }
    fn wave(&mut self, ui: &mut Ui, w: f32, h: f32) {
        let (r, _, p) = canvas(ui, w, h);
        let x = self.scope.read();
        let start = (1..SCOPE - 900)
            .find(|&i| x[i - 1] <= 0. && x[i] > 0.)
            .unwrap_or(0);
        p.hline(r.x_range(), r.center().y, (1., Color32::from_white_alpha(18)));
        p.add(Shape::line(
            (0..=400)
                .map(|k| {
                    pos2(
                        r.left() + k as f32 / 400. * r.width(),
                        r.center().y - x[start + k * 2].clamp(-1., 1.) * r.height() * 0.45,
                    )
                })
                .collect(),
            (2., self.c),
        ));
    }
    fn flux(&mut self, ui: &mut Ui, group: &mut String, page: &mut usize, key: &mut Option<u8>) -> Vec<(u8, u8)> {
        let mut notes = vec![];
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(196.);
                let mut groups: Vec<&str> = PRESETS.iter().map(|p| p.group).collect();
                let mut known = std::collections::HashSet::new();
                groups.retain(|g| known.insert(*g));
                ComboBox::from_id_salt("group")
                    .width(188.)
                    .selected_text(if group.is_empty() { "All sounds" } else { group.as_str() })
                    .show_ui(ui, |ui| {
                        ui.choice(group, String::new(), "All sounds");
                        for &g in &groups {
                            ui.choice(group, g.to_string(), g);
                        }
                    });
                ScrollArea::vertical()
                    .id_salt("presets")
                    .auto_shrink([false, false])
                    .max_height(286.)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.;
                        let mut last = "";
                        let place = |g: &str| groups.iter().position(|x| *x == g);
                        let mut list: Vec<_> = PRESETS.iter().enumerate().collect();
                        list.sort_by_key(|(_, p)| place(p.group));
                        for (i, preset) in list {
                            if !group.is_empty() && preset.group != group.as_str() {
                                continue;
                            }
                            if group.is_empty() && preset.group != last {
                                last = preset.group;
                                ui.add_space(5.);
                                ui.label(RichText::new(last).size(11.).color(sub(ui)));
                            }
                            let on = self.v[25] as usize == i;
                            let (r, b) = ui.allocate_exact_size(
                                vec2(ui.available_width() - 6., 26.),
                                Sense::click(),
                            );
                            let t = ui.ctx().animate_bool_with_time(b.id, on, 0.15);
                            let hot =
                                ui.ctx()
                                    .animate_bool_with_time(b.id.with(1), b.hovered(), 0.1);
                            let p = ui.painter();
                            p.rect_filled(r, 8, Color32::from_white_alpha((9. * hot) as u8));
                            p.rect_filled(r, 8, ui.visuals().text_color().gamma_multiply(0.15 * t));
                            p.vline(r.left() + 1., r.y_range().shrink(7.), (2., self.c.gamma_multiply(t)));
                            p.text(
                                r.left_center() + vec2(10. + 3. * hot, 0.),
                                Align2::LEFT_CENTER,
                                preset.name,
                                FontId::proportional(13.),
                                ui.visuals().text_color(),
                            );
                            if b.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                let volume = self.v[24];
                                *self.v = native::preset(i);
                                self.v[24] = volume.max(0.05);
                                self.act = Act::Changed;
                            }
                        }
                    });
            });
            ui.add_space(6.);
            ui.vertical(|ui| {
                let (r, _, p) = canvas(ui, 470., 84.);
                let x = self.scope.read();
                // Lock to a rising edge so the waveform stands still.
                let start = (1..SCOPE - 900)
                    .find(|&i| x[i - 1] <= 0. && x[i] > 0.)
                    .unwrap_or(0);
                p.add(Shape::line(
                    (0..=450)
                        .map(|k| {
                            pos2(
                                r.left() + k as f32 / 450. * r.width(),
                                r.center().y - (x[start + k * 2] * 1.6).clamp(-1., 1.) * 36.,
                            )
                        })
                        .collect(),
                    (2., self.c),
                ));
                ui.horizontal(|ui| {
                    for (i, name) in ["Macros", "Oscillators", "Filter & amp", "Space"]
                        .iter()
                        .enumerate()
                    {
                        ui.choice(page, i, *name);
                    }
                });
                ui.push_id(*page, |ui| match *page {
                    0 => {
                        self.knobs(
                            ui,
                            &[(9, "Cutoff"), (11, "Filter env"), (13, "Attack"), (16, "Release"), (5, "Detune")],
                            54.,
                        );
                        self.knobs(
                            ui,
                            &[(20, "Chorus"), (21, "Delay"), (22, "Reverb"), (23, "Drive"), (24, "Volume")],
                            54.,
                        );
                    }
                    1 => {
                        ui.horizontal(|ui| {
                            ui.add_sized([22., 27.], Label::new("A"));
                            self.tabs(ui, 0, 205.);
                            ui.add_sized([22., 27.], Label::new("B"));
                            self.tabs(ui, 1, 205.);
                        });
                        self.knobs(ui, &[(2, "Tune B"), (3, "Blend"), (4, "Unison"), (5, "Detune")], 48.);
                        self.knobs(ui, &[(6, "Sub"), (7, "Noise"), (8, "FM"), (17, "Vibrato")], 48.);
                    }
                    2 => {
                        self.knobs(
                            ui,
                            &[(9, "Cutoff"), (10, "Resonance"), (11, "Filter env"), (12, "Filter decay"), (19, "LFO filter")],
                            50.,
                        );
                        self.knobs(
                            ui,
                            &[(13, "Attack"), (14, "Decay"), (15, "Sustain"), (16, "Release"), (18, "LFO rate")],
                            50.,
                        );
                    }
                    _ => self.knobs(
                        ui,
                        &[(20, "Chorus"), (21, "Delay"), (22, "Reverb"), (23, "Drive"), (24, "Volume")],
                        54.,
                    ),
                });
            });
        });
        ui.add_space(8.);
        // Two and a half octaves to try sounds with the mouse.
        let (r, b, p) = canvas(ui, 680., 74.);
        let white = |n: i32| [0, 0, 1, 1, 2, 3, 3, 4, 4, 5, 5, 6][n.rem_euclid(12) as usize] + n.div_euclid(12) * 7;
        let black = |n: i32| matches!(n.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
        let w = r.width() / 18.;
        let rect = |n: i32| {
            let x = r.left() + white(n) as f32 * w;
            if black(n) {
                Rect::from_min_size(pos2(x + w * 0.7, r.top()), vec2(w * 0.6, 44.))
            } else {
                Rect::from_min_size(pos2(x + 1., r.top()), vec2(w - 2., 72.))
            }
        };
        let under = b
            .interact_pointer_pos()
            .filter(|_| b.is_pointer_button_down_on())
            .and_then(|pos| {
                (0..30)
                    .filter(|&n| rect(n).contains(pos))
                    .max_by_key(|&n| black(n))
            })
            .map(|n| (n + 48) as u8);
        if under != *key {
            if let Some(k) = key.take() {
                notes.push((k, 0));
            }
            if let Some(k) = under {
                notes.push((k, 105));
            }
            *key = under;
        }
        for dark in [false, true] {
            for n in (0..30).filter(|&n| black(n) == dark) {
                let on = *key == Some((n + 48) as u8);
                p.rect_filled(
                    rect(n),
                    3,
                    if on {
                        self.c
                    } else if dark {
                        rgb(33, 37, 44)
                    } else {
                        rgb(210, 215, 224)
                    },
                );
            }
        }
        notes
    }
}

impl Studio {
    pub fn open_panel(&mut self, track: usize, slot: usize) {
        self.fx.panels.open.retain(|p| *p != (track, slot));
        self.fx.panels.open.push((track, slot));
    }
    // Lets one effect on a track follow another track.
    pub fn set_sidechain(&mut self, i: usize, j: usize, from: Option<usize>) {
        let shared = self.p.tracks[i].inserts.iter().enumerate().any(|(k, s)| {
            let on = |kind: Kind| kind.sidechain().is_some_and(|p| kind.values(&s.data)[p] > 0.5);
            k != j && s.native().is_some_and(on)
        });
        if let Some(src) = from {
            if !self.p.route(src, i, 3) {
                self.notice =
                    Some("That track already receives sound from this one, so it cannot drive it.".into());
                return;
            }
        }
        if !shared {
            for (k, t) in self.p.tracks.iter_mut().enumerate() {
                if Some(k) != from {
                    t.routing.sends.retain(|e| e.0 != i || !e.2);
                }
            }
        }
        if let Some(slot) = self.p.tracks[i].inserts.get_mut(j) {
            if let Some((kind, p)) = slot.native().and_then(|k| Some((k, k.sidechain()?))) {
                let mut v = kind.values(&slot.data);
                v[p] = from.is_some() as u8 as f32;
                slot.data = native::encode(&v);
            }
        }
        self.changed = true;
    }
    // Connecting a sidechain is enough: a limiter or compressor there starts to follow it,
    // and stops when nothing is connected any more.
    pub fn wire_sidechain(&mut self, i: usize) {
        if i >= self.p.tracks.len() {
            return;
        }
        let keyed = (self.p.tracks.iter())
            .any(|t| t.routing.sends.iter().any(|e| e.0 == i && e.2));
        let slots = &mut self.p.tracks[i].inserts;
        let listens = |s: &crate::host::Insert| {
            let kind = s.native()?;
            Some(kind.values(&s.data)[kind.sidechain()?] > 0.5)
        };
        let set = |s: &mut crate::host::Insert, on: bool| {
            if let Some((kind, p)) = s.native().and_then(|k| Some((k, k.sidechain()?))) {
                let mut v = kind.values(&s.data);
                v[p] = on as u8 as f32;
                s.data = native::encode(&v);
            }
        };
        if !keyed {
            slots
                .iter_mut()
                .filter(|s| listens(s) == Some(true))
                .for_each(|s| set(s, false));
        } else if !slots.iter().any(|s| s.enabled && listens(s) == Some(true)) {
            // The limiter first: it leaves everything but the ducking alone.
            let limiter = |s: &crate::host::Insert| s.native() == Some(Kind::Limiter);
            let found = slots
                .iter()
                .position(|s| s.enabled && limiter(s))
                .or_else(|| slots.iter().position(|s| s.enabled && listens(s).is_some()));
            if let Some(k) = found {
                set(&mut slots[k], true);
            }
        }
    }
    pub fn native_panels(&mut self, ctx: &Context) {
        let hz = self.a.as_ref().map_or(48000, |a| a.hz) as f32;

        let bpm = self.p.bpm;
        let mut closed = vec![];
        let mut automate = None;
        let mut route = None;
        let mut keep = false;
        for (n, at) in self.fx.panels.open.clone().into_iter().enumerate() {
            let (i, j) = at;
            // Tracks that can drive a sidechain here, and the ones that already do.
            let sources: Vec<(usize, String, bool)> = self
                .p
                .tracks
                .iter()
                .enumerate()
                .filter(|(k, _)| *k != i)
                .map(|(k, t)| {
                    let on = t.routing.sends.iter().any(|e| e.0 == i && e.2);
                    (k, crate::lang::own(&t.name), on)
                })
                .collect();
            let owner = self.p.channel_mut(i).and_then(|t| {
                let name = t.name.clone();
                t.slot_mut(j).map(|s| (name, s))
            });
            let Some((name, slot, kind)) = owner.and_then(|(n, s)| s.native().map(|k| (n, s, k)))
            else {
                closed.push(at);
                continue;
            };
            let mut values = kind.values(&slot.data);
            let mut trace = self.fx.panels.traces.remove(&at).unwrap_or_default();
            let scope = slot.scope.clone();
            let mut view = View {
                v: &mut values,
                spec: kind.params(),
                c: tint(kind),
                scope: &scope,
                trace: &mut trace,
                hz,
                bpm,
                act: Act::None,
            };
            let mut open = true;
            let mut toggled = false;
            let mut played = vec![];
            let mut patch = None;
            let panels = &mut self.fx.panels;
            let mut own = std::mem::take(&mut self.prefs.sounds);
            let mut mine = false;
            crate::dialogs::Sheet::new(("native", i, j, kind.info().0), icon_of(kind), kind.info().1)
                .note(crate::lang::own(&name))
                // Several at once stay apart.
                .shift(Vec2::splat(26. * n as f32))
                .show(ctx, tint(kind), &mut open, |ui| {
                ui.horizontal(|ui| {
                    if j != SYNTH {
                        let (r, b) = ui.allocate_exact_size(vec2(34., 20.), Sense::click());
                        let t = ui.ctx().animate_bool_with_time(b.id, slot.enabled, 0.15);
                        let p = ui.painter();
                        p.rect_filled(r, 10, if ui.visuals().dark_mode { ui.visuals().widgets.inactive.bg_fill } else { rgb(27, 31, 37) });
                        p.rect_filled(r, 10, tint(kind).gamma_multiply(t));
                        p.circle_filled(
                            pos2(r.left() + 10. + 14. * t, r.center().y),
                            7.,
                            rgb(240, 243, 248),
                        );
                        if b.on_hover_text("Turn effect on or off").clicked() {
                            slot.enabled = !slot.enabled;
                            toggled = true;
                        }
                    }
                    ui.add_space(6.);
                    // A small window has no room for the description beside its presets.
                    let about = ui.painter().layout_no_wrap(
                        kind.info().2.into(),
                        TextStyle::Body.resolve(ui.style()),
                        crate::ui::sub(ui),
                    );
                    let taken = if native::starts(kind).is_empty() { 0. } else { 190. };
                    if about.size().x < ui.available_width() - taken {
                        ui.label(RichText::new(kind.info().2).color(crate::ui::sub(ui)));
                    }
                    if !native::starts(kind).is_empty() {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if view.presets(ui, kind, &mut own) {
                                mine = true;
                            }
                        });
                    }
                });
                ui.add_space(4.);
                if kind == Kind::Flux {
                    played = view.flux(ui, &mut panels.group, &mut panels.page, &mut panels.key);
                } else if kind == Kind::Vault {
                    let out = view.vault(ui, &mut panels.shelf, &slot.data, &mut panels.key);
                    (played, patch) = (out.notes, out.patch);
                } else {
                    ui.push_id("body", |ui| view.show(ui, kind));
                    if let Some(k) = kind.sidechain().filter(|_| i != usize::MAX) {
                        let on = view.v[k] > 0.5;
                        let from = sources.iter().find(|s| on && s.2);
                        ui.add_space(8.);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(icon::PLUGS_CONNECTED).size(16.).color(view.c));
                            ui.label("Sidechain from")
                                .on_hover_text("This effect then reacts to that track, for example the kick. The track keeps playing. Mute it to use it only as a trigger");
                            ComboBox::from_id_salt("sidechain")
                                .width(170.)
                                .truncate()
                                .selected_text(from.map_or("Off".into(), |s| {
                                    let more = sources.iter().filter(|s| s.2).count() - 1;
                                    if more > 0 { format!("{} + {more}", s.1) } else { s.1.clone() }
                                }))
                                .show_ui(ui, |ui| {
                                    if ui.tab_button(from.is_none(), "Off").clicked() {
                                        view.v[k] = 0.;
                                        view.act = Act::Changed;
                                        route = Some((i, j, None));
                                    }
                                    for (s, name, _) in &sources {
                                        let mine = from.is_some_and(|f| f.0 == *s);
                                        if ui.tab_button(mine, name).clicked() {
                                            route = Some((i, j, Some(*s)));
                                        }
                                    }
                                });
                        });
                        if kind == Kind::Limiter && on {
                            view.knobs(ui, &[(4, "Duck above"), (5, "Duck depth")], 50.);
                        }
                    }
                }
            });
            self.prefs.sounds = own;
            keep |= mine;
            match view.act {
                Act::Changed => {
                    slot.data = kind.pack(&values, &slot.data);
                    self.changed = true;
                }
                Act::Automate(p) => {
                    let spec = &kind.params()[p];
                    automate = Some((at, p as u32, spec.name, spec.normal(values[p])));
                }

                Act::None => {}
            }
            match patch {
                Some(Ok(patch)) => {
                    if values[native::vault::INSTRUMENT] as usize != native::vault::OWN {
                        values = kind.values(&[]);
                        values[native::vault::INSTRUMENT] = native::vault::OWN as f32;
                    }
                    let text = serde_json::to_string(&patch).unwrap_or_default();
                    slot.data = native::vault::join(&values, Some(&text));
                    self.changed = true;
                }
                Some(Err(e)) => self.notice = Some(e),
                None => {}
            }
            self.changed |= toggled;
            if let Some(a) = &self.a {
                for (key, vel) in played {
                    a.notes.force_push((key, vel, i));
                }
            }
            self.fx.panels.traces.insert(at, trace);
            if !open {
                closed.push(at);
            }
            ctx.request_repaint_after(Duration::from_millis(32));
        }
        for at in closed {
            self.fx.panels.open.retain(|p| *p != at);
            self.fx.panels.traces.remove(&at);
            // Never leave a note ringing behind a closed window.
            if at.1 == SYNTH {
                if let (Some(key), Some(a)) = (self.fx.panels.key.take(), &self.a) {
                    a.notes.force_push((key, 0, at.0));
                }
            }
        }
        if keep {
            self.persist();
        }
        if let Some((i, j, from)) = route {
            self.set_sidechain(i, j, from);
        }
        if let Some(((i, j), id, name, v)) = automate {
            self.automate_param(i, j, id, name, v);
        }
    }
}

#[cfg(feature = "png")]
impl Studio {
    // Walks through every window for screenshots. Scene n is captured as view{n * 40 + 71}.
    pub fn tour(&mut self, ctx: &Context, pass: usize) {
        if let (30, Some(clip)) = (pass, std::env::var_os("RUSTLE_TOUR_VIDEO")) {
            let bin = std::env::var_os("RUSTLE_FFMPEG").unwrap_or_default().into();
            self.video = Some(crate::video::Screen::open(bin, clip.into()));
        }
        if pass % 100 == 0 {
            eprintln!("pass {pass} at {:.3}", ctx.input(|i| i.time));
        }
        let pass = if pass < 40 { pass } else { pass + tour_from() * 40 };
        if pass < 40 || pass % 40 != 0 && pass % 40 != 30 {
            return;
        }
        let n = pass / 40 - 1;
        if pass % 40 == 30 {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            return;
        }
        if n == tour_from() {
            self.prefs.light = false;
            self.prefs.language = std::env::var("RUSTLE_TOUR_LANGUAGE").unwrap_or_default();
            self.speak(ctx);
            if let Some(dir) = std::env::var_os("RUSTLE_TOUR_FOLDER").map(PathBuf::from) {
                self.prefs.roots = vec![dir.clone(), dir.join("Loops")];
                self.import(dir.join("Drums"), 0.);
            }
        }
        self.fx.panels.open.clear();
        self.fx.adding = false;
        self.settings = false;
        self.updates = false;
        self.ready = None;
        self.notice = None;
        self.export = false;
        self.plugins = false;
        self.nav.guide = false;
        self.outcome = None;
        self.tab = 2;
        self.fx.master = false;
        self.landing = false;
        if n < 9 {
            self.p.tracks[1].inserts.clear();
            for k in native::EFFECTS {
                self.p.tracks[1].inserts.push(k.insert());
            }
            self.sel = 1;
            self.changed = true;
            self.open_panel(1, n);
        } else if n == 9 {
            let mut slot = Kind::Flux.insert();
            slot.data = native::encode(&native::preset(3));
            self.p.tracks[7].instrument = Some(slot);
            self.sel = 7;
            self.changed = true;
            self.open_panel(7, SYNTH);
        } else if n < 16 {
            self.settings = n < 15;
            self.config_tab = n - 10;
            self.updates = n == 15;
            self.ready = Some((
                "9.9.9".into(),
                Default::default(),
                "## New\n- One thing that is **new**\n- Another thing with a line that is long enough to wrap\n## Fixed\n- A bug".into(),
            ));
        } else {
            match n {
                16 => self.export = true,
                17 => {
                    self.export = true;
                    self.export_path = "C:/Music/Neon Light.mp3".into();
                    self.outcome = Some(Ok("Neon Light.mp3".into()));
                }
                18 => self.plugins = true,
                19 => self.nav.guide = true,
                20 => self.show_launch(16, false),
                21 => {
                    self.landing = false;
                    self.inspect = true
                }
                22 => {
                    self.inspect = false;
                    self.tab = 0
                }
                23 => {
                    self.tab = 0;
                    self.automate_control(0, "Volume", 0., 2., 0.4);
                }
                24 => {
                    self.tab = 1;
                    self.zoom = 6.
                }
                25 => self.notice = Some("The video has no audio track.".into()),
                26 => self.sel = 0,
                27 => {
                    self.library = true;
                    self.fx.rename = true
                }
                28 => {
                    self.fx.rename = false;
                    self.notepad = true;
                    self.notes = crate::notes::Book::parse("<!-- page: Song plan -->\n## Structure\nIntro stays quiet, the *drop* comes at bar 17.\n- Pads only\n  - no drums yet\n- Add the clap\n1. Verse\n2. Chorus\n### Finish\n- [x] Mix balance\n- [ ] Check on headphones\n> Less is more\n---\nSend to Ana\n<!-- page: Lyrics -->\nla la\n");
                }
                29 => {

                    self.prefs.light = true;
                }
                30..=39 => {
                    self.prefs.light = false;
                    self.sel = 1;
                    self.open_panel(1, n - 21);
                }
                40 => self.choose_instrument(None),
                42 => {
                    let mut v = Kind::Eq.values(&[]);
                    use native::eq;
                    v[eq::MODE] = 1.;
                    v[0] = 3.;
                    v[1] = 60.;
                    v[eq::more(0) + eq::SLOPE] = 3.;
                    v[eq::core(4) + 2] = 5.;
                    v[eq::more(4) + eq::RANGE] = -9.;
                    v[eq::core(8) + 2] = -6.;
                    v[eq::more(8) + eq::ON] = 1.;
                    self.p.tracks[1].inserts[0].data = native::encode(&v);
                    self.changed = true;
                    self.sel = 1;
                    self.open_panel(1, 0);
                }
                43 => {
                    let mut phase = 0f32;
                    let sung = (0..192000)
                        .map(|i| {
                            let s = i as f32 / 48000.;
                            let key = [57.3f32, 60.2, 62., 59.65, 64.1, 62.3, 60.45, 57.][i / 24000];
                            let bend = 0.35 * (s * 34.).sin();
                            phase += 440. * 2f32.powf((key + bend - 69.) / 12.) / 48000.;
                            let gap = ((s * 2.).fract() * 12.).min(1.) * ((1. - (s * 2.).fract()) * 9.).min(1.);
                            [((phase * TAU).sin() + 0.4 * (phase * 2. * TAU).sin()) * 0.3 * gap * (0.6 + 0.4 * (s * 9.).sin()); 2]
                        })
                        .collect();
                    self.p.tracks[1] = Track::sample("Vocal".into(), sung, 48000, self.p.bpm, 0.);
                    let t = &self.p.tracks[1];
                    self.pitch_editor = Some(crate::pitch::Pitch::new(1, &t.clips[0], t, self.p.bpm));
                }
                134 => {
                    self.pitch_editor = None;
                    self.tab = 2;
                    for (k, name) in ["cloud", "rocket", "mic", "drums", "", "vinyl", "lightning"].into_iter().enumerate() {
                        self.p.tracks[k].icon = crate::badge::find(name);
                    }
                    let gone = |name: &str| crate::host::Insert { path: format!("Z:/none/{name}.vst3").into(), name: name.into(), ..Kind::Delay.insert() };
                    self.p.tracks[2].inserts = vec![gone("Pro-Q 4"), Kind::Delay.insert()];
                    self.sel = 2;
                    self.fx.master = false;
                    self.rename_track();
                }
                130..=133 => {
                    self.pitch_editor = None;
                    self.co_pretend(n - 130);
                    if n == 130 {
                        let text = format!("Save the changes to \"{}\" before closing it?", self.p.title);
                        self.ask(text, "Save", Some("Don't save"), crate::question::Then::Close);
                    } else {
                        self.question = None;
                    }
                }
                44 => {
                    self.pitch_editor = None;
                    let t = &mut self.p.tracks[1];
                    t.inserts.push(Kind::Warp.insert());
                    let k = t.inserts.len() - 1;
                    let mut v = Kind::Warp.values(&[]);
                    use native::warp;
                    warp::fill(&mut v, false, warp::TIMES[7].1);
                    warp::fill(&mut v, true, warp::LEVELS[1].1);
                    t.inserts[k].data = native::encode(&v);
                    self.changed = true;
                    self.sel = 1;
                    self.open_panel(1, k);
                }
                49..=52 => {
                    self.inspect = false;
                    self.fx.panels.open.clear();
                    self.settings = true;
                    self.config_tab = 4;
                    self.prefs.wear([4, 10, 12, 6][n - 49]);
                }
                53 => {
                    self.settings = false;
                    self.prefs.wear(5);
                    let t = &mut self.p.tracks[0];
                    t.inserts = vec![Kind::Limiter.insert()];
                    let kick = self.p.tracks.iter().position(|t| t.sound == Sound::Kick);
                    self.set_sidechain(0, 0, kick.or(Some(2)));
                    self.seek(64.);
                    self.open_panel(0, 0);
                }
                54 => {
                    self.fx.panels.open.clear();
                    self.prefs.wear(13);
                    self.show_launch(16, false);
                }
                90..=108 => {
                    // The first screen: many, one and no projects, then in every theme and
                    // at last in the smallest window.
                    self.fx.panels.open.clear();
                    self.status = "Ready".into();
                    self.prefs.wear(if n < 94 { 0 } else { (n - 93) % 15 });
                    let count = match n {
                        91 => 1,
                        92 => 0,
                        _ => 16,
                    };
                    self.show_launch(count, n == 93 || n < 108 && n % 5 == 0);
                    if n == 108 {
                        ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
                        ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(888., 600.)));
                    }
                }
                56..=62 => {
                    self.landing = false;
                    self.sel = 3;
                    let (kind, k) = [
                        (Kind::Reverb, 3),
                        (Kind::Reverb, 0),
                        (Kind::Reverb, 6),
                        (Kind::Delay, 0),
                        (Kind::Delay, 2),
                        (Kind::Delay, 4),
                        (Kind::Delay, 5),
                    ][n - 56];
                    let mut v = kind.values(&[]);
                    for (i, x) in native::starts(kind)[k].1 {
                        v[*i] = *x;
                    }
                    let mut slot = kind.insert();
                    slot.data = native::encode(&v);
                    self.p.tracks[3].inserts = vec![slot];
                    self.changed = true;
                    self.fx.panels.open.clear();
                    self.seek(64.);
                    self.open_panel(3, 0);
                }
                63 | 64 => {
                    self.fx.panels.open.clear();
                    self.landing = false;
                    self.plugins = true;
                    let side = if n == 63 { 0usize } else { 2 };
                    ctx.data_mut(|d| d.insert_temp(Id::new("picker side"), side));
                }
                65..=69 => {
                    self.plugins = false;
                    let i = self.p.tracks.len();
                    let made = if n == 69 { 18 } else { [0, 8, 2, 5][n - 65] };
                    self.add_generator(Sound::Keys, 0, "Vault", None);
                    if let Some(slot) = &mut self.p.tracks[i].instrument {
                        slot.data = native::encode(&native::vault::ready(made));
                    }
                    self.fx.panels.open.retain(|o| o.0 == i);
                    self.fx.panels.shelf.page = if n == 69 { 0 } else { n - 65 };
                }
                70 => {
                    self.fx.panels.open.clear();
                    self.fx.adding = true;
                }
                71..=73 => {
                    self.fx.adding = false;
                    if n == 71 {
                        (self.changed, self.dirty) = (false, false);
                        self.replace(crate::demo::song(), None);
                    }
                    self.tab = n - 71;
                    self.seek(40. * 16.);
                }
                55 => {
                    self.prefs.wear(0);
                    self.prefs.recent.clear();
                    self.landing = true;
                }
                48 => {
                    self.fx.panels.open.clear();
                    self.sel = 1;
                    self.clip = Some(0);
                    self.inspect = true;
                }
                47 => {
                    self.settings = false;
                    self.sel = 1;
                    let t = &mut self.p.tracks[1];
                    t.inserts.clear();
                    let mut slot = Kind::Tune.insert();
                    let mut v = Kind::Tune.values(&[]);
                    (v[0], v[1], v[2]) = (9., 2., 25.);
                    slot.data = native::encode(&v);
                    t.inserts.push(slot);
                    self.changed = true;
                    self.seek(0.);
                    self.open_panel(1, 0);
                }
                46 => {
                    self.fx.panels.open.clear();
                    self.settings = true;
                    self.config_tab = 5;
                }
                45 => {
                    self.tab = 2;
                    self.library = true;
                }
                41 => {
                    self.sel = 7;
                    self.tab = 1;
                }
                80..=95 => crate::backdrop::scene(self, n - 80, ctx),
                120..=130 => {
                    if n == 120 || pass == tour_from() * 40 + 40 {
                        (self.changed, self.dirty) = (false, false);
                        self.replace(crate::demo::song(), None);
                    }
                    let kinds = &native::EFFECTS[20..];
                    let (kind, k) = kinds.get(n - 120).map_or((Kind::Eq, n.saturating_sub(129)), |k| (*k, 1));
                    let i = self.p.tracks.iter().position(|t| t.name.contains("Drum") || t.sound == Sound::Kick).unwrap_or(0);
                    let mut slot = kind.insert();
                    let mut v = kind.values(&[]);
                    native::apply(kind, &mut v, native::starts(kind)[k].1);
                    slot.data = native::encode(&v);
                    self.p.tracks[i].inserts = vec![slot];
                    self.sel = i;
                    self.changed = true;
                    self.seek(40. * 16.);
                    if !self.playing() {
                        self.play();
                    }
                    self.open_panel(i, 0);
                }
                150..=155 => {
                    self.up = None;
                    self.p = crate::demo::song();
                    self.select(0);
                    (self.tab, self.zoom, self.grid) = (2, 2., 4.);
                    self.nav.knife = None;
                    self.hold = None;
                    let on: Vec<usize> = (0..self.p.tracks.len()).filter(|i| !self.p.tracks[*i].clips.is_empty()).collect();
                    match n {
                        150 | 151 => {
                            self.tool = 1;
                            let c = &self.p.tracks[on[0]].clips[0];
                            let (a, b) = (c.at + c.len * 0.25, c.at + c.len * 0.6);
                            self.hold = Some(crate::knife::Mark { clip: (on[0], 0), from: a, to: (n == 151).then_some(b) });
                            self.tab = if n == 151 { 1 } else { 2 };
                        }
                        152 => {
                            self.tool = 0;
                            self.nav.selected = [(on[0], 0), (on[1], 0), (on[2], 0)].into();
                        }
                        153 => {
                            self.nav.selected = [(on[0], 0), (on[1], 0), (on[2], 0)].into();
                            self.consolidate(false);
                        }
                        154 => {
                            let i = self.p.tracks.iter().position(|t| !t.inserts.is_empty()).unwrap_or(0);
                            self.select(i);
                            self.automate_param(i, 0, crate::automation::MIX, "Mix", 0.6);
                        }
                        _ => {
                            self.nav.auto = None;
                            self.tab = 1;
                            self.select(8);
                        }
                    }
                }
                156 | 157 => {
                    self.p = crate::demo::song();
                    self.nav.auto = None;
                    self.ideas.open = false;
                    self.tab = if n == 156 && std::env::var_os("RUSTLE_STYLES").is_none() { 1 } else { 2 };
                    self.select(8);
                    if n == 156 {
                        self.open_ideas();
                    } else {
                        self.bus_track();
                        self.p.route(0, self.p.tracks.len() - 1, 2);
                    }
                }
                158 => self.open_auto(0),
                159 => {
                    self.auto = Default::default();
                    let i = self.p.tracks.len();
                    self.add_generator(Sound::Keys, 0, "Vault", None);
                    if let Some(slot) = &mut self.p.tracks[i].instrument {
                        let kit = native::shelf::SHELF.iter().position(|m| m.name == "Dembow Kit").unwrap();
                        slot.data = native::encode(&native::vault::ready(kit));
                    }
                    self.fx.panels.open.retain(|o| o.0 == i);
                    self.fx.panels.shelf.page = 0;
                }
                160 => {
                    self.show_launch(9, true);
                    (self.dirty, self.changed) = (false, false);
                    self.close_project();
                }
                140 => self.up = Some(std::sync::mpsc::channel().1),
                141 => {
                    self.updates = true;
                    self.ready = None;
                    self.up = None;
                    self.upmsg = "You have the latest version.".into();
                    *update::NOTES.lock().unwrap() = "**New**\n- One\n**Fixed**\n- Two".into();
                }
                131 | 132 => {
                    self.sel = if n == 131 { 0 } else { 3 };
                    self.clip = Some(0);
                    self.inspect_track(self.sel);
                }
                133 | 134 => {
                    self.inspect = false;
                    let (text, new) = if n == 133 { ("Ready", false) } else { ("New project", true) };
                    let come = crate::launch::Arrive::new(&self.p, "Paper Lanterns".into(), text, new);
                    self.arrive = Some(come.at(if new { -0.4 } else { -0.62 }));
                }
                135 => {
                    self.show_launch(16, false);
                    self.opening_name = "Paper Lanterns".into();
                    self.status = "3/5   ·   FabFilter Pro-Q 3".into();
                }
                136 => {
                    self.status = "Ready".into();
                    self.landing = false;
                    self.p = crate::demo::song();
                    self.select(8);
                    self.tab = 1;
                }
                110 => {
                    self.landing = false;
                    self.open_ideas();
                }
                111 => self.open_auto(0),
                112 => {
                    self.prefs.skin.source = crate::backdrop::SCENE;
                    self.prefs.skin.scene = 1;
                }
                _ => ctx.send_viewport_cmd(ViewportCommand::Close),
            }
        }
    }
}

#[test]
fn a_sidechain_leaves_the_sound_alone_and_works_muted() {
    let mut s = Studio::new(None);
    s.a = None;
    s.p.tracks = vec![Track::new(Sound::Kick, 0), Track::new(Sound::Keys, 1)];
    for t in &mut s.p.tracks {
        t.used = true;
        t.clips = vec![Clip::new(0., 16., 0)];
    }
    s.p.tracks[0].patterns[0] = vec![Note::new(8., 36)];
    let mut n = Note::new(0., 60);
    n.len = 16.;
    s.p.tracks[1].patterns[0] = vec![n];
    s.p.tracks[1].inserts = vec![Kind::Limiter.insert()];
    let peaks = |p: &Project| {
        let mut e = crate::engine::Engine::new(p, 48000);
        let at = (8.4 * 15. / p.bpm * 48000.) as u64;
        for f in 0..at {
            e.frame(f, false);
        }
        (e.lane_peak(0), e.lane_peak(1));
        let mut out = 0f32;
        for f in at..at + 1500 {
            out = out.max(e.frame(f, false)[0].abs());
        }
        [e.lane_peak(0), e.lane_peak(1), out]
    };
    let free = peaks(&s.p);
    // A copy and a sidechain to the same track live side by side.
    assert!(s.p.route(0, 1, 2) && s.p.route(0, 1, 3));
    assert_eq!(s.p.tracks[0].routing.sends, [(1, 0.5, false), (1, 1., true)]);
    s.p.tracks[0].routing.sends.remove(0);
    // Connecting in the mixer is enough for the limiter to follow.
    s.wire_sidechain(1);
    let on = |s: &Studio| Kind::Limiter.values(&s.p.tracks[1].inserts[0].data)[3] > 0.5;
    assert!(on(&s));
    let keyed = peaks(&s.p);
    assert!((keyed[0] - free[0]).abs() < 1e-4, "the kick still plays {free:?} {keyed:?}");
    assert!(keyed[1] < free[1] * 0.5, "{free:?} {keyed:?}");
    // Muted, the kick is only a trigger.
    s.p.tracks[0].mute = true;
    let ghost = peaks(&s.p);
    assert!(ghost[0] == 0. && (ghost[1] - keyed[1]).abs() < 1e-3, "{ghost:?} {keyed:?}");
    assert!(ghost[2] < free[1] * 0.5, "nothing of the kick is heard {ghost:?}");
    // The same while the other track is soloed.
    s.p.tracks[0].mute = false;
    s.p.tracks[1].solo = true;
    let solo = peaks(&s.p);
    assert!(solo[0] == 0. && (solo[1] - keyed[1]).abs() < 1e-3);
    s.p.tracks[1].solo = false;
    // Latency elsewhere in the song does not make the ducking late.
    let mut late = Track::new(Sound::Hat, 2);
    late.inserts = vec![Kind::Tune.insert(), Kind::Tune.insert(), Kind::Tune.insert()];
    s.p.tracks.push(late);
    let first = |p: &Project| {
        let mut e = crate::engine::Engine::new(p, 48000);
        let hit = (8. * 15. / p.bpm * 48000.) as u64;
        // Everything comes out later by the same amount; the ducking has to stay in place.
        let lag = p.tracks.iter().flat_map(|t| &t.inserts).map(|s| s.lag(48000)).max().unwrap_or(0);
        let lag = if p.tracks.len() > 2 { lag * 3 } else { lag } as u64;
        for f in 0..hit + lag - 2400 {
            e.frame(f, false);
        }
        let before = (hit + lag - 2400..hit + lag - 480).map(|f| e.frame(f, false)[0].abs()).fold(0f32, f32::max);
        let after = (hit + lag - 480..hit + lag + 2400).map(|f| e.frame(f, false)[0].abs()).collect::<Vec<_>>();
        let tail = after[960..].iter().copied().fold(0f32, f32::max);
        (before, tail)
    };
    s.p.tracks[0].mute = true;
    let (before, tail) = first(&s.p);
    assert!(tail < before * 0.5, "{before} {tail}");
    // Taking the cable away switches the limiter back.
    s.p.route(0, 1, 0);
    s.wire_sidechain(1);
    assert!(!on(&s));
}

#[test]
fn the_key_is_guessed_from_the_voice() {
    let mut sung = [0.; 12];
    assert!(guess_key(&sung).is_none());
    // A song in A minor: mostly A, C, E, with the rest of the scale around them.
    for (n, v) in [(9, 90.), (0, 60.), (4, 70.), (2, 25.), (7, 20.), (11, 15.), (5, 15.)] {
        sung[n] = v;
    }
    assert_eq!(guess_key(&sung), Some((9, true)));
    assert_eq!(note_name(69), "A4");
}

#[test]
fn spectrum_finds_a_tone() {
    let x: Vec<f32> = (0..SCOPE)
        .map(|i| (TAU * 100. * i as f32 / SCOPE as f32).sin())
        .collect();
    let s = spectrum(&x);
    let top = (0..s.len()).max_by(|a, b| s[*a].total_cmp(&s[*b])).unwrap();
    assert_eq!(top, 100);
    assert!(s[top].abs() < 0.1 && s[400] < -80.);
}

#[test]
fn a_kick_ducks_through_the_limiter_and_the_compressor() {
    for (kind, set) in [
        (Kind::Limiter, vec![(4, -30f32), (5, 18.)]),
        (Kind::Compressor, vec![(0, -30.), (1, 8.), (2, 1.)]),
    ] {
        let mut s = Studio::new(None);
        s.a = None;
        s.p.tracks = vec![Track::new(Sound::Kick, 0), Track::new(Sound::Keys, 1)];
        for t in &mut s.p.tracks {
            t.used = true;
            t.clips = vec![Clip::new(0., 16., 0)];
        }
        s.p.tracks[0].patterns[0] = vec![Note::new(8., 36)];
        let mut n = Note::new(0., 60);
        n.len = 16.;
        s.p.tracks[1].patterns[0] = vec![n];
        let mut slot = kind.insert();
        let mut v = kind.values(&[]);
        for (i, x) in set {
            v[i] = x;
        }
        slot.data = native::encode(&v);
        s.p.tracks[1].inserts = vec![slot];
        // Peak of the second track alone, right after the kick starts.
        let peak = |s: &Studio| {
            let mut e = crate::engine::Engine::new(&s.p, 48000);
            let at = (8.4 * 15. / s.p.bpm * 48000.) as u64;
            for f in 0..at {
                e.frame(f, false);
            }
            e.lane_peak(1);
            for f in at..at + 1500 {
                e.frame(f, false);
            }
            e.lane_peak(1)
        };
        let free = peak(&s);
        s.set_sidechain(1, 0, Some(0));
        assert_eq!(s.p.tracks[0].routing.sends, [(1, 1., true)]);
        let ducked = peak(&s);
        assert!(ducked < free * 0.5, "{kind:?} {free} {ducked}");
        // The other way round would be a loop.
        s.p.tracks[0].inserts = vec![Kind::Limiter.insert()];
        s.set_sidechain(0, 0, Some(1));
        assert!(s.notice.take().is_some() && s.p.tracks[1].routing.sends.is_empty());
        s.p.tracks[0].inserts.clear();
        s.set_sidechain(1, 0, None);
        assert!(s.p.tracks[0].routing.sends.is_empty());
        assert!((peak(&s) - free).abs() < 1e-4);
    }
}
