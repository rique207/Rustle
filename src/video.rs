use super::*;
use egui::*;
use std::{
    io::Read,
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
};
fn command(path: &PathBuf) -> Command {
    let mut c = Command::new(path);
    c.creation_flags(0x08000000)
        .args(["-nostdin", "-loglevel", "error", "-nostats"])
        .stdin(Stdio::null());
    c
}
struct Decoder(Child);
impl Drop for Decoder {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
use std::sync::{
    atomic::{
        AtomicBool, AtomicU64,
        Ordering::{Acquire, Release},
    },
    Arc, Mutex,
};
// Timestamped stereo cache. The output callback never waits for a seek or a decoder.
pub struct Reference {
    slots: Vec<AtomicU64>,
    pub enabled: AtomicBool,
    epoch: AtomicU64,
    head: AtomicU64,
    failed: AtomicBool,
}
impl Reference {
    pub fn new(hz: u32) -> Arc<Self> {
        Arc::new(Self {
            slots: (0..hz * 2).map(|_| AtomicU64::new(0)).collect(),
            enabled: false.into(),
            epoch: 0.into(),
            head: 0.into(),
            failed: false.into(),
        })
    }
    fn tag(&self, pos: u64, epoch: u64) -> u64 {
        (pos.wrapping_add(epoch.wrapping_mul(2654435761))) << 32
    }
    pub fn mix(&self, pos: u64, v: &mut [f32; 2]) {
        if !self.enabled.load(Relaxed) {
            return;
        }
        let tag = self.tag(pos, self.epoch.load(Acquire));
        let word = self.slots[pos as usize % self.slots.len()].load(Relaxed);
        if word >> 32 == tag >> 32 {
            for i in 0..2 {
                v[i] = (v[i] + ((word >> (16 * i)) as i16 as f32) / 32768.).clamp(-1., 1.);
            }
        }
    }
    fn start(self: &Arc<Self>, bin: PathBuf, path: PathBuf, hz: u32) -> Listening {
        let epoch = self.epoch.fetch_add(1, Release) + 1;
        self.failed.store(false, Relaxed);
        let r = self.clone();
        std::thread::spawn(move || {
            let mut decoder: Option<Decoder> = None;
            let mut next = 0;
            let mut first = 0;
            let keep = r.slots.len() as u64 - 4096;
            let mut eof = false;
            let mut buf = [0u8; 8192];
            while r.epoch.load(Acquire) == epoch {
                let pos = r.head.load(Relaxed);
                // Going back a little finds the sound still in the ring.
                if pos < first || pos + keep < next || (!eof && pos > next + hz as u64 / 4) {
                    decoder = None;
                    eof = false;
                }
                if decoder.is_some() && (eof || next > pos + hz as u64) {
                    std::thread::sleep(Duration::from_millis(12));
                    continue;
                }
                if decoder.is_none() {
                    (next, first) = (pos, pos);
                    let child = command(&bin)
                        .args([
                            "-threads",
                            "1",
                            "-ss",
                            &format!("{:.7}", pos as f64 / hz as f64),
                            "-protocol_whitelist",
                            "file,pipe",
                            "-i",
                        ])
                        .arg(&path)
                        .args([
                            "-map",
                            "0:a:0",
                            "-vn",
                            "-sn",
                            "-ac",
                            "2",
                            "-ar",
                            &hz.to_string(),
                            "-f",
                            "s16le",
                            "pipe:1",
                        ])
                        .stdout(Stdio::piped())
                        .stderr(Stdio::null())
                        .spawn();
                    let Ok(child) = child else {
                        r.failed.store(true, Relaxed);
                        break;
                    };
                    decoder = Some(Decoder(child));
                }
                let child = &mut decoder.as_mut().unwrap().0;
                let out = child.stdout.as_mut().unwrap();
                let mut n = 0;
                while n < buf.len() {
                    match out.read(&mut buf[n..]) {
                        Ok(0) | Err(_) => break,
                        Ok(count) => n += count,
                    }
                }
                if r.epoch.load(Acquire) != epoch {
                    break;
                }
                for frame in buf[..n].chunks_exact(4) {
                    let word = u32::from_le_bytes(frame.try_into().unwrap()) as u64;
                    r.slots[next as usize % r.slots.len()]
                        .store(r.tag(next, epoch) | word, Relaxed);
                    next += 1;
                }
                if n < buf.len() {
                    eof = true;
                    if !child.wait().is_ok_and(|s| s.success()) {
                        r.failed.store(true, Relaxed);
                        break;
                    }
                }
            }
        });
        Listening(self.clone())
    }
}
struct Listening(Arc<Reference>);
impl Drop for Listening {
    fn drop(&mut self) {
        self.0.enabled.store(false, Relaxed);
        self.0.epoch.fetch_add(1, Release);
    }
}
// What FFmpeg says about a frame. Filter 0 sees the source, the later one what arrives here.
struct Stamp {
    source: bool,
    micros: u64,
    size: [usize; 2],
    sar: f32,
}
fn stamp(line: &str) -> Option<Stamp> {
    if !line.contains("showinfo") {
        return None;
    }
    let field = |key: &str| line.split_once(key)?.1.split_whitespace().next();
    let pts = field(" pts_time:")?.parse::<f64>().ok()?;
    let (w, h) = field(" s:")?.split_once('x')?;
    let size = [w.parse().ok()?, h.parse().ok()?];
    let sar = field(" sar:")
        .and_then(|v| v.split_once('/'))
        .and_then(|(a, b)| Some(a.parse::<f32>().ok()? / b.parse::<f32>().ok()?))
        .filter(|n| n.is_finite() && *n > 0.)
        .unwrap_or(1.);
    Some(Stamp {
        source: line.contains("showinfo_0"),
        micros: (pts.max(0.) * 1e6).round() as u64,
        size,
        sar,
    })
}
#[derive(Clone)]
struct Still {
    at: u64,
    image: Arc<ColorImage>,
    sar: f32,
}
impl Still {
    fn bytes(&self) -> usize {
        self.image.pixels.len() * 4
    }
}
// FFmpeg at work: pictures arrive on one pipe, their times on the other.
struct Reel {
    decoder: Decoder,
    times: Receiver<Stamp>,
    start: u64,
    native: Option<[usize; 2]>,
}
enum Step {
    Frame(Still),
    Wait,
    End,
}
impl Reel {
    fn open(bin: &PathBuf, before: &[&str], file: &PathBuf, filter: &str, start: u64, calm: bool) -> Result<Self> {
        use std::io::BufRead;
        let mut c = command(bin);
        if calm {
            // CREATE_NO_WINDOW and BELOW_NORMAL_PRIORITY_CLASS
            c.creation_flags(0x08004000);
        }
        let mut child = c
            .args(["-hide_banner", "-loglevel", "info"])
            .args(before)
            .args(["-ss", &format!("{:.6}", start as f64 / 1e6), "-protocol_whitelist", "file,pipe", "-i"])
            .arg(file)
            .args(["-map", "0:v:0", "-an", "-sn", "-vf", filter, "-fps_mode", "passthrough"])
            .args(["-pix_fmt", "rgba", "-threads", "1", "-f", "rawvideo", "-flush_packets", "1", "pipe:1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(err)?;
        let stderr = child.stderr.take().unwrap();
        let (tx, times) = channel();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(stderr).split(b'\n').map_while(|r| r.ok()) {
                if let Some(meta) = stamp(&String::from_utf8_lossy(&line)) {
                    if tx.send(meta).is_err() {
                        break;
                    }
                }
            }
        });
        Ok(Self { decoder: Decoder(child), times, start, native: None })
    }
    // The next picture, or `Wait` when there is none yet.
    fn next(&mut self, patience: Duration) -> Result<Step> {
        let info = loop {
            match self.times.recv_timeout(patience) {
                Ok(m) if m.source => self.native = Some(m.size),
                Ok(m) => break m,
                Err(RecvTimeoutError::Disconnected) => return Ok(Step::End),
                Err(_) => return Ok(Step::Wait),
            }
        };
        let [w, h] = info.size;
        let count = w.checked_mul(h).filter(|&n| n > 0 && n <= 8192 * 4320).ok_or("Unsupported video dimensions")?;
        let mut pixels = vec![Color32::BLACK; count];
        // Color32 is four bytes in the order that FFmpeg writes. Every picture is opaque.
        let bytes = unsafe { std::slice::from_raw_parts_mut(pixels.as_mut_ptr().cast::<u8>(), count * 4) };
        self.decoder.0.stdout.as_mut().unwrap().read_exact(bytes).map_err(err)?;
        let image = Arc::new(ColorImage { size: info.size, pixels });
        Ok(Step::Frame(Still { at: self.start + info.micros, image, sar: info.sar }))
    }
}
const SECOND: u64 = 1_000_000;
// Pictures behind the playhead are kept as long as there is room, and one second waits ahead,
// so that playing starts at once and small steps back need no decoder.
const ROOM: usize = 256 << 20;
const AHEAD: u64 = SECOND;
#[derive(Default)]
struct Shelf {
    target: u64,
    // Pixels across that the window can show.
    width: usize,
    quit: bool,
    // Everything from here on is on the shelf or still to come.
    start: u64,
    frames: std::collections::VecDeque<Still>,
    end: bool,
    // Small pictures of the whole video, for the moment before the exact one is there.
    posters: Vec<Still>,
    native: Option<[usize; 2]>,
    error: String,
}
impl Shelf {
    fn covers(&self, t: u64) -> bool {
        let last = self.frames.back().map_or(self.start, |f| f.at);
        // After the last picture of the file it stays on the screen.
        t + 50 >= self.start && (self.end || t <= last + AHEAD)
    }
    // The picture that is on at this time, when it is certain that no later one is.
    fn exact(&self, t: u64) -> Option<&Still> {
        let k = self.frames.partition_point(|f| f.at <= t + 50);
        let sure = k < self.frames.len() || self.end;
        // The first picture may come a little after the place that was asked for.
        self.frames.get(k.saturating_sub(1)).filter(|_| sure && t + 50 >= self.start)
    }
    fn near(&self, t: u64) -> Option<&Still> {
        let k = self.posters.partition_point(|f| f.at <= t);
        let (a, b) = (k.checked_sub(1).and_then(|k| self.posters.get(k)), self.posters.get(k));
        [a, b].into_iter().flatten().min_by_key(|f| f.at.abs_diff(t))
    }
    fn full(&self) -> bool {
        let size: usize = self.frames.iter().map(|f| f.bytes()).sum();
        self.frames.back().is_some_and(|f| f.at > self.target + AHEAD)
            || size > ROOM && self.frames.get(1).is_some_and(|f| f.at > self.target)
    }
    fn keep(&mut self, f: Still) {
        self.frames.push_back(f);
        let mut size: usize = self.frames.iter().map(|f| f.bytes()).sum();
        while size > ROOM && self.frames.get(1).is_some_and(|f| f.at <= self.target) {
            size -= self.frames.pop_front().unwrap().bytes();
            self.start = self.frames[0].at;
        }
    }
}
type Shared = Arc<(Mutex<Shelf>, std::sync::Condvar)>;
fn decode(shared: Shared, bin: PathBuf, file: PathBuf, wake: Context) {
    let (shelf, bell) = &*shared;
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(2, 6).to_string();
    let mut reel: Option<Reel> = None;
    let (mut width, mut born) = (0, Instant::now());
    loop {
        let mut s = shelf.lock().unwrap();
        if s.quit {
            return;
        }
        // While somebody drags the playhead, a decoder gets the time to show something.
        let fresh = s.frames.is_empty() && born.elapsed() < Duration::from_millis(180);
        if s.width != width || !s.covers(s.target) && !(fresh && reel.is_some()) {
            // Half a second earlier, for the way back.
            let start = s.target.saturating_sub(SECOND / 2);
            width = s.width;
            s.frames.clear();
            (s.start, s.end) = (start, false);
            s.error.clear();
            drop(s);
            drop(reel.take());
            born = Instant::now();
            let filter = format!("showinfo=checksum=0,scale=w='min(iw,{width})':h=-2:flags=bilinear,showinfo=checksum=0");
            match Reel::open(&bin, &["-threads", &threads], &file, &filter, start, false) {
                Ok(r) => reel = Some(r),
                Err(e) => {
                    let mut s = shelf.lock().unwrap();
                    (s.error, s.end) = (e, true);
                }
            }
            continue;
        }
        if reel.is_none() || s.end || s.full() {
            drop(bell.wait_timeout(s, Duration::from_millis(250)).unwrap());
            continue;
        }
        drop(s);
        let step = reel.as_mut().unwrap().next(Duration::from_millis(15));
        let mut s = shelf.lock().unwrap();
        match step {
            Ok(Step::Frame(f)) => {
                s.native = reel.as_ref().and_then(|r| r.native).or(s.native);
                let waited = s.exact(s.target).is_none();
                s.keep(f);
                if waited && s.exact(s.target).is_some() {
                    wake.request_repaint();
                }
            }
            Ok(Step::Wait) if born.elapsed().as_secs() < 8 || !s.frames.is_empty() => {}
            other => {
                if let Err(e) = other {
                    s.error = e;
                } else if s.frames.is_empty() {
                    s.error = "No video frame at this position".into();
                }
                s.end = true;
                wake.request_repaint();
            }
        }
    }
}
// One small picture for each second at most, from the frames that stand on their own.
fn posters(shared: Shared, bin: PathBuf, file: PathBuf) {
    let filter = "select='isnan(prev_selected_t)+gte(t-prev_selected_t,1)',scale=320:-2:flags=bilinear,showinfo=checksum=0";
    let Ok(mut reel) = Reel::open(&bin, &["-threads", "1", "-skip_frame", "nokey"], &file, filter, 0, true) else {
        return;
    };
    loop {
        let step = reel.next(Duration::from_millis(100));
        let mut s = shared.0.lock().unwrap();
        if s.quit || s.posters.len() >= 400 {
            return;
        }
        match step {
            Ok(Step::Frame(f)) => s.posters.push(f),
            Ok(Step::Wait) => {}
            _ => return,
        }
    }
}
pub struct Screen {
    pub file: PathBuf,
    pub mux: bool,
    bin: PathBuf,
    muted: bool,
    listening: Option<Listening>,
    shared: Shared,
    started: bool,
    // The window is being resized. Its size counts once it rests.
    want: (usize, Instant),
    shown: Option<(u64, usize)>,
    sar: f32,
    texture: Option<TextureHandle>,
}
impl Drop for Screen {
    fn drop(&mut self) {
        self.shared.0.lock().unwrap().quit = true;
        self.shared.1.notify_all();
    }
}
impl Screen {
    pub fn open(bin: PathBuf, file: PathBuf) -> Self {
        let shelf = Shelf { width: 960, ..Default::default() };
        Self {
            file,
            mux: false,
            bin,
            muted: true,
            listening: None,
            shared: Arc::new((Mutex::new(shelf), Default::default())),
            started: false,
            want: (960, Instant::now()),
            shown: None,
            texture: None,
            sar: 1.,
        }
    }
    // Asks for the picture of a moment and puts the best one there is into the texture.
    fn aim(&mut self, ctx: &Context, target: u64) {
        if !std::mem::replace(&mut self.started, true) {
            let (a, b) = (self.shared.clone(), self.shared.clone());
            let (bin, file, wake) = (self.bin.clone(), self.file.clone(), ctx.clone());
            std::thread::spawn(move || decode(a, bin, file, wake));
            let (bin, file) = (self.bin.clone(), self.file.clone());
            std::thread::spawn(move || posters(b, bin, file));
        }
        let mut s = self.shared.0.lock().unwrap();
        if self.want.0 != s.width && self.want.1.elapsed().as_millis() > 300 {
            s.width = self.want.0;
        }
        s.target = target;
        let still = s.exact(target).or_else(|| s.near(target).filter(|f| {
            // The picture on the screen may be closer than the small one.
            self.shown.is_none_or(|(at, _)| at.abs_diff(target) > f.at.abs_diff(target).max(SECOND / 4))
        }));
        let Some(still) = still.cloned() else {
            drop(s);
            self.shared.1.notify_all();
            return;
        };
        drop(s);
        self.shared.1.notify_all();
        let key = (still.at, still.image.size[0]);
        if self.shown == Some(key) {
            return;
        }
        (self.shown, self.sar) = (Some(key), still.sar);
        if let Some(t) = &mut self.texture {
            t.set(still.image, TextureOptions::LINEAR)
        } else {
            self.texture = Some(ctx.load_texture("monitor", still.image, TextureOptions::LINEAR))
        }
    }
    pub fn show(&mut self, ctx: &Context, time: f32, audio: Option<&Audio>) -> bool {
        if let Some(a) = audio {
            let r = &a.reference;
            r.head.store((time * a.hz as f32) as u64, Relaxed);
            if !self
                .listening
                .as_ref()
                .is_some_and(|l| Arc::ptr_eq(&l.0, r))
            {
                self.listening = None;
                self.listening = Some(r.start(self.bin.clone(), self.file.clone(), a.hz));
            }
        } else {
            self.listening = None;
        }
        self.aim(ctx, (time.max(0.) as f64 * 1e6).round() as u64);
        let (native, error) = {
            let s = self.shared.0.lock().unwrap();
            (s.native, s.error.clone())
        };
        let mut close = false;
        let mut builder = ViewportBuilder::default();
        if let Some(at) = crate::dialogs::middle(ctx, Id::new("monitor"), [896., 539.]) {
            builder = builder.with_position(at);
        }
        ctx.show_viewport_immediate(
            ViewportId::from_hash_of("monitor"),
            builder
                .with_title("Rustle   /   Video")
                .with_always_on_top()
                .with_inner_size([896., 539.]),
            |ctx, _| {
                TopBottomPanel::bottom("reference controls").show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if let Some(Listening(r)) = &self.listening {
                            if r.failed.load(Relaxed) {
                                ui.weak("No readable audio stream");
                            } else {
                                crate::ui::check(ui, &mut self.muted, "Mute video")
                                    .on_hover_text("Monitor only • excluded from export");
                                r.enabled.store(!self.muted, Relaxed);
                            }
                        } else {
                            ui.weak("No audio output");
                        }
                        if let Some([w, h]) = native {
                            ui.separator();
                            ui.label(format!("{w} × {h}"));
                            if ui
                                .small_button("1:1")
                                .on_hover_text("Resize to source pixels")
                                .clicked()
                            {
                                let px = ctx.pixels_per_point();
                                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(
                                    w as f32 * self.sar.max(0.01) / px,
                                    h as f32 / px + ui.max_rect().height() + 5.,
                                )));
                            }
                        }
                        ui.separator();
                        ui.add(
                            Label::new(self.file.file_name().unwrap_or_default().to_string_lossy())
                                .truncate(),
                        );
                    });
                });
                CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(Color32::BLACK))
                    .show(ctx, |ui| {
                        if !error.is_empty() {
                            ui.label(&error);
                        } else if let Some(tex) = &self.texture {
                            let r = ui.max_rect();
                            let mut native = tex.size_vec2();
                            native.x *= self.sar;
                            let size = native * (r.width() / native.x).min(r.height() / native.y);
                            // Decoding more pixels than the window has would only cost time.
                            let px = size.x / self.sar.max(0.01) * ctx.pixels_per_point();
                            let want = ((px / 320.).ceil() as usize).clamp(1, 12) * 320;
                            if want != self.want.0 {
                                self.want = (want, Instant::now());
                            }
                            ui.painter().image(
                                tex.id(),
                                Rect::from_center_size(r.center(), size),
                                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                                Color32::WHITE,
                            );
                        } else {
                            ui.spinner();
                        }
                    });
                close = ctx.input(|i| i.viewport().close_requested());
            },
        );
        close
    }
}
pub const FORMATS: [(&str, &str, &str); 11] = [
    ("WAV", "wav", ""),
    ("MP3", "mp3", "libmp3lame"),
    ("OGG Vorbis", "ogg", "libvorbis"),
    ("FLAC", "flac", "flac"),
    ("AAC", "aac", "aac"),
    ("M4A · AAC", "m4a", "aac"),
    ("Opus", "opus", "libopus"),
    ("AIFF", "aiff", "pcm_s24be"),
    ("Apple Lossless", "m4a", "alac"),
    ("WavPack", "wv", "wavpack"),
    ("MP4 · Video", "mp4", "aac"),
];

