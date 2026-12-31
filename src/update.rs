use crate::project::{err, Result};
use ed25519_dalek::{Signature, VerifyingKey};
use std::{fs, os::windows::process::CommandExt, path::PathBuf, process::Command};
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub fn home() -> PathBuf {
    // Builds that take pictures must never touch the settings and autosaves of a real user.
    if cfg!(feature = "png") {
        return std::env::temp_dir().join("RustlePictures");
    }
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(if VERSION.contains('-') { "RustlePreview" } else { "Rustle" })
}
fn get(url: &str) -> Result<Vec<u8>> {
    let curl =
        PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows")?).join("System32/curl.exe");
    let o = Command::new(curl)
        .creation_flags(0x08000000)
        .args([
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
        ])
        .output()
        .map_err(err)?;
    if o.status.success() {
        Ok(o.stdout)
    } else {
        Err("GitHub unavailable or release missing".into())
    }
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
fn check_from(current: &str) -> Result<Option<Ready>> {
    let json: serde_json::Value = serde_json::from_slice(&get(
        "https://api.github.com/repos/rique207/Rustle/releases/latest",
    )?)
    .map_err(err)?;
    let version = json["tag_name"]
        .as_str()
        .and_then(|s| s.strip_prefix('v'))
        .ok_or("Invalid tag")?;
    if parts(version).ok_or("Invalid version")? <= parts(current).unwrap() {
        return Ok(None);
    }
    let url = format!(
        "https://github.com/rique207/Rustle/releases/download/v{version}/Rustle-Setup-x64.exe"
    );
    let sig = get(&format!("{url}.sig"))?;
    let data = get(&url)?;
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
