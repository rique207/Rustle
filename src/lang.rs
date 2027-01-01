// The interface in other languages. A language is a text file with one line for every text:
// the English words, a tab and the translation. {} stands for a name or a number in between.
// A file with the same name in the Languages folder of the user comes first, so that anyone
// can change words or add a language that is not on the list.
use crate::{library, project, update::home};
use eframe::egui;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Mutex, RwLock};

#[derive(Clone, PartialEq, Debug)]
pub struct Language {
    pub code: String,
    // In the language itself and in English.
    pub name: String,
    pub english: String,
    rtl: bool,
}
// One language per line: code, name, name in English and rtl for those that read from the right.
fn listed(text: &str) -> Vec<Language> {
    text.lines()
        .filter_map(|l| {
            let mut p = l.trim_end().split('\t').map(str::to_owned);
            let (code, name, english) = (p.next()?, p.next()?, p.next()?);
            // The code is the name of a file.
            let sound = !code.is_empty() && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
            sound.then(|| Language { code, name, english, rtl: p.next().is_some_and(|r| r == "rtl") })
        })
        .collect()
}
static LIST: RwLock<Vec<Language>> = RwLock::new(vec![]);
pub fn known() -> Vec<Language> {
    let list = LIST.read().unwrap_or_else(|e| e.into_inner()).clone();
    if list.is_empty() { listed(include_str!("../languages/list.txt")) } else { list }
}
// Languages that came after this version.
pub fn refresh() {
    if let Ok(text) = library::get(&format!("{HOME}list.txt"), None) {
        let mut all = listed(&String::from_utf8_lossy(&text));
        all.extend(known().into_iter().filter(|k| !all.iter().any(|l| l.code == k.code)).collect::<Vec<_>>());
        all.sort_by_key(|l| l.name.to_lowercase());
        *LIST.write().unwrap_or_else(|e| e.into_inner()) = all;
    }
}
const HOME: &str = "https://raw.githubusercontent.com/rique207/Rustle/main/languages/";
// These are always there, also without a connection.
const OWN: [(&str, &str); 2] = [("pt-BR", include_str!("../languages/pt-BR.txt")), ("es", include_str!("../languages/es.txt"))];

#[derive(Default)]
pub struct Words {
    exact: HashMap<String, String>,
    // Texts with names or numbers in between: the fixed parts and the translation.
    open: Vec<(Vec<String>, String)>,
    rtl: bool,
    // What came out for texts that are not in the list as they are.
    seen: Mutex<HashMap<String, Option<String>>>,
}
static NOW: RwLock<Option<Arc<Words>>> = RwLock::new(None);

