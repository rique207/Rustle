use crate::project::Track;
use crate::project::*;
use midly::{MidiMessage::*, *};
use std::path::Path;
pub fn read(path: &Path) -> crate::project::Result<Vec<Track>> {
    let bytes = std::fs::read(path).map_err(err)?;
    let smf = Smf::parse(&bytes).map_err(err)?;
    let Timing::Metrical(ppq) = smf.header.timing else {
        return Err("SMPTE MIDI is unsupported".into());
    };
    let scale = 4. / ppq.as_int().max(1) as f32;
    let mut tracks = vec![];
    for events in smf.tracks {
        let mut time = 0u64;
        let mut active = std::collections::HashMap::new();
        let mut t = Track::new(Sound::Keys, 4);
        for e in events {
            time += e.delta.as_int() as u64;
            let at = time as f32 * scale;
            match e.kind {
                TrackEventKind::Meta(MetaMessage::TrackName(s)) => {
                    t.name = String::from_utf8_lossy(s).into()
                }
                TrackEventKind::Midi { channel, message } => match message {
                    NoteOn { key, vel } if vel.as_int() > 0 => {
                        let mut n = Note::new(at, key.as_int());
                        n.vel = vel.as_int() as f32 / 127.;
                        active.insert((channel, key), n);
                    }
                    NoteOn { key, .. } | NoteOff { key, .. } => {
                        if let Some(mut n) = active.remove(&(channel, key)) {
                            n.len = (at - n.at).max(0.01);
                            t.patterns[0].push(n)
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        if !t.patterns[0].is_empty() {
            t.size = (time as f32 * scale).ceil().max(1.);
            t.clips[0].len = t.size;
            tracks.push(t)
        }
    }
    if tracks.is_empty() {
        return Err("No MIDI notes".into());
    }
    Ok(tracks)
}
pub fn write(path: &Path, p: &Project) -> crate::project::Result<()> {
    let mut smf = Smf::new(Header::new(Format::Parallel, Timing::Metrical(480.into())));
    let end = TrackEvent {
        delta: 0.into(),
        kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
    };
    smf.tracks.push(vec![
        TrackEvent {
            delta: 0.into(),
            kind: TrackEventKind::Meta(MetaMessage::Tempo(((60000000. / p.bpm) as u32).into())),
        },
        end,
    ]);
    for (i, t) in p.tracks.iter().enumerate() {
        if t.sound == Sound::Sample {
            continue;
        }
        let mut ev = vec![];
        for c in &t.clips {
            for n in &t.patterns[c.pat] {
                let at = c.at + n.at - c.offset;
                let stop = (at + n.len).min(c.at + c.len);
                let start = at.max(c.at);
                if stop <= start {
                    continue;
                }
                let key = n.key.into();
                ev.push((
                    (start * 120.) as u32,
                    NoteOn {
                        key,
                        vel: ((n.vel * 127.) as u8).max(1).into(),
                    },
                ));
                ev.push(((stop * 120.) as u32, NoteOff { key, vel: 0.into() }));
            }
        }
        ev.sort_by_key(|e| e.0);
        let mut last = 0;
        let mut track = vec![];
        for (time, message) in ev {
            track.push(TrackEvent {
                delta: (time - last).into(),
                kind: TrackEventKind::Midi {
                    channel: ((i % 16) as u8).into(),
                    message,
                },
            });
            last = time
        }
        track.push(end);
        smf.tracks.push(track)
    }
    smf.save(path).map_err(err)
}
