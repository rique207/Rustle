// The feeling of an idea. It bends what the style does: which chords follow each other,
// how high the tune sits, how long and how loud its notes are. Neutral changes nothing.
pub struct Feel {
    pub name: &'static str,
    pub hint: &'static str,
    // The scale that carries it best, as a place in SCALES.
    pub scale: Option<usize>,
    pub minor: &'static [[u8; 4]],
    pub major: &'static [[u8; 4]],
    // Contours that a bar may follow. Empty leaves the choice to chance.
    pub shapes: &'static [usize],
    pub density: f32,
    pub legato: f32,
    // Places in the scale above the usual middle, and how far the tune moves around it.
    pub lift: f32,
    pub reach: f32,
    pub repeat: f32,
    // More sevenths and ninths.
    pub color: f32,
    pub loud: f32,
}
const fn feel(name: &'static str, hint: &'static str, scale: usize) -> Feel {
    Feel {
        name, hint, scale: Some(scale), minor: &[], major: &[], shapes: &[], density: 0., legato: 1.,
        lift: 0., reach: 1., repeat: 1., color: 0., loud: 1.,
    }
}
pub static FEELS: [Feel; 10] = [
    Feel { scale: None, ..feel("Neutral", "Only what the style does", 0) },
    Feel {
        minor: &[[0, 2, 6, 3], [0, 3, 6, 2], [2, 6, 0, 3]],
        major: &[[0, 4, 5, 3], [0, 3, 4, 3], [0, 3, 0, 4], [3, 4, 0, 0]],
        shapes: &[2, 0, 4, 0], density: 0.1, legato: 0.82, lift: 1.5, reach: 1.2, loud: 1.08,
        ..feel("Happy", "Bright and light, moving up", 0)
    },
    Feel {
        minor: &[[0, 5, 2, 4], [0, 3, 5, 4], [5, 3, 0, 0], [0, 4, 5, 3]],
        major: &[[5, 3, 0, 4], [0, 2, 3, 3], [5, 2, 3, 0]],
        shapes: &[1, 1, 3, 0], density: -0.18, legato: 1.15, lift: -1., reach: 0.85, color: 0.15, loud: 0.85,
        ..feel("Sad", "Slow falling lines with room between them", 1)
    },
    Feel {
        minor: &[[5, 6, 0, 0], [0, 3, 6, 2], [3, 6, 2, 5]],
        major: &[[0, 5, 1, 4], [3, 4, 2, 5], [0, 2, 3, 4]],
        shapes: &[0, 0, 4, 2], density: -0.08, legato: 1.1, lift: 0.5, color: 0.4, loud: 0.92,
        ..feel("Love", "Romantic and warm, with rich chords", 0)
    },
    Feel {
        minor: &[[0, 0, 1, 0], [0, 1, 0, 6], [0, 5, 1, 0], [0, 0, 5, 1]],
        major: &[[5, 5, 3, 5], [5, 3, 5, 2]],
        shapes: &[1, 3, 5], density: -0.05, legato: 0.95, lift: -2., reach: 0.8, repeat: 1.3,
        ..feel("Dark", "Low and heavy, close to the root", 4)
    },
    Feel {
        minor: &[[0, 5, 2, 6], [0, 5, 3, 4], [5, 6, 0, 0], [0, 2, 5, 6]],
        major: &[[0, 4, 5, 3], [5, 3, 0, 4], [3, 4, 5, 5]],
        shapes: &[2, 2, 0], legato: 1.05, lift: 2., reach: 1.4, color: -0.1, loud: 1.15,
        ..feel("Epic", "Big, rising and strong", 1)
    },
    Feel {
        minor: &[[0, 3, 0, 3], [0, 6, 3, 0], [3, 0, 3, 6]],
        major: &[[0, 3, 0, 3], [3, 2, 1, 0], [1, 4, 0, 0]],
        density: -0.15, legato: 0.95, reach: 0.9, color: 0.4, loud: 0.85,
        ..feel("Chill", "Relaxed, with jazzy chords", 3)
    },
    Feel {
        minor: &[[5, 2, 6, 0], [5, 2, 0, 6], [2, 6, 5, 5]],
        major: &[[0, 2, 3, 0], [3, 0, 3, 4], [0, 4, 3, 3]],
        shapes: &[4, 0, 5], density: -0.1, legato: 1.25, lift: 2.5, color: 0.3, loud: 0.8,
        ..feel("Dreamy", "High, soft and floating", 6)
    },
    Feel {
        minor: &[[0, 4, 0, 4], [0, 5, 4, 4], [0, 3, 4, 0]],
        major: &[[5, 2, 5, 2], [0, 1, 4, 4]],
        shapes: &[2, 5, 4], density: 0.05, legato: 0.65, reach: 1.1, repeat: 1.4, loud: 1.05,
        ..feel("Tense", "Short notes that never settle", 2)
    },
    Feel {
        minor: &[[0, 6, 5, 6], [0, 5, 2, 6], [0, 2, 6, 3]],
        major: &[[0, 4, 5, 3], [0, 3, 4, 3], [5, 3, 0, 4]],
        shapes: &[0, 4, 2], density: 0.2, legato: 0.7, lift: 1., reach: 1.2, repeat: 1.2, loud: 1.12,
        ..feel("Party", "Busy, loud and easy to sing", 7)
    },
];
