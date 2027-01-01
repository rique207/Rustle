// Plug-ins of other makers. They say what every position of a control means, so a setting
// is found by turning the control until the plug-in shows the wanted value.
use super::reuse::Job;
use super::*;
use crate::host::Control;
use crate::native::tune;

pub type Made = (Job, Vec<u8>);

const KNOWN: [(&str, Job); 15] = [
    ("pro-q 4", Job::Tone),
    ("pro-q 3", Job::Tone),
    ("zl equalizer", Job::Tone),
    ("pro-c 3", Job::Level),
    ("pro-c 2", Job::Level),
    ("kotelnikov", Job::Level),
    ("pro-ds", Job::Sibilance),
    ("pro-l 2", Job::Limit),
    ("ozone 12 maximizer", Job::Limit),
    ("valhallavintageverb", Job::Room),
    ("valhallaroom", Job::Room),
    ("valhallaplate", Job::Room),
    ("pro-r", Job::Room),
    ("valhalladelay", Job::Echo),
    ("auto-tune", Job::Tune),
];
pub fn job(slot: &Insert) -> Option<Job> {
    let name = slot.name.to_lowercase();
    if slot.native().is_some() || slot.live.is_none() {
        return None;
    }
    // The other tools of that family do not correct the pitch.
    if name.contains("auto-tune") && !["pro", "efx", "access", "artist"].iter().any(|w| name.contains(w)) {
        return None;
    }
    KNOWN.iter().find(|k| name.contains(k.0)).map(|k| k.1)
}

