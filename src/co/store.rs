// Sounds on their way. An MP3 of five minutes has 7 MB and becomes 100 MB once it is decoded,
// so the file itself is sent where there is one. What was sent or received is kept on the
// disk for a while, and is not loaded from a friend again the next day.
use super::{
    doc::{audio_sum, Audio, Hash},
    net::{squeeze, unfold},
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, Weak},
};

// The first byte of a file that is sent as it is. Squeezed sounds begin with 0 to 24.
const FILE: u8 = 255;
const KINDS: [&str; 3] = ["mp3", "ogg", "flac"];
const ROOM: u64 = 1 << 30;

type First = (Weak<crate::wave::Wave>, Arc<Vec<u8>>);
static FIRST: Mutex<Vec<First>> = Mutex::new(Vec::new());
// Which file this sound was read from.
pub fn remember(a: &Audio, kind: &str, data: Vec<u8>) {
    let Some(k) = KINDS.iter().position(|x| kind.eq_ignore_ascii_case(x)) else { return };
    let mut load = vec![FILE, k as u8];
    load.extend(data);
    put_first(a, load);
}
fn put_first(a: &Audio, load: Vec<u8>) {
    let mut list = FIRST.lock().unwrap_or_else(|e| e.into_inner());
    list.retain(|x| x.0.strong_count() > 0);
    list.push((Arc::downgrade(a), Arc::new(load)));
}
fn first(a: &Audio) -> Option<Arc<Vec<u8>>> {
    let list = FIRST.lock().unwrap_or_else(|e| e.into_inner());
    list.iter().find(|x| std::ptr::eq(x.0.as_ptr(), Arc::as_ptr(a))).map(|x| x.1.clone())
}
pub fn is_file(load: &[u8]) -> bool {
    load.first() == Some(&FILE)
}

// Tests have two computers in one program, which must not share this.
pub fn dir() -> Option<PathBuf> {
    (!cfg!(any(test, feature = "png"))).then(|| crate::update::home().join("Co-op sounds"))
}
fn place(dir: &Path, h: Hash) -> PathBuf {
    dir.join(h.iter().map(|b| format!("{b:02x}")).collect::<String>())
}
pub fn has(h: Hash) -> bool {
    dir().is_some_and(|d| place(&d, h).is_file())
}
pub fn forget(h: Hash) {
    if let Some(d) = dir() {
        let _ = fs::remove_file(place(&d, h));
    }
}
pub fn keep(dir: &Path, h: Hash, load: &[u8]) {
    let to = place(dir, h);
    write(dir, &to, load);
}
pub fn write(dir: &Path, to: &Path, load: &[u8]) -> bool {
    if to.is_file() {
        return true;
    }
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let part = to.with_extension(format!("{}.part", std::process::id()));
    if fs::write(&part, load).and_then(|_| fs::rename(&part, to)).is_err() {
        let _ = fs::remove_file(part);
        return false;
    }
    // The ones that were not used for the longest time make room.
    let mut all: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| f.metadata().ok().map(|m| (m.modified().ok(), m.len(), f.path())))
        .collect();
    all.sort_by_key(|f| std::cmp::Reverse(f.0));
    let mut total = 0;
    for (time, n, f) in all {
        total += n;
        // What came today may be playing right now.
        let old = time.and_then(|t| t.elapsed().ok()).is_some_and(|t| t.as_secs() > 12 * 3600);
        if total > ROOM && f != to && (old || total > 4 * ROOM) {
            let _ = fs::remove_file(f);
        }
    }
    true
}
pub fn find(dir: &Path, h: Hash) -> Option<Audio> {
    let file = place(dir, h);
    let load = fs::read(&file).ok()?;
    let _ = fs::File::options().write(true).open(&file).and_then(|f| f.set_modified(std::time::SystemTime::now()));
    open(h, &load).filter(|a| a.1).map(|a| a.0)
}

