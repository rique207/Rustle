// Where online sounds come from. A list of free collections, which is read once a week and then
// searched on this computer without any limit, and two services that are asked as well.
use super::*;
use crate::online::{lists, Item};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const LIST: &str = "https://raw.githubusercontent.com/rique207/Rustle/main/sounds/catalogue.txt";
pub const FIRST: &str = "Rustle sounds 1";
pub const PAGE: usize = 30;

pub struct Sound {
    title: String,
    // Title and folder in small letters.
    words: String,
    size: u32,
    path: String,
    from: usize,
}
#[derive(Default)]
pub struct Shelf {
    places: Vec<[String; 3]>,
    sounds: Vec<Sound>,
}
static SHELF: Mutex<Option<Arc<Shelf>>> = Mutex::new(None);

pub fn parse(text: &str) -> Result<Shelf> {
    let mut lines = text.lines();
    if lines.next() != Some(FIRST) {
        return Err("The list of sounds has another form.".into());
    }
    let mut s = Shelf::default();
    for l in lines {
        let f: Vec<&str> = l.split('\t').collect();
        match f[..] {
            ["@", name, page, base] => s.places.push([name.into(), page.into(), base.into()]),
            [title, near, size, path] if !s.places.is_empty() => s.sounds.push(Sound {
                title: title.into(),
                words: format!("{title} {near}").to_lowercase(),
                size: size.parse().unwrap_or(0),
                path: path.into(),
                from: s.places.len() - 1,
            }),
            _ => {}
        }
    }
    if s.sounds.is_empty() { Err("The list of sounds is empty.".into()) } else { Ok(s) }
}
// The newest list there is: from the last days, from the network, or an older one.
pub fn shelf() -> Result<Arc<Shelf>> {
    let mut now = SHELF.lock().map_err(project::err)?;
    if let Some(s) = &*now {
        return Ok(s.clone());
    }
    let file = lists().join("catalogue.txt");
    let age = fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
    let old = || fs::read_to_string(&file).map_err(project::err).and_then(|t| parse(&t));
    let recent = age.is_some_and(|a| a.as_secs() < 7 * 86400);
    let s = match recent.then(old) {
        Some(Ok(s)) => s,
        _ => {
            let new = library::get(LIST, None).and_then(|b| String::from_utf8(b).map_err(project::err));
            match new.and_then(|t| Ok((parse(&t)?, t))) {
                Ok((s, t)) => {
                    let _ = fs::create_dir_all(lists());
                    let _ = fs::write(&file, t);
                    s
                }
                Err(e) => old().map_err(|_| e)?,
            }
        }
    };
    let s = Arc::new(s);
    *now = Some(s.clone());
    Ok(s)
}
// Words of this user, in the language of the lists.
const SAID: [(&str, &str); 76] = [
    ("bumbo", "kick"), ("bombo", "kick"), ("caixa", "snare"), ("chimbal", "hat"), ("prato", "cymbal"), ("pratos", "cymbal"), ("palma", "clap"),
    ("palmas", "clap"), ("bateria", "drum"), ("tambor", "drum"), ("pandeiro", "tambourine"), ("chocalho", "shaker"), ("sino", "bell"),
    ("sinos", "bell"), ("violao", "guitar"), ("violão", "guitar"), ("guitarra", "guitar"), ("baixo", "bass"), ("violino", "violin"),
    ("violoncelo", "cello"), ("flauta", "flute"), ("trompete", "trumpet"), ("voz", "vocal"), ("vozes", "vocal"), ("canto", "vocal"),
    ("grito", "scream"), ("risada", "laugh"), ("riso", "laugh"), ("chuva", "rain"), ("trovao", "thunder"), ("trovão", "thunder"), ("vento", "wind"),
    ("agua", "water"), ("água", "water"), ("mar", "ocean"), ("onda", "wave"), ("ondas", "wave"), ("fogo", "fire"), ("floresta", "forest"),
    ("passaro", "bird"), ("pássaro", "bird"), ("passaros", "bird"), ("pássaros", "bird"), ("cachorro", "dog"), ("gato", "cat"), ("porta", "door"),
    ("passos", "footstep"), ("vidro", "glass"), ("metal", "metal"), ("madeira", "wood"), ("explosao", "explosion"), ("explosão", "explosion"),
    ("tiro", "gun"), ("tiros", "gun"), ("espada", "sword"), ("carro", "car"), ("motor", "engine"), ("moto", "motorcycle"), ("relogio", "clock"),
    ("relógio", "clock"), ("moeda", "coin"), ("clique", "click"), ("botao", "button"), ("botão", "button"), ("impacto", "impact"),
    ("batida", "beat"), ("transicao", "transition"), ("transição", "transition"), ("subida", "riser"), ("ruido", "noise"), ("ruído", "noise"),
    ("disco", "vinyl"), ("cidade", "city"), ("multidao", "crowd"), ("multidão", "crowd"), ("jogo", "game"),
];
pub fn words(query: &str) -> Vec<String> {
    let text = query.to_lowercase();
    let list = text.split(|c: char| !c.is_alphanumeric() && c != '#').filter(|w| !w.is_empty() && !["de", "do", "da", "the", "of"].contains(w));
    list.map(|w| SAID.iter().find(|s| s.0 == w).map_or(w, |s| s.1).to_owned()).collect()
}
fn mix(mut h: u64) -> u64 {
    h = (h ^ h >> 30).wrapping_mul(0xbf58476d1ce4e5b9);
    h = (h ^ h >> 27).wrapping_mul(0x94d049bb133111eb);
    h ^ h >> 31
}
pub fn number(text: &str) -> u64 {
    text.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}
