use super::*;
use crate::egui::*;
use crate::project::{Clip, Note, Sound, Track};

fn studio(net: Net, guest: bool) -> Studio {
    let mut s = Studio::new(None);
    s.landing = guest;
    s.prefs.nick = if guest { "Ana" } else { "Bia" }.into();
    s.co.net = Some(net);
    s.co.guest = guest;
    s.co.moved = false;
    if !guest {
        s.p = Project::demo();
        doc::name_tracks(&mut s.p);
        let mut voice = Track::sample("Take 1".into(), (0..30000).map(|i| [(i as f32 * 0.02).sin() * 0.5; 2]).collect(), 48000, 106., 4.);
        voice.color = 3;
        s.p.tracks.push(voice);
        doc::name_tracks(&mut s.p);
        s.prev = s.p.clone();
        s.co.invite = Some(Invite::new());
        s.co.people = vec![Person { id: 0, name: "Bia".into(), color: 0 }];
    }
    s
}
// What the window does after every change.
fn done(s: &mut Studio) {
    s.undo.push(s.prev.clone());
    doc::name_tracks(&mut s.p);
    s.prev = s.p.clone();
    s.co.due = true;
}
fn run(all: &mut [Studio], what: &str, ready: impl Fn(&[Studio]) -> bool) {
    let ctx = Context::default();
    for _ in 0..600 {
        all.iter_mut().for_each(|s| s.co_step(&ctx));
        if ready(all) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    panic!("{what} never happened");
}
fn same(all: &[Studio]) -> bool {
    let sum = |s: &Studio| doc::sum(&s.co.mirror);
    let quiet = |s: &Studio| !s.co.due && s.co.pending.is_empty() && s.co.queue.is_empty() && s.co.hollow.is_empty();
    all.iter().all(|s| s.co.live && quiet(s) && sum(s) == sum(&all[0]) && s.co.mirror == s.co.truth)
}
fn party(n: usize) -> Vec<Studio> {
    let mut all: Vec<Studio> = net::desk(n).into_iter().enumerate().map(|(k, n)| studio(n, k > 0)).collect();
    let token = all[0].co.invite.as_ref().unwrap().token;
    all.iter_mut().for_each(|s| s.co.token = token);
    run(&mut all, "the knock", |a| a[0].co.knocking.len() == n - 1);
    assert!(all[1].landing && all[1].p.tracks.is_empty(), "nobody sees the song before the host agrees");
    for k in 1..n {
        all[0].co_answer(k as u32, true);
    }
    run(&mut all, "the song", same);
    all
}
#[test]
fn friends_share_every_change() {
    let mut a = party(3);
    for s in &a {
        assert_eq!(s.p.tracks.len(), 7);
        s.p.validate().unwrap();
        assert!(s.p.tracks[6].audio == a[0].p.tracks[6].audio, "the recording arrived");
        assert_eq!(s.p.tracks[2].patterns[0].len(), a[0].p.tracks[2].patterns[0].len());
    }
    assert_eq!(a[0].co.people.len(), 3);
    // Everybody does something at the same moment.
    a[0].p.tracks[0].level = 0.31;
    a[1].p.tracks[0].pan = -0.5;
    a[1].p.tracks[3].patterns[0].push(Note::new(3., 41));
    a[2].p.tracks[3].patterns[0].push(Note::new(5., 43));
    let mut t = Track::new(Sound::Pluck, 2);
    t.name = "New".into();
    a[2].p.tracks.insert(0, t);
    let notes = a[0].p.tracks[3].patterns[0].len();
    a.iter_mut().for_each(done);
    run(&mut a, "the first round", same);
    for s in &a {
        let t = s.p.tracks.iter().find(|t| t.name == "Velvet Kick").unwrap();
        assert_eq!((t.level, t.pan), (0.31, -0.5));
        assert_eq!(s.p.tracks.len(), 8);
        let bass = s.p.tracks.iter().find(|t| t.name == "Sub Bass").unwrap();
        assert_eq!(bass.patterns[0].len(), notes + 2);
    }
    // A take that a guest recorded, inside a track, reaches the others with its sound.
    let wave: Vec<_> = (0..20000).map(|i| [(i as f32 * 0.03).sin() * 0.3, 0.]).collect();
    let take = Track::sample("Take 2".into(), wave.clone(), 44100, 106., 2.);
    a[1].put_audio(take, Some(2));
    done(&mut a[1]);
    a[1].changed = false;
    run(&mut a, "the take", same);
    for s in &a {
        let c = s.p.tracks[2].clips.last().unwrap();
        assert!(*c.source.as_ref().unwrap().audio == wave);
        s.p.validate().unwrap();
    }
}
#[test]
fn undo_takes_back_only_what_is_mine() {
    let mut a = party(2);
    a[0].p.tracks[1].level = 0.2;
    done(&mut a[0]);
    run(&mut a, "the level", same);
    a[1].p.tracks[1].pan = 0.7;
    a[1].p.tracks[2].clips.push(Clip::new(32., 16., 0));
    done(&mut a[1]);
    run(&mut a, "the pan", same);
    a[0].co_undo(false);
    run(&mut a, "the undo", same);
    assert_ne!(a[1].p.tracks[1].level, 0.2);
    assert_eq!(a[0].p.tracks[1].pan, 0.7);
    a[0].co_undo(true);
    a[1].co_undo(false);
    run(&mut a, "both", same);
    assert_eq!((a[1].p.tracks[1].level, a[0].p.tracks[1].pan), (0.2, 0.));
    // A whole track comes back with everything in it.
    let (notes, clips) = (a[0].p.tracks[3].patterns[0].len(), a[0].p.tracks[3].clips.len());
    a[1].p.tracks.remove(3);
    done(&mut a[1]);
    run(&mut a, "the removal", same);
    assert_eq!(a[0].p.tracks.len(), 6);
    a[1].co_undo(false);
    run(&mut a, "the return", same);
    let t = a[0].p.tracks.iter().find(|t| t.name == "Sub Bass").unwrap();
    assert_eq!((t.patterns[0].len(), t.clips.len()), (notes, clips));
}
#[test]
fn what_i_hold_stays_in_my_hand() {
    let mut a = party(2);
    a[1].select(3);
    a[1].note = Some(2);
    a[1].nav.note_ids = [1, 2].into();
    a[1].clip = Some(0);
    let (id, held) = (a[1].p.tracks[3].id, a[1].p.tracks[3].patterns[0][2]);
    let mut t = Track::new(Sound::Keys, 1);
    t.name = "Above".into();
    a[0].p.tracks.insert(1, t);
    // The order of the notes is not the same everywhere.
    let first = a[1].p.tracks[3].patterns[0][0];
    a[0].p.tracks[4].patterns[0].retain(|n| (n.at, n.key) != (first.at, first.key));
    done(&mut a[0]);
    run(&mut a, "the change", same);
    let s = &a[1];
    assert_eq!((s.sel, s.p.tracks[s.sel].id, s.clip), (4, id, Some(0)));
    let n = s.p.tracks[4].patterns[0][s.note.unwrap()];
    assert_eq!((n.at, n.key), (held.at, held.key));
    assert_eq!(s.nav.note_ids.len(), 2);
    // In the middle of a drag nothing moves, and after it everything is there.
    a[1].history = true;
    a[0].p.tracks[0].level = 0.11;
    done(&mut a[0]);
    let ctx = Context::default();
    for _ in 0..20 {
        a.iter_mut().for_each(|s| s.co_step(&ctx));
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_ne!(a[1].p.tracks[0].level, 0.11);
    a[1].history = false;
    run(&mut a, "the rest", same);
    assert_eq!(a[1].p.tracks[0].level, 0.11);
}
#[test]
fn two_ways_never_close_a_circle() {
    let mut a = party(2);
    a[0].p.tracks[0].routing.sends = vec![(1, 0.5, false)];
    a[1].p.tracks[1].routing.sends = vec![(0, 0.5, false)];
    a[1].p.tracks[2].routing.cut = true;
    a[1].p.tracks[2].icon = crate::badge::find("rocket");
    a.iter_mut().for_each(done);
    run(&mut a, "the ways", |a| a.iter().all(|s| !s.co.due && s.co.pending.is_empty()) && a[0].co.truth == a[1].co.truth && doc::sum(&a[0].co.mirror) == doc::sum(&a[1].co.mirror));
    a.iter().for_each(|s| s.p.validate().unwrap());
    assert_eq!(crate::badge::name(a[0].p.tracks[2].icon), "rocket");
    assert!(a[0].p.tracks[2].routing.cut && !a[0].p.tracks[3].routing.cut);
}
#[test]
fn a_song_i_was_in_is_remembered() {
    let mut a = party(2);
    let code = a[0].co.code().unwrap();
    let ctx = Context::default();
    assert!(a[1].co_shared().is_empty());
    for _ in 0..2 {
        a[1].co.came = Some(format!("Come in: {code}"));
        a[1].co_step(&ctx);
        a[1].co_step(&ctx);
    }
    // Once in the list, also after the second time, and it leads to the same place.
    let list = a[1].co_shared();
    assert_eq!((list.len(), &*list[0].host, &list[0].title), (1, "Bia", &a[1].p.title));
    assert_eq!(read_invite(&list[0].code), read_invite(&code));
    a[1].co_leave();
    assert_eq!(a[1].co_shared().len(), 1);
    assert!(a[0].co_shared().is_empty(), "the own song is in the other list");
}
#[test]
fn everybody_has_recording_channels_of_their_own() {
    let mut a = party(3);
    let settled = |s: &mut Studio| {
        s.changed = false;
        done(s);
    };
    let on = |s: &Studio| s.p.tracks.iter().enumerate().filter(|(_, t)| t.rec).map(|(i, _)| i).collect::<Vec<_>>();
    for (k, i) in [(0, 0), (1, 2), (2, 2)] {
        a[k].arm_track(i);
        settled(&mut a[k]);
    }
    a[1].p.tracks[2].level = 0.37;
    a[0].p.tracks[2].name = "Kin".into();
    a.iter_mut().for_each(settled);
    run(&mut a, "the changes", |a| same(a) && a.iter().all(|s| s.p.tracks[2].level == 0.37 && s.p.tracks[2].name == "Kin"));
    assert_eq!([on(&a[0]), on(&a[1]), on(&a[2])], [vec![0], vec![2], vec![2]]);
    // One goes out. The others keep theirs, and each take goes to its own.
    a[2].arm_track(2);
    settled(&mut a[2]);
    for s in &mut a[..2] {
        s.sel = 3;
        s.new_take();
        settled(s);
    }
    // Tracks of the same moment are put in order by each on their own, so "order" alone may differ.
    let order = doc::Key::Song("order".into());
    let level = |s: &Studio| doc::diff(&s.co.mirror, &s.co.truth).iter().all(|(k, _)| *k == order);
    run(&mut a, "the takes", |a| {
        a.iter().all(|s| !s.co.due && s.co.pending.is_empty() && s.co.mirror == a[0].co.mirror && level(s) && s.p.tracks.len() == 9)
    });
    assert_eq!([on(&a[0]), on(&a[1]), on(&a[2])], [vec![0], vec![2], vec![]]);
    for s in &a {
        let mut to: Vec<_> = s.p.tracks[7..].iter().map(|t| t.routing.parent).collect();
        to.sort();
        assert_eq!(to, [Some(0), Some(2)]);
    }
    // What version 1.6.6 sends changes nothing here, and everybody still has the same list.
    let id = a[0].p.tracks[3].id;
    let lane = doc::json(&(crate::project::REC, 0f32, 1f32, [[0f32, 1f32]]));
    a[1].co.truth.insert(doc::Key::Track(id, format!("lane0/{}", crate::project::REC)), lane);
    a[1].co_bring();
    assert!(!a[1].p.tracks[3].rec && level(&a[1]));
    assert_eq!(on(&a[1]), [2]);
}
#[test]
fn a_stranger_cannot_reach_files() {
    let mut a = party(2);
    let evil = [r"\\server\share\x.vst3", r"C:\Windows\evil.vst3", r"C:\Program Files\Common Files\VST3\..\..\evil.vst3"];
    for e in evil {
        a[1].p.tracks[0].inserts.push(Insert { path: e.into(), name: "X".into(), enabled: true, wet: 1., ..Default::default() });
    }
    done(&mut a[1]);
    run(&mut a, "the effects", |a| a[0].p.tracks[0].inserts.len() == 3);
    for s in &a[0].p.tracks[0].inserts {
        assert_eq!(s.path.parent().unwrap(), Path::new(crate::PLUGINS));
        assert!(s.live.is_none());
    }
    // A wrong invite never gets in.
    let mut net = net::desk(2).into_iter();
    let mut b = [studio(net.next().unwrap(), false), studio(net.next().unwrap(), true)];
    b[1].co.token = [7; 16];
    run(&mut b, "the refusal", |b| b[1].co.trouble.contains("not let in"));
    assert!(b[0].co.knocking.is_empty() && !b[0].co.live && b[1].p.tracks.is_empty());
}
// Through the real network: cargo test real_way -- --ignored
#[test]
#[ignore]
fn the_real_way() {
    let ctx = Context::default();
    let mut host = studio(net::desk(1).remove(0), false);
    let i = host.co.invite.clone().unwrap();
    host.co.net = Some(Net::open(i.key, None, || {}));
    let mut guest = studio(net::desk(1).remove(0), true);
    guest.co.guest = false;
    let mut a = [host, guest];
    let clock = Instant::now();
    let mut wait = |a: &mut [Studio; 2], what: &str, ready: &dyn Fn(&[Studio; 2]) -> bool| {
        while !ready(a) {
            a.iter_mut().for_each(|s| s.co_step(&ctx));
            assert!(clock.elapsed().as_secs() < 50, "{what}");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        println!("{what} after {:?}", clock.elapsed());
    };
    wait(&mut a, "online", &|a| a[0].co.online);
    let code = i.code();
    println!("{} letters", code.len());
    assert!(a[1].co_join(&code, &Context::default()));
    wait(&mut a, "knock", &|a| !a[0].co.knocking.is_empty());
    a[0].co_answer(1, true);
    wait(&mut a, "song", &|a| same(a));
    for k in 0..3 {
        a[k % 2].p.tracks[0].level = 0.1 + k as f32 * 0.1;
        done(&mut a[k % 2]);
        wait(&mut a, "change", &|a| same(a) && a[0].p.tracks[0].level == a[1].p.tracks[0].level);
    }
    a[1].co_leave();
    wait(&mut a, "leaving", &|a| a[0].co.people.len() == 1);
}
// Clicks on what is written on the screen, the way a person does.
struct Eyes {
    ctx: Context,
    time: f64,
}
impl Eyes {
    fn new() -> Self {
        let ctx = Context::default();
        ctx.set_fonts(crate::fonts(""));
        Self { ctx, time: 1. }
    }
    fn frame(&mut self, s: &mut Studio, events: Vec<Event>) -> FullOutput {
        self.time += 0.1;
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1400., 900.))), time: Some(self.time), events, ..Default::default() };
        self.ctx.clone().run(input, |ctx| {
            TopBottomPanel::top("bar").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    s.co_menu(ui);
                    s.co_faces(ui);
                });
            });
            s.co_step(ctx);
            s.co_window(ctx);
            s.question_window(ctx);
        })
    }
    fn find(out: &FullOutput, text: &str) -> Option<Pos2> {
        fn look(s: &Shape, text: &str) -> Option<Pos2> {
            match s {
                // The colored dots of the people.
                Shape::Circle(c) if text == "●●" && c.radius < 6. && c.center.y < 40. => Some(c.center),
                Shape::Text(t) if if text == "Leave" { t.galley.text() == text } else { t.galley.text().contains(text) } => Some(t.pos + t.galley.rect.center().to_vec2()),
                Shape::Vec(v) => v.iter().rev().find_map(|s| look(s, text)),
                _ => None,
            }
        }
        out.shapes.iter().rev().find_map(|s| look(&s.shape, text))
    }
    fn sees(&mut self, s: &mut Studio, text: &str) -> bool {
        (0..3).for_each(|_| drop(self.frame(s, vec![])));
        Self::find(&self.frame(s, vec![]), text).is_some()
    }
    fn click(&mut self, s: &mut Studio, text: &str) -> Vec<OutputCommand> {
        (0..3).for_each(|_| drop(self.frame(s, vec![])));
        let at = Self::find(&self.frame(s, vec![]), text).unwrap_or_else(|| panic!("{text} is not on the screen"));
        let press = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        self.frame(s, vec![Event::PointerMoved(at)]);
        self.frame(s, vec![press(true)]);
        let out = self.frame(s, vec![press(false)]);
        self.frame(s, vec![]);
        out.platform_output.commands
    }
}
#[test]
fn every_button_answers() {
    // A window that waits for itself never comes back, and neither would this test.
    let over = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let seen = over.clone();
    struct Over(Arc<std::sync::atomic::AtomicBool>);
    impl Drop for Over {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
    let _over = Over(over);
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(40));
        if !seen.load(std::sync::atomic::Ordering::Relaxed) {
            eprintln!("the window hangs");
            std::process::abort();
        }
    });
    let mut a: Vec<Studio> = net::desk(2).into_iter().enumerate().map(|(k, n)| studio(n, k > 0)).collect();
    let token = a[0].co.invite.as_ref().unwrap().token;
    a.iter_mut().for_each(|s| s.co.token = token);
    run(&mut a, "the knock", |a| a[0].co.knocking.len() == 1);
    let (mut host, mut guest) = (Eyes::new(), Eyes::new());
    host.click(&mut a[0], "Let in");
    run(&mut a, "the song", same);
    let code = a[0].co.code().unwrap();
    let copied = |c: Vec<OutputCommand>| c.iter().any(|c| matches!(c, OutputCommand::CopyText(t) if *t == code));
    host.click(&mut a[0], "Project");
    assert!(copied(host.click(&mut a[0], "Copy invite")));
    host.click(&mut a[0], "●●");
    assert!(host.sees(&mut a[0], "In the song now") && host.sees(&mut a[0], "Ana"));
    host.click(&mut a[0], "Co-op…");
    assert!(a[0].co.open && host.sees(&mut a[0], "In the song now"));
    // By now the button no longer says that it was copied.
    host.time += 5.;
    assert!(copied(host.click(&mut a[0], "Copy invite")));
    assert!(host.sees(&mut a[0], "Copied!"));
    // Pasting something else, and the own invite.
    for (text, answer) in [("hello", "not a whole invite"), (&code[..], "your own invite")] {
        host.click(&mut a[0], "Paste the invite here");
        host.frame(&mut a[0], vec![Event::Paste(text.into())]);
        assert!(host.sees(&mut a[0], answer), "{text}");
    }
    a[0].prefs.nick = "Rik".into();
    a[0].co_rename();
    a[1].co.open = true;
    run(&mut a, "the name", |a| a[1].co.people.iter().any(|p| p.name == "Rik"));
    assert!(guest.sees(&mut a[1], "You are in the song of your friend"));
    // The question is a window of Rustle, and "Cancel" leaves everything as it is.
    for (button, guest_still) in [("Cancel", true), ("Leave", false)] {
        guest.click(&mut a[1], "Leave the song");
        assert!(a[1].question.is_some() && guest.sees(&mut a[1], "Your copy stays open"));
        guest.click(&mut a[1], button);
        assert!(a[1].question.is_none() && a[1].co.guest == guest_still);
    }
    host.click(&mut a[0], "Send away");
    // The pretended net does not tell the host that somebody left.
    run(&mut a, "the farewell", |a| !a[1].co.guest);
    host.click(&mut a[0], "Make a new invite");
    // The new one is made when the net opens again, which tests do not do.
    assert_ne!(a[0].co.code().as_ref(), Some(&code));
    host.click(&mut a[0], "Friends with the invite can ask to enter");
    assert!(a[0].prefs.no_coop);
}
#[test]
fn the_way_only_goes_forward() {
    let mut w = Way::new(2.);
    let back = |w: &mut Way, s: f32| w.begun = Instant::now() - std::time::Duration::from_secs_f32(s);
    let mut last = 0.;
    for s in [0., 0.5, 1.5, 1.9, 2.5, 9., 90.] {
        back(&mut w, s);
        let (k, left) = w.look(true);
        assert!(k >= last && k < 0.61 && left.is_some() == (s < 2.), "{s}: {k} {left:?}");
        last = k;
    }
    w.there = true;
    assert_eq!(w.look(true), (0.7, None));
    w.coming = Some((Instant::now() - std::time::Duration::from_secs(1), 50, 100));
    let (k, left) = w.look(true);
    assert!(k > 0.8 && k < 0.9 && (left.unwrap() - 1.).abs() < 0.1);
}
// Needs the internet. With RUSTLE_LOOSE_COM it shows how it was before.
#[test]
#[ignore]
fn windows_is_held_while_it_answers() {
    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(reserved: *mut std::ffi::c_void, model: u32) -> i32;
        fn CoUninitialize();
    }
    let until = Instant::now() + std::time::Duration::from_secs(25);
    let others: Vec<_> = (0..3)
        .map(|k| {
            std::thread::spawn(move || {
                while Instant::now() < until {
                    unsafe { CoInitializeEx(std::ptr::null_mut(), 0) };
                    std::thread::sleep(std::time::Duration::from_millis(3 + k * 4));
                    unsafe { CoUninitialize() };
                    std::thread::sleep(std::time::Duration::from_millis(5 + k * 3));
                }
            })
        })
        .collect();
    while Instant::now() < until {
        let all: Vec<_> = (0..4).map(|_| Net::open(secret(), None, || {})).collect();
        std::thread::sleep(std::time::Duration::from_millis(900));
        drop(all);
    }
    others.into_iter().for_each(|t| t.join().unwrap());
}
#[test]
fn others_see_the_box_i_draw() {
    let mut a = party(2);
    let id = a[0].p.tracks[2].id;
    let show = |s: &mut Studio, corner| {
        s.co.mine = net::Place { view: 1, track: id, x: 9., y: 0.5, corner, ..Default::default() };
    };
    let ctx = Context::default();
    for (from, to) in [(1, 0), (0, 1)] {
        for corner in [Some((id, 4., 0.2)), None] {
            let who = a[from].co.me;
            let clock = Instant::now();
            while a[to].co.places.get(&who).is_none_or(|s| s.at.corner != corner || s.at.x != 9.) {
                show(&mut a[from], corner);
                a.iter_mut().for_each(|s| s.co_step(&ctx));
                assert!(clock.elapsed().as_secs() < 5, "{corner:?} never came");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    }
}
#[test]
fn four_people_and_no_more() {
    let mut a: Vec<Studio> = net::desk(5).into_iter().enumerate().map(|(k, n)| studio(n, k > 0)).collect();
    let token = a[0].co.invite.as_ref().unwrap().token;
    a.iter_mut().for_each(|s| s.co.token = token);
    run(&mut a, "the knock", |a| a[0].co.knocking.len() == 4);
    (1..5).for_each(|k| a[0].co_answer(k, true));
    run(&mut a, "the answer", |a| !a[4].co.guest && same(&a[..4]));
    assert!(a[4].co.trouble.contains("full") && a[4].landing);
    assert_eq!(a[0].co.people.len(), 4);
}
#[test]
fn a_plugin_that_is_not_here_is_known() {
    let mut a = party(2);
    a[0].p.tracks[0].inserts.push(crate::host::Insert { path: "Z:/nowhere/Pro-Q 4.vst3".into(), name: "Pro-Q 4".into(), ..crate::native::Kind::Delay.insert() });
    done(&mut a[0]);
    let clock = Instant::now();
    let ctx = Context::default();
    let id = a[0].p.tracks[0].id;
    let slot = a[0].p.tracks[0].inserts.len() - 1;
    while !a[1].co.lacks(id, slot) {
        a.iter_mut().for_each(|s| s.co_step(&ctx));
        assert!(clock.elapsed().as_secs() < 8, "nobody noticed");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!a[1].co.lacks(id, slot + 1));
}
#[test]
fn a_pointer_glides_over_the_whole_window() {
    use super::view::Seen;
    let mut s = Seen::default();
    let mut look = |s: &mut Seen, view, to: Pos2, n: usize| -> Vec<Pos2> {
        s.go(net::Place { view, x: 1., y: 1., ..Default::default() });
        (0..n).map(|k| {
            s.aim(Some(to));
            s.glide(1. + k as f64 * 0.016, 0.016).0
        }).collect()
    };
    look(&mut s, 1, pos2(300., 200.), 40);
    let way = look(&mut s, 4, pos2(300., 800.), 40);
    assert!(way[0].y < 400. && way.windows(2).all(|w| w[1].y >= w[0].y && w[1].y - w[0].y < 200.), "{way:?}");
    assert!((way[39].y - 800.).abs() < 1.);
}
// Somebody records, and the others see it grow until the sound is there.
#[test]
fn a_recording_is_seen_while_it_runs() {
    let mut a = party(3);
    a[1].new_take();
    done(&mut a[1]);
    a[1].changed = false;
    run(&mut a, "the empty lane", |a| same(a) && a[2].p.tracks.len() == 8);
    let lane = a[1].recording_lane;
    let id = a[1].p.tracks[lane].id;
    let grow = |s: &mut Studio, to: usize| {
        for k in s.record_peaks.len()..to {
            s.record_peaks.push([-0.25, (k as f32 / 1000.).min(1.)]);
        }
        std::thread::sleep(std::time::Duration::from_millis(70));
        s.co_tape_out(48000, 4.);
    };
    let long = |s: &Studio| s.co.tapes.get(&1).map_or(0, |t| t.seen().2.len());
    grow(&mut a[1], 161);
    grow(&mut a[1], 401);
    run(&mut a, "the first marks", |a| long(&a[0]) == 50 && long(&a[2]) == 50);
    assert_eq!(long(&a[1]), 0);
    let (track, at, marks) = a[2].co.tapes[&1].seen();
    assert!((track, at) == (id, 4.) && marks[49][1] > marks[1][1] && marks[3][0] == -31);
    let wave: Vec<_> = (0..20000).map(|i| [(i as f32 * 0.03).sin() * 0.3, 0.]).collect();
    a[1].put_audio(Track::sample("Take".into(), wave, 48000, 106., 4.), Some(lane));
    done(&mut a[1]);
    a[1].changed = false;
    run(&mut a, "the take", |a| same(a) && a.iter().all(|s| long(s) == 0));
    assert!(a[2].p.tracks.iter().any(|t| t.id == id && t.clips.len() == 1));
}
// The question at the door is not lost with the connection.
#[test]
fn a_knock_stays_until_it_is_answered() {
    let mut a: Vec<Studio> = net::desk(3).into_iter().enumerate().map(|(k, n)| studio(n, k > 0)).collect();
    let token = a[0].co.invite.as_ref().unwrap().token;
    a.iter_mut().for_each(|s| s.co.token = token);
    run(&mut a, "the knock", |a| a[0].co.knocking.len() == 2);
    let hello = |s: &mut Studio, who: u32, device: u8| {
        s.co_hear(net::In::Came(who, [device; 32]));
        s.co_hear(net::In::Got(who, net::Msg::Hello { token, name: "Ana".into() }));
    };
    let h = &mut a[0];
    h.co_hear(net::In::Left(1));
    h.co_hear(net::In::Left(2));
    assert_eq!(h.co.knocking.len(), 2);
    // Back again it is still one question.
    hello(h, 7, 1);
    assert!(h.co.knocking.len() == 2 && h.co.knocking.iter().any(|x| x.0 == 7) && h.co.away.len() == 1);
    // A yes while the friend is away counts for the next time.
    h.co_answer(2, true);
    assert!(h.co.knocking.len() == 1 && h.co.entering.is_empty());
    hello(h, 8, 2);
    assert!(h.co.knocking.len() == 1 && h.co.entering.iter().any(|x| x.0 == 8));
    // A no does not.
    h.co_hear(net::In::Left(7));
    h.co_answer(7, false);
    assert!(h.co.knocking.is_empty() && h.co.away.is_empty());
    hello(h, 9, 1);
    assert_eq!(h.co.knocking.len(), 1);
}
// What somebody drags moves for the others while it is dragged, and is one step for undo.
#[test]
fn a_drag_is_seen_while_it_goes_on() {
    let mut a = party(3);
    let (i, j) = a[0].p.tracks.iter().enumerate().find_map(|(i, t)| Some((i, t.clips.iter().position(|_| true)?))).unwrap();
    let before = a[1].p.tracks[i].clips[j].clone();
    let steps = a[1].co.undo.len();
    a[1].history = true;
    for k in 1..=4 {
        let c = &mut a[1].p.tracks[i].clips[j];
        (c.gain, c.fade, c.out) = (1. - 0.1 * k as f32, 0.3 * k as f32, 0.2 * k as f32);
        a[1].p.tracks[i].level = 0.2 * k as f32;
        a[1].co.stirred = true;
        let (want, level) = (a[1].p.tracks[i].clips[j].clone(), a[1].p.tracks[i].level);
        run(&mut a, "the drag", |a| [0, 2].iter().all(|s| {
            let t = &a[*s].p.tracks[i];
            // The order of the clips is not the same everywhere.
            t.level == level && t.clips.iter().any(|c| (c.at, c.gain, c.fade, c.out) == (want.at, want.gain, want.fade, want.out))
        }));
        assert!(a[1].history && a[1].co.undo.len() == steps);
    }
    a[1].history = false;
    done(&mut a[1]);
    run(&mut a, "the end", same);
    assert_eq!(a[1].co.undo.len(), steps + 1);
    a[1].co_undo(false);
    run(&mut a, "the undo", |a| same(a) && a.iter().all(|s| s.p.tracks[i].clips.iter().any(|c| (c.at, c.gain, c.fade) == (before.at, before.gain, before.fade))));
    // Two people drag at once, and everybody ends with both.
    a[1].history = true;
    a[2].history = true;
    a[1].p.tracks[0].level = 0.12;
    a[2].p.tracks[1].level = 0.34;
    (a[1].co.stirred, a[2].co.stirred) = (true, true);
    run(&mut a, "both", |a| (a[0].p.tracks[0].level, a[0].p.tracks[1].level) == (0.12, 0.34));
    (a[1].history, a[2].history) = (false, false);
    done(&mut a[1]);
    done(&mut a[2]);
    run(&mut a, "the end of both", |a| same(a) && a.iter().all(|s| (s.p.tracks[0].level, s.p.tracks[1].level) == (0.12, 0.34)));
}
// How long one look at a large song takes, as it is done while somebody drags.
#[test]
fn a_look_at_a_large_song_is_short() {
    let mut a = party(2);
    for k in 0..40 {
        let mut t = Track::new(Sound::Keys, k % 8);
        t.patterns[0] = (0..600usize).map(|n| Note::new(n as f32 * 0.5, 40 + (n % 40) as u8)).collect();
        t.clips = (0..60).map(|n| Clip::new(n as f32 * 16., 16., 0)).collect();
        a[1].p.tracks.push(t);
    }
    done(&mut a[1]);
    run(&mut a, "the song", same);
    a[1].history = true;
    a[1].p.tracks[3].level = 0.5;
    a[1].co.stirred = true;
    a[1].co_flow();
    let cost = a[1].co.flow.unwrap().1;
    println!("{cost:?}");
    assert!(cost.as_millis() < 400, "{cost:?}");
    run(&mut a, "the level", |a| a[0].p.tracks[3].level == 0.5);
}
// An AI works for one friend while another one moves and removes tracks.
#[test]
fn an_ai_and_friends_work_together() {
    use crate::mcp::Step;
    use serde_json::json;
    let now = |s: &mut Studio, tool: &str, args| match s.ai_call(tool, &args) {
        Ok(Step::Done(v)) => Ok(v),
        Ok(Step::Later(_)) => panic!("{tool} takes a while"),
        Err(e) => Err(e),
    };
    let mut a = party(3);
    let names: Vec<String> = a[1].p.tracks.iter().map(|t| t.name.clone()).collect();
    now(&mut a[1], "get_song", json!({})).unwrap();
    // What the AI does reaches everybody, as does what a friend does in the same moment.
    now(&mut a[1], "edit_track", json!({"track": 2, "level_db": -20})).unwrap();
    now(&mut a[1], "add_track", json!({"name": "Robot", "instrument": "Soft Rhodes"})).unwrap();
    now(&mut a[1], "write_notes", json!({"track": "Robot", "notes": [[0, 60], [4, 64]], "play_at": [0]})).unwrap();
    a[1].changed = false;
    done(&mut a[1]);
    a[2].p.tracks[0].pan = -0.5;
    done(&mut a[2]);
    run(&mut a, "both", |a| same(a) && a.iter().all(|s| s.p.tracks[0].pan == -0.5 && s.p.tracks.iter().any(|t| t.name == "Robot" && t.patterns[0].len() == 2)));
    assert!(a.iter().all(|s| s.p.tracks[1].level < 0.15));
    // A number means another track once a friend took one away. The AI is told, once.
    a[1].ai.held = Some(2);
    a[0].drop_track(0);
    done(&mut a[0]);
    run(&mut a, "the removal", |a| same(a) && a[1].p.tracks.len() == names.len());
    assert_eq!(a[1].ai.held, Some(1), "longer work stays with its track");
    let before = doc::sum(&a[1].co.mirror);
    let e = now(&mut a[1], "edit_track", json!({"track": 2, "mute": true})).unwrap_err();
    assert!(e.contains(&format!("2 {}", names[2])), "{e}");
    assert!(before == doc::sum(&a[1].co.mirror) && !a[1].p.tracks[1].mute);
    now(&mut a[1], "edit_track", json!({"track": 2, "mute": true})).unwrap();
    assert!(a[1].p.tracks[1].mute && a[1].p.tracks[1].name == names[2]);
    a[1].changed = false;
    done(&mut a[1]);
    run(&mut a, "the mute", |a| same(a));
    assert_eq!(a.iter().filter(|s| s.p.tracks[1].mute).count(), 1, "a mute is for oneself");
    // The same for the clips of a track.
    let i = a[1].p.tracks.iter().position(|t| t.clips.len() > 1).unwrap();
    now(&mut a[1], "get_song", json!({})).unwrap();
    let id = a[1].p.tracks[i].id;
    let first = a[1].p.tracks[i].clips[0].at;
    let t = a[0].p.tracks.iter_mut().find(|t| t.id == id).unwrap();
    t.clips.retain(|c| c.at != first);
    done(&mut a[0]);
    let n = a[1].p.tracks[i].clips.len() - 1;
    run(&mut a, "the clip", |a| same(a) && a[1].p.tracks[i].clips.len() == n);
    assert!(now(&mut a[1], "edit_clip", json!({"track": i + 1, "clip": 1, "delete": true})).is_err());
    assert_eq!(a[1].p.tracks[i].clips.len(), n);
    now(&mut a[1], "edit_clip", json!({"track": i + 1, "clip": 1, "delete": true})).unwrap();
    assert_eq!(a[1].p.tracks[i].clips.len(), n - 1);
}
// Both friends and the host have an AI of their own, and all of them work at once.
#[test]
fn several_ais_share_a_song() {
    use crate::mcp::Step;
    use serde_json::json;
    fn now(s: &mut Studio, tool: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
        let r = match s.ai_call(tool, &args) {
            Ok(Step::Done(v)) => Ok(v),
            Ok(Step::Later(_)) => panic!("{tool} takes a while"),
            Err(e) => Err(e),
        };
        if s.changed {
            s.changed = false;
            done(s);
        }
        r
    }
    // Tracks that were added at the same moment are put in order by each on their own, so what
    // counts is that everybody has the same song.
    let equal = |a: &[Studio]| a.iter().all(|s| {
        !s.co.due && s.co.pending.is_empty() && s.co.queue.is_empty() && s.co.mirror == a[0].co.mirror && s.co.truth == a[0].co.truth
            && s.p.tracks.iter().map(|t| t.id).eq(a[0].p.tracks.iter().map(|t| t.id))
    });
    let mut a = party(3);
    run(&mut a, "the list of people", |a| a.iter().all(|s| s.co.people.len() == 3));
    assert!(now(&mut a[1], "get_song", json!({})).unwrap()["friends"].as_array().unwrap().len() == 2);
    for round in 0..6 {
        for k in 0..3 {
            let name = format!("AI {k} {round}");
            now(&mut a[k], "add_track", json!({"name": name, "instrument": "Soft Rhodes"})).unwrap();
            now(&mut a[k], "write_notes", json!({"track": name, "notes": [[0, 60 + k], [4, 64]], "play_at": [0, 16]})).unwrap();
            // All of them turn another knob of the same track.
            let args = [json!({"track": "AI 0 0", "level_db": -(round as i32)}), json!({"track": "AI 0 0", "pan": 0.1 * round as f32}), json!({"track": "AI 0 0", "mute": round % 2 == 0})];
            if round > 0 {
                now(&mut a[k], "edit_track", args[k].clone()).unwrap();
            }
        }
        run(&mut a, "the round", |a| equal(a) && a.iter().all(|s| s.p.tracks.iter().filter(|t| t.name.starts_with("AI ")).count() == 3 * (round + 1)));
    }
    for s in &a {
        s.p.validate().unwrap();
        assert!(s.p.tracks.iter().filter(|t| t.name.starts_with("AI ")).all(|t| t.patterns[0].len() == 2 && t.clips.len() == 2));
        let t = s.p.tracks.iter().find(|t| t.name == "AI 0 0").unwrap();
        assert!((t.pan - 0.5).abs() < 1e-3 && (t.level - 10f32.powf(-5. / 20.)).abs() < 0.01, "{} {} {}", t.pan, t.mute, t.level);
    }
    // Each takes back and repeats only its own.
    let pan = |s: &Studio| s.p.tracks.iter().find(|t| t.name == "AI 0 0").unwrap().pan;
    let v = now(&mut a[1], "undo", json!({})).unwrap();
    assert_eq!(v["steps"], 1, "{v}");
    run(&mut a, "the undo", |a| equal(a) && a.iter().all(|s| (pan(s) - 0.4).abs() < 1e-3));
    let v = now(&mut a[1], "undo", json!({"redo": true})).unwrap();
    assert_eq!(v["steps"], 1, "{v}");
    run(&mut a, "the redo", |a| equal(a) && a.iter().all(|s| (pan(s) - 0.5).abs() < 1e-3));
    // No AI throws everybody out of the song.
    let e = now(&mut a[1], "new_song", json!({"title": "Other", "folder": "C:\\nowhere", "discard": true})).unwrap_err();
    assert!(e.contains("leave_friends") && a[1].co.live, "{e}");
}
// Two AIs write into the same pattern. The second one hears of it instead of wiping it out.
#[test]
fn no_ai_wipes_out_the_work_of_another() {
    use crate::mcp::Step;
    use serde_json::json;
    fn now(s: &mut Studio, tool: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
        let r = s.ai_call(tool, &args).map(|r| match r { Step::Done(v) => v, _ => panic!("{tool} takes a while") });
        if std::mem::take(&mut s.changed) {
            done(s);
        }
        r
    }
    let mut a = party(3);
    run(&mut a, "the list of people", |a| a.iter().all(|s| s.co.people.len() == 3));
    now(&mut a[0], "add_track", json!({"name": "Shared", "instrument": "Soft Rhodes"})).unwrap();
    now(&mut a[0], "write_notes", json!({"track": "Shared", "notes": [[0, 60]], "play_at": [0]})).unwrap();
    let count = |s: &Studio| s.p.tracks.iter().find(|t| t.name == "Shared").map_or(0, |t| t.patterns[0].len());
    run(&mut a, "the track", |a| same(a) && a.iter().all(|s| count(s) == 1));
    for s in &mut a {
        now(s, "get_song", json!({})).unwrap();
    }
    now(&mut a[1], "write_notes", json!({"track": "Shared", "pattern": 1, "notes": [[0, 60], [4, 62], [8, 64]]})).unwrap();
    run(&mut a, "the notes", |a| same(a) && a.iter().all(|s| count(s) == 3));
    let v = now(&mut a[2], "get_song", json!({})).unwrap();
    assert!(v["friends_work_on"].as_array().unwrap().iter().any(|t| t["name"] == "Shared" && t["friend"] == "Ana"), "{}", v["friends_work_on"]);
    // The host did not look again, so its AI is stopped once and nothing is lost.
    let mine = json!({"track": "Shared", "pattern": 1, "notes": [[0, 72]]});
    now(&mut a[0], "edit_track", json!({"track": "Shared", "pan": 0.2})).unwrap();
    let e = now(&mut a[0], "write_notes", mine.clone()).unwrap_err();
    assert!(e.contains("Ana") && count(&a[0]) == 3, "{e}");
    now(&mut a[0], "get_track", json!({"track": "Shared", "pattern": 1})).unwrap();
    now(&mut a[0], "write_notes", mine).unwrap();
    run(&mut a, "the last word", |a| same(a) && a.iter().all(|s| count(s) == 1));
    // What an AI did itself never stops it.
    now(&mut a[0], "write_notes", json!({"track": "Shared", "pattern": 1, "notes": [[0, 72], [4, 74]]})).unwrap();
}
// Recordings come and go, and a new one may lie where an old one was.
#[test]
fn a_new_recording_is_never_taken_for_an_old_one() {
    let mut d = Desk::default();
    for k in 0..200u32 {
        let a: Audio = Arc::new(vec![[k as f32; 2]; 50].into());
        assert_eq!(d.sum(&a), None, "recording {k}");
        d.keep(&a, [7; 32]);
    }
}
#[test]
fn a_take_survives_the_loss_of_its_track() {
    let mut a = party(2);
    a[1].new_take();
    done(&mut a[1]);
    a[1].changed = false;
    run(&mut a, "the empty lane", same);
    let gone = a[1].recording_lane;
    let n = a[0].p.tracks.len();
    a[0].drop_track(gone);
    done(&mut a[0]);
    run(&mut a, "the loss", |a| same(a) && a[1].p.tracks.len() == n - 1);
    let first = a[1].p.tracks[0].clips.len();
    let lane = a[1].recording_lane;
    a[1].put_audio(Track::sample("Take".into(), vec![[0.2; 2]; 9000], 48000, 106., 4.), Some(lane));
    assert_eq!((a[1].p.tracks.len(), a[1].p.tracks[0].clips.len()), (n, first));
}
#[test]
fn a_sound_that_a_friend_adds_arrives_whole() {
    let mut all = party(3);
    let wave: Vec<_> = (0..60000).map(|i| [(i as f32 * 0.03).sin() * 0.4, (i as f32 * 0.07).cos() * 0.1234567]).collect();
    let t = Track::sample("Guitar".into(), wave.clone(), 44100, 120., 0.);
    all[1].p.tracks.push(t);
    *net::LOSE.lock().unwrap() = Some(doc::audio_sum(&wave));
    done(&mut all[1]);
    let ctx = Context::default();
    let clock = Instant::now();
    let mut seen = false;
    while !same(&all) || all.iter().any(|s| s.p.tracks.last().unwrap().name != "Guitar") {
        all.iter_mut().for_each(|s| s.co_step(&ctx));
        let t = all[0].p.tracks.last().unwrap();
        if t.name == "Guitar" && all[0].co_arriving(&t.audio).is_some() {
            seen = true;
        }
        assert!(clock.elapsed().as_secs() < 30, "the sound that was lost is asked for again");
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    assert!(seen, "the clip says that its sound is on the way");
    for s in &all {
        let t = s.p.tracks.last().unwrap();
        assert!(*t.audio == wave && s.co_arriving(&t.audio).is_none() && s.dirty);
    }
}
#[test]
fn a_song_closed_too_early_still_gets_its_sounds() {
    let mut all = party(2);
    let wave: Vec<_> = (0..50000).map(|i| [(i as f32 * 0.05).sin() * 0.3; 2]).collect();
    let real = Arc::new(wave.clone().into());
    let h = doc::audio_sum(&wave);
    // The host opened a song in which this sound had not arrived, and the friend has it.
    let mut t = Track::sample("Late".into(), store::hollow(h, wave.len()).to_vec(), 44100, 120., 0.);
    t.id = 0;
    all[0].p.tracks.push(t);
    all[1].co.keep(&real, h);
    done(&mut all[0]);
    run(&mut all, "the late sound", |a| same(a) && a.iter().all(|s| s.p.tracks.last().is_some_and(|t| t.name == "Late" && *t.audio == wave)));
}
#[test]
fn mute_and_solo_are_for_oneself() {
    let mut all = party(3);
    all[1].p.tracks[0].mute = true;
    all[1].p.tracks[1].solo = true;
    done(&mut all[1]);
    // Something that is shared, on the same track, goes after it.
    all[1].p.tracks[0].level = 0.37;
    done(&mut all[1]);
    run(&mut all, "the volume", |a| same(a) && a.iter().all(|s| s.p.tracks[0].level == 0.37));
    let heard = |s: &Studio| (s.p.tracks[0].mute, s.p.tracks[1].solo);
    assert_eq!([heard(&all[0]), heard(&all[1]), heard(&all[2])], [(false, false), (true, true), (false, false)]);
    // What a friend does on that track leaves the own mute alone.
    all[0].p.tracks[0].pan = 0.5;
    done(&mut all[0]);
    run(&mut all, "the pan", |a| same(a) && a.iter().all(|s| s.p.tracks[0].pan == 0.5));
    assert!(heard(&all[1]) == (true, true) && heard(&all[0]) == (false, false));
}
// The same song for all. The list may still name the place of a track that is gone.
fn alike(all: &[Studio]) -> bool {
    let quiet = |s: &Studio| !s.co.due && s.co.pending.is_empty() && s.co.queue.is_empty() && s.co.hollow.is_empty();
    all.iter().all(|s| quiet(s) && s.co.mirror == all[0].co.mirror && s.co.truth == all[0].co.truth)
}
// Three friends record, delete, move and take back at once, each with the whole window drawn.
#[test]
fn nobody_falls_out_after_a_take() {
    use eframe::App;
    let hand = std::thread::Builder::new().stack_size(16 << 20).spawn(|| {
        // RUSTLE_ROUNDS makes it look longer.
        let rounds = std::env::var("RUSTLE_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(4u32);
        for seed in 1..=rounds {
            let mut all = party(3);
            let mut dice = seed.wrapping_mul(0x9e37_79b9);
            let mut roll = move |n: usize| {
                dice ^= dice << 13;
                dice ^= dice >> 17;
                dice ^= dice << 5;
                (dice >> 7) as usize % n.max(1)
            };
            let eyes: Vec<Context> = (0..3).map(|_| Context::default()).collect();
            let mut own = eframe::Frame::_new_kittest();
            for s in &mut all {
                s.a = None;
                s.prefs.skip_updates = true;
                (s.landing, s.demo) = (false, false);
            }
            let mut taking = [false; 3];
            for step in 0..150 {
                let k = roll(3);
                let s = &mut all[k];
                let n = s.p.tracks.len();
                match roll(9) {
                    0 | 1 if !taking[k] => {
                        s.prefs.nested = roll(2) == 0 && n > 0;
                        s.select(roll(n));
                        s.new_take();
                        taking[k] = true;
                    }
                    0..=2 if taking[k] => {
                        // What the end of a recording does.
                        let long = [1, 300, 20_000, 200_000][roll(4)];
                        let t = Track::sample("Take".into(), (0..long).map(|i| [(i as f32 * 0.01).sin() * 0.3; 2]).collect(), 48000, s.p.bpm, roll(64) as f32);
                        let lane = s.recording_lane;
                        s.put_audio(t, Some(lane));
                        s.record_peaks.clear();
                        taking[k] = false;
                    }
                    3 if n > 2 => s.drop_track(roll(n)),
                    4 if n > 1 => s.reorder(roll(n), if roll(2) == 0 { 1 } else { -1 }),
                    5 => s.undo(roll(3) == 0),
                    6 if n > 0 => {
                        s.select(roll(n));
                        s.inspect_track(s.sel);
                    }
                    7 if n > 1 => s.choose_channel(roll(n), roll(n + 1)),
                    _ => s.tab = roll(3),
                }
                for (i, s) in all.iter_mut().enumerate() {
                    let time = Some(1. + step as f64 * 0.05);
                    let at = pos2(roll(1280) as f32, roll(760) as f32);
                    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 760.))), time, events: vec![Event::PointerMoved(at)], ..Default::default() };
                    let out = eyes[i].run(input, |ctx| s.update(ctx, &mut own));
                    let _ = eyes[i].tessellate(out.shapes, 1.);
                    s.p.validate().unwrap();
                }
            }
            // And in the end all have the same song.
            for n in 0..400 {
                for (i, s) in all.iter_mut().enumerate() {
                    s.inspect = false;
                    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 760.))), time: Some(20. + n as f64 * 0.05), ..Default::default() };
                    let _ = eyes[i].run(input, |ctx| s.update(ctx, &mut own));
                }
                if n > 5 && alike(&all) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(3));
            }
            assert!(alike(&all), "round {seed}");
        }
    });
    if let Err(e) = hand.unwrap().join() {
        std::panic::resume_unwind(e);
    }
}
#[test]
fn friends_hear_the_samples_and_read_the_notes() {
    use crate::native::{vault, Kind};
    let dir = std::env::temp_dir().join(format!("rustle-co-vault-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let wave = |f: f32| (0..9000).map(|i| [(i as f32 * f).sin() * 0.4; 2]).collect::<Vec<_>>();
    let write = |name: &str, x: &[[f32; 2]]| {
        let spec = hound::WavSpec { channels: 2, sample_rate: 44100, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
        let mut w = hound::WavWriter::create(dir.join(name), spec).unwrap();
        x.iter().flatten().for_each(|v| w.write_sample(*v).unwrap());
        w.finalize().unwrap();
    };
    let names: Vec<String> = (0..5).map(|k| format!("Hit {k}.wav")).collect();
    names.iter().enumerate().for_each(|(k, n)| write(n, &wave(0.01 * (k + 1) as f32)));
    write("Secret.wav", &wave(0.3));
    let mut all = party(3);
    let sampler = |files: &[String]| {
        let zones = files.iter().enumerate().map(|(k, f)| vault::Zone { file: dir.join(f).display().to_string(), lo: k as u8, hi: k as u8, ..Default::default() }).collect();
        let patch = vault::Patch { name: "Hits".into(), zones };
        let mut v = vault::ready(0);
        v[vault::INSTRUMENT] = vault::OWN as f32;
        let mut t = Track::new(Sound::Keys, 1);
        t.instrument = Some(Kind::Vault.restore(&vault::join(&v, Some(&serde_json::to_string(&patch).unwrap()))));
        t
    };
    // A guest brings an instrument of five samples.
    all[1].p.tracks.push(sampler(&names));
    done(&mut all[1]);
    let files = |s: &Studio| names.iter().filter(|n| s.co.files.here.values().len() >= 5 && !n.is_empty()).count();
    run(&mut all, "the samples", |a| same(a) && a.iter().all(|s| files(s) == 5));
    let data = all[2].p.tracks.last().unwrap().instrument.as_ref().unwrap().data.clone();
    for z in vault::patch(&data).unwrap().zones {
        let here = vault::real(&z.file);
        assert!(here != std::path::Path::new(&z.file) && std::fs::read(here).unwrap() == std::fs::read(&z.file).unwrap());
    }
    // Saving writes them beside the song of a friend, even when the first ones are gone.
    names.iter().for_each(|n| std::fs::remove_file(dir.join(n)).unwrap());
    assert!(vault::fetch(&data).wait().missing.is_empty());
    let song = dir.join("copy/Song.rustle");
    std::fs::create_dir_all(song.parent().unwrap()).unwrap();
    all[2].p.archive(&song).unwrap();
    let saved = std::fs::read_dir(song.with_file_name("Samples")).unwrap().flatten().filter(|f| f.file_name().to_string_lossy().starts_with("Vault-")).count();
    assert_eq!(saved, 5);
    // A name that somebody else wrote never makes this computer give a file away.
    all[2].co.files.tried.insert(dir.join("Secret.wav").display().to_string());
    all[2].p.tracks.push(sampler(&["Secret.wav".into()]));
    done(&mut all[2]);
    run(&mut all, "the name", |a| same(a) && a[0].p.tracks.len() == a[2].p.tracks.len());
    let ctx = Context::default();
    for _ in 0..40 {
        all.iter_mut().for_each(|s| s.co_step(&ctx));
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(all.iter().all(|s| s.co.files.here.values().all(|p| !p.ends_with("Secret.wav"))));

    // Two people write into the notes at the same moment.
    let steps = all[0].co.undo.len();
    let put = |s: &mut Studio, text: &str| {
        let text = format!("{}\n{text}", s.notes.text().trim_end());
        s.notes.add(&text[text.rfind('\n').unwrap() + 1..]);
    };
    put(&mut all[0], "- [ ] Mix the bass");
    run(&mut all, "the first line", |a| same(a) && a.iter().all(|s| s.notes.text().contains("bass")));
    put(&mut all[1], "- From Ana");
    put(&mut all[2], "- From Leo");
    run(&mut all, "both lines", |a| same(a) && a.iter().all(|s| ["bass", "Ana", "Leo"].iter().all(|w| s.notes.text().contains(w))));
    assert!(all.iter().all(|s| s.notes.text() == all[0].notes.text()));
    assert_eq!(all[0].co.undo.len(), steps, "Ctrl Z of the song leaves the notes alone");
    std::fs::remove_dir_all(&dir).unwrap();
}
// Where the time goes when a friend works in a song like a real one.
#[test]
#[ignore]
fn a_friend_at_work_does_not_hold_me_up() {
    use eframe::App;
    let hand = std::thread::Builder::new().stack_size(16 << 20).spawn(|| {
        let mut all = party(2);
        let tone = |n: usize, k: usize| -> Vec<[f32; 2]> { (0..n).map(|i| [(i as f32 * 0.01 * (k + 1) as f32).sin() * 0.3; 2]).collect() };
        let eyes: Vec<Context> = (0..2).map(|_| Context::default()).collect();
        let mut own = eframe::Frame::_new_kittest();
        for s in &mut all {
            s.prefs.skip_updates = true;
            s.prefs.driver = 4;
            s.a = Some(crate::engine::Audio::configured(&s.p, 4, "", "", 0).unwrap());
            (s.landing, s.demo) = (false, false);
        }
        {
            let s = &mut all[0];
            for k in 0..27usize {
                let n = if k < 2 { 48000 * 283 } else { 48000 * (4 + k) };
                let mut t = Track::sample(format!("T{k}"), tone(n, k), 48000, s.p.bpm, (k * 16) as f32);
                if k > 3 && k < 12 {
                    for e in crate::native::EFFECTS.iter().take(6) {
                        let mut e = e.insert();
                        e.data.resize(e.data.len(), 0);
                        t.inserts.push(e);
                    }
                }
                s.p.tracks.push(t);
            }
            done(s);
        }
        let mut frame = |all: &mut [Studio], what: &str, n: usize, worst: &mut Vec<(f32, String)>| {
            for step in 0..n {
                for (i, s) in all.iter_mut().enumerate() {
                    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600., 900.))), ..Default::default() };
                    let t = Instant::now();
                    let out = eyes[i].run(input, |ctx| s.update(ctx, &mut own));
                    let t = t.elapsed().as_secs_f32() * 1000.;
                    let _ = eyes[i].tessellate(out.shapes, 1.);
                    worst.push((t, format!("{what} {} frame {step}", ["mine", "friend"][i])));
                }
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
            let mut w = worst.clone();
            w.sort_by(|a, b| b.0.total_cmp(&a.0));
            let mid = w[w.len() / 2].0;
            println!("{what}: usual {mid:.1} ms, worst {:?}", w.iter().take(5).collect::<Vec<_>>());
            worst.clear();
        };
        let mut w = vec![];
        frame(&mut all, "song arrives", 500, &mut w);
        println!("hollow left {}", all[1].co.hollow.len());
        frame(&mut all, "nothing", 60, &mut w);
        assert!(all[1].undo.len() < 2);
        for s in &mut all {
            s.play();
        }
        frame(&mut all, "playing", 60, &mut w);
        for k in 0..5 {
            all[0].p.tracks[9].clips[0].at += 4.;
            all[0].changed = true;
            frame(&mut all, &format!("clip moved {k}"), 25, &mut w);
        }
        for k in 0..3 {
            let t = Track::sample("Take".into(), tone(48000 * 30, 50 + k), 48000, all[0].p.bpm, 64.);
            all[0].push(t);
            all[0].changed = true;
            frame(&mut all, &format!("take {k}"), 120, &mut w);
        }
        for k in 0..3 {
            let empty = Track::new(crate::project::Sound::Keys, k);
            all[0].push(empty);
            all[0].changed = true;
            frame(&mut all, &format!("track made {k}"), 40, &mut w);
            let n = all[0].p.tracks.len() - 1;
            all[0].p.tracks[n].routing.parent = Some(3);
            all[0].changed = true;
            frame(&mut all, &format!("put inside {k}"), 40, &mut w);
            all[0].select([5, n, 0][k]);
            all[0].delete_track();
            frame(&mut all, &format!("track deleted {k}"), 40, &mut w);
        }
        let s = &all[1];
        let clock = |what: &str, f: &mut dyn FnMut()| { let t = Instant::now(); for _ in 0..10 { f() } println!("{what}: {:.2} ms", t.elapsed().as_secs_f32() * 100.); };
        clock("engine", &mut || drop(crate::engine::Engine::new(&s.p, 48000)));
        clock("live engine", &mut || drop(crate::engine::Engine::new(&s.p, 48000).live()));
        clock("copy", &mut || drop(s.p.clone()));
        let sums = &s.co;
        clock("list", &mut || { let mut n = s.co.names.clone(); drop(doc::of(&s.p, &mut n, &s.co.mirror, &|a| sums.sum(a))) });
        clock("diff+copy", &mut || { let v = s.co.truth.clone(); drop(doc::diff(&s.co.mirror, &v)) });
        clock("sum", &mut || drop(doc::sum(&s.co.truth)));
        clock("hollow 30 s", &mut || drop(store::hollow([7; 32], 48000 * 30)));
        clock("hollow 283 s", &mut || drop(store::hollow([7; 32], 48000 * 283)));
        let a = s.p.tracks.iter().find(|t| t.audio.len() > 48000 * 200).unwrap();
        clock("peaks 283 s", &mut || { let mut t = a.clone(); t.peaks = Default::default(); t.range(0, 48000 * 200); });
    });
    if let Err(e) = hand.unwrap().join() { std::panic::resume_unwind(e); }
}