// What goes over the line for a sound. Version 1.6.2 and older only know squeezed ones.
pub fn load(h: Hash, a: &Audio, files: bool) -> Arc<Vec<u8>> {
    let file = first(a).filter(|_| files);
    if let (Some(f), Some(d)) = (&file, dir()) {
        keep(&d, h, f);
    }
    file.or_else(|| dir().filter(|_| files).and_then(|d| fs::read(place(&d, h)).ok()).map(Arc::new)).unwrap_or_else(|| Arc::new(squeeze(a)))
}
// The sound, and whether it is the same to the last bit. Another processor may round the
// last bit of a decoded file differently. That is the same sound and is welcome.
pub fn open(h: Hash, load: &[u8]) -> Option<(Audio, bool)> {
    if !is_file(load) {
        let a = unfold(load).filter(|a| audio_sum(a) == h)?;
        return Some((Arc::new(a.into()), true));
    }
    let kind = KINDS.get(*load.get(1)? as usize)?;
    let a = crate::library::plain(load[2..].to_vec(), kind).ok()?.0;
    let same = audio_sum(&a) == h;
    let a: Audio = Arc::new(a.into());
    // It goes on to the next friend as the same file.
    put_first(&a, load.to_vec());
    Some((a, same))
}

// Silence that stands in for a sound until it is here. Its first samples hold the name of
// the sound, far below anything that can be heard, so that it is also known after the song
// was saved and opened again.
const MARK: usize = 16;
pub fn hollow(h: Hash, n: usize) -> Audio {
    let mut v = [[0f32; 2]; MARK];
    if n > MARK {
        for (k, b) in h.iter().enumerate() {
            v[k / 2][k % 2] = f32::from_bits(*b as u32 + 1);
        }
    }
    Arc::new(crate::wave::Wave::silence(&v, n))
}
pub fn marked(a: &[[f32; 2]]) -> Option<Hash> {
    let mut h = [0; 32];
    for (k, b) in h.iter_mut().enumerate() {
        let v = a.get(k / 2)?[k % 2].to_bits();
        *b = u8::try_from(v.checked_sub(1)?).ok()?;
    }
    a[MARK..].iter().take(4096).all(|f| *f == [0.; 2]).then_some(h)
}

#[test]
fn silence_knows_what_it_stands_for() {
    let h: Hash = std::array::from_fn(|i| (i * 37) as u8);
    let a = hollow(h, 50000);
    assert_eq!(marked(&a), Some(h));
    assert!(a.iter().flatten().all(|v| v.abs() < 1e-40));
    for other in [vec![[0.; 2]; 900], vec![[0.3, -0.1]; 900], vec![], vec![[1e-45; 2]; 900]] {
        assert_eq!(marked(&other), None);
    }
    // And after the song was saved.
    let mut p = crate::Project::blank();
    p.tracks = vec![crate::project::Track::sample("A".into(), a.to_vec(), 44100, 120., 0.)];
    let dir = std::env::temp_dir().join(format!("rustle-hollow-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.rustle");
    p.archive(&file).unwrap();
    p.save(&file).unwrap();
    assert_eq!(marked(&crate::Project::load(&file).unwrap().tracks[0].audio), Some(h));
    // Nobody finds a silent file among the samples of the song.
    assert_eq!(fs::read_dir(dir.join("Samples")).unwrap().count(), 0);
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn a_kept_sound_is_found_again() {
    let dir = std::env::temp_dir().join(format!("rustle-store-{}", std::process::id()));
    let a: Vec<[f32; 2]> = (0..9000).map(|i| [(i as f32 * 0.1).sin() * 0.3; 2]).collect();
    let h = audio_sum(&a);
    assert!(find(&dir, h).is_none());
    keep(&dir, h, &squeeze(&a));
    assert!(*find(&dir, h).unwrap() == a);
    // A damaged one is not taken for the sound.
    fs::write(place(&dir, h), &squeeze(&a[..500])).unwrap();
    assert!(find(&dir, h).is_none());
    fs::remove_dir_all(dir).unwrap();
}