impl Shelf {
    pub fn item(&self, i: usize) -> Item {
        let s = &self.sounds[i];
        let [name, page, base] = &self.places[s.from];
        let url = format!("{base}{}", s.path);
        let (a, b) = (number(&url), mix(number(&url) ^ 0x5bd1e995));
        Item {
            id: format!("{:08x}-{:04x}-{:04x}-{:04x}-{:012x}", a >> 32, a >> 16 & 0xffff, a & 0xffff, b >> 48, b & 0xffffffffffff),
            title: s.title.clone(),
            url,
            creator: Some(name.clone()),
            license: "cc0".into(),
            foreign_landing_url: page.clone(),
            size: s.size,
        }
    }
    // All sounds that have these words, the best first. Nothing asked for is everything.
    // Those that fit equally are mixed, so that one collection does not fill the list.
    pub fn find(&self, query: &[String], seed: u64) -> Vec<usize> {
        let mut list: Vec<(u32, usize, u64, usize)> = vec![];
        for (i, s) in self.sounds.iter().enumerate() {
            let title = s.title.len();
            let mut points = 0;
            let all = query.iter().all(|w| {
                // At the start of a word, in the title rather than in the folder.
                let best = s.words.match_indices(w.as_str()).map(|(at, _)| {
                    let start = at == 0 || !s.words.as_bytes()[at - 1].is_ascii_alphanumeric();
                    let end = s.words.as_bytes().get(at + w.len()).is_none_or(|c| !c.is_ascii_alphabetic());
                    (at < title) as u32 * 4 + start as u32 * 2 + (start && end) as u32
                });
                // Inside of another word only for longer ones: "rain" is not in "train".
                let best = best.filter(|b| b & 2 > 0).max();
                points += best.unwrap_or(0);
                best.is_some()
            });
            if all {
                // "Kick 2" before "Kick from under the table".
                let long = if query.is_empty() { 0 } else { s.title.split(' ').count().max(query.len() + 1) };
                list.push((u32::MAX - points, long, mix(seed ^ i as u64), i));
            }
        }
        list.sort_unstable();
        list.into_iter().map(|l| l.3).collect()
    }
}

// ---- Lots of Sounds ----

pub const LOTS: &str = "https://api.lotsofsounds.com/api/v1/sounds/sample/";
// It gives up to twelve sounds for a search, without a key. Their addresses come later.
pub fn lots(query: &str) -> Result<Vec<Item>> {
    let b = library::kept(&format!("lots {query}"), || library::get("https://api.lotsofsounds.com/api/v1/sounds/sample", Some(query)))?;
    let v: serde_json::Value = serde_json::from_slice(&b).map_err(project::err)?;
    let list = v["data"].as_array().ok_or("Invalid response")?.iter().filter_map(|x| {
        let id = x["id"].as_str()?;
        let (a, b) = (number(id), mix(number(id)));
        Some(Item {
            id: format!("{:08x}-{:04x}-{:04x}-{:04x}-{:012x}", a >> 32, a >> 16 & 0xffff, a & 0xffff, b >> 48, b & 0xffffffffffff),
            title: x["name"].as_str()?.chars().take(80).collect(),
            url: format!("{LOTS}{id}/stream"),
            creator: Some("Lots of Sounds".into()),
            license: "cc0".into(),
            foreign_landing_url: "https://www.lotsofsounds.com/sounds".into(),
            size: 0,
        })
    });
    Ok(list.filter(Item::good).collect())
}
// The address of one of its sounds, which is good for a short while.
pub fn resolve(item: &Item) -> Result<Item> {
    let b = library::get(&item.url, None)?;
    let v: serde_json::Value = serde_json::from_slice(&b).map_err(project::err)?;
    let url = v["data"]["stream_url"].as_str().ok_or("Invalid response")?;
    let new = Item { url: url.into(), ..item.clone() };
    if new.good() { Ok(new) } else { Err("Invalid address".into()) }
}

