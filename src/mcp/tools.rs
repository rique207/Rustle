// The tools an AI can use: what they are called, what they take, and what runs them.
use super::*;

pub struct Tool {
    name: &'static str,
    pub title: &'static str,
    about: &'static str,
    // Changes the song, so a failure puts it back.
    pub edits: bool,
    // The arguments, as the properties of a JSON schema.
    takes: fn() -> Value,
    needs: &'static [&'static str],
    pub run: fn(&mut Studio, Args) -> Result<Step>,
}

// ---- Reading arguments ----

#[derive(Clone, Copy)]
pub struct Args<'a>(pub &'a Value);
impl<'a> Args<'a> {
    pub fn get(&self, key: &str) -> Option<&'a Value> {
        self.0.get(key).filter(|v| !v.is_null())
    }
    pub fn text(&self, key: &str) -> Option<&'a str> {
        self.get(key)?.as_str().map(str::trim).filter(|s| !s.is_empty())
    }
    pub fn word(&self, key: &str) -> Result<&'a str> {
        self.text(key).ok_or_else(|| format!("'{key}' is missing."))
    }
    // Some apps send numbers as text.
    pub fn num(&self, key: &str) -> Result<Option<f32>> {
        let Some(v) = self.get(key) else { return Ok(None) };
        let n = v.as_f64().or_else(|| v.as_str()?.trim().parse().ok());
        n.map(|n| n as f32).filter(|n| n.is_finite()).map(Some).ok_or_else(|| format!("'{key}' has to be a number."))
    }
    pub fn within(&self, key: &str, lo: f32, hi: f32) -> Result<Option<f32>> {
        match self.num(key)? {
            Some(v) if !(lo..=hi).contains(&v) => Err(format!("'{key}' goes from {lo} to {hi}.")),
            v => Ok(v),
        }
    }
    pub fn flag(&self, key: &str) -> Option<bool> {
        let v = self.get(key)?;
        v.as_bool().or_else(|| v.as_str()?.parse().ok())
    }
    pub fn list(&self, key: &str) -> Result<Option<&'a Vec<Value>>> {
        let Some(v) = self.get(key) else { return Ok(None) };
        v.as_array().map(Some).ok_or_else(|| format!("'{key}' has to be a list."))
    }
    // A place in a list that counts from one.
    pub fn place(&self, key: &str) -> Result<Option<usize>> {
        match self.num(key)? {
            Some(v) if v < 1. || v.fract() != 0. => Err(format!("'{key}' counts from 1.")),
            v => Ok(v.map(|v| v as usize - 1)),
        }
    }
}
// The one that is meant by a name: the same, or the only one that has it inside.
pub fn named<'a>(word: &str, names: impl Iterator<Item = &'a str> + Clone) -> Option<usize> {
    let word = word.trim().to_lowercase();
    let same = names.clone().position(|n| n.to_lowercase() == word);
    same.or_else(|| {
        let mut near = names.enumerate().filter(|(_, n)| !word.is_empty() && n.to_lowercase().contains(&word));
        near.next().filter(|_| near.next().is_none()).map(|n| n.0)
    })
}
pub fn db(level: f32) -> f32 {
    (200. * level.max(1e-5).log10()).round() / 10.
}
pub fn gain(db: f32) -> f32 {
    if db <= -99. { 0. } else { 10f32.powf(db / 20.) }
}
pub fn round(v: f32) -> f64 {
    (v as f64 * 1000.).round() / 1000.
}
pub fn key(v: &Value) -> Option<u8> {
    let n = match v {
        Value::String(s) => match s.trim().parse() {
            Ok(n) => n,
            _ => tone(s.trim())?,
        },
        v => v.as_f64()?,
    };
    (0. ..128.).contains(&n).then_some(n as u8)
}
// "F#3" or "Bb2", where C4 is 60.
fn tone(s: &str) -> Option<f64> {
    let first = s.as_bytes().first()?.to_ascii_uppercase();
    let at = b"C.D.EF.G.A.B".iter().position(|c| *c == first && first != b'.')?;
    let rest = &s[1..];
    let (up, octave) = match rest.as_bytes().first() {
        Some(b'#') => (1, &rest[1..]),
        Some(b'b') => (-1, &rest[1..]),
        _ => (0, rest),
    };
    Some((at as i32 + up + (octave.parse::<i8>().ok()? as i32 + 1) * 12) as f64)
}

