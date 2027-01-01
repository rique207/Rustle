// Tools that only look.
use super::tools::*;
use super::*;
use crate::automation::{LANE, MIX, SYNTH, VOLUME};
use crate::host::Insert;
use crate::native::{self, shelf::SHELF, vault, Kind, Param, Scale, PRESETS};

pub const MASTER: usize = usize::MAX;
impl Studio {
    pub(super) fn ai_track(&self, a: &Args, key: &str) -> Result<usize> {
        let v = a.get(key).ok_or_else(|| format!("'{key}' is missing."))?;
        let n = self.p.tracks.len();
        let list = || {
            let names: Vec<_> = self.p.tracks.iter().enumerate().map(|(i, t)| format!("{} {}", i + 1, t.name)).collect();
            format!("There is no track {v}. Tracks: {}.", if names.is_empty() { "none yet".into() } else { names.join(", ") })
        };
        let digits = v.is_number() || v.as_str().is_some_and(|s| s.trim().parse::<usize>().is_ok());
        if digits && self.ai.moved.replace(false) {
            let names: Vec<_> = self.p.tracks.iter().enumerate().map(|(i, t)| format!("{} {}", i + 1, t.name)).collect();
            return Err(format!("A friend in the song has just added, removed or moved tracks, so nothing was done. The numbers are now: {}.", names.join(", ")));
        }
        let number = |k: f64| (k >= 1. && k <= n as f64 && k.fract() == 0.).then(|| k as usize - 1);
        let found = match v {
            Value::String(s) if s.trim().eq_ignore_ascii_case("master") => Some(MASTER),
            Value::String(s) => named(s, self.p.tracks.iter().map(|t| t.name.as_str()))
                .or_else(|| number(s.trim().parse().ok()?)),
            v => v.as_f64().and_then(number),
        };
        let i = found.ok_or_else(list)?;
        if let Some(t) = self.p.tracks.get(i) {
            let whole = ["clip", "clips", "pattern", "notes", "grid", "play_at", "play_until"];
            if whole.iter().any(|k| a.get(k).is_some()) && self.ai.stale.borrow_mut().remove(&t.id) {
                let who = self.co_author(t.id).map_or("A friend in the song".into(), |w| w.0);
                return Err(format!("{who} has just changed the notes or clips of {}, so nothing was done. Read it again with get_track and keep that work, or use another pattern or track.", t.name));
            }
        }
        Ok(i)
    }
    pub(super) fn ai_song_track(&self, a: &Args, key: &str) -> Result<usize> {
        match self.ai_track(a, key)? {
            MASTER => Err("This does not work on the master.".into()),
            i => Ok(i),
        }
    }
    pub(super) fn ai_slot(&self, a: &Args, i: usize) -> Result<usize> {
        let t = self.p.channel(i).ok_or("No such track")?;
        let v = a.get("effect").ok_or("'effect' is missing.")?;
        let slots = t.inserts.iter();
        let found = match v {
            Value::String(s) if s.eq_ignore_ascii_case("instrument") => t.instrument.as_ref().map(|_| SYNTH),
            Value::String(s) => named(s, slots.map(|s| s.name.as_str())).or_else(|| {
                let k = s.parse::<usize>().ok()?.checked_sub(1)?;
                (k < t.inserts.len()).then_some(k)
            }).or_else(|| t.instrument.as_ref().filter(|i| i.name.eq_ignore_ascii_case(s)).map(|_| SYNTH)),
            v => v.as_u64().and_then(|k| (k as usize).checked_sub(1)).filter(|k| *k < t.inserts.len()),
        };
        found.filter(|k| *k == SYNTH || !t.inserts[*k].path.as_os_str().is_empty()).ok_or_else(|| {
            let names: Vec<_> = effects(t).iter().map(|e| format!("{} {}", e["number"], e["name"].as_str().unwrap_or_default())).collect();
            format!("{} has no effect {v}. It has: {}.", t.name, if names.is_empty() { "none".into() } else { names.join(", ") })
        })
    }
}
fn voice(t: &Track) -> Value {
    match &t.instrument {
        Some(s) => match s.native() {
            Some(k @ (Kind::Vault | Kind::Flux)) => {
                let v = k.values(&s.data);
                let name = if k == Kind::Vault {
                    SHELF.get(v[vault::INSTRUMENT] as usize).map_or("Own samples", |m| m.name)
                } else {
                    PRESETS.get(v[25] as usize).map_or("Flux", |p| p.name)
                };
                format!("{name} ({})", s.name).into()
            }
            _ => s.name.clone().into(),
        },
        None if t.is_audio() => "audio".into(),
        None if t.sound == project::Sound::Sample => "sampler".into(),
        None if t.vacant() => Value::Null,
        None => format!("{:?}", t.sound).into(),
    }
}
fn effects(t: &Track) -> Vec<Value> {
    let real = |s: &&Insert| !s.path.as_os_str().is_empty();
    t.inserts.iter().enumerate().filter(|(_, s)| real(s)).map(|(k, s)| {
        let mut v = json!({"number": k + 1, "name": s.name});
        if s.native().is_none() {
            v["vst3"] = true.into();
            if !s.loaded() {
                v["missing"] = true.into();
            }
        }
        if !s.enabled {
            v["on"] = false.into();
        }
        if s.wet != 1. {
            v["mix"] = round(s.wet).into();
        }
        v
    }).collect()
}
pub fn brief(p: &Project, i: usize) -> Value {
    let Some(t) = p.channel(i) else { return Value::Null };
    let name = |j: usize| p.tracks.get(j).map_or("", |t| t.name.as_str());
    let mut v = json!({"name": t.name, "level_db": db(if i == MASTER { p.master } else { t.level })});
    if i != MASTER {
        v["number"] = (i + 1).into();
        v["instrument"] = voice(t);
        v["pan"] = round(t.pan).into();
        for (k, on) in [("mute", t.mute), ("solo", t.solo)] {
            if on {
                v[k] = true.into();
            }
        }
        if let Some(j) = t.routing.parent {
            v["parent"] = name(j).into();
        }
        if !t.routing.sends.is_empty() {
            v["sends"] = t.routing.sends.iter().map(|s| {
                json!({"to": name(s.0), "kind": if s.2 { "sidechain" } else { "send" }, "level_db": db(s.1)})
            }).collect();
        }
        v["patterns"] = t.patterns.iter().map(|n| n.len()).collect();
        v["pattern_length"] = round(t.size).into();
        v["clips"] = t.clips.len().into();
        if let Some(end) = t.clips.iter().map(|c| c.at + c.len).reduce(f32::max) {
            let start = t.clips.iter().map(|c| c.at).fold(f32::MAX, f32::min);
            v["plays"] = json!([round(start), round(end)]);
        }
    }
    if t.bypass {
        v["effects_on"] = false.into();
    }
    v["effects"] = effects(t).into();
    v
}
pub fn summary(s: &Studio) -> Value {
    let p = &s.p;
    json!({
        "title": p.title, "file": s.path, "bpm": round(p.bpm), "bars": p.bars, "swing": round(p.swing),
        "playing": s.playing(), "playhead": round(s.head), "loop": s.zone.map(|z| [round(z.0), round(z.1)]),
        "tracks": (0..p.tracks.len()).map(|i| brief(p, i)).collect::<Vec<_>>(),
        "master": brief(p, MASTER),
        // They change the song at the same time.
        "friends": s.co_friends(),
        "friends_work_on": p.tracks.iter().enumerate().filter_map(|(i, t)| {
            let (name, ago) = s.co_author(t.id).filter(|w| w.1 < 300)?;
            Some(json!({"track": i + 1, "name": t.name, "friend": name, "seconds_ago": ago}))
        }).collect::<Vec<_>>(),
    })
}
pub fn song(s: &mut Studio, _: Args) -> Result<Step> {
    s.ai.moved.set(false);
    s.ai.stale.borrow_mut().clear();
    Ok(Step::Done(summary(s)))
}
pub fn track(s: &mut Studio, a: Args) -> Result<Step> {
    // Reading it is what brings the AI up to date.
    let mut stale = s.ai.stale.take();
    let found = s.ai_track(&a, "track");
    if let Some(t) = found.as_ref().ok().and_then(|i| s.p.tracks.get(*i)) {
        stale.remove(&t.id);
    }
    s.ai.stale.replace(stale);
    let i = found?;
    let only = a.place("pattern")?;
    let mut v = brief(&s.p, i);
    let curves: Vec<_> = s.p.automation(i).into_iter().filter_map(|k| {
        let values: Vec<_> = {
            let c = s.p.curve(k)?;
            c.points.iter().map(|p| json!([round(p[0]), round(p[1])])).collect()
        };
        let (_, j, id) = k;
        let t = s.p.channel(i)?;
        let name = match j {
            VOLUME => "Volume envelope".into(),
            LANE => t.native.lanes[id as usize].0.clone(),
            j => {
                let slot = if j == SYNTH { t.instrument.as_ref()? } else { t.inserts.get(j)? };
                let own = slot.curves.iter().find(|c| c.0 == id).map_or("", |c| c.1.as_str());
                format!("{} / {own}", slot.name)
            }
        };
        Some(json!({"target": name, "points_0_to_1": values}))
    }).collect();
    v["automation"] = curves.into();
    if i != MASTER {
        let t = &s.p.tracks[i];
        v["clips"] = t.clips.iter().enumerate().map(|(k, c)| {
            let mut v = json!({"clip": k + 1, "at": round(c.at), "len": round(c.len), "pattern": c.pat + 1});
            if let Some(src) = &c.source {
                v["audio"] = src.name.clone().into();
            }
            for (k, x, usual) in [("offset", c.offset, 0.), ("gain_db", db(c.gain), 0.), ("fade_in", c.fade, 0.), ("fade_out", c.out, 0.)] {
                if x != usual {
                    v[k] = round(x).into();
                }
            }
            if c.muted {
                v["muted"] = true.into();
            }
            v
        }).collect();
        if only.is_some_and(|k| k >= t.patterns.len()) {
            return Err(format!("{} has {} patterns.", t.name, t.patterns.len()));
        }
        v["patterns"] = t.patterns.iter().enumerate().filter(|(k, _)| only.is_none_or(|o| o == *k)).map(|(k, notes)| {
            let notes: Vec<_> = notes.iter().map(|n| {
                if n.repeat > 1 || n.chance < 1. || n.pan != 0. {
                    json!({"at": round(n.at), "key": n.key, "len": round(n.len), "vel": round(n.vel), "pan": round(n.pan), "chance": round(n.chance), "repeat": n.repeat})
                } else {
                    json!([round(n.at), n.key, round(n.len), round(n.vel)])
                }
            }).collect();
            json!({"pattern": k + 1, "notes": notes})
        }).collect();
    }
    Ok(Step::Done(v))
}

