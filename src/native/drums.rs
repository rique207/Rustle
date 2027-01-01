// The drum kits of Vault. Every pad is a small model of what is hit and what hits it:
// heads with their overtones, snare wires, plates of metal, seeds in a shell, and the
// room around them. The kits of a real drummer play recordings of a real set instead.
use super::*;
use crate::native::real::{self, Part};

pub const KEYS: [u8; 17] = [35, 36, 37, 38, 39, 40, 41, 42, 44, 45, 46, 48, 49, 51, 54, 56, 58];
#[derive(Clone, Copy)]
pub struct Kick {
    hz: f32,
    // How far above its pitch it starts, how fast it gets there, and how long it rings.
    drop: f32,
    speed: f32,
    fall: f32,
    // Overtones of a real head. None in a machine.
    skin: f32,
    // Color and strength of the beater.
    beat: (f32, f32),
    drive: f32,
}
#[derive(Clone, Copy)]
pub struct Snare {
    hz: f32,
    fall: f32,
    skin: f32,
    // Strength of the wires, how long they rattle, and their range.
    wires: f32,
    long: f32,
    lo: f32,
    hi: f32,
    crack: f32,
    drive: f32,
}
#[derive(Clone, Copy)]
pub enum Hit {
    Kick(Kick),
    Snare(Snare),
    // Color, tail, people.
    Clap(f32, f32, u8),
    Snap,
    // Lowest partial, seconds, and how much single partials stand out.
    Hat(f32, f32, f32),
    Pedal(f32),
    // Six square waves, as in old machines.
    Squares(f32),
    Crash(f32, f32),
    Ride(f32, f32),
    // Pitch, seconds, how hard the stick sounds.
    Tom(f32, f32, f32),
    // Pitch, seconds, slap.
    Hand(f32, f32, f32),
    Timbale(f32, f32),
    Stick(f32),
    Wood(f32, f32),
    Metal(&'static [(f32, f32, f32)], f32),
    Box8,
    // Color, seconds, and whether it goes back and forth.
    Seeds(f32, f32, bool),
    Jingle(f32),
    Scrape(f32, f32),
    Cuica(f32, f32, f32),
    Log(f32, f32),
    Zap(f32, f32, f32),
    Mouth(f32, f32),
}
use Hit::*;
pub struct Kit {
    pub pads: [(&'static str, Hit); 17],
    // Seconds, size and loudness of the room.
    room: (f32, f32, f32),
    // Push of the whole kit, and the lowpass of an old sampler.
    push: f32,
    dust: f32,
    // Machines hit the same way every time.
    pub exact: bool,
    pub live: Option<Live>,
}
// How a kit plays the recorded set: speed of every drum, and how long it rings.
pub struct Live {
    kick: f32,
    snare: f32,
    toms: f32,
    metal: f32,
    ring: f32,
}
// The recording of a pad, and how fast it turns.
fn live(kit: &Kit, pad: usize) -> Option<(Part, f32)> {
    let l = kit.live.as_ref()?;
    Some(match (pad, kit.pads[pad].1) {
        (0, Kick(_)) => (Part::SoftKick, l.kick),
        (1, Kick(_)) => (Part::Kick, l.kick),
        (2, Stick(_)) => (Part::Stick, l.snare),
        (3, Snare(_)) => (Part::Snare, l.snare),
        (5, Snare(_)) => (Part::Rimshot, l.snare * 1.06),
        (6, Tom(..)) => (Part::LowTom, l.toms),
        // There are two toms; the one in between is the large one, tuned up.
        (9, Tom(..)) => (Part::LowTom, l.toms * 1.27),
        (11, Tom(..)) => (Part::HighTom, l.toms * 1.05),
        (7, Hat(..)) => (Part::Closed, l.metal),
        (8, Pedal(_)) => (Part::Pedal, l.metal),
        (10, Hat(..)) => (Part::Open, l.metal),
        (12, Crash(..)) => (Part::Crash, l.metal),
        (13, Ride(..)) => (Part::Ride, l.metal),
        _ => return None,
    })
}
fn recorded(part: Part, speed: f32, ring: f32, vel: f32, turn: u8) -> Buf {
    let levels = real::takes(part).1;
    let level = ((vel * levels as f32).ceil() as usize).clamp(1, levels) - 1;
    let x = real::hit(part, level, turn as usize);
    let at = |i: isize| x.get(i.max(0) as usize).copied().unwrap_or([0.; 2]);
    let top = loudest(&x);
    let first = x.iter().position(|f| f[0].abs().max(f[1].abs()) > top * 0.3).unwrap_or(0) as f32 / speed;
    let natural = x.len() as f32 / speed;
    let long = (natural * ring.min(1.)) as usize;
    (0..long)
        .map(|i| {
            let t = i as f32 * speed;
            let (k, u) = (t as isize, t.fract());
            let (a, b, c, d) = (at(k - 1), at(k), at(k + 1), at(k + 2));
            // A shorter drum is damped after the stroke, not cut.
            let damp = if ring < 1. { (-4.6 * (1. / ring - 1.) * (i as f32 - first).max(0.) / natural).exp() } else { 1. };
            std::array::from_fn(|s| {
                let (p, q) = ((c[s] - a[s]) * 0.5, (d[s] - b[s]) * 0.5);
                let e = b[s] - c[s];
                (((2. * e + p + q) * u - 3. * e - 2. * p - q) * u * u + p * u + b[s]) * damp
            })
        })
        .collect()
}
const fn kick(hz: f32, drop: f32, speed: f32, fall: f32, skin: f32, beat: (f32, f32), drive: f32) -> Hit {
    Kick(self::Kick { hz, drop, speed, fall, skin, beat, drive })
}
#[allow(clippy::too_many_arguments)]
const fn snare(hz: f32, fall: f32, skin: f32, wires: f32, long: f32, lo: f32, hi: f32, crack: f32, drive: f32) -> Hit {
    Snare(self::Snare { hz, fall, skin, wires, long, lo, hi, crack, drive })
}
const COW: Hit = Metal(&[(587., 0.9, 0.16), (845., 1., 0.2), (1420., 0.3, 0.1), (2160., 0.35, 0.09), (3130., 0.25, 0.06), (4870., 0.12, 0.05)], 0.5);
const CHA: Hit = Metal(&[(905., 1., 0.13), (1315., 0.8, 0.12), (2280., 0.4, 0.08), (3900., 0.25, 0.05)], 0.5);
const AGOGO_LOW: Hit = Metal(&[(662., 1., 0.32), (1015., 0.35, 0.2), (1790., 0.5, 0.22), (2930., 0.3, 0.14), (4480., 0.15, 0.1)], 0.35);
const AGOGO: Hit = Metal(&[(884., 1., 0.3), (1372., 0.35, 0.2), (2390., 0.45, 0.2), (3870., 0.25, 0.12), (5900., 0.12, 0.1)], 0.35);
const TRIANGLE: Hit = Metal(&[(1190., 0.15, 1.2), (2960., 0.5, 2.2), (4410., 0.8, 2.6), (6080., 0.7, 2.), (7930., 0.6, 1.6), (10350., 0.5, 1.2), (12900., 0.3, 0.8)], 0.15);
const BELL: Hit = Metal(&[(930., 1., 0.35), (1640., 0.6, 0.4), (2330., 0.5, 0.35), (3120., 0.35, 0.3), (4700., 0.25, 0.22), (6900., 0.15, 0.15)], 0.4);

pub static STUDIO: Kit = Kit {
    pads: [
        ("Soft kick", kick(50., 0.9, 0.02, 0.34, 0.5, (1300., 0.25), 1.2)),
        ("Kick", kick(54., 1.7, 0.016, 0.36, 0.45, (3300., 0.5), 1.4)),
        ("Rim", Stick(430.)),
        ("Snare", snare(186., 0.2, 0.7, 0.85, 0.24, 1300., 11000., 0.7, 1.2)),
        ("Clap", Clap(1350., 0.16, 4)),
        ("Tight snare", snare(236., 0.12, 0.6, 0.8, 0.14, 2000., 12500., 0.9, 1.2)),
        ("Low tom", Tom(84., 0.75, 0.5)),
        ("Closed hat", Hat(3300., 0.09, 0.45)),
        ("Pedal hat", Pedal(0.07)),
        ("Mid tom", Tom(118., 0.6, 0.5)),
        ("Open hat", Hat(2900., 0.75, 0.45)),
        ("High tom", Tom(160., 0.48, 0.5)),
        ("Crash", Crash(330., 2.3)),
        ("Ride", Ride(480., 1.9)),
        ("Tambourine", Jingle(0.16)),
        ("Cowbell", COW),
        ("Shaker", Seeds(7200., 0.1, false)),
    ],
    room: (0.42, 1., 0.17), push: 1., dust: 0., exact: false, live: Some(Live { kick: 1., snare: 1., toms: 1., metal: 1., ring: 1. }),
};
pub static TAPE: Kit = Kit {
    pads: [
        ("Soft kick", kick(47., 0.7, 0.024, 0.3, 0.5, (900., 0.2), 1.6)),
        ("Kick", kick(51., 1.3, 0.018, 0.3, 0.45, (2100., 0.45), 2.)),
        ("Rim", Stick(390.)),
        ("Snare", snare(172., 0.17, 0.75, 0.75, 0.19, 1000., 7800., 0.6, 1.8)),
        ("Clap", Clap(1150., 0.14, 3)),
        ("Tight snare", snare(212., 0.1, 0.7, 0.7, 0.11, 1500., 8500., 0.7, 1.8)),
        ("Low tom", Tom(78., 0.5, 0.35)),
        ("Closed hat", Hat(2700., 0.075, 0.5)),
        ("Pedal hat", Pedal(0.06)),
        ("Mid tom", Tom(108., 0.42, 0.35)),
        ("Open hat", Hat(2500., 0.5, 0.5)),
        ("High tom", Tom(146., 0.36, 0.35)),
        ("Crash", Crash(300., 1.7)),
        ("Ride", Ride(440., 1.4)),
        ("Tambourine", Jingle(0.13)),
        ("Cowbell", COW),
        ("Shaker", Seeds(5600., 0.1, false)),
    ],
    room: (0.3, 0.8, 0.14), push: 2., dust: 6200., exact: false, live: Some(Live { kick: 0.93, snare: 0.92, toms: 0.95, metal: 0.92, ring: 0.7 }),
};
pub static EIGHT: Kit = Kit {
    pads: [
        ("Soft kick", kick(48., 1.6, 0.02, 0.8, 0., (2400., 0.12), 1.3)),
        ("Kick", kick(47., 2.4, 0.02, 1.9, 0., (2600., 0.22), 1.4)),
        ("Rim", Wood(1720., 0.03)),
        ("Snare", snare(180., 0.17, 0.25, 0.8, 0.2, 1700., 9500., 0.35, 1.2)),
        ("Clap", Clap(1100., 0.2, 1)),
        ("Tight snare", snare(224., 0.1, 0.25, 0.8, 0.12, 2200., 10000., 0.4, 1.2)),
        ("Low tom", Zap(82., 0.35, 0.75)),
        ("Closed hat", Squares(0.075)),
        ("Pedal hat", Squares(0.05)),
        ("Mid tom", Zap(122., 0.35, 0.6)),
        ("Open hat", Squares(0.55)),
        ("High tom", Zap(168., 0.35, 0.5)),
        ("Crash", Squares(1.5)),
        ("Ride", Ride(620., 1.3)),
        ("Maracas", Seeds(8800., 0.05, false)),
        ("Cowbell", Box8),
        ("Clave", Wood(2480., 0.045)),
    ],
    room: (0., 1., 0.), push: 1., dust: 0., exact: true, live: None,
};
pub static TRAP: Kit = Kit {
    pads: [
        ("Short 808", kick(49., 3., 0.016, 0.7, 0., (3000., 0.3), 2.4)),
        ("Kick", kick(52., 3.6, 0.011, 0.3, 0.12, (3800., 0.55), 2.6)),
        ("Rim", Stick(560.)),
        ("Snare", snare(208., 0.12, 0.3, 1., 0.17, 1900., 14000., 1., 2.)),
        ("Clap", Clap(1500., 0.19, 3)),
        ("Snap", Snap),
        ("Low tom", Zap(88., 0.5, 0.6)),
        ("Closed hat", Hat(5600., 0.055, 0.35)),
        ("Short hat", Hat(6400., 0.03, 0.3)),
        ("Mid tom", Zap(128., 0.5, 0.5)),
        ("Open hat", Hat(4700., 0.42, 0.35)),
        ("High tom", Zap(182., 0.5, 0.42)),
        ("Crash", Crash(520., 2.2)),
        ("Ride", Ride(620., 1.5)),
        ("Triangle", TRIANGLE),
        ("Cowbell", Box8),
        ("Shaker", Seeds(9000., 0.07, false)),
    ],
    room: (0.16, 0.5, 0.06), push: 1.6, dust: 0., exact: true, live: None,
};
pub static DEMBOW: Kit = Kit {
    pads: [
        ("Soft kick", kick(50., 1.9, 0.018, 0.34, 0.1, (1600., 0.25), 1.8)),
        ("Kick", kick(56., 3., 0.014, 0.3, 0.12, (3100., 0.5), 2.4)),
        ("Rim", Stick(510.)),
        ("Dembow snare", snare(262., 0.13, 0.75, 0.72, 0.12, 1700., 11500., 0.95, 2.)),
        ("Clap", Clap(1450., 0.15, 3)),
        ("Dembow tight", snare(330., 0.1, 0.9, 0.5, 0.08, 2200., 12000., 1., 2.)),
        ("Conga low", Hand(168., 0.34, 0.15)),
        ("Closed hat", Hat(4600., 0.06, 0.4)),
        ("Guiro short", Scrape(0.07, 3600.)),
        ("Conga open", Hand(226., 0.3, 0.2)),
        ("Open hat", Hat(3900., 0.4, 0.4)),
        ("Conga slap", Hand(262., 0.11, 1.)),
        ("Crash", Crash(400., 2.)),
        ("Timbale", Timbale(392., 0.5)),
        ("Guiro long", Scrape(0.24, 3300.)),
        ("Cowbell", CHA),
        ("Maracas", Seeds(7600., 0.07, false)),
    ],
    room: (0.26, 0.7, 0.1), push: 1.5, dust: 0., exact: false, live: None,
};
pub static HOUSE: Kit = Kit {
    pads: [
        ("Round kick", kick(46., 2.2, 0.022, 0.5, 0., (1800., 0.2), 1.8)),
        ("Kick", kick(50., 3.8, 0.016, 0.42, 0., (4200., 0.4), 2.2)),
        ("Rim", Wood(1560., 0.03)),
        ("Snare", snare(196., 0.14, 0.2, 0.9, 0.2, 1500., 12000., 0.6, 1.6)),
        ("Clap", Clap(1250., 0.26, 2)),
        ("Tight snare", snare(232., 0.09, 0.2, 0.9, 0.12, 2000., 13000., 0.7, 1.6)),
        ("Conga low", Hand(174., 0.3, 0.15)),
        ("Closed hat", Hat(5200., 0.07, 0.25)),
        ("Short hat", Hat(6000., 0.035, 0.2)),
        ("Conga open", Hand(233., 0.26, 0.2)),
        ("Open hat", Hat(4400., 0.38, 0.25)),
        ("Conga slap", Hand(268., 0.1, 1.)),
        ("Crash", Crash(450., 2.3)),
        ("Ride", Ride(560., 1.6)),
        ("Tambourine", Jingle(0.14)),
        ("Cowbell", COW),
        ("Shaker", Seeds(8000., 0.09, false)),
    ],
    room: (0.3, 0.9, 0.08), push: 1.4, dust: 0., exact: true, live: None,
};
pub static BOOMBAP: Kit = Kit {
    pads: [
        ("Soft kick", kick(56., 1., 0.02, 0.24, 0.5, (1100., 0.3), 2.4)),
        ("Kick", kick(60., 1.9, 0.016, 0.26, 0.5, (2600., 0.55), 3.)),
        ("Rim", Stick(450.)),
        ("Snare", snare(200., 0.15, 0.8, 0.9, 0.17, 1100., 9500., 1., 2.8)),
        ("Clap", Clap(1250., 0.14, 4)),
        ("Tight snare", snare(252., 0.09, 0.8, 0.8, 0.1, 1700., 10000., 1., 2.8)),
        ("Low tom", Tom(86., 0.4, 0.5)),
        ("Closed hat", Hat(3000., 0.06, 0.5)),
        ("Pedal hat", Pedal(0.055)),
        ("Mid tom", Tom(122., 0.34, 0.5)),
        ("Open hat", Hat(2700., 0.34, 0.5)),
        ("High tom", Tom(164., 0.28, 0.5)),
        ("Crash", Crash(340., 1.5)),
        ("Ride", Ride(470., 1.3)),
        ("Tambourine", Jingle(0.12)),
        ("Cowbell", COW),
        ("Shaker", Seeds(6200., 0.09, false)),
    ],
    room: (0.24, 0.7, 0.18), push: 2.4, dust: 8200., exact: false, live: Some(Live { kick: 1.08, snare: 1.07, toms: 1.05, metal: 0.95, ring: 0.55 }),
};
pub static ROCK: Kit = Kit {
    pads: [
        ("Soft kick", kick(52., 1.2, 0.018, 0.4, 0.5, (2000., 0.35), 1.5)),
        ("Kick", kick(57., 2., 0.014, 0.42, 0.5, (4300., 0.75), 1.9)),
        ("Rim", Stick(410.)),
        ("Snare", snare(178., 0.28, 0.9, 0.95, 0.3, 1000., 12000., 1., 1.9)),
        ("Clap", Clap(1300., 0.2, 5)),
        ("Rimshot", snare(222., 0.24, 1.2, 0.8, 0.22, 1300., 13000., 1.3, 2.1)),
        ("Floor tom", Tom(72., 1., 0.8)),
        ("Closed hat", Hat(2600., 0.1, 0.55)),
        ("Pedal hat", Pedal(0.08)),
        ("Mid tom", Tom(104., 0.8, 0.8)),
        ("Open hat", Hat(2300., 1.1, 0.55)),
        ("High tom", Tom(142., 0.65, 0.8)),
        ("Crash", Crash(280., 2.9)),
        ("Ride", Ride(420., 2.2)),
        ("Tambourine", Jingle(0.18)),
        ("Cowbell", COW),
        ("Ride bell", BELL),
    ],
    room: (0.75, 1.5, 0.3), push: 1.7, dust: 0., exact: false, live: Some(Live { kick: 0.94, snare: 0.93, toms: 0.9, metal: 0.94, ring: 1. }),
};
pub static JAZZ: Kit = Kit {
    pads: [
        ("Soft kick", kick(62., 0.4, 0.02, 0.4, 0.8, (800., 0.15), 1.)),
        ("Kick", kick(66., 0.7, 0.018, 0.45, 0.8, (1500., 0.3), 1.)),
        ("Cross stick", Stick(470.)),
        ("Snare", snare(214., 0.26, 1., 0.6, 0.26, 1200., 10000., 0.5, 1.)),
        ("Brush tap", snare(205., 0.1, 0.4, 1., 0.12, 2200., 9000., 0.1, 1.)),
        ("Brush sweep", Seeds(4200., 0.3, false)),
        ("Low tom", Tom(98., 0.9, 0.25)),
        ("Closed hat", Hat(2800., 0.08, 0.6)),
        ("Pedal hat", Pedal(0.09)),
        ("Mid tom", Tom(138., 0.75, 0.25)),
        ("Open hat", Hat(2500., 0.9, 0.6)),
        ("High tom", Tom(188., 0.6, 0.25)),
        ("Crash", Crash(300., 2.6)),
        ("Ride", Ride(400., 2.8)),
        ("Tambourine", Jingle(0.15)),
        ("Ride bell", BELL),
        ("Shaker", Seeds(6600., 0.11, false)),
    ],
    room: (0.55, 1.1, 0.2), push: 1., dust: 0., exact: false, live: Some(Live { kick: 1.16, snare: 1.1, toms: 1.2, metal: 1., ring: 1. }),
};
pub static LATIN: Kit = Kit {
    pads: [
        ("Cajon low", Hand(78., 0.24, 0.1)),
        ("Bombo", Tom(68., 0.6, 0.4)),
        ("Clave", Wood(2460., 0.07)),
        ("Timbale high", Timbale(430., 0.5)),
        ("Cajon slap", snare(190., 0.07, 0.5, 0.7, 0.07, 1500., 9000., 1., 1.2)),
        ("Timbale rim", Timbale(520., 0.34)),
        ("Conga low", Hand(165., 0.42, 0.12)),
        ("Maracas", Seeds(7800., 0.07, false)),
        ("Guiro short", Scrape(0.07, 3500.)),
        ("Conga open", Hand(220., 0.38, 0.2)),
        ("Guiro long", Scrape(0.28, 3200.)),
        ("Conga slap", Hand(255., 0.12, 1.)),
        ("Crash", Crash(380., 2.2)),
        ("Bongo low", Hand(330., 0.2, 0.3)),
        ("Bongo high", Hand(440., 0.16, 0.45)),
        ("Cowbell", COW),
        ("Cabasa", Seeds(9200., 0.12, true)),
    ],
    room: (0.36, 0.9, 0.15), push: 1., dust: 0., exact: false, live: None,
};
pub static SAMBA: Kit = Kit {
    pads: [
        ("Surdo muted", Tom(66., 0.22, 0.15)),
        ("Surdo", Tom(62., 0.95, 0.15)),
        ("Tamborim", Hand(610., 0.07, 0.9)),
        ("Caixa", snare(250., 0.1, 0.8, 1., 0.16, 2000., 12000., 0.8, 1.2)),
        ("Palmas", Clap(1400., 0.13, 5)),
        ("Repique", Timbale(310., 0.28)),
        ("Atabaque low", Hand(122., 0.45, 0.12)),
        ("Pandeiro tap", Jingle(0.07)),
        ("Ganza short", Seeds(8600., 0.05, false)),
        ("Atabaque", Hand(178., 0.38, 0.2)),
        ("Pandeiro", Jingle(0.2)),
        ("Atabaque slap", Hand(208., 0.12, 1.)),
        ("Cuica up", Cuica(330., 640., 0.24)),
        ("Cuica down", Cuica(560., 320., 0.2)),
        ("Agogo low", AGOGO_LOW),
        ("Agogo high", AGOGO),
        ("Ganza", Seeds(7400., 0.11, true)),
    ],
    room: (0.45, 1.1, 0.17), push: 1., dust: 0., exact: false, live: None,
};
pub static BAILE: Kit = Kit {
    pads: [
        ("Tum", kick(58., 2.2, 0.02, 0.28, 0.1, (1500., 0.35), 3.)),
        ("Grave", kick(50., 3.2, 0.018, 0.75, 0., (2800., 0.35), 3.2)),
        ("Rim", Stick(540.)),
        ("Caixa", snare(232., 0.11, 0.4, 0.95, 0.13, 1800., 12500., 1., 2.4)),
        ("Tcha", Mouth(2300., 0.09)),
        ("Estalo", Snap),
        ("Tambor low", Hand(126., 0.3, 0.3)),
        ("Closed hat", Hat(5000., 0.05, 0.35)),
        ("Short hat", Hat(6000., 0.03, 0.3)),
        ("Tambor mid", Hand(176., 0.24, 0.5)),
        ("Open hat", Hat(4300., 0.3, 0.35)),
        ("Tambor high", Hand(246., 0.18, 0.8)),
        ("Crash", Crash(480., 1.9)),
        ("Agogo low", AGOGO_LOW),
        ("Agogo high", AGOGO),
        ("Cowbell", Box8),
        ("Shaker", Seeds(8200., 0.06, false)),
    ],
    room: (0.14, 0.5, 0.06), push: 2., dust: 0., exact: false, live: None,
};
pub static AFRO: Kit = Kit {
    pads: [
        ("Soft kick", kick(48., 1.3, 0.022, 0.36, 0.15, (1200., 0.2), 1.3)),
        ("Kick", kick(52., 2.2, 0.018, 0.34, 0.12, (2700., 0.35), 1.6)),
        ("Rim", Stick(600.)),
        ("Snare", snare(240., 0.1, 0.5, 0.7, 0.12, 2000., 11000., 0.7, 1.3)),
        ("Clap", Clap(1500., 0.13, 3)),
        ("Woodblock", Wood(820., 0.06)),
        ("Log low", Log(65.4, 0.55)),
        ("Closed hat", Hat(5400., 0.045, 0.3)),
        ("Shekere", Seeds(5200., 0.09, true)),
        ("Log mid", Log(87.3, 0.48)),
        ("Open hat", Hat(4600., 0.28, 0.3)),
        ("Log high", Log(130.8, 0.4)),
        ("Djembe slap", Hand(300., 0.14, 1.)),
        ("Djembe open", Hand(196., 0.3, 0.4)),
        ("Agogo", AGOGO),
        ("Djembe bass", Hand(82., 0.4, 0.1)),
        ("Shaker", Seeds(8400., 0.085, false)),
    ],
    room: (0.3, 0.8, 0.11), push: 1.2, dust: 0., exact: false, live: None,
};
pub static TECHNO: Kit = Kit {
    pads: [
        ("Rumble kick", kick(44., 2.6, 0.02, 0.9, 0., (1400., 0.2), 3.2)),
        ("Kick", kick(49., 4.6, 0.013, 0.4, 0., (4600., 0.45), 3.4)),
        ("Rim", Wood(1900., 0.025)),
        ("Snare", snare(188., 0.11, 0.1, 1., 0.18, 1800., 13000., 0.6, 2.4)),
        ("Clap", Clap(1350., 0.3, 1)),
        ("Noise hit", Mouth(3800., 0.12)),
        ("Low tom", Zap(74., 0.9, 0.5)),
        ("Closed hat", Hat(6200., 0.05, 0.2)),
        ("Short hat", Hat(7000., 0.025, 0.2)),
        ("Mid tom", Zap(104., 0.9, 0.42)),
        ("Open hat", Hat(5200., 0.33, 0.2)),
        ("High tom", Zap(150., 0.9, 0.36)),
        ("Crash", Crash(600., 2.6)),
        ("Ride", Ride(700., 1.4)),
        ("Metal", Metal(&[(412., 1., 0.14), (683., 0.9, 0.2), (1127., 0.7, 0.16), (1871., 0.6, 0.12), (3307., 0.5, 0.09), (5290., 0.3, 0.06)], 0.3)),
        ("Zap", Zap(210., 9., 0.16)),
        ("Shaker", Seeds(9400., 0.06, false)),
    ],
    room: (0.5, 1.3, 0.1), push: 2., dust: 0., exact: true, live: None,
};

pub static FORRO: Kit = Kit {
    pads: [
        ("Zabumba muted", Tom(74., 0.2, 0.3)),
        ("Zabumba", Tom(66., 0.6, 0.3)),
        ("Bacalhau", Stick(640.)),
        ("Caixa", snare(228., 0.12, 0.8, 0.9, 0.16, 1700., 11500., 0.8, 1.2)),
        ("Palmas", Clap(1350., 0.13, 4)),
        ("Zabumba rim", Wood(980., 0.04)),
        ("Conga low", Hand(160., 0.34, 0.15)),
        ("Triangle muted", Metal(&[(2960., 0.5, 0.06), (4410., 0.8, 0.07), (6080., 0.7, 0.06), (7930., 0.6, 0.05), (10350., 0.5, 0.04)], 0.3)),
        ("Ganza short", Seeds(8600., 0.05, false)),
        ("Conga open", Hand(214., 0.3, 0.2)),
        ("Triangle open", Metal(&[(2960., 0.5, 0.7), (4410., 0.8, 0.8), (6080., 0.7, 0.6), (7930., 0.6, 0.5), (10350., 0.5, 0.35)], 0.2)),
        ("Conga slap", Hand(250., 0.12, 1.)),
        ("Crash", Crash(360., 2.)),
        ("Pandeiro", Jingle(0.18)),
        ("Agogo low", AGOGO_LOW),
        ("Agogo high", AGOGO),
        ("Ganza", Seeds(7600., 0.1, true)),
    ],
    room: (0.34, 0.9, 0.13), push: 1., dust: 0., exact: false, live: None,
};
pub static PHONK: Kit = Kit {
    pads: [
        ("Round kick", kick(52., 2.4, 0.016, 0.34, 0.1, (1900., 0.35), 4.5)),
        ("Kick", kick(56., 3.4, 0.013, 0.42, 0., (3400., 0.55), 6.)),
        ("Rim", Stick(520.)),
        ("Snare", snare(196., 0.16, 0.6, 1., 0.2, 1300., 10500., 1.1, 4.)),
        ("Clap", Clap(1300., 0.2, 2)),
        ("Tight snare", snare(244., 0.1, 0.6, 1., 0.12, 1800., 11500., 1.1, 4.)),
        ("Low tom", Zap(90., 0.6, 0.45)),
        ("Closed hat", Hat(4200., 0.06, 0.4)),
        ("Short hat", Hat(5200., 0.03, 0.3)),
        ("Mid tom", Zap(130., 0.6, 0.4)),
        ("Open hat", Hat(3600., 0.4, 0.4)),
        ("High tom", Zap(185., 0.6, 0.34)),
        ("Crash", Crash(420., 2.)),
        ("High cowbell", Metal(&[(1080., 0.9, 0.2), (1600., 1., 0.2), (3200., 0.4, 0.1), (4700., 0.25, 0.07)], 0.3)),
        ("Triangle", TRIANGLE),
        ("Cowbell", Box8),
        ("Shaker", Seeds(7000., 0.07, false)),
    ],
    room: (0.2, 0.6, 0.08), push: 3.6, dust: 9800., exact: true, live: None,
};
pub static DISCO: Kit = Kit {
    pads: [
        ("Soft kick", kick(60., 0.9, 0.018, 0.2, 0.3, (1600., 0.3), 1.5)),
        ("Kick", kick(63., 1.5, 0.014, 0.22, 0.3, (3000., 0.5), 1.8)),
        ("Rim", Stick(480.)),
        ("Snare", snare(210., 0.12, 0.45, 0.9, 0.14, 1500., 11500., 0.8, 1.5)),
        ("Clap", Clap(1400., 0.18, 5)),
        ("Tight snare", snare(262., 0.08, 0.4, 0.85, 0.09, 2000., 12500., 0.9, 1.5)),
        ("Low tom", Zap(104., 0.5, 0.4)),
        ("Closed hat", Hat(3900., 0.06, 0.4)),
        ("Pedal hat", Pedal(0.06)),
        ("Mid tom", Zap(146., 0.5, 0.36)),
        ("Open hat", Hat(3500., 0.34, 0.4)),
        ("High tom", Zap(205., 0.5, 0.32)),
        ("Crash", Crash(370., 2.1)),
        ("Conga", Hand(224., 0.26, 0.3)),
        ("Tambourine", Jingle(0.15)),
        ("Cowbell", COW),
        ("Shaker", Seeds(7800., 0.09, true)),
    ],
    room: (0.22, 0.6, 0.09), push: 1.3, dust: 0., exact: false, live: Some(Live { kick: 1.08, snare: 1.1, toms: 1., metal: 1.1, ring: 0.5 }),
};
pub static ORCHESTRA: Kit = Kit {
    pads: [
        ("Bass drum soft", Tom(42., 1.2, 0.02)),
        ("Bass drum", Tom(44., 1.6, 0.1)),
        ("Woodblock", Wood(1050., 0.06)),
        ("Field snare", snare(170., 0.24, 0.9, 0.95, 0.3, 1100., 11000., 0.8, 1.)),
        ("Whip", Snap),
        ("Side drum", snare(232., 0.16, 0.8, 1., 0.2, 1700., 12000., 0.8, 1.)),
        ("Taiko low", Tom(58., 1.3, 0.5)),
        ("Triangle short", Metal(&[(2960., 0.5, 0.12), (4410., 0.8, 0.14), (6080., 0.7, 0.1), (7930., 0.6, 0.08)], 0.2)),
        ("Castanets", Wood(1900., 0.03)),
        ("Taiko mid", Tom(82., 1., 0.6)),
        ("Triangle", TRIANGLE),
        ("Taiko high", Tom(118., 0.8, 0.7)),
        ("Cymbals", Crash(260., 3.)),
        ("Gong", Metal(&[(78., 1., 3.), (131., 0.8, 2.8), (183., 0.7, 2.6), (241., 0.6, 2.3), (322., 0.5, 2.), (437., 0.45, 1.7), (596., 0.4, 1.4), (811., 0.3, 1.), (1130., 0.2, 0.8)], 0.04)),
        ("Tambourine", Jingle(0.2)),
        ("Bell plate", BELL),
        ("Shaker", Seeds(6400., 0.12, false)),
    ],
    room: (1.5, 2., 0.26), push: 1., dust: 0., exact: false, live: None,
};

// Overtones of a head in the open, and of one with a closed body of air below it.
const OPEN: [(f32, f32, f32); 8] = [
    (1.594, 0.5, 0.62), (2.136, 0.36, 0.5), (2.296, 0.25, 0.44), (2.653, 0.22, 0.38),
    (2.918, 0.17, 0.32), (3.156, 0.14, 0.28), (3.5, 0.11, 0.24), (4.06, 0.08, 0.18),
];
const AIR: [(f32, f32, f32); 6] = [
    (1.504, 0.32, 0.6), (1.992, 0.3, 0.5), (2.445, 0.2, 0.4), (2.98, 0.14, 0.3), (3.47, 0.09, 0.24), (4.31, 0.06, 0.18),
];
#[allow(clippy::too_many_arguments)]
fn head(hz: f32, drop: f32, speed: f32, fall: f32, over: &[(f32, f32, f32)], much: f32, dice: &mut Dice) -> Buf {
    let mut out = silence(fall * 1.15 + 0.02);
    let mut list = vec![(1f64, 1f32, fall)];
    for &(r, a, l) in over.iter().filter(|_| much > 0.) {
        list.push(((r * (1. + dice.roll() * 0.012)) as f64, a * much * (1. + 0.35 * dice.roll()), fall * l));
    }
    let mut ph = vec![0f64; out.len()];
    let mut at = 0f64;
    for (i, p) in ph.iter_mut().enumerate() {
        *p = at * std::f64::consts::TAU;
        at += (hz * (1. + drop * (-(i as f32) / SR / speed).exp()) / SR) as f64;
    }
    for (r, a, l) in list {
        let pan = if r > 1. { dice.roll() * 0.4 } else { 0. };
        let g = sides(pan).map(|g| g * a);
        let step = 10f32.powf(-3. / (l * SR));
        let mut env = 1.;
        for (f, p) in out.iter_mut().zip(&ph) {
            let y = (p * r).sin() as f32 * env;
            *f = [f[0] + y * g[0], f[1] + y * g[1]];
            env *= step;
            if env < 2e-4 {
                break;
            }
        }
    }
    out
}
// Fuller, without the harsh edge: it bends gently, at twice the rate, so that no new tones
// fold back from above.
fn soften(x: &mut Buf, drive: f32) {
    let g = 0.35 + 0.45 * (drive - 1.).max(0.);
    let bend = |v: f32| (v * g).tanh() / g.tanh();
    let top = loudest(x).max(1e-9);
    let mut last = [0f32; 2];
    for f in x.iter_mut() {
        for (v, l) in f.iter_mut().zip(&mut last) {
            let now = *v / top;
            let mid = bend((now + *l) * 0.5);
            *v = (bend(now) * 0.5 + mid * 0.5) * top;
            *l = now;
        }
    }
}
// Adds a sound at a level that is known, whatever it was before.
fn lay(out: &mut Buf, mut x: Buf, gain: f32, at: f32) {
    let from = (at * SR) as usize;
    if out.len() < from + x.len() {
        out.resize(from + x.len(), [0.; 2]);
    }
    let n = x.len();
    close(&mut x, 0.004f32.min(n as f32 / SR));
    let top = loudest(&x).max(1e-9);
    add(&mut out[from..], &x, gain / top);
}
// Noise with a quick and a slow part, between two frequencies.
fn burst(rise: f32, quick: f32, slow: f32, mix: f32, lo: f32, hi: f32, dice: &mut Dice) -> Buf {
    let mut o = hiss(slow * 1.3 + 0.01, 1e6, 0.4, dice);
    filter(&mut o, Pass::High, lo, 0.75);
    filter(&mut o, Pass::Low, hi, 0.75);
    shape(&mut o, |t| {
        (1. - (-t / rise).exp()) * ((1. - mix) * 10f32.powf(-3. * t / quick) + mix * 10f32.powf(-3. * t / slow))
    });
    o
}
fn tick(hz: f32, fall: f32, q: f32, dice: &mut Dice) -> Buf {
    let mut c = hiss(fall * 1.5 + 0.004, fall, 0.15, dice);
    filter(&mut c, Pass::Band, hz, q);
    c
}
// A plate of metal: bands of noise and single partials that die at their own pace, the
// high ones first.
fn plate(lo: f32, fall: f32, lone: f32, bloom: f32, dice: &mut Dice) -> Buf {
    const TOP: f32 = 15500.;
    let long = (fall * 1.5).min(4.5);
    let mut out = silence(long);
    let n = 14;
    for i in 0..n {
        let hz = lo * (TOP / lo).powf((i as f32 + 0.5) / n as f32);
        let last = fall * (0.75 + 0.5 * dice.unit()) * (5000. / hz).powf(0.45).clamp(0.55, 1.5);
        let mut b = hiss(long, last, 0.55, dice);
        filter(&mut b, Pass::Band, hz * (1. + 0.06 * dice.roll()), 1.3);
        let late = bloom * (hz / 3000.).min(1.5);
        if late > 0. {
            shape(&mut b, |t| 0.35 + 0.65 * (1. - (-t / late).exp()));
        }
        add(&mut out, &b, (hz / 5000.).powf(0.55).min(1.5) * (0.8 + 0.4 * dice.unit()));
    }
    let top = loudest(&out).max(1e-9);
    let mut ping = silence(long);
    for _ in 0..(220. + 260. * (TOP / lo).ln()) as usize {
        // Plates have as many partials in every band of the same width.
        let hz = lo + (TOP - lo) * dice.unit().powf(1.35);
        let last = fall * (0.35 + 1.1 * dice.unit()) * (5000. / hz).powf(0.45).clamp(0.55, 1.6);
        ring(&mut ping, hz, (0.3 + 0.7 * dice.unit()) * (hz / 4000.).powf(0.3).min(1.3), last, dice.unit() * TAU, dice.roll() * 0.8);
    }
    let bell = loudest(&ping).max(1e-9);
    let mut all = silence(long);
    // Bronze rings in hundreds of tones at once. Plain noise is only the air of the stroke.
    shape(&mut out, |t| 0.35 + 0.65 * (-t / 0.02).exp());
    add(&mut all, &out, (1. - lone) * 0.5 / top);
    add(&mut all, &ping, (0.6 + 0.4 * lone) / bell);
    filter(&mut all, Pass::Low, 12500., 0.6);
    all
}
// Seeds that fall against a shell. Each one is a small click that the shell colors.
fn seeds(hz: f32, long: f32, back: bool, dice: &mut Dice) -> Buf {
    let total = long * if back { 2.1 } else { 1.5 };
    let mut o = silence(total);
    for (i, f) in o.iter_mut().enumerate() {
        let t = i as f32 / SR;
        let u = t / long;
        // The shell speeds up, stops, and the seeds land.
        let one = |u: f32| if u < 0. { 0. } else if u < 0.62 { (u / 0.62).powi(2) * 0.55 } else { (-(u - 0.62) * 9.).exp() };
        let force = if back { one(u) * 0.75 + one(u - 1.) } else { one(u) };
        if dice.unit() < 0.16 * force + 0.01 {
            let v = dice.roll() * force;
            let s = sides(dice.roll() * 0.35);
            *f = [v * s[0], v * s[1]];
        }
    }
    let dry = o.clone();
    o.fill([0.; 2]);
    for (r, q, g) in [(1., 2.2, 1.), (1.43, 2.6, 0.7), (0.62, 1.8, 0.35)] {
        let mut b = dry.clone();
        filter(&mut b, Pass::Band, (hz * r).min(15000.), q);
        add(&mut o, &b, g);
    }
    filter(&mut o, Pass::High, hz * 0.45, 0.7);
    o
}
pub fn strike(kit: &Kit, pad: usize, vel: f32, turn: u8) -> Buf {
    let same = if kit.exact { 0 } else { turn as u32 };
    // The same arm never hits quite the same way.
    let dice = &mut Dice::new(pad as u32 * 1013 + same * 7919 + (kit.room.0 * 1000. + kit.push * 77. + kit.dust) as u32 * 31 + 17);
    for _ in 0..8 {
        dice.roll();
    }
    let vary = 1. + if kit.exact { 0. } else { dice.roll() * 0.008 };
    let hard = vel.powf(1.3);
    let hit = kit.pads[pad].1;
    let mut o: Buf = vec![];
    // Part of the room that this sound gets.
    let mut open = 1.;
    let tape = live(kit, pad);
    if let Some((part, speed)) = tape {
        // The room of the recording is already in it.
        open = if matches!(hit, Kick(_)) { 0.15 } else { 0.4 };
        o = recorded(part, speed * vary, kit.live.as_ref().map_or(1., |l| l.ring), vel, turn);
    }
    match hit {
        _ if tape.is_some() => {}
        Kick(k) => {
            open = 0.4;
            let drop = k.drop * (0.65 + 0.35 * hard);
            let mut body = head(k.hz * vary, drop, k.speed, k.fall, &OPEN, k.skin * (0.5 + 0.5 * hard), dice);
            soften(&mut body, k.drive);
            lay(&mut o, body, 1., 0.);
            if k.skin > 0. {
                // The shell, and air that leaves through the front.
                lay(&mut o, head(k.hz * 1.9 * vary, 0.5, 0.01, 0.12, &AIR, 0.6, dice), 0.22, 0.);
                lay(&mut o, burst(0.003, 0.05, 0.16, 0.3, 60., 420., dice), 0.2, 0.002);
            }
            let (hz, g) = k.beat;
            lay(&mut o, tick(hz, 0.012, 0.9, dice), g * 1.3 * (0.2 + 0.8 * hard), 0.);
            lay(&mut o, tick(hz * 0.36, 0.02, 1.6, dice), g * 0.5 * (0.4 + 0.6 * hard), 0.0005);
            filter(&mut o, Pass::Low, 9500., 0.7);
        }
        Snare(s) => {
            let fall = s.fall * (0.8 + 0.2 * hard);
            let mut body = head(s.hz * vary, 0.35 * hard, 0.01, fall, &OPEN, s.skin, dice);
            soften(&mut body, s.drive);
            lay(&mut o, body, 0.85, 0.);
            lay(&mut o, head(s.hz * 1.47 * vary, 0.2, 0.008, fall * 0.55, &AIR, s.skin * 0.7, dice), 0.35, 0.);
            // The wires start when the lower head moves, and go on after the drum.
            let mut w = burst(0.0006, s.long * 0.5, s.long * 1.1, 0.22, s.lo, s.hi * (0.65 + 0.35 * hard), dice);
            let mut edge = w.clone();
            // Wires are brightest as they are struck, and darken while they settle.
            filter(&mut edge, Pass::High, 5200., 0.7);
            shape(&mut edge, |t| (-t / 0.03).exp());
            filter(&mut w, Pass::Low, 8600., 0.6);
            add(&mut w, &edge, 0.7);
            lay(&mut o, w, s.wires * 1.25 * (0.7 + 0.3 * hard), 0.0008);
            lay(&mut o, tick(5200., 0.006, 0.6, dice), s.crack * 0.7 * hard, 0.);
            lay(&mut o, tick(1700., 0.011, 1.1, dice), s.crack * 0.4 * (0.3 + 0.7 * hard), 0.);
        }
        Clap(hz, fall, people) => {
            for p in 0..people.max(1) {
                let own = hz * (1. + 0.16 * dice.roll()) * if people > 1 { 0.9 + 0.12 * p as f32 } else { 1. };
                let pan = if people > 1 { dice.roll() * 0.7 } else { 0. };
                let mut at = if people > 1 { dice.unit() * 0.008 } else { 0. };
                for k in 0..4 {
                    let last = k == 3;
                    let mut c = hiss(if last { fall * 1.4 } else { 0.02 }, if last { fall } else { 0.014 }, 0.25, dice);
                    filter(&mut c, Pass::Band, own, 1.1);
                    let mut air = c.clone();
                    filter(&mut air, Pass::High, 2600., 0.7);
                    add(&mut c, &air, 0.6);
                    let g = sides(pan);
                    c.iter_mut().for_each(|f| *f = [f[0] * g[0], f[1] * g[1]]);
                    lay(&mut o, c, [0.55, 0.7, 0.85, 1.][k] / (people.max(1) as f32).sqrt(), at);
                    at += 0.0095 * (1. + 0.3 * dice.roll());
                }
            }
            filter(&mut o, Pass::High, 480., 0.7);
        }
        Snap => {
            for (at, g) in [(0., 0.35), (0.006, 0.5), (0.011, 1.)] {
                lay(&mut o, tick(2350. * vary, if g > 0.9 { 0.05 } else { 0.008 }, 2.4, dice), g, at);
            }
            lay(&mut o, tick(1150. * vary, 0.03, 3., dice), 0.4, 0.011);
            lay(&mut o, tick(5200., 0.02, 1.2, dice), 0.3, 0.011);
        }
        Hat(lo, fall, lone) => {
            open = 0.5;
            o = plate(lo * vary, fall * (0.8 + 0.2 * hard), lone, 0., dice);
            lay(&mut o, tick(6800., 0.006, 0.8, dice), 0.55 * hard, 0.);
            filter(&mut o, Pass::High, lo * 1.25, 0.75);
            filter(&mut o, Pass::Low, 9000. + 8000. * hard, 0.7);
        }
        Pedal(fall) => {
            open = 0.5;
            o = plate(2400. * vary, fall, 0.45, 0., dice);
            shape(&mut o, |t| 1. - (-t / 0.006).exp());
            lay(&mut o, tick(900., 0.02, 1.4, dice), 0.25, 0.003);
            filter(&mut o, Pass::High, 700., 0.7);
        }
        Squares(fall) => {
            o = silence(fall * 1.3 + 0.03);
            let mut ph = [0f32; 6];
            for (i, f) in o.iter_mut().enumerate() {
                let g = 10f32.powf(-3. * i as f32 / SR / fall);
                let mut y = 0.;
                for (p, hz) in ph.iter_mut().zip([205.3, 304.4, 369.6, 522.7, 540., 800.]) {
                    *p = (*p + hz * 1.6 / SR).fract();
                    y += if *p < 0.5 { 1. } else { -1. };
                }
                *f = [y * g * 0.3; 2];
            }
            filter(&mut o, Pass::High, 7000., 0.9);
            filter(&mut o, Pass::High, 6000., 0.7);
        }
        Crash(lo, fall) => {
            open = 0.6;
            o = plate(lo * vary, fall, 0.3, 0.035, dice);
            lay(&mut o, tick(5200., 0.03, 0.6, dice), 0.5 * hard, 0.);
            filter(&mut o, Pass::High, lo * 1.4, 0.7);
        }
        Ride(lo, fall) => {
            open = 0.5;
            o = plate(lo * vary, fall, 0.55, 0.01, dice);
            shape(&mut o, |t| 0.6 + 0.4 * (-t / 0.1).exp());
            let mut ping = silence(fall);
            for (hz, g) in [(2870., 1.), (3940., 0.9), (5230., 0.7), (6710., 0.5), (1930., 0.35)] {
                ring(&mut ping, hz * vary * (1. + 0.01 * dice.roll()), g, 0.35 * fall.min(1.5), dice.unit(), dice.roll() * 0.3);
            }
            lay(&mut o, ping, 0.55, 0.);
            lay(&mut o, tick(7200., 0.008, 0.8, dice), 0.6 * hard, 0.);
            filter(&mut o, Pass::High, 900., 0.7);
        }
        Tom(hz, fall, stick) => {
            lay(&mut o, head(hz * vary, 0.28 * hard, 0.045, fall, &AIR, 0.7, dice), 1., 0.);
            lay(&mut o, head(hz * 1.12 * vary, 0.2, 0.03, fall * 0.4, &OPEN, 0.5, dice), 0.3, 0.);
            lay(&mut o, tick(1100. + 2200. * stick, 0.012, 0.9, dice), stick * (0.25 + 0.6 * hard), 0.);
            lay(&mut o, burst(0.002, 0.03, 0.12, 0.3, 150., 1600., dice), 0.1 + 0.1 * stick, 0.);
        }
        Hand(hz, fall, slap) => {
            let f = hz * vary;
            let fall = fall * if slap > 0.7 { 1.2 } else { 1.6 };
            lay(&mut o, head(f, 0.05 + 0.1 * slap, 0.008, fall, &AIR, 0.55 + 0.7 * slap, dice), 1. - 0.35 * slap, 0.);
            // The shell rings below the head.
            lay(&mut o, head(f * 0.53, 0., 0.01, fall * 0.45, &[], 0., dice), 0.16, 0.);
            lay(&mut o, tick((f * 3.4).clamp(500., 2200.), 0.016, 1.1, dice), 0.3 + 0.2 * hard, 0.);
            lay(&mut o, tick(2900., 0.028, 0.9, dice), 0.1 + 0.75 * slap * (0.4 + 0.6 * hard), 0.);
        }
        Timbale(hz, fall) => {
            lay(&mut o, head(hz * vary, 0.06, 0.01, fall, &OPEN, 1.1, dice), 0.9, 0.);
            let mut shell = silence(0.3);
            for _ in 0..14 {
                ring(&mut shell, 1500. * 5f32.powf(dice.unit()), 0.4 + 0.6 * dice.unit(), 0.07 + 0.14 * dice.unit(), dice.unit() * TAU, dice.roll() * 0.5);
            }
            lay(&mut o, shell, 0.4, 0.);
            lay(&mut o, tick(4600., 0.008, 0.8, dice), 0.55 * (0.4 + 0.6 * hard), 0.);
        }
        Stick(hz) => {
            let mut w = silence(0.16);
            for (r, g, l) in [(1., 0.7, 0.07), (1.94, 0.5, 0.05), (3.98, 1., 0.045), (6.1, 0.6, 0.03), (9.2, 0.25, 0.02)] {
                ring(&mut w, hz * r * vary * (1. + 0.01 * dice.roll()), g, l, 0., dice.roll() * 0.2);
            }
            lay(&mut o, w, 0.9, 0.);
            lay(&mut o, tick(3900., 0.01, 0.9, dice), 0.4, 0.);
            lay(&mut o, head(190. * vary, 0., 0.01, 0.07, &AIR, 0.5, dice), 0.25, 0.001);
        }
        Wood(hz, fall) => {
            let mut w = silence(fall * 2. + 0.05);
            for (r, g, l) in [(1., 1., 1.), (1.52, 0.25, 0.5), (2.71, 0.3, 0.4), (4.4, 0.12, 0.25)] {
                ring(&mut w, hz * r * vary, g, fall * 1.6 * l, 0., 0.);
            }
            lay(&mut o, w, 1., 0.);
            lay(&mut o, tick(hz * 2.2, 0.005, 0.9, dice), 0.25, 0.);
        }
        Metal(list, stick) => {
            let long = list.iter().map(|l| l.2).fold(0., f32::max);
            let mut m = silence(long * 1.5);
            for &(hz, g, l) in list {
                let g = g * (1. + 0.2 * dice.roll()) * if hz > 1500. { 0.5 + 0.5 * hard } else { 1. };
                let hz = hz * vary;
                ring(&mut m, hz, g, l * 1.5, 0., dice.roll() * 0.25);
                // No casting is even, so each partial beats slowly.
                ring(&mut m, hz * (1.002 + 0.002 * dice.unit()), g * 0.35, l * 1.4, 1., dice.roll() * 0.4);
            }
            lay(&mut o, m, 1., 0.);
            lay(&mut o, tick(3600., 0.008, 0.8, dice), stick * (0.3 + 0.7 * hard), 0.);
        }
        Box8 => {
            let mut b = silence(0.4);
            let mut ph = [0f32; 2];
            for (i, f) in b.iter_mut().enumerate() {
                let t = i as f32 / SR;
                let g = 0.6 * (-t / 0.012).exp() + 0.4 * 10f32.powf(-3. * t / 0.32);
                let mut y = 0.;
                for (p, hz) in ph.iter_mut().zip([540., 800.]) {
                    *p = (*p + hz * vary / SR).fract();
                    y += if *p < 0.5 { g } else { -g };
                }
                *f = [y; 2];
            }
            filter(&mut b, Pass::Band, 1150., 0.9);
            lay(&mut o, b, 1., 0.);
        }
        Seeds(hz, long, back) => {
            open = 0.6;
            o = seeds(hz * vary, long * (1. + 0.05 * dice.roll()), back, dice);
        }
        Jingle(long) => {
            lay(&mut o, head(310. * vary, 0.1, 0.01, 0.09, &OPEN, 0.8, dice), 0.3, 0.);
            lay(&mut o, tick(2300., 0.02, 0.9, dice), 0.3, 0.);
            // Pairs of small plates that bounce on each other.
            for _ in 0..9 {
                let mut at = dice.unit() * 0.012;
                let tone = 4200. + 2600. * dice.unit();
                for k in 0..3 {
                    let mut j = silence(long);
                    for _ in 0..7 {
                        ring(&mut j, tone * (1. + 1.3 * dice.unit()), 0.5 + 0.5 * dice.unit(), long * (0.4 + 0.5 * dice.unit()), dice.unit() * TAU, dice.roll() * 0.6);
                    }
                    lay(&mut o, j, 0.3 * 0.55f32.powi(k), at);
                    at += long * (0.12 + 0.12 * dice.unit());
                }
            }
        }
        Scrape(long, hz) => {
            let teeth = (long * 95.) as usize + 4;
            for k in 0..teeth {
                let u = k as f32 / teeth as f32;
                let at = long * u.powf(0.85) + dice.unit() * 0.0015;
                let mut c = tick(hz * (0.9 + 0.35 * u) * (1. + 0.05 * dice.roll()), 0.012, 2.6, dice);
                let low = tick(hz * 0.42, 0.012, 3., dice);
                add(&mut c, &low, 0.6);
                lay(&mut o, c, (0.45 + 0.55 * u) * (0.8 + 0.2 * dice.unit()), at);
            }
        }
        Cuica(from, to, long) => {
            let mut c = silence(long + 0.06);
            let mut ph = 0.;
            for (i, f) in c.iter_mut().enumerate() {
                let t = i as f32 / SR;
                let u = (t / long).min(1.);
                let hz = from * (to / from).powf(u * u * (3. - 2. * u));
                ph += hz / SR;
                let x = ph * TAU;
                let g = (t / 0.018).min(1.) * if t > long { 1. - (t - long) / 0.06 } else { 1. };
                // Skin that sticks and slips.
                let y = (x.sin() + 0.5 * (2. * x).sin() + 0.28 * (3. * x).sin() + 0.16 * (4. * x).sin()) * (1. + 0.25 * dice.roll());
                *f = [y * g; 2];
            }
            filter(&mut c, Pass::High, 250., 0.7);
            lay(&mut o, c, 1., 0.);
        }
        Log(hz, fall) => {
            let mut l = head(hz * vary, 0.55, 0.016, fall, &[(2., 0.35, 0.45), (3.01, 0.2, 0.25), (5.4, 0.08, 0.1)], 1., dice);
            warm(&mut l, 2.6);
            lay(&mut o, l, 1., 0.);
            lay(&mut o, tick(950., 0.01, 1.4, dice), 0.22, 0.);
        }
        Zap(hz, drop, fall) => {
            lay(&mut o, head(hz * vary, drop, 0.045, fall, &[], 0., dice), 1., 0.);
            lay(&mut o, tick(2400., 0.006, 0.9, dice), 0.12, 0.);
            warm(&mut o, 1.3);
        }
        Mouth(hz, fall) => {
            let mut m = burst(0.003, fall * 0.8, fall * 1.8, 0.3, 700., 13000., dice);
            let dry = m.clone();
            for (r, q, g) in [(1., 2.5, 1.6), (1.9, 3., 1.1), (3., 3., 0.7)] {
                let mut b = dry.clone();
                filter(&mut b, Pass::Band, (hz * r).min(14000.), q);
                add(&mut m, &b, g);
            }
            lay(&mut o, m, 1., 0.);
            lay(&mut o, tick(hz * 1.4, 0.006, 1., dice), 0.5, 0.);
        }
    }
    let top = loudest(&o).max(1e-9);
    o.iter_mut().for_each(|f| *f = f.map(|v| v / top));
    if kit.room.2 > 0. {
        let (time, size, mix) = kit.room;
        // Close microphones: the room is there, and it does not drag behind the stroke.
        let (time, mix) = (time * 0.6, mix * 0.5);
        room(&mut o, time, size, mix * open);
    }
    if kit.push > 1. {
        soften(&mut o, 1. + (kit.push - 1.) * 0.5);
    }
    if kit.dust > 0. {
        // Old tape: a round top and no grain.
        filter(&mut o, Pass::Low, kit.dust, 0.65);
        filter(&mut o, Pass::Low, kit.dust * 1.5, 0.7);
    }
    // Nothing is stored that cannot be heard.
    let top = loudest(&o);
    let end = o.iter().rposition(|f| f[0].abs().max(f[1].abs()) > top * 0.0006).unwrap_or(0);
    o.truncate((end + 400).min(o.len()));
    close(&mut o, 0.012);
    o
}
// Peak level, so that the pads of a kit are balanced.
pub fn goal(hit: Hit) -> f32 {
    match hit {
        Kick(_) => 0.95,
        Snare(_) => 0.8,
        Clap(..) | Mouth(..) => 0.62,
        Tom(..) | Zap(..) | Log(..) => 0.75,
        Hand(..) | Timbale(..) => 0.6,
        Stick(_) | Wood(..) | Metal(..) | Box8 | Snap | Cuica(..) => 0.42,
        Crash(..) => 0.5,
        Ride(..) => 0.3,
        Hat(_, fall, _) | Squares(fall) if fall > 0.2 => 0.3,
        Hat(..) | Squares(_) | Pedal(_) | Seeds(..) | Jingle(_) | Scrape(..) => 0.27,
    }
}
// How many recordings a pad has: strokes of the same force, and levels of force.
pub fn takes(kit: &Kit, pad: usize) -> (u8, &'static [f32]) {
    const ONE: &[f32] = &[1.];
    const TWO: &[f32] = &[0.45, 1.];
    const THREE: &[f32] = &[0.3, 0.65, 1.];
    if let Some((part, _)) = live(kit, pad) {
        let (turns, levels) = real::takes(part);
        return (turns, [ONE, TWO, THREE][levels - 1]);
    }
    match kit.pads[pad].1 {
        Crash(..) | Ride(..) => (1, ONE),
        _ if kit.exact => (1, TWO),
        Kick(_) => (2, TWO),
        Snare(_) => (4, THREE),
        Hat(_, fall, _) if fall > 0.2 => (2, TWO),
        Hat(..) | Hand(..) | Seeds(..) | Jingle(_) => (4, TWO),
        _ => (2, TWO),
    }
}