// ---- The list ----

pub fn find(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.name == name)
}
pub fn list() -> Value {
    TOOLS
        .iter()
        .map(|t| {
            json!({
                "name": t.name,
                "title": t.title,
                "description": t.about,
                "inputSchema": {"type": "object", "properties": (t.takes)(), "required": t.needs},
                "annotations": {"readOnlyHint": !t.edits && t.needs.is_empty() && t.name.starts_with("get"), "openWorldHint": false},
            })
        })
        .collect()
}
fn s(about: &str) -> Value {
    json!({"type": "string", "description": about})
}
fn n(about: &str) -> Value {
    json!({"type": "number", "description": about})
}
fn b(about: &str) -> Value {
    json!({"type": "boolean", "description": about})
}
fn one(of: &[&str], about: &str) -> Value {
    json!({"type": "string", "enum": of, "description": about})
}
fn many(about: &str) -> Value {
    json!({"type": "array", "items": {}, "description": about})
}
fn track() -> Value {
    json!({"type": ["string", "number"], "description": "Name or number of the track. 'master' for the master channel."})
}
fn effect() -> Value {
    json!({"type": ["string", "number"], "description": "Name or number of the effect on the track, or 'instrument' for its instrument."})
}
const MIXER: [(&str, &str); 9] = [
    ("level_db", "Fader in dB, from -100 (silent) to 6."),
    ("pan", "From -1 (left) to 1 (right)."),
    ("mute", ""),
    ("solo", ""),
    ("color", "0 to 7."),
    ("parent", "Track that it goes into as a subtrack, which makes that one a group. 'none' takes it out."),
    ("instrument", "Name of an instrument, as find_sounds gives it."),
    ("samples", "Makes an instrument out of the user's own sounds: full path of a folder, an SFZ file or a single sound."),
    ("sound", "How a sampler channel or audio track sounds: {\"start\": 0-1, \"end\": 0-1, \"reverse\": bool, \"pitch\": semitones, \"swing\": 0-0.5, \"width\": 0-2, \"flip\": bool (polarity)}."),
];
fn mixer(mut all: Value) -> Value {
    for (k, about) in MIXER {
        all[k] = match k {
            "mute" | "solo" => b(about),
            "parent" => json!({"type": ["string", "number"], "description": about}),
            "instrument" | "samples" => s(about),
            "sound" => json!({"type": "object", "description": about}),
            _ => n(about),
        };
    }
    all
}
fn nothing() -> Value {
    json!({})
}

