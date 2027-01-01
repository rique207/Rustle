// The interface itself: seeing it, using it with mouse and keys, and its settings. Whatever has
// no tool of its own is reached this way.
use super::tools::*;
use super::*;
use crate::ask;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Vec2, ViewportCommand};

// What reaches the interface in one frame.
#[derive(Default)]
pub struct Beat {
    events: Vec<Event>,
    mods: Modifiers,
    pause: u64,
}
#[derive(Default)]
pub struct Hands {
    pub ctx: Option<egui::Context>,
    beats: std::collections::VecDeque<Beat>,
    until: Option<Instant>,
    // Points for each pixel of the last picture.
    unit: f32,
    shot: Option<Arc<egui::ColorImage>>,
    watching: bool,
}
impl Hands {
    pub fn inject(&mut self, raw: &mut egui::RawInput) {
        if self.until.is_some_and(|t| Instant::now() < t) {
            return;
        }
        self.until = None;
        let Some(b) = self.beats.pop_front() else { return };
        // The real mouse would pull the pointer away in the middle of a drag.
        raw.events.retain(|e| !matches!(e, Event::PointerMoved(_) | Event::MouseMoved(_) | Event::PointerGone));
        raw.events.extend(b.events);
        raw.modifiers = b.mods;
        raw.focused = true;
        if b.pause > 0 {
            self.until = Some(Instant::now() + Duration::from_millis(b.pause));
        }
    }
    pub fn watch(&mut self, ctx: &egui::Context) {
        if self.ctx.is_none() {
            self.ctx = Some(ctx.clone());
        }
        if self.watching {
            ctx.input(|i| {
                for e in &i.raw.events {
                    if let Event::Screenshot { image, .. } = e {
                        self.shot = Some(image.clone());
                    }
                }
            });
        }
    }
    pub fn busy(&self) -> bool {
        !self.beats.is_empty() || self.until.is_some()
    }
}

