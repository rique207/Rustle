// Shakes the windows with a mouse, the way an impatient person would, and fails when one of
// them stops answering, panics, or leaves a setting that the sound cannot use.
use crate::host::N;
use crate::native::{self, Kind, SCOPE};
use crate::panels::SYNTH;
use crate::project::*;
use crate::*;
use eframe::App;
use egui::*;
use std::time::Instant;

struct Dice(u32);
impl Dice {
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / 16777216.
    }
    fn spot(&mut self, r: Rect) -> Pos2 {
        r.lerp_inside(vec2(self.roll(), self.roll()))
    }
}
// A window that waits for itself never comes back, so the work runs beside a clock.
fn within<T: Send + 'static>(what: &str, secs: u64, work: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = std::sync::mpsc::channel();
    let hand = std::thread::Builder::new().stack_size(16 << 20).spawn(move || tx.send(work()).ok()).unwrap();
    match rx.recv_timeout(Duration::from_secs(secs)) {
        Ok(v) => v,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => panic!("{what} froze"),
        Err(_) => match hand.join() {
            Err(e) => std::panic::resume_unwind(e),
            Ok(_) => panic!("{what} stopped"),
        },
    }
}
fn wheel(y: f32, modifiers: Modifiers) -> Event {
    Event::MouseWheel { unit: MouseWheelUnit::Line, delta: vec2(0., y), modifiers }
}
fn press(pos: Pos2, button: PointerButton, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton { pos, button, pressed, modifiers }
}
fn bare() -> Studio {
    let mut s = Studio::new(None);
    s.a = None;
    s.prefs.skip_updates = true;
    // Nothing here may ask about saving.
    (s.dirty, s.changed) = (false, false);
    s
}
// Turns, drags and clicks on one effect. Returns the average time of a frame in milliseconds.
fn shake(kind: Kind, data: Option<Vec<f32>>, size: Vec2, seed: u32) -> f32 {
    let mut s = bare();
    s.p.tracks = vec![Track::new(Sound::Keys, 0), Track::new(Sound::Kick, 1)];
    let mut slot = kind.insert();
    if let Some(v) = data {
        slot.data = native::encode(&v);
    }
    let instrument = matches!(kind, Kind::Flux | Kind::Vault);
    let j = if instrument { SYNTH } else { 0 };
    if instrument {
        s.p.tracks[0].instrument = Some(slot);
    } else {
        s.p.tracks[0].inserts = vec![slot];
    }
    for n in 0..SCOPE / N {
        let tone = std::array::from_fn(|k| [((n * N + k) as f32 * 0.07).sin() * 0.4; 2]);
        s.p.tracks[0].slot_mut(j).unwrap().scope.write(&tone);
    }
    s.fx.panels.open = vec![(0, j)];
    let ctx = Context::default();
    let mut dice = Dice(seed);
    let screen = Rect::from_min_size(Pos2::ZERO, size);
    let (mut time, mut spent, mut n) = (1., 0., 0);
    let mut frame = |s: &mut Studio, events: Vec<Event>, modifiers: Modifiers, wait: f64| {
        time += wait;
        let input = RawInput { screen_rect: Some(screen), time: Some(time), events, modifiers, ..Default::default() };
        let start = Instant::now();
        let out = ctx.run(input, |ctx| {
            s.native_panels(ctx);
            navigation::rest_wheel(ctx);
        });
        let _ = ctx.tessellate(out.shapes, 1.);
        spent += start.elapsed().as_secs_f32() * 1000.;
        n += 1;
    };
    let area = |ctx: &Context| ctx.memory(|m| m.area_rect(Id::new(("native", 0usize, j, kind.info().0))));
    for _ in 0..4 {
        frame(&mut s, vec![], Modifiers::NONE, 0.02);
    }
    for step in 0..260 {
        if s.fx.panels.open.is_empty() {
            s.fx.panels.open = vec![(0, j)];
            frame(&mut s, vec![], Modifiers::NONE, 0.02);
        }
        let at = dice.spot(area(&ctx).unwrap_or(screen).intersect(screen));
        let held = match (dice.roll() * 8.) as usize {
            0 => Modifiers::SHIFT,
            1 => Modifiers::ALT,
            2 => Modifiers::CTRL,
            _ => Modifiers::NONE,
        };
        frame(&mut s, vec![Event::PointerMoved(at)], held, 0.02);
        // The Vault has buttons that open windows of Windows itself, so it is only turned.
        if step % 3 == 0 || kind == Kind::Vault {
            for _ in 0..3 {
                let y = if dice.roll() > 0.5 { 1. } else { -1. };
                frame(&mut s, vec![wheel(y * 3., held)], held, 0.4);
            }
            continue;
        }
        let button = if dice.roll() < 0.2 { PointerButton::Secondary } else { PointerButton::Primary };
        for _ in 0..if dice.roll() < 0.25 { 2 } else { 1 } {
            frame(&mut s, vec![press(at, button, true, held)], held, 0.03);
            if dice.roll() < 0.5 {
                for _ in 0..3 {
                    let to = dice.spot(screen.expand(60.));
                    let mut events = vec![Event::PointerMoved(to)];
                    if dice.roll() < 0.3 {
                        events.push(wheel(1., held));
                    }
                    frame(&mut s, events, held, 0.02);
                }
            }
            let last = ctx.input(|i| i.pointer.latest_pos()).unwrap_or(at);
            frame(&mut s, vec![press(last, button, false, held)], held, 0.03);
        }
    }
    // What the mouse left behind has to be playable.
    let slot = s.p.tracks[0].slot_mut(j).unwrap();
    slot.enabled = true;
    for (v, p) in kind.values(&slot.data).iter().zip(kind.params()) {
        assert!(v.is_finite(), "{kind:?} left {v} in {}", p.name);
    }
    let t = &mut s.p.tracks[0];
    (t.used, t.clips) = (true, vec![Clip::new(0., 16., 0)]);
    t.patterns[0] = vec![Note::new(0., 60), Note::new(4., 67)];
    let mut e = crate::engine::Engine::new(&s.p, 48000);
    for f in 0..24000 {
        let v = e.frame(f, false);
        assert!(v[0].is_finite() && v[1].is_finite() && v[0].abs() < 60., "{kind:?} sends out {v:?}");
    }
    spent / n as f32
}

