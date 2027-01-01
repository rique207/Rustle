// Ideas, playback, measuring, mixing and files.
use super::read::{brief, summary};
use super::tools::*;
use super::*;
use crate::ideas::{self, Setup, Target, View, PARTS, SCALES};
use crate::native::KEYS;

pub fn idea(s: &mut Studio, a: Args) -> Result<Step> {
    let part = named(a.word("part")?, PARTS.iter().map(|p| p.1)).ok_or("There is no such part.")?;
    let mut set = Setup { part: PARTS[part].0, seed: ideas::fresh(), ..Default::default() };
    let (styles, feels) = ideas::lists();
    if let Some(v) = a.text("style") {
        set.style = named(v, styles.iter().copied()).ok_or_else(|| format!("Styles: {}.", styles.join(", ")))?;
    }
    if let Some(v) = a.text("feel") {
        set.feel = named(v, feels.iter().copied()).ok_or_else(|| format!("Feelings: {}.", feels.join(", ")))?;
    }
    // The key that the song already has, unless another one is asked for.
    if let Some((key, scale)) = ideas::find_key(&s.p) {
        (set.key, set.scale) = (key, scale);
    } else if let Some(scale) = ideas::scale_of(set.style) {
        set.scale = scale;
    }
    if let Some(v) = a.text("key") {
        set.key = KEYS.iter().position(|k| k.eq_ignore_ascii_case(v)).or_else(|| key(&format!("{v}4").into()).map(|k| k as usize % 12)).ok_or("Keys are C, C#, D and so on.")? as u8;
    }
    if let Some(v) = a.text("scale") {
        set.scale = named(v, SCALES.iter().map(|k| k.0)).ok_or_else(|| format!("Scales: {}.", SCALES.map(|k| k.0).join(", ")))?;
    }
    set.bars = a.within("bars", 1., 16.)?.map_or(set.bars, |v| v as usize);
    set.density = a.within("density", 0., 1.)?.unwrap_or(set.density);
    set.variation = a.within("variation", 0., 1.)?.unwrap_or(set.variation);
    set.human = a.within("human", 0., 1.)?.unwrap_or(set.human);
    set.octave = a.within("octave", -2., 2.)?.map_or(0, |v| v as i32);
    set.seed = a.within("seed", 1., 4e9)?.map_or(set.seed, |v| v as u32);
    let at = a.within("at", 0., 65536.)?.unwrap_or(0.);
    let here = a.get("track").map(|_| s.ai_song_track(&a, "track")).transpose()?;
    let pat = a.place("pattern")?.unwrap_or(0);
    let around = ideas::around(&s.p, View::Song(at), set.bars * 16, here);
    let notes = ideas::generate(&set, &around);
    let target = if here.is_some() { Target::Here } else { Target::New };
    if let Some(i) = here {
        let t = &mut s.p.tracks[i];
        if pat > t.patterns.len() {
            return Err(format!("{} has {} patterns.", t.name, t.patterns.len()));
        }
        if t.patterns.len() == pat {
            t.patterns.push(vec![]);
        }
    }
    let got = ideas::place(&mut s.p, &set, &notes, target, (here.unwrap_or(0), pat), at).ok_or("That track holds audio and cannot play notes.")?;
    s.select(got[0]);
    s.show_pattern(got[0], if here.is_some() { pat } else { 0 });
    s.changed = true;
    let chords: Vec<_> = around.chords.iter().map(|c| json!([c.at, ideas::chord_name(c)])).collect();
    Ok(Step::Done(json!({
        "track": brief(&s.p, got[0]), "notes": notes.len(), "seed": set.seed, "style": styles[set.style], "feel": feels[set.feel],
        "key": format!("{} {}", KEYS[set.key as usize % 12], SCALES[set.scale].0), "chords_it_follows": chords, "usual_bpm": ideas::tempo_of(set.style),
    })))
}
pub fn play(s: &mut Studio, a: Args) -> Result<Step> {
    if s.recording() {
        return Err("The user is recording right now.".into());
    }
    let at = a.within("at", 0., 65536.)?;
    match a.word("action")? {
        "play" => {
            if s.a.is_none() {
                return Err("There is no sound device. The user can choose one in Settings > Audio.".into());
            }
            if s.playing() {
                s.stop();
            }
            if s.pattern_mode {
                s.pattern_mode = false;
                s.sync = true;
            }
            if let Some(at) = at {
                s.seek(at);
            }
            s.play();
        }
        "stop" => {
            if s.playing() {
                s.stop();
            }
        }
        "seek" => s.seek(at.ok_or("'at' is missing.")?),
        "loop" => {
            s.zone = match (a.within("from", 0., 65536.)?, a.within("to", 0., 65536.)?) {
                (Some(l), Some(r)) if r > l => Some((l, r)),
                (None, None) => None,
                _ => return Err("A loop needs 'from' and a later 'to'.".into()),
            };
            s.update_zone();
        }
        other => return Err(format!("There is no action '{other}'.")),
    }
    Ok(Step::Done(json!({"playing": s.playing(), "loop": s.zone.map(|z| [z.0, z.1])})))
}
fn span(s: &Studio, a: &Args) -> Result<Option<(f32, f32)>> {
    let end = s.p.bars as f32 * 16.;
    match (a.within("from", 0., 65536.)?, a.within("to", 0., 65536.)?) {
        (None, None) => Ok(None),
        (l, r) => {
            let (l, r) = (l.unwrap_or(0.), r.unwrap_or(end).min(end));
            if r - l < 1. { Err(format!("'to' has to come after 'from'. The song ends at {end}.")) } else { Ok(Some((l, r))) }
        }
    }
}
// Work on another thread, looked at in every frame.
fn wait<T: Send + 'static>(job: impl FnOnce() -> Result<T> + Send + 'static, then: impl Fn(&mut Studio, T) -> Result<Value> + 'static) -> Step {
    let (tx, rx) = channel();
    std::thread::spawn(move || tx.send(job()));
    Step::Later(Box::new(move |s| match rx.try_recv() {
        Ok(Ok(v)) => Some(then(s, v)),
        Ok(Err(e)) => Some(Err(e)),
        Err(TryRecvError::Empty) => None,
        Err(_) => Some(Err("It ended early because of a problem in an effect.".into())),
    }))
}
pub fn measure(s: &mut Studio, a: Args) -> Result<Step> {
    let part = span(s, &a)?;
    if part.is_some_and(|(l, r)| (r - l) * 15. / s.p.bpm > 900.) {
        return Err("At most 15 minutes at once.".into());
    }
    let every = a.flag("tracks") != Some(false);
    s.p.capture()?;
    let p = s.p.clone();
    Ok(wait(move || auto::inspect(&p, part, every), |_, v| Ok(v)))
}
pub fn auto(s: &mut Studio, a: Args, mode: usize) -> Result<Step> {
    let style = match a.text("style") {
        Some(v) => Some(named(v, auto::STYLES.iter().map(|k| k.name)).ok_or_else(|| format!("Styles: {}.", auto::STYLES.iter().map(|k| k.name).collect::<Vec<_>>().join(", ")))?),
        None => None,
    };
    s.auto_begin(mode, style, a.flag("keep_tempo") != Some(false), a.flag("own_effects_only") == Some(true))?;
    Ok(Step::Later(Box::new(|s| s.auto_result())))
}
pub fn undo(s: &mut Studio, a: Args) -> Result<Step> {
    if s.recording() {
        return Err("The user is recording right now.".into());
    }
    let redo = a.flag("redo") == Some(true);
    let left = |s: &Studio| s.co_steps().unwrap_or((s.undo.len(), s.redo.len()));
    let (mut done, mut skipped) = (0, 0);
    for _ in 0..a.within("steps", 1., 30.)?.unwrap_or(1.) as usize {
        let (back, on) = left(s);
        if if redo { on == 0 } else { back == 0 } {
            break;
        }
        let other = std::mem::take(&mut s.status);
        s.undo(redo);
        // With friends a step is skipped when one of them has changed the same thing since.
        let (b, o) = left(s);
        if if redo { b > back } else { o > on } {
            done += 1;
        } else {
            skipped += 1;
        }
        if s.status.is_empty() {
            s.status = other;
        }
    }
    let (back, on) = left(s);
    Ok(Step::Done(json!({"steps": done, "changed_by_a_friend_since": skipped, "left": if redo { on } else { back }, "tracks": s.p.tracks.iter().map(|t| t.name.as_str()).collect::<Vec<_>>()})))
}

