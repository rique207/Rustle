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
impl Project {
    pub fn archive(&self, path: &Path) -> Result<()> {
        let dir = folder(path)?;
        for t in self
            .tracks
            .iter()
            .flat_map(|t| {
                std::iter::once(t).chain(t.clips.iter().filter_map(|c| c.source.as_deref()))
            })
            .filter(|t| !t.audio.is_empty())
        {
            // Cache only a weak reference. Released recordings can never alias new samples.
            type AudioKey = (std::sync::Weak<Vec<Frame>>, u32, u64);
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
    pub fn create_project(&mut self, demo: bool) {
        if demo {
            if self.recording() {
                return;
            }
            self.finish_write();
            if (self.dirty || self.changed || self.fx.window.is_some()) && !self.save(false) {
                return;
            }
            self.replace(Project::arrangement(), None);
            self.demo = true;
            self.dirty = false;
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
        let mut p = if demo {
            Project::arrangement()
        } else {
            Project::blank()
        };
        let stem = dir.file_name().unwrap_or_default().to_string_lossy();
        let stem = if demo {
            "Neon Light"
        } else if stem.is_empty() {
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