fn plain(s: &str) -> String {
    s.replace("\\n", "\n")
}
pub fn parse(text: &str, rtl: bool) -> Words {
    let mut w = Words { rtl, ..Default::default() };
    for l in text.trim_start_matches('\u{feff}').lines() {
        let Some((from, to)) = l.split_once('\t').filter(|p| !p.1.trim().is_empty()) else { continue };
        let (from, to) = (plain(from), plain(to));
        // A translation that lost a name or a number is worse than none.
        if from.matches("{}").count() != to.matches("{}").count() {
            continue;
        }
        if from.contains("{}") {
            w.open.push((from.split("{}").map(Into::into).collect(), to));
        } else {
            // Titles of sections are written in capitals and shown in calmer letters.
            if from.chars().any(char::is_alphabetic) && from == from.to_uppercase() {
                w.exact.entry(crate::ui::calm(&from)).or_insert_with(|| crate::ui::calm(&to));
            }
            w.exact.insert(from, to);
        }
    }
    // The one with the most fixed words fits best.
    w.open.sort_by_key(|o| std::cmp::Reverse(o.0.iter().map(String::len).sum::<usize>()));
    w
}
fn fit<'a>(parts: &[String], text: &'a str) -> Option<Vec<&'a str>> {
    let mut rest = text.strip_prefix(parts[0].as_str())?;
    let last = parts.last()?;
    let mut found = vec![];
    for p in &parts[1..parts.len() - 1] {
        let at = if p.is_empty() { return None } else { rest.find(p.as_str())? };
        found.push(&rest[..at]);
        rest = &rest[at + p.len()..];
    }
    found.push(rest.strip_suffix(last.as_str())?);
    Some(found)
}
const CUTS: [&str; 5] = ["\n", "  ·  ", " · ", "   ", "  "];
// Stands before a name that the user gave, so that it stays as it is.
const MARK: char = '\u{2060}';
// For names of tracks, files and projects. The ones that Rustle gives by itself may be translated.
pub fn own(name: &str) -> String {
    let given = ["Track ", "Subtrack ", "Audio ", "Pattern "].iter().any(|g| name.strip_prefix(g).is_some_and(|n| n.parse::<u32>().is_ok()));
    if given || ["Volume envelope", "Volume", "Pan", "Track preset"].contains(&name) || NOW.read().unwrap_or_else(|e| e.into_inner()).is_none() {
        name.into()
    } else {
        format!("{MARK}{name}")
    }
}
// A name at the beginning of a sentence.
pub fn about(name: &str) -> String {
    let name = own(name);
    if name.starts_with(MARK) { format!("{name}{MARK}") } else { name }
}
impl Words {
    fn find(&self, text: &str) -> Option<String> {
        let given = |n: &&str| !CUTS.iter().any(|c| n.contains(c)) && !n.trim_end_matches(MARK).contains(MARK);
        if let Some(name) = text.strip_prefix(MARK).filter(given) {
            return Some(name.trim_end_matches(MARK).into());
        }
        if let Some(t) = self.exact.get(text) {
            return Some(t.clone());
        }
        for (parts, to) in &self.open {
            if parts.iter().all(|p| p.trim().is_empty()) {
                continue;
            }
            // A name or a number, not the rest of a longer line with another text in it.
            let one = |v: &&str| !CUTS.iter().any(|c| v.contains(c));
            if let Some(found) = fit(parts, text).filter(|f| f.iter().all(one)) {
                let mut out = String::new();
                let mut each = found.into_iter();
                for (i, p) in to.split("{}").enumerate() {
                    if i > 0 {
                        let v = each.next().unwrap_or("");
                        out += &self.find(v).unwrap_or_else(|| v.into());
                    }
                    out += p;
                }
                return Some(out);
            }
        }
        // Several texts in one: lines, and remarks with a dot between them.
        for cut in CUTS {
            if text.contains(cut) {
                let mut any = false;
                let all: Vec<_> = text.split(cut).map(|p| self.find(p).inspect(|_| any = true).unwrap_or_else(|| p.into())).collect();
                if any {
                    return Some(all.join(cut));
                }
            }
        }
        // A sign in front or spaces around.
        if let Some((sign, name)) = text.split_once(MARK) {
            return Some(format!("{sign}{name}"));
        }
        let core = text.trim_matches(|c: char| !c.is_alphanumeric() && !"().%{}?!…:".contains(c));
        if core.len() < text.len() && core.len() > 1 {
            let at = text.find(core)?;
            return self.find(core).map(|t| format!("{}{t}{}", &text[..at], &text[at + core.len()..]));
        }
        None
    }
    pub fn say(&self, text: &str) -> Option<String> {
        if !text.chars().any(char::is_alphabetic) {
            return None;
        }
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = seen.get(text) {
            return t.clone();
        }
        // Texts with numbers that move would pile up.
        if seen.len() > 20000 {
            seen.clear();
        }
        let t = self.find(text).or_else(|| text.contains(MARK).then(|| text.into())).map(|t| t.replace(MARK, "")).map(|t| if self.rtl { turn(&t) } else { t }).filter(|t| t != text);
        seen.insert(text.into(), t.clone());
        t
    }
}
fn say(text: &str) -> Option<String> {
    let now = NOW.read().unwrap_or_else(|e| e.into_inner()).clone();
    now?.say(text)
}
// The letters are drawn from left to right, so words that read from the right are turned
// around here, line by line.
fn turn(text: &str) -> String {
    let strong = |c: char| matches!(c as u32, 0x590..=0x8ff | 0xfb1d..=0xfdff | 0xfe70..=0xfeff);
    let mut lines = vec![];
    for line in text.split('\n') {
        let mut row = String::new();
        for word in line.split(' ') {
            if row.chars().count() + word.chars().count() > 62 && !row.is_empty() {
                lines.push(std::mem::take(&mut row));
            }
            if !row.is_empty() {
                row.push(' ');
            }
            row += word;
        }
        lines.push(row);
    }
    let one = |line: &String| {
        let shaped: Vec<char> = join(line);
        let mut runs: Vec<(bool, String)> = vec![];
        for c in shaped {
            let right = strong(c);
            match runs.last_mut() {
                Some((r, s)) if *r == right || c == ' ' && *r => if *r { s.insert(0, c) } else { s.push(c) },
                _ => runs.push((right, c.into())),
            }
        }
        runs.into_iter().rev().map(|r| r.1).collect::<Vec<_>>().concat()
    };
    lines.iter().map(one).collect::<Vec<_>>().join("\n")
}
// Arabic letters change with their neighbours: alone, last, first and in the middle.
#[rustfmt::skip]
const FORMS: [(u32, u32, u8); 46] = [
    (0x621, 0xfe80, 1), (0x622, 0xfe81, 2), (0x623, 0xfe83, 2), (0x624, 0xfe85, 2), (0x625, 0xfe87, 2), (0x626, 0xfe89, 4), (0x627, 0xfe8d, 2),
    (0x628, 0xfe8f, 4), (0x629, 0xfe93, 2), (0x62a, 0xfe95, 4), (0x62b, 0xfe99, 4), (0x62c, 0xfe9d, 4), (0x62d, 0xfea1, 4), (0x62e, 0xfea5, 4),
    (0x62f, 0xfea9, 2), (0x630, 0xfeab, 2), (0x631, 0xfead, 2), (0x632, 0xfeaf, 2), (0x633, 0xfeb1, 4), (0x634, 0xfeb5, 4), (0x635, 0xfeb9, 4),
    (0x636, 0xfebd, 4), (0x637, 0xfec1, 4), (0x638, 0xfec5, 4), (0x639, 0xfec9, 4), (0x63a, 0xfecd, 4), (0x641, 0xfed1, 4), (0x642, 0xfed5, 4),
    (0x643, 0xfed9, 4), (0x644, 0xfedd, 4), (0x645, 0xfee1, 4), (0x646, 0xfee5, 4), (0x647, 0xfee9, 4), (0x648, 0xfeed, 2), (0x649, 0xfeef, 2),
    (0x64a, 0xfef1, 4), (0x67e, 0xfb56, 4), (0x686, 0xfb7a, 4), (0x698, 0xfb8a, 2), (0x6a9, 0xfb8e, 4), (0x6af, 0xfb92, 4), (0x6cc, 0xfbfc, 4),
    (0x679, 0xfb66, 4), (0x688, 0xfb88, 2), (0x691, 0xfb8c, 2), (0x6d2, 0xfbae, 2),
];
fn join(line: &str) -> Vec<char> {
    let all: Vec<char> = line.chars().filter(|c| !matches!(*c as u32, 0x64b..=0x65f)).collect();
    let form = |c: char| FORMS.iter().find(|f| f.0 == c as u32);
    let mut out = vec![];
    let mut i = 0;
    while i < all.len() {
        let Some(&(code, base, n)) = form(all[i]) else {
            out.push(all[i]);
            i += 1;
            continue;
        };
        let before = i > 0 && form(all[i - 1]).is_some_and(|f| f.2 == 4) && n > 1;
        let next = all.get(i + 1).copied();
        // Lam and alef melt into one.
        let pair = next.filter(|_| code == 0x644).and_then(|c| match c as u32 {
            0x622 => Some(0xfef5),
            0x623 => Some(0xfef7),
            0x625 => Some(0xfef9),
            0x627 => Some(0xfefb),
            _ => None,
        });
        if let Some(p) = pair {
            out.extend(char::from_u32(p + before as u32));
            i += 2;
            continue;
        }
        let after = n == 4 && next.and_then(form).is_some_and(|f| f.2 > 1);
        out.extend(char::from_u32(base + match (before, after) { (false, false) => 0, (true, false) => 1, (false, true) => 2, (true, true) => 3 }));
        i += 1;
    }
    out
}

