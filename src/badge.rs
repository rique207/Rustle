// The symbol of a track. Nothing chosen means the one that fits its sound.
use crate::{dialogs::Sheet, launch::main_button, Studio};
use eframe::egui::*;
use egui_phosphor::regular as icon;

// Songs keep the names, so the order here may change.
const ALL: [(&str, &str); 39] = [
    ("keys", icon::PIANO_KEYS),
    ("mic", icon::MICROPHONE_STAGE),
    ("singer", icon::USER_SOUND),
    ("guitar", icon::GUITAR),
    ("drums", icon::GRID_FOUR),
    ("clap", icon::HANDS_CLAPPING),
    ("metronome", icon::METRONOME),
    ("bell", icon::BELL),
    ("wave", icon::WAVEFORM),
    ("sine", icon::WAVE_SINE),
    ("saw", icon::WAVE_SAWTOOTH),
    ("square", icon::WAVE_SQUARE),
    ("pulse", icon::PULSE),
    ("note", icon::MUSIC_NOTE),
    ("notes", icon::MUSIC_NOTES),
    ("vinyl", icon::VINYL_RECORD),
    ("tape", icon::CASSETTE_TAPE),
    ("radio", icon::RADIO),
    ("speaker", icon::SPEAKER_HIFI),
    ("headphones", icon::HEADPHONES),
    ("lightning", icon::LIGHTNING),
    ("fire", icon::FIRE),
    ("bomb", icon::BOMB),
    ("rocket", icon::ROCKET),
    ("wind", icon::WIND),
    ("drop", icon::DROP),
    ("snow", icon::SNOWFLAKE),
    ("cloud", icon::CLOUD),
    ("sun", icon::SUN),
    ("moon", icon::MOON),
    ("planet", icon::PLANET),
    ("star", icon::STAR),
    ("sparkle", icon::SPARKLE),
    ("heart", icon::HEART),
    ("flower", icon::FLOWER),
    ("diamond", icon::DIAMOND),
    ("crown", icon::CROWN),
    ("ghost", icon::GHOST),
    ("skull", icon::SKULL),
];
// 0 is none, and the others count from 1.
pub fn glyph(i: u8) -> Option<&'static str> {
    ALL.get((i as usize).checked_sub(1)?).map(|x| x.1)
}
pub fn name(i: u8) -> &'static str {
    (i as usize).checked_sub(1).and_then(|k| ALL.get(k)).map_or("", |x| x.0)
}
pub fn find(name: &str) -> u8 {
    ALL.iter().position(|x| x.0 == name).map_or(0, |k| k as u8 + 1)
}
// What fits a track by itself.
pub fn usual(t: &crate::project::Track) -> &'static str {
    use crate::project::Sound::*;
    match t.sound {
        Sample => icon::WAVEFORM,
        _ if t.clips.iter().any(|c| c.source.is_some()) => icon::WAVEFORM,
        Kick | Clap | Hat => icon::GRID_FOUR,
        _ => icon::PIANO_KEYS,
    }
}

impl Studio {
    // Name, color and symbol of a track.
    pub fn badge_window(&mut self, ctx: &Context) {
        let mut open = self.fx.rename;
        if !open {
            return;
        }
        let ac = self.accent();
        let t = &mut self.p.tracks[self.sel];
        let mut done = false;
        let c = crate::backdrop::hue(t.color);
        let wide = 328.;
        Sheet::new("track-name", icon::PAINT_BRUSH, "Track").width(wide).show(ctx, ac, &mut open, |ui| {
            let ink = ui.visuals().text_color();
            let sub = crate::ui::sub(ui);
            ui.horizontal(|ui| {
                // How it will look.
                let (r, _) = ui.allocate_exact_size(vec2(40., 40.), Sense::hover());
                ui.painter().rect_filled(r, 11, c.gamma_multiply(0.2));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, glyph(t.icon).unwrap_or_else(|| usual(t)), FontId::proportional(22.), c);
                ui.add_space(4.);
                let r = ui.add(TextEdit::singleline(&mut t.name).font(FontId::proportional(15.)).margin(vec2(11., 10.)).desired_width(wide - 78.));
                if std::mem::take(&mut self.fx.focus) {
                    r.request_focus();
                }
                self.changed |= r.changed();
            });
            ui.add_space(12.);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.;
                for i in 0..crate::ui::PAL.len() {
                    let (r, b) = ui.allocate_exact_size(vec2(wide / 8., 30.), Sense::click());
                    let c = crate::backdrop::hue(i);
                    let on = ui.ctx().animate_bool_with_time(b.id, t.color == i, 0.14);
                    let over = ui.ctx().animate_bool_with_time(b.id.with("over"), b.hovered(), 0.1);
                    ui.painter().circle_filled(r.center(), 8.5 + over, c);
                    ui.painter().circle_stroke(r.center(), 12.5, (1.6 * on, c.gamma_multiply(on)));
                    if b.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        t.color = i;
                        self.changed = true;
                    }
                }
            });
            ui.add_space(12.);
            ui.label(RichText::new("Icon").size(12.).color(sub));
            ui.add_space(2.);
            let cell = wide / 8.;
            for row in 0..(ALL.len() + 1).div_ceil(8) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    for k in row * 8..((row + 1) * 8).min(ALL.len() + 1) {
                        let (r, b) = ui.allocate_exact_size(vec2(cell, 36.), Sense::click());
                        let on = t.icon as usize == k;
                        let over = ui.ctx().animate_bool_with_time(b.id, b.hovered(), 0.1);
                        let tile = Rect::from_center_size(r.center(), vec2(34., 34.));
                        ui.painter().rect_filled(tile, 9, if on { c.gamma_multiply(0.22) } else { ink.gamma_multiply(0.08 * over) });
                        // The first one leaves it to the sound of the track.
                        let text = glyph(k as u8).unwrap_or(icon::PROHIBIT);
                        let ink = if on { c } else { ink.gamma_multiply(0.62 + 0.38 * over) };
                        ui.painter().text(tile.center(), Align2::CENTER_CENTER, text, FontId::proportional(18.), ink);
                        let b = if k == 0 { b.on_hover_text("No icon of its own") } else { b };
                        if b.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            t.icon = k as u8;
                            self.changed = true;
                        }
                    }
                });
            }
            ui.add_space(12.);
            done = main_button(ui, "Done", wide, true, ac).clicked() || ui.input(|a| a.key_pressed(Key::Enter) || a.key_pressed(Key::Escape));
        });
        self.fx.rename = open && !done;
    }
}
