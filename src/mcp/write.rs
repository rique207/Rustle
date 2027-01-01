// Tools that change the song.
use super::read::{brief, number, parse, plugins, setting, stem, MASTER};
use super::tools::*;
use super::*;
use crate::automation::{LANE, MIX, SYNTH};
use crate::host::{Control, Insert};
use crate::moves::Spot;
use crate::native::{shelf, shelf::SHELF, vault, Kind, EFFECTS, PRESETS};
use crate::project::{Clip, Note, Sound};

const LOUDEST: f32 = 6.03;
fn tell(s: &Studio, i: usize) -> Result<Step> {
    Ok(Step::Done(brief(&s.p, i)))
}
fn refused(s: &mut Studio, why: &str) -> String {
    s.notice.take().unwrap_or_else(|| why.into())
}
fn grow(s: &mut Studio, i: usize) {
    let end = s.p.tracks[i].clips.iter().map(|c| c.at + c.len).fold(0., f32::max);
    s.p.bars = s.p.bars.max((end / 16. - 1e-3).ceil() as usize).min(4096);
}
// Every place in a song has to fit in the longest one.
fn place(v: f32, what: &str) -> Result<f32> {
    if (0. ..=65536.).contains(&v) { Ok(v) } else { Err(format!("'{what}' has to be from 0 to 65536.")) }
}
pub fn song(s: &mut Studio, a: Args) -> Result<Step> {
    if let Some(v) = a.within("bpm", 20., 400.)? {
        s.p.set_tempo(v);
    }
    if let Some(v) = a.within("bars", 1., 4096.)? {
        s.p.bars = (v as usize).max(s.p.played_bars());
    }
    if let Some(v) = a.within("swing", 0., 0.5)? {
        s.p.swing = v;
    }
    if let Some(v) = a.within("master_db", -100., LOUDEST)? {
        s.p.master = gain(v);
    }
    s.changed = true;
    Ok(Step::Done(json!({"bpm": round(s.p.bpm), "bars": s.p.bars, "swing": round(s.p.swing), "master_db": db(s.p.master)})))
}
pub fn trim(s: &mut Studio, _: Args) -> Result<Step> {
    s.p.bars = s.p.played_bars().max(1);
    s.changed = true;
    Ok(Step::Done(json!({"bars": s.p.bars})))
}

// ---- Tracks ----

