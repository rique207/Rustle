//! Added for Rustle: every text that is shown goes through here once, so that a program can
//! show its interface in another language. Text that is being edited does not.
use epaint::text::LayoutJob;
use std::sync::RwLock;

type Translator = fn(&str) -> Option<String>;
static WORDS: RwLock<Option<Translator>> = RwLock::new(None);

/// Sets what turns a text into another language. `None` shows everything as it is.
pub fn translate_with(words: Option<Translator>) {
    *WORDS.write().unwrap_or_else(|e| e.into_inner()) = words;
}
fn words() -> Option<Translator> {
    *WORDS.read().unwrap_or_else(|e| e.into_inner())
}
pub(crate) fn text(text: String) -> String {
    match words().and_then(|w| w(&text)) {
        Some(new) => new,
        None => text,
    }
}
pub(crate) fn job(mut job: LayoutJob) -> LayoutJob {
    let Some(words) = words() else { return job };
    let parts: Vec<_> = job.sections.iter().map(|s| words(&job.text[s.byte_range.clone()])).collect();
    if parts.iter().all(Option::is_none) {
        return job;
    }
    let mut all = String::new();
    for (s, new) in job.sections.iter_mut().zip(parts) {
        let at = all.len();
        all.push_str(new.as_deref().unwrap_or(&job.text[s.byte_range.clone()]));
        s.byte_range = at..all.len();
    }
    job.text = all;
    job
}