#[test]
fn every_effect_window_survives_the_mouse() {
    let mut jobs: Vec<(Kind, Option<Vec<f32>>)> = native::EFFECTS.iter().map(|k| (*k, None)).collect();
    jobs.extend([(Kind::Flux, None), (Kind::Vault, None)]);
    let mut v = Kind::Eq.values(&[]);
    v[native::eq::MODE] = 1.;
    jobs.push((Kind::Eq, Some(v)));
    for (k, (kind, data)) in jobs.into_iter().enumerate() {
        for (n, size) in [vec2(1280., 760.), vec2(720., 430.)].into_iter().enumerate() {
            let data = data.clone();
            let ms = within(&format!("{kind:?} at {size}"), 90, move || {
                shake(kind, data, size, 7919 * (k as u32 * 2 + n as u32 + 1))
            });
            println!("{kind:?} {size} {ms:.2} ms a frame");
        }
    }
}

#[test]
fn the_wheel_is_safe_all_over_the_program() {
    let step = |view: usize| {
        within(&format!("view {view}"), 90, move || {
            let mut s = bare();
            s.replace(Project::arrangement(), None);
            s.landing = false;
            s.dirty = false;
            for k in native::EFFECTS {
                s.p.tracks[1].inserts.push(k.insert());
            }
            s.sel = 1;
            s.tab = view.min(2);
            match view {
                3 => s.inspect = true,
                4 => s.settings = true,
                5 => s.export = true,
                6 => s.plugins = true,
                7 => s.nav.guide = true,
                8 => s.choose_instrument(None),
                9 => s.notepad = true,
                10 => s.updates = true,
                _ => {}
            }
            let ctx = Context::default();
            let mut own = eframe::Frame::_new_kittest();
            let mut time = 1.;
            let mut frame = |s: &mut Studio, events: Vec<Event>, modifiers: Modifiers| {
                time += 0.2;
                let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 760.)));
                let input = RawInput { screen_rect, time: Some(time), events, modifiers, ..Default::default() };
                let out = ctx.run(input, |ctx| s.update(ctx, &mut own));
                let _ = ctx.tessellate(out.shapes, 1.);
            };
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(2) && ctx.cumulative_pass_nr() < 40 {
                frame(&mut s, vec![], Modifiers::NONE);
                std::thread::sleep(Duration::from_millis(10));
            }
            for held in [Modifiers::NONE, Modifiers::SHIFT, Modifiers::CTRL, Modifiers::ALT] {
                for y in 0..15 {
                    for x in 0..18 {
                        let at = pos2(36. + x as f32 * 71., 25. + y as f32 * 50.);
                        let up = if (x + y) % 2 == 0 { 1. } else { -1. };
                        frame(&mut s, vec![Event::PointerMoved(at), wheel(up, held)], held);
                    }
                }
            }
        })
    };
    for view in 0..11 {
        step(view);
    }
}

