use super::*;
use crate::ui::StudioButton as _;
use egui::*;
use ui::*;
fn text(p: &Painter, v: Pos2, s: impl ToString, c: Color32, size: f32) {
    p.text(v, Align2::CENTER_CENTER, s, FontId::proportional(size), c);
}
// The color of a surface that is raised above its strip.
fn lit(ui: &Ui, k: f32) -> Color32 {
    ui.visuals().panel_fill.lerp_to_gamma(if ui.visuals().dark_mode { Color32::WHITE } else { Color32::BLACK }, k)
}
fn arc(p: &Painter, center: Pos2, r: f32, start: f32, end: f32, c: Color32) {
    p.add(Shape::line(
        (0..=32)
            .map(|i| center + Vec2::angled(start + (end - start) * i as f32 / 32.) * r)
            .collect(),
        Stroke::new(2f32, c),
    ));
}
fn knob(
    ui: &Ui,
    center: Pos2,
    pan: &mut f32,
    c: Color32,
    id: Id,
    stereo: bool,
    track: usize,
) -> bool {
    let r = Rect::from_center_size(center, vec2(32., 30.));
    let resp = ui
        .interact(r, id, Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::ResizeVertical);
    let old = *pan;
    if resp.dragged() {
        let delta = resp.drag_delta();
        *pan = (*pan + (delta.x - delta.y) * 0.012).clamp(-1., 1.)
    }
    let n = crate::navigation::turn(&resp);
    if n != 0. {
        // Width is stored the other way round.
        *pan = (*pan + n * if stereo { -0.05 } else { 0.05 }).clamp(-1., 1.);
    }
    if resp.double_clicked() {
        *pan = 0.
    }
    if stereo {
        automation::ask(&resp, track, "Width", 0., 2., 1. - *pan);
    } else {
        automation::ask(&resp, track, "Pan", -1., 1., *pan);
    }
    let p = ui.painter();
    let a = -std::f32::consts::FRAC_PI_2;
    let angle = a + *pan * 2.35;
    let hot =
        ui.ctx()
            .animate_bool_with_time(id.with("hover"), resp.hovered() || resp.dragged(), 0.12);
    let ring = 12.5;
    let quiet = sub(ui).gamma_multiply(0.26);
    arc(p, center, ring, a - 2.35, a + 2.35, quiet);
    if stereo {
        arc(p, center, ring, a - 2.35, a + 2.35 * (1. - pan.max(0.)), c.gamma_multiply(0.45));
        // How far it is opened.
        arc(p, center, ring, a + 2.35 * pan.min(0.), a, c);
    } else if *pan != 0. {
        arc(p, center, ring, a, angle, c);
    }
    // A round cap with light from above, and a mark that turns.
    p.circle_filled(center + vec2(0., 1.2), 9., Color32::from_black_alpha(70));
    let cap = lit(ui, 0.13 + 0.06 * hot);
    p.circle(center, 8.6, cap, (1., ui.visuals().text_color().gamma_multiply(0.14)));
    p.line_segment([center + Vec2::angled(angle) * 3., center + Vec2::angled(angle) * 7.2], (2., ui.visuals().text_color()));
    resp.on_hover_text(format!(
        "{}  {}%   ·   Right-click to automate",
        if stereo {
            "Stereo separation • Left widens, right sums to mono"
        } else {
            "Pan"
        },
        if stereo { format!("{:.0}", (1. - *pan) * 100.) } else { format!("{:+.0}", *pan * 100.) }
    ));
    old != *pan
}
#[allow(clippy::too_many_arguments)]
fn fader(
    ui: &Ui,
    r: Rect,
    id: Id,
    v: &mut f32,
    max: f32,
    peak: f32,
    ac: Color32,
    track: usize,
) -> bool {
    let old = *v;
    let p = ui.painter();
    let mid = r.center().x - 5.;
    let top = r.top() + 9.;
    let h = (r.height() - 18.).max(20.);
    let resp = ui
        .interact(
            Rect::from_center_size(pos2(mid, r.center().y), vec2(32., r.height())),
            id,
            Sense::click_and_drag(),
        )
        .on_hover_cursor(CursorIcon::ResizeVertical);
    if resp.dragged() || resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            *v = ((top + h - pos.y) / h).clamp(0., 1.).powi(2) * max
        }
    }
    let n = crate::navigation::turn(&resp);
    if n != 0. {
        *v = ((*v / max).sqrt() + n * 0.02).clamp(0., 1.).powi(2) * max;
    }
    if resp.double_clicked() {
        *v = 1.
    }
    automation::ask(&resp, track, "Volume", 0., max, *v);
    let pos = top + h * (1. - (*v / max).sqrt());
    let ink = ui.visuals().text_color();
    let hot = ui.ctx().animate_bool_with_time(id.with("hot"), resp.hovered() || resp.dragged(), 0.12);
    for db in [6., 0., -6., -12., -24., -40.] {
        let gain = 10f32.powf(db / 20.);
        if gain > max || h < 90. && db != 0. {
            continue;
        }
        let y = top + h * (1. - (gain / max).sqrt());
        let k = if db == 0. { 0.5 } else { 0.16 };
        p.hline(mid - 10. ..=mid - 5., y, (1., ink.gamma_multiply(k)));
        p.hline(mid + 5. ..=mid + 10., y, (1., ink.gamma_multiply(k)));
        if db != -6. {
            p.text(pos2(mid - 13., y), Align2::RIGHT_CENTER, format!("{:.0}", db.abs()), FontId::proportional(9.), sub(ui).gamma_multiply(if db == 0. { 1. } else { 0.65 }));
        }
    }
    let groove = Rect::from_min_max(pos2(mid - 2., top - 2.), pos2(mid + 2., top + h + 2.));
    p.rect_filled(groove, 2, crate::looks::deep(ui));
    p.rect_filled(groove.with_min_y(pos), 2, ac.gamma_multiply(0.75));
    // The cap: a shadow, the body with a lighter upper half, and the line to read.
    let cap = Rect::from_center_size(pos2(mid, pos), vec2(23., 15.));
    p.rect_filled(cap.translate(vec2(0., 2.)).expand(0.5), 5, Color32::from_black_alpha(95));
    p.rect_filled(cap, 4, lit(ui, 0.20 + 0.08 * hot));
    p.rect_filled(cap.with_max_y(pos), CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 }, lit(ui, 0.30 + 0.08 * hot));
    p.rect_stroke(cap, 4, (1., Color32::from_black_alpha(110)), StrokeKind::Outside);
    p.rect_filled(Rect::from_center_size(cap.center(), vec2(17., 2.)), 1, ac.lerp_to_gamma(Color32::WHITE, 0.25));
    let bar = Rect::from_min_size(pos2(mid + 17., top - 2.), vec2(7., h + 4.));
    p.rect_filled(bar, 3, crate::looks::deep(ui));
    let share = |v: f32| ((20. * v.max(0.00001).log10() + 54.) / 54.).clamp(0., 1.);
    let level = share(peak);
    if level > 0.01 {
        // One column that turns from green over yellow to red.
        let inner = bar.shrink(1.);
        let mut mesh = Mesh::default();
        let stops = [(0., 0.), (0.62, 0.), (0.84, 0.7), (0.965, 1.), (1., 1.)];
        let tone = |x: f32| {
            let k = stops.windows(2).find(|w| x <= w[1].0).map_or(1., |w| w[0].1 + (w[1].1 - w[0].1) * (x - w[0].0) / (w[1].0 - w[0].0));
            crate::ui::level_color(0.).lerp_to_gamma(crate::ui::level_color(0.7), (k / 0.7).min(1.)).lerp_to_gamma(crate::ui::level_color(1.), ((k - 0.7) / 0.3).clamp(0., 1.))
        };
        // Both ends are round, and the colors run between them.
        let cap = inner.width() / 2.;
        let top = inner.bottom() - (inner.height() * level).max(cap * 2.);
        let end = |y: f32, c: Color32| p.rect_filled(Rect::from_center_size(pos2(inner.center().x, y), Vec2::splat(cap * 2.)), 3, c);
        end(inner.bottom() - cap, tone(0.));
        end(top + cap, tone(level));
        let (from, to) = (cap / inner.height(), (inner.bottom() - top - cap) / inner.height());
        for x in [from].into_iter().chain(stops.iter().map(|s| s.0).filter(|x| *x > from && *x < to)).chain([to]) {
            let y = inner.bottom() - inner.height() * x;
            let n = mesh.vertices.len() as u32;
            mesh.colored_vertex(pos2(inner.left(), y), tone(x));
            mesh.colored_vertex(pos2(inner.right(), y), tone(x));
            if n > 0 {
                mesh.add_triangle(n - 2, n - 1, n);
                mesh.add_triangle(n - 1, n, n + 1);
            }
        }
        p.add(mesh);
    }
    // The loudest moment stays for a second and a half.
    let now = ui.input(|i| i.time);
    let key = id.with("held");
    let (mut held, mut since) = ui.data(|d| d.get_temp::<(f32, f64)>(key)).unwrap_or((0., now));
    if level >= held || now - since > 1.5 {
        held = if level >= held { level } else { (held - ui.input(|i| i.stable_dt) * 0.6).max(level) };
        if held == level {
            since = now;
        }
        ui.data_mut(|d| d.insert_temp(key, (held, since)));
    }
    if held > level + 0.01 {
        let y = (bar.bottom() - 1. - (bar.height() - 2.) * held).clamp(bar.top() + 3., bar.bottom() - 3.);
        let c = if held > 0.965 { crate::ui::level_color(1.) } else { ink.gamma_multiply(0.8) };
        p.rect_filled(Rect::from_center_size(pos2(bar.center().x, y), vec2(bar.width() - 2., 2.)), 1, c);
    }
    resp.on_hover_text("Volume  ·  Double-click for 0 dB  ·  Right-click to automate");
    old != *v
}
use crate::moves::{dragged, ChainDrag, SlotDrag, Spot, TrackDrag};
impl Studio {
    pub fn console(&mut self, ui: &mut Ui) {
        let ac = self.accent();
        let fg = ui.visuals().text_color();
        let muted = sub(ui);
        let bg = ui.visuals().extreme_bg_color;
        let h = (ui.available_height() - 14.).max(250.);
        let total = ui.available_width();
        let fxw = if total > 1140. { 273. } else { 244. };
        let busw = total - fxw - 12.;
        // Subtracks play through their main track, so only main tracks get a strip.
        let mains: Vec<usize> = (0..self.p.tracks.len())
            .filter(|&i| self.p.has_strip(i))
            .collect();
        let shown = self.p.strip_of(self.sel);
        let w = ((busw - 66.) / (mains.len() + 1) as f32).clamp(78., 104.);
        let mut pick = None;
        let mut rename = false;
        let mut reorder = None;
        let mut track_cmd = None;
        let mut marked = None;
        let mut place = None;
        let mut slot_to = None;
        let mut chain_to = None;
        let mut preset = None;
        let mut route = None;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(busw, h + 8.), Layout::top_down(Align::Min), |ui| {
                ScrollArea::both()
                    .id_salt("bus")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let (area, _) = ui.allocate_exact_size(
                            vec2(w * (mains.len() + 1) as f32, h),
                            Sense::hover(),
                        );
                        // Strip 0 is the master. Any other `i` is a track index plus one.
                        let strips = std::iter::once(0).chain(mains.iter().map(|i| i + 1));
                        for (slot, i) in strips.enumerate() {
                            let id = ui.id().with(("strip", i));
                            let r = Rect::from_min_size(
                                area.min + vec2(w * slot as f32, 0.),
                                vec2(w - 6., h - 23.),
                            );
                            if !ui.is_rect_visible(r) {
                                continue;
                            }
                            let track = if i == 0 { self.p.bus.id } else { self.p.tracks[i - 1].id };
                            self.co.sight.mixer.push((track, r));
                            let p = ui.painter_at(r);
                            let x = r.center().x;
                            let y = r.top();
                            let master = i == 0;
                            let selected = if self.fx.master {
                                master
                            } else {
                                shown + 1 == i
                            };
                            let c = if master {
                                ac
                            } else {
                                crate::backdrop::hue(self.p.tracks[i - 1].color)
                            };
                            let focus =
                                ui.ctx()
                                    .animate_bool_with_time(id.with("lit"), selected, 0.17);
                            // A card of its own. The one that is worked on has a border in its color.
                            let over = ui.ctx().animate_bool_with_time(id.with("over"), ui.rect_contains_pointer(r), 0.12);
                            let body = r.shrink(1.);
                            let base = if master { lit(ui, 0.075) } else { lit(ui, 0.035) };
                            p.rect_filled(body, 9, base.lerp_to_gamma(c, 0.05 * focus + 0.02 * over));
                            p.rect_filled(
                                body.with_max_y(body.top() + 31.),
                                CornerRadius { nw: 9, ne: 9, sw: 0, se: 0 },
                                c.gamma_multiply(0.13 + 0.17 * focus),
                            );
                            let edge = fg.gamma_multiply(0.07 + 0.05 * over).lerp_to_gamma(c, focus);
                            p.rect_stroke(body, 9, (1. + 0.6 * focus, edge), StrokeKind::Inside);
                            let title = if master {
                                "Master".into()
                            } else {
                                let t = &self.p.tracks[i - 1];
                                let name = crate::lang::own(&t.name);
                                crate::badge::glyph(t.icon).map_or(name.clone(), |g| format!("{g}  {name}"))
                            };
                            // Long names end in an ellipsis instead of being cut mid-letter.
                            let mut job = text::LayoutJob::simple_singleline(
                                title,
                                FontId::proportional(12.5),
                                fg,
                            );
                            job.wrap = text::TextWrapping::truncate_at_width(r.width() - 12.);
                            let name = p.layout_job(job);
                            p.galley(
                                pos2(x, y + 16.5) - name.size() / 2.,
                                name,
                                fg,
                            );
                            if master {
                                let head = ui
                                    .interact(
                                        Rect::from_min_size(r.min, vec2(w - 6., 31.)),
                                        id.with("master"),
                                        Sense::click(),
                                    )
                                    .on_hover_text(
                                        "Master effects  ·  Right-click for Auto Mix and Auto Master",
                                    );
                                if head.clicked() {
                                    self.nav.track_focus = false;
                                    self.fx.master = true
                                }
                                head.context_menu(|ui| {
                                    for (mode, name) in ["Auto Mix…", "Auto Master…"].into_iter().enumerate() {
                                        if ui.key_button(name).clicked() {
                                            self.open_auto(mode);
                                            ui.close_menu();
                                        }
                                    }
                                });
                            }
                            if !master {
                                let head = ui
                                    .interact(
                                        Rect::from_min_size(r.min, vec2(w - 6., 31.)),
                                        id.with("name"),
                                        Sense::click_and_drag(),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(
                                        "Drag to move, or onto another track to put it inside  ·  Double-click to rename",
                                    );
                                head.dnd_set_drag_payload(TrackDrag(i - 1));
                                if head.clicked() || head.secondary_clicked() {
                                    pick = Some(i - 1);
                                    rename = head.double_clicked()
                                }
                                if let Some(cmd) =
                                    crate::editors::track_menu(&head, self.recording(), self.p.stage(i - 1))
                                {
                                    track_cmd = Some((i - 1, cmd));
                                }
                                if ui.rect_contains_pointer(r) {
                                    if let Some(d) = crate::navigation::shift_wheel(ui) {
                                        reorder = Some((i - 1, d))
                                    }
                                }
                            }
                            let at = ui.ctx().pointer_interact_pos().unwrap_or_default();
                            if r.contains(at) {
                                let done = ui.input(|i| i.pointer.any_released());
                                let own = if master { usize::MAX } else { i - 1 };
                                if let (Some(d), false) = (dragged::<TrackDrag>(ui.ctx()), master) {
                                    let f = (at.x - r.left()) / r.width();
                                    if let Some(spot) = self.p.spot(d.0, own, f) {
                                        marked = Some((r, spot, c));
                                        if done {
                                            place = Some((d.0, spot));
                                        }
                                    }
                                }
                                let mut file = dragged::<PathBuf>(ui.ctx())
                                    .filter(|f| crate::preset::is_preset(f))
                                    .map(|f| (*f).clone());
                                if file.is_some() {
                                    marked = Some((r, Spot::Into(own), c));
                                }
                                file = file.filter(|_| done).or_else(|| {
                                    ui.input(|i| i.raw.dropped_files.clone())
                                        .into_iter()
                                        .filter_map(|f| f.path)
                                        .find(|f| crate::preset::is_preset(f))
                                });
                                if let Some(file) = file {
                                    preset = Some((file, own));
                                }
                                if let Some(d) = dragged::<ChainDrag>(ui.ctx()).filter(|d| d.0 != own) {
                                    marked = Some((r, Spot::Into(own), c));
                                    if done {
                                        chain_to = Some((d.0, own, ui.input(|i| i.modifiers.alt)));
                                    }
                                }
                                if let Some(d) = dragged::<SlotDrag>(ui.ctx()) {
                                    if d.0 != own {
                                        marked = Some((r, Spot::Into(own), c));
                                        if done {
                                            slot_to = Some((d.0, d.1, own));
                                        }
                                    }
                                }
                            }
                            let fr = Rect::from_min_max(
                                pos2(x - 32., y + 84.),
                                pos2(x + 32., r.bottom() - if master { 57. } else { 82. }),
                            );
                            let dst = if master { usize::MAX } else { i - 1 };
                            let fxrect = Rect::from_center_size(
                                pos2(x - 15., r.bottom() - 17.),
                                vec2(30., 21.),
                            );
                            let fx = ui
                                .interact(fxrect, id.with("bypass"), Sense::click_and_drag())
                                .on_hover_text("Toggle channel effects  ·  Drag onto another channel to copy them all, with Alt to move them");
                            let track = self.p.channel_mut(dst).unwrap();
                            if track.inserts.iter().any(|x| !x.path.as_os_str().is_empty()) {
                                fx.dnd_set_drag_payload(ChainDrag(dst));
                            }
                            if fx.clicked() {
                                track.bypass = !track.bypass;
                                self.changed = true;
                            }
                            p.rect_filled(
                                fxrect,
                                6,
                                if track.bypass {
                                    crate::looks::deep(ui)
                                } else {
                                    lit(ui, if fx.hovered() { 0.24 } else { 0.16 })
                                },
                            );
                            text(
                                &p,
                                fxrect.center(),
                                "FX",
                                if track.bypass { muted } else { fg },
                                11.,
                            );
                            if !self.fx.master && shown != dst {
                                let source = &mut self.p.tracks[shown];
                                let link = if master { source.routing.to_master() } else { source.routing.main() == Some(dst) }
                                    || source.routing.sends.iter().any(|e| e.0 == dst);
                                let rr = Rect::from_center_size(
                                    pos2(x + 17., r.bottom() - 17.),
                                    vec2(23., 20.),
                                );
                                let btn = ui
                                    .interact(rr, id.with("send"), Sense::click_and_drag())
                                    .on_hover_cursor(if link {
                                        CursorIcon::ResizeVertical
                                    } else {
                                        CursorIcon::PointingHand
                                    });
                                let send = source.routing.sends.iter_mut().find(|e| e.0 == dst);
                                if link {
                                    let (amount, ink) = if let Some((_, g, side)) = send {
                                        let old = *g;
                                        if btn.dragged() {
                                            *g = (*g - btn.drag_delta().y * 0.012).clamp(0., 2.);
                                        }
                                        *g = (*g + crate::navigation::turn(&btn) * 0.05).clamp(0., 2.);
                                        self.changed |= old != *g;
                                        (*g, if *side { PAL[3] } else { ac })
                                    } else {
                                        (1., ac)
                                    };
                                    let center = rr.center();
                                    p.circle_filled(center, 9., bg);
                                    arc(&p, center, 9., 2.35, 7.07, muted.gamma_multiply(0.38));
                                    let angle = 2.35 + amount * 2.36;
                                    arc(&p, center, 9., 2.35, angle, ink);
                                    p.line_segment(
                                        [center, center + Vec2::angled(angle) * 6.],
                                        (1.7, ink),
                                    );
                                    btn.clone().on_hover_text(
                                        if source.routing.sends.iter().any(|e| e.0 == dst) {
                                            format!(
                                                "Send {:.0}% • Drag to adjust, click to disconnect",
                                                amount * 100.
                                            )
                                        } else if master {
                                            "Goes to the Master  ·  Click to disconnect".into()
                                        } else {
                                            "Main output • right-click to route".into()
                                        },
                                    );
                                } else {
                                    text(
                                        &p,
                                        rr.center(),
                                        egui_phosphor::regular::ARROW_UP,
                                        if btn.hovered() { ac } else { muted },
                                        14.,
                                    );
                                    btn.clone().on_hover_text(if master {
                                        "Not connected to the Master  ·  Click to connect"
                                    } else {
                                        "Send audio • right-click for routing or sidechain"
                                    });
                                }
                                if btn.clicked() {
                                    route = Some((dst, if master && link { crate::project::CUT_OFF } else if link || master { 0 } else { 2 }));
                                }
                                btn.context_menu(|ui| {
                                    ui.strong(crate::lang::own(&source.name));
                                    ui.separator();
                                    if master {
                                        let (name, kind) = if link { ("Disconnect", crate::project::CUT_OFF) } else { ("Route to Master", 0) };
                                        if ui.key_button(name).clicked() {
                                            route = Some((dst, kind));
                                            ui.close_menu();
                                        }
                                    } else {
                                        for (kind, name) in [
                                            (1, "Put inside as a subtrack"),
                                            (2, "Send a copy"),
                                            (3, "Sidechain to this track"),
                                            (0, "Disconnect"),
                                        ] {
                                            if ui.key_button(name).clicked() {
                                                route = Some((dst, kind));
                                                ui.close_menu();
                                            }
                                        }
                                        if let Some((_, g, _)) =
                                            source.routing.sends.iter_mut().find(|e| e.0 == dst)
                                        {
                                            self.changed |= ui
                                                .add(Slider::new(g, 0.0..=2.).text("Level"))
                                                .changed();
                                        }
                                    }
                                });
                            } else if !master {
                                let br = Rect::from_center_size(
                                    pos2(x + 17., r.bottom() - 17.),
                                    vec2(24., 21.),
                                );
                                p.rect_filled(br, 6, lit(ui, 0.1));
                                text(&p, br.center(), "+", ac, 15.);
                                if ui
                                    .interact(br, id.with("child"), Sense::click())
                                    .on_hover_text("Add subtrack")
                                    .clicked()
                                {
                                    route = Some((dst, 4));
                                }
                            }
                            let level = if master {
                                let db = 20. * self.meter.max(0.00001).log10();
                                text(
                                    &p,
                                    pos2(x, y + 50.),
                                    if db < -80. {
                                        "—".into()
                                    } else {
                                        format!("{db:.1} dB")
                                    },
                                    ac,
                                    14.,
                                );
                                self.changed |= fader(
                                    ui,
                                    fr,
                                    id.with(1),
                                    &mut self.p.master,
                                    1.5,
                                    self.meter,
                                    ac,
                                    usize::MAX,
                                );
                                text(&p, pos2(x, r.bottom() - 41.), "Out 1/2", muted, 11.);
                                self.p.master
                            } else {
                                let t = &mut self.p.tracks[i - 1];
                                let peak = self.peaks.get(i - 1).copied().unwrap_or_default();
                                self.changed |= knob(
                                    ui,
                                    pos2(x - 17., y + 50.),
                                    &mut t.pan,
                                    c,
                                    id.with("pan"),
                                    false,
                                    i - 1,
                                );
                                let mut stereo = 1. - t.width;
                                if knob(
                                    ui,
                                    pos2(x + 17., y + 50.),
                                    &mut stereo,
                                    ac,
                                    id.with("width"),
                                    true,
                                    i - 1,
                                ) {
                                    t.width = 1. - stereo;
                                    self.changed = true;
                                }
                                text(&p, pos2(x - 17., y + 71.), "Pan", muted, 10.);
                                text(&p, pos2(x + 17., y + 71.), "Width", muted, 10.);
                                self.changed |=
                                    fader(ui, fr, id.with(1), &mut t.level, 2., peak, c, i - 1);
                                for (j, on) in [&mut t.mute, &mut t.solo].into_iter().enumerate() {
                                    let br = Rect::from_center_size(
                                        pos2(x + if j == 0 { -16. } else { 16. }, r.bottom() - 42.),
                                        vec2(29., 21.),
                                    );
                                    let b = ui
                                        .interact(br, id.with(("switch", j)), Sense::click())
                                        .on_hover_text(if j == 0 { "Mute" } else { "Solo" });
                                    if b.clicked() {
                                        *on = !*on;
                                        self.changed = true
                                    }
                                    p.rect_filled(
                                        br,
                                        6,
                                        if *on {
                                            PAL[if j == 0 { 7 } else { 2 }]
                                        } else {
                                            lit(ui, if b.hovered() { 0.2 } else { 0.1 })
                                        },
                                    );
                                    text(
                                        &p,
                                        br.center(),
                                        if j == 0 { "M" } else { "S" },
                                        if *on { Color32::BLACK } else { fg },
                                        11.,
                                    );
                                }
                                t.level
                            };
                            let at = pos2(x, if master { y + 70. } else { r.bottom() - 68. });
                            p.rect_filled(Rect::from_center_size(at, vec2(54., 17.)), 5, crate::looks::deep(ui));
                            p.text(
                                at,
                                Align2::CENTER_CENTER,
                                if level < 0.0001 { "-inf".into() } else { format!("{:+.1} dB", 20. * level.log10()) },
                                FontId::proportional(10.5),
                                if level > 1.0001 { crate::ui::level_color(0.7) } else { fg.gamma_multiply(0.8) },
                            );
                        }
                        let clip = ui.clip_rect();
                        self.co_strips(ui, clip);
                        if !self.fx.master && self.sel < self.p.tracks.len() {
                            let y = area.bottom() - 38.;
                            let place = |i: usize| {
                                let i = self.p.strip_of(i);
                                mains.iter().position(|&k| k == i).unwrap_or(0) as f32
                            };
                            let x = area.min.x + w * (place(shown) + 1.5) + 14.;
                            let p = ui.painter_at(area);
                            let src = &self.p.tracks[shown];
                            for (j, _, key) in
                                src.routing
                                    .edges()
                                    .chain(src.routing.to_master().then_some((
                                        usize::MAX,
                                        1.,
                                        false,
                                    )))
                            {
                                let end = area.min.x
                                    + w * (if j == usize::MAX { 0.5 } else { place(j) + 1.5 })
                                    + 14.;
                                let ink = if key { PAL[3] } else { ac };
                                let sink = y + 23. + ((end - x).abs() / w).min(9.) * 1.35;
                                let path = [
                                    pos2(x, y + 9.),
                                    pos2(x, sink),
                                    pos2(end, sink),
                                    pos2(end, y + 9.),
                                ];
                                p.add(Shape::CubicBezier(epaint::CubicBezierShape::from_points_stroke(
                                    path,
                                    false,
                                    Color32::TRANSPARENT,
                                    Stroke::new(5_f32, ink.gamma_multiply(0.16)),
                                )));
                                p.add(Shape::CubicBezier(
                                    epaint::CubicBezierShape::from_points_stroke(
                                        path,
                                        false,
                                        Color32::TRANSPARENT,
                                        Stroke::new(1.6_f32, ink),
                                    ),
                                ));
                            }
                        }
                        if let Some((r, spot, c)) = marked {
                            crate::moves::mark(ui.painter(), r, spot, true, c);
                        }
                        if area.width() + 62. < busw {
                            let r =
                                Rect::from_min_size(area.right_top() + vec2(10., 0.), vec2(44., h - 23.));
                            let b = ui
                                .interact(r, ui.id().with("addbus"), Sense::click())
                                .on_hover_text("Add a track to the Mixer only, for a bus or a reverb");
                            ui.painter().rect_stroke(
                                r,
                                9,
                                (1., muted.gamma_multiply(0.3)),
                                StrokeKind::Inside,
                            );
                            text(
                                ui.painter(),
                                r.center(),
                                "+",
                                if b.hovered() { ac } else { muted },
                                22.,
                            );
                            if b.clicked() {
                                self.bus_track()
                            }
                        }
                    });
            });
            if let Some(i) = pick {
                self.focus_track(i)
            }
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width(fxw - 10.);
                self.slots(ui, fxw);
            });
        });
        if let Some((file, i)) = preset {
            self.load_preset(file, Some(i));
            return;
        }
        if let Some((i, spot)) = place {
            self.place_track(i, spot);
            return;
        }
        if let Some((i, j, dest)) = slot_to {
            self.send_slot(i, j, dest);
            return;
        }
        if let Some((i, dest, whole)) = chain_to {
            self.send_chain(i, dest, whole);
            return;
        }
        if let Some((i, cmd)) = track_cmd {
            self.track_command(i, cmd);
            return;
        }
        if let Some((dst, kind)) = route {
            if kind == 4 {
                self.add_child(dst);
            } else if self.p.route(shown, dst, kind) {
                self.wire_sidechain(dst);
                if kind != 3 && dst != usize::MAX && self.p.make_bus(dst) {
                    self.status = "This track is only in the Mixer now".into();
                }
                if kind == crate::project::CUT_OFF {
                    self.status = "This track no longer goes to the Master".into();
                }
                self.changed = true;
            } else if kind == 1 {
                self.notice =
                    Some("Subtracks have one level. A track with subtracks stays on top.".into());
            } else {
                self.notice = Some("Connection blocked to prevent feedback.".into());
            }
        }
        if rename {
            self.rename_track()
        }
        if let Some((i, d)) = reorder {
            self.reorder_all(i, d)
        }
    }
}