pub fn encode(
    bin: &PathBuf,
    wav: &PathBuf,
    dest: &PathBuf,
    src: Option<&PathBuf>,
    kind: usize,
    quality: usize,
) -> Result<String> {
    if kind == 0 || kind >= FORMATS.len() || quality >= 4 {
        return Err("Invalid encoder or quality preset".into());
    }
    if wav == dest || src == Some(dest) {
        return Err("Choose a different file from the input.".into());
    }
    let (_, ext, codec) = FORMATS[kind];
    let tmp = dest.with_extension(format!("{}.partial.{ext}", std::process::id()));
    if tmp.exists() {
        return Err("Temporary output already exists. Choose another filename.".into());
    }
    let mut c = command(bin);
    c.args(["-n", "-xerror", "-abort_on", "empty_output_stream", "-protocol_whitelist", "file,pipe", "-i"])
        .arg(wav);
    if ext == "mp4" {
        let video = src.ok_or("Load a video and clear the loop first")?;
        if video.canonicalize().ok() == dest.canonicalize().ok() {
            return Err("Choose a different file from the source video.".into());
        }
        c.args(["-protocol_whitelist", "file,pipe", "-i"])
            .arg(video)
            .args([
                "-map",
                "1:v:0",
                "-map",
                "0:a:0",
                "-c:v",
                "libx264",
                "-preset",
                "fast",
                "-crf",
                ["28", "23", "19", "16"][quality],
                "-vf",
                "pad=ceil(iw/2)*2:ceil(ih/2)*2",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
            ]);
    } else {
        c.args(["-map", "0:a:0", "-vn"]);
    }
    c.args(["-c:a", codec]);
    match codec {
        "libvorbis" => {
            c.args(["-q:a", ["1", "4", "7", "10"][quality]]);
        }
        "libopus" => {
            c.args([
                "-ar",
                "48000",
                "-b:a",
                ["64k", "112k", "160k", "256k"][quality],
            ]);
        }
        "aac" | "libmp3lame" => {
            c.args(["-b:a", ["96k", "160k", "256k", "320k"][quality]]);
        }
        "flac" => {
            c.args(["-compression_level", ["2", "5", "8", "12"][quality]]);
        }
        _ => {}
    }
    let out = c.arg(&tmp).output().map_err(err)?;
    if !out.status.success() {
        let _ = fs::remove_file(&tmp);
        return Err(String::from_utf8_lossy(&out.stderr)
            .chars()
            .take(360)
            .collect());
    }
    if fs::metadata(&tmp).map_err(err)?.len() == 0 {
        let _ = fs::remove_file(&tmp);
        return Err("Encoder returned an empty file. Original output preserved.".into());
    }
    fs::rename(&tmp, dest).map_err(|e| format!("{e}. Encoded file kept at {}", tmp.display()))?;
    Ok(format!("Saved {}", dest.display()))
}
#[test]
fn reject_invalid_export_options_before_launch() {
    let bin = PathBuf::from("missing-encoder.exe");
    let input = PathBuf::from("input.wav");
    let output = PathBuf::from("output.mp3");
    for (kind, quality) in [(0, 1), (FORMATS.len(), 1), (1, 4)] {
        assert_eq!(
            encode(&bin, &input, &output, None, kind, quality).unwrap_err(),
            "Invalid encoder or quality preset"
        );
    }
    assert!(encode(&bin, &input, &input, None, 1, 0).unwrap_err().contains("different file"));
}

