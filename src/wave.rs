// Recordings take a lot of room: three minutes are 70 MB. A long one lives in a file that
// only this program sees and that is gone when it ends. Windows keeps in memory what is
// being played and can use the rest of the room for other programs.
use crate::project::Frame;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{ffi::c_void, fs::File, ops::Deref, os::windows::io::AsRawHandle};

// Below this a file is not worth it.
const LONG: usize = 1 << 17;

pub enum Wave {
    Here(Vec<Frame>),
    Away(Map),
}
impl Default for Wave {
    fn default() -> Self {
        Self::Here(vec![])
    }
}
impl Deref for Wave {
    type Target = [Frame];
    fn deref(&self) -> &[Frame] {
        match self {
            Self::Here(v) => v,
            // Written once before anybody reads it, and a page starts where a frame may start.
            Self::Away(m) => unsafe { std::slice::from_raw_parts(m.at.cast(), m.len / size_of::<Frame>()) },
        }
    }
}
impl From<Vec<Frame>> for Wave {
    fn from(v: Vec<Frame>) -> Self {
        if v.len() < LONG {
            return Self::Here(v);
        }
        match put_away(&v) {
            Some(m) => Self::Away(m),
            None => Self::Here(v),
        }
    }
}
impl PartialEq for Wave {
    fn eq(&self, o: &Self) -> bool {
        self[..] == o[..]
    }
}
impl PartialEq<Vec<Frame>> for Wave {
    fn eq(&self, o: &Vec<Frame>) -> bool {
        self[..] == o[..]
    }
}
impl Serialize for Wave {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self[..].serialize(s)
    }
}
impl<'a> Deserialize<'a> for Wave {
    fn deserialize<D: Deserializer<'a>>(d: D) -> Result<Self, D::Error> {
        Vec::deserialize(d).map(Self::from)
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateFileMappingW(file: *mut c_void, safe: *const c_void, kind: u32, high: u32, low: u32, name: *const u16) -> *mut c_void;
    fn MapViewOfFile(map: *mut c_void, access: u32, high: u32, low: u32, len: usize) -> *mut c_void;
    fn UnmapViewOfFile(at: *const c_void) -> i32;
    fn CloseHandle(h: *mut c_void) -> i32;
}
// A file seen as memory.
pub struct Map {
    at: *const u8,
    len: usize,
    _file: File,
}
// The view is only read, and it lives as long as this does.
unsafe impl Send for Map {}
unsafe impl Sync for Map {}
impl Drop for Map {
    fn drop(&mut self) {
        unsafe { UnmapViewOfFile(self.at.cast()) };
    }
}
impl Deref for Map {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.at, self.len) }
    }
}
impl Map {
    pub fn open(file: File) -> Option<Self> {
        const READ_ONLY: u32 = 2;
        const READ: u32 = 4;
        let len = usize::try_from(file.metadata().ok()?.len()).ok().filter(|n| *n > 0)?;
        unsafe {
            let map = CreateFileMappingW(file.as_raw_handle(), std::ptr::null(), READ_ONLY, 0, 0, std::ptr::null());
            if map.is_null() {
                return None;
            }
            let at = MapViewOfFile(map, READ, 0, 0, 0);
            CloseHandle(map);
            (!at.is_null()).then_some(Self { at: at.cast(), len, _file: file })
        }
    }
}
impl Wave {
    // Silence after these first samples. A long one is not written out, which took half a second.
    pub fn silence(first: &[Frame], n: usize) -> Self {
        let away = (n >= LONG).then(|| file_of(first, n)).flatten();
        away.map_or_else(
            || {
                let mut v = vec![[0f32; 2]; n];
                v[..first.len().min(n)].copy_from_slice(&first[..first.len().min(n)]);
                Self::Here(v)
            },
            Self::Away,
        )
    }
}
fn put_away(v: &[Frame]) -> Option<Map> {
    file_of(v, v.len())
}
// Windows fills the rest up to this length with zeros.
fn file_of(v: &[Frame], n: usize) -> Option<Map> {
    use std::{
        io::Write,
        os::windows::fs::OpenOptionsExt,
        sync::atomic::{AtomicU64, Ordering::Relaxed},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let name = format!("rustle-{}-{}.wave", std::process::id(), NEXT.fetch_add(1, Relaxed));
    let mut f = File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .share_mode(0)
        // Temporary, and deleted with its last handle, also after a crash.
        .attributes(0x100)
        .custom_flags(0x0400_0000)
        .open(std::env::temp_dir().join(name))
        .ok()?;
    let bytes = unsafe { std::slice::from_raw_parts(v.as_ptr().cast::<u8>(), size_of_val(v)) };
    // With a full disk it stays in memory.
    f.write_all(bytes).ok()?;
    if n > v.len() {
        f.set_len((n * size_of::<Frame>()) as u64).ok()?;
    }
    Map::open(f)
}
#[test]
fn long_recordings_live_in_a_file() {
    let v: Vec<Frame> = (0..LONG + 77).map(|i| [i as f32, -(i as f32)]).collect();
    let w = Wave::from(v.clone());
    assert!(matches!(w, Wave::Away(_)) && w == v);
    let bytes = bincode::serialize(&w).unwrap();
    assert!(bytes == bincode::serialize(&v).unwrap());
    assert!(bincode::deserialize::<Wave>(&bytes).unwrap() == v);
    assert!(matches!(Wave::from(vec![[0.; 2]; 9]), Wave::Here(_)));
    for n in [9, LONG + 5] {
        let w = Wave::silence(&[[0.5, 1.]; 3], n);
        assert!(w.len() == n && w[2] == [0.5, 1.] && w[3..].iter().all(|f| *f == [0.; 2]));
    }
}
