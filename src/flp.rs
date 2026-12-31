//! Read-only importer for a subset of FLhd / FLdt events. Never loads third-party code.
use super::*;
use std::collections::BTreeMap;
use std::path::Path;
fn u16at(a: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([a[i], a[i + 1]])
}
fn u32at(a: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(a[i..i + 4].try_into().unwrap())
}
fn text(v: &[u8]) -> String {
    if v.get(1) == Some(&0) {
        String::from_utf16_lossy(
            &v.chunks_exact(2)
                .map(|p| u16at(p, 0))
                .take_while(|&n| n != 0)
                .collect::<Vec<_>>(),
        )
    } else {
        String::from_utf8_lossy(v)
            .trim_end_matches(char::from(0))
            .to_string()
    }
}
fn next<'a>(data: &mut &'a [u8]) -> Option<(u8, &'a [u8])> {
    let (&id, rest) = data.split_first()?;
    *data = rest;
    let len = match id {
        0..=63 => 1,
        64..=127 => 2,
        128..=191 => 4,
        _ => {
            let mut length = 0usize;
            let mut shift = 0;
            loop {
                let (&n, rest) = data.split_first()?;
                *data = rest;
                length |= ((n & 127) as usize) << shift;
                if n < 128 {
                    break;
                }
                shift += 7;
                if shift > 28 {
                    return None;
                }
            }
            length
        }
    };
    let payload = data.get(..len)?;
    *data = data.get(len..)?;
    Some((id, payload))
}
pub fn parse(path: &Path, roots: &[PathBuf]) -> Result<(Project, String)> {
    let bad = "Unsupported or incomplete FLP structure";
    if fs::metadata(path).map_err(err)?.len() > 256 * 1024 * 1024 {
        return Err("FLP exceeds the import size limit".into());
    }
    let raw = fs::read(path).map_err(err)?;
    if raw.len() < 22 || !raw.starts_with(b"FLhd") || &raw[14..18] != b"FLdt" {
        return Err(bad.into());
    }
    let ppq = u16at(&raw, 12);
    if ppq == 0 {
        return Err(bad.into());
    }
    let scale = 4. / ppq as f32;
    let mut data = raw.get(22..22 + u32at(&raw, 18) as usize).ok_or(bad)?;
    let mut p = Project::blank();
    p.title = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into();
    let (mut channel, mut pattern) = (0, 0);
    let mut samples = BTreeMap::new();
    let mut patterns: BTreeMap<(u16, u16), Vec<Note>> = BTreeMap::new();
    let mut arr = vec![];
    while !data.is_empty() {
        let (id, v) = next(&mut data).ok_or(bad)?;
        match id {
            156 => p.bpm = (u32at(v, 0) as f32 / 1000.).clamp(20., 400.),
            64 => channel = u16at(v, 0),
            65 => pattern = u16at(v, 0),
            196 => {
                let name = text(v);
                if let Some(file) = Path::new(&name).file_name() {
                    samples.insert(channel, file.to_owned());
                }
            }
            224 => {
                for n in v.chunks_exact(24) {
                    let mut note =
                        Note::new(u32at(n, 0) as f32 * scale, u16at(n, 12).min(127) as u8);
                    note.len = (u32at(n, 8) as f32 * scale).clamp(0.0625, 65536.);
                    note.vel = n[21] as f32 / 128.;
                    patterns
                        .entry((pattern, u16at(n, 6)))
                        .or_default()
                        .push(note);
                }
            }
            233 if arr.is_empty() => {
                let stride = if v.len() % 60 == 0 { 60 } else { 32 };
                for c in v.chunks_exact(stride) {
                    let a = u32at(c, 0) as f32 * scale;
                    let l = u32at(c, 8) as f32 * scale;
                    if l > 0. && a + l <= 65536. {
                        arr.push((u16at(c, 4), u16at(c, 6), a, l));
                    }
                }
            }
            _ => {}
        }
    }
    let mut missing = 0;
    let mut replaced = 0;
    let mut tracks = BTreeMap::new();
    for (id, file) in samples {
        let spans = arr
            .iter()
            .filter(|(base, k, _, _)| *k <= *base && *k == id)
            .collect::<Vec<_>>();
        if spans.is_empty() && !patterns.keys().any(|k| k.1 == id) {
            continue;
        }
        let Some(mut t) = std::iter::once(path.parent().unwrap_or(Path::new(".")).to_owned())
            .chain(roots.iter().cloned())
            .flat_map(|d| [d.join(&file), d.join("Samples").join(&file)])
            .filter(|x| {
                x.is_file()
                    && matches!(
                        x.extension()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_lowercase()
                            .as_str(),
                        "wav" | "mp3" | "ogg" | "flac"
                    )
            })
            .find_map(|x| library::decode(&x, p.bpm, 0.).ok())
        else {
            missing += 1;
            continue;
        };
        t.clips = spans
            .into_iter()
            .map(|&(_, _, a, l)| Clip::new(a, l, 0))
            .collect();
        tracks.insert(id, t);
    }
    for ((pat, ch), notes) in patterns {
        let t = tracks.entry(ch).or_insert_with(|| {
            replaced += 1;
            let mut t = Track::new(Sound::Keys, ch as usize);
            t.clips.clear();
            t.name = format!("Channel {} · Prism", ch + 1);
            t
        });
        let j = t.patterns.len();
        t.patterns.push(notes);
        for &(base, k, a, l) in &arr {
            if k > base && k - base == pat {
                t.clips.push(Clip::new(a, l, j));
            }
        }
        if arr.is_empty() {
            let len = t.patterns[j]
                .iter()
                .map(|n| n.at + n.len)
                .fold(16., f32::max)
                .min(65536.);
            let at = t.clips.last().map_or(0., |c| c.at + c.len);
            t.clips.push(Clip::new(at, len, j));
        }
    }
    p.tracks = tracks.into_values().collect();
    if p.tracks.is_empty() {
        return Err("No notes or accessible samples. Place audio beside the FLP or pin its folder in the Library.".into());
    }
    p.bars = (p
        .tracks
        .iter()
        .flat_map(|t| &t.clips)
        .map(|c| c.at + c.len)
        .fold(16., f32::max)
        / 16.)
        .ceil()
        .min(4096.) as usize;
    Ok((p,format!("Partial import • {missing} missing samples • {replaced} channels using Prism. Review the arrangement. FL Studio plugins, mixer settings and automation were not restored.")))
}
impl Studio {
    pub fn import_flp(&mut self, path: &Path) -> Result<()> {
        if self.recording() {
            return Err("Stop recording before importing.".into());
        }
        let Some(dir) = FileDialog::new()
            .set_title("Choose a folder for the Rustle copy")
            .pick_folder()
        else {
            return Ok(());
        };
        let (p, message) = parse(path, &self.prefs.roots)?;
        let mut dst = dir.join(format!("{}.rustle", p.title));
        let mut k = 1;
        while dst.exists() {
            k += 1;
            dst = dir.join(format!("{} {k}.rustle", p.title));
        }
        p.archive(&dst)?;
        p.save(&dst)?;
        self.replace(p, Some(dst));
        self.notice = Some(message);
        Ok(())
    }
}
#[test]
fn events() {
    let mut data = &[65, 2, 0, 224, 3, 1, 2, 3, 233, 128][..];
    assert_eq!(next(&mut data).unwrap().0, 65);
    assert_eq!(next(&mut data).unwrap().1, &[1, 2, 3]);
    assert!(next(&mut data).is_none());
}