#[test]
fn a_double_click_on_a_vocal_opens_the_inspector() {
    let hit = within("the Playlist", 60, || {
        (3..14).find(|k| {
            let mut s = bare();
            s.p.tracks = vec![Track::sample("Vocal".into(), vec![[0.2; 2]; 48000 * 20], 48000, 120., 0.)];
            (s.landing, s.dirty, s.changed) = (false, false, false);
            let ctx = Context::default();
            let mut own = eframe::Frame::_new_kittest();
            let (mut time, mut frame) = (1., 0);
            let mut run = |s: &mut Studio, events: Vec<Event>| {
                (time, frame) = (time + 0.05, frame + 1);
                let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 760.)));
                let input = RawInput { screen_rect, time: Some(time), events, ..Default::default() };
                let _ = ctx.run(input, |ctx| s.update(ctx, &mut own));
            };
            for _ in 0..12 {
                run(&mut s, vec![]);
                std::thread::sleep(Duration::from_millis(10));
            }
            // Far to the right, where there is nothing but clips.
            let at = pos2(700., *k as f32 * 20.);
            run(&mut s, vec![Event::PointerMoved(at)]);
            for click in 0..2 {
                assert!(!s.inspect, "one click is not enough {click}");
                run(&mut s, vec![press(at, PointerButton::Primary, true, Modifiers::NONE)]);
                run(&mut s, vec![press(at, PointerButton::Primary, false, Modifiers::NONE)]);
            }
            s.inspect && s.clip == Some(0)
        })
    });
    assert!(hit.is_some());
}