// ---- All together ----

// What a search brings on one page, and the next page.
pub fn search(query: &str, page: usize, seed: u64) -> Result<(Vec<Item>, Option<usize>)> {
    let words = words(query);
    let asked = words.join(" ");
    let shelf = shelf();
    let mut found = vec![];
    let mut own = 0;
    if let Ok(s) = &shelf {
        let all = s.find(&words, if words.is_empty() { seed } else { number(&asked) });
        own = all.len().div_ceil(PAGE);
        found = all.iter().skip((page - 1) * PAGE).take(PAGE).map(|&i| s.item(i)).collect();
    }
    if words.is_empty() {
        return shelf.map(|_| (found, (page < own).then_some(page + 1)));
    }
    // The services have limits. They are asked first once, and again when the list is at its end.
    let more = if page == 1 { 1 } else { (page + 1).saturating_sub(own.max(1)) };
    if more == 0 {
        return Ok((found, Some(page + 1)));
    }
    let (a, b) = std::thread::scope(|t| {
        let a = (page == 1).then(|| t.spawn(|| lots(&asked)));
        let b = library::openverse(&asked, more);
        (a.and_then(|a| a.join().ok()), b)
    });
    let mut lists = vec![found.into_iter()];
    lists.extend(a.and_then(Result::ok).map(Vec::into_iter));
    let mut next = (page < own).then_some(page + 1);
    let mut trouble = None;
    match b {
        Ok((v, n)) => {
            lists.push(v.into_iter());
            next = next.or(n.map(|_| page + 1));
        }
        Err(e) => trouble = Some(e),
    }
    let mut out: Vec<Item> = vec![];
    let mut there = HashMap::new();
    while lists.iter().any(|l| l.len() > 0) {
        for l in &mut lists {
            out.extend(l.next().filter(|i| there.insert(i.id.clone(), ()).is_none()));
        }
    }
    match trouble {
        Some(e) if out.is_empty() => Err(e),
        _ => Ok((out, next)),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const SMALL: &str = "Rustle sounds 1\n@\tOne\thttps://github.com/a/b\thttps://raw.githubusercontent.com/a/b/main/\nDeep Kick\tdrums\t40\tx/Deep%20Kick.wav\nTrain horn\tcity\t90\ttrain.ogg\nRoom tone\train forest\t900\ttone.flac\nRain on roof\tnature\t900\train.mp3\n";
    #[test]
    fn sounds_are_found_by_their_words() {
        let s = parse(SMALL).unwrap();
        let titles = |q: &str| s.find(&words(q), 1).into_iter().map(|i| s.sounds[i].title.as_str()).collect::<Vec<_>>();
        assert_eq!(titles("rain"), ["Rain on roof", "Room tone"]);
        assert_eq!(titles("Chuva"), titles("rain"));
        assert_eq!(titles("bumbo"), ["Deep Kick"]);
        assert_eq!(titles("deep rain"), [""; 0]);
        assert_eq!(titles("").len(), 4);
        for i in 0..4 {
            let item = s.item(i);
            assert!(item.good(), "{}", item.url);
            assert!(item.path().extension().is_some_and(|e| item.url.ends_with(e.to_str().unwrap())));
        }
        assert!(parse("<html>").is_err() && parse(FIRST).is_err());
    }
    // The list that is published from this folder.
    #[test]
    fn the_catalogue_is_sound() {
        let s = parse(include_str!("../sounds/catalogue.txt")).unwrap();
        assert!(s.sounds.len() > 10_000 && s.places.len() > 40);
        let mut ids = std::collections::HashSet::new();
        for i in 0..s.sounds.len() {
            let item = s.item(i);
            assert!(item.good() && ids.insert(item.id.clone()), "{} {}", item.title, item.url);
        }
        for q in ["kick", "snare", "hi-hat", "clap", "rain", "whoosh", "vocal", "piano", "violin", "click", "explosion", "footstep", "loop"] {
            let n = s.find(&words(q), 1).len();
            println!("{q} {n}");
            assert!(n >= 10, "{q} {n}");
        }
    }
    #[test]
    #[ignore = "Uses the network"]
    fn the_services_answer() {
        let list = lots("vinyl").unwrap();
        assert!(!list.is_empty());
        println!("{}", resolve(&list[0]).unwrap().url);
    }
}