// ---- Settings ----

fn range(p: &Param) -> String {
    match p.scale {
        Scale::Choice(names) => names.join(" | "),
        Scale::Percent => format!("{}% to {}%", p.min * 100., p.max * 100.),
        Scale::Hz => format!("{} to {} Hz", p.min, p.max),
        Scale::Ms => format!("{} to {} ms", p.min, p.max),
        Scale::Seconds => format!("{} to {} s", p.min, p.max),
        Scale::Db => format!("{} to {} dB", p.min, p.max),
        _ => format!("{} to {}", p.min, p.max),
    }
}
// A number in the unit of the setting, or words: "-6 dB", "2 kHz", "40%", "Warm".
pub fn parse(p: &Param, v: &Value) -> Result<f32> {
    let bad = || format!("{} does not take {v}. It goes: {}.", p.name, range(p));
    let value = match v {
        Value::Bool(on) => *on as u8 as f32,
        Value::Number(n) => match (n.as_f64().ok_or_else(bad)? as f32, p.scale) {
            (n, Scale::Percent) if n.abs() > p.max.max(1.) => n / 100.,
            (n, _) => n,
        },
        Value::String(s) => {
            let s = s.trim();
            if let Scale::Choice(names) = p.scale {
                match named(s, names.iter().copied()) {
                    Some(i) => i as f32,
                    None => s.parse().map_err(|_| bad())?,
                }
            } else {
                let (n, unit) = number(s).ok_or_else(bad)?;
                match (p.scale, unit.as_str()) {
                    (_, "khz" | "k") => n * 1000.,
                    (Scale::Percent, "%") => n / 100.,
                    (Scale::Ms, "s") => n * 1000.,
                    (Scale::Ms, "µs" | "us") | (Scale::Seconds, "ms") => n / 1000.,
                    _ => n,
                }
            }
        }
        _ => return Err(bad()),
    };
    let slack = (p.max - p.min) * 1e-4;
    if value < p.min - slack || value > p.max + slack {
        return Err(bad());
    }
    Ok(p.value(p.normal(value)))
}
// The number at the start of a text, and what follows it.
pub fn number(s: &str) -> Option<(f32, String)> {
    let s = s.trim().replace('−', "-").replace(',', ".");
    let end = s.find(|c: char| !(c.is_ascii_digit() || "+-.".contains(c))).unwrap_or(s.len());
    let n = s[..end].parse().ok().filter(|n: &f32| n.is_finite())?;
    Some((n, s[end..].trim().to_lowercase()))
}
pub fn effect(s: &mut Studio, a: Args) -> Result<Step> {
    let i = s.ai_track(&a, "track")?;
    let j = s.ai_slot(&a, i)?;
    let search = a.text("search").map(str::to_lowercase);
    let wanted = |name: &str| search.as_ref().is_none_or(|w| name.to_lowercase().contains(w));
    let slot = s.p.channel_mut(i).and_then(|t| t.slot_mut(j)).ok_or("No such effect")?;
    let mut v = json!({"name": slot.name, "on": slot.enabled, "mix": round(slot.wet)});
    if let Some(kind) = slot.native() {
        let values = kind.values(&slot.data);
        let many = kind.params().len() > 60 && search.is_none();
        let mut rest = 0;
        let mut all = serde_json::Map::new();
        for (k, (p, x)) in kind.params().iter().zip(values).enumerate() {
            if !wanted(p.name) || kind == Kind::Vault && k == vault::INSTRUMENT {
                continue;
            }
            if many && x == p.default && k > 24 {
                rest += 1;
                continue;
            }
            all.insert(p.name.into(), format!("{}   [{}]", p.text(x), range(p)).into());
        }
        v["about"] = kind.info().2.into();
        v["settings"] = all.into();
        if rest > 0 {
            v["note"] = format!("{rest} more settings are as they come. 'search' shows them, such as \"Band 8\".").into();
        }
        return Ok(Step::Done(v));
    }
    let live = slot.live.clone().ok_or("This plug-in is not running. It may be missing on this computer.")?;
    let mut plug = live.control.lock().map_err(project::err)?;
    let list: Vec<_> = plug.get_parameters()?.into_iter().filter(|p| !p.is_read_only && !p.name.is_empty() && wanted(&p.name)).collect();
    let all = list.len();
    let mut set = serde_json::Map::new();
    for p in list.into_iter().take(150) {
        let text = plug.format_parameter(p.id, p.value).unwrap_or_default();
        set.insert(p.name, json!([round(p.value as f32), text]));
    }
    v["settings_0_to_1_and_text"] = set.into();
    if all > 150 {
        v["note"] = format!("The first 150 of {all}. Use 'search' for the others.").into();
    }
    Ok(Step::Done(v))
}