#[test]
fn several_files_become_several_tracks() {
    let dir = std::env::temp_dir().join(format!("rustle-drop-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let files: Vec<PathBuf> = ["Lead", "Double", "Ad libs"].iter().map(|n| dir.join(format!("{n}.wav"))).collect();
    for f in &files {
        let spec = hound::WavSpec { channels: 1, sample_rate: 8000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(f, spec).unwrap();
        (0..16000).for_each(|i| w.write_sample((i % 80 * 100) as i16).unwrap());
        w.finalize().unwrap();
    }
    let mut s = bare();
    s.landing = false;
    let ctx = Context::default();
    let mut own = eframe::Frame::_new_kittest();
    let mut time = 1.;
    let mut run = |s: &mut Studio, events: Vec<Event>, files: &[PathBuf]| {
        time += 0.05;
        let dropped_files = files.iter().map(|f| DroppedFile { path: Some(f.clone()), ..Default::default() }).collect();
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 760.)));
        let input = RawInput { screen_rect, time: Some(time), events, dropped_files, ..Default::default() };
        let _ = ctx.run(input, |ctx| s.update(ctx, &mut own));
    };
    let shape = |s: &Studio| s.p.tracks.iter().map(|t| (t.name.clone(), t.clips.len())).collect::<Vec<_>>();
    for _ in 0..12 {
        run(&mut s, vec![], &[]);
        std::thread::sleep(Duration::from_millis(10));
    }
    // Into an empty Playlist, and then over the first track of it.
    let at = pos2(700., 160.);
    run(&mut s, vec![Event::PointerMoved(at)], &files[..2]);
    assert_eq!(shape(&s), [("Lead".into(), 1), ("Double".into(), 1)]);
    run(&mut s, vec![], &[]);
    run(&mut s, vec![Event::PointerMoved(at)], &files);
    assert_eq!(shape(&s).len(), 5, "{:?}", shape(&s));
    assert!(s.p.tracks.iter().all(|t| t.clips.len() == 1 && t.routing.parent.is_none()));
    // One file still joins the track it is dropped on, and the menu makes a new one.
    run(&mut s, vec![], &[]);
    run(&mut s, vec![Event::PointerMoved(at)], &files[2..]);
    assert_eq!((s.p.tracks.len(), s.p.tracks.iter().map(|t| t.clips.len()).sum::<usize>()), (5, 6));
    s.import(files[0].clone(), 0.);
    assert_eq!(s.p.tracks.len(), 6);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn recordings_and_clips_find_their_track() {
    let mut s = bare();
    let n = s.p.tracks.len();
    s.new_take();
    assert!(s.p.tracks[n].routing.parent.is_none() && s.recording_lane == n);
    s.prefs.nested = true;
    s.new_take();
    assert!(s.p.tracks[n + 1].routing.parent.is_some());

    let x = vec![[0.2f32; 2]; 8000];
    s.p.tracks = vec![
        Track::sample("Voice".into(), x.clone(), 8000, 120., 4.),
        Track::sample("Guitar".into(), x, 8000, 120., 0.),
    ];
    s.send_clip(0, 0, 1);
    assert_eq!((s.p.tracks[0].clips.len(), s.p.tracks[1].clips.len(), s.sel, s.clip), (0, 2, 1, Some(1)));
    assert_eq!(s.p.tracks[1].clips[1].at, 4.);
    assert_eq!(s.p.tracks[1].clips[1].source.as_ref().unwrap().name, "Voice");
    s.send_clip(1, 1, 2);
    assert_eq!((s.p.tracks.len(), s.p.tracks[2].name.as_str(), s.sel), (3, "Voice", 2));
    s.p.validate().unwrap();
}
#[test]
fn a_removed_effect_takes_its_slot_along() {
    let mut s = bare();
    s.landing = false;
    s.fx.master = true;
    let kinds = [native::Kind::Eq, native::Kind::Delay, native::Kind::Reverb];
    s.p.bus.inserts = kinds.iter().map(|k| k.insert()).collect();
    s.p.bus.inserts.insert(1, host::Insert::default());
    let ctx = Context::default();
    let _ = ctx.run(RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| s.slots(ui, 260.));
    });
    let left: Vec<_> = s.p.bus.inserts.iter().map(|k| k.native().unwrap()).collect();
    assert!(left == kinds);
}

