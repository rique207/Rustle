// Editors for the built-in effects and the Flux synthesizer, plus the shared pop animation.
use super::*;
use crate::native::{self, Kind, Param, Scale, PRESETS, SCOPE};
use crate::ui::{rgb, sub, StudioButton as _, PAL};
use egui::*;
use egui_phosphor::regular as icon;
use std::collections::HashMap;
use std::f32::consts::TAU;

// Slot index used for a track's instrument.
pub use crate::automation::SYNTH;
#[derive(Default)]
pub struct Panels {
    pub open: Vec<(usize, usize)>,
    traces: HashMap<(usize, usize), Vec<f32>>,
    group: String,
    page: usize,
    key: Option<u8>,
}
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
    }]
}

// Windows, menus and popups grow into place. One pass covers all of them, so new
// dialogs are animated without extra code.
pub fn pop(ctx: &Context) {
    let now = ctx.input(|i| i.time);
    let frame = ctx.cumulative_pass_nr();
    let id = Id::new("pop-in");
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
        let u = ((now - *start) / 0.18).clamp(0., 1.) as f32;
        let ease = 1. - (1. - u).powi(3);
        let menu = layer.order == Order::Foreground;
        let scale = if u >= 1. {
            1.
        } else if menu {
            0.96 + 0.04 * ease
        } else {
            0.92 + 0.08 * ease
        };
        let pivot = if menu {
            rect.left_top()
        } else {
            rect.center()
        };
        ctx.set_transform_layer(
            layer,
            emath::TSTransform::new(pivot.to_vec2() * (1. - scale), scale),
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
    p.rect_filled(r, 7, rgb(18, 21, 26));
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
        ui.horizontal(|ui| {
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
                p.rect_filled(r, 5, rgb(27, 31, 37));
                p.rect_filled(r, 5, self.c.gamma_multiply(t));
                if b.hovered() && !on {
                    p.rect_filled(r, 5, Color32::from_white_alpha(9));
                }
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    *name,
                    FontId::proportional(12.),
                    if t > 0.5 {
                        rgb(20, 22, 26)
                    } else {
                        ui.visuals().text_color()
                    },
                );
                if b.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.v[i] = k as f32;
                    self.act = Act::Changed;
                }
            }
        });
    }

    fn eq(&mut self, ui: &mut Ui) {
        let (r, b, p) = canvas(ui, 640., 250.);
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
                sub(ui).gamma_multiply(0.75),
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
                sub(ui).gamma_multiply(0.75),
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
        let curve: Vec<_> = (0..=240)
            .map(|k| {
                let x = r.left() + k as f32 / 240. * r.width();
                pos2(
                    x,
                    y_of(native::eq_curve(self.v, hz_of(x), self.hz)).clamp(r.top(), r.bottom()),
                )
            })
            .collect();
        fill_under(&p, &curve, y_of(0.), self.c.gamma_multiply(0.10));
        p.add(Shape::line(curve, (2.2, self.c)));
        let id = b.id.with("band");
        let mut band = ui
            .data(|d| d.get_temp::<usize>(id))
            .unwrap_or(3)
            .min(6);
        let node = |v: &[f32], i: usize| {
            let cut = v[i * 4] >= 3.;
            pos2(
                x_of(v[i * 4 + 1]),
                y_of(if cut { 0. } else { v[i * 4 + 2] }),
            )
        };
        if let Some(pos) = b.hover_pos().or(b.interact_pointer_pos()) {
            let near = (0..7)
                .min_by(|a, z| {
                    node(self.v, *a)
                        .distance(pos)
                        .total_cmp(&node(self.v, *z).distance(pos))
                })
                .unwrap();
            let close = node(self.v, near).distance(pos) < 22.;
            if ui.input(|i| i.pointer.any_pressed()) && close {
                band = near;
            }
            if b.dragged() {
                self.v[band * 4 + 1] = self.spec[band * 4 + 1].value(
                    self.spec[band * 4 + 1].normal(hz_of(pos.x)),
                );
                if self.v[band * 4] < 3. {
                    let db = (r.center().y - pos.y) / (r.height() * 0.5) * 20.;
                    self.v[band * 4 + 2] =
                        if db.abs() < 0.35 { 0. } else { db.clamp(-18., 18.) };
                }
                self.act = Act::Changed;
            }
            if b.double_clicked() && close {
                self.v[band * 4 + 2] = 0.;
                self.act = Act::Changed;
            }
            let (_, wheel) = crate::navigation::wheel(ui);
            if wheel != 0. {
                let q = &mut self.v[band * 4 + 3];
                *q = (*q * 1.15f32.powf(wheel)).clamp(0.2, 12.);
                self.act = Act::Changed;
            }
        }
        for i in 0..7 {
            let at = node(self.v, i).clamp(r.min + vec2(9., 9.), r.max - vec2(9., 9.));
            let c = PAL[[7, 0, 2, 6, 4, 3, 5][i]];
            let t = ui
                .ctx()
                .animate_bool_with_time(id.with(i), band == i, 0.14);
            p.circle_filled(at, 15. * t, c.gamma_multiply(0.22));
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
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(196.);
                ui.add_space(12.);
                ui.label(RichText::new(format!("Band {}", band + 1)).size(16.).strong());
                self.pick(ui, band * 4);
                ui.weak("Drag a point   ·   Wheel for Q");
            });
            self.knob(ui, band * 4 + 1, "Frequency", 42.);
            self.knob(ui, band * 4 + 2, "Gain", 42.);
            self.knob(ui, band * 4 + 3, "Q", 42.);
            ui.add_space(24.);
            self.knob(ui, 28, "Output", 42.);
        });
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
            Kind::Tune => {
                let (r, b, p) = canvas(ui, 430., 96.);
                let scale = self.v[1] as usize;
                let key = self.v[0] as i32;
                // The scope level carries the detected note for this effect.
                let heard = self.level();
                let whites = [0, 2, 4, 5, 7, 9, 11];
                let w = (r.width() - 12.) / 7.;
                let paint = |rect: Rect, n: i32, black: bool| {
                    let on = native::nearest(60. + n as f32, key, scale) == 60. + n as f32;
                    let live = heard > 0. && (heard.round() as i32).rem_euclid(12) == n;
                    let base = if black {
                        rgb(38, 42, 50)
                    } else {
                        rgb(206, 211, 220)
                    };
                    p.rect_filled(
                        rect,
                        3,
                        if live {
                            self.c
                        } else if on {
                            base
                        } else {
                            base.gamma_multiply(0.35)
                        },
                    );
                    if on {
                        p.circle_filled(rect.center_bottom() - vec2(0., 9.), 3., self.c);
                    }
                };
                for (i, n) in whites.into_iter().enumerate() {
                    paint(
                        Rect::from_min_size(
                            r.min + vec2(6. + i as f32 * w, 6.),
                            vec2(w - 2., 84.),
                        ),
                        n,
                        false,
                    );
                }
                for (i, n) in [(1, 1), (2, 3), (4, 6), (5, 8), (6, 10)] {
                    paint(
                        Rect::from_min_size(
                            r.min + vec2(6. + i as f32 * w - w * 0.3, 6.),
                            vec2(w * 0.6, 50.),
                        ),
                        n,
                        true,
                    );
                }
                b.on_hover_text("Highlighted keys are the notes your voice can land on");
                ui.add_space(6.);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(150.);
                        ui.add_space(8.);
                        ui.horizontal(|ui| {
                            ui.add_sized([38., 22.], Label::new("Key"));
                            self.pick(ui, 0);
                        });
                        ui.horizontal(|ui| {
                            ui.add_sized([38., 22.], Label::new("Scale"));
                            self.pick(ui, 1);
                        });
                    });
                    self.knobs(ui, &[(2, "Retune"), (3, "Amount"), (4, "Shift")], 50.);
                });
            }
            Kind::Delay => {
                let (r, _, p) = canvas(ui, 480., 112.);
                let gap = [
                    0.5, 1., 1.333, 1.5, 2., 2.667, 3., 4., 6., 8., 16.,
                ][self.v[0] as usize];
                let span = (gap * 7.5f32).max(16.);
                let x = |s: f32| r.left() + 14. + s / span * (r.width() - 24.);
                for k in 0..=(span / 4.) as usize {
                    p.vline(
                        x(k as f32 * 4.),
                        r.y_range(),
                        (1., Color32::from_white_alpha(12)),
                    );
                }
                p.hline(r.x_range(), r.center().y, (1., Color32::from_white_alpha(20)));
                let beat = (time * self.bpm / 15.) % (gap * 8.);
                for k in 0..14 {
                    let level = if k == 0 {
                        1.
                    } else {
                        self.v[6].sqrt() * self.v[1].powi(k - 1)
                    };
                    let at = k as f32 * gap;
                    if at > span || level < 0.02 {
                        break;
                    }
                    let lit = (1. - (beat - at).abs() * 1.5).clamp(0., 1.);
                    let h = level * r.height() * 0.42;
                    let c = if k == 0 { rgb(236, 240, 246) } else { self.c };
                    let c = c.gamma_multiply(0.6 + 0.4 * lit);
                    let pong = self.v[2] > 0.5 && k > 0;
                    let (up, down) = (!pong || k % 2 == 1, !pong || k % 2 == 0);
                    let y = r.center().y;
                    p.rect_filled(
                        Rect::from_min_max(
                            pos2(x(at) - 3., if up { y - h } else { y }),
                            pos2(x(at) + 3., if down { y + h } else { y }),
                        ),
                        3,
                        c,
                    );
                }
                ui.add_space(6.);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(104.);
                        ui.add_space(10.);
                        self.pick(ui, 0);
                        self.pick(ui, 2);
                    });
                    self.knobs(
                        ui,
                        &[
                            (1, "Feedback"),
                            (3, "Low cut"),
                            (4, "High cut"),
                            (5, "Wobble"),
                            (6, "Mix"),
                        ],
                        42.,
                    );
                });
            }
            Kind::Reverb => {
                let (r, _, p) = canvas(ui, 540., 118.);
                let decay = self.v[1];
                let span = 6f32;
                let lines = 90;
                let level = self.scope.read()[SCOPE - 1024..]
                    .iter()
                    .fold(0f32, |m, v| m.max(v.abs()));
                let start = self.v[2] / 1000.;
                for k in 0..lines {
                    let s = k as f32 / lines as f32 * span;
                    let x = r.left() + 10. + k as f32 / lines as f32 * (r.width() - 16.);
                    let env = if s < start {
                        0.
                    } else {
                        10f32.powf(-3. * (s - start) / decay * 0.6)
                    };
                    let grain = 0.7 + 0.3 * (k as f32 * 12.9898).sin();
                    let breathe = 1. + level * 0.35 * (time * 5. - k as f32 * 0.25).sin();
                    let h = env * grain * breathe * self.v[0].sqrt() * r.height() * 0.44;
                    p.vline(
                        x,
                        r.center().y - h..=r.center().y + h.max(0.5),
                        (3., self.c.gamma_multiply(0.35 + 0.65 * env)),
                    );
                }
                ui.add_space(6.);
                self.knobs(
                    ui,
                    &[
                        (0, "Size"),
                        (1, "Decay"),
                        (2, "Pre-delay"),
                        (3, "Damping"),
                        (4, "Low cut"),
                        (5, "Width"),
                        (6, "Mix"),
                    ],
                    44.,
                );
            }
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
            Kind::Flux => {}
        }
    }
    fn flux(&mut self, ui: &mut Ui, group: &mut String, page: &mut usize, key: &mut Option<u8>) -> Vec<(u8, u8)> {
        let mut notes = vec![];
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(196.);
                let mut groups: Vec<&str> = PRESETS.iter().map(|p| p.group).collect();
                groups.dedup();
                ComboBox::from_id_salt("group")
                    .width(188.)
                    .selected_text(if group.is_empty() { "All sounds" } else { group.as_str() })
                    .show_ui(ui, |ui| {
                        ui.choice(group, String::new(), "All sounds");
                        for g in groups {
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
                        for (i, preset) in PRESETS.iter().enumerate() {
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
                            p.rect_filled(r, 5, Color32::from_white_alpha((9. * hot) as u8));
                            p.rect_filled(r, 5, self.c.gamma_multiply(t * 0.95));
                            p.text(
                                r.left_center() + vec2(10. + 3. * hot, 0.),
                                Align2::LEFT_CENTER,
                                preset.name,
                                FontId::proportional(13.),
                                if t > 0.5 {
                                    rgb(20, 22, 26)
                                } else {
                                    ui.visuals().text_color()
                                },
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
    pub fn native_panels(&mut self, ctx: &Context) {
        let hz = self.a.as_ref().map_or(48000, |a| a.hz) as f32;

        let bpm = self.p.bpm;
        let mut closed = vec![];
        let mut automate = None;
        for (n, at) in self.fx.panels.open.clone().into_iter().enumerate() {
            let (i, j) = at;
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
            let panels = &mut self.fx.panels;
            crate::dialogs::Sheet::new(("native", i, j), icon_of(kind), kind.info().1)
                .note(&name)
                .at(ctx.screen_rect().center() - vec2(300. - 26. * n as f32, 250. - 26. * n as f32))
                .show(ctx, tint(kind), &mut open, |ui| {
                ui.horizontal(|ui| {
                    if j != SYNTH {
                        let (r, b) = ui.allocate_exact_size(vec2(34., 20.), Sense::click());
                        let t = ui.ctx().animate_bool_with_time(b.id, slot.enabled, 0.15);
                        let p = ui.painter();
                        p.rect_filled(r, 10, rgb(27, 31, 37));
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
                    ui.weak(kind.info().2);
                });
                ui.add_space(4.);
                if kind == Kind::Flux {
                    played = view.flux(ui, &mut panels.group, &mut panels.page, &mut panels.key);
                } else {
                    ui.push_id("body", |ui| view.show(ui, kind));
                }
            });
            match view.act {
                Act::Changed => {
                    slot.data = native::encode(&values);
                    self.changed = true;
                }
                Act::Automate(p) => {
                    let spec = &kind.params()[p];
                    automate = Some((at, p as u32, spec.name, spec.normal(values[p])));
                }

                Act::None => {}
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
        if let Some(((i, j), id, name, v)) = automate {
            self.automate_param(i, j, id, name, v);
        }
    }
}

#[cfg(feature = "png")]
impl Studio {
    // Walks through every window for screenshots. Scene n is captured as view{n * 40 + 71}.
    pub fn tour(&mut self, ctx: &Context, pass: usize) {
        if (1160..1200).contains(&pass) {
            let ac = self.accent();
            Window::new("notes-view")
                .title_bar(false)
                .fixed_size([780., 560.])
                .show(ctx, |ui| self.notes.show(ui, ac, "0:42"));
        }
        if pass < 40 || pass % 40 != 0 && pass % 40 != 30 {
            return;
        }
        let n = pass / 40 - 1;
        if pass % 40 == 30 {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            return;
        }
        if n == 0 {
            self.prefs.light = false;
            if let Some(dir) = std::env::var_os("RUSTLE_TOUR_FOLDER").map(PathBuf::from) {
                self.prefs.roots = vec![dir.clone(), dir.join("Loops")];
                self.import(dir.join("Drums"), 0.);
            }
        }
        self.fx.panels.open.clear();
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
                20 => self.landing = true,
                21 => self.inspect = true,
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
                    self.notes = crate::notes::Book::parse("<!-- page: Song plan -->\n## Structure\nIntro stays quiet, the *drop* comes at bar 17.\n- Pads only\n  - no drums yet\n- Add the clap\n1. Verse\n2. Chorus\n### Finish\n- [x] Mix balance\n- [ ] Check on headphones\n> Less is more\n---\nSend to Ana\n<!-- page: Lyrics -->\nla la\n");
                }
                29 => {

                    self.prefs.light = true;
                }
                _ => ctx.send_viewport_cmd(ViewportCommand::Close),
            }
        }
    }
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