fn base64(data: &[u8]) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len() * 4 / 3 + 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            out.push(if k <= c.len() { LETTERS[(n >> (18 - 6 * k) & 63) as usize] as char } else { '=' });
        }
    }
    out
}
// Smaller, because every pixel costs the AI something. Averages what falls together.
fn shrink(image: &egui::ColorImage, wide: usize) -> (usize, usize, Vec<u8>) {
    let [w, h] = image.size;
    let k = (w as f32 / wide as f32).max(1.);
    let (nw, nh) = ((w as f32 / k) as usize, (h as f32 / k) as usize);
    let mut out = Vec::with_capacity(nw * nh * 3);
    let edge = |i: usize, end: usize| ((i as f32 * k) as usize).min(end - 1);
    for y in 0..nh {
        for x in 0..nw {
            let mut sum = [0u32; 3];
            let (x0, y0) = (edge(x, w), edge(y, h));
            let (x1, y1) = (edge(x + 1, w).max(x0 + 1), edge(y + 1, h).max(y0 + 1));
            for py in y0..y1 {
                for p in &image.pixels[py * w + x0..py * w + x1] {
                    for (s, v) in sum.iter_mut().zip(p.to_array()) {
                        *s += v as u32;
                    }
                }
            }
            let n = ((x1 - x0) * (y1 - y0)) as u32;
            out.extend(sum.map(|s| (s / n) as u8));
        }
    }
    (nw, nh, out)
}
fn png(image: &egui::ColorImage, wide: usize) -> Result<(usize, usize, String)> {
    let (w, h, px) = shrink(image, wide);
    let mut data = vec![];
    let mut e = ::png::Encoder::new(&mut data, w as u32, h as u32);
    e.set_color(::png::ColorType::Rgb);
    let mut writer = e.write_header().map_err(project::err)?;
    writer.write_image_data(&px).map_err(project::err)?;
    writer.finish().map_err(project::err)?;
    Ok((w, h, base64(&data)))
}
// Asks for a picture once the interface is at rest.
fn picture(mut text: Value, wide: usize) -> Later {
    let start = Instant::now();
    let mut asked = false;
    Box::new(move |s| {
        let ctx = s.ai.hands.ctx.clone()?;
        if !asked {
            if ctx.input(|i| i.viewport().minimized == Some(true)) {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            }
            // Windows that open or close need a moment.
            if start.elapsed().as_millis() < 350 {
                return None;
            }
            (s.ai.hands.shot, s.ai.hands.watching) = (None, true);
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            asked = true;
            return None;
        }
        let Some(image) = s.ai.hands.shot.take() else {
            if start.elapsed().as_secs() < 8 {
                return None;
            }
            s.ai.hands.watching = false;
            return Some(Err("Rustle could not take a picture of its window.".into()));
        };
        s.ai.hands.watching = false;
        Some(png(&image, wide).map(|(w, h, data)| {
            s.ai.hands.unit = ctx.screen_rect().width() / w as f32;
            text["picture_size"] = json!([w, h]);
            json!({"picture": data, "text": text})
        }))
    })
}
pub fn look(_: &mut Studio, a: Args) -> Result<Step> {
    let wide = a.within("width", 400., 3840.)?.unwrap_or(1400.) as usize;
    Ok(Step::Later(picture(json!({}), wide)))
}
fn keys(text: &str) -> Result<(Modifiers, Key)> {
    let mut m = Modifiers::NONE;
    let mut last = None;
    for part in text.split('+').map(str::trim) {
        match part.to_lowercase().as_str() {
            "ctrl" | "cmd" | "control" => m |= Modifiers::CTRL | Modifiers::COMMAND,
            "shift" => m |= Modifiers::SHIFT,
            "alt" => m |= Modifiers::ALT,
            _ => last = Key::from_name(part).or_else(|| Key::from_name(&part.to_uppercase())),
        }
    }
    last.map(|k| (m, k)).ok_or_else(|| format!("'{text}' is not a key. Write it like Ctrl+S, F7, Space or Enter."))
}
fn press(m: Modifiers, key: Key) -> Vec<Beat> {
    let word = match key {
        _ if !m.ctrl || m.shift || m.alt => None,
        Key::C => Some(Event::Copy),
        Key::X => Some(Event::Cut),
        Key::V => Some(Event::Paste("Rustle".into())),
        _ => None,
    };
    let stroke = |pressed| Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers: m };
    let down = word.unwrap_or_else(|| stroke(true));
    vec![Beat { events: vec![down], mods: m, pause: 0 }, Beat { events: vec![stroke(false)], mods: m, pause: 0 }, Beat::default()]
}
fn beats(s: &Studio, v: &Value) -> Result<Vec<Beat>> {
    let a = Args(v);
    let unit = s.ai.hands.unit;
    if unit == 0. && ["click", "drag", "hover", "scroll"].iter().any(|k| a.get(k).is_some()) {
        return Err("Places are pixels of a picture, so call look first.".into());
    }
    let numbers = |key: &str, n: usize| -> Result<Vec<f32>> {
        let list: Option<Vec<f32>> = a.list(key)?.map(|l| l.iter().filter_map(|v| v.as_f64().map(|v| v as f32)).collect());
        list.filter(|l| l.len() == n).ok_or_else(|| format!("'{key}' takes {n} numbers."))
    };
    let mut mods = Modifiers::NONE;
    if let Some(m) = a.text("with") {
        mods = keys(&format!("{m}+A"))?.0;
    }
    let button = match a.text("button") {
        Some("right") => PointerButton::Secondary,
        Some("middle") => PointerButton::Middle,
        _ => PointerButton::Primary,
    };
    let beat = |events: Vec<Event>| Beat { events, mods, pause: 0 };
    let push = |pos: Pos2, pressed: bool| beat(vec![Event::PointerButton { pos, button, pressed, modifiers: mods }]);
    let go = |pos: Pos2| beat(vec![Event::PointerMoved(pos)]);
    if a.get("click").is_some() {
        let p = numbers("click", 2)?;
        let p = Pos2::new(p[0] * unit, p[1] * unit);
        let mut out = vec![go(p), go(p)];
        for _ in 0..a.within("times", 1., 3.)?.unwrap_or(1.) as usize {
            out.extend([push(p, true), push(p, false)]);
        }
        out.push(beat(vec![]));
        return Ok(out);
    }
    if a.get("drag").is_some() {
        let p = numbers("drag", 4)?;
        let (from, to) = (Pos2::new(p[0], p[1]) * unit, Pos2::new(p[2], p[3]) * unit);
        let mut out = vec![go(from), go(from), push(from, true)];
        out.extend((1..=10).map(|k| go(from + (to - from) * (k as f32 / 10.))));
        out.extend([go(to), push(to, false), beat(vec![])]);
        return Ok(out);
    }
    if a.get("hover").is_some() {
        let p = numbers("hover", 2)?;
        let mut out = vec![go(Pos2::new(p[0], p[1]) * unit)];
        out.push(Beat { pause: 700, ..Beat::default() });
        return Ok(out);
    }
    if a.get("scroll").is_some() {
        let p = numbers("scroll", 3)?;
        let wheel = Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0., -p[2]), modifiers: mods };
        return Ok(vec![go(Pos2::new(p[0], p[1]) * unit), beat(vec![wheel]), Beat { pause: 250, ..Beat::default() }]);
    }
    if let Some(t) = a.get("type").and_then(Value::as_str) {
        return Ok(vec![beat(vec![Event::Text(t.into())]), beat(vec![])]);
    }
    if let Some(k) = a.text("key") {
        let (m, k) = keys(k)?;
        return Ok(press(m, k));
    }
    if let Some(id) = a.text("command") {
        let list = || crate::binds::COMMANDS.iter().map(|c| format!("{} ({})", c.id, c.name)).collect::<Vec<_>>().join(", ");
        let c = crate::binds::find(id).ok_or_else(|| format!("Commands: {}.", list()))?;
        let (m, k) = keys(&crate::binds::keys(&s.prefs.keys, c)).map_err(|_| "The user gave this command no keys.".to_string())?;
        return Ok(press(m, k));
    }
    if let Some(ms) = a.within("wait", 1., 10_000.)? {
        return Ok(vec![Beat { pause: ms as u64, ..Beat::default() }]);
    }
    Err(format!("{v} is not an action. Use click, drag, hover, scroll, type, key, command or wait."))
}
pub fn use_app(s: &mut Studio, a: Args) -> Result<Step> {
    let list = a.list("actions")?.ok_or("'actions' is missing.")?;
    if list.len() > 100 {
        return Err("At most 100 actions at once.".into());
    }
    let mut all = vec![];
    for v in list {
        all.extend(beats(s, v)?);
    }
    let mut files: Vec<PathBuf> = a.list("files")?.into_iter().flatten().filter_map(|v| v.as_str()).map(PathBuf::from).collect();
    files.extend(a.text("file").map(PathBuf::from));
    if let Some(f) = files.iter().find(|f| !f.is_absolute()) {
        return Err(format!("{} is not a full path.", f.display()));
    }
    ask::give(Some(ask::Given { files, yes: a.flag("answer"), open: vec![] }));
    s.ai.hands.beats.extend(all);
    let wide = a.within("width", 400., 3840.)?.unwrap_or(1400.) as usize;
    let quiet = a.flag("picture") == Some(false);
    let mut rest = 0;
    let mut then: Option<Later> = None;
    Ok(Step::Later(Box::new(move |s| {
        if let Some(then) = &mut then {
            return then(s);
        }
        // A few more frames, in which the last click takes effect.
        rest = if s.ai.hands.busy() { 0 } else { rest + 1 };
        if rest < 5 {
            return None;
        }
        let open = ask::give(None).map(|g| g.open).unwrap_or_default();
        let mut text = json!({"done": true, "status": s.status, "notice": s.notice});
        if !open.is_empty() {
            text["asked"] = open.into();
            text["hint"] = "Rustle asked for this and got no answer, so nothing came of it. Repeat the actions with 'file' or 'answer'.".into();
        }
        if quiet {
            return Some(Ok(text));
        }
        then = Some(picture(text, wide));
        None
    })))
}