// ---- Files ----

// The open song goes away. It must neither get lost nor ask the user for a name.
fn leave(s: &mut Studio, a: &Args) -> Result<()> {
    if s.recording() {
        return Err("The user is recording right now.".into());
    }
    if s.job.is_some() {
        return Err("An export is running.".into());
    }
    let friends = s.co_friends();
    if !friends.is_empty() && a.flag("leave_friends") != Some(true) {
        return Err(format!("The user is making this song together with {}. Another song would end that. Ask the user first, then pass 'leave_friends'.", friends.join(", ")));
    }
    s.fx.window = None;
    if s.path.is_some() || s.demo {
        if s.dirty && !s.save(false) {
            return Err(format!("The open song could not be saved: {}", s.status));
        }
    } else if s.dirty && !s.p.tracks.is_empty() && a.flag("discard") != Some(true) {
        return Err("The open song has no file yet and would be lost. Save it with save_song first, or pass 'discard'.".into());
    }
    s.dirty = false;
    Ok(())
}
pub fn new_song(s: &mut Studio, a: Args) -> Result<Step> {
    let title: String = a.word("title")?.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).take(80).collect();
    let title = title.trim().trim_end_matches('.').to_owned();
    if title.is_empty() {
        return Err("The title has no letters that a file can have.".into());
    }
    let bpm = a.within("bpm", 20., 400.)?;
    let root = match a.text("folder") {
        Some(f) => PathBuf::from(f),
        None => PathBuf::from(std::env::var_os("USERPROFILE").ok_or("No home folder")?).join("Music").join("Rustle"),
    };
    if !root.is_absolute() {
        return Err("'folder' has to be a full path.".into());
    }
    leave(s, &a)?;
    let dir = std::iter::once(title.clone()).chain((2..).map(|k| format!("{title} {k}"))).map(|n| root.join(n)).find(|d| !d.exists()).unwrap();
    fs::create_dir_all(&dir).map_err(project::err)?;
    let mut p = Project::blank();
    p.title = dir.file_name().unwrap_or_default().to_string_lossy().into();
    p.bpm = bpm.unwrap_or(p.bpm);
    let path = dir.join(format!("{}.rustle", p.title));
    p.archive(&path).and_then(|_| p.save(&path))?;
    s.replace(p, Some(path));
    Ok(Step::Done(summary(s)))
}
pub fn open_song(s: &mut Studio, a: Args) -> Result<Step> {
    let path = PathBuf::from(a.word("path")?);
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("rustle")) || !path.is_file() {
        return Err(format!("There is no .rustle file at {}.", path.display()));
    }
    leave(s, &a)?;
    s.notice = None;
    s.open_async(path.clone());
    // Nothing else runs while the song is being read.
    Ok(Step::Later(Box::new(move |s| {
        let note = s.notice.take();
        Some(if s.path.as_ref() == Some(&path) {
            let mut v = summary(s);
            if let Some(n) = note {
                v["warning"] = n.into();
            }
            Ok(v)
        } else {
            Err(note.unwrap_or("The song could not be opened.".into()))
        })
    })))
}
pub fn recent(s: &mut Studio, _: Args) -> Result<Step> {
    let list: Vec<_> = s.prefs.recent.iter().filter(|p| p.is_file()).take(30).collect();
    Ok(Step::Done(json!({"songs": list})))
}
// A new file in a folder that is there, without replacing anything by accident.
fn target(a: &Args, same: Option<&PathBuf>) -> Result<PathBuf> {
    let path = PathBuf::from(a.word("path")?);
    if !path.is_absolute() || path.file_stem().is_none() {
        return Err("'path' has to be a full path.".into());
    }
    if path.exists() && Some(&path) != same && a.flag("overwrite") != Some(true) {
        return Err(format!("{} exists. Choose another name, or pass 'overwrite' if the user wants to replace it.", path.display()));
    }
    fs::create_dir_all(path.parent().ok_or("No folder")?).map_err(project::err)?;
    Ok(path)
}
fn ending(path: &std::path::Path) -> String {
    path.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}
