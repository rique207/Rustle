use crate::{engine::Engine, project::*};
use std::path::Path;
// Position of the render in progress, for the interface. One export runs at a time.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
static PROGRESS: AtomicU32 = AtomicU32::new(0);
static PART: AtomicU32 = AtomicU32::new(0);
static PARTS: AtomicU32 = AtomicU32::new(1);
static CANCEL: AtomicBool = AtomicBool::new(false);
// Call once before an export that renders `parts` files.
pub fn begin(parts: usize) {
    CANCEL.store(false, Relaxed);
    PART.store(0, Relaxed);
    PARTS.store(parts.max(1) as u32, Relaxed);
    PROGRESS.store(0, Relaxed);
}
pub fn cancelled() -> bool {
    CANCEL.load(Relaxed)
}
pub fn cancel() {
    CANCEL.store(true, Relaxed);
}
fn progress(v: f32) -> Result<()> {
    if CANCEL.load(Relaxed) {
        return Err("Export cancelled".into());
    }
    let v = (PART.load(Relaxed) as f32 + v) / PARTS.load(Relaxed) as f32;
    // Exactly 1 means that every file is mixed.
    PROGRESS.store(v.min(0.999).to_bits(), Relaxed);
    Ok(())
}
pub fn done() -> f32 {
    if PART.load(Relaxed) >= PARTS.load(Relaxed) {
        return 1.;
    }
    f32::from_bits(PROGRESS.load(Relaxed)).clamp(0., 1.)
}
// Takes the effects off, for someone who mixes elsewhere. Volume, pan and instruments stay.
pub fn dry(p: &mut Project, tracks: bool, master: bool) {
    if tracks {
        p.tracks.iter_mut().for_each(|t| t.bypass = true);
    }
    p.bus.bypass |= master;
}
// Tracks that get a file of their own: the soloed ones, or all.
pub fn chosen(p: &Project) -> Vec<usize> {
    let solo = p.tracks.iter().any(|t| t.solo);
    (0..p.tracks.len()).filter(|&i| !solo || p.tracks[i].solo).collect()
}
// One WAV for each track beside the mix.
pub fn stems(
    mut p: Project,
    path: &Path,
    hz: u32,
    bits: u16,
    mono: bool,
    tail: bool,
    zone: Option<(f32, f32)>,
) -> Result<()> {
    for i in chosen(&p) {
        for (j, t) in p.tracks.iter_mut().enumerate() {
            t.solo = i == j;
            t.mute = false
        }
        let file = path.with_extension(format!("{:02}.wav", i + 1));
        match section(&p, &file, hz, bits, mono, false, tail, zone) {
            // An empty track has no file, and the others still get theirs.
            Err(e) if e.starts_with("Silent mix") => {
                PART.fetch_add(1, Relaxed);
            }
            other => {
                other?;
            }
        }
    }
    Ok(())
}
#[cfg(test)]
pub fn export(
    p: &Project,
    path: &Path,
    hz: u32,
    bits: u16,
    mono: bool,
    normalize: bool,
    tail: bool,
) -> Result<String> {
    section(p, path, hz, bits, mono, normalize, tail, None)
}
pub fn section(
    p: &Project,
    path: &Path,
    hz: u32,
    bits: u16,
    mono: bool,
    normalize: bool,
    tail: bool,
    zone: Option<(f32, f32)>,
) -> Result<String> {
    let tmp = path.with_extension(format!("{}.wav.part", std::process::id()));
    let file = std::fs::File::create_new(&tmp)
        .map_err(|e| format!("Cannot reserve {}: {e}", tmp.display()))?;
    let result = write_mix(p, file, hz, bits, mono, normalize, tail, zone);
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
        return result;
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let alt = path.with_extension(format!(
            "mix-{}.wav",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis()
        ));
        std::fs::rename(&tmp, &alt)
            .map_err(|other| format!("{e} / {other} · {}", tmp.display()))?;
        PART.fetch_add(1, Relaxed);
        return Ok(format!("Destination busy. Mix saved to {}", alt.display()));
    }
    PART.fetch_add(1, Relaxed);
    Ok(format!("{}   {}", path.display(), result?))
}
fn write_mix(
    p: &Project,
    file: std::fs::File,
    hz: u32,
    bits: u16,
    mono: bool,
    normalize: bool,
    tail: bool,
    zone: Option<(f32, f32)>,
) -> Result<String> {
    if !matches!(bits, 16 | 24 | 32) || !(8000..=384000).contains(&hz) {
        return Err("Unsupported WAV depth or sample rate".into());
    }
    let mut e = Engine::new(&p.offline_told(hz, false, &|_| progress(0.))?, hz);
    let (begin, len) = bounds(e.len, hz, p.bpm, tail, zone)?;
    validate_size(len, bits, mono)?;
    let offset = e.latency as u64 + begin;
    for i in 0..offset {
        if i % 8192 == 0 {
            progress(0.)?;
        }
        e.frame(i, false);
    }

    let mut gain = 1.;
    // Keep the measured pass and write it back. Only very long mixes are rendered twice.
    let mut kept: Vec<Frame> = vec![];
    let keep = normalize && len <= 40_000_000 && kept.try_reserve_exact(len as usize).is_ok();
    let passes = if normalize && !keep { 2 } else { 1 };
    let total = (len * passes).max(1);
    if normalize {
        let mut peak = 0f32;
        for i in offset..len + offset {
            if i % 8192 == 0 {
                progress((i - offset) as f32 / total as f32)?;
            }
            let a = output_frame(e.frame(i, false), mono)?;
            if keep {
                kept.push(a);
            }
            for x in a {
                peak = peak.max(x.abs())
            }
        }
        if peak > 0. {
            gain = 0.99 / peak
        }
        if !keep {
            e = Engine::new(&p.offline(hz)?, hz);
            for i in 0..offset {
                if i % 8192 == 0 {
                    progress(0.5)?;
                }
                e.frame(i, false);
            }
        }
    }
    let mut w = hound::WavWriter::new(
        std::io::BufWriter::new(file),
        hound::WavSpec {
            channels: if mono { 1 } else { 2 },
            sample_rate: hz,
            bits_per_sample: bits,
            sample_format: if bits == 32 {
                hound::SampleFormat::Float
            } else {
                hound::SampleFormat::Int
            },
        },
    )
    .map_err(err)?;
    let mut peak = 0f32;
    let mut rms = 0f64;
    let mut clips = 0u64;
    for i in offset..len + offset {
        let a = match kept.get((i - offset) as usize) {
            Some(a) => *a,
            None => {
                if i % 8192 == 0 {
                    progress((i - offset + len * (passes - 1)) as f32 / total as f32)?;
                }
                output_frame(e.frame(i, false), mono)?
            }
        };
        for &s in &a[..if mono { 1 } else { 2 }] {
            let x = s * gain;
            if !x.is_finite() {
                return Err("Invalid audio level after normalization".into());
            }
            if x.abs() >= 1. {
                clips += 1
            }
            peak = peak.max(x.abs());
            rms += x as f64 * x as f64;
            match bits {
                16 => w.write_sample((x * 32767.).round() as i16),
                24 => w.write_sample((x.clamp(-1., 1.) * 8388607.).round() as i32),
                _ => w.write_sample(x),
            }
            .map_err(err)?
        }
    }
    w.finalize().map_err(err)?;
    if !peak.is_finite() || peak == 0. {
        return Err("Silent mix. Check clips, mute and solo.".into());
    }
    Ok(format!(
        "Peak {:.1} dBFS   RMS {:.1} dBFS   Clipped samples {clips}",
        20. * peak.log10(),
        10. * (rms / len as f64 / if mono { 1. } else { 2. }).log10()
    ))
}