struct Panel<'a> {
    plug: &'a mut Control,
    list: Vec<(u32, String, f64, i32)>,
}
// "1.5 kHz", "+3,00 dB" and "2.5 sec" as plain numbers in Hz, dB and ms.
fn number(text: &str) -> Option<f32> {
    let low = text.trim().to_lowercase().replace(',', ".");
    if low.contains("inf") || low.starts_with('∞') {
        return Some(if low.starts_with('-') { -1e6 } else { 1e6 });
    }
    let end = low
        .char_indices()
        .find(|(i, c)| !(c.is_ascii_digit() || *c == '.' || *i == 0 && matches!(c, '-' | '+')))
        .map_or(low.len(), |v| v.0);
    let n: f32 = low[..end].parse().ok()?;
    let unit = low[end..].trim();
    let thousand = unit.starts_with("khz") || unit == "k" || unit == "s" || unit.starts_with("sec");
    Some(if thousand { n * 1000. } else { n })
}
impl Panel<'_> {
    fn find(&self, name: &str) -> Result<(u32, f64, i32)> {
        let all = self.list.iter().find(|p| p.1 == name);
        all.map(|p| (p.0, p.2, p.3)).ok_or_else(|| format!("No control called {name}"))
    }
    fn has(&self, name: &str) -> bool {
        self.find(name).is_ok()
    }
    fn text(&mut self, name: &str) -> Result<String> {
        let (id, now, _) = self.find(name)?;
        self.plug.format_parameter(id, now)
    }
    fn raw(&mut self, name: &str, to: f64) -> Result<()> {
        let (id, _, _) = self.find(name)?;
        self.plug.set_parameter(id, to.clamp(0., 1.))?;
        if let Some(p) = self.list.iter_mut().find(|p| p.0 == id) {
            p.2 = to.clamp(0., 1.);
        }
        Ok(())
    }
    // Some only tell what they are set to, whatever they are asked.
    fn deaf(&mut self, id: u32) -> Result<bool> {
        Ok(self.plug.format_parameter(id, 0.)? == self.plug.format_parameter(id, 1.)?)
    }
    fn dial(&mut self, name: &str, want: f32) -> Result<()> {
        let (id, _, _) = self.find(name)?;
        let live = self.deaf(id)?;
        let mut at = |v: f64| -> Result<f32> {
            if live {
                self.plug.set_parameter(id, v)?;
            }
            let text = self.plug.format_parameter(id, v)?;
            Ok(number(&text).unwrap_or(f32::MAX))
        };
        let (a, b) = (at(0.)?, at(1.)?);
        if a == b {
            return Err(format!("{name} does not tell its values"));
        }
        let (mut lo, mut hi) = (0f64, 1f64);
        for _ in 0..13 {
            let mid = (lo + hi) * 0.5;
            if (at(mid)? < want) == (a < b) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let to = if (at(lo)? - want).abs() < (at(hi)? - want).abs() { lo } else { hi };
        self.raw(name, to)
    }
    // A switch or a list, by what it shows.
    fn pick(&mut self, name: &str, words: &[&str]) -> Result<()> {
        let (id, _, steps) = self.find(name)?;
        let n = if steps > 0 { steps } else { 127 };
        let live = self.deaf(id)?;
        for k in 0..=n {
            let v = k as f64 / n as f64;
            if live {
                self.plug.set_parameter(id, v)?;
            }
            let text = self.plug.format_parameter(id, v)?;
            if words.iter().any(|w| text.trim().eq_ignore_ascii_case(w)) {
                return self.raw(name, v);
            }
        }
        Err(format!("{name} has no {}", words[0]))
    }
}
fn tone(p: &mut Panel, name: &str, v: &[f32]) -> Result<()> {
    let fab = name.contains("pro-q");
    let label = |k: usize, what: &str| if fab { format!("Band {} {what}", k + 1) } else { format!("{what}{k}") };
    let [on, kind, hz, db, q] = if fab {
        ["Used", "Shape", "Frequency", "Gain", "Q"]
    } else {
        ["Filter Status", "Filter Type", "Freq", "Gain", "Q"]
    };
    let count = (0..24).take_while(|k| p.has(&label(*k, on))).count();
    for b in (0..7).filter(|b| eq::active(v, *b)) {
        let c = eq::core(b);
        let shape = v[c] as usize;
        let words: &[&str] = match shape {
            1 => &["Low Shelf"],
            2 => &["High Shelf"],
            3 => &["Low Cut", "High Pass", "LowCut", "HighPass"],
            _ => &["Bell", "Peak"],
        };
        let mut free = None;
        let mut low = None;
        for k in 0..count {
            let state = p.text(&label(k, on))?;
            if matches!(state.trim(), "Unused" | "Off") {
                free = free.or(Some(k));
            } else if shape == 3 {
                let text = p.text(&label(k, kind))?;
                if words.iter().any(|w| text.trim().eq_ignore_ascii_case(w)) {
                    low = Some(k);
                }
            }
        }
        if let Some(k) = low {
            // One low cut is enough: the higher of the two.
            let now = number(&p.text(&label(k, hz))?).unwrap_or(0.);
            if now < v[c + 1] {
                p.dial(&label(k, hz), v[c + 1])?;
            }
            continue;
        }
        let k = free.ok_or("Every band is in use")?;
        if fab {
            p.pick(&label(k, on), &["Used"])?;
            p.pick(&label(k, "Enabled"), &["Enabled"])?;
            p.pick(&label(k, "Stereo Placement"), &["Stereo"])?;
            p.dial(&label(k, "Dynamic Range"), 0.)?;
        } else {
            p.pick(&label(k, on), &["On"])?;
            p.pick(&label(k, "LRMode"), &["Stereo"])?;
        }
        p.pick(&label(k, kind), words)?;
        p.dial(&label(k, hz), v[c + 1])?;
        p.dial(&label(k, db), v[c + 2])?;
        // One is the plain slope there, and 0.7 here.
        p.dial(&label(k, q), v[c + 3] * if fab { std::f32::consts::SQRT_2 } else { 1. })?;
        p.dial(&label(k, if fab { "Slope" } else { "Order" }), 12.)?;
    }
    if v[28] != 0. {
        let out = if fab { "Output Level" } else { "Output Gain" };
        let now = number(&p.text(out)?).unwrap_or(0.);
        p.dial(out, now + v[28])?;
    }
    Ok(())
}
fn turn(p: &mut Panel, name: &str, kind: Kind, v: &[f32]) -> Result<()> {
    match kind {
        Kind::Eq => tone(p, name, v),
        Kind::Compressor | Kind::Opto | Kind::Glue => {
            let [threshold, ratio, attack, release] = match kind {
                Kind::Opto => [-4. - 38. * v[0], 3., 10., 180.],
                Kind::Glue => [v[0], 2., 30., 180.],
                _ => [v[0], v[1], v[2], v[3]],
            };
            p.dial("Threshold", threshold)?;
            p.dial("Ratio", ratio)?;
            p.dial("Attack", attack)?;
            if name.contains("kotelnikov") {
                p.dial("Release RMS", release)?;
                p.dial("Makeup", 0.)?;
            } else {
                p.dial("Release", release)?;
                for (control, to) in [("Auto Threshold", "Off"), ("Auto Gain", "Off")] {
                    if p.has(control) {
                        p.pick(control, &[to])?;
                    }
                }
            }
            Ok(())
        }
        Kind::Deess => {
            p.dial("Threshold", v[1])?;
            p.dial("Range", v[2])
        }
        Kind::Limiter => {
            let ozone = name.contains("maximizer");
            let (input, output) =
                if ozone { ("MAX: Input Gain", "MAX: Output Level") } else { ("Gain", "Output Level") };
            if ozone && p.has("MAX: Link Input Gain and Output Level") {
                p.pick("MAX: Link Input Gain and Output Level", &["Off"])?;
            }
            // Its gain only goes up. Turning down is done behind it.
            p.dial(input, v[0].max(0.))?;
            p.dial(output, v[1] + v[0].min(0.))?;
            if !ozone {
                p.pick("Unity Gain", &["Off"])?;
                p.pick("True Peak Limiting", &["On"])?;
            }
            Ok(())
        }
        Kind::Reverb | Kind::Delay => {
            let mix = if p.has("Mix") { "Mix" } else { "mix" };
            if name.contains("valhalla") {
                p.raw(mix, v[6] as f64)
            } else {
                p.dial(mix, v[6] * 100.)
            }
        }
        Kind::Tune => {
            let (key, scale) =
                if p.has("Auto-Tune Key") { ("Auto-Tune Key", "Auto-Tune Scale") } else { ("Key", "Scale") };
            p.pick(key, &[native::KEYS[v[tune::KEY] as usize % 12]])?;
            p.pick(scale, &[if v[tune::SCALE] == 2. { "Minor" } else { "Major" }])
        }
        _ => Err("Not supported".into()),
    }
}
// A space or an echo that nobody chose yet also gets its size. One of the user keeps it.
fn furnish(p: &mut Panel, kind: Kind, v: &[f32]) -> Result<()> {
    match kind {
        Kind::Reverb => {
            for (names, to) in [
                (["Decay", "decay"], v[1] * 1000.),
                (["PreDelay", "predelay"], v[2]),
                (["LowCut", "lowcut"], v[4]),
                (["HighCut", "highcut"], v[13]),
            ] {
                if let Some(name) = names.into_iter().find(|n| p.has(n)) {
                    p.dial(name, to)?;
                }
            }
            Ok(())
        }
        Kind::Delay if p.has("DelayLSync") => {
            for side in ["L", "R"] {
                p.pick(&format!("Delay{side}Sync"), &["Note", "Straight", "Sync"])?;
                p.pick(&format!("Delay{side}Note"), &["1/4"])?;
            }
            p.dial("Feedback", v[1] * 100.)?;
            p.dial("LowCut", v[3])?;
            p.dial("HighCut", v[4])
        }
        _ => Ok(()),
    }
}
// Turns the controls of a plug-in that only this run uses, and returns its new settings.
fn work(slot: &Insert, new: &Insert, fresh: bool) -> Result<Vec<u8>> {
    let live = slot.live.as_ref().ok_or("Not loaded")?;
    let kind = new.native().ok_or("Not supported")?;
    let name = slot.name.to_lowercase();
    {
        let mut plug = live.control.lock().map_err(|_| "The plug-in stopped")?;
        plug.load_state(&slot.data)?;
        let list = plug.get_parameters()?.into_iter().map(|p| (p.id, p.name, p.value, p.step_count)).collect();
        let (mut panel, v) = (Panel { plug: &mut plug, list }, kind.values(&new.data));
        turn(&mut panel, &name, kind, &v)?;
        if fresh {
            furnish(&mut panel, kind, &v)?;
        }
    }
    // The sound part hears about the change with the next block.
    let mut quiet = vst3_host::AudioBuffers::new(2, 2, N, 48000.);
    for _ in 0..3 {
        live.audio.lock().map_err(|_| "The plug-in stopped")?.process_audio(&mut quiet)?;
    }
    let mut plug = live.control.lock().map_err(|_| "The plug-in stopped")?;
    crate::host::snapshot(&mut plug, &slot.path)
}
fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}
fn unhex(text: &str) -> Option<Vec<u8>> {
    (0..text.len() / 2).map(|i| u8::from_str_radix(text.get(i * 2..i * 2 + 2)?, 16).ok()).collect()
}
// `made` holds the settings that a run already found. Without it they are found now.
pub fn adopt(slot: &mut Insert, new: &Insert, made: Option<&[Made]>) -> bool {
    let plain = new.native() == Some(Kind::Eq) && new.data == Kind::Eq.insert().data;
    let data = match made {
        _ if plain => Some(slot.data.clone()),
        Some(made) => made.iter().find(|m| Some(m.0) == job(slot)).map(|m| m.1.clone()),
        None => work(slot, new, false).inspect_err(|e| log(&slot.name, e)).ok(),
    };
    let Some(data) = data else { return false };
    slot.vendor = format!(
        "{}{DOT}state {} {} {} {}{DOT}maker {}",
        new.vendor,
        reuse::print(&data),
        slot.enabled as u8,
        slot.wet,
        hex(&slot.data),
        slot.vendor
    );
    slot.data = data;
    (slot.enabled, slot.wet) = (true, 1.);
    true
}
pub fn take_back(s: &mut Insert) -> bool {
    let vendor = s.vendor.clone();
    let word = |name: &str| vendor.split(DOT).find_map(|w| w.strip_prefix(name));
    let (Some(state), Some(maker)) = (word("state "), word("maker ")) else {
        return false;
    };
    s.vendor = maker.into();
    let words: Vec<&str> = state.split(' ').collect();
    if let [sum, on, wet, old] = words[..] {
        if sum.parse() == Ok(reuse::print(&s.data)) {
            if let Some(old) = unhex(old) {
                s.data = old;
            }
            s.enabled = s.enabled && on != "0";
            s.wet = wet.parse().unwrap_or(1.);
        }
    }
    true
}
pub fn made(slots: &[Insert]) -> Vec<Made> {
    let own = |s: &&Insert| s.native().is_none() && (ours(s, MIX) || ours(s, MASTER));
    slots.iter().filter(own).filter_map(|s| Some((job(s)?, s.data.clone()))).collect()
}
// Running plug-ins do not notice that the song around them changed.
pub fn tell(old: &Project, new: &Project) {
    let all = |p: &Project| -> Vec<Insert> {
        let tracks = p.tracks.iter().chain([&p.bus]).flat_map(|t| &t.inserts);
        tracks.filter(|s| s.live.is_some()).cloned().collect()
    };
    let before = all(old);
    for s in all(new) {
        let live = s.live.as_ref().unwrap();
        let same = |o: &&Insert| o.live.as_ref().is_some_and(|l| Arc::ptr_eq(l, live));
        if before.iter().find(same).is_some_and(|o| o.vendor != s.vendor) {
            if let Ok(mut plug) = live.control.lock() {
                let _ = plug.load_state(&s.data);
            }
        }
    }
}
// Also those that are switched off get a copy of their own, so that none of the user's is
// touched in the background.
pub fn wake(p: &mut Project) -> Vec<(usize, usize)> {
    let mut off = vec![];
    for i in 0..=p.tracks.len() {
        let Some(t) = p.channel_mut(if i == p.tracks.len() { usize::MAX } else { i }) else { continue };
        for (k, s) in t.inserts.iter_mut().enumerate() {
            if !s.enabled && job(s).is_some() {
                s.enabled = true;
                off.push((i, k));
            }
        }
    }
    off
}

