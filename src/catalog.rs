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
    for path in shells {
        let Ok(exe) = std::env::current_exe() else {
            break;
        };
        if let Ok(mut child) = Command::new(exe)
            .creation_flags(0x08000000)
            .arg("--classes")
            .arg(&path)
            .spawn()
        {
            let tmp = home().join(format!("classes-{}", child.id()));
            for _ in 0..60 {
                if let Ok(Some(_)) = child.try_wait() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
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