static TOOLS: [Tool; 41] = [
    Tool {
        name: "get_song", title: "Read the song", edits: false, needs: &[], takes: nothing, run: read::song,
        about: "The song that is open: tempo, length, and every track with its instrument, level, patterns, clips and effects. Call it first. With friends in the song, 'friends_work_on' tells which tracks they or their AIs changed in the last minutes: leave those alone unless the user wants otherwise, and work on other tracks.",
    },
    Tool {
        name: "get_track", title: "Read a track", edits: false, needs: &["track"], run: read::track,
        about: "Everything on one track, with the notes of its patterns as [at, key, length, velocity] and its automation.",
        takes: || json!({"track": track(), "pattern": n("Only the notes of this pattern.")}),
    },
    Tool {
        name: "get_effect", title: "Read the settings of an effect", edits: false, needs: &["track", "effect"], run: read::effect,
        about: "All settings of an effect or instrument, with their values and ranges. Also works for VST3 plug-ins of other makers.",
        takes: || json!({"track": track(), "effect": effect(), "search": s("Only settings with this in their name. Useful for plug-ins with hundreds of them.")}),
    },
    Tool {
        name: "find_sounds", title: "Find sounds and effects", edits: false, needs: &["kind"], run: read::find,
        about: "What can be used. 'instruments': built-in instruments, drum kits, synth presets and VST3 instruments. 'drum_keys': which key plays which drum. 'effects': built-in effects and VST3 effects. 'styles': styles, feelings and scales for make_idea. 'files': audio and MIDI in the sample folders of the user. 'online': more than 13 000 free CC0 sounds of many collections, and what Freesound and Lots of Sounds have.",
        takes: || json!({
            "kind": one(&["instruments", "drum_keys", "effects", "styles", "files", "online"], ""),
            "search": s("Words to look for. Needed for 'online'. For 'drum_keys', the name of a kit."),
            "page": n("Further results of 'online', from 1."),
        }),
    },
    Tool {
        name: "set_song", title: "Set tempo and length", edits: true, needs: &[], run: write::song,
        about: "Changes the tempo, the length, the swing or the master volume of the song.",
        takes: || json!({
            "bpm": n("20 to 400."), "bars": n("Length in bars. Grows by itself when clips need more."),
            "swing": n("0 to 0.5: how late every second sixteenth comes."), "master_db": n("Fader of the master, -100 to 6."),
        }),
    },
    Tool {
        name: "add_track", title: "Add a track", edits: true, needs: &["name"], run: write::add_track,
        about: "Adds a track with an instrument, or a bus that only collects sound when 'bus' is true. Then put notes on it with write_notes. For audio use add_audio.",
        takes: || mixer(json!({"name": s(""), "bus": b("A mixer track for groups and sends.")})),
    },
    Tool {
        name: "edit_track", title: "Change a track", edits: true, needs: &["track"], run: write::edit_track,
        about: "Changes the name, level, pan, mute, solo, color, group, place or instrument of a track.",
        takes: || mixer(json!({
            "track": track(), "name": s("New name."),
            "move_before": json!({"type": ["string", "number"], "description": "Puts it before this track in the list."}),
            "effects_on": b("Switches all effects of the track on or off."),
        })),
    },
    Tool {
        name: "delete_track", title: "Delete a track", edits: true, needs: &["track"], run: write::delete_track,
        about: "Deletes a track with everything on it. The tracks after it get new numbers.",
        takes: || json!({"track": track()}),
    },
    Tool {
        name: "write_notes", title: "Write notes", edits: true, needs: &["track"], run: write::notes,
        about: "Writes the notes of a pattern, and places it in the song with 'play_at'. Give 'notes', or 'grid' for drums. Without 'add' the old notes of the pattern are replaced.",
        takes: || json!({
            "track": track(),
            "pattern": n("Number of the pattern, 1 when left out. One more than there are makes a new one."),
            "length": n("Length of the patterns of this track in sixteenths. Grows to whole bars by itself."),
            "notes": many("Each [at, key, length, velocity 0-1], or {\"at\",\"key\",\"len\",\"vel\",\"pan\",\"chance\",\"repeat\"}. 'repeat' splits a note into a roll."),
            "grid": json!({"type": "object", "description": "Drums by steps: {\"kick\": \"X...x...\", \"snare\": \"....X...\", \"42\": \"x.x.x.x.\"}. X is loud, x normal, o soft, . a rest, 1-9 a velocity. Names come from drum_keys. Shorter rows repeat.", "additionalProperties": {"type": "string"}}),
            "grid_step": n("Length of one sign in sixteenths, 1 when left out. 0.5 for thirty-seconds."),
            "add": b("Keeps the notes that are there."),
            "play_at": many("Places in the song where the pattern plays, such as [0, 16, 32]."),
            "play_until": n("Repeats it from the first place in 'play_at' (or 0) up to here."),
        }),
    },
    Tool {
        name: "arrange", title: "Arrange clips", edits: true, needs: &["track", "clips"], run: write::arrange,
        about: "Places patterns of a track in the song. Without 'add' its old pattern clips go away; clips with recordings or other audio stay.",
        takes: || json!({
            "track": track(), "add": b("Keeps the clips that are there."),
            "clips": many("Each {\"at\", \"pattern\", \"times\", \"len\", \"offset\", \"gain_db\", \"muted\"}. Only 'at' is needed. 'times' puts that many one after the other."),
        }),
    },
    Tool {
        name: "edit_clip", title: "Change a clip", edits: true, needs: &["track", "clip"], run: write::edit_clip,
        about: "Moves, trims, fades, splits, copies or deletes one clip, also audio. Numbers as in get_track.",
        takes: || json!({
            "track": track(), "clip": n("Number of the clip."), "at": n(""), "len": n(""), "offset": n("How far into its content it starts."),
            "gain_db": n(""), "fade_in": n("In sixteenths."), "fade_out": n("In sixteenths."), "muted": b(""),
            "split_at": n("Place in the song where it is cut in two."), "copy_to": many("Places that get a copy."), "delete": b(""),
        }),
    },
    Tool {
        name: "add_audio", title: "Add audio or MIDI", edits: true, needs: &[], run: write::add_audio,
        about: "Puts an audio or MIDI file of this computer, or a sound found online, into the song. With 'as_sampler' the sound becomes a channel that notes play, 60 being its own pitch.",
        takes: || json!({
            "path": s("Full path of a WAV, MP3, FLAC, OGG or MIDI file."), "online": n("Number of a sound that find_sounds found online."),
            "at": n("Place in the song, 0 when left out."), "track": json!({"type": ["string", "number"], "description": "Track that gets the clip. A new one when left out."}),
            "name": s("Name for the new track."), "as_sampler": b(""),
        }),
    },
    Tool {
        name: "add_effect", title: "Add an effect", edits: true, needs: &["track", "effect"], run: write::add_effect,
        about: "Adds a built-in effect or a VST3 plug-in at the end of the chain of a track, with 'settings' as in set_effect.",
        takes: || json!({
            "track": track(), "effect": s("Name from find_sounds with kind 'effects'."), "position": n("Place in the chain, from 1."),
            "settings": json!({"type": "object", "description": "Values by the name of the setting, as in set_effect."}), "mix": n("0 dry to 1 wet."),
        }),
    },
    Tool {
        name: "set_effect", title: "Change an effect", edits: true, needs: &["track", "effect"], run: write::set_effect,
        about: "Changes settings of an effect or instrument, built-in or VST3, by their names. Also moves, switches or removes it. get_effect shows the names and ranges.",
        takes: || json!({
            "track": track(), "effect": effect(),
            "settings": json!({"type": "object", "description": "{\"Threshold\": -18, \"Ratio\": \"4:1\", \"Mode\": \"Warm\"}. For a VST3 plug-in, a number is the knob from 0 to 1 and a text is what the plug-in shows, such as \"-6 dB\" or \"Hall\"."}),
            "mix": n("0 dry to 1 wet."), "on": b(""), "position": n("New place in the chain, from 1."), "remove": b(""),
            "sidechain_from": json!({"type": ["string", "number"], "description": "Track that drives this compressor or limiter, such as the kick. 'none' ends it."}),
        }),
    },
    Tool {
        name: "automate", title: "Automate", edits: true, needs: &["track", "target"], run: write::automate,
        about: "Draws a curve over time for the volume, the pan or any setting of an effect or instrument.",
        takes: || json!({
            "track": track(), "target": s("'Volume', 'Pan', 'Width', or the name of a setting of 'effect'."), "effect": effect(),
            "points": many("Each [at, value], at least two. Volume in dB, Pan from -1 to 1, settings as in set_effect. Between points the value glides."),
            "remove": b("Takes the curve away."),
        }),
    },
    Tool {
        name: "route", title: "Connect tracks", edits: true, needs: &["from", "to"], run: write::route,
        about: "Sends the sound of a track to another one, for shared reverbs and the like, or lets it drive a sidechain there.",
        takes: || json!({
            "from": track(), "to": track(), "kind": one(&["send", "sidechain", "none"], "'send' when left out."), "level_db": n("How much is sent, -6 when left out."),
        }),
    },
    Tool {
        name: "make_idea", title: "Invent a part", edits: true, needs: &["part"], run: sound::idea,
        about: "Rustle writes a melody, chords, bass, drums or arpeggio in a style, fitting to what already plays, and puts it on a new track with a suitable instrument, or on 'track'. Every call gives something else. A quick start that you can change with write_notes.",
        takes: || json!({
            "part": one(&["Melody", "Chords", "Bass", "Drums", "Arpeggio"], ""), "style": s("Such as 'Trap' or 'Funk'. All are in find_sounds 'styles'."),
            "feel": s("Such as 'Happy' or 'Sad'."), "key": s("C, C#, D… Found from the song when left out."), "scale": s("Such as 'Minor'."),
            "bars": n("1 to 16, 4 when left out."), "density": n("0 to 1."), "variation": n("0 to 1."), "octave": n("-2 to 2."), "human": n("0 to 1: how uneven it is played."),
            "at": n("Place in the song."), "track": json!({"type": ["string", "number"], "description": "An existing track that gets it."}), "pattern": n("Pattern on that track."), "seed": n("The same number gives the same idea."),
        }),
    },
    Tool {
        name: "auto_mix", title: "Mix automatically", edits: false, needs: &[], run: |s, a| sound::auto(s, a, 0),
        about: "Listens to all tracks and sets levels, panning, EQ, compression, sidechain and shared reverbs. Takes up to a few minutes. Runs best when all parts are there.",
        takes: || json!({"own_effects_only": b("Only built-in effects, no VST3 plug-ins of the user."), "keep_tempo": b("Leaves the tempo alone, true when left out.")}),
    },
    Tool {
        name: "auto_master", title: "Master automatically", edits: false, needs: &[], run: |s, a| sound::auto(s, a, 1),
        about: "Finishes the song on the master channel: tone, glue and loudness. Use it after the mix.",
        takes: || json!({"style": s("Streaming, or another one that the answer names."), "own_effects_only": b("Only built-in effects."), "keep_tempo": b("True when left out.")}),
    },
    Tool {
        name: "measure", title: "Measure the sound", edits: false, needs: &[], run: sound::measure,
        about: "Your ears: renders a part of the song and measures the mix and every track: loudness in LUFS, peaks, dynamics, stereo and how much energy is in each range of frequencies. The fullest 30 seconds when no range is given.",
        takes: || json!({"from": n("Start in sixteenths."), "to": n("End in sixteenths."), "tracks": b("Also every track, true when left out.")}),
    },
    Tool {
        name: "play", title: "Play or stop", edits: false, needs: &["action"], run: sound::play,
        about: "Plays the song for the user, stops it, moves the playhead or sets the loop.",
        takes: || json!({"action": one(&["play", "stop", "seek", "loop"], ""), "at": n("Place in sixteenths."), "from": n("Start of the loop."), "to": n("End of the loop. Without both the loop goes away.")}),
    },
    Tool {
        name: "undo", title: "Undo", edits: false, needs: &[], run: sound::undo,
        about: "Takes back the last changes, or brings them back with 'redo'. Knobs of VST3 plug-ins do not go back.",
        takes: || json!({"steps": n("1 when left out."), "redo": b("")}),
    },
    Tool {
        name: "new_song", title: "New song", edits: false, needs: &["title"], run: sound::new_song,
        about: "Creates an empty song in a folder of its own and opens it. The song that was open is saved first.",
        takes: || json!({"title": s(""), "folder": s("Folder that gets the new song, Music\\Rustle when left out."), "bpm": n(""), "discard": b("Throws away an open song that was never saved."), "leave_friends": b("Ends the work with friends who are in the open song. Only when the user said so.")}),
    },
    Tool {
        name: "open_song", title: "Open a song", edits: false, needs: &["path"], run: sound::open_song,
        about: "Opens a .rustle project. The song that was open is saved first.",
        takes: || json!({"path": s("Full path."), "discard": b("Throws away an open song that was never saved."), "leave_friends": b("Ends the work with friends who are in the open song. Only when the user said so.")}),
    },
    Tool {
        name: "recent_songs", title: "List recent songs", edits: false, needs: &[], run: sound::recent, takes: nothing,
        about: "Paths of the songs that were opened last, for open_song.",
    },
    Tool {
        name: "save_song", title: "Save the song", edits: false, needs: &[], run: sound::save_song,
        about: "Saves the song. One that has a file is also saved by itself every few seconds.",
        takes: || json!({"path": s("Full path ending in .rustle, for a song that has no file yet or to save it under another name."), "overwrite": b("Allows replacing another file.")}),
    },
    Tool {
        name: "export", title: "Export audio", edits: false, needs: &["path"], run: sound::export,
        about: "Renders the song into an audio file. The ending of the path chooses the format: wav, mp3, flac, ogg, m4a, aac, opus, aiff or wv. Everything but WAV needs the converter that Rustle fetches the first time the user exports such a file.",
        takes: || json!({
            "path": s("Full path of the new file."), "quality": one(&["low", "medium", "high", "best"], "'high' when left out."), "stems": b("Also every track as its own WAV."),
            "from": n("Start in sixteenths."), "to": n("End in sixteenths."), "normalize": b("Raises the peak to the top."), "mono": b(""), "overwrite": b("Allows replacing a file."),
        }),
    },
    Tool {
        name: "export_midi", title: "Export MIDI", edits: false, needs: &["path"], run: sound::export_midi,
        about: "Writes the notes of the song into a MIDI file.",
        takes: || json!({"path": s("Full path ending in .mid."), "overwrite": b("Allows replacing a file.")}),
    },
    Tool {
        name: "show", title: "Show something", edits: false, needs: &["view"], run: sound::show,
        about: "Opens a part of Rustle for the user.",
        takes: || json!({"view": one(&["channel_rack", "piano_roll", "mixer", "effect", "playlist"], ""), "track": track(), "pattern": n(""), "effect": effect()}),
    },
    Tool {
        name: "remove_silence", title: "Shorten the song", edits: true, needs: &[], run: write::trim, takes: nothing,
        about: "Sets the length of the song to the end of its last clip.",
    },
    Tool {
        name: "look", title: "Look at Rustle", edits: false, needs: &[], run: app::look,
        about: "A picture of the Rustle window as the user sees it. Use it before use_app, or to check what something looks like.",
        takes: || json!({"width": n("Width of the picture in pixels, 1400 when left out. More shows small text better.")}),
    },
    Tool {
        name: "use_app", title: "Use the interface", edits: false, needs: &["actions"], run: app::use_app,
        about: "Uses Rustle with mouse and keyboard, for everything that has no tool of its own: menus, windows, editors, themes, the video monitor, the Pitch Editor and so on. Places are pixels of the last picture from look or use_app. Answers with a new picture. Windows of VST3 plug-ins of other makers are not part of it, use set_effect for those.",
        takes: || json!({
            "actions": {"type": "array", "items": {"type": "object"}, "description": "In order: {\"click\": [x, y], \"button\": \"right\", \"times\": 2, \"with\": \"Ctrl\"}, {\"drag\": [x1, y1, x2, y2]}, {\"hover\": [x, y]}, {\"scroll\": [x, y, points down]}, {\"type\": \"text\"}, {\"key\": \"Ctrl+S\"}, {\"command\": \"roll\"}, {\"wait\": milliseconds}. Commands: play, record, mode, home, new, open, save, close, export, undo, redo, guide, wide, rack, roll, effect, mixer, settings, copy, cut, paste, again, delete, rename, draw, paint, slice, erase, select, slip, mute, zoom, from."},
            "file": s("Full path that answers a file or folder window that an action opens."), "files": many("The same for several files."),
            "answer": b("Answers a yes-or-no question that an action opens."), "picture": b("False for no picture."), "width": n("Width of the picture."),
        }),
    },
    Tool {
        name: "settings", title: "Settings of Rustle", edits: false, needs: &[], run: app::settings,
        about: "Reads the settings of Rustle, or changes those in 'set': sound device, sample folders, size, animations, recording, shortcuts and more.",
        takes: || json!({"set": {"type": "object", "description": "New values by name."}}),
    },
    Tool {
        name: "song_notes", title: "Project notes", edits: false, needs: &[], run: app::notepad,
        about: "Reads or writes the text in the notes of the project, such as lyrics or a list of things to do.",
        takes: || json!({"text": s("New text. Leave it out to read."), "add": b("Puts it after what is there.")}),
    },
    Tool {
        name: "record", title: "Record", edits: false, needs: &["action"], run: app::record,
        about: "Starts or stops a recording of the user's microphone or MIDI keyboard, as 'rec_mode' in settings says. Only when the user wants to record now.",
        takes: || json!({"action": one(&["start", "stop"], ""), "at": n("Place in the song."), "track": track()}),
    },
    Tool {
        name: "consolidate", title: "Turn clips into audio", edits: false, needs: &["track"], run: app::consolidate,
        about: "Renders clips of a track with its effects into one audio clip.",
        takes: || json!({"track": track(), "clips": many("Numbers of the clips, all when left out."), "from_start": b("Begins at the start of the song.")}),
    },
    Tool {
        name: "track_preset", title: "Track presets", edits: false, needs: &["action"], run: app::preset,
        about: "Lists the saved track presets, saves the instrument and effects of a track as one, or loads one onto a track or a new one.",
        takes: || json!({"action": one(&["list", "save", "load"], ""), "track": track(), "name": s("Name of the preset or full path."), "overwrite": b("")}),
    },
    Tool {
        name: "scan_plugins", title: "Look for plug-ins", edits: false, needs: &[], run: app::scan, takes: nothing,
        about: "Looks for newly installed VST3 plug-ins. Can take some minutes.",
    },
    Tool {
        name: "pitch_editor", title: "Open the Pitch Editor", edits: false, needs: &["track"], run: app::pitch,
        about: "Opens the Pitch Editor for a sung or played audio clip, to correct its notes with use_app. For automatic correction add the effect 'Voice Tune'.",
        takes: || json!({"track": track(), "clip": n("Number of the clip, 1 when left out.")}),
    },
    Tool {
        name: "duplicate_track", title: "Duplicate a track", edits: true, needs: &["track"], run: write::duplicate,
        about: "Copies a track with its notes, clips, instrument and effects. VST3 plug-ins do not come along.",
        takes: || json!({"track": track(), "name": s("Name of the copy."), "clips": b("Also the clips, true when left out.")}),
    },
    Tool {
        name: "do_all", title: "Several steps", edits: true, needs: &["steps"], run: all,
        about: "Runs several tools in order as a single undo step, which is much faster for small ones. If one fails, none counts. Tools that take time (VST3 plug-ins, measure, auto_mix, export, songs, online sounds) do not fit in here.",
        takes: || json!({"steps": {"type": "array", "description": "Each {\"tool\": \"add_track\", \"args\": {…}}.", "items": {"type": "object", "properties": {"tool": s(""), "args": {"type": "object"}}, "required": ["tool"]}}}),
    },
];
fn all(studio: &mut Studio, a: Args) -> Result<Step> {
    let steps = a.list("steps")?.ok_or("'steps' is missing.")?;
    let empty = json!({});
    let mut out = vec![];
    for (i, step) in steps.iter().enumerate() {
        let name = step["tool"].as_str().unwrap_or_default();
        let at = |e: String| format!("Step {} ({name}): {e} Nothing was changed.", i + 1);
        let tool = find(name).filter(|t| t.name != "do_all").ok_or_else(|| at("There is no such tool.".into()))?;
        if !tool.edits && !name.starts_with("get_") && !matches!(name, "find_sounds" | "play" | "show") {
            return Err(at("It has to be called on its own.".into()));
        }
        let args = step.get("args").or(step.get("arguments")).unwrap_or(&empty);
        match (tool.run)(studio, Args(args)).map_err(at)? {
            Step::Done(v) => out.push(v),
            Step::Later(_) => {
                // What it began must not arrive after all.
                studio.fx.loading = None;
                return Err(at("It takes time and has to be called on its own.".into()));
            }
        }
    }
    Ok(Step::Done(Value::Array(out)))
}
