// Color themes of the whole app. The main color can always be changed on its own.
use super::*;
use crate::ui::{rgb, PAL};
use egui::*;

pub struct Theme {
    pub name: &'static str,
    pub light: bool,
    pub panel: Color32,
    // Wells, lists and the space behind the clips.
    pub back: Color32,
    pub button: Color32,
    pub ink: Color32,
    pub accent: Color32,
}
const fn theme(
    name: &'static str,
    light: bool,
    panel: Color32,
    back: Color32,
    button: Color32,
    ink: Color32,
    accent: Color32,
) -> Theme {
    Theme { name, light, panel, back, button, ink, accent }
}
// The first four keep their places: older settings remember them by number.
#[rustfmt::skip]
pub const THEMES: [Theme; 15] = [
    theme("Graphite", false, rgb(40, 45, 52), rgb(24, 27, 32), rgb(32, 36, 43), rgb(224, 230, 242), rgb(255, 159, 104)),
    theme("Charcoal", false, rgb(23, 23, 23), rgb(10, 10, 10), rgb(42, 42, 42), rgb(228, 228, 230), rgb(249, 202, 100)),
    theme("Plum", false, rgb(39, 31, 45), rgb(22, 16, 30), rgb(63, 47, 74), rgb(234, 226, 242), rgb(208, 142, 255)),
    theme("Light", true, rgb(248, 248, 248), rgb(255, 255, 255), rgb(230, 230, 230), rgb(38, 42, 50), rgb(242, 128, 66)),
    theme("Midnight", false, rgb(24, 31, 52), rgb(13, 17, 31), rgb(35, 45, 74), rgb(219, 228, 250), rgb(104, 157, 255)),
    theme("Ocean", false, rgb(19, 46, 54), rgb(10, 27, 33), rgb(28, 64, 74), rgb(216, 240, 243), rgb(63, 211, 208)),
    theme("Forest", false, rgb(30, 43, 35), rgb(16, 25, 20), rgb(43, 61, 50), rgb(224, 238, 226), rgb(126, 211, 126)),
    theme("Wine", false, rgb(51, 27, 35), rgb(29, 14, 19), rgb(74, 39, 50), rgb(246, 226, 231), rgb(255, 108, 132)),
    theme("Coffee", false, rgb(48, 39, 33), rgb(28, 22, 18), rgb(67, 55, 46), rgb(242, 232, 220), rgb(226, 170, 112)),
    theme("Arctic", false, rgb(52, 61, 76), rgb(36, 43, 55), rgb(66, 77, 95), rgb(232, 238, 246), rgb(140, 206, 226)),
    theme("Neon", false, rgb(29, 18, 51), rgb(14, 8, 28), rgb(49, 29, 84), rgb(241, 229, 255), rgb(255, 88, 196)),
    theme("Black", false, rgb(8, 8, 9), rgb(0, 0, 0), rgb(27, 27, 30), rgb(232, 233, 236), rgb(89, 190, 255)),
    theme("Paper", true, rgb(243, 236, 222), rgb(252, 247, 237), rgb(226, 216, 197), rgb(66, 54, 41), rgb(203, 122, 62)),
    theme("Rose", true, rgb(250, 233, 238), rgb(255, 246, 248), rgb(240, 212, 221), rgb(77, 41, 54), rgb(229, 101, 140)),
    theme("Mint", true, rgb(226, 242, 236), rgb(243, 252, 248), rgb(202, 227, 217), rgb(31, 62, 53), rgb(52, 176, 140)),
];
// Values of `Prefs::accent` after the eight colors of the palette.
pub const OWN: usize = 8;
pub const PICKED: usize = 9;

// Buttons write in dark ink on the main color, so a very dark one is lifted.
fn readable(c: [u8; 3]) -> Color32 {
    let mut c = c.map(|v| v as f32);
    let luma = c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;
    if luma < 115. {
        let up = (115. - luma) / (255. - luma);
        c = c.map(|v| v + (255. - v) * up);
    }
    let [r, g, b] = c.map(|v| v.round() as u8);
    Color32::from_rgb(r, g, b)
}

impl Prefs {
    pub fn look(&self) -> usize {
        match THEMES.get(self.theme) {
            Some(t) if t.light == self.light => self.theme,
            _ if self.light => 3,
            _ => 0,
        }
    }
    pub fn color(&self) -> Color32 {
        match self.accent {
            OWN => THEMES[self.look()].accent,
            PICKED => readable(self.tint),
            i => PAL[i % 8],
        }
    }
    pub fn wear(&mut self, i: usize) {
        self.theme = i;
        self.light = THEMES[i].light;
        self.accent = OWN;
    }
    pub fn visuals(&self) -> Visuals {
        let t = &backdrop::dress_theme(&self.skin.safe(), &THEMES[self.look()]);
        let mut vis = if t.light { Visuals::light() } else { Visuals::dark() };
        // The plain light theme is the one that egui brings.
        if t.name != "Light" || self.skin.safe().washed > 0. {
            vis.panel_fill = t.panel;
            vis.extreme_bg_color = t.back;
            // Rails and wells have to show on the panel.
            vis.widgets.inactive.bg_fill = if t.light {
                t.panel.lerp_to_gamma(t.ink, 0.14)
            } else {
                t.panel.lerp_to_gamma(t.back, 0.6)
            };
            if t.back == Color32::BLACK {
                vis.widgets.inactive.bg_fill = t.button;
            }
            vis.widgets.inactive.weak_bg_fill = t.button;
            vis.override_text_color = Some(t.ink);
            let edge = if t.light { 0.12 } else { 0.05 };
            vis.widgets.noninteractive.bg_stroke =
                Stroke::new(1f32, t.panel.lerp_to_gamma(t.ink, edge));
            vis.window_fill = if t.light {
                t.panel
            } else {
                t.panel.lerp_to_gamma(Color32::WHITE, 0.02)
            };
        }
        vis
    }
}
// Graphs are dark in every theme, tinted like the rest of a dark one.
pub fn deep(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        ui.visuals().extreme_bg_color.lerp_to_gamma(Color32::BLACK, 0.24)
    } else {
        rgb(18, 21, 26)
    }
}

#[test]
fn themes_are_readable() {
    let luma = |c: Color32| {
        let v = |x: u8| (x as f32 / 255.).powf(2.2);
        0.2126 * v(c.r()) + 0.7152 * v(c.g()) + 0.0722 * v(c.b())
    };
    let contrast = |a: Color32, b: Color32| {
        let (a, b) = (luma(a), luma(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    };
    let mut p = Prefs::default();
    for (i, t) in THEMES.iter().enumerate() {
        p.wear(i);
        assert_eq!((p.look(), p.color()), (i, t.accent));
        for back in [t.panel, t.back, t.button] {
            assert!(contrast(t.ink, back) > 7., "{} {}", t.name, contrast(t.ink, back));
        }
        assert!(contrast(t.accent, rgb(26, 23, 22)) > 4.5, "{}", t.name);
        assert!(THEMES[..i].iter().all(|o| o.name != t.name));
    }
    // Another main color stays when nothing else changes, and a black one can be read.
    p.accent = 4;
    assert_eq!(p.color(), PAL[4]);
    (p.accent, p.tint) = (PICKED, [0; 3]);
    assert!(contrast(p.color(), rgb(26, 23, 22)) > 2.5);
    // Settings saved by older versions.
    let old: Prefs = serde_json::from_str(r#"{"light":true,"theme":3,"accent":5}"#).unwrap();
    assert_eq!((old.look(), old.color()), (3, PAL[5]));
}