fn bounds(
    full: u64,
    hz: u32,
    bpm: f32,
    tail: bool,
    zone: Option<(f32, f32)>,
) -> Result<(u64, u64)> {
    let Some((l, r)) = zone else {
        return Ok((0, full + if tail { 3 * hz as u64 } else { 0 }));
    };
    let frame = |x: f32| ((x as f64 * 15. * hz as f64 / bpm as f64).round() as u64).min(full);
    let (a, b) = (frame(l), frame(r));
    if b <= a {
        return Err("Selection outside project".into());
    }
    Ok((a, b - a))
}

fn validate_size(len: u64, bits: u16, mono: bool) -> Result<()> {
    // Keep room for the extended WAVE header within RIFF's 32-bit limit.
    let stride = u64::from(bits / 8) * if mono { 1 } else { 2 };
    if len > (u64::from(u32::MAX) - 68) / stride {
        return Err("Mix exceeds the 4 GiB WAV limit. Export a shorter selection.".into());
    }
    Ok(())
}

fn output_frame(a: Frame, mono: bool) -> Result<Frame> {
    if !a[0].is_finite() || !a[1].is_finite() {
        return Err("Invalid audio sample. Check the mixer and effects.".into());
    }
    Ok(if mono { [a[0] * 0.5 + a[1] * 0.5, 0.] } else { a })
}