#[test]
#[ignore = "Uses a disposable clip and the local FFmpeg build"]
fn export_formats() {
    let bin = PathBuf::from(std::env::var("RUSTLE_FFMPEG").unwrap());
    let src = PathBuf::from(std::env::var("RUSTLE_MOVIE").unwrap());
    let dir = std::env::temp_dir().join(format!("rustle-codecs-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let wav = dir.join("mix.wav");
    render::section(
        &Project::demo(),
        &wav,
        48000,
        24,
        false,
        false,
        false,
        Some((0., 4.)),
    )
    .unwrap();
    for (i, (label, ext, _)) in FORMATS.iter().enumerate().skip(1) {
        let dest = dir.join(format!("encoded-{i}.{ext}"));
        for quality in 0..4 {
            encode(&bin, &wav, &dest, Some(&src), i, quality)
                .unwrap_or_else(|e| panic!("{label} {quality}: {e}"));
            let out = command(&bin)
                .arg("-i")
                .arg(&dest)
                .args(["-map", "0:a:0", "-t", "0.1", "-f", "null", "-"])
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{label} {}",
                String::from_utf8_lossy(&out.stderr)
            );
            if *ext == "mp4" {
                assert!(command(&bin)
                    .arg("-i")
                    .arg(&dest)
                    .args(["-map", "0:v:0", "-frames:v", "1", "-f", "null", "-"])
                    .status()
                    .unwrap()
                    .success());
            }
        }
        println!("{label}: 4 presets decoded");
        fs::remove_file(dest).unwrap();
    }
    fs::remove_file(wav).unwrap();
    fs::remove_dir(dir).unwrap();
}
pub fn mux(bin: &PathBuf, src: &PathBuf, wav: &PathBuf) -> Result<String> {
    let dest = wav.with_extension("mix.mkv");
    let result = command(bin)
        .args(["-n", "-protocol_whitelist", "file,pipe", "-i"])
        .arg(src)
        .arg("-i")
        .arg(wav)
        .args([
            "-map", "0:v:0", "-map", "1:a:0", "-c:v", "copy", "-c:a", "copy",
        ])
        .arg(&dest)
        .output()
        .map_err(err)?;
    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr)
            .chars()
            .take(240)
            .collect());
    }
    Ok(format!("Video mix saved to {}", dest.display()))
}