#[test]
fn the_mix_of_an_effect_has_automation() {
    use crate::automation::MIX;
    let mut s = bare();
    s.landing = false;
    let a = (0..48000 * 4).map(|i| [(i as f32 * 0.05).sin() * 0.5; 2]).collect();
    s.p.bars = 2;
    s.p.tracks = vec![Track::sample("Tone".into(), a, 48000, 120., 0.)];
    let mut eq = Kind::Eq.insert();
    let mut v = Kind::Eq.values(&[]);
    v[28] = -12.;
    eq.data = native::encode(&v);
    s.p.tracks[0].inserts = vec![eq];
    // A right click on the knob offers the clip.
    let ctx = Context::default();
    let frame = |s: &mut Studio, events: Vec<Event>| {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280., 400.))), events, ..Default::default() };
        let out = ctx.run(input, |ctx| {
            CentralPanel::default().show(ctx, |ui| s.slots(ui, 260.));
        });
        fn walk(s: &Shape, out: &mut Vec<(String, Rect)>) {
            match s {
                Shape::Text(t) => out.push((t.galley.text().into(), t.visual_bounding_rect())),
                Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut text = vec![];
        out.shapes.iter().for_each(|s| walk(&s.shape, &mut text));
        text
    };
    for _ in 0..3 {
        frame(&mut s, vec![]);
    }
    let none = Modifiers::NONE;
    let mut item = None;
    'all: for y in (44..64).step_by(4) {
        for x in (200..236).step_by(6) {
            let p = pos2(x as f32, y as f32);
            frame(&mut s, vec![Event::PointerMoved(p)]);
            frame(&mut s, vec![press(p, PointerButton::Secondary, true, none)]);
            frame(&mut s, vec![press(p, PointerButton::Secondary, false, none)]);
            let t = frame(&mut s, vec![]);
            item = t.iter().find(|t| t.0.contains("Create automation clip")).map(|t| t.1.center());
            if item.is_some() {
                break 'all;
            }
        }
    }
    if item.is_none() {
        println!("left: {:?}", frame(&mut s, vec![]));
    }
    let p = item.expect("a menu on the knob");
    frame(&mut s, vec![Event::PointerMoved(p)]);
    frame(&mut s, vec![press(p, PointerButton::Primary, true, none)]);
    frame(&mut s, vec![press(p, PointerButton::Primary, false, none)]);
    let keys = s.p.automation(0);
    assert_eq!(keys, [(0, 0, MIX)]);
    let curve = s.p.curve(keys[0]).unwrap();
    assert!(curve.name.ends_with("Mix"));
    *curve.points = vec![[0., 0.], [16., 1.]];
    // From dry to wet, and back to the knob after the clip.
    s.p.tracks[0].inserts[0].wet = 0.;
    let file = std::env::temp_dir().join(format!("mix-{}.rustle", std::process::id()));
    s.p.save(&file).unwrap();
    let back = Project::load(&file).unwrap();
    let _ = std::fs::remove_file(&file);
    for p in [&s.p, &back] {
        let mut e = crate::engine::Engine::new(p, 48000);
        let loud: Vec<f32> = (0..24)
            .map(|k| (0..8000).map(|i| e.frame(k * 8000 + i, false)[0].abs()).fold(0f32, f32::max))
            .collect();
        let whole = loud[20];
        assert!(loud[0] > whole * 0.9 && loud[6] < whole * 0.7 && loud[11] < whole * 0.4, "{loud:?}");
        assert!(loud.windows(2).take(11).all(|w| w[1] < w[0]));
    }
    s.delete_automation(keys[0]);
    assert!(s.p.automation(0).is_empty());
}

#[test]
fn the_red_button_of_a_track_makes_a_recording_channel() {
    let mut s = bare();
    (s.demo, s.landing) = (false, false);
    s.p = Project::blank();
    for name in ["Beat", "Rik"] {
        let mut t = Track::new(Sound::Keys, 0);
        t.name = name.into();
        t.clips.clear();
        s.p.tracks.push(t);
    }
    let n = s.p.tracks.len();
    let ctx = Context::default();
    let mut own = eframe::Frame::_new_kittest();
    let mut time = 1.;
    let mut run = |s: &mut Studio, events: Vec<Event>| {
        time += 0.5;
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 760.)));
        ctx.run(RawInput { screen_rect, time: Some(time), events, ..Default::default() }, |ctx| s.update(ctx, &mut own)).shapes
    };
    for _ in 0..12 {
        run(&mut s, vec![]);
        std::thread::sleep(Duration::from_millis(10));
    }
    // The rings of the buttons, from top to bottom.
    let rings: Vec<Pos2> = run(&mut s, vec![])
        .iter()
        .filter_map(|c| match &c.shape {
            Shape::Circle(c) if c.radius == 7. && c.stroke.width == 1.2 => Some(c.center),
            _ => None,
        })
        .collect();
    assert_eq!(rings.len(), n, "{rings:?}");
    let mut click = |s: &mut Studio, at: Pos2| {
        run(s, vec![Event::PointerMoved(at)]);
        run(s, vec![press(at, PointerButton::Primary, true, Modifiers::NONE)]);
        run(s, vec![press(at, PointerButton::Primary, false, Modifiers::NONE)]);
        run(s, vec![]);
    };
    click(&mut s, rings[n - 1]);
    assert!(s.p.tracks[n - 1].rec && s.p.tracks[..n - 1].iter().all(|t| !t.rec));
    assert_eq!(s.rec_channel(), Some(n - 1));
    click(&mut s, rings[n - 1]);
    assert!(!s.p.tracks[n - 1].rec && s.p.tracks.len() == n);
}
