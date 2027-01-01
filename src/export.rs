// Export window: choose, watch, done.
use super::*;
use crate::ui::{rgb, sub, StudioButton as _, PAL};
use egui::*;
use egui_phosphor::regular as icon;

const HINTS: [&str; 11] = [
    "Full quality, for mastering",
    "Small, plays anywhere",
    "Small and open",
    "Full quality, half the size",
    "Small, for web and phones",
    "For Apple devices",
    "Smallest, for the web",
    "Full quality, for Mac studios",
    "Full quality, for Apple",
    "Full quality, archive",
    "Your video with this mix",
];
// Samples per second and bits of each quality.
pub const LEVELS: [(u32, u16); 4] = [(32000, 16), (44100, 16), (48000, 24), (96000, 24)];
// Audio kilobits per second for stereo material. Lossless codecs land near 60% of PCM.
fn rate(format: usize, quality: usize, hz: u32, bits: u16, mono: bool) -> f32 {
    let q = quality.min(3);
    let pcm = |bits: u16| hz as f32 * bits as f32 * if mono { 1. } else { 2. } / 1000.;
    match format {
        0 => pcm(bits),
        7 => pcm(24),
        3 | 8 | 9 => pcm(24) * 0.6,
        2 => [80., 128., 224., 500.][q],
        6 => [64., 112., 160., 256.][q],
        _ => [96., 160., 256., 320.][q],
    }
}
pub fn toggle(ui: &mut Ui, on: &mut bool, label: &str, c: Color32) -> Response {
    let font = FontId::proportional(13.5);
    let text = ui
        .painter()
        .layout_no_wrap(label.into(), font, ui.visuals().text_color());
    let (r, b) = ui.allocate_exact_size(vec2(text.size().x + 46., 25.), Sense::click());
    if b.clicked() {
        *on = !*on;
    }
    let t = ui.ctx().animate_bool_with_time(b.id, *on, 0.15);
    let p = ui.painter();
    let s = Rect::from_center_size(r.left_center() + vec2(17., 0.), vec2(32., 18.));
    p.rect_filled(s, 9, ui.visuals().extreme_bg_color);
    if !ui.visuals().dark_mode {
        // White on white does not show without this.
        p.rect_filled(s, 9, ui.visuals().text_color().gamma_multiply(0.3 * (1. - t)));
    }
    p.rect_filled(s, 9, c.gamma_multiply(t));
    p.circle_filled(
        pos2(s.left() + 9. + 14. * t, s.center().y),
        6.5,
        rgb(240, 243, 248),
    );
    p.galley(
        pos2(r.left() + 42., r.center().y - text.size().y / 2.),
        text,
        ui.visuals().text_color(),
    );
    b.on_hover_cursor(CursorIcon::PointingHand)
}
// Equal-width options. Returns the option that was clicked.
pub fn segments(ui: &mut Ui, names: &[&str], on: usize, width: f32, c: Color32) -> Option<usize> {
    let mut hit = None;
    let (all, _) = ui.allocate_exact_size(vec2(width, 32.), Sense::hover());
    ui.painter()
        .rect_filled(all, 10, ui.visuals().extreme_bg_color);
    let w = width / names.len() as f32;
    let id = ui.id().with(("segments", names[0], names.len()));
    let at = ui.ctx().animate_value_with_time(id, on as f32, 0.16);
    if on < names.len() {
        let r = Rect::from_min_size(all.min + vec2(at * w, 0.), vec2(w, 32.)).shrink(3.);
        ui.painter().rect_filled(r, 8, crate::ui::lit(ui));
        ui.painter().hline(r.x_range().shrink(r.width() * 0.32), r.bottom() - 1., (2., c));
    }
    for (i, name) in names.iter().enumerate() {
        let r = Rect::from_min_size(all.min + vec2(i as f32 * w, 0.), vec2(w, 32.));
        let b = ui
            .interact(r, id.with(i), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            *name,
            FontId::proportional(13.),
            if i == on || b.hovered() {
                ui.visuals().text_color()
            } else {
                sub(ui)
            },
        );
        if b.clicked() {
            hit = Some(i);
        }
    }
    hit
}
fn card(ui: &mut Ui, i: usize, on: bool, size: Vec2, c: Color32) -> bool {
    let (r, b) = ui.allocate_exact_size(size, Sense::click());
    let t = ui.ctx().animate_bool_with_time(b.id, on, 0.16);
    let hot = ui
        .ctx()
        .animate_bool_with_time(b.id.with("hot"), b.hovered(), 0.12);
    let p = ui.painter();
    p.rect_filled(r, 10, ui.visuals().extreme_bg_color);
    p.rect_filled(r, 10, c.gamma_multiply(0.05 * hot + 0.17 * t));
    p.rect_stroke(
        r,
        10,
        (
            1. + 0.5 * t,
            c.gamma_multiply((0.10 + 0.25 * hot + 0.9 * t).min(1.)),
        ),
        StrokeKind::Inside,
    );
    let name = video::FORMATS[i].0;
    p.text(
        r.left_top() + vec2(13., 11.),
        Align2::LEFT_TOP,
        name,
        FontId::proportional(16.),
        ui.visuals().text_color(),
    );
    p.text(
        r.left_bottom() + vec2(13., -11.),
        Align2::LEFT_BOTTOM,
        HINTS[i],
        FontId::proportional(11.),
        sub(ui),
    );
    if t > 0. {
        let at = r.right_top() + vec2(-16., 18.);
        p.circle_filled(at, 7.5 * t, c);
        if t > 0.7 {
            p.text(
                at,
                Align2::CENTER_CENTER,
                icon::CHECK,
                FontId::proportional(10.),
                rgb(22, 24, 28),
            );
        }
    }
    b.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
pub fn wide(ui: &mut Ui, label: String, width: f32, c: Color32) -> Response {
    let (r, b) = ui.allocate_exact_size(vec2(width, 42.), Sense::click());
    let hot = ui.ctx().animate_bool_with_time(b.id, b.hovered(), 0.12);
    let press = b.is_pointer_button_down_on() as u8 as f32;
    let r = r.shrink(press);
    let p = ui.painter();
    p.rect_filled(r, 10, c);
    p.rect_filled(r, 10, Color32::from_white_alpha((28. * hot) as u8));
    p.text(
        r.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(15.),
        rgb(22, 24, 28),
    );
    b.on_hover_cursor(CursorIcon::PointingHand)
}
fn clock(s: f32) -> String {
    let s = s.max(0.).round() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

impl Studio {
    pub fn export_window(&mut self, ctx: &Context) {
        let ac = self.accent();
        let mut open = self.export;
        let w = 520f32.min(ctx.screen_rect().width() - 60.);
        crate::dialogs::Sheet::new("export", icon::EXPORT, "Export")
            .width(w)
            .show(ctx, ac, &mut open, |ui| {
                if self.job.is_some() {
                    self.export_progress(ui, w, ac);
                } else if self.outcome.is_some() {
                    self.export_done(ui, w, ac);
                } else {
                    let tall = (ctx.screen_rect().height() - 170.).max(240.);
                    ScrollArea::vertical()
                        .max_height(tall)
                        .min_scrolled_height(tall)
                        .show(ui, |ui| self.export_options(ui, w, ac));
                }
            });
        if self.export && !open {
            self.outcome = None;
        }
        self.export &= open;
    }
    // A song ends with its last clip. With its video, it stays as long as the Playlist.
    pub fn export_bars(&self) -> usize {
        let film = self.format == 10 || self.format == 0 && self.video.as_ref().is_some_and(|v| v.mux);
        if film || self.zone.is_some() {
            self.p.bars
        } else {
            self.p.played_bars()
        }
    }
    fn export_options(&mut self, ui: &mut Ui, w: f32, ac: Color32) {
        let video = self.video.is_some() && self.zone.is_none();
        if self.format == 10 && !video {
            self.format = 0;
        }
        let seconds = self
            .zone
            .map_or(self.export_bars() as f32 * 240. / self.p.bpm, |(a, b)| {
                (b - a) * 15. / self.p.bpm
            });
        let total = seconds
            + if self.tail && self.zone.is_none() {
                3.
            } else {
                0.
            };
        ui.add_space(4.);
        ui.label(RichText::new(&self.p.title).size(22.).strong());
        ui.weak(format!(
            "{}   ·   {}",
            if self.zone.is_some() {
                "Selected range"
            } else {
                "Whole song"
            },
            clock(total)
        ));
        ui.add_space(10.);
        ui.spacing_mut().item_spacing = vec2(8., 8.);
        let size = vec2((w - 8.) / 2., 62.);
        let mut cards = vec![0, 1, 3, 2];
        if video {
            cards.push(10);
        }
        if !cards.contains(&self.format) {
            cards.push(self.format);
        }
        for row in cards.chunks(2) {
            ui.horizontal(|ui| {
                for &i in row {
                    if card(ui, i, self.format == i, size, ac) {
                        self.format = i;
                    }
                }
                if row.len() == 1 {
                    ui.vertical(|ui| {
                        ui.add_space(18.);
                        self.more_formats(ui);
                    });
                }
            });
        }
        if cards.len() % 2 == 0 {
            self.more_formats(ui);
        }
        ui.add_space(6.);
        if let Some(q) = segments(ui, &["Low", "Medium", "High", "Best"], self.quality, w, ac) {
            self.quality = q;
        }
        // Nothing here grows past what a song needs: the best is near 70 MB for two minutes.
        (self.hz, self.bits) = LEVELS[self.quality.min(3)];
        let kbps = rate(self.format, self.quality, self.hz, self.bits, self.mono);
        ui.horizontal(|ui| {
            ui.weak(["For a quick listen", "Like a CD", "For streaming and friends", "For mastering and release"][self.quality.min(3)]);
            if self.format != 10 {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mb = kbps * total / 8000.;
                    ui.label(if mb < 0.95 {
                        "Less than 1 MB".into()
                    } else {
                        format!("About {mb:.0} MB")
                    });
                });
            }
        });
        ui.add_space(4.);
        toggle(ui, &mut self.norm, "Make it as loud as it can go", ac)
            .on_hover_text("Normalize: raises the whole mix until its peak reaches full level");
        if self.zone.is_none() {
            toggle(ui, &mut self.tail, "Let echoes ring out for 3 s", ac)
                .on_hover_text("Adds 3 seconds after the last bar");
        }
        toggle(ui, &mut self.dry[0], "Save without mixer effects", ac)
            .on_hover_text("Leaves out the effects of every track. Volume and pan stay");
        toggle(ui, &mut self.dry[1], "Save without master effects", ac)
            .on_hover_text("Leaves out the effects of the Master. Its volume stays");
        if self.format == 0 {
            toggle(ui, &mut self.stems, "Also save each track separately", ac)
                .on_hover_text("One WAV per track, next to the mix. With tracks in solo, only those");
            if self.zone.is_none() {
                if let Some(v) = &mut self.video {
                    toggle(ui, &mut v.mux, "Also save the video with this audio", ac)
                        .on_hover_text("MKV with the original picture");
                }
            }
        }
        ui.add_space(6.);
        if wide(
            ui,
            format!("Export {}", video::FORMATS[self.format].0),
            w,
            ac,
        )
        .clicked()
        {
            self.render();
        }
        ui.add_space(2.);
    }
    fn more_formats(&mut self, ui: &mut Ui) {
        ComboBox::from_id_salt("formats")
            .width(150.)
            .selected_text("More formats")
            .show_ui(ui, |ui| {
                for i in [4, 5, 6, 7, 8, 9] {
                    ui.choice(&mut self.format, i, video::FORMATS[i].0)
                        .on_hover_text(HINTS[i]);
                }
            });
    }
    fn export_progress(&mut self, ui: &mut Ui, w: f32, ac: Color32) {
        let u = render::done();
        let mixing = u < 1.;
        ui.add_space(26.);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(if mixing {
                    format!("{:.0}%", u * 100.)
                } else {
                    "Almost there".into()
                })
                .size(34.)
                .strong(),
            );
            ui.weak(if mixing {
                "Mixing your song"
            } else {
                "Writing the file"
            });
        });
        ui.add_space(18.);
        let (r, b) = ui.allocate_exact_size(vec2(w, 8.), Sense::hover());
        let p = ui.painter_at(r);
        p.rect_filled(r, 10, ui.visuals().extreme_bg_color);
        let time = ui.input(|i| i.time) as f32;
        if mixing {
            let shown = ui.ctx().animate_value_with_time(b.id, u, 0.2);
            let bar = Rect::from_min_size(r.min, vec2(r.width() * shown.max(0.015), 8.));
            p.rect_filled(bar, 10, ac);
            // A soft highlight travels along the finished part.
            let x = bar.left() + (time * 0.7).fract() * (bar.width() + 90.) - 45.;
            for k in 0..30 {
                let d = (k as f32 - 15.) / 15.;
                let at = x + d * 45.;
                if bar.x_range().contains(at) {
                    p.vline(
                        at,
                        bar.y_range(),
                        (3., Color32::from_white_alpha(((1. - d.abs()) * 60.) as u8)),
                    );
                }
            }
        } else {
            let x = r.left() + (time * 1.7).sin() * 0.5 * (r.width() - 130.) + r.width() / 2.;
            p.rect_filled(
                Rect::from_center_size(pos2(x, r.center().y), vec2(130., 8.)),
                4,
                ac,
            );
        }
        ui.add_space(18.);
        ui.vertical_centered(|ui| {
            if ui.enabled_button(mixing, Button::new("Cancel")).clicked() {
                render::cancel();
            }
        });
        ui.add_space(12.);
        ui.ctx().request_repaint_after(Duration::from_millis(16));
    }
    fn export_done(&mut self, ui: &mut Ui, w: f32, ac: Color32) {
        let Some(result) = self.outcome.clone() else {
            return;
        };
        let ok = result.is_ok();
        let c = if ok { rgb(80, 224, 164) } else { PAL[7] };
        ui.add_space(20.);
        let (r, b) = ui.allocate_exact_size(vec2(w, 74.), Sense::hover());
        let id = b.id.with("start");
        let now = ui.input(|i| i.time);
        let start = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || now));
        // The same place shows a later export too, so forget an old start time.
        let u = ((now - start) as f32 / 0.45).clamp(0., 1.);
        let back = 1. + 2.7 * (u - 1.).powi(3) + 1.7 * (u - 1.).powi(2);
        let p = ui.painter();
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            if ok { icon::CHECK } else { icon::X },
            FontId::proportional((30. * back).max(1.)),
            c,
        );
        if u < 1. {
            ui.ctx().request_repaint();
        }
        ui.add_space(10.);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(if ok {
                    "Export finished"
                } else {
                    "Export did not finish"
                })
                .size(16.)
                .strong(),
            );
            match &result {
                Ok(text) => {
                    ui.label(
                        self.export_path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string(),
                    );
                    let detail = text
                        .strip_prefix(&self.export_path.display().to_string())
                        .unwrap_or(text);
                    ui.weak(detail.trim());
                }
                Err(text) => {
                    ui.label(text);
                }
            }
        });
        ui.add_space(18.);
        let mut again = false;
        let mut close = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            let half = (w - 8.) / 2.;
            if ok {
                if wide(ui, "Show in folder".into(), half, ac).clicked() {
                    use std::os::windows::process::CommandExt;
                    // Explorer wants the quotes after the comma, not around the whole argument.
                    let _ = std::process::Command::new("explorer.exe")
                        .raw_arg(format!("/select,\"{}\"", self.export_path.display()))
                        .spawn();
                }
            } else {
                again = wide(ui, "Try again".into(), half, ac).clicked();
            }
            close = ui
                .add_sized([half, 42.], Button::new("Close").corner_radius(8))
                .clicked();
        });
        if again || close {
            ui.data_mut(|d| d.remove::<f64>(id));
            self.outcome = None;
            self.export = again;
        }
        ui.add_space(4.);
    }
}
#[test]
fn an_export_ends_with_the_music() {
    let mut p = Project::demo();
    for t in &mut p.tracks {
        t.clips.clear();
    }
    (p.bpm, p.bars) = (120., 210);
    assert_eq!(p.played_bars(), 210, "an empty song keeps its length");
    p.tracks[0].clips = vec![Clip::new(0., 16., 0), Clip::new(2368., 16., 0), Clip::new(3200., 16., 0)];
    p.tracks[0].clips[2].muted = true;
    p.tracks[1].clips = vec![Clip::new(3000., 16., 0)];
    p.tracks[1].mute = true;
    assert_eq!(p.played_bars(), 149);
    p.tracks[0].clips[1].len = 17.;
    assert_eq!(p.played_bars(), 150);
    // The file is as long as the music and 3 more seconds for the echoes.
    p.tracks[0].clips.truncate(1);
    p.bars = p.played_bars();
    let file = std::env::temp_dir().join(format!("rustle-length-{}.wav", std::process::id()));
    crate::render::section(&p, &file, 32000, 16, true, false, true, None).unwrap();
    let size = std::fs::metadata(&file).unwrap().len();
    let _ = std::fs::remove_file(&file);
    assert!((320000..321000).contains(&size), "{size}");
}
#[test]
fn size_estimate_matches_pcm() {
    // One second of 48 kHz 24-bit stereo is 288000 bytes.
    assert_eq!(rate(0, 2, 48000, 24, false) * 1000. / 8., 288000.);
    assert_eq!(rate(0, 2, 48000, 24, true) * 1000. / 8., 144000.);
    assert_eq!(clock(125.4), "2:05");
    // Two minutes in the best quality.
    let [low, medium, high, best] = LEVELS.map(|(hz, bits)| rate(0, 3, hz, bits, false) * 120. / 8000.);
    assert!(low < medium && medium < high && high < best && (65. ..72.).contains(&best), "{best}");
}
