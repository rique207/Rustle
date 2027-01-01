use crate::update::home;
use std::{fs, os::windows::process::CommandExt, path::Path, process::Command};
pub fn scan() {
    let mut files = vec![];
    fn visit(p: &Path, list: &mut Vec<String>, depth: u8) {
        if depth > 10 {
            return;
        }
        for item in fs::read_dir(p).into_iter().flatten().flatten() {
            let path = item.path();
            let ext = path
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase();
            if matches!(ext.as_str(), "vst3" | "clap" | "dll") {
                list.push(path.display().to_string())
            } else if item.file_type().is_ok_and(|t| t.is_dir()) {
                visit(&path, list, depth + 1)
            }
        }
    }
    for p in [
        r"C:\Program Files\Common Files\VST3",
        r"C:\Program Files\Common Files\CLAP",
        r"C:\Program Files\VstPlugins",
        r"C:\Program Files\Steinberg\VstPlugins",
    ] {
        visit(Path::new(p), &mut files, 0)
    }
    if let Ok(custom) = fs::read_to_string(home().join("folders")) {
        for p in custom.lines() {
            visit(Path::new(p), &mut files, 0)
        }
    }
    let shells = files
        .iter()
        .filter(|x| x.to_lowercase().contains("waveshell") && x.ends_with(".vst3"))
        .cloned()
        .collect::<Vec<_>>();
    // A WaveShell takes its time when it starts for the first time, so all of them are asked
    // at once and none is given up early.
    let asked: Vec<_> = shells
        .iter()
        .filter_map(|path| {
            let exe = std::env::current_exe().ok()?;
            Command::new(exe).creation_flags(0x08000000).arg("--classes").arg(path).spawn().ok()
        })
        .collect();
    let start = std::time::Instant::now();
    for mut child in asked {
        let tmp = home().join(format!("classes-{}", child.id()));
        while matches!(child.try_wait(), Ok(None)) && start.elapsed().as_secs() < 40 {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        if matches!(child.try_wait(), Ok(None)) {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Ok(data) = fs::read_to_string(&tmp) {
            files.extend(data.lines().map(String::from));
            let _ = fs::remove_file(tmp);
        }
    }
    files.sort();
    files.dedup();
    sort_instruments(&files);
    let data = files.join("\n");
    let path = home().join("inventory");
    if fs::read_to_string(&path).ok().as_ref() != Some(&data) {
        let _ = fs::write(path, data);
    }
}
fn stamp(path: &str) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}
// Ask each new plugin, in a process of its own, whether it is an instrument.
fn sort_instruments(files: &[String]) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let file = home().join("instruments");
    let known: std::collections::HashMap<String, String> = fs::read_to_string(&file)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            l.splitn(3, '\t')
                .nth(2)
                .map(|p| (p.to_owned(), l.to_owned()))
        })
        .collect();
    let mut lines = vec![];
    for path in files.iter().filter(|p| {
        let p = p.to_lowercase();
        p.ends_with(".vst3") && !p.contains("waveshell")
    }) {
        let time = stamp(path);
        if let Some(line) = known
            .get(path)
            .filter(|l| l.split('\t').nth(1) == Some(&time.to_string()))
        {
            lines.push(line.clone());
            continue;
        }
        let mut kind = 0;
        if let Ok(mut child) = Command::new(&exe)
            .creation_flags(0x08000000)
            .arg("--kind")
            .arg(path)
            .spawn()
        {
            for _ in 0..200 {
                match child.try_wait() {
                    Ok(None) => std::thread::sleep(std::time::Duration::from_millis(40)),
                    Ok(Some(code)) => {
                        kind = (code.code() == Some(INSTRUMENT)) as u8;
                        break;
                    }
                    Err(_) => break,
                }
            }
            if matches!(child.try_wait(), Ok(None)) {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        lines.push(format!("{kind}\t{time}\t{path}"));
        // Show results while a long first search is still going.
        if kind == 1 {
            let _ = fs::write(&file, lines.join("\n"));
        }
    }
    let _ = fs::write(file, lines.join("\n"));
}
const INSTRUMENT: i32 = 41;
pub fn kind(path: &str) -> i32 {
    let found = vst3_host::discovery::list_plugin_classes(Path::new(path)).is_ok_and(|f| {
        f.classes.iter().any(|c| {
            c.category == "Audio Module Class" && c.sub_categories.iter().any(|s| s == "Instrument")
        })
    });
    if found {
        INSTRUMENT
    } else {
        0
    }
}
// Asks the plugin in a process of its own, so that a faulty one cannot take Rustle down.
pub fn is_instrument(path: &Path) -> bool {
    if instruments().iter().any(|p| p == path) {
        return true;
    }
    #[cfg(test)]
    let exe = std::env::var("RUSTLE_TEST_EXE").map(std::path::PathBuf::from);
    #[cfg(not(test))]
    let exe = std::env::current_exe();
    exe.is_ok_and(|exe| {
        Command::new(exe)
            .creation_flags(0x08000000)
            .arg("--kind")
            .arg(path)
            .status()
            .is_ok_and(|s| s.code() == Some(INSTRUMENT))
    })
}
pub fn instruments() -> Vec<std::path::PathBuf> {
    let mut list: Vec<std::path::PathBuf> = fs::read_to_string(home().join("instruments"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.strip_prefix("1\t")?.split_once('\t'))
        .map(|(_, p)| p.into())
        .collect();
    list.sort_by_cached_key(|p| p.file_stem().unwrap_or_default().to_ascii_lowercase());
    list
}
static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
// The same plug-in on this computer. Plug-ins of Waves live in a file that has the version in
// its name, so they are known by their own number and name instead.
pub fn same(path: &Path, list: &str) -> Option<std::path::PathBuf> {
    let all = || list.lines().map(Path::new);
    if let Some(p) = all().find(|x| *x == path) {
        return Some(p.into());
    }
    let tail = |p: &Path| {
        let (_, id) = crate::host::shell_class(p)?;
        Some((id.to_ascii_lowercase(), p.file_name()?.to_ascii_lowercase()))
    };
    let (id, name) = tail(path)?;
    let waves: Vec<_> = all().filter_map(|p| Some((tail(p)?, p))).collect();
    waves
        .iter()
        .rev()
        .find(|(t, _)| t.0 == id)
        .or_else(|| waves.iter().rev().find(|(t, _)| t.1 == name))
        .map(|(_, p)| p.to_path_buf())
}
// Where a plug-in of a song is on this computer. With `search`, one that was installed after
// the last search is found as well, which takes some seconds and happens once.
pub fn here(path: &Path, search: bool) -> Option<std::path::PathBuf> {
    static AGAIN: std::sync::Mutex<bool> = std::sync::Mutex::new(false);
    let trusted = Path::new(crate::PLUGINS);
    let look = || {
        let found = same(path, &fs::read_to_string(home().join("inventory")).unwrap_or_default())?;
        let binary = crate::host::shell_class(&found).map_or(found.as_path(), |x| x.0);
        let real = binary.starts_with(trusted)
            && binary.canonicalize().is_ok_and(|x| trusted.canonicalize().is_ok_and(|root| x.starts_with(root)));
        real.then_some(found)
    };
    if let Some(p) = look() {
        return Some(p);
    }
    // Only what could be there is worth the wait.
    let waves = crate::host::shell_class(path).is_some();
    if !search || cfg!(test) || !(waves || path.starts_with(trusted) && path.exists()) {
        return None;
    }
    let mut again = AGAIN.lock().ok()?;
    if !*again {
        *again = true;
        let exe = std::env::current_exe().ok()?;
        let _ = Command::new(exe).creation_flags(0x08000000).arg("--scan").status();
    }
    look()
}
#[test]
fn waves_of_another_version() {
    let id = "56535437364353636C612D3736207374";
    let at = |shell: &str, id: &str, n: &str| format!(r"C:\Program Files\Common Files\VST3\Waves\{shell}.vst3\{id}\{n}.vst3");
    let list = [at("WaveShell1-VST3 15.5_x64", id, "NS1 Mono"), r"C:\Program Files\Common Files\VST3\A.vst3".into()].join("\n");
    let find = |p: String| same(Path::new(&p), &list);
    assert_eq!(find(at("WaveShell1-VST3 14.0_x64", id, "NS1 Mono")), Some(at("WaveShell1-VST3 15.5_x64", id, "NS1 Mono").into()));
    assert!(find(at("WaveShell1-VST3 14.0_x64", &id.replace('5', "6"), "ns1 mono")).is_some());
    assert!(find(at("WaveShell1-VST3 14.0_x64", &id.replace('5', "6"), "Other")).is_none());
    assert!(find(r"D:\evil\A.vst3".into()).is_none());
}
pub fn busy() -> bool {
    BUSY.load(std::sync::atomic::Ordering::Relaxed)
}
pub fn launch() {
    use std::sync::atomic::Ordering::Relaxed;
    if BUSY.swap(true, Relaxed) {
        return;
    }
    std::thread::spawn(|| {
        if let Ok(exe) = std::env::current_exe() {
            let _ = Command::new(exe)
                .creation_flags(0x08000000)
                .arg("--scan")
                .status();
        }
        BUSY.store(false, Relaxed);
    });
}

pub fn probe(path: String) {
    let mut files = vec![];
    if let Ok(factory) = vst3_host::discovery::list_plugin_classes(Path::new(&path)) {
        for class in factory
            .classes
            .into_iter()
            .filter(|c| c.category == "Audio Module Class")
        {
            let name = class
                .name
                .replace(['/', char::from(92), char::from(10), char::from(13)], "-");
            files.push(
                Path::new(&path)
                    .join(class.class_id)
                    .join(format!("{name}.vst3"))
                    .display()
                    .to_string(),
            );
        }
    }

    let _ = fs::write(
        home().join(format!("classes-{}", std::process::id())),
        files.join("\n"),
    );
}