// The clip has 24 frames a second and shows its frame number as a level of gray.
#[test]
#[ignore = "Uses RUSTLE_FFMPEG and a clip made for this test"]
fn every_position_shows_its_own_frame() {
    let bin = PathBuf::from(std::env::var("RUSTLE_FFMPEG").unwrap());
    let file = PathBuf::from(std::env::var("RUSTLE_CLIP").unwrap());
    let ctx = Context::default();
    let mut v = Screen::open(bin, file);
    let _ = ctx.run(Default::default(), |ctx| v.aim(ctx, 0));
    std::thread::sleep(Duration::from_millis(1500));
    assert!(v.shared.0.lock().unwrap().posters.len() > 3);
    // Returns the frame on the screen and how long it took to be exact.
    let mut go = |frame: u64| {
        let t = frame * SECOND / 24 + 3000;
        let from = Instant::now();
        loop {
            v.aim(&ctx, t);
            let s = v.shared.0.lock().unwrap();
            if let Some(f) = s.exact(t) {
                assert_eq!((f.at * 24 + SECOND / 2) / SECOND, frame);
                let mid = f.image.pixels[f.image.pixels.len() / 2].r() as f32;
                assert!((mid - (frame % 200) as f32 - 20.).abs() < 6., "{frame} {mid}");
                assert_eq!(v.shown, Some((f.at, f.image.size[0])));
                return from.elapsed().as_millis();
            }
            assert!(from.elapsed().as_secs() < 8 && s.error.is_empty(), "{frame} {}", s.error);
            drop(s);
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    go(0);
    std::thread::sleep(Duration::from_millis(700));
    let play = (0..72).map(|f| { std::thread::sleep(Duration::from_millis(30)); go(f) }).max();
    let back = (45..70).rev().map(&mut go).max();
    let jumps: Vec<_> = [400, 130, 300, 900, 20, 610].into_iter().map(&mut go).collect();
    println!("playing at most {play:?} ms, back {back:?} ms, jumps {jumps:?} ms");
    assert!(play < Some(20) && back < Some(20));
    let last = go(959);
    println!("end {last} ms");
}
#[test]
#[ignore]
fn reference_video() {
    let bin = PathBuf::from(std::env::var("RUSTLE_FFMPEG").unwrap());
    let file = PathBuf::from(std::env::var("RUSTLE_MOVIE").unwrap());
    if std::env::var_os("RUSTLE_TEST_SOUND").is_some() {
        let r = Reference::new(48000);
        let _listen = r.start(bin.clone(), file.clone(), 48000);
        let mut v = [0.; 2];
        r.mix(1010, &mut v);
        assert_eq!(v, [0.; 2]);
        r.enabled.store(true, Relaxed);
        for _ in 0..200 {
            r.mix(1010, &mut v);
            if v[0].abs() > 0.001 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(v[0].abs() > 0.001);
        drop(_listen);
        let mut v = [0.; 2];
        r.mix(1010, &mut v);
        assert_eq!(v, [0.; 2]);
    }
    let audio = file.with_extension(format!("{}.wav", std::process::id()));
    render::section(
        &Project::demo(),
        &audio,
        48000,
        24,
        false,
        false,
        false,
        Some((0., 8.)),
    )
    .unwrap();
    mux(&bin, &file, &audio).unwrap();
    let output = audio.with_extension("mix.mkv");
    assert!(output.metadata().unwrap().len() > 1024);
    let digest = |p: &PathBuf| {
        let result = command(&bin)
            .arg("-i")
            .arg(p)
            .args([
                "-map", "0:v:0", "-c:v", "copy", "-f", "hash", "-hash", "sha256", "pipe:1",
            ])
            .output()
            .unwrap();
        assert!(result.status.success() && !result.stdout.is_empty());
        result.stdout
    };
    assert_eq!(digest(&file), digest(&output));
}

pub fn backend() -> PathBuf {
    home().join("Video").join("ffmpeg-9.0.2.exe")
}
fn valid(file: &PathBuf, expected: &str) -> bool {
    use sha2::{Digest, Sha256};
    let Ok(mut f) = fs::File::open(file) else {
        return false;
    };
    let mut hash = Sha256::new();
    std::io::copy(&mut f, &mut hash).is_ok() && format!("{:X}", hash.finalize()) == expected
}
pub fn prepare() -> Result<PathBuf> {
    const EXE: &str = "3256173F3F8BFFD7DF12227C68ADF68025EDB1832273A9530688A7BB1ED8EDEC";
    let dest = backend();
    if valid(&dest, EXE) {
        return Ok(dest);
    }
    let sys = PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows")?).join("System32");
    let tmp = dest.with_extension(format!("{}.zip", std::process::id()));
    let part = dest.with_extension(format!("{}.part", std::process::id()));
    fs::create_dir_all(dest.parent().unwrap()).map_err(err)?;
    let result = (|| -> Result<()> {
        let status=Command::new(sys.join("curl.exe")).creation_flags(0x08000000).args(["-q","--proto","=https","-fsS","--max-filesize","39000000","--max-time","180","-o"]).arg(&tmp).arg("https://files.pythonhosted.org/packages/d9/07/73b19acba7237928a8199c5526d9370b842bf51db457c4cbe835d7d2b9cd/imageio_ffmpeg-0.8.2-py3-none-win_amd64.whl").status().map_err(err)?;
        if !status.success()
            || !valid(
                &tmp,
                "C5D528E1DAA9C17C71D7A600C31E1A0983CA739A20DD014159B2B7431B0B1EA7",
            )
        {
            return Err(
                "Video support download failed. Check your connection and reopen the video.".into(),
            );
        }
        let out = fs::File::create(&part).map_err(err)?;
        let status = Command::new(sys.join("tar.exe"))
            .creation_flags(0x08000000)
            .arg("-xOf")
            .arg(&tmp)
            .arg("imageio_ffmpeg/binaries/ffmpeg-win-x86_64-v9.0.2.exe")
            .stdout(out)
            .status()
            .map_err(err)?;
        if !status.success() || !valid(&part, EXE) {
            return Err("Could not verify the video decoder.".into());
        }
        fs::rename(&part, &dest).map_err(err)
    })();
    let _ = fs::remove_file(tmp);
    let _ = fs::remove_file(part);
    result?;
    Ok(dest)
}
#[test]
#[ignore]
fn setup_video() {
    assert_eq!(prepare().unwrap(), backend());
    assert_eq!(prepare().unwrap(), backend());
}