#[test]
fn effects_stay_out_of_an_export() {
    use crate::native::Kind;
    let clip = |ceiling: f32| {
        let mut s = Kind::Drive.insert();
        let mut v = Kind::Drive.values(&[]);
        v[0] = ceiling;
        s.data = crate::native::encode(&v);
        s
    };
    let mut p = Project::blank();
    p.tracks = vec![Track::new(Sound::Kick, 0), Track::new(Sound::Keys, 1), Track::new(Sound::Hat, 2)];
    for t in &mut p.tracks[..2] {
        t.used = true;
        t.clips = vec![Clip::new(0., 16., 0)];
        t.patterns[0] = vec![Note::new(0., 60)];
    }
    p.tracks[2].clips.clear();
    let bare = p.clone();
    p.tracks[0].inserts = vec![clip(20.)];
    p.tracks[0].comp = 1.;
    p.bus.inserts = vec![clip(20.)];
    let dir = std::env::temp_dir().join(format!("rustle-dry-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("Song.wav");
    let run = |p: &Project| {
        export(p, &path, 48000, 32, false, false, false).unwrap();
        hound::WavReader::open(&path).unwrap().into_samples::<f32>().map(|x| x.unwrap()).collect::<Vec<_>>()
    };
    let with = |tracks, master| {
        let mut q = p.clone();
        dry(&mut q, tracks, master);
        run(&q)
    };
    let mut only = [bare.clone(), bare.clone()];
    only[0].bus.inserts = p.bus.inserts.clone();
    only[1].tracks = p.tracks.clone();
    let plain = run(&bare);
    assert!(with(true, true) == plain, "nothing is left");
    assert!(with(true, false) == run(&only[0]) && with(true, false) != plain, "only the master's");
    assert!(with(false, true) == run(&only[1]) && with(false, true) != plain, "only the mixer's");
    // Separate files, without one for the empty track.
    let mut q = p.clone();
    dry(&mut q, true, true);
    stems(q.clone(), &path, 48000, 32, false, false, None).unwrap();
    let has = |n: usize| path.with_extension(format!("{n:02}.wav")).exists();
    assert_eq!([has(1), has(2), has(3)], [true, true, false]);
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::create_dir(&dir).unwrap();
    q.tracks[1].solo = true;
    stems(q, &path, 48000, 32, false, false, None).unwrap();
    assert_eq!([has(1), has(2), has(3)], [false, true, false]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn render_limits_and_mono_peak() {
    assert!(validate_size(800_000_000, 24, false).is_err());
    assert!(validate_size(800_000_000, 24, true).is_ok());
    assert_eq!(output_frame([0.8, -0.4], true).unwrap(), [0.2, 0.]);
    assert!(output_frame([f32::NAN, 0.], false).is_err());
}

#[test]
fn preserve_existing_render_on_error() {
    let dir = std::env::temp_dir().join(format!("rustle-reserve-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("fixture.wav");
    let part = path.with_extension(format!("{}.wav.part", std::process::id()));
    std::fs::write(&path, b"original").unwrap();
    std::fs::write(&part, b"busy").unwrap();
    let p = Project::demo();
    assert!(export(&p, &path, 48000, 24, false, false, false).is_err());
    assert_eq!(std::fs::read(&part).unwrap(), b"busy");
    std::fs::remove_file(&part).unwrap();
    assert!(export(&p, &path, 48000, 12, false, false, false).is_err());
    assert!(!part.exists());
    assert_eq!(std::fs::read(&path).unwrap(), b"original");
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
