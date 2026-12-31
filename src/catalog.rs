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
    let data = files.join("\n");
    let path = home().join("inventory");
    if fs::read_to_string(&path).ok().as_ref() != Some(&data) {
        let _ = fs::write(path, data);
    }
}
pub fn launch() {
    std::thread::spawn(|| {
        if let Ok(exe) = std::env::current_exe() {
            let _ = Command::new(exe)
                .creation_flags(0x08000000)
                .arg("--scan")
                .status();
        }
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
