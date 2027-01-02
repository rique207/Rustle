use bincode::Options;
use serde::{Deserialize, Serialize};
use std::{fs, path::Path, sync::Arc};
pub type Result<T> = std::result::Result<T, String>;
pub type Frame = [f32; 2];
const SYNTH_LANE: &str = "\u{1}synth/";
// Where a track is shown, saved the same way as an empty lane.
const PLACE: [&str; 2] = ["\u{1}place/playlist", "\u{1}place/mixer"];
// A track without a way to the master.
const CUT: &str = "\u{1}place/no master";
// It carries a point, because versions before 1.6.5 only leave a track alone that has one.
pub const REC: &str = "\u{1}place/recordings";
const ICON: &str = "\u{1}place/icon/";
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug, Copy)]
pub enum Sound {
    Kick,
    Clap,
    Hat,
    Bass,
    Keys,
    Pluck,
    Sample,
}
pub const BANK: [Sound; 6] = [
    Sound::Kick,
    Sound::Clap,
    Sound::Hat,
    Sound::Bass,
    Sound::Keys,
    Sound::Pluck,
];
#[derive(Clone, Serialize, Deserialize, Copy, Debug)]
pub struct Note {
    pub at: f32,
    pub len: f32,
    pub key: u8,
    pub vel: f32,
    pub pan: f32,
    pub chance: f32,
    pub repeat: u8,
}
impl Note {
    pub fn new(at: f32, key: u8) -> Self {
        Self {
            at,
            key,
            len: 1.,
            vel: 0.85,
            pan: 0.,
            chance: 1.,
            repeat: 1,
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Clip {
    #[serde(skip)]
    pub source: Option<Arc<Track>>,
    pub at: f32,
    pub offset: f32,
    pub len: f32,
    pub gain: f32,
    pub fade: f32,
    pub out: f32,
    pub curve: f32,
    pub muted: bool,
    pub pat: usize,
}
impl Clip {
    pub fn new(at: f32, len: f32, pat: usize) -> Self {
        Self {
            at,
            len,
            offset: 0.,
            source: None,
            gain: 1.,
            fade: 0.,
            out: 0.,
            curve: 1.,
            muted: false,
            pat,
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Native {
    pub lanes: Vec<(String, f32, f32, Vec<[f32; 2]>)>,
    pub bands: [[f32; 3]; 7],
    pub pulse: f32,
}
impl Default for Native {
    fn default() -> Self {
        Self {
            lanes: vec![],
            bands: [60., 150., 380., 950., 2300., 5600., 13500.].map(|f| [f, 0., 1.]),
            pulse: 0.,
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Track {
    #[serde(skip)]
    pub native: Native,
    #[serde(skip)]
    pub instrument: Option<crate::host::Insert>,
    #[serde(skip)]
    pub routing: Routing,
    // Chosen or found out: only in the Mixer, or also in the Playlist.
    #[serde(skip)]
    pub bus: Option<bool>,
    // The symbol somebody chose, see badge.rs.
    #[serde(skip)]
    pub icon: u8,
    // Made for recordings: they go inside it, and it stays when it is empty.
    #[serde(skip)]
    pub rec: bool,
    // Made by Rustle for a recording, and still without one.
    #[serde(skip)]
    pub used: bool,
    pub name: String,
    pub sound: Sound,
    pub color: usize,
    pub patterns: Vec<Vec<Note>>,
    pub size: f32,
    pub clips: Vec<Clip>,
    pub audio: Arc<crate::wave::Wave>,
    #[serde(skip)]
    pub peaks: Arc<std::sync::OnceLock<Vec<Frame>>>,
    // What is sung in it, once somebody asks.
    #[serde(skip)]
    pub voice: Arc<std::sync::OnceLock<crate::sung::Voice>>,
    // The name of the track while several people work on the song.
    #[serde(skip)]
    pub id: u64,
    pub hz: u32,
    pub level: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub rev: bool,
    pub pitch: f32,
    pub start: f32,
    pub end: f32,
    pub swing: f32,
    pub width: f32,
    pub flip: bool,
    pub cutoff: f32,
    pub drive: f32,
    pub comp: f32,
    pub echo: f32,
    pub room: f32,
    pub gate: f32,
    pub bypass: bool,
    pub auto: Vec<[f32; 2]>,
    pub inserts: Vec<crate::host::Insert>,
    pub eq: [f32; 3],
    pub tune: f32,
    pub deess: f32,
    pub limit: f32,
    pub patch: u8,
}
impl Track {
    pub fn new(s: Sound, color: usize) -> Self {
        Self {
            name: format!("{s:?}"),
            routing: Default::default(),
            used: false,
            bus: None,
            icon: 0,
            rec: false,
            native: Default::default(),
            instrument: None,
            sound: s,
            color: color % 8,
            patterns: vec![vec![]],
            size: 16.,
            clips: vec![Clip::new(0., 16., 0)],
            audio: Arc::default(),
            peaks: Default::default(),
            voice: Default::default(),
            id: 0,
            hz: 48000,
            level: 0.75,
            pan: 0.,
            mute: false,
            solo: false,
            rev: false,
            pitch: 0.,
            start: 0.,
            end: 1.,
            swing: 0.,
            width: 1.,
            flip: false,
            cutoff: 20000.,
            drive: 0.,
            comp: 0.,
            echo: 0.,
            room: 0.,
            gate: 0.,
            bypass: false,
            auto: vec![],
            inserts: vec![],
            eq: [0.; 3],
            tune: 0.,
            deess: 0.,
            limit: 1.,
            patch: 0,
        }
    }
    pub fn sample(name: String, a: Vec<Frame>, hz: u32, bpm: f32, at: f32) -> Self {
        let mut t = Self::new(Sound::Sample, 6);
        t.size = a.len() as f32 / hz as f32 * bpm / 15.;
        t.name = name;
        t.hz = hz;
        t.audio = Arc::new(a.into());
        t.clips = vec![Clip::new(at, t.size, 0)];
        let mut n = Note::new(0., 60);
        n.len = t.size;
        n.vel = 1.;
        t.patterns[0].push(n);
        t
    }
    pub fn key(&self) -> u8 {
        match self.sound {
            Sound::Bass => 36,
            Sound::Keys => 64,
            Sound::Pluck => 72,
            _ => 60,
        }
    }
    pub fn gain(&self, x: f32) -> f32 {
        if outside_clip(&self.auto, x) {
            return 1.;
        }
        let i = self.auto.partition_point(|a| a[0] <= x);
        if i == 0 {
            return self.auto.first().map_or(1., |a| a[1]);
        }
        let a = self.auto[i - 1];
        if i == self.auto.len() {
            return a[1];
        }
        let b = self.auto[i];
        a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0])
    }
}
pub fn outside_clip(points: &[[f32; 2]], pos: f32) -> bool {
    !points.is_empty()
        && (pos < points[0][0] || (points.len() > 1 && pos > points[points.len() - 1][0]))
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Project {
    pub title: String,
    pub bpm: f32,
    pub bars: usize,
    pub master: f32,
    pub bus: Track,
    pub swing: f32,
    pub tracks: Vec<Track>,
}
impl Project {
    pub fn bus() -> Track {
        let mut b = Track::new(Sound::Keys, 0);
        b.level = 1.;
        b.name = "Master".into();
        b.clips.clear();
        b
    }
    pub fn channel(&self, i: usize) -> Option<&Track> {
        if i == usize::MAX {
            Some(&self.bus)
        } else {
            self.tracks.get(i)
        }
    }
    pub fn channel_mut(&mut self, i: usize) -> Option<&mut Track> {
        if i == usize::MAX {
            Some(&mut self.bus)
        } else {
            self.tracks.get_mut(i)
        }
    }
    pub fn blank() -> Self {
        Self {
            title: "Untitled".into(),
            bpm: 112.,
            bars: 8,
            master: 0.8,
            bus: Self::bus(),
            swing: 0.,
            tracks: vec![],
        }
    }
    // Notes, loops and the places of clips belong to the grid. A recording keeps its length
    // in seconds, so its clips get longer or shorter in the grid and still reach its end.
    pub fn set_tempo(&mut self, bpm: f32) {
        let (old, u) = (self.bpm, bpm / self.bpm);
        if !u.is_finite() || u <= 0. || u == 1. {
            return;
        }
        self.bpm = bpm;
        let (room, mut end) = (self.bars as f32 * 16. + 0.1, 0f32);
        for t in &mut self.tracks {
            let by: Vec<f32> = (0..t.patterns.len())
                .map(|k| if t.recorded(t.source_of(k), k, old) { u } else { 1. })
                .collect();
            end = end.max(t.regrid(&by, false, room));
        }
        self.bars = self.bars.max((end / 16. - 0.001).ceil() as usize).min(4096);
    }
    // Earlier versions cut the end off a recording when the tempo went up. Only clips that
    // were never trimmed get it back.
    pub(crate) fn restore_ends(&mut self) {
        let (room, mut end) = (self.bars as f32 * 16. + 0.1, 0f32);
        for t in &mut self.tracks {
            let by: Vec<f32> = (0..t.patterns.len())
                .map(|k| {
                    let (source, notes) = (t.source_of(k), &t.patterns[k]);
                    let [n] = notes[..] else { return 1. };
                    let whole = source.audio.len() as f32 / source.hz.max(1) as f32 * self.bpm / 15.;
                    // The length it was brought in with, at the tempo of that time.
                    let uncut = (n.len - source.size).abs() < 0.001 && n.len.fract() > 0.001;
                    let then = 15. * n.len / (whole * 15. / self.bpm);
                    let real = t.recorded(source, k, then) && (20. ..=400.).contains(&then);
                    if uncut && real && (whole / n.len - 1.).abs() > 0.002 { whole / n.len } else { 1. }
                })
                .collect();
            end = end.max(t.regrid(&by, true, room));
        }
        self.bars = self.bars.max((end / 16. - 0.001).ceil() as usize).min(4096);
    }
    pub fn demo() -> Self {
        let mut p = Self::blank();
        p.title = "Neon Light".into();
        p.tracks.clear();
        p.bpm = 106.;
        for (i, s) in BANK.into_iter().enumerate() {
            let mut t = Track::new(s, i);
            t.name = [
                "Velvet Kick",
                "Air Clap",
                "Hi-Hat",
                "Sub Bass",
                "Soft Keys",
                "Glass Pluck",
            ][i]
                .into();
            t.clips.clear();
            t.patterns.clear();
            for (j, root) in [38, 34, 41, 36].into_iter().enumerate() {
                let mut pat = vec![];
                let mut put = |a, key, l, v| {
                    let mut n = Note::new(a as f32, key);
                    n.len = l;
                    n.vel = v;
                    pat.push(n)
                };
                match i {
                    0 => {
                        for k in [0, 6, 10, 14] {
                            put(k, 60, 2., 0.9)
                        }
                    }
                    1 => {
                        for k in [4, 12] {
                            put(k, 60, 1., 0.8)
                        }
                    }
                    2 => {
                        for k in (0..16).step_by(2) {
                            put(k, 60, 1., if k % 4 == 0 { 0.42 } else { 0.82 })
                        }
                    }
                    3 => {
                        for k in [0, 6, 10] {
                            put(k, root, 4., 0.8)
                        }
                    }
                    4 => {
                        for k in [0, 7] {
                            for d in [24, if j == 0 { 27 } else { 28 }, 31, 38] {
                                put(k, root + d, 6., 0.53)
                            }
                        }
                    }
                    _ => {
                        for (k, d) in [(2, 43), (5, 38), (11, 36), (14, 43)] {
                            put(k, root + d, 1.8, 0.64)
                        }
                    }
                }
                t.patterns.push(pat)
            }
            for b in 0..8 {
                if (i == 5 && b < 2)
                    || (i == 1 && b == 0)
                    || (i == 2 && b == 6)
                    || (i == 3 && b == 7)
                {
                    continue;
                }
                t.clips.push(Clip::new(
                    b as f32 * 16.,
                    16.,
                    if i < 3 { 0 } else { b % 4 },
                ))
            }
            if i >= 4 {
                t.room = 0.25;
                t.echo = 0.19
            }
            p.tracks.push(t)
        }
        p
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        static WRITER: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _lock = WRITER.lock().map_err(err)?;
        self.validate()?;
        let (tmp, file) = PendingFile::new(path)?;
        let mut w = std::io::BufWriter::with_capacity(1 << 20, file);
        use std::io::Write;
        if self.tracks.iter().any(|t| t.instrument.is_some()) {
            w.write_all(b"RUSTLE06").map_err(err)?;
            bincode::serialize_into(
                &mut w,
                &self
                    .tracks
                    .iter()
                    .map(|t| &t.instrument)
                    .collect::<Vec<_>>(),
            )
            .map_err(err)?;
        } else {
            w.write_all(b"RUSTLE05").map_err(err)?;
        }
        let meta = self
            .tracks
            .iter()
            .chain(std::iter::once(&self.bus))
            .map(|t| {
                // Synth automation rides along as named lanes. Older versions skip them.
                let mut native = t.native.clone();
                if let Some(bus) = t.bus {
                    native.lanes.push((PLACE[bus as usize].into(), 0., 1., vec![]));
                }
                if t.icon > 0 {
                    native.lanes.push((format!("{ICON}{}", crate::badge::name(t.icon)), 0., 1., vec![]));
                }
                native.lanes.extend(t.rec_lane());
                if t.routing.cut {
                    native.lanes.push((CUT.into(), 0., 1., vec![]));
                }
                for (id, name, points) in t.instrument.iter().flat_map(|s| &s.curves) {
                    native
                        .lanes
                        .push((format!("{SYNTH_LANE}{id}/{name}"), 0., 1., points.clone()));
                }
                native
            })
            .collect::<Vec<_>>();
        bincode::serialize_into(&mut w, &meta).map_err(err)?;
        let curves = self
            .tracks
            .iter()
            .chain(std::iter::once(&self.bus))
            .flat_map(|t| t.inserts.iter().map(|x| &x.curves))
            .collect::<Vec<_>>();
        let mut pool = Vec::new();
        let mut ids = std::collections::HashMap::new();
        let map = self
            .tracks
            .iter()
            .map(|t| {
                (
                    &t.routing,
                    t.clips
                        .iter()
                        .map(|c| {
                            c.source.as_ref().map(|src| {
                                *ids.entry(Arc::as_ptr(src)).or_insert_with(|| {
                                    pool.push(src);
                                    pool.len() - 1
                                })
                            })
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>();
        bincode::serialize_into(&mut w, &(self, curves, pool, map)).map_err(err)?;
        w.flush().map_err(err)?;
        w.get_ref().sync_all().map_err(err)?;
        drop(w);
        if !crate::preset::is_preset(path) && path.try_exists().map_err(err)? {
            let backup = path.with_extension("rustle.bak");
            // The previous save is already on disk. Linking it avoids rewriting all of its audio.
            let staged = match PendingFile::link(path, &backup) {
                Some(staged) => staged,
                None => {
                    let (staged, mut output) = PendingFile::new(&backup)?;
                    let mut previous = fs::File::open(path).map_err(err)?;
                    std::io::copy(&mut previous, &mut output).map_err(err)?;
                    output.sync_all().map_err(err)?;
                    staged
                }
            };
            staged.commit(&backup)?;
        }
        tmp.commit(path)
    }
    pub fn load(path: &Path) -> Result<Self> {
        // Read where it is, so a big song does not need its room twice.
        let data = fs::File::open(path).map_err(err)?;
        let data = crate::wave::Map::open(data).ok_or("Invalid or incompatible project")?;
        let bad = "Invalid or incompatible project";
        let opts = bincode::DefaultOptions::new()
            .with_fixint_encoding()
            .with_limit(data.len() as u64);
        let v6 = data.starts_with(b"RUSTLE06");
        let modern = v6 || data.starts_with(b"RUSTLE05");
        let mut payload = data.get(8..).ok_or(bad)?;
        let instruments: Vec<Option<crate::host::Insert>> = if v6 {
            bincode::DefaultOptions::new()
                .with_fixint_encoding()
                .with_limit(data.len() as u64)
                .deserialize_from(&mut payload)
                .map_err(err)?
        } else {
            vec![]
        };
        let extra: Vec<Native> = if modern {
            bincode::DefaultOptions::new()
                .with_fixint_encoding()
                .with_limit(data.len() as u64)
                .deserialize_from(&mut payload)
                .map_err(err)?
        } else {
            vec![]
        };
        let mut p: Self = if let Some(b) = data.strip_prefix(b"RUSTLE01") {
            opts.deserialize::<crate::legacy::Project>(b)
                .map_err(err)?
                .upgrade()
        } else if modern || data.starts_with(b"RUSTLE03") || data.starts_with(b"RUSTLE04") {
            let (mut p, curves): (Self, Vec<crate::host::Curves>) =
                if modern || data.starts_with(b"RUSTLE04") {
                    let (mut p, curves, pool, map): (
                        Self,
                        Vec<crate::host::Curves>,
                        Vec<Arc<Track>>,
                        Vec<(Routing, Vec<Option<usize>>)>,
                    ) = opts.deserialize(payload).map_err(err)?;
                    if p.tracks.len() != map.len()
                        || pool.iter().any(|t| {
                            t.hz == 0
                                || t.audio.is_empty()
                                || t.sound != Sound::Sample
                                || !t.valid_session_track()
                        })
                    {
                        return Err(bad.into());
                    }
                    for (t, (routing, ids)) in p.tracks.iter_mut().zip(map) {
                        t.routing = routing;
                        if ids.len() != t.clips.len() {
                            return Err(bad.into());
                        }
                        for (c, id) in t.clips.iter_mut().zip(ids) {
                            if let Some(id) = id {
                                c.source = Some(pool.get(id).ok_or(bad)?.clone());
                            }
                        }
                    }

                    (p, curves)
                } else {
                    opts.deserialize(&data[8..]).map_err(err)?
                };
            if modern {
                if extra.len() != p.tracks.len() + 1 {
                    return Err(bad.into());
                }
                for (t, n) in p
                    .tracks
                    .iter_mut()
                    .chain(std::iter::once(&mut p.bus))
                    .zip(extra)
                {
                    t.native = n;
                }
            }
            if v6 {
                if instruments.len() != p.tracks.len() {
                    return Err(bad.into());
                }
                for (t, slot) in p.tracks.iter_mut().zip(instruments) {
                    t.instrument = slot;
                }
            }
            for t in p.tracks.iter_mut().chain(std::iter::once(&mut p.bus)) {
                let lanes = std::mem::take(&mut t.native.lanes);
                for lane in lanes {
                    if let Some(k) = PLACE.iter().position(|n| *n == lane.0) {
                        t.bus = Some(k == 1);
                        continue;
                    }
                    if let Some(name) = lane.0.strip_prefix(ICON) {
                        t.icon = crate::badge::find(name);
                        continue;
                    }
                    if lane.0 == REC {
                        t.rec = true;
                        continue;
                    }
                    if lane.0 == CUT {
                        t.routing.cut = true;
                        continue;
                    }
                    let Some(rest) = lane.0.strip_prefix(SYNTH_LANE) else {
                        t.native.lanes.push(lane);
                        continue;
                    };
                    if let (Some((id, name)), Some(slot)) = (rest.split_once('/'), &mut t.instrument)
                    {
                        if let Ok(id) = id.parse() {
                            slot.curves.push((id, name.into(), lane.3));
                        }
                    }
                }
            }
            let mut iter = curves.into_iter();
            for slot in p
                .tracks
                .iter_mut()
                .chain(std::iter::once(&mut p.bus))
                .flat_map(|t| &mut t.inserts)
            {
                slot.curves = iter.next().ok_or(bad)?;
            }
            // Saved before the Mixer had tracks of its own.
            for i in 0..p.tracks.len() {
                if p.tracks.iter().any(|t| t.routing.sends.iter().any(|e| e.0 == i && !e.2)) {
                    p.make_bus(i);
                }
            }
            p
        } else {
            opts.deserialize(data.strip_prefix(b"RUSTLE02").ok_or(bad)?)
                .map_err(err)?
        };
        p.validate()?;
        p.restore_ends();
        p.validate()?;
        Ok(p)
    }

    pub fn validate(&self) -> Result<()> {
        if !(1..=4096).contains(&self.bars)
            || !(20.0..=400.0).contains(&self.bpm)
            || !self.master.is_finite()
            || !self.swing.is_finite()
            || !self.bus.valid_session_track()
            || self.order().is_none()
        {
            return Err("Invalid project settings, master or routing".into());
        }
        for (i, t) in self.tracks.iter().enumerate() {
            if !t.valid_session_track() {
                return Err(format!("Invalid project data on track {}", i + 1));
            }
        }
        Ok(())
    }
}

// A failed copy must never truncate the last backup, even on a full disk.
struct PendingFile(std::path::PathBuf);

impl PendingFile {
    fn name(path: &Path) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        path.with_extension(format!("{}.{}.part", std::process::id(), id))
    }

    // None on file systems without hard links, such as FAT and exFAT.
    fn link(from: &Path, path: &Path) -> Option<Self> {
        let tmp = Self::name(path);
        fs::hard_link(from, &tmp).ok().map(|_| Self(tmp))
    }

    fn new(path: &Path) -> Result<(Self, fs::File)> {
        loop {
            let tmp = Self::name(path);
            match fs::File::options().create_new(true).write(true).open(&tmp) {
                Ok(file) => return Ok((Self(tmp), file)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(err(e)),
            }
        }
    }

    fn commit(self, destination: &Path) -> Result<()> {
        fs::rename(&self.0, destination).map_err(err)
    }
}

impl Drop for PendingFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

impl Track {
    // Fit to be the sound that a clip carries along.
    pub fn sound_to_carry(&self) -> bool {
        self.sound == Sound::Sample && self.hz > 0 && !self.audio.is_empty() && self.valid_session_track()
    }
    pub fn valid_session_track(&self) -> bool {
        let points_ok = |v: &[[f32; 2]]| v.iter().flatten().all(|x| x.is_finite());
        !self.patterns.is_empty()
            && self.color < 8
            && self.size.is_finite()
            && self.size > 0.
            && (self.sound != Sound::Sample || !self.audio.is_empty())
            && (self.audio.is_empty() || (1..=u32::MAX / 8).contains(&self.hz))
            && [
                self.level,
                self.pan,
                self.pitch,
                self.start,
                self.end,
                self.swing,
                self.width,
                self.cutoff,
                self.drive,
                self.comp,
                self.echo,
                self.room,
                self.gate,
                self.tune,
                self.deess,
                self.limit,
                self.native.pulse,
            ]
            .into_iter()
            .all(f32::is_finite)
            && self
                .eq
                .iter()
                .chain(self.native.bands.iter().flatten())
                .all(|v| v.is_finite())
            && points_ok(&self.auto)
            && self.native.lanes.iter().all(|(_, lo, hi, pts)| {
                lo.is_finite() && hi.is_finite() && lo <= hi && points_ok(pts)
            })
            && self
                .inserts
                .iter()
                .chain(&self.instrument)
                .all(|s| s.wet.is_finite() && s.curves.iter().all(|(_, _, pts)| points_ok(pts)))
            && self.clips.iter().all(|c| {
                c.pat < self.patterns.len()
                    && (0.0..=65536.).contains(&c.len)
                    && [c.at, c.offset, c.gain, c.fade, c.out, c.curve]
                        .into_iter()
                        .all(f32::is_finite)
            })
            && self.patterns.iter().flatten().all(|n| {
                n.repeat > 0
                    && n.key <= 127
                    && n.len >= 0.
                    && [n.at, n.len, n.vel, n.pan, n.chance]
                        .into_iter()
                        .all(f32::is_finite)
            })
    }
}
pub fn err(e: impl ToString) -> String {
    e.to_string()
}
#[test]
fn a_wave_that_is_still_arriving_plays() {
    let mut out = std::io::Cursor::new(vec![]);
    let spec = hound::WavSpec { channels: 2, sample_rate: 44100, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::new(&mut out, spec).unwrap();
    (0..2000).for_each(|i| w.write_sample(i * 1000).unwrap());
    w.finalize().unwrap();
    let all = out.into_inner();
    assert_eq!(waves(&all[..], false).unwrap().0.len(), 1000);
    let part = &all[..all.len() / 2];
    assert!(waves(part, false).is_err());
    let n = waves(part, true).unwrap().0.len();
    assert!((450..=500).contains(&n), "{n}");
}
// With `early`, a file that is not complete ends where its data ends.
pub fn waves(input: impl std::io::Read, early: bool) -> Result<(Vec<Frame>, u32)> {
    let mut w = hound::WavReader::new(input).map_err(err)?;
    let s = w.spec();
    if s.channels == 0 || s.sample_rate == 0 {
        return Err("Invalid WAV".into());
    }
    let ch = s.channels as usize;
    let mut frames = Vec::with_capacity((w.duration() as usize).min(1_000_000));
    let mut current = [0f32; 2];
    let mut put = |i: usize, v: f32| -> Result<()> {
        if !v.is_finite() {
            return Err("Invalid sample value".into());
        }
        match i % ch {
            0 => current = [v, v],
            1 => current[1] = v,
            _ => {}
        }
        if i % ch == ch - 1 {
            frames.push(current);
        }
        Ok(())
    };
    match s.sample_format {
        hound::SampleFormat::Float => {
            for (i, v) in w.samples::<f32>().enumerate() {
                match v {
                    Err(_) if early => break,
                    v => put(i, v.map_err(err)?)?,
                }
            }
        }
        _ => {
            let scale = 2f32.powi(1 - s.bits_per_sample as i32);
            for (i, v) in w.samples::<i32>().enumerate() {
                match v {
                    Err(_) if early => break,
                    v => put(i, v.map_err(err)? as f32 * scale)?,
                }
            }
        }
    }
    if frames.is_empty() {
        return Err("Empty or invalid audio".into());
    }
    Ok((frames, s.sample_rate))
}
pub fn wav(path: &Path, bpm: f32, at: f32) -> Result<Track> {
    let file = fs::File::open(path).map_err(err)?;
    let (frames, hz) = waves(std::io::BufReader::new(file), false)?;
    Ok(Track::sample(
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into(),
        frames,
        hz,
        bpm,
        at,
    ))
}
impl Project {
    pub fn arrangement() -> Self {
        let mut p = Self::demo();
        p.bars = 16;
        for (i, t) in p.tracks.iter_mut().enumerate() {
            let copy = t.clips.clone();
            for mut c in copy {
                c.at += 128.;
                if !(i == 2 && c.at >= 224.) {
                    t.clips.push(c)
                }
            }
            if i == 0 || i == 2 {
                t.clips.retain(|c| c.at >= 32. && c.at != 112.)
            }
            if i == 1 {
                t.clips.retain(|c| c.at >= 48. && c.at != 112.)
            }
            if i == 3 {
                t.clips.retain(|c| c.at >= 32.)
            }
            if i == 4 {
                t.auto = vec![
                    [0., 0.4],
                    [32., 1.],
                    [112., 0.92],
                    [127., 0.45],
                    [144., 1.],
                    [244., 1.],
                    [256., 0.],
                ];
            }
        }
        let hz = 24000;
        let bar = (hz as f32 * 240. / p.bpm) as usize;
        for i in 0..3 {
            let mut hash = 1991u32;
            let mut lp = 0.;
            let audio = (0..bar * (if i == 0 { 4 } else { 1 }))
                .map(|k| {
                    let x = k as f32 / hz as f32;
                    let beat = k as f32 / bar as f32;
                    hash = hash.wrapping_mul(1664525).wrapping_add(1013904223);
                    lp += 0.18 * (hash as i32 as f32 / 2147483648. - lp);
                    let amp = if i == 0 {
                        let s = beat.fract();
                        let a = x * std::f32::consts::TAU * 293.665;
                        ((1. - s) * s * 4.) * (a.sin() * 0.06 + (1.5 * a).sin() * 0.04 + lp * 0.16)
                    } else if i == 1 {
                        lp * beat.powi(3) * 0.63 * (1. - beat).min(0.05) * 20.
                    } else {
                        let q = beat * 8.;
                        let gate = if [0, 3, 5, 7].contains(&(q as i32)) {
                            1.
                        } else {
                            0.
                        };
                        lp * gate * 0.49 * (-7. * q.fract()).exp()
                    };
                    [amp, amp * 0.92]
                })
                .collect();
            let mut t = Track::sample(
                ["Air Pad", "Rise", "Perc Loop"][i].into(),
                audio,
                hz,
                p.bpm,
                0.,
            );
            t.color = [3, 6, 7][i];
            t.level = 0.56;
            t.clips.clear();
            for b in [
                vec![0, 4, 8, 12],
                vec![1, 7, 11, 14],
                vec![4, 5, 6, 9, 10, 11, 12, 13],
            ][i]
                .iter()
            {
                t.clips.push(Clip::new(*b as f32 * 16., t.size, 0))
            }
            p.tracks.push(t)
        }
        p.tracks.rotate_right(3);
        p.tracks[0].room = 0.28;
        p.tracks[0].width = 1.2;
        p.tracks[0].auto = vec![
            [0., 0.25],
            [24., 1.],
            [112., 0.7],
            [128., 0.4],
            [152., 1.],
            [256., 0.1],
        ];
        p.tracks[3].comp = 0.18;
        p.tracks[7].patch = 1;
        p.tracks[7].echo = 0.12;
        p.bus.limit = 0.98;
        p.tracks[0].native.pulse = 0.28;
        p.tracks[7].native.bands[2][1] = -2.;
        p.tracks[0].native.lanes.push((
            "Pan".into(),
            -1.,
            1.,
            vec![
                [0., 0.35],
                [64., 0.65],
                [128., 0.35],
                [192., 0.65],
                [256., 0.5],
            ],
        ));
        p
    }
    pub fn pattern(&self, index: usize, pat: usize) -> Self {
        let mut p = self.clone();
        let Some(track) = p.tracks.get(index) else {
            return p;
        };
        let size = track.size;
        p.bars = (size / 16.).ceil().max(1.) as usize;
        for (i, t) in p.tracks.iter_mut().enumerate() {
            // Every channel plays its own version of the pattern, like the Channel Rack shows it.
            let plays = i == index || t.is_channel() && pat < t.patterns.len();
            t.clips.clear();
            if plays {
                t.clips.push(Clip::new(0., t.size, pat))
            }
            t.auto.clear();
        }
        p
    }
}

impl Clip {
    pub fn envelope(&self, pos: f32) -> f32 {
        if self.muted {
            return 0.;
        }
        let a = if self.fade > 0. {
            ((pos - self.at) / self.fade).clamp(0., 1.)
        } else {
            1.
        };
        let b = if self.out > 0. {
            ((self.at + self.len - pos) / self.out).clamp(0., 1.)
        } else {
            1.
        };
        let bend = (1. - self.curve) / (1. + self.curve);
        let bezier = |v: f32| v + v * (1. - v) * bend;
        self.gain * bezier(a) * bezier(b)
    }
}
impl Project {
    pub fn capture(&mut self) -> Result<()> {
        for insert in self
            .tracks
            .iter_mut()
            .chain(std::iter::once(&mut self.bus))
            .flat_map(|t| t.instrument.iter_mut().chain(&mut t.inserts))
        {
            insert.capture()?
        }
        Ok(())
    }
    pub fn offline(&self, hz: u32) -> Result<Project> {
        self.offline_told(hz, false, &|_| Ok(()))
    }
    // `told` hears how much is ready, and may end it. With `lend` the plug-ins of the tracks
    // are the ones that run already. Nobody else may play them meanwhile.
    pub fn offline_told(&self, hz: u32, lend: bool, told: &dyn Fn(f32) -> Result<()>) -> Result<Project> {
        use crate::host::Insert;
        let mut p = self.clone();
        let mut slots = vec![];
        let tracks = p.tracks.len();
        let start = |instrument: bool, slot: &mut Insert| -> Result<()> {
            let mut new = Insert::load_role(&slot.path, hz, &slot.data, instrument)?;
            new.curves = std::mem::take(&mut slot.curves);
            new.baseline.extend(std::mem::take(&mut slot.baseline));
            if !instrument {
                new.wet = slot.wet;
            }
            *slot = new;
            Ok(())
        };
        for (k, t) in p.tracks.iter_mut().chain(std::iter::once(&mut p.bus)).enumerate() {
            let lend = lend && k < tracks;
            if let Some(slot) = &mut t.instrument {
                if !slot.loaded() {
                    return Err(format!("Missing instrument: {}", slot.name));
                }
                if slot.native().is_some() {
                    start(true, slot)?;
                } else if lend {
                    slot.beside();
                }
                if slot.native() == Some(crate::native::Kind::Vault) {
                    // The song must not start before the samples are there.
                    let samples = crate::native::vault::fetch(&slot.data);
                    while samples.bank().is_none() {
                        if crate::render::cancelled() {
                            return Err("Cancelled".into());
                        }
                        std::thread::sleep(std::time::Duration::from_millis(4));
                    }
                    let silent = t.mute && !t.routing.sends.iter().any(|s| s.2);
                    if let Some(file) = samples.wait().missing.first().filter(|_| !silent) {
                        return Err(format!("{}: missing sample {file}", t.name));
                    }
                    slot.samples = Some(samples);
                }
                if slot.native().is_none() && !lend {
                    slots.push((true, slot));
                }
            }
            if t.bypass || t.mute {
                continue;
            }
            for slot in &mut t.inserts {
                if !slot.enabled {
                    continue;
                }
                if slot.live.is_none() {
                    // Built-in effects keep their settings and start clean in the new engine.
                    continue;
                }
                if lend {
                    slot.beside();
                } else {
                    slots.push((false, slot));
                }
            }
        }
        let trouble = std::cell::Cell::new(None);
        let failed = crate::host::start_many(slots, &start, &|k, n, _| {
            told(k as f32 / n as f32).map_err(|e| trouble.set(Some(e))).is_ok()
        });
        if let Some(e) = trouble.take().or_else(|| failed.into_iter().next().map(|f| format!("{}: {}", f.0, f.1))) {
            return Err(e);
        }
        Ok(p)
    }
}

impl Project {
    // Asks only these plug-ins, each in its own process. That takes its time, and the window
    // would stand still for as long, so it happens beside it.
    // Comes with the settings from before.
    pub fn ask_some(&self, these: &[Arc<crate::host::Live>]) -> Option<Asked> {
        let all = self.tracks.iter().chain([&self.bus]).flat_map(|t| t.instrument.iter().chain(&t.inserts));
        let mut list: Vec<crate::host::Insert> = vec![];
        for s in all {
            let wanted = s.live.as_ref().is_some_and(|l| these.iter().any(|x| Arc::ptr_eq(x, l)));
            if wanted && !list.iter().any(|x| same_plug(x, s)) {
                list.push(s.clone());
            }
        }
        if list.is_empty() {
            return None;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let told = list.into_iter().filter_map(|mut s| {
                let old = s.data.clone();
                s.capture().ok()?;
                Some((old, s))
            });
            let _ = tx.send(told.collect());
        });
        Some(rx)
    }
    // Takes the answers over. One whose settings came from somewhere else in the meantime is
    // returned, to be asked again.
    pub fn told(&mut self, answers: Vec<(Vec<u8>, crate::host::Insert)>) -> (bool, Vec<Arc<crate::host::Live>>) {
        let (mut changed, mut again) = (false, vec![]);
        for (old, new) in answers {
            let all = self.tracks.iter_mut().chain([&mut self.bus]).flat_map(|t| t.instrument.iter_mut().chain(&mut t.inserts));
            for slot in all.filter(|s| same_plug(s, &new)) {
                if slot.data == old {
                    changed |= old != new.data;
                    slot.data = new.data.clone();
                } else if slot.data != new.data {
                    again.extend(new.live.clone());
                }
            }
        }
        (changed, again)
    }
    pub fn capture_changes(&mut self) -> Result<bool> {
        let mut changed = false;
        for slot in self
            .tracks
            .iter_mut()
            .chain(std::iter::once(&mut self.bus))
            .flat_map(|t| t.instrument.iter_mut().chain(&mut t.inserts))
        {
            let old = slot.data.clone();
            slot.capture()?;
            changed |= old != slot.data;
        }
        Ok(changed)
    }
}

// What plug-ins answer about their settings.
pub type Asked = std::sync::mpsc::Receiver<Vec<(Vec<u8>, crate::host::Insert)>>;
fn same_plug(a: &crate::host::Insert, b: &crate::host::Insert) -> bool {
    matches!((&a.live, &b.live), (Some(a), Some(b)) if Arc::ptr_eq(a, b))
}
impl Track {
    pub fn range(&self, lo: usize, hi: usize) -> Frame {
        let (mut l, r) = if self.rev {
            (self.audio.len() - hi, self.audio.len() - lo)
        } else {
            (lo, hi)
        };
        let mut y = [0f32; 2];
        let mut add = |f: Frame| {
            y[0] = y[0].min(f[0]).min(f[1]);
            y[1] = y[1].max(f[0]).max(f[1]);
        };
        if r - l >= 128 {
            let cache = self.peaks.get_or_init(|| {
                self.audio
                    .chunks(128)
                    .map(|a| {
                        a.iter().fold([0f32; 2], |v, f| {
                            [v[0].min(f[0]).min(f[1]), v[1].max(f[0]).max(f[1])]
                        })
                    })
                    .collect()
            });
            while l % 128 != 0 && l < r {
                add(self.audio[l]);
                l += 1;
            }
            while l + 128 <= r {
                add(cache[l / 128]);
                l += 128;
            }
        }
        for &f in &self.audio[l..r] {
            add(f);
        }
        y
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Routing {
    pub parent: Option<usize>,
    pub sends: Vec<(usize, f32, bool)>,
    // Goes only where it is sent, and not to the master.
    #[serde(skip)]
    pub cut: bool,
}
impl Routing {
    pub fn to_master(&self) -> bool {
        self.parent.is_none() && !self.cut
    }
    // The channel that somebody chose for this track.
    pub fn chosen(&self) -> Option<usize> {
        self.sends.iter().find(|e| self.cut && !e.2).map(|e| e.0)
    }
    // A subtrack stays inside its main track, but the sound may go through another channel.
    pub fn main(&self) -> Option<usize> {
        self.parent.filter(|_| self.chosen().is_none())
    }
    pub fn edges(&self) -> impl Iterator<Item = (usize, f32, bool)> + '_ {
        self.main()
            .into_iter()
            .map(|j| (j, 1., false))
            .chain(self.sends.iter().copied())
    }
    pub fn remap(&mut self, mut f: impl FnMut(usize) -> Option<usize>) {
        self.parent = self.parent.and_then(&mut f);
        self.sends.retain_mut(|(j, _, _)| {
            if let Some(k) = f(*j) {
                *j = k;
                true
            } else {
                false
            }
        });
    }
}
// The kind of a connection to the master that takes it away.
pub const CUT_OFF: u8 = 5;
impl Project {
    pub fn order(&self) -> Option<Vec<usize>> {
        let mut deg = vec![0usize; self.tracks.len()];
        for t in &self.tracks {
            for (j, g, _) in t.routing.edges() {
                if !(0.0..=2.).contains(&g) {
                    return None;
                }
                *deg.get_mut(j)? += 1;
            }
        }
        let mut order: Vec<_> = (0..deg.len()).filter(|&j| deg[j] == 0).collect();
        let mut i = 0;
        while i < order.len() {
            for (j, _, _) in self.tracks[order[i]].routing.edges() {
                deg[j] -= 1;
                if deg[j] == 0 {
                    order.push(j);
                }
            }
            i += 1;
        }
        (order.len() == deg.len()).then_some(order)
    }
    // How long changes may wait for the next automatic save. All the sounds are written each
    // time, so a song of 200 MB would keep the disk busy without an end.
    pub fn patience(&self) -> std::time::Duration {
        let mut seen = std::collections::HashSet::new();
        let sounds = self.tracks.iter().flat_map(|t| std::iter::once(&t.audio).chain(t.clips.iter().filter_map(|c| c.source.as_ref().map(|s| &s.audio))));
        let size: usize = sounds.filter(|a| seen.insert(Arc::as_ptr(a) as usize)).map(|a| a.len() * 8).sum();
        std::time::Duration::from_secs((size as u64 / 5_000_000).clamp(4, 60))
    }
    // The channel of the Mixer that this track plays through. None is its own one.
    pub fn channel_of(&self, src: usize) -> Option<usize> {
        let r = &self.tracks.get(src)?.routing;
        r.chosen().or(r.parent)
    }
    // Whether the Mixer shows this track. Subtracks and tracks that play through another
    // channel have none there, unless they have effects of their own.
    pub fn has_strip(&self, i: usize) -> bool {
        let t = &self.tracks[i];
        let bare = t.inserts.iter().all(|x| x.path.as_os_str().is_empty());
        t.routing.parent.is_none() && (t.routing.chosen().is_none() || !bare || t.bus == Some(true) || self.has_children(i))
    }
    // The channel of the Mixer where this track is seen.
    pub fn strip_of(&self, mut i: usize) -> usize {
        for _ in 0..self.tracks.len() {
            match self.channel_of(i).filter(|_| i < self.tracks.len() && !self.has_strip(i)) {
                Some(j) => i = j,
                None => break,
            }
        }
        i
    }
    // All of the sound goes through that channel and its effects, and only there.
    pub fn play_through(&mut self, src: usize, dst: Option<usize>) -> bool {
        if src >= self.tracks.len() || dst.is_some_and(|d| d == src || d >= self.tracks.len()) {
            return false;
        }
        let before = self.channel_of(src);
        let old = self.tracks[src].routing.clone();
        let r = &mut self.tracks[src].routing;
        r.sends.retain(|e| e.2 || Some(e.0) != before && Some(e.0) != dst);
        let home = dst.is_some() && dst == r.parent;
        r.cut = dst.is_some() && !home;
        if dst.is_none() {
            r.parent = None;
        }
        if let Some(d) = dst.filter(|_| !home) {
            // First, because that is the one that counts as its channel.
            r.sends.insert(0, (d, 1., false));
        }
        let fine = self.order().is_some();
        if !fine {
            self.tracks[src].routing = old;
        }
        fine
    }
    pub fn route(&mut self, src: usize, dst: usize, kind: u8) -> bool {
        if src >= self.tracks.len() || src == dst {
            return false;
        }
        // One level only: a subtrack never holds another subtrack.
        if kind == 1
            && dst != usize::MAX
            && (self.has_children(src)
                || self
                    .tracks
                    .get(dst)
                    .is_none_or(|t| t.routing.parent.is_some()))
        {
            return false;
        }
        let old = self.tracks[src].routing.clone();
        let r = &mut self.tracks[src].routing;
        // A sidechain only listens. The sound keeps the way it already had to that track.
        r.sends.retain(|e| e.0 != dst || kind != 0 && e.2 != (kind == 3));
        if kind != 3 && (r.parent == Some(dst) || dst == usize::MAX) {
            r.parent = None;
        }
        if dst == usize::MAX {
            r.cut = kind == CUT_OFF;
        }
        if dst != usize::MAX {
            match kind {
                1 => (r.parent, r.cut) = (Some(dst), false),
                2 | 3 => r
                    .sends
                    .push((dst, if kind == 2 { 0.5 } else { 1. }, kind == 3)),
                _ => {}
            }
        }
        if self.order().is_none() {
            self.tracks[src].routing = old;
            false
        } else {
            true
        }
    }
    pub fn move_clip(&mut self, src: usize, j: usize, dst: usize) -> Option<usize> {
        if src == dst || dst >= self.tracks.len() || j >= self.tracks.get(src)?.clips.len() {
            return None;
        }
        let t = &mut self.tracks[src];
        let mut c = t.clips.remove(j);
        if c.source.is_none() && t.sound == Sound::Sample {
            c.source = Some(t.sample_source(c.pat));
        }
        let notes = t.patterns[c.pat].clone();
        t.used = true;
        let t = &mut self.tracks[dst];
        t.used = true;
        c.pat = t.patterns.len();
        t.patterns.push(notes);
        t.clips.push(c);
        Some(t.clips.len() - 1)
    }
}
impl Track {
    // Tone settings that only the removed channel strip could change.
    pub fn old_strip(&self) -> bool {
        self.eq != [0.; 3]
            || self.cutoff < 19999.
            || self.limit < 1.
            || self.native.bands.iter().any(|b| b[1] != 0.)
            || [
                self.drive, self.comp, self.echo, self.room, self.gate, self.tune, self.deess,
                self.native.pulse,
            ]
            .iter()
            .any(|v| *v > 0.)
    }
    pub fn clear_strip(&mut self) {
        self.eq = [0.; 3];
        self.cutoff = 20000.;
        self.limit = 1.;
        self.native.bands = Native::default().bands;
        self.native.pulse = 0.;
        for v in [
            &mut self.drive, &mut self.comp, &mut self.echo, &mut self.room, &mut self.gate,
            &mut self.tune, &mut self.deess,
        ] {
            *v = 0.;
        }
    }
    // What a pattern plays: this track, or the recording that came with its clip.
    fn source_of(&self, pat: usize) -> &Self {
        self.clips.iter().find(|c| c.pat == pat).and_then(|c| c.source.as_deref()).unwrap_or(self)
    }
    // Stretches the recordings in the grid, by a factor for every pattern. With `past`, a clip
    // that was pulled beyond the end of its notes, in search of the rest, reaches the end too.
    // Gives the end of the last clip that fitted in the song, `room`, and may not any more.
    fn regrid(&mut self, by: &[f32], past: bool, room: f32) -> f32 {
        let Some(u) = by.iter().copied().find(|u| *u != 1.) else { return 0. };
        let mut last = 0f32;
        if self.clips.iter().all(|c| c.source.is_some() || by[c.pat] != 1.) {
            self.size *= u;
        }
        let starts: Vec<f32> = self.clips.iter().map(|c| c.at).collect();
        for c in self.clips.iter_mut().filter(|c| by[c.pat] != 1.) {
            let u = by[c.pat];
            let end = self.patterns[c.pat].iter().map(|n| n.at + n.len).fold(0., f32::max);
            let over = c.offset + c.len - end;
            let fitted = c.at + c.len <= room;
            let whole = over.abs() < 0.05 || past && over > 0.;
            let next = starts.iter().filter(|s| **s > c.at + 0.01).fold(f32::MAX, |a, s| a.min(*s));
            let apart = c.at + c.len <= next + 0.05;
            // In a saved song, what is heard stays. Only the end is added.
            if !past {
                for v in [&mut c.offset, &mut c.fade, &mut c.out] {
                    *v *= u;
                }
            }
            if whole {
                let least = if over > 0.05 { c.len } else { 0.01 };
                c.len = (end * u - c.offset).max(least);
                // The next clip keeps its place and is not covered.
                if apart {
                    c.len = c.len.min(next - c.at);
                }
            }
            c.fade = c.fade.min(c.len);
            c.out = c.out.min(c.len);
            if fitted {
                last = last.max(c.at + c.len);
            }
        }
        for (notes, u) in self.patterns.iter_mut().zip(by) {
            for n in notes {
                n.at *= u;
                n.len *= u;
            }
        }
        last
    }
    pub fn sung(&self) -> &crate::sung::Voice {
        self.voice.get_or_init(|| crate::sung::Voice::find(&self.audio, self.hz))
    }
    // Whether the pitch of this track was drawn, by hand or in the pitch editor.
    pub fn bends(&self) -> bool {
        self.native.lanes.iter().any(|l| l.0 == "Pitch" && !l.3.is_empty())
    }
    // Whether this pattern is a recording from start to end, also one with tuned notes, and
    // not a sound that is played by notes.
    fn recorded(&self, source: &Self, pat: usize, bpm: f32) -> bool {
        let whole = source.audio.len() as f32 / source.hz.max(1) as f32 * bpm / 15.;
        let notes = &self.patterns[pat];
        let end = notes.iter().map(|n| n.at + n.len).fold(0., f32::max);
        source.sound == Sound::Sample
            && (self.instrument.is_none() || !std::ptr::eq(self, source))
            && whole > 0.
            && notes.iter().all(|n| n.repeat == 1)
            && notes.iter().any(|n| n.at < 0.01)
            && (end - whole).abs() <= (whole * 0.002).max(0.05)
    }
    pub fn sample_source(&self, pat: usize) -> Arc<Self> {
        let mut src = Self::new(Sound::Sample, self.color);
        src.name = self.name.clone();
        src.hz = self.hz;
        src.audio = self.audio.clone();
        src.peaks = self.peaks.clone();
        src.voice = self.voice.clone();
        src.start = self.start;
        src.end = self.end;
        src.rev = self.rev;
        src.size = self.size;
        src.patterns = vec![self.patterns[pat].clone()];
        src.clips.clear();
        Arc::new(src)
    }
}

#[cfg(test)]
mod session_safety {
    use super::*;

    fn fixture() -> std::path::PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "rustle-session-{}-{:?}-{nonce}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&dir).unwrap();
        dir.join("test.rustle")
    }

    #[test]
    fn interrupted_backup_leaves_original_and_cleans_staging() {
        let path = fixture();
        let backup = path.with_extension("rustle.bak");
        let mut p = Project::blank();
        p.save(&path).unwrap();
        fs::create_dir(&backup).unwrap();
        p.title = "Second".into();
        assert!(p.save(&path).is_err());
        assert_eq!(Project::load(&path).unwrap().title, "Untitled");
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 2);
        fs::remove_dir(&backup).unwrap();
        p.save(&path).unwrap();
        p.bus.auto.push([f32::NAN, 0.]);
        assert!(p.save(&path).is_err());
        assert_eq!(Project::load(&path).unwrap().title, "Second");
        assert_eq!(Project::load(&backup).unwrap().title, "Untitled");
        fs::remove_file(backup).unwrap();
        fs::remove_file(&path).unwrap();
        fs::remove_dir(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn legacy_project_rejects_invalid_timing_and_sample_rate() {
        let path = fixture();
        let mut p = Project::blank();
        p.tracks.push(Track::sample(
            "test".into(),
            vec![[0.; 2]; 64],
            48000,
            120.,
            0.,
        ));
        let write = |p: &Project| {
            let mut bytes = b"RUSTLE02".to_vec();
            bincode::serialize_into(&mut bytes, p).unwrap();
            fs::write(&path, bytes).unwrap();
            Project::load(&path)
        };
        assert!(write(&p).is_ok());
        p.tracks[0].clips[0].offset = f32::INFINITY;
        assert!(write(&p).is_err());
        p.tracks[0].clips[0].offset = 0.;
        p.tracks[0].hz = 0;
        assert!(write(&p).is_err());
        fs::remove_file(&path).unwrap();
        fs::remove_dir(path.parent().unwrap()).unwrap();
    }
}