enum Voice {
    Own(Insert),
    Plugin(PathBuf),
}
fn voice(name: &str) -> Result<Voice> {
    let own: Vec<&str> = SHELF.iter().map(|m| m.name).chain(PRESETS.iter().map(|p| p.name)).collect();
    let synths = catalog::instruments();
    let names: Vec<String> = own.iter().map(|n| n.to_string()).chain(synths.iter().map(|p| stem(p))).collect();
    let Some(k) = named(name, names.iter().map(String::as_str)) else {
        return Err(format!("There is no single instrument '{name}'. find_sounds with kind 'instruments' lists them."));
    };
    match own.get(k) {
        Some(n) => crate::ideas::instrument(n).map(Voice::Own).ok_or_else(|| "No such instrument".into()),
        None => Ok(Voice::Plugin(synths[k - own.len()].clone())),
    }
}
// Applies what the mixer shows. Returns the new number of the track, and a plug-in to open.
fn mixer(s: &mut Studio, mut i: usize, a: &Args) -> Result<(usize, Option<PathBuf>)> {
    if let Some(v) = a.within("level_db", -100., LOUDEST)? {
        if i == MASTER {
            s.p.master = gain(v);
        } else {
            s.p.tracks[i].level = gain(v);
        }
    }
    let pan = a.within("pan", -1., 1.)?;
    let color = a.within("color", 0., 7.)?;
    let t = s.p.channel_mut(i).ok_or("No such track")?;
    t.pan = pan.unwrap_or(t.pan);
    t.color = color.map_or(t.color, |v| v as usize);
    t.bypass = a.flag("effects_on").map_or(t.bypass, |on| !on);
    if i == MASTER {
        return Ok((i, None));
    }
    t.mute = a.flag("mute").unwrap_or(t.mute);
    t.solo = a.flag("solo").unwrap_or(t.solo);
    let mut plugin = None;
    if let Some(name) = a.text("instrument") {
        match voice(name)? {
            Voice::Own(slot) => {
                t.sound = Sound::Keys;
                t.instrument = Some(slot);
            }
            Voice::Plugin(path) => plugin = Some(path),
        }
    }
    if let Some(path) = a.text("samples") {
        t.sound = Sound::Keys;
        t.instrument = Some(super::app::own_samples(path)?);
    }
    if let Some(v) = a.get("sound") {
        let v = Args(v);
        t.start = v.within("start", 0., 1.)?.unwrap_or(t.start);
        t.end = v.within("end", 0., 1.)?.unwrap_or(t.end);
        if t.end <= t.start {
            return Err("'end' has to come after 'start'.".into());
        }
        t.rev = v.flag("reverse").unwrap_or(t.rev);
        t.flip = v.flag("flip").unwrap_or(t.flip);
        t.pitch = v.within("pitch", -48., 48.)?.unwrap_or(t.pitch);
        t.swing = v.within("swing", 0., 0.5)?.unwrap_or(t.swing);
        t.width = v.within("width", 0., 2.)?.unwrap_or(t.width);
    }
    if let Some(v) = a.get("parent") {
        if v.as_str().is_some_and(|v| v.eq_ignore_ascii_case("none")) {
            s.p.route(i, usize::MAX, 1);
        } else {
            let j = s.ai_song_track(a, "parent")?;
            if s.p.tracks[i].routing.parent != Some(j) {
                i = s.place_track(i, Spot::Into(j)).ok_or_else(|| refused(s, "That track cannot go in there."))?;
            }
        }
    }
    s.changed = true;
    Ok((i, plugin))
}
// Opens a plug-in and waits for it, without showing its window.
fn open(s: &mut Studio, i: usize, path: PathBuf, slot: Option<usize>, then: impl Fn(&mut Studio, usize, usize) -> Result<Value> + 'static) -> Result<Step> {
    if s.fx.loading.is_some() {
        return Err("Another plug-in is being opened. Try again in a moment.".into());
    }
    s.notice = None;
    s.load_for(i, path.clone(), slot);
    s.fx.quiet = true;
    s.ai.held = Some(i);
    let start = Instant::now();
    Ok(Step::Later(Box::new(move |s| {
        if s.fx.loading.is_some() {
            if start.elapsed().as_secs() > 90 {
                s.fx.loading = None;
                return Some(Err(format!("{} did not open in time.", stem(&path))));
            }
            return None;
        }
        let Some(i) = s.ai.held.take() else {
            return Some(Err("The track was removed meanwhile.".into()));
        };
        let t = s.p.channel(i);
        let found = t.and_then(|t| match slot {
            Some(_) => t.instrument.as_ref().filter(|x| x.path == path).map(|_| SYNTH),
            None => t.inserts.iter().rposition(|x| x.path == path),
        });
        Some(match found {
            Some(k) => then(s, i, k),
            None => Err(refused(s, "The plug-in could not be opened.")),
        })
    })))
}
pub fn add_track(s: &mut Studio, a: Args) -> Result<Step> {
    let mut t = Track::new(Sound::Keys, s.p.tracks.len());
    t.name = a.word("name")?.chars().take(60).collect();
    t.clips.clear();
    if a.flag("bus") == Some(true) {
        t.bus = Some(true);
        t.level = 1.;
    } else if a.text("instrument").or(a.text("samples")).is_none() {
        return Err("'instrument' is missing. Set 'bus' for a track without one.".into());
    }
    s.push(t);
    let (i, plugin) = mixer(s, s.p.tracks.len() - 1, &a)?;
    match plugin {
        Some(path) => open(s, i, path, Some(SYNTH), |s, i, _| Ok(brief(&s.p, i))),
        None => tell(s, i),
    }
}
pub fn edit_track(s: &mut Studio, a: Args) -> Result<Step> {
    let i = s.ai_track(&a, "track")?;
    if let (Some(name), true) = (a.text("name"), i != MASTER) {
        s.p.tracks[i].name = name.chars().take(60).collect();
    }
    let (mut i, plugin) = mixer(s, i, &a)?;
    if a.get("move_before").is_some() && i != MASTER {
        let j = s.ai_song_track(&a, "move_before")?;
        if i != j {
            i = s.place_track(i, Spot::Before(j)).ok_or_else(|| refused(s, "The track cannot go there."))?;
        }
    }
    s.changed = true;
    match plugin {
        Some(path) => open(s, i, path, Some(SYNTH), |s, i, _| Ok(brief(&s.p, i))),
        None => tell(s, i),
    }
}
pub fn delete_track(s: &mut Studio, a: Args) -> Result<Step> {
    let i = s.ai_song_track(&a, "track")?;
    s.select(i);
    let name = s.p.tracks[i].name.clone();
    if s.p.tracks[i].rec {
        return Err("This is a recording channel, which stays. Only the user can turn off its red button in the Playlist.".into());
    }
    s.delete_track();
    let left: Vec<_> = s.p.tracks.iter().map(|t| t.name.as_str()).collect();
    Ok(Step::Done(json!({"deleted": name, "tracks": left})))
}

