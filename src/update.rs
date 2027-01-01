use crate::project::{err, Result};
use ed25519_dalek::{Signature, VerifyingKey};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use std::{fs, os::windows::process::CommandExt, path::PathBuf, process::Command};
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub fn home() -> PathBuf {
    // Builds that take pictures must never touch the settings and autosaves of a real user.
    if cfg!(feature = "png") {
        return std::env::temp_dir().join("RustlePictures");
    }
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(if VERSION.contains('-') { "RustlePreview" } else { "Rustle" })
}
// The download that is running: its version, and thousandths of it that have arrived.
pub static COMING: Mutex<Option<String>> = Mutex::new(None);
pub static ARRIVED: AtomicU32 = AtomicU32::new(0);
// Release notes of the installed version, once GitHub was asked.
pub static NOTES: Mutex<String> = Mutex::new(String::new());
// Fetches a large file and tells how far it is.
fn fetch(url: &str, size: u64) -> Result<Vec<u8>> {
    let part = home().join(format!("Setup-{}.part", std::process::id()));
    // A slow connection may take its time, as long as something arrives.
    let mut job = curl(url)?
        .args(["--max-time", "3600", "--speed-limit", "500", "--speed-time", "40", "-o"])
        .arg(&part)
        .spawn()
        .map_err(err)?;
    let end = loop {
        if let Some(end) = job.try_wait().map_err(err)? {
            break end;
        }
        let have = fs::metadata(&part).map_or(0, |m| m.len());
        ARRIVED.store((have * 1000 / size.max(1)).min(1000) as u32, Relaxed);
        std::thread::sleep(std::time::Duration::from_millis(80));
    };
    let data = fs::read(&part);
    let _ = fs::remove_file(&part);
    if !end.success() {
        return Err("The download did not finish. Try again.".into());
    }
    data.map_err(err)
}
fn get(url: &str) -> Result<Vec<u8>> {
    let o = curl(url)?.output().map_err(err)?;
    if o.status.success() {
        Ok(o.stdout)
    } else {
        Err("GitHub unavailable or release missing".into())
    }
}
fn curl(url: &str) -> Result<Command> {
    let curl =
        PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows")?).join("System32/curl.exe");
    let mut c = Command::new(curl);
    c.creation_flags(0x08000000).args([
        "-q",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "-fsSL",
        "--max-filesize",
        "64000000",
        "--max-time",
        "120",
        url,
    ]);
    Ok(c)
}
fn parts(s: &str) -> Option<[u32; 3]> {
    if !s.bytes().all(|c| c.is_ascii_digit() || c == b'.') {
        return None;
    }
    s.split('.')
        .map(|x| x.parse().ok())
        .collect::<Option<Vec<_>>>()?
        .try_into()
        .ok()
}
pub fn verify(version: &str, data: &[u8], sig: &[u8]) -> Result<()> {
    let key = VerifyingKey::from_bytes(include_bytes!("../public.der")[12..].try_into().unwrap())
        .map_err(err)?;
    let msg = [version.as_bytes(), b"\n", data].concat();
    key.verify_strict(&msg, &Signature::from_slice(sig).map_err(err)?)
        .map_err(|_| "Signature rejected".into())
}
// A verified installer: version, file and release notes.
pub type Ready = (String, PathBuf, String);
pub fn check() -> Result<Option<Ready>> {
    // Keep preview installations separate. Stable installers target the main profile.
    if VERSION.contains('-'){return Ok(None)}
    check_from(VERSION)
}
// Installers that Rustle fetched for versions that are here by now.
fn tidy(dir: &std::path::Path, current: &str) {
    for f in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        let version = name.strip_prefix("Setup-").and_then(|n| n.strip_suffix(".exe").or(n.strip_suffix(".sig"))).and_then(parts);
        if version.is_some_and(|v| Some(v) <= parts(current)) {
            let _ = fs::remove_file(f.path());
        }
    }
}
fn check_from(current: &str) -> Result<Option<Ready>> {
    let json: serde_json::Value = serde_json::from_slice(&get(
        "https://api.github.com/repos/rique207/Rustle/releases/latest",
    )?)
    .map_err(err)?;
    let version = json["tag_name"]
        .as_str()
        .and_then(|s| s.strip_prefix('v'))
        .ok_or("Invalid tag")?;
    if parts(version) == parts(current) {
        *NOTES.lock().unwrap() = json["body"].as_str().unwrap_or_default().to_owned();
    }
    if parts(version).ok_or("Invalid version")? <= parts(current).unwrap() {
        tidy(&home(), current);
        return Ok(None);
    }
    let url = format!(
        "https://github.com/rique207/Rustle/releases/download/v{version}/Rustle-Setup-x64.exe"
    );
    let sig = get(&format!("{url}.sig"))?;
    let size = json["assets"].as_array().into_iter().flatten().find(|a| a["name"] == "Rustle-Setup-x64.exe");
    ARRIVED.store(0, Relaxed);
    *COMING.lock().unwrap() = Some(version.into());
    let data = fetch(&url, size.and_then(|a| a["size"].as_u64()).unwrap_or(20_000_000));
    *COMING.lock().unwrap() = None;
    let data = data?;
    verify(version, &data, &sig)?;
    let path = home().join(format!("Setup-{version}.exe"));
    fs::write(&path, data).map_err(err)?;
    fs::write(path.with_extension("sig"), sig).map_err(err)?;
    let notes = json["body"].as_str().unwrap_or_default().to_owned();
    Ok(Some((version.into(), path, notes)))
}
pub fn install(v: &str, path: &PathBuf) -> Result<()> {
    verify(
        v,
        &fs::read(path).map_err(err)?,
        &fs::read(path.with_extension("sig")).map_err(err)?,
    )?;
    Command::new(path)
        .args(["/S", "/UPDATE"])
        .spawn()
        .map_err(err)?;
    Ok(())
}
#[test]
fn old_installers_leave() {
    let dir = std::env::temp_dir().join(format!("rustle-setups-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let all = ["Setup-1.2.0.exe", "Setup-1.2.0.sig", "Setup-1.10.0.exe", "Setup-1.10.1.exe", "Setup-77.part", "Setup-mine.exe", "prefs.json"];
    all.iter().for_each(|f| fs::write(dir.join(f), "x").unwrap());
    tidy(&dir, "1.10.0");
    let left: Vec<_> = all.iter().filter(|f| dir.join(f).exists()).collect();
    fs::remove_dir_all(&dir).unwrap();
    assert_eq!(left, [&"Setup-1.10.1.exe", &"Setup-77.part", &"Setup-mine.exe", &"prefs.json"]);
}
#[test]
fn reject() {
    assert!(verify("0.2.0", b"fake", &[0; 64]).is_err());
    assert!(parts("1.12.0") > parts("1.2.8"));
    assert!(parts("../bad").is_none());
}

#[test]
#[ignore = "Requires a published GitHub release"]
fn github_release() {
    let (v, path, _) = check_from("0.0.0").unwrap().unwrap();
    assert_eq!(v, VERSION);
    let mut bytes = fs::read(&path).unwrap();
    let signature = fs::read(path.with_extension("sig")).unwrap();
    assert!(verify(&v, &bytes, &signature).is_ok());
    assert!(verify("999.0.0", &bytes, &signature).is_err());
    bytes[100] ^= 1;
    assert!(verify(&v, &bytes, &signature).is_err());
    assert!(check().unwrap().is_none());
}
// Small files are replaced as a whole, so that a power cut leaves the old one and not half of it.
pub fn put(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension(format!("{}.part", std::process::id()));
    let done = std::fs::File::create(&tmp)
        .and_then(|mut f| f.write_all(data).and_then(|_| f.sync_all()))
        .and_then(|_| std::fs::rename(&tmp, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}