// ---- Settings and the rest ----

// Lists that Rustle keeps for itself, a program that it starts, and the door of the AI.
const PRIVATE: [&str; 8] = ["ffmpeg", "no_ai", "recent", "faces", "sounds", "desk", "looks", "skin"];
pub fn settings(s: &mut Studio, a: Args) -> Result<Step> {
    let mut all = serde_json::to_value(&s.prefs).map_err(project::err)?;
    if let Some(new) = a.get("set") {
        let new = new.as_object().ok_or("'set' has to be an object.")?;
        let map = all.as_object_mut().unwrap();
        let mut sound = s.audio_draft.clone();
        for (k, v) in new {
            if PRIVATE.contains(&k.as_str()) || !map.contains_key(k) {
                return Err(format!("There is no setting '{k}' here. Call settings without 'set' to see them. Backgrounds and looks are in use_app."));
            }
            let bad = || format!("'{k}' does not take {v}.");
            // The sound device changes only when the new one works.
            match k.as_str() {
                "driver" => sound.0 = v.as_u64().filter(|v| (*v as usize) < driver::NAMES.len()).ok_or_else(bad)? as usize,
                "output" => sound.1 = v.as_str().ok_or_else(bad)?.into(),
                "input" => sound.2 = v.as_str().ok_or_else(bad)?.into(),
                "buf" => sound.3 = v.as_u64().filter(|v| *v <= 8192).ok_or_else(bad)? as u32,
                _ => {
                    map.insert(k.clone(), v.clone());
                }
            }
        }
        let mut prefs: Prefs = serde_json::from_value(all).map_err(|e| format!("A value does not fit: {e}"))?;
        prefs.scale = prefs.scale.clamp(0.6, 1.9);
        if let Some(ctx) = s.ai.hands.ctx.as_ref().filter(|_| prefs.scale != s.prefs.scale) {
            ctx.set_zoom_factor(prefs.scale);
        }
        let folder = prefs.folder != s.prefs.folder;
        s.prefs = prefs;
        if folder {
            s.refresh();
        }
        if sound != s.audio_draft {
            s.audio_draft = sound;
            s.settle_audio(false);
            if let Some(e) = s.audio_error.clone() {
                return Err(e);
            }
        }
        if !cfg!(test) {
            s.persist();
        }
        all = serde_json::to_value(&s.prefs).map_err(project::err)?;
    }
    let map = all.as_object_mut().unwrap();
    PRIVATE.iter().for_each(|k| {
        map.remove(*k);
    });
    Ok(Step::Done(json!({
        "settings": all, "drivers": driver::NAMES, "outputs": s.outputs, "inputs": s.inputs,
        "meaning": {"motion": "0 all animations, 1 quick, 2 none", "rec_mode": "record button: 0 microphone, 1 MIDI notes, 2 both", "click": "metronome while recording", "roots": "sample folders", "scale": "size of the interface", "buf": "0 automatic", "keys": "changed shortcuts as [command, keys]"},
    })))
}
pub fn notepad(s: &mut Studio, a: Args) -> Result<Step> {
    if let Some(new) = a.get("text") {
        let new = new.as_str().ok_or("'text' has to be a text.")?;
        let text = if a.flag("add") == Some(true) { format!("{}\n{new}", s.notes.text().trim_end()) } else { new.into() };
        s.notes = notes::Book::parse(&text);
        s.notes.changed = Some(Instant::now());
    }
    Ok(Step::Done(json!({"text": s.notes.text()})))
}
pub fn record(s: &mut Studio, a: Args) -> Result<Step> {
    match (a.word("action")?, s.recording()) {
        ("start", true) => return Err("A recording is already running.".into()),
        ("start", false) => {
            if a.get("track").is_some() {
                let i = s.ai_song_track(&a, "track")?;
                s.select(i);
            }
            if let Some(at) = a.within("at", 0., 65536.)? {
                s.seek(at);
            }
            s.record();
            if !s.recording() {
                return Err(format!("The recording did not start: {}", s.status));
            }
        }
        ("stop", true) => s.stop(),
        ("stop", false) => return Err("No recording is running.".into()),
        _ => return Err("'action' is start or stop.".into()),
    }
    Ok(Step::Done(json!({"recording": s.recording()})))
}
pub fn consolidate(s: &mut Studio, a: Args) -> Result<Step> {
    let i = s.ai_song_track(&a, "track")?;
    let n = s.p.tracks[i].clips.len();
    let list: Vec<usize> = match a.list("clips")? {
        Some(l) => l.iter().map(|v| v.as_u64().and_then(|v| (v as usize).checked_sub(1)).filter(|v| *v < n).ok_or_else(|| format!("The track has {n} clips."))).collect::<Result<_>>()?,
        None => (0..n).collect(),
    };
    if s.bounce.is_some() {
        return Err("Clips are already being consolidated.".into());
    }
    s.select(i);
    s.nav.selected = list.into_iter().map(|j| (i, j)).collect();
    s.notice = None;
    s.consolidate(a.flag("from_start") == Some(true));
    if s.bounce.is_none() {
        return Err(s.notice.take().unwrap_or("Nothing to consolidate.".into()));
    }
    Ok(Step::Later(Box::new(move |s| {
        if s.bounce.is_some() {
            return None;
        }
        Some(match s.notice.take() {
            Some(e) => Err(e),
            None => Ok(super::read::summary(s)["tracks"].take()),
        })
    })))
}
pub fn preset(s: &mut Studio, a: Args) -> Result<Step> {
    let file = |name: &str| {
        let p = PathBuf::from(name);
        let p = if p.is_absolute() { p } else { crate::preset::folder().join(name.replace(['/', '\\', ':'], "-")) };
        if crate::preset::is_preset(&p) { p } else { PathBuf::from(format!("{}.rst", p.display())) }
    };
    match a.word("action")? {
        "list" => {
            let list: Vec<_> = fs::read_dir(crate::preset::folder()).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| crate::preset::is_preset(p)).collect();
            Ok(Step::Done(json!({"presets": list})))
        }
        "save" => {
            let i = s.ai_track(&a, "track")?;
            let path = file(a.word("name")?);
            if path.exists() && a.flag("overwrite") != Some(true) {
                return Err(format!("{} exists. Pass 'overwrite' to replace it.", path.display()));
            }
            fs::create_dir_all(path.parent().ok_or("No folder")?).map_err(project::err)?;
            let t = s.p.channel_mut(i).unwrap();
            for slot in t.instrument.iter_mut().chain(&mut t.inserts) {
                slot.capture()?;
            }
            crate::preset::pack(t).save(&path)?;
            s.refresh();
            Ok(Step::Done(json!({"saved": path})))
        }
        "load" => {
            let path = file(a.word("name")?);
            if !path.is_file() {
                return Err(format!("There is no preset {}.", path.display()));
            }
            let i = a.get("track").map(|_| s.ai_track(&a, "track")).transpose()?;
            s.notice = None;
            s.load_preset(path, i);
            s.ai.held = Some(i.unwrap_or(s.p.tracks.len().saturating_sub(1)));
            Ok(Step::Later(Box::new(move |s| {
                if s.fx.preset.is_some() {
                    return None;
                }
                Some(match s.notice.take() {
                    Some(e) => Err(e),
                    None => s.ai.held.take().map(|i| super::read::brief(&s.p, i)).ok_or("The track was removed meanwhile.".into()),
                })
            })))
        }
        _ => Err("'action' is list, save or load.".into()),
    }
}
pub fn scan(_: &mut Studio, _: Args) -> Result<Step> {
    catalog::launch();
    Ok(Step::Later(Box::new(|_| {
        (!catalog::busy()).then(|| Ok(json!({"effects": super::read::plugins().len(), "instruments": catalog::instruments().len()})))
    })))
}
pub fn pitch(s: &mut Studio, a: Args) -> Result<Step> {
    let i = s.ai_song_track(&a, "track")?;
    let j = a.place("clip")?.unwrap_or(0);
    let t = &s.p.tracks[i];
    let c = t.clips.get(j).ok_or("There is no such clip.")?;
    let source = c.source.as_deref().unwrap_or(t);
    if source.audio.is_empty() {
        return Err("The Pitch Editor needs a clip with audio.".into());
    }
    s.pitch_editor = Some(crate::pitch::Pitch::new(i, c, source, s.p.bpm));
    Ok(Step::Later(picture(json!({"open": "Pitch Editor", "next": "use_app works in it"}), 1400)))
}
// An instrument out of files of the user.
pub fn own_samples(path: &str) -> Result<crate::host::Insert> {
    use crate::native::{vault, Kind};
    let path = PathBuf::from(path);
    let patch = if path.is_dir() {
        vault::folder(&path)?
    } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("sfz")) {
        vault::sfz(&path)?
    } else if path.is_file() {
        vault::arrange(vault::title(&path), vec![path])
    } else {
        return Err(format!("There is nothing at {}.", path.display()));
    };
    let mut v = vault::ready(0);
    v[vault::INSTRUMENT] = vault::OWN as f32;
    let text = serde_json::to_string(&patch).map_err(project::err)?;
    Ok(Kind::Vault.restore(&vault::join(&v, Some(&text))))
}