pub fn duplicate(s: &mut Studio, a: Args) -> Result<Step> {
    let i = s.ai_song_track(&a, "track")?;
    let mut t = s.p.tracks[i].clone();
    // A running plug-in belongs to one track.
    let own = |s: &Insert| s.native().is_some();
    let lost: Vec<String> = t.instrument.iter().chain(&t.inserts).filter(|s| !own(s) && !s.path.as_os_str().is_empty()).map(|s| s.name.clone()).collect();
    t.instrument = t.instrument.filter(own);
    t.inserts.retain(own);
    for slot in t.instrument.iter_mut().chain(&mut t.inserts) {
        let fresh = slot.native().unwrap().insert();
        (slot.scope, slot.glide) = (fresh.scope, fresh.glide);
    }
    t.name = a.text("name").map_or_else(|| format!("{} copy", t.name), |n| n.chars().take(60).collect());
    if a.flag("clips") == Some(false) {
        t.clips.clear();
    }
    s.push(t);
    let mut v = brief(&s.p, s.p.tracks.len() - 1);
    if !lost.is_empty() {
        v["not_copied"] = lost.into();
    }
    Ok(Step::Done(v))
}

// ---- Notes and clips ----

fn note(v: &Value, t: &Track, bpm: f32) -> Result<Note> {
    let bad = |what: &str| format!("The note {v} has no valid {what}.");
    let get = |k: usize, name: &str| match v {
        Value::Array(l) => l.get(k),
        v => v.get(name),
    }.filter(|v| !v.is_null());
    let num = |k: usize, name: &str, usual: f32| match get(k, name) {
        Some(v) => v.as_f64().map(|v| v as f32).ok_or_else(|| bad(name)),
        None => Ok(usual),
    };
    let at = num(0, "at", -1.)?;
    if !(0. ..=65536.).contains(&at) {
        return Err(bad("place"));
    }
    let k = match get(1, "key") {
        Some(k) => key(k).ok_or_else(|| bad("key"))?,
        None => t.key(),
    };
    let mut n = Note::new(at, k);
    n.len = num(2, "len", t.step_len(bpm))?.clamp(0.05, 65536.);
    n.vel = num(3, "vel", 0.8)?;
    // Some think in MIDI velocities.
    n.vel = if n.vel > 1. { n.vel / 127. } else { n.vel }.clamp(0.01, 1.);
    n.pan = num(9, "pan", 0.)?.clamp(-1., 1.);
    n.chance = num(9, "chance", 1.)?.clamp(0., 1.);
    n.repeat = num(9, "repeat", 1.)?.clamp(1., 16.) as u8;
    Ok(n)
}
fn grid(rows: &serde_json::Map<String, Value>, t: &Track, step: f32, bpm: f32) -> Result<(Vec<Note>, f32)> {
    let pads = t.instrument.as_ref().filter(|s| s.native() == Some(Kind::Vault)).and_then(|s| {
        SHELF.get(Kind::Vault.values(&s.data)[vault::INSTRUMENT] as usize)
    }).map_or(shelf::PADS, |m| m.pads());
    let mut lanes = vec![];
    for (name, row) in rows {
        let k = key(&Value::String(name.clone()))
            .or_else(|| named(name, shelf::PADS.iter().map(|p| p.1)).map(|i| shelf::PADS[i].0))
            .or_else(|| named(name, pads.iter().map(|p| p.1)).map(|i| pads[i].0))
            .or_else(|| match name.to_lowercase().replace(['_', '-'], " ").as_str() {
                "hat" | "hihat" | "hi hat" | "closed hat" | "hats" => Some(42),
                "open hat" | "openhat" => Some(46),
                "tom" => Some(45),
                "kick" => Some(36),
                "snare" => Some(38),
                other => named(other, shelf::PADS.iter().map(|p| p.1)).map(|i| shelf::PADS[i].0),
            })
            .ok_or_else(|| format!("No drum is called '{name}'. Use one of: {}.", pads.map(|p| p.1).join(", ")))?;
        let row: Vec<char> = row.as_str().ok_or_else(|| format!("The row '{name}' has to be a text."))?.chars().filter(|c| !c.is_whitespace() && *c != '|').collect();
        lanes.push((k, row));
    }
    let long = lanes.iter().map(|l| l.1.len()).max().unwrap_or(0);
    if long > 16384 {
        return Err("The grid is too long.".into());
    }
    let mut out = vec![];
    for (k, row) in lanes.iter().filter(|l| !l.1.is_empty()) {
        for i in 0..long {
            let vel = match row[i % row.len()] {
                'X' => 1.,
                'x' => 0.78,
                'o' | 'g' => 0.45,
                c @ '1'..='9' => c as u8 as f32 / 9. - 48. / 9.,
                '.' | '-' | '_' | '0' => continue,
                c => return Err(format!("'{c}' has no meaning in a grid. Use X x o . or 1-9.")),
            };
            let mut n = Note::new(i as f32 * step, *k);
            (n.vel, n.len) = (vel, t.step_len(bpm).max(step));
            out.push(n);
        }
    }
    Ok((out, long as f32 * step))
}
pub fn notes(s: &mut Studio, a: Args) -> Result<Step> {
    let i = s.ai_song_track(&a, "track")?;
    let bpm = s.p.bpm;
    let t = &s.p.tracks[i];
    if t.is_audio() {
        return Err(format!("{} holds audio. Notes need a track with an instrument.", t.name));
    }
    let pat = a.place("pattern")?.unwrap_or(0);
    if pat > t.patterns.len() || pat >= 999 {
        return Err(format!("{} has {} patterns. The next new one is {}.", t.name, t.patterns.len(), t.patterns.len() + 1));
    }
    let mut new: Vec<Note> = a.list("notes")?.into_iter().flatten().map(|v| note(v, t, bpm)).collect::<Result<_>>()?;
    let mut long = 0f32;
    if let Some(rows) = a.get("grid") {
        let rows = rows.as_object().ok_or("'grid' has to be an object of rows.")?;
        let (more, len) = grid(rows, t, a.within("grid_step", 0.125, 16.)?.unwrap_or(1.), bpm)?;
        new.extend(more);
        long = len;
    } else if a.get("notes").is_none() && a.get("play_at").is_none() && a.get("length").is_none() {
        return Err("'notes' or 'grid' is missing.".into());
    }
    let wrote = a.get("grid").is_some() || a.get("notes").is_some();
    let length = a.within("length", 1., 65536.)?;
    let places: Option<Vec<f32>> = a.list("play_at")?.map(|l| {
        l.iter().map(|v| v.as_f64().ok_or("'play_at' has to hold numbers.".to_string()).and_then(|v| place(v as f32, "play_at"))).collect()
    }).transpose()?;
    let until = a.within("play_until", 0., 65536.)?;

    s.select(i);
    s.show_pattern(i, pat);
    let t = &mut s.p.tracks[i];
    let old = t.size;
    if wrote {
        if a.flag("add") == Some(true) {
            new.extend(t.patterns[pat].iter().copied());
        }
        new.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.key.cmp(&b.key)));
        if new.len() > 50_000 {
            return Err("Too many notes for one pattern.".into());
        }
        t.patterns[pat] = new;
    }
    long = t.patterns[pat].iter().map(|n| n.at + 0.01).fold(long, f32::max);
    // The length belongs to all patterns of the track, so it only grows by itself.
    t.size = length.unwrap_or_else(|| if long > t.size { (long / 16.).ceil() * 16. } else { t.size });
    let lost = t.patterns[pat].iter().filter(|n| n.at >= t.size).count();
    let size = t.size;
    // A clip that showed the whole pattern still does, where there is room.
    let starts: Vec<f32> = t.clips.iter().map(|c| c.at).collect();
    for c in t.clips.iter_mut().filter(|c| c.source.is_none() && c.pat == pat && c.offset == 0. && c.len == old) {
        let next = starts.iter().copied().filter(|x| *x > c.at).fold(f32::MAX, f32::min);
        c.len = size.min(next - c.at).max(c.len.min(size));
    }
    let mut spots = places.unwrap_or_default();
    if let Some(end) = until {
        let mut at = spots.first().copied().unwrap_or(0.);
        spots.clear();
        while at < end - 0.01 && spots.len() < 4096 {
            spots.push(at);
            at += size;
        }
    }
    for at in &spots {
        // The same place twice would double the sound.
        t.clips.retain(|c| c.source.is_some() || c.pat != pat || (c.at - at).abs() > 0.01);
        let len = until.map_or(size, |end| size.min(end - at));
        t.clips.push(Clip::new(*at, len, pat));
    }
    grow(s, i);
    s.changed = true;
    s.expanded = false;
    let t = &s.p.tracks[i];
    let heard = t.clips.iter().filter(|c| c.source.is_none() && c.pat == pat).count();
    let mut v = json!({"track": t.name, "pattern": pat + 1, "notes": t.patterns[pat].len(), "length": round(size), "clips_with_it": heard});
    if heard == 0 {
        v["note"] = "No clip plays this pattern yet, so the song does not have it. Use play_at or arrange.".into();
    }
    if lost > 0 {
        v["warning"] = format!("{lost} notes lie behind the end of the pattern and are only heard in longer clips.").into();
    }
    Ok(Step::Done(v))
}
pub fn arrange(s: &mut Studio, a: Args) -> Result<Step> {
    let i = s.ai_song_track(&a, "track")?;
    let list = a.list("clips")?.ok_or("'clips' is missing.")?;
    let t = &s.p.tracks[i];
    let mut new = vec![];
    for v in list {
        // A number alone is a place.
        let own = json!({"at": v});
        let c = Args(if v.is_number() { &own } else { v });
        let pat = c.place("pattern")?.unwrap_or(0);
        if pat >= t.patterns.len() {
            return Err(format!("{} has no pattern {}.", t.name, pat + 1));
        }
        let at = place(c.num("at")?.ok_or("A clip has no 'at'.")?, "at")?;
        let len = c.within("len", 0.05, 65536.)?.unwrap_or(t.size);
        for k in 0..c.within("times", 1., 4096.)?.unwrap_or(1.) as usize {
            let mut clip = Clip::new(place(at + k as f32 * len, "at")?, len, pat);
            clip.offset = c.within("offset", 0., 65536.)?.unwrap_or(0.);
            clip.gain = c.within("gain_db", -100., 12.)?.map_or(1., gain);
            clip.muted = c.flag("muted").unwrap_or(false);
            new.push(clip);
        }
    }
    let t = &mut s.p.tracks[i];
    if a.flag("add") != Some(true) {
        t.clips.retain(|c| c.source.is_some());
    }
    t.clips.extend(new);
    if t.clips.len() > 20_000 {
        return Err("Too many clips.".into());
    }
    s.select(i);
    grow(s, i);
    s.changed = true;
    Ok(Step::Done(json!({"track": s.p.tracks[i].name, "clips": s.p.tracks[i].clips.len(), "bars": s.p.bars})))
}
pub fn edit_clip(s: &mut Studio, a: Args) -> Result<Step> {
    let i = s.ai_song_track(&a, "track")?;
    let j = a.place("clip")?.ok_or("'clip' is missing.")?;
    let t = &mut s.p.tracks[i];
    let n = t.clips.len();
    let c = t.clips.get_mut(j).ok_or_else(|| format!("{} has {n} clips.", t.name))?;
    if a.flag("delete") == Some(true) {
        t.clips.remove(j);
    } else {
        c.at = place(a.num("at")?.unwrap_or(c.at), "at")?;
        c.len = a.within("len", 0.05, 65536.)?.unwrap_or(c.len);
        c.offset = a.within("offset", 0., 65536.)?.unwrap_or(c.offset);
        c.gain = a.within("gain_db", -100., 12.)?.map_or(c.gain, gain);
        c.fade = a.within("fade_in", 0., 65536.)?.unwrap_or(c.fade).min(c.len);
        c.out = a.within("fade_out", 0., 65536.)?.unwrap_or(c.out).min(c.len);
        c.muted = a.flag("muted").unwrap_or(c.muted);
        let mut more = vec![];
        for v in a.list("copy_to")?.into_iter().flatten() {
            let mut copy = c.clone();
            copy.at = place(v.as_f64().ok_or("'copy_to' has to hold numbers.")? as f32, "copy_to")?;
            more.push(copy);
        }
        if let Some(x) = a.num("split_at")? {
            let d = x - c.at;
            if d <= 0.05 || d >= c.len - 0.05 {
                return Err(format!("'split_at' has to lie inside the clip, from {} to {}.", c.at, c.at + c.len));
            }
            let mut right = c.clone();
            (right.at, right.len, right.offset, right.fade) = (x, c.len - d, c.offset + d, 0.);
            (c.len, c.out) = (d, 0.);
            more.push(right);
        }
        t.clips.extend(more);
    }
    s.select(i);
    grow(s, i);
    s.changed = true;
    let args = json!({"track": i + 1, "pattern": 1});
    let Step::Done(v) = super::read::track(s, Args(&args))? else { return Err("".into()) };
    Ok(Step::Done(json!({"track": s.p.tracks[i].name, "clips": v["clips"]})))
}
fn put(s: &mut Studio, path: &std::path::Path, at: f32, dst: Option<usize>, name: Option<String>, sampler: bool) -> Result<Value> {
    let end = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let first = s.p.tracks.len();
    match end.as_str() {
        "mid" | "midi" => {
            for mut t in midi::read(path)? {
                for c in &mut t.clips {
                    c.at += at;
                }
                s.push(t);
            }
        }
        "wav" | "mp3" | "flac" | "ogg" => {
            let mut t = library::decode(path, s.p.bpm, at)?;
            t.color = s.p.tracks.len() % 8;
            t.name = name.unwrap_or(t.name);
            if sampler {
                let mut t = Track::sampler(t);
                t.clips.clear();
                s.push(t);
            } else {
                s.put_audio(t, dst);
            }
        }
        _ => return Err("Only WAV, MP3, FLAC, OGG and MIDI files can be added.".into()),
    }
    s.changed = true;
    let new: Vec<_> = (first..s.p.tracks.len()).map(|i| brief(&s.p, i)).collect();
    Ok(match dst {
        Some(i) if new.is_empty() => brief(&s.p, i),
        _ => json!({"added": new}),
    })
}
pub fn add_audio(s: &mut Studio, a: Args) -> Result<Step> {
    let at = place(a.num("at")?.unwrap_or(0.), "at")?;
    let sampler = a.flag("as_sampler") == Some(true);
    let dst = match a.get("track") {
        Some(_) if !sampler => Some(s.ai_song_track(&a, "track")?),
        _ => None,
    };
    let name = a.text("name").map(|n| n.chars().take(60).collect::<String>());
    if let Some(path) = a.text("path") {
        let path = PathBuf::from(path);
        if !path.is_file() {
            return Err(format!("There is no file {}.", path.display()));
        }
        return put(s, &path, at, dst, name, sampler).map(Step::Done);
    }
    let k = a.place("online")?.ok_or("'path' or 'online' is missing.")?;
    let item = s.ai.found.get(k).cloned().ok_or("Look for online sounds with find_sounds first.")?;
    s.browser.loader.bring(&item);
    let name = name.or(Some(item.title.clone()));
    let start = Instant::now();
    s.ai.held = dst;
    Ok(Step::Later(Box::new(move |s| {
        let path = crate::online::settle(&item.path());
        if path.exists() {
            let dst = s.ai.held.take();
            return Some(put(s, &path, at, dst, name.clone(), sampler));
        }
        (start.elapsed().as_secs() > 40).then(|| Err("The sound could not be downloaded.".into()))
    })))
}

