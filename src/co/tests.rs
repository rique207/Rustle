use super::*;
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
    a.iter_mut().for_each(done);
    run(&mut a, "the ways", |a| a.iter().all(|s| !s.co.due && s.co.pending.is_empty()) && a[0].co.truth == a[1].co.truth && doc::sum(&a[0].co.mirror) == doc::sum(&a[1].co.mirror));
    a.iter().for_each(|s| s.p.validate().unwrap());
    assert!(a[0].p.tracks[2].routing.cut && !a[0].p.tracks[3].routing.cut);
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
