use super::*;
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
};
fn folder(path: &Path) -> Result<PathBuf> {
    let dir = path.parent().ok_or("Choose a folder")?.join("Samples");
    fs::create_dir_all(&dir).map_err(err)?;
    Ok(dir)
}
pub fn copy_midi(path: &Path, x: &Path) -> Result<()> {
    let data = fs::read(x).map_err(err)?;
    let mut h = DefaultHasher::new();
    data.hash(&mut h);
    let out = folder(path)?.join(format!("MIDI-{:016x}.mid", h.finish()));
    if !out.exists() {
        fs::write(out, data).map_err(err)?;
    }
    Ok(())
}
// Name of the copy of a Vault sample. Equal names from two folders stay apart.
fn own_name(file: &Path) -> String {
    let mut h = DefaultHasher::new();
    file.to_string_lossy().to_lowercase().hash(&mut h);
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    format!("Vault-{:08x} {name}", h.finish() as u32)
}
impl Project {
    // Copies the samples of the user in Vault, so that the project also plays without them.
    // A file that cannot be read never stops the saving of a project.
    fn keep_samples(&self, dir: &Path) {
        for slot in self.tracks.iter().filter_map(|t| t.instrument.as_ref()) {
            if slot.native() != Some(crate::native::Kind::Vault) {
                continue;
            }
            for z in crate::native::vault::patch(&slot.data).map_or(vec![], |p| p.zones) {
                let file = Path::new(&z.file);
                let out = dir.join(own_name(file));
                let state = |f: &Path| fs::metadata(f).ok().map(|m| (m.len(), m.modified().ok()));
                let Some(now) = state(file).filter(|_| file.parent() != Some(dir)) else {
                    continue;
                };
                // Windows keeps the time of a file in its copy.
                if state(&out) == Some(now) {
                    continue;
                }
                let tmp = dir.join(format!("Vault-{}.part", std::process::id()));
                if fs::copy(file, &tmp).and_then(|_| fs::rename(&tmp, &out)).is_err() {
                    let _ = fs::remove_file(tmp);
                }
            }
        }
    }
    // Turns to the copies for samples that are gone. Returns the tracks that still miss some.
    pub fn find_samples(&mut self, path: &Path) -> Vec<String> {
        let dir = path.parent().unwrap_or(Path::new("")).join("Samples");
        let mut lost = vec![];
        for t in &mut self.tracks {
            let Some(slot) = &mut t.instrument else {
                continue;
            };
            if slot.native() != Some(crate::native::Kind::Vault) {
                continue;
            }
            let Some(mut patch) = crate::native::vault::patch(&slot.data) else {
                continue;
            };
            let (mut moved, mut gone) = (false, false);
            for z in &mut patch.zones {
                let file = Path::new(&z.file);
                if file.is_file() {
                    continue;
                }
                // A copy that moved together with its project keeps its name.
                let name = file.file_name().unwrap_or_default();
                match [dir.join(own_name(file)), dir.join(name)].into_iter().find(|f| f.is_file()) {
                    Some(f) => (z.file, moved) = (f.display().to_string(), true),
                    None => gone = true,
                }
            }
            if moved {
                let v = crate::native::Kind::Vault.values(&slot.data);
                let text = serde_json::to_string(&patch).unwrap_or_default();
                slot.data = crate::native::vault::join(&v, Some(&text));
            }
            if gone {
                lost.push(format!("samples of {}", t.name));
            }
        }
        lost
    }
    pub fn archive(&self, path: &Path) -> Result<()> {
        let dir = folder(path)?;
        self.keep_samples(&dir);
        for t in self
            .tracks
            .iter()
            .flat_map(|t| {
                std::iter::once(t).chain(t.clips.iter().filter_map(|c| c.source.as_deref()))
            })
            .filter(|t| !t.audio.is_empty())
        {
            // Cache only a weak reference. Released recordings can never alias new samples.
            type AudioKey = (std::sync::Weak<crate::wave::Wave>, u32, u64);
            static HASHES: std::sync::Mutex<Vec<AudioKey>> = std::sync::Mutex::new(Vec::new());
            let key = std::sync::Arc::downgrade(&t.audio);
            let cached = HASHES
                .lock()
                .unwrap()
                .iter()
                .find(|(k, hz, _)| *hz == t.hz && k.ptr_eq(&key))
                .map(|v| v.2);
            let hash = cached.unwrap_or_else(|| {
                let mut h = DefaultHasher::new();
                t.hz.hash(&mut h);
                for f in t.audio.iter() {
                    for v in f {
                        h.write_u32(v.to_bits());
                    }
                }
                let hash = h.finish();
                let mut list = HASHES.lock().unwrap();
                list.retain(|v| v.0.strong_count() > 0);
                list.push((key, t.hz, hash));
                hash
            });
            let out = dir.join(format!("Audio-{hash:016x}.wav"));
            if out.exists() {
                continue;
            }
            let tmp = out.with_extension(format!("{}.part", std::process::id()));
            let mut w = hound::WavWriter::create(
                &tmp,
                hound::WavSpec {
                    channels: 2,
                    sample_rate: t.hz,
                    bits_per_sample: 32,
                    sample_format: hound::SampleFormat::Float,
                },
            )
            .map_err(err)?;
            for f in t.audio.iter() {
                for v in f {
                    w.write_sample(*v).map_err(err)?;
                }
            }
            w.finalize().map_err(err)?;
            fs::rename(tmp, out).map_err(err)?;
        }
        Ok(())
    }
}
impl Studio {
    pub fn delete_track(&mut self) {
        if self.recording() || self.p.tracks.is_empty() {
            return;
        }
        self.fx.window = None;

        self.nav.auto = None;
        self.drop_track(self.sel);
        self.changed = true;
        self.status = "Track and clips deleted  ·  Ctrl Z to undo".into()
    }
    // Leaves the project and returns to the start page.
    pub fn close_project(&mut self) {
        let busy = if self.recording() {
            Some("Finish the recording first")
        } else if self.job.is_some() {
            Some("Finish the export first")
        } else {
            None
        };
        if let Some(text) = busy {
            self.notice = Some(text.into());
            return;
        }
        self.finish_write();
        if self.fx.window.is_some() && self.p.capture_changes().unwrap_or(true) {
            self.dirty = true;
        }
        if (self.dirty || self.changed) && !self.demo {
            use rfd::MessageDialogResult::*;
            let answer = if cfg!(test) {
                Yes
            } else if let Some(yes) = ask::answer("Save the changes before closing the project?") {
                yes.map_or(Cancel, |y| if y { Yes } else { No })
            } else {
                rfd::MessageDialog::new()
                    .set_title("Rustle")
                    .set_description(format!("Save the changes to \"{}\" before closing it?", self.p.title))
                    .set_buttons(rfd::MessageButtons::YesNoCancel)
                    .show()
            };
            let leave = match answer {
                Yes => self.save(false),
                No => true,
                _ => false,
            };
            if !leave {
                return;
            }
        }
        self.leave_project();
    }
    fn leave_project(&mut self) {
        self.hear_idea(false);
        if self.notes.changed.is_some() {
            self.write_notes();
        }
        // Nothing is left to ask about.
        (self.dirty, self.changed, self.fx.window) = (false, false, None);
        self.replace(Project::blank(), None);
        (self.dirty, self.landing) = (false, true);
        self.arrive = None;
        (self.plugins, self.export, self.settings) = (false, false, false);
        self.status = "Project closed".into();
    }
    pub fn create_project(&mut self, demo: bool) {
        if demo {
            if self.recording() {
                return;
            }
            self.finish_write();
            if (self.dirty || self.changed || self.fx.window.is_some()) && !self.save(false) {
                return;
            }
            self.replace(crate::demo::song(), None);
            self.demo = true;
            self.dirty = false;
            let name = self.p.title.clone();
            self.arrive = Some(launch::Arrive::new(&self.p, name, "Demo song", false));
            return;
        }

        self.finish_write();
        if self.recording()
            || (self.dirty || self.changed || self.fx.window.is_some()) && !self.save(false)
        {
            return;
        }
        let Some(dir) = FileDialog::new()
            .set_title("Choose the project folder")
            .pick_folder()
        else {
            return;
        };
        let mut p = Project::blank();
        let stem = dir.file_name().unwrap_or_default().to_string_lossy();
        let stem = if stem.is_empty() {
            "Project"
        } else {
            &stem
        };
        let mut n = 1;
        loop {
            p.title = if n == 1 {
                stem.into()
            } else {
                format!("{stem} {n}")
            };
            let path = dir.join(format!("{}.rustle", p.title));
            if path.exists() {
                n += 1;
                continue;
            }
            match p.archive(&path).and_then(|_| p.save(&path)) {
                Ok(()) => {
                    self.replace(p, Some(path));
                    let name = self.p.title.clone();
                    self.arrive = Some(launch::Arrive::new(&self.p, name, "New project", true));
                    self.prefs.folder = dir.join("Samples");
                    self.refresh();
                }
                Err(e) => self.status = e,
            }
            break;
        }
    }
}
#[test]
fn empty_and_archive() {
    let dir = std::env::temp_dir().join(format!("rustle-check-{}", std::process::id()));
    let path = dir.join("test.rustle");
    let mut p = Project::blank();
    p.archive(&path).unwrap();
    p.save(&path).unwrap();
    assert!(Project::load(&path).unwrap().tracks.is_empty());
    assert_eq!(fs::read_dir(dir.join("Samples")).unwrap().count(), 0);
    p.tracks.push(Track::sample(
        "test".into(),
        vec![[0.25, -0.5]; 400],
        48000,
        120.,
        0.,
    ));
    p.archive(&path).unwrap();
    p.archive(&path).unwrap();
    p.save(&path).unwrap();
    let files = fs::read_dir(dir.join("Samples"))
        .unwrap()
        .collect::<Vec<_>>();
    assert_eq!(files.len(), 1);
    fs::remove_file(files[0].as_ref().unwrap().path()).unwrap();
    assert_eq!(
        Project::load(&path).unwrap().tracks[0].audio[0],
        [0.25, -0.5]
    );
    fs::remove_file(&path).unwrap();
    fs::remove_file(path.with_extension("rustle.bak")).unwrap();
    fs::remove_dir(dir.join("Samples")).unwrap();
    fs::remove_dir(dir).unwrap();
}
#[test]
fn vault_samples_travel_with_the_project() {
    use crate::native::{vault, Kind};
    let base = std::env::temp_dir().join(format!("rustle-travel-{}", std::process::id()));
    let (from, a, b) = (base.join("library"), base.join("a"), base.join("b"));
    fs::create_dir_all(&from).unwrap();
    let file = from.join("Tone C4.wav");
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 44100,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(&file, spec).unwrap();
    (0..4000).for_each(|i| w.write_sample((i % 100 * 200) as i16).unwrap());
    w.finalize().unwrap();
    let mut v = vault::ready(0);
    v[vault::INSTRUMENT] = vault::OWN as f32;
    let text = serde_json::to_string(&vault::folder(&from).unwrap()).unwrap();
    let mut p = Project::blank();
    let mut t = Track::new(Sound::Keys, 0);
    t.instrument = Some(Kind::Vault.restore(&vault::join(&v, Some(&text))));
    p.tracks = vec![t];
    let path = a.join("song.rustle");
    p.archive(&path).unwrap();
    p.archive(&path).unwrap();
    p.save(&path).unwrap();
    let count = |d: &Path| fs::read_dir(d.join("Samples")).unwrap().count();
    assert_eq!(count(&a), 1);
    let zone = |p: &Project| {
        let slot = p.tracks[0].instrument.as_ref().unwrap();
        vault::patch(&slot.data).unwrap().zones[0].file.clone()
    };
    let mut p = Project::load(&path).unwrap();
    assert!(p.find_samples(&path).is_empty() && Path::new(&zone(&p)) == file);
    // Without the library the copy plays, also after the project was moved and saved again.
    fs::remove_dir_all(&from).unwrap();
    assert!(p.find_samples(&path).is_empty() && Path::new(&zone(&p)).starts_with(&a));
    p.archive(&path).unwrap();
    p.save(&path).unwrap();
    assert_eq!(count(&a), 1);
    fs::rename(&a, &b).unwrap();
    let path = b.join("song.rustle");
    let mut p = Project::load(&path).unwrap();
    assert!(p.find_samples(&path).is_empty() && Path::new(&zone(&p)).starts_with(&b));
    assert!(p.offline(48000).is_ok());
    fs::remove_dir_all(b.join("Samples")).unwrap();
    assert_eq!(p.find_samples(&path).len(), 1);
    fs::remove_dir_all(base).unwrap();
}
