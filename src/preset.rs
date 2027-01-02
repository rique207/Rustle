// Track presets: one .rst file holds the effects, the mixer settings and the instrument of a track.
use super::*;

pub type Loaded = Result<(Project, Vec<String>)>;
// Marks a preset that also carries an instrument.
const SOUND: &str = "Track preset with instrument";

pub fn folder() -> PathBuf {
    home().join("Presets")
}
pub fn is_preset(path: &std::path::Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("rst"))
}
fn has_audio(t: &Track) -> bool {
    t.clips.iter().any(|c| c.source.is_some())
}
// Copies everything a preset is about, and nothing of the song itself.
fn copy(from: &Track, to: &mut Track, sound: bool) {
    to.level = from.level;
    to.pan = from.pan;
    to.width = from.width;
    to.flip = from.flip;
    to.cutoff = from.cutoff;
    to.drive = from.drive;
    to.comp = from.comp;
    to.echo = from.echo;
    to.room = from.room;
    to.gate = from.gate;
    to.bypass = from.bypass;
    to.eq = from.eq;
    to.tune = from.tune;
    to.deess = from.deess;
    to.limit = from.limit;
    to.native.bands = from.native.bands;
    to.native.pulse = from.native.pulse;
    to.inserts = from.inserts.clone();
    if sound {
        to.sound = from.sound;
        to.patch = from.patch;
        to.pitch = from.pitch;
        to.instrument = from.instrument.clone();
        to.audio = from.audio.clone();
        to.peaks = from.peaks.clone();
        to.voice = from.voice.clone();
        to.hz = from.hz;
        (to.start, to.end, to.rev) = (from.start, from.end, from.rev);
    }
}
pub fn pack(t: &Track) -> Project {
    let sound = t.instrument.is_some() || t.is_channel() && !has_audio(t);
    let mut out = Track::new(Sound::Keys, 0);
    out.clips.clear();
    out.patterns = vec![vec![]];
    out.name = t.name.clone();
    copy(t, &mut out, sound);
    for slot in out.inserts.iter_mut().chain(&mut out.instrument) {
        slot.curves.clear();
    }
    let mut p = Project::blank();
    p.title = if sound { SOUND } else { "Track preset" }.into();
    p.tracks = vec![out];
    p
}
impl Studio {
    pub fn save_preset(&mut self, i: usize) {
        let Some(t) = self.p.channel_mut(i) else { return };
        for slot in t.instrument.iter_mut().chain(&mut t.inserts) {
            if let Err(e) = slot.capture() {
                self.notice = Some(e);
                return;
            }
        }
        let (preset, name) = (pack(t), t.name.clone());
        let name: String = name
            .chars()
            .map(|c| if "\\/:*?\"<>|".contains(c) { '-' } else { c })
            .collect();
        let _ = fs::create_dir_all(folder());
        let Some(path) = FileDialog::new()
            .add_filter("Rustle track preset", &["rst"])
            .set_directory(folder())
            .set_file_name(format!("{name}.rst"))
            .save_file()
        else {
            return;
        };
        let path = if is_preset(&path) {
            path
        } else {
            path.with_extension("rst")
        };
        match preset.save(&path) {
            Ok(()) => {
                self.status = format!(
                    "Preset {} saved",
                    path.file_stem().unwrap_or_default().to_string_lossy()
                );
                self.refresh();
            }
            Err(e) => self.notice = Some(e),
        }
    }
    pub fn browse_preset(&mut self, i: usize) {
        let _ = fs::create_dir_all(folder());
        if let Some(path) = FileDialog::new()
            .add_filter("Rustle track preset", &["rst"])
            .set_directory(folder())
            .pick_file()
        {
            self.load_preset(path, Some(i));
        }
    }
    // Without a track, the preset opens on a new one.
    pub fn load_preset(&mut self, path: PathBuf, i: Option<usize>) {
        if self.recording() || self.fx.preset.is_some() {
            return;
        }
        let i = match i.filter(|&i| self.p.channel(i).is_some()) {
            Some(i) => i,
            None => {
                let mut t = Track::new(Sound::Keys, self.p.tracks.len());
                t.clips.clear();
                t.name = path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                self.push(t);
                self.sel
            }
        };
        let hz = self.a.as_ref().map_or(self.hz, |a| a.hz);
        let (tx, rx) = channel();
        self.fx.preset = Some((i, self.p.channel(i).unwrap().name.clone(), rx));
        self.status = "Loading preset…".into();
        std::thread::spawn(move || {
            let _ = tx.send(Project::load(&path).and_then(|mut p| {
                if p.tracks.len() != 1 {
                    return Err("This file is not a track preset".into());
                }
                let failed = revive(&mut p, hz, &|_| ());
                Ok((p, failed))
            }));
        });
    }
    pub fn collect_preset(&mut self) {
        let Some((i, name, rx)) = self.fx.preset.take() else {
            return;
        };
        let (mut p, failed) = match rx.try_recv() {
            Ok(Ok(v)) => v,
            Ok(Err(e)) => {
                self.notice = Some(format!("The preset could not load • {e}"));
                return;
            }
            Err(TryRecvError::Empty) => {
                self.fx.preset = Some((i, name, rx));
                return;
            }
            Err(_) => {
                self.status = "The preset could not load".into();
                return;
            }
        };
        let Some(t) = self.p.channel_mut(i).filter(|t| t.name == name) else {
            self.status = "Track changed while loading".into();
            return;
        };
        // A recording keeps its sound and only takes the effects.
        let sound = p.title == SOUND && i != usize::MAX && !has_audio(t);
        copy(&p.tracks.remove(0), t, sound);
        self.fx.panels.open.retain(|k| k.0 != i);
        self.fx.editing = None;
        self.changed = true;
        self.status = format!("Preset loaded on {name}");
        if !failed.is_empty() {
            self.notice = Some(format!("Not available on this PC: {}", failed.join(", ")));
        }
    }
}
#[test]
fn a_preset_carries_the_sound_and_not_the_song() {
    let file = std::env::temp_dir().join(format!("rustle-preset-{}.rst", std::process::id()));
    let mut s = Studio::new(None);
    s.a = None;
    let mut a = Track::new(Sound::Bass, 2);
    a.name = "Bass".into();
    (a.level, a.pan) = (0.6, -0.25);
    a.patterns[0].push(Note::new(0., 40));
    a.native.lanes.push(("Pan".into(), -1., 1., vec![[0., 0.5]]));
    let mut fx = native::Kind::Limiter.insert();
    fx.wet = 0.4;
    a.inserts.push(fx);
    a.routing.parent = Some(1);
    let mut b = Track::new(Sound::Keys, 1);
    b.name = "Lead".into();
    b.patterns[0].push(Note::new(4., 70));
    // The old effects go when the preset comes.
    b.inserts = vec![native::Kind::Reverb.insert(), native::Kind::Delay.insert()];
    s.p.tracks = vec![a, b];
    // Saving twice over the same file leaves nothing else behind.
    for _ in 0..2 {
        pack(&s.p.tracks[0]).save(&file).unwrap();
    }
    assert!(!file.with_extension("rustle.bak").exists());
    s.load_preset(file.clone(), Some(1));
    for _ in 0..200 {
        s.collect_preset();
        if s.fx.preset.is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    std::fs::remove_file(file).unwrap();
    let t = &s.p.tracks[1];
    assert_eq!((t.level, t.pan, t.sound), (0.6, -0.25, Sound::Bass));
    assert_eq!((t.inserts.len(), t.inserts[0].wet), (1, 0.4));
    assert!(t.inserts[0].native() == Some(native::Kind::Limiter));
    assert_eq!((t.name.as_str(), t.color, t.patterns[0][0].key), ("Lead", 1, 70));
    assert!(t.native.lanes.is_empty() && t.routing.parent.is_none());
}