pub fn folder() -> PathBuf {
    home().join("Languages")
}
// Languages that the user made, by the name of the file.
pub fn made(known: &[Language]) -> Vec<String> {
    let files = std::fs::read_dir(folder()).into_iter().flatten().flatten().map(|f| f.path());
    let mut all: Vec<_> = files
        .filter(|f| f.extension().is_some_and(|e| e == "txt"))
        .filter_map(|f| Some(f.file_stem()?.to_str()?.to_owned()))
        .filter(|n| !known.iter().any(|l| &l.code == n))
        .collect();
    all.sort();
    all
}
fn text_of(code: &str) -> project::Result<String> {
    if let Ok(t) = std::fs::read_to_string(folder().join(format!("{code}.txt"))) {
        return Ok(t);
    }
    if let Some(t) = OWN.iter().find(|o| o.0 == code) {
        return Ok(t.1.into());
    }
    // A new version of Rustle brings new words, so each one fetches its own copy.
    let kept = folder().join("Downloaded").join(format!("{code} {}.txt", crate::update::VERSION));
    if let Ok(t) = std::fs::read_to_string(&kept) {
        return Ok(t);
    }
    // Not on the list: made by the user, or from a list that came over the network.
    if !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(format!("The language file {code}.txt is gone."));
    }
    let all = library::get(&format!("{HOME}{code}.txt"), None).map_err(|_| "The language could not be loaded. Check your connection and choose it again.".to_string())?;
    let t = String::from_utf8(all).map_err(project::err)?;
    let _ = std::fs::create_dir_all(kept.parent().unwrap());
    let _ = std::fs::write(&kept, &t);
    Ok(t)
}
// Shows the interface in this language from the next frame on. Empty stands for English.
// Only the last one that was asked for counts, however long the others take to arrive.
pub fn set(code: &str) -> project::Result<bool> {
    static ASKED: AtomicU32 = AtomicU32::new(0);
    let turn = ASKED.fetch_add(1, SeqCst) + 1;
    let words = if code.is_empty() {
        None
    } else {
        let rtl = known().iter().any(|l| l.code == code && l.rtl) || ["ar", "fa", "he", "ur", "ps", "sd", "ug", "yi", "ckb"].contains(&code);
        let w = parse(&text_of(code)?, rtl);
        if w.exact.len() + w.open.len() < 2 {
            return Err("This language file has no words in it.".into());
        }
        Some(Arc::new(w))
    };
    let on = words.is_some();
    let mut now = NOW.write().unwrap_or_else(|e| e.into_inner());
    if ASKED.load(SeqCst) != turn {
        return Ok(false);
    }
    *now = words;
    drop(now);
    egui::words::translate_with(on.then_some(say as fn(&str) -> Option<String>));
    Ok(true)
}
// What is missing in the usual letters, from the fonts of Windows.
pub fn letters(code: &str) -> &'static [&'static str] {
    match code {
        "zh" => &["msyh.ttc"],
        "zh-TW" => &["msjh.ttc", "msyh.ttc"],
        "ja" => &["YuGothM.ttc", "msgothic.ttc"],
        "ko" => &["malgun.ttf"],
        "th" | "lo" | "km" => &["LeelawUI.ttf"],
        "my" => &["mmrtext.ttf"],
        "am" => &["ebrima.ttf"],
        "hi" | "bn" | "gu" | "kn" | "ml" | "mr" | "ne" | "or" | "pa" | "si" | "ta" | "te" => &["Nirmala.ttc", "Nirmala.ttf"],
        _ => &[],
    }
}
// The whole list in English, to translate it by hand or with an AI.
pub fn template() -> project::Result<PathBuf> {
    let file = folder().join("My language.txt");
    std::fs::create_dir_all(folder()).map_err(project::err)?;
    if !file.exists() {
        let lines: Vec<_> = OWN[0].1.lines().filter_map(|l| l.split_once('\t')).map(|(a, _)| format!("{a}\t")).collect();
        std::fs::write(&file, format!("\u{feff}{}\r\n", lines.join("\r\n"))).map_err(project::err)?;
    }
    Ok(file)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_names_and_numbers() {
        let w = parse("Play\tTocar\nDrums\tBateria\n{} late blocks\t{} blocos atrasados\nDelete {} of {}\tApagar {} de {}\nBad {}\tRuim\nTwo\\nlines\tDuas\\nlinhas", false);
        let say = |t: &str| w.say(t).unwrap_or_else(|| t.into());
        assert_eq!(say("Play"), "Tocar");
        assert_eq!(say("12 late blocks"), "12 blocos atrasados");
        assert_eq!(say("Delete Drums of My song"), "Apagar Bateria de My song");
        assert_eq!(say("Two\nlines"), "Duas\nlinhas");
        assert_eq!(say("Play  ·  3 late blocks"), "Tocar  ·  3 blocos atrasados");
        assert_eq!(say("\u{e3d0}  Play"), "\u{e3d0}  Tocar");
        assert_eq!(say("Bad egg"), "Bad egg");
        assert_eq!(say("My own track"), "My own track");
        assert_eq!(say("\u{2060}Drums"), "Drums");
        assert_eq!(say("3  \u{2060}Drums"), "3  Drums");
        assert_eq!(say("Delete 2 of \u{2060}Drums"), "Apagar 2 de Drums");
        assert_eq!(say("\u{2060}Drums  ·  4 late blocks"), "Drums  ·  4 blocos atrasados");
        assert_eq!(w.say("42%"), None);
    }
    #[test]
    fn right_to_left() {
        assert_eq!(turn("שלום עולם"), "םלוע םולש");
        assert_eq!(turn("Rustle שלום"), "םולשRustle ");
        // Beh, alef and beh: first, last and alone.
        assert_eq!(join("باب").iter().map(|c| *c as u32).collect::<Vec<_>>(), [0xfe91, 0xfe8e, 0xfe8f]);
    }
    #[test]
    fn every_language_file_is_sound() {
        for Language { code, .. } in known() {
            let text = std::fs::read_to_string(format!("languages/{code}.txt")).unwrap();
            let w = parse(&text, false);
            let lines = text.lines().filter(|l| l.contains('\t')).count();
            assert!(lines > 500 && w.exact.len() + w.open.len() > lines * 9 / 10, "{code}: {lines} lines, {} usable", w.exact.len() + w.open.len());
        }
    }
}