// ---- What there is ----

pub fn stem(p: &std::path::Path) -> String {
    p.file_stem().unwrap_or_default().to_string_lossy().into()
}
pub fn plugins() -> Vec<PathBuf> {
    let synths = catalog::instruments();
    let mut list: Vec<PathBuf> = fs::read_to_string(home().join("inventory"))
        .unwrap_or_default()
        .lines()
        .map(PathBuf::from)
        .filter(|p| !synths.contains(p))
        .collect();
    list.sort_by_key(|p| stem(p).to_lowercase());
    list
}
pub fn find(s: &mut Studio, a: Args) -> Result<Step> {
    let search = a.text("search").unwrap_or_default().to_lowercase();
    let words: Vec<&str> = search.split_whitespace().collect();
    let fits = |text: &str| {
        let text = text.to_lowercase();
        words.iter().all(|w| text.contains(w))
    };
    Ok(Step::Done(match a.word("kind")? {
        "instruments" => {
            let mut groups = serde_json::Map::new();
            let mut add = |group: &str, text: String| {
                let list = groups.entry(group).or_insert_with(|| json!([]));
                list.as_array_mut().unwrap().push(text.into());
            };
            for m in SHELF.iter().filter(|m| fits(&format!("{} {} {}", m.name, m.group, m.hint))) {
                add(m.group, format!("{}: {} (keys {}-{})", m.name, m.hint, m.keys.0, m.keys.1));
            }
            for p in PRESETS.iter().filter(|p| fits(&format!("{} {} synth flux", p.name, p.group))) {
                add(&format!("Synth {}", p.group), p.name.into());
            }
            for p in catalog::instruments().iter().filter(|p| fits(&format!("{} vst3", stem(p)))) {
                add("VST3", stem(p));
            }
            groups.into()
        }
        "drum_keys" => {
            let kit = SHELF.iter().find(|m| !search.is_empty() && m.name.to_lowercase().contains(&search));
            let pads = kit.map_or(native::shelf::PADS, |m| m.pads());
            json!({"kit": kit.map(|k| k.name), "keys": pads.iter().map(|(k, n)| (k.to_string(), json!(n))).collect::<serde_json::Map<_, _>>()})
        }
        "effects" => {
            let own: Vec<_> = native::EFFECTS.iter().map(|k| k.info()).filter(|i| fits(&format!("{} {}", i.1, i.2))).map(|i| format!("{}: {}", i.1, i.2)).collect();
            let other: Vec<_> = plugins().iter().map(|p| stem(p)).filter(|n| fits(n)).collect();
            json!({"built_in": own, "vst3": other})
        }
        "styles" => crate::ideas::names(),
        "files" => files(s, &fits),
        "online" => {
            let word = a.word("search")?.to_owned();
            let page = a.place("page")?.unwrap_or(0) + 1;
            let (tx, rx) = channel();
            std::thread::spawn(move || tx.send(library::online(&word, page)));
            return Ok(Step::Later(Box::new(move |s| {
                let items = match rx.try_recv() {
                    Ok(Ok(items)) => items,
                    Ok(Err(e)) => return Some(Err(e)),
                    Err(TryRecvError::Empty) => return None,
                    Err(_) => return Some(Err("The search ended early.".into())),
                };
                if page == 1 {
                    s.ai.found.clear();
                }
                let first = s.ai.found.len();
                s.ai.found.extend(items);
                let list: Vec<_> = s.ai.found.iter().enumerate().skip(first).map(|(k, i)| json!({"online": k + 1, "title": i.title, "by": i.creator, "license": "CC0"})).collect();
                Some(Ok(json!({"sounds": list, "next": "add_audio with 'online' set to the number"})))
            })));
        }
        other => return Err(format!("There is no kind '{other}'.")),
    }))
}
fn files(s: &Studio, fits: &dyn Fn(&str) -> bool) -> Value {
    let mut roots = s.prefs.roots.clone();
    if !s.prefs.folder.as_os_str().is_empty() {
        roots.insert(0, s.prefs.folder.clone());
    }
    let mut left: Vec<(PathBuf, usize)> = roots.iter().rev().map(|r| (r.clone(), 0)).collect();
    let (mut found, mut seen, mut more) = (vec![], 0, false);
    while let Some((dir, depth)) = left.pop() {
        for f in fs::read_dir(dir).into_iter().flatten().flatten() {
            seen += 1;
            let path = f.path();
            if f.file_type().is_ok_and(|t| t.is_dir()) {
                if depth < 6 {
                    left.push((path, depth + 1));
                }
                continue;
            }
            let end = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
            if matches!(end.as_str(), "wav" | "mp3" | "flac" | "ogg" | "mid" | "midi") && fits(&path.to_string_lossy()) {
                found.push(path);
            }
        }
        if found.len() >= 100 || seen > 40_000 {
            more = true;
            break;
        }
    }
    found.truncate(100);
    json!({"folders": roots, "files": found, "more": more})
}
// Whether a setting of a slot can be read and set by this name, and where it is.
pub fn setting(slot: &Insert, name: &str) -> Result<(u32, String)> {
    if name.eq_ignore_ascii_case("mix") && slot.native().is_none_or(|k| !k.params().iter().any(|p| p.name.eq_ignore_ascii_case("mix"))) {
        return Ok((MIX, "Mix".into()));
    }
    let none = |names: Vec<&str>| {
        let near: Vec<_> = names.iter().take(40).copied().collect();
        format!("{} has no setting '{name}'. Settings: {}{}.", slot.name, near.join(", "), if names.len() > 40 { "…" } else { "" })
    };
    if let Some(kind) = slot.native() {
        let names = || kind.params().iter().map(|p| p.name);
        let k = named(name, names()).ok_or_else(|| none(names().collect()))?;
        return Ok((k as u32, kind.params()[k].name.into()));
    }
    let live = slot.live.as_ref().ok_or("This plug-in is not running.")?;
    let list: Vec<_> = live.control.lock().map_err(project::err)?.get_parameters()?.into_iter().filter(|p| !p.is_read_only).collect();
    let names = || list.iter().map(|p| p.name.as_str());
    let k = named(name, names()).ok_or_else(|| none(names().collect()))?;
    Ok((list[k].id, list[k].name.clone()))
}