// ---- Effects ----

// The knob position at which a plug-in shows this text, or comes closest to this number.
fn dial(plug: &mut Control, id: u32, v: &Value) -> Result<f64> {
    if let Some(n) = v.as_f64() {
        return if (0. ..=1.).contains(&n) { Ok(n) } else { Err(format!("A number has to be from 0 to 1, the turn of the knob. Write {v} as a text, such as \"{v}\", to get what the plug-in shows.")) };
    }
    if let Some(on) = v.as_bool() {
        return Ok(on as u8 as f64);
    }
    let want = v.as_str().ok_or("A setting takes a number, a text or true/false.")?.trim().to_lowercase();
    let goal = number(&want);
    // "1.2 kHz" next to "900 Hz".
    let size = |(n, unit): (f32, String)| if unit.starts_with('k') { n * 1000. } else { n };
    let goal = goal.map(size);
    let mut best: Option<(f32, f64)> = None;
    let mut seen = vec![];
    // Some, such as those of Valhalla, only tell what they are set to.
    let deaf = plug.format_parameter(id, 0.)? == plug.format_parameter(id, 1.)?;
    let old = plug.get_parameters()?.iter().find(|p| p.id == id).map(|p| p.value);
    let mut look = |plug: &mut Control, u: f64, best: &mut Option<(f32, f64)>| -> Result<bool> {
        if deaf {
            plug.set_parameter(id, u)?;
        }
        let text = plug.format_parameter(id, u)?.trim().to_lowercase();
        if text == want {
            *best = Some((0., u));
            return Ok(true);
        }
        if let Some(d) = goal.zip(number(&text).map(size)).map(|(a, b)| (a - b).abs()) {
            if best.is_none_or(|b| d < b.0) {
                *best = Some((d, u));
            }
        } else if goal.is_none() && text.contains(&want) && best.is_none() {
            *best = Some((0.5, u));
        }
        if seen.len() < 12 && !seen.contains(&text) {
            seen.push(text);
        }
        Ok(false)
    };
    let mut search = || -> Result<()> {
        for k in 0..=128 {
            if look(plug, k as f64 / 128., &mut best)? {
                return Ok(());
            }
        }
        let mut step = 1. / 256.;
        while goal.is_some() && step > 1e-5 {
            let Some((_, u)) = best else { break };
            for x in [u - step, u + step] {
                if (0. ..=1.).contains(&x) && look(plug, x, &mut best)? {
                    return Ok(());
                }
            }
            step /= 2.;
        }
        Ok(())
    };
    let done = search();
    if let Some(old) = old.filter(|_| deaf) {
        plug.set_parameter(id, old)?;
    }
    done?;
    best.map(|b| b.1).ok_or_else(|| format!("The plug-in never shows {v}. It shows: {}…", seen.join(", ")))
}
fn apply(slot: &mut Insert, settings: &Value) -> Result<Value> {
    let map = settings.as_object().ok_or("'settings' has to be an object of names and values.")?;
    let mut now = serde_json::Map::new();
    for (name, v) in map {
        let (id, own) = setting(slot, name)?;
        if id == MIX {
            slot.wet = v.as_f64().filter(|v| (0. ..=1.).contains(v)).ok_or("'Mix' goes from 0 to 1.")? as f32;
            now.insert(own, round(slot.wet).into());
        } else if let Some(kind) = slot.native() {
            if kind == Kind::Vault && id as usize == vault::INSTRUMENT {
                return Err("Use edit_track with 'instrument' for that.".into());
            }
            let p = &kind.params()[id as usize];
            let mut values = kind.values(&slot.data);
            values[id as usize] = parse(p, v)?;
            if kind == Kind::Warp {
                crate::native::warp::named(&mut values, id as usize);
            }
            slot.data = kind.pack(&values, &slot.data);
            now.insert(own, p.text(values[id as usize]).into());
        } else {
            let live = slot.live.clone().ok_or("This plug-in is not running.")?;
            let mut plug = live.control.lock().map_err(project::err)?;
            let u = dial(&mut plug, id, v)?;
            plug.set_parameter(id, u)?;
            let text = plug.format_parameter(id, u).unwrap_or_default();
            now.insert(own, json!([round(u as f32), text]));
        }
    }
    if slot.native().is_none() {
        slot.capture()?;
    }
    Ok(now.into())
}
fn shape(s: &mut Studio, i: usize, mut j: usize, settings: Option<&Value>, mix: Option<f32>, position: Option<usize>) -> Result<Value> {
    let slot = s.p.channel_mut(i).and_then(|t| t.slot_mut(j)).ok_or("No such effect")?;
    let mut v = json!({"effect": slot.name});
    if let Some(set) = settings {
        v["settings"] = apply(slot, set)?;
    }
    slot.wet = mix.unwrap_or(slot.wet);
    if let Some(to) = position.filter(|_| j != SYNTH) {
        let n = s.p.channel(i).unwrap().inserts.len();
        let to = to.min(n - 1);
        s.place_slot(i, j, if to > j { to + 1 } else { to });
        j = to;
    }
    if j != SYNTH {
        v["number"] = (j + 1).into();
    }
    s.changed = true;
    Ok(v)
}
pub fn add_effect(s: &mut Studio, a: Args) -> Result<Step> {
    let i = s.ai_track(&a, "track")?;
    let name = a.word("effect")?;
    let (mix, position) = (a.within("mix", 0., 1.)?, a.place("position")?);
    let other = plugins();
    let names: Vec<String> = EFFECTS.iter().map(|k| k.info().1.to_string()).chain(other.iter().map(|p| stem(p))).collect();
    let k = named(name, names.iter().map(String::as_str))
        .ok_or_else(|| format!("There is no single effect '{name}'. find_sounds with kind 'effects' lists them."))?;
    let settings = a.get("settings").cloned();
    if let Some(kind) = EFFECTS.get(k) {
        let t = s.p.channel_mut(i).ok_or("No such track")?;
        let j = match t.inserts.iter().position(|v| v.path.as_os_str().is_empty()) {
            Some(j) => j,
            None => {
                t.inserts.push(Insert::default());
                t.inserts.len() - 1
            }
        };
        t.inserts[j] = kind.insert();
        let v = shape(s, i, j, settings.as_ref(), mix, position)?;
        s.wire_sidechain(i);
        return Ok(Step::Done(v));
    }
    let path = other[k - EFFECTS.len()].clone();
    open(s, i, path, None, move |s, i, j| shape(s, i, j, settings.as_ref(), mix, position))
}
pub fn set_effect(s: &mut Studio, a: Args) -> Result<Step> {
    let i = s.ai_track(&a, "track")?;
    let j = s.ai_slot(&a, i)?;
    if a.flag("remove") == Some(true) {
        let t = s.p.channel_mut(i).unwrap();
        let name = if j == SYNTH { t.instrument.take() } else { Some(t.inserts.remove(j)) }.map(|s| s.name);
        s.fx.panels.open.clear();
        s.fx.editing = None;
        s.nav.auto = None;
        s.changed = true;
        return Ok(Step::Done(json!({"removed": name})));
    }
    if let Some(on) = a.flag("on") {
        s.p.channel_mut(i).and_then(|t| t.slot_mut(j)).unwrap().enabled = on;
    }
    if let Some(v) = a.get("sidechain_from") {
        let kind = s.p.channel(i).and_then(|t| t.inserts.get(j)).and_then(|s| s.native());
        if i == MASTER || kind.and_then(Kind::sidechain).is_none() {
            return Err("Only the Compressor and the Limiter of a track listen to another track.".into());
        }
        let from = if v.as_str().is_some_and(|v| v.eq_ignore_ascii_case("none")) { None } else { Some(s.ai_song_track(&a, "sidechain_from")?) };
        s.notice = None;
        s.set_sidechain(i, j, from);
        if let Some(e) = s.notice.take() {
            return Err(e);
        }
    }
    shape(s, i, j, a.get("settings"), a.within("mix", 0., 1.)?, a.place("position")?).map(Step::Done)
}
pub fn automate(s: &mut Studio, a: Args) -> Result<Step> {
    let i = s.ai_track(&a, "track")?;
    let target = a.word("target")?;
    let remove = a.flag("remove") == Some(true);
    let mut points = vec![];
    for v in a.list("points")?.into_iter().flatten() {
        let at = v.get(0).or(v.get("at")).and_then(Value::as_f64).ok_or_else(|| format!("The point {v} has no place."))?;
        points.push((place(at as f32, "points")?, v.get(1).or(v.get("value")).ok_or_else(|| format!("The point {v} has no value."))?));
    }
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    if points.len() < 2 && !remove {
        return Err("A curve needs at least two points.".into());
    }
    if a.get("effect").is_none() {
        let (name, lo, hi) = match target.to_lowercase().as_str() {
            "volume" => ("Volume", 0., 2.),
            "pan" => ("Pan", -1., 1.),
            "width" => ("Width", 0., 2.),
            _ => return Err("Without 'effect' the target is Volume, Pan or Width.".into()),
        };
        if i == MASTER {
            return Err("On the master only settings of effects can be automated.".into());
        }
        let t = s.p.channel_mut(i).unwrap();
        t.native.lanes.retain(|l| l.0 != name);
        if !remove {
            let points = points.iter().map(|(at, v)| {
                let v = v.as_f64().ok_or("A point needs a number as its value.")? as f32;
                let v = if name == "Volume" { gain(v) } else { v };
                Ok([*at, ((v - lo) / (hi - lo)).clamp(0., 1.)])
            }).collect::<Result<Vec<_>>>()?;
            t.native.lanes.push((name.into(), lo, hi, points));
        }
        s.nav.auto = (!remove).then(|| (i, LANE, s.p.channel(i).unwrap().native.lanes.len() as u32 - 1));
    } else {
        let j = s.ai_slot(&a, i)?;
        let slot = s.p.channel_mut(i).and_then(|t| t.slot_mut(j)).unwrap();
        let (id, name) = setting(slot, target)?;
        if remove {
            s.delete_automation((i, j, id));
            return tell(s, i);
        }
        let (mut list, mut now) = (vec![], slot.wet);
        for (at, v) in points {
            let u = if id == MIX {
                v.as_f64().ok_or("'Mix' goes from 0 to 1.")? as f32
            } else if let Some(kind) = slot.native() {
                let p = &kind.params()[id as usize];
                now = p.normal(kind.values(&slot.data)[id as usize]);
                p.normal(parse(p, v)?)
            } else {
                let live = slot.live.clone().ok_or("This plug-in is not running.")?;
                let mut plug = live.control.lock().map_err(project::err)?;
                now = plug.get_parameters()?.iter().find(|p| p.id == id).map_or(0., |p| p.value as f32);
                dial(&mut plug, id, v)? as f32
            };
            list.push([at, u.clamp(0., 1.)]);
        }
        slot.baseline.entry(id).or_insert(now);
        slot.curves.retain(|c| c.0 != id);
        slot.curves.push((id, name, list));
        s.nav.auto = Some((i, j, id));
    }
    s.changed = true;
    let args = json!({"track": if i == MASTER { json!("master") } else { json!(i + 1) }});
    let Step::Done(v) = super::read::track(s, Args(&args))? else { return Err("".into()) };
    Ok(Step::Done(json!({"automation": v["automation"]})))
}
pub fn route(s: &mut Studio, a: Args) -> Result<Step> {
    let (from, to) = (s.ai_song_track(&a, "from")?, s.ai_song_track(&a, "to")?);
    let level = a.within("level_db", -100., LOUDEST)?;
    let blocked = || "That would feed a track back into itself.".to_string();
    match a.text("kind").unwrap_or("send") {
        "send" => {
            s.p.make_bus(to);
            if !s.p.route(from, to, 2) {
                return Err(blocked());
            }
            if let Some(e) = s.p.tracks[from].routing.sends.iter_mut().find(|e| e.0 == to && !e.2) {
                e.1 = gain(level.unwrap_or(-6.));
            }
        }
        "sidechain" => {
            if !s.p.route(from, to, 3) {
                return Err(blocked());
            }
            s.wire_sidechain(to);
        }
        "none" => {
            s.p.tracks[from].routing.sends.retain(|e| e.0 != to);
            s.wire_sidechain(to);
        }
        other => return Err(format!("There is no kind '{other}'.")),
    }
    s.changed = true;
    tell(s, from)
}
// Words and numbers as a plug-in shows them, also for one that only tells its current value.
#[test]
#[ignore]
fn a_real_knob_by_its_text() {
    let var = |k: &str| std::env::var(k).unwrap();
    let fx = Insert::load(var("RUSTLE_TEST_FX").as_ref(), 48000, &[]).unwrap();
    let mut plug = fx.live.as_ref().unwrap().control.lock().unwrap();
    for pair in var("RUSTLE_TEST_TEXT").split('|') {
        let (name, want) = pair.split_once('=').unwrap();
        let p = plug.get_parameters().unwrap().into_iter().find(|p| p.name == name).unwrap();
        let u = dial(&mut plug, p.id, &want.into()).unwrap();
        let now = plug.get_parameters().unwrap().into_iter().find(|q| q.id == p.id).unwrap().value;
        assert!((now - p.value).abs() < 1e-3, "{name}: the search moved the knob from {} to {now}", p.value);
        plug.set_parameter(p.id, u).unwrap();
        println!("knob {name} wanted {want} got {u:.4} {}", plug.format_parameter(p.id, u).unwrap());
    }
}
