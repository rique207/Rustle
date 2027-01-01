// File windows and questions. They belong to Windows and wait for the user, so an AI that works
// in the interface gives their answer beforehand and is told when one was missing.
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Default)]
pub struct Given {
    pub files: Vec<PathBuf>,
    pub yes: Option<bool>,
    // What was asked without an answer.
    pub open: Vec<String>,
}
static GIVEN: Mutex<Option<Given>> = Mutex::new(None);
pub fn give(g: Option<Given>) -> Option<Given> {
    GIVEN.lock().ok().and_then(|mut now| std::mem::replace(&mut *now, g))
}
// None when a person is asked. Inside, None stands for no answer.
pub fn answer(text: &str) -> Option<Option<bool>> {
    let mut now = GIVEN.lock().ok()?;
    let g = now.as_mut()?;
    if g.yes.is_none() {
        g.open.push(format!("question: {text}"));
    }
    Some(g.yes)
}

pub struct FileDialog {
    own: rfd::FileDialog,
    what: String,
}
impl FileDialog {
    pub fn new() -> Self {
        Self { own: rfd::FileDialog::new(), what: String::new() }
    }
    pub fn add_filter(mut self, name: &str, ends: &[impl ToString]) -> Self {
        self.what += &format!(" {name}");
        self.own = self.own.add_filter(name, ends);
        self
    }
    pub fn set_title(mut self, title: &str) -> Self {
        self.what += &format!(" {title}");
        self.own = self.own.set_title(title);
        self
    }
    pub fn set_directory(mut self, dir: impl AsRef<std::path::Path>) -> Self {
        self.own = self.own.set_directory(dir);
        self
    }
    pub fn set_file_name(mut self, name: impl Into<String>) -> Self {
        self.own = self.own.set_file_name(name);
        self
    }
    fn given(&self, kind: &str) -> Option<Vec<PathBuf>> {
        let mut now = GIVEN.lock().ok()?;
        let g = now.as_mut()?;
        if g.files.is_empty() {
            g.open.push(format!("{kind}:{}", self.what));
        }
        Some(g.files.clone())
    }
    pub fn pick_file(self) -> Option<PathBuf> {
        match self.given("file to open") {
            Some(f) => f.into_iter().next(),
            None => self.own.pick_file(),
        }
    }
    pub fn pick_files(self) -> Option<Vec<PathBuf>> {
        match self.given("files to open") {
            Some(f) => (!f.is_empty()).then_some(f),
            None => self.own.pick_files(),
        }
    }
    pub fn pick_folder(self) -> Option<PathBuf> {
        match self.given("folder") {
            Some(f) => f.into_iter().next(),
            None => self.own.pick_folder(),
        }
    }
    pub fn save_file(self) -> Option<PathBuf> {
        match self.given("file to save") {
            Some(f) => f.into_iter().next(),
            None => self.own.save_file(),
        }
    }
}
