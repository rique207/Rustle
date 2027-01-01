use crate::project::{Note, Sound};
use serde::Deserialize;
use std::sync::Arc;
#[derive(Deserialize)]
pub struct Clip {
    pub at: f32,
    pub offset: f32,
    pub len: f32,
    pub gain: f32,
    pub fade: f32,
    pub pat: usize,
}
#[derive(Deserialize)]
pub struct Track {
    pub name: String,
    pub sound: Sound,
    pub color: usize,
    pub patterns: Vec<Vec<Note>>,
    pub size: f32,
    pub clips: Vec<Clip>,
    pub audio: Arc<crate::wave::Wave>,
    pub hz: u32,
    pub level: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub rev: bool,
    pub pitch: f32,
    pub start: f32,
    pub end: f32,
    pub swing: f32,
    pub width: f32,
    pub flip: bool,
    pub cutoff: f32,
    pub drive: f32,
    pub comp: f32,
    pub echo: f32,
    pub room: f32,
    pub gate: f32,
    pub bypass: bool,
    pub auto: Vec<[f32; 2]>,
}
#[derive(Deserialize)]
pub struct Project {
    pub title: String,
    pub bpm: f32,
    pub bars: usize,
    pub master: f32,
    pub swing: f32,
    pub tracks: Vec<Track>,
}
impl Project {
    pub fn upgrade(self) -> crate::project::Project {
        crate::project::Project {
            title: self.title,
            bpm: self.bpm,
            bars: self.bars,
            master: self.master,
            bus: crate::project::Project::bus(),
            swing: self.swing,
            tracks: self
                .tracks
                .into_iter()
                .map(|t| crate::project::Track {
                    name: t.name,
                    sound: t.sound,
                    color: t.color,
                    patterns: t.patterns,
                    size: t.size,
                    audio: t.audio,
                    peaks: Default::default(),
                    voice: Default::default(),
                    id: 0,
                    hz: t.hz,
                    level: t.level,
                    pan: t.pan,
                    mute: t.mute,
                    solo: t.solo,
                    rev: t.rev,
                    pitch: t.pitch,
                    start: t.start,
                    end: t.end,
                    swing: t.swing,
                    width: t.width,
                    flip: t.flip,
                    cutoff: t.cutoff,
                    drive: t.drive,
                    comp: t.comp,
                    echo: t.echo,
                    room: t.room,
                    gate: t.gate,
                    bypass: t.bypass,
                    auto: t.auto,
                    clips: t
                        .clips
                        .into_iter()
                        .map(|c| crate::project::Clip {
                            at: c.at,
                            source: None,
                            offset: c.offset,
                            len: c.len,
                            gain: c.gain,
                            fade: c.fade,
                            out: c.fade,
                            pat: c.pat,
                            curve: 1.,
                            muted: false,
                        })
                        .collect(),
                    ..crate::project::Track::new(t.sound, t.color)
                })
                .collect(),
        }
    }
}
