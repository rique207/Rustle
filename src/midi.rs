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
        // Recordings are clips too, but they have no notes.
        for c in t.clips.iter().filter(|c| !c.muted && c.source.is_none()) {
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
        // A note ends before the next one on its key begins.
        ev.sort_by_key(|e| (e.0, matches!(e.1, NoteOn { .. })));
        if ev.is_empty() {
            continue;
        }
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
#[test]
fn only_notes_go_into_a_midi_file() {
    let mut t = Track::new(Sound::Keys, 0);
    // Written from the back, on one key.
    t.patterns[0] = vec![Note::new(4., 60), Note::new(0., 60)];
    t.patterns[0].iter_mut().for_each(|n| n.len = 4.);
    t.clips = vec![Clip::new(0., 16., 0), Clip::new(16., 16., 0)];
    t.clips[1].muted = true;
    let mut take = Track::new(Sound::Keys, 0);
    let voice = Track::sample("Take".into(), vec![[0.2; 2]; 9000], 48000, 120., 0.);
    take.patterns = voice.patterns.clone();
    take.clips = vec![Clip { source: Some(voice.sample_source(0)), ..Clip::new(0., 2., 0) }];
    let mut p = Project::blank();
    p.tracks = vec![t, take];
    let path = std::env::temp_dir().join(format!("rustle-notes-{}.mid", std::process::id()));
    write(&path, &p).unwrap();
    let back = read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].patterns[0].iter().map(|n| (n.at, n.len)).collect::<Vec<_>>(), [(0., 4.), (4., 4.)]);
}