pub fn save_song(s: &mut Studio, a: Args) -> Result<Step> {
    let old = s.path.clone();
    if a.text("path").is_some() {
        let path = target(&a, old.as_ref())?;
        if ending(&path) != "rustle" {
            return Err("A song ends in .rustle.".into());
        }
        s.path = Some(path);
        s.demo = false;
    } else if old.is_none() {
        return Err("This song has no file yet. Give a 'path' ending in .rustle.".into());
    }
    if !s.save(false) {
        s.path = old;
        return Err(format!("The song was not saved: {}", s.status));
    }
    Ok(Step::Done(json!({"saved": s.path})))
}
pub fn export(s: &mut Studio, a: Args) -> Result<Step> {
    if s.job.is_some() {
        return Err("An export is already running.".into());
    }
    let same = s.path.clone();
    let path = PathBuf::from(a.word("path")?);
    let end = ending(&path);
    let kind = video::FORMATS.iter().take(10).position(|f| f.1 == end).ok_or("The path has to end in wav, mp3, flac, ogg, m4a, aac, opus, aiff or wv.")?;
    let encoder = [s.prefs.ffmpeg.clone(), video::backend()].into_iter().find(|p| p.is_file());
    if kind != 0 && encoder.is_none() {
        return Err("The converter for this format is not here yet. Export a WAV, or ask the user to export this format once in Rustle, which fetches it.".into());
    }
    let zone = span(s, &a)?;
    let quality = match a.text("quality") {
        Some(q) => ["low", "medium", "high", "best"].iter().position(|k| *k == q).ok_or("Qualities: low, medium, high, best.")?,
        None => 2,
    };
    let path = target(&a, same.as_ref())?;
    let (hz, bits) = crate::export::LEVELS[quality];
    let (mono, norm, stems) = (a.flag("mono") == Some(true), a.flag("normalize") == Some(true), a.flag("stems") == Some(true));
    s.p.capture()?;
    let p = s.p.clone();
    render::begin(if stems { render::chosen(&p).len() + 1 } else { 1 });
    Ok(wait(move || {
        let Some(bin) = encoder.filter(|_| kind != 0) else {
            let text = render::section(&p, &path, hz, bits, mono, norm, true, zone)?;
            if stems {
                render::stems(p, &path, hz, bits, mono, true, zone)?;
            }
            return Ok(text);
        };
        let tmp = path.with_extension(format!("{}.render.wav", std::process::id()));
        let rate = if matches!(kind, 3 | 7 | 8 | 9) { hz } else { 48000 };
        render::section(&p, &tmp, rate, 24, mono, norm, true, zone)?;
        let result = video::encode(&bin, &tmp, &path, None, kind, quality);
        let _ = fs::remove_file(&tmp);
        if stems && result.is_ok() {
            render::stems(p, &path, hz, bits, mono, true, zone)?;
        }
        result
    }, |_, text: String| Ok(json!({"exported": text}))))
}
pub fn export_midi(s: &mut Studio, a: Args) -> Result<Step> {
    let path = target(&a, None)?;
    if !matches!(ending(&path).as_str(), "mid" | "midi") {
        return Err("The path has to end in .mid.".into());
    }
    midi::write(&path, &s.p)?;
    Ok(Step::Done(json!({"exported": path})))
}
pub fn show(s: &mut Studio, a: Args) -> Result<Step> {
    let view = a.word("view")?;
    let i = a.get("track").map(|_| s.ai_track(&a, "track")).transpose()?;
    if let Some(i) = i.filter(|i| *i < s.p.tracks.len()) {
        let pat = a.place("pattern")?.unwrap_or(0);
        if pat >= s.p.tracks[i].patterns.len() {
            return Err("There is no such pattern.".into());
        }
        s.select(i);
        s.pat = pat;
    }
    s.landing = false;
    s.expanded = view == "playlist";
    match view {
        "channel_rack" => s.tab = 0,
        "piano_roll" => (s.tab, s.nav.piano) = (1, true),
        "mixer" => s.tab = 2,
        "playlist" => {}
        "effect" => {
            let i = i.ok_or("'track' is missing.")?;
            let j = s.ai_slot(&a, i)?;
            let slot = s.p.channel_mut(i).and_then(|t| t.slot_mut(j)).unwrap();
            if slot.native().is_some() {
                s.open_panel(i, j);
            } else {
                s.fx.editing = Some((i, j));
                s.fx.original = true;
            }
        }
        other => return Err(format!("There is no view '{other}'.")),
    }
    Ok(Step::Done(json!({"shown": view})))
}