// Plug-ins that are on this computer and do the work of a built-in effect come first.
#[derive(Clone, PartialEq, Debug)]
pub enum Spot {
    Track(usize),
    // One of the shared spaces, by its number.
    Space(String),
    Bus,
}
#[derive(Clone)]
pub struct Swap {
    pub spot: Spot,
    pub kind: Kind,
    pub slot: Insert,
}
// Each one is a program of its own, so there is an end to it.
const MOST: usize = 24;
pub fn installed() -> Vec<std::path::PathBuf> {
    let list = std::fs::read_to_string(crate::update::home().join("inventory")).unwrap_or_default();
    list.lines().filter(|l| l.to_lowercase().ends_with(".vst3")).map(Into::into).collect()
}
fn best(list: &[std::path::PathBuf], want: Job) -> Option<&std::path::PathBuf> {
    let name = |p: &std::path::Path| p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    let words: Vec<&str> = match want {
        Job::Tune => vec!["auto-tune pro", "auto-tune artist", "auto-tune access", "auto-tune efx"],
        _ => KNOWN.iter().filter(|k| k.1 == want).map(|k| k.0).collect(),
    };
    words.iter().find_map(|w| list.iter().find(|p| name(p).contains(w) && p.exists()))
}
// An effect that the run added by itself, and not one of the user that it only set up.
fn added(s: &Insert) -> Option<(Kind, Job)> {
    let kind = s.native()?;
    let own = (ours(s, MIX) || ours(s, MASTER)) && !s.vendor.contains(&format!("{DOT}was "));
    let plain = kind == Kind::Eq && s.data == Kind::Eq.insert().data;
    let known = !matches!(kind, Kind::Fet | Kind::Multi) && !follows(s) && !plain;
    (own && known).then(|| reuse::job(kind).map(|j| (kind, j)))?
}
fn several<A: Sync, B: Send>(list: &[A], work: impl Fn(&A) -> Option<B> + Sync) -> Vec<B> {
    let work = &work;
    list.chunks(4)
        .flat_map(|few| {
            std::thread::scope(|s| {
                let jobs: Vec<_> = few.iter().map(|a| s.spawn(move || work(a))).collect();
                jobs.into_iter().filter_map(|j| j.join().ok().flatten()).collect::<Vec<_>>()
            })
        })
        .collect()
}
// Loads what can take over from the effects that were just added to this song.
pub fn gather(p: &Project, list: &[std::path::PathBuf], hz: u32, run: &super::Job) -> Result<Vec<Swap>> {
    let mut wants = vec![];
    let tracks = p.tracks.iter().enumerate().map(|(i, t)| (Spot::Track(i), t));
    for (spot, t) in tracks.chain([(Spot::Bus, &p.bus)]) {
        for s in &t.inserts {
            let Some((kind, want)) = added(s) else { continue };
            let spot = remark(s, "return").map_or(spot.clone(), |k| Spot::Space(k.into()));
            if let Some(path) = best(list, want) {
                wants.push((spot, kind, want, path.clone(), s.clone()));
            }
        }
    }
    let order = [Job::Limit, Job::Room, Job::Echo, Job::Tune, Job::Tone, Job::Level, Job::Sibilance];
    wants.sort_by_key(|w| order.iter().position(|j| *j == w.2));
    wants.truncate(MOST);
    let out = several(&wants, |(spot, kind, _, path, new)| {
        run.at(f32::from_bits(run.done.load(Relaxed))).ok()?;
        let mut slot = Insert::load(path, hz, &[]).inspect_err(|e| log(&path.display().to_string(), e)).ok()?;
        slot.data = work(&slot, new, true).inspect_err(|e| log(&slot.name, e)).ok()?;
        Some(Swap { spot: spot.clone(), kind: *kind, slot })
    });
    run.at(f32::from_bits(run.done.load(Relaxed)))?;
    Ok(out)
}
impl Swap {
    // New settings for the same job.
    pub fn set(&mut self, new: &Insert) -> Result<()> {
        self.slot.data = work(&self.slot, new, true)?;
        Ok(())
    }
}
// Copies for the song itself, which have not heard anything yet.
pub fn renew(list: &[Swap], hz: u32) -> Vec<Swap> {
    several(list, |s| {
        let slot = Insert::load(&s.slot.path, hz, &s.slot.data).inspect_err(|e| log(&s.slot.name, e)).ok()?;
        Some(Swap { slot, ..s.clone() })
    })
}
pub fn swap(p: &mut Project, list: &[Swap]) {
    for s in list {
        let t = match &s.spot {
            Spot::Track(i) => p.tracks.get_mut(*i),
            Spot::Space(k) => p
                .tracks
                .iter_mut()
                .find(|t| t.clips.is_empty() && t.inserts.iter().any(|x| remark(x, "return") == Some(k))),
            Spot::Bus => Some(&mut p.bus),
        };
        let Some(t) = t else { continue };
        if let Some(x) = t.inserts.iter_mut().find(|x| added(x).is_some_and(|a| a.0 == s.kind)) {
            let vendor = format!("{}{DOT}by {}", x.vendor, s.slot.vendor);
            *x = Insert { vendor, ..s.slot.clone() };
        }
    }
}
pub fn named(list: &[Swap], spot: &Spot) -> String {
    let all: Vec<&str> = list.iter().filter(|s| s.spot == *spot).map(|s| s.slot.name.as_str()).collect();
    all.join(" and ")
}
fn log(_name: &str, _error: &str) {
    #[cfg(test)]
    println!("{_name}: {_error}");
}
