// Windows of the effects that move or shape the sound.
use super::*;
use crate::native::{motion, shape};

const WIDE: f32 = 640.;
const INK: Color32 = rgb(226, 230, 238);

impl View<'_> {
    pub(super) fn moving(&mut self, ui: &mut Ui, kind: Kind) {
        match kind {
            Kind::Flanger => self.flanger(ui),
            Kind::Orbit => self.orbit(ui),
            Kind::Filter => self.filter(ui),
            Kind::Sway => self.sway(ui),
            Kind::Shift => self.shift(ui),
            Kind::Multi => self.multi(ui),
            Kind::Drive => self.drive(ui),
            Kind::Punch => self.punch(ui),
            _ => self.robot(ui),
        }
    }
    // Rows of knobs in the middle of the window.
    fn middle(&mut self, ui: &mut Ui, list: &[(usize, &str)], size: f32) {
        ui.horizontal(|ui| {
            let used = list.len() as f32 * (size + 34.) - 4.;
            ui.add_space(((WIDE - used) / 2.).max(0.));
            self.knobs(ui, list, size);
        });
    }
    // Free or locked to the song, and how fast in either case.
    fn clock(&mut self, ui: &mut Ui, sync: usize, rate: usize, length: usize, size: f32) {
        ui.vertical(|ui| {
            let w = size + 30.;
            ui.set_width(w.max(104.));
            let beat = self.v[sync] > 0.5;
            ui.horizontal(|ui| {
                ui.add_space((w.max(104.) - w) / 2.);
                self.knob(ui, if beat { length } else { rate }, if beat { "Length" } else { "Rate" }, size);
            });
            self.tabs(ui, sync, w.max(104.));
        });
    }
    fn hertz(&self, p: &Painter, r: Rect) {
        for hz in [50., 100., 200., 500., 1000., 2000., 5000., 10000.] {
            let x = r.left() + (hz / 20f32).ln() / 1000f32.ln() * r.width();
            p.vline(x, r.y_range(), (1., Color32::from_white_alpha(10)));
            let text = if hz >= 1000. { format!("{}k", hz / 1000.) } else { format!("{hz}") };
            p.text(
                pos2(x + 3., r.bottom() - 3.),
                Align2::LEFT_BOTTOM,
                text,
                FontId::proportional(10.),
                Color32::from_white_alpha(80),
            );
        }
    }
    // What is playing, as a soft shape along the bottom.
    fn sounding(&mut self, p: &Painter, r: Rect, c: Color32) {
        let bins = spectrum(&self.scope.read());
        let count = 120;
        self.trace.resize(count, -100.);
        let hz_of = |u: f32| 20. * 1000f32.powf(u);
        let line: Vec<_> = (0..count)
            .map(|k| {
                let u = k as f32 / (count - 1) as f32;
                let bin = |u: f32| hz_of(u) * SCOPE as f32 / self.hz;
                let a = (bin(u) as usize).min(bins.len() - 1);
                let z = (bin(u + 1. / count as f32).ceil() as usize).clamp(a + 1, bins.len());
                let db = bins[a..z].iter().copied().fold(-120f32, f32::max) + 3. * (hz_of(u) / 1000.).log2();
                let t = &mut self.trace[k];
                *t += (db - *t) * if db > *t { 0.5 } else { 0.12 };
                let h = ((*t + 84.) / 84.).clamp(0., 1.);
                pos2(r.left() + u * r.width(), r.bottom() - h * r.height() * 0.9)
            })
            .collect();
        fill_under(p, &line, r.bottom(), c);
    }
    fn flanger(&mut self, ui: &mut Ui) {
        use motion::flanger::*;
        let (r, p) = self.stage(ui, WIDE, 156.);
        self.sounding(&p, r, self.c.gamma_multiply(0.16));
        self.hertz(&p, r);
        // The teeth of both sides, exactly where the sweep is now.
        let sign = if self.v[WET] > 0.5 { -1. } else { 1. };
        let (fb, mix) = (self.v[FEEDBACK], self.v[MIX]);
        for (k, c) in [(1, INK.gamma_multiply(0.55)), (0, self.c)] {
            let back = self.v[DELAY] * 0.001 * (self.seen(k) * self.v[DEPTH] * 1.9).exp2();
            let line: Vec<_> = (0..=420)
                .map(|n| {
                    let u = n as f32 / 420.;
                    let hz = 20. * 1000f32.powf(u);
                    // Teeth closer than the picture can show fade into their average.
                    let gap = hz * back * 1000f32.ln() / 420.;
                    let sharp = (1.4 - gap * 3.).clamp(0., 1.);
                    let (s, co) = (-TAU * hz * back).sin_cos();
                    // wet = z / (1 - fb z)
                    let (re, im) = (1. - fb * co, -fb * s);
                    let under = re * re + im * im;
                    let (wr, wi) = ((co * re + s * im) / under, (s * re - co * im) / under);
                    let g = sign * mix * (1. - 0.35 * fb.abs());
                    let (a, b) = (1. - 0.5 * mix + g * wr, g * wi);
                    let db = 10. * (a * a + b * b).max(1e-4).log10() * sharp;
                    pos2(r.left() + u * r.width(), r.center().y - (db / 18.).clamp(-1., 1.) * r.height() * 0.46)
                })
                .collect();
            if k == 0 {
                fill_under(&p, &line, r.bottom(), c.gamma_multiply(0.14));
            }
            p.add(Shape::line(line, (if k == 0 { 2. } else { 1.2 }, c)));
        }
        ui.add_space(8.);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.add_space(8.);
            self.clock(ui, SYNC, RATE, LENGTH, 62.);
            ui.add_space(8.);
            self.knobs(ui, &[(DEPTH, "Depth"), (DELAY, "Delay"), (FEEDBACK, "Feedback"), (MIX, "Mix")], 62.);
            ui.add_space(6.);
            ui.vertical(|ui| {
                ui.add_space(20.);
                self.tabs(ui, SHAPE, 128.);
                ui.add_space(6.);
                self.tabs(ui, WET, 128.);
            });
        });
        ui.add_space(4.);
        self.middle(ui, &[(STEREO, "Stereo"), (DAMP, "Damping")], 44.);
    }
    fn orbit(&mut self, ui: &mut Ui) {
        use motion::orbit::*;
        let (r, p) = self.stage(ui, WIDE, 190.);
        let voices = self.v[VOICES];
        let mid = r.center() + vec2(0., 4.);
        let wide = r.width() * 0.34;
        let deep = 14. + 58. * self.v[DEPTH];
        for (x, name) in [(r.left() + 16., "L"), (r.right() - 16., "R")] {
            p.text(pos2(x, mid.y), Align2::CENTER_CENTER, name, FontId::proportional(12.), Color32::from_white_alpha(90));
        }
        // Rings seen at an angle. Voices in front of the listener are larger.
        let mut dots = vec![];
        for k in 0..voices as usize {
            let c = PAL[[4, 3, 5, 0, 2, 6, 1][k]];
            let hub = pos2(mid.x + motion::place(k, voices) * self.v[SPREAD] * wide, mid.y);
            let at = |a: f32| hub + vec2(a.cos() * (24. + deep * 0.75), a.sin() * deep * 0.62);
            p.add(Shape::closed_line((0..48).map(|n| at(n as f32 / 48. * TAU)).collect(), (1., c.gamma_multiply(0.35))));
            let a = self.seen(k);
            let tail: Vec<_> = (0..=14).map(|n| at(a - n as f32 * 0.07)).collect();
            for (n, two) in tail.windows(2).enumerate() {
                p.line_segment([two[0], two[1]], (3.4 - n as f32 * 0.2, c.gamma_multiply(0.7 - n as f32 * 0.048)));
            }
            dots.push((a.sin(), at(a), c));
        }
        let head = |p: &Painter| {
            p.circle_filled(mid, 9., INK.gamma_multiply(0.3 + 0.7 * self.v[DRY]));
            p.circle_filled(mid, 5.5, crate::looks::deep(ui));
        };
        dots.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (z, at, c) in dots.iter().filter(|d| d.0 < 0.) {
            p.circle_filled(*at, 5. + z * 1.5, *c);
        }
        head(&p);
        for (z, at, c) in dots.iter().filter(|d| d.0 >= 0.) {
            p.circle_filled(*at, 9. + z * 5., c.gamma_multiply(0.16));
            p.circle_filled(*at, 5. + z * 2.5, *c);
        }
        ui.add_space(8.);
        self.middle(ui, &[(VOICES, "Voices"), (SPEED, "Speed"), (DEPTH, "Depth"), (DELAY, "Delay"), (FEEDBACK, "Feedback")], 62.);
        ui.add_space(4.);
        self.middle(ui, &[(SPREAD, "Spread"), (CROSS, "Cross"), (DRY, "Dry"), (WET, "Wet")], 48.);
    }
    fn filter(&mut self, ui: &mut Ui) {
        use motion::filter::*;
        self.tabs(ui, SHAPE, WIDE);
        ui.add_space(6.);
        let (r, b, p) = canvas(ui, WIDE, 186.);
        self.sounding(&p, r, self.c.gamma_multiply(0.2));
        self.hertz(&p, r);
        let x_of = |hz: f32| r.left() + (hz / 20.).ln() / 1000f32.ln() * r.width();
        let y_of = |db: f32| r.top() + r.height() * (0.36 - db / 60.);
        p.hline(r.x_range(), y_of(0.), (1., Color32::from_white_alpha(20)));
        if b.dragged() {
            if let Some(pos) = b.interact_pointer_pos() {
                let u = ((pos.x - r.left()) / r.width()).clamp(0., 1.);
                self.v[CUTOFF] = self.spec[CUTOFF].value(u);
                self.v[RESONANCE] = (1. - (pos.y - r.top() - 14.) / (r.height() - 28.)).clamp(0., 1.);
                self.act = Act::Changed;
            }
        }
        let wheel = crate::navigation::turn(&b);
        if wheel != 0. {
            self.v[RESONANCE] = (self.v[RESONANCE] + wheel * 0.03).clamp(0., 1.);
            self.act = Act::Changed;
        }
        // How far the rhythm takes the cutoff.
        let reach = self.v[SWAY].abs() * 4.;
        if reach > 0.02 {
            let (lo, hi) = (x_of(self.v[CUTOFF] * (-reach).exp2()), x_of(self.v[CUTOFF] * reach.exp2()));
            let band = Rect::from_x_y_ranges(lo.max(r.left())..=hi.min(r.right()), r.y_range());
            p.rect_filled(band, 0, self.c.gamma_multiply(0.07));
            for x in [band.left(), band.right()] {
                p.vline(x, r.y_range(), (1., self.c.gamma_multiply(0.35)));
            }
        }
        let curve = |cutoff: f32| -> Vec<Pos2> {
            (0..=260)
                .map(|k| {
                    let u = k as f32 / 260.;
                    let db = motion::filter_curve(self.v, cutoff, 20. * 1000f32.powf(u), self.hz);
                    pos2(r.left() + u * r.width(), y_of(db).clamp(r.top() + 1., r.bottom()))
                })
                .collect()
        };
        let moving = reach > 0.02 || self.v[FOLLOW].abs() > 0.01;
        if moving {
            p.add(Shape::line(curve(self.v[CUTOFF]), (1.2, INK.gamma_multiply(0.35))));
        }
        let now = if moving && self.seen(0) > 0. { self.seen(0) } else { self.v[CUTOFF] };
        let line = curve(now);
        fill_under(&p, &line, r.bottom(), self.c.gamma_multiply(0.2));
        p.add(Shape::line(line, (2.2, self.c)));
        let ball = pos2(x_of(self.v[CUTOFF]), r.bottom() - 14. - self.v[RESONANCE] * (r.height() - 28.));
        let hot = ui.ctx().animate_bool_with_time(b.id.with("hot"), b.hovered() || b.dragged(), 0.12);
        p.circle_filled(ball, 9. + 6. * hot, self.c.gamma_multiply(0.22));
        p.circle_filled(ball, 7., INK);
        b.on_hover_cursor(CursorIcon::Grab)
            .on_hover_text("Drag: cutoff and resonance  ·  Wheel: resonance");
        ui.add_space(8.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            self.knobs(ui, &[(CUTOFF, "Cutoff"), (RESONANCE, "Resonance"), (DRIVE, "Drive"), (MIX, "Mix")], 58.);
            ui.add_space(12.);
            ui.vertical(|ui| {
                ui.add_space(12.);
                self.tabs(ui, SLOPE, 230.);
                ui.add_space(6.);
                self.tabs(ui, SYNC, 230.);
            });
        });
        ui.add_space(6.);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            let speed = if self.v[SYNC] > 0.5 { (LENGTH, "Length") } else { (RATE, "Rate") };
            self.bunch(ui, "RHYTHM", &[(SWAY, "Amount"), speed, (SWING, "Shape"), (STEREO, "Stereo")], 42.);
            ui.add_space(8.);
            self.bunch(ui, "FOLLOW THE SOUND", &[(FOLLOW, "Amount"), (ATTACK, "Attack"), (RELEASE, "Release")], 42.);
        });
    }
    fn sway(&mut self, ui: &mut Ui) {
        use motion::sway::*;
        self.tabs(ui, SHAPE, WIDE);
        ui.add_space(6.);
        let (r, p) = self.stage(ui, WIDE, 150.);
        for k in 1..8 {
            let x = r.left() + k as f32 / 8. * r.width();
            p.vline(x, r.y_range(), (1., Color32::from_white_alpha(if k == 4 { 24 } else { 9 })));
        }
        let y = |g: f32| r.bottom() - 12. - g.clamp(0., 1.) * (r.height() - 24.);
        let at = self.seen(0);
        for (side, c) in [(1, INK.gamma_multiply(0.6)), (0, self.c)] {
            let line: Vec<_> = (0..=400)
                .map(|k| {
                    let u = k as f32 / 400. * 2.;
                    pos2(r.left() + u / 2. * r.width(), y(motion::Sway::gains(self.v, u, 7)[side]))
                })
                .collect();
            if side == 0 {
                fill_under(&p, &line, r.bottom(), c.gamma_multiply(0.18));
            }
            p.add(Shape::line(line, (if side == 0 { 2.2 } else { 1.4 }, c)));
        }
        let x = r.left() + at / 2. * r.width();
        p.vline(x, r.y_range(), (1., Color32::from_white_alpha(60)));
        p.circle_filled(pos2(x, y(self.seen(1))), 5.5, self.c);
        p.circle_filled(pos2(x, y(self.seen(2))), 3.5, INK);
        ui.add_space(8.);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.add_space(50.);
            self.knobs(ui, &[(VOLUME, "Volume"), (PAN, "Pan")], 62.);
            ui.add_space(8.);
            self.clock(ui, SYNC, RATE, LENGTH, 62.);
            ui.add_space(8.);
            self.knobs(ui, &[(STEREO, "Stereo"), (SMOOTH, "Smooth")], 62.);
        });
    }
    fn shift(&mut self, ui: &mut Ui) {
        self.tabs(ui, 0, WIDE);
        ui.add_space(6.);
        let time = ui.input(|i| i.time) as f32;
        let (r, p) = self.stage(ui, WIDE, 150.);
        self.sounding(&p, r, self.c.gamma_multiply(0.3));
        self.hertz(&p, r);
        // Stripes of a barber pole that climb or fall.
        let pace = (self.v[2] + 1.).ln() * 0.05;
        for k in 0..14 {
            for side in 0..2 {
                let way = match (self.v[0] > 0.5, self.v[1] as usize) {
                    (true, _) => 0.,
                    (_, 0) => 1.,
                    (_, 1) => -1.,
                    _ => 1. - 2. * side as f32,
                };
                let u = (k as f32 / 14. + time * pace * way).rem_euclid(1.);
                let half = Rect::from_min_size(r.min + vec2(0., side as f32 * r.height() / 2.), vec2(r.width(), r.height() / 2.));
                let x = r.left() + u * r.width();
                let lean = 26. * way;
                let fade = (u * PI).sin();
                p.with_clip_rect(half).line_segment(
                    [pos2(x + lean, half.top()), pos2(x - lean, half.bottom())],
                    (3., self.c.gamma_multiply(0.32 * fade)),
                );
            }
        }
        ui.add_space(8.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.add_space(40.);
            self.knobs(ui, &[(2, "Frequency"), (3, "Feedback"), (4, "Mix")], 70.);
            ui.add_space(14.);
            ui.vertical(|ui| {
                ui.add_space(42.);
                ui.add_enabled_ui(self.v[0] < 0.5, |ui| self.tabs(ui, 1, 220.));
            });
        });
    }
    fn multi(&mut self, ui: &mut Ui) {
        use shape::multi::*;
        const FULL: f32 = 760.;
        let tones = [PAL[0], PAL[6], PAL[4]];
        let (r, b, p) = canvas(ui, FULL, 158.);
        let x_of = |hz: f32| r.left() + (hz / 20.).ln() / 1000f32.ln() * r.width();
        let y_of = |db: f32| r.top() + 10. - db / 60. * (r.height() - 20.);
        let (low, high) = (x_of(self.v[LOW]), x_of(self.v[HIGH]));
        let spans = [(r.left(), low), (low, high), (high, r.right())];
        let id = b.id.with("hold");
        // Splits are dragged sideways, thresholds up and down.
        let find = |pos: Pos2| -> usize {
            if (pos.x - low).abs() < 9. {
                10
            } else if (pos.x - high).abs() < 9. {
                11
            } else {
                spans.iter().position(|s| pos.x < s.1).unwrap_or(2)
            }
        };
        if b.drag_started() {
            if let Some(pos) = ui.input(|i| i.pointer.press_origin()) {
                ui.data_mut(|d| d.insert_temp(id, find(pos)));
            }
        }
        let held = b.dragged().then(|| ui.data(|d| d.get_temp::<usize>(id))).flatten();
        if let (Some(k), Some(pos)) = (held, b.interact_pointer_pos()) {
            if k >= 10 {
                let hz = 20. * 1000f32.powf(((pos.x - r.left()) / r.width()).clamp(0., 1.));
                self.v[k - 10] = self.spec[k - 10].value(self.spec[k - 10].normal(hz));
            } else {
                let i = band(k) + THRESHOLD;
                let fine = if ui.input(|i| i.modifiers.shift) { 0.15 } else { 1. };
                self.v[i] = (self.v[i] - b.drag_delta().y / (r.height() - 20.) * 60. * fine).clamp(-60., 0.);
            }
            self.act = Act::Changed;
        }
        let hover = b.hover_pos().map(|pos| find(pos)).or(held);
        if let Some(k) = hover {
            ui.ctx().set_cursor_icon(if k >= 10 { CursorIcon::ResizeHorizontal } else { CursorIcon::ResizeVertical });
        }
        let wheel = crate::navigation::turn(&b);
        if let (true, Some(k)) = (wheel != 0., hover.filter(|k| *k < 3)) {
            let i = band(k) + GAIN;
            self.v[i] = (self.v[i] + wheel * 0.5).clamp(-18., 18.);
            self.act = Act::Changed;
        }
        self.sounding(&p, r, INK.gamma_multiply(0.13));
        self.hertz(&p, r);
        let solo = (0..3).any(|k| self.v[band(k) + STATE] == 1.);
        for (k, (a, z)) in spans.into_iter().enumerate() {
            let at = band(k);
            let on = if solo { self.v[at + STATE] == 1. } else { self.v[at + STATE] != 2. };
            let c = if on { tones[k] } else { sub(ui) };
            let hot = ui.ctx().animate_bool_with_time(id.with(k), hover == Some(k), 0.12);
            let area = Rect::from_x_y_ranges(a..=z, r.y_range());
            p.rect_filled(area, 0, c.gamma_multiply(0.05 + 0.05 * hot));
            let level = 20. * self.seen(k + 3).max(1e-5).log10();
            if level > -60. {
                p.rect_filled(Rect::from_x_y_ranges(a..=z, y_of(level.min(0.))..=r.bottom()), 0, c.gamma_multiply(0.13));
            }
            let y = y_of(self.v[at + THRESHOLD]);
            p.hline(a + 1.0..=z - 1., y, (1.5 + hot, c));
            // The change of this band grows from its threshold line.
            let change = self.seen(k);
            if change.abs() > 0.1 {
                let to = y - change / 60. * (r.height() - 20.) * 1.6;
                p.rect_filled(
                    Rect::from_two_pos(pos2(a + 1., y), pos2(z - 1., to.clamp(r.top(), r.bottom()))),
                    0,
                    c.gamma_multiply(0.28),
                );
            }
            p.text(
                pos2((a + z) / 2., r.top() + 8.),
                Align2::CENTER_TOP,
                format!("{change:+.1} dB"),
                FontId::proportional(12.),
                INK,
            );
        }
        for (k, x) in [(10, low), (11, high)] {
            let hot = ui.ctx().animate_bool_with_time(id.with(k), hover == Some(k), 0.12);
            p.vline(x, r.y_range(), (1.5 + hot, INK.gamma_multiply(0.5 + 0.5 * hot)));
            p.circle_filled(pos2(x, r.center().y), 5. + 2. * hot, INK);
        }
        b.on_hover_text("Drag the lines  ·  Wheel: gain of the band");
        ui.add_space(8.);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            for (k, name) in ["LOW", "MID", "HIGH"].into_iter().enumerate() {
                let w = (FULL - 16.) / 3.;
                ui.vertical(|ui| {
                    ui.set_width(w);
                    let old = std::mem::replace(&mut self.c, tones[k]);
                    let at = band(k);
                    ui.horizontal(|ui| {
                        ui.add_sized([44., 27.], Label::new(RichText::new(crate::ui::calm(name)).strong().color(self.c)));
                        self.tabs(ui, at + STATE, w - 52.);
                    });
                    ui.add_space(6.);
                    let room = (w - 3. * 84. + 4.).max(0.) / 2.;
                    ui.horizontal(|ui| {
                        ui.add_space(room);
                        self.knobs(ui, &[(at + THRESHOLD, "Threshold"), (at + RATIO, "Ratio"), (at + GAIN, "Gain")], 50.);
                    });
                    ui.horizontal(|ui| {
                        ui.add_space((w - 2. * 70. + 4.) / 2.);
                        self.knobs(ui, &[(at + ATTACK, "Attack"), (at + RELEASE, "Release")], 36.);
                    });
                    self.c = old;
                });
            }
        });
        ui.add_space(6.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.add_space(116.);
            self.knobs(ui, &[(LIFT, "Lift"), (OUTPUT, "Output"), (MIX, "Mix")], 56.);
            ui.add_space(14.);
            ui.vertical(|ui| {
                ui.add_space(12.);
                txt(ui, "Soft ceiling");
                self.tabs(ui, CEILING, 150.);
            });
        });
    }
    fn drive(&mut self, ui: &mut Ui) {
        use shape::drive::*;
        self.tabs(ui, STYLE, WIDE);
        ui.add_space(6.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            // Quiet on the left, loud on the right, both halves of the wave.
            let (r, _, p) = canvas(ui, 170., 160.);
            p.vline(r.center().x, r.y_range(), (1., Color32::from_white_alpha(18)));
            p.hline(r.x_range(), r.center().y, (1., Color32::from_white_alpha(18)));
            let style = self.v[STYLE] as usize;
            let gain = 10f32.powf(self.v[DRIVE] / 20.).powf(0.6);
            let bias = self.v[BIAS] * 0.7;
            let rest = shape::bend(style, bias);
            let line: Vec<_> = (0..=170)
                .map(|k| {
                    let x = k as f32 / 85. - 1.;
                    let y = shape::bend(style, x * gain + bias) - rest;
                    pos2(r.left() + k as f32, r.center().y - (y * 0.62).clamp(-1., 1.) * r.height() * 0.48)
                })
                .collect();
            p.add(Shape::line(line, (2.4, self.c)));
            self.wave(ui, WIDE - 178., 160.);
        });
        ui.add_space(8.);
        self.middle(ui, &[(DRIVE, "Drive"), (BIAS, "Bias"), (TONE, "Tone"), (OUTPUT, "Output"), (MIX, "Mix")], 64.);
        ui.add_space(4.);
        ui.horizontal(|ui| {
            ui.add_space(200.);
            self.bunch(ui, "BEFORE THE DRIVE", &[(LOW, "Low cut"), (FOCUS, "Focus"), (BOOST, "Boost")], 46.);
        });
    }
    fn punch(&mut self, ui: &mut Ui) {
        let (r, _, p) = canvas(ui, WIDE, 150.);
        let samples = self.scope.read();
        let peak = samples[SCOPE - 1024..].iter().fold(0f32, |m, v| m.max(v.abs()));
        let gain = self.level();
        if self.trace.len() != 480 {
            *self.trace = vec![0.; 480];
        }
        self.trace.rotate_left(2);
        self.trace[478] = peak;
        self.trace[479] = gain;
        let mid = r.center().y;
        let x = |k: usize| r.left() + k as f32 / 239. * r.width();
        for side in [-1., 1.] {
            let line: Vec<_> = (0..240)
                .map(|k| pos2(x(k), mid + side * self.trace[k * 2].min(1.) * r.height() * 0.46))
                .collect();
            fill_under(&p, &line, mid, self.c.gamma_multiply(0.42));
        }
        for db in [-12., 0., 12.] {
            let y = mid - db / 20. * r.height() * 0.46;
            p.hline(r.x_range(), y, (1., Color32::from_white_alpha(14)));
            p.text(pos2(r.right() - 5., y - 1.), Align2::RIGHT_BOTTOM, format!("{db:+.0}"), FontId::proportional(10.), Color32::from_white_alpha(90));
        }
        let line = (0..240)
            .map(|k| pos2(x(k), mid - (self.trace[k * 2 + 1] / 20.).clamp(-1., 1.) * r.height() * 0.46))
            .collect();
        p.add(Shape::line(line, (2., INK)));
        ui.add_space(8.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.add_space(26.);
            self.knobs(ui, &[(0, "Attack"), (1, "Sustain")], 84.);
            ui.add_space(10.);
            ui.vertical(|ui| {
                ui.add_space(4.);
                self.knobs(ui, &[(3, "Only above"), (4, "Output"), (5, "Mix")], 46.);
                ui.add_space(4.);
                self.tabs(ui, 2, 236.);
            });
        });
    }
    fn robot(&mut self, ui: &mut Ui) {
        use shape::robot::*;
        self.tabs(ui, CARRIER, WIDE);
        ui.add_space(6.);
        let (r, p) = self.stage(ui, WIDE, 150.);
        let n = shape::VOICES;
        let id = ui.id().with("robot");
        let mut old = ui.data(|d| d.get_temp::<[f32; shape::VOICES]>(id)).unwrap_or_default();
        let gap = (r.width() - 28.) / n as f32;
        for (k, h) in old.iter_mut().enumerate() {
            let new = (1. + 20. * (self.seen(k) * 6.).max(1e-3).log10() / 50.).clamp(0., 1.);
            *h += (new - *h) * if new > *h { 0.6 } else { 0.16 };
            let x = r.left() + 14. + (k as f32 + 0.5) * gap;
            let tall = (4. + *h * (r.height() - 40.)) / 2.;
            let u = k as f32 / (n - 1) as f32;
            let c = self.c.lerp_to_gamma(PAL[4], u);
            let bar = Rect::from_center_size(pos2(x, r.center().y - 4.), vec2(gap * 0.56, tall * 2.));
            p.rect_filled(bar.expand(3.), 7, c.gamma_multiply(0.14 * *h));
            p.rect_filled(bar, 4, c.gamma_multiply(0.4 + 0.6 * *h));
            if k % 3 == 0 {
                p.text(
                    pos2(x, r.bottom() - 4.),
                    Align2::CENTER_BOTTOM,
                    self.spec_hz(shape::center(k)),
                    FontId::proportional(10.),
                    Color32::from_white_alpha(80),
                );
            }
        }
        ui.data_mut(|d| d.insert_temp(id, old));
        ui.add_space(8.);
        ui.add_enabled_ui(self.v[CARRIER] < 2.5, |ui| {
            // One key of an octave picks the note that is sung.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.;
                let w = (WIDE - 33.) / 12.;
                for (k, name) in native::KEYS.iter().enumerate() {
                    let (r, b) = ui.allocate_exact_size(vec2(w, 30.), Sense::click());
                    let t = ui.ctx().animate_bool_with_time(b.id, self.v[KEY] as usize == k, 0.14);
                    let base = if name.len() > 1 { rgb(33, 37, 44) } else { rgb(58, 64, 75) };
                    let p = ui.painter();
                    p.rect_filled(r, 7, base.lerp_to_gamma(self.c, (t + 0.12 * b.hovered() as u8 as f32).min(1.)));
                    let ink = if t > 0.5 { rgb(20, 23, 28) } else { INK };
                    p.text(r.center(), Align2::CENTER_CENTER, *name, FontId::proportional(13.), ink);
                    if b.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.v[KEY] = k as f32;
                        self.act = Act::Changed;
                    }
                }
            });
            ui.add_space(4.);
            self.tabs(ui, CHORD, WIDE);
        });
        ui.add_space(8.);
        self.middle(ui, &[(OCTAVE, "Octave"), (FORMANT, "Formant"), (DETUNE, "Detune"), (CLEAR, "Clearness")], 62.);
        ui.add_space(4.);
        self.middle(ui, &[(ATTACK, "Attack"), (RELEASE, "Release"), (DRY, "Dry"), (OUTPUT, "Output")], 44.);
    }
    fn spec_hz(&self, hz: f32) -> String {
        Scale::Hz.text(hz)
    }
}
