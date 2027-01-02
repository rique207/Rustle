use super::{engine::*, midi, project::*, render};
use std::sync::atomic::Ordering::Relaxed;
#[test]
fn instrument_project_and_pause() {
    let mut s = super::Studio::new(None);
    s.p = Project::blank();
    s.empty_track();
    assert!(s.p.tracks[0].clips.is_empty());
    let mut slot = crate::host::Insert::default();
    slot.name = "Mock generator".into();
    slot.data = vec![7, 9, 11];
    s.p.tracks[0].instrument = Some(slot);
    let path =
        std::env::temp_dir().join(format!("rustle-instrument-{}.rustle", std::process::id()));
    s.p.save(&path).unwrap();
    let p = Project::load(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(
        p.tracks[0].instrument.as_ref().unwrap().data,
        vec![7, 9, 11]
    );
    assert!(p.tracks[0].inserts.is_empty());
    s.a = Some(Audio::configured(&s.p, 4, "", "", 256).unwrap());
    s.play();
    assert!(s.playing());
    s.pause_for_edit();
    s.seek(12.);
    assert!(!s.playing());
}
#[test]
#[ignore = "Requires local synth and effect"]
fn synth_path() {
    let path = std::path::PathBuf::from(std::env::var("RUSTLE_SYNTH").unwrap());
    let fx = std::path::PathBuf::from(std::env::var("RUSTLE_TEST_FX").unwrap());
    assert!(crate::host::Insert::load_role(&fx, 48000, &[], true).is_err());
    let synth = crate::host::Insert::load_role(&path, 48000, &[], true).unwrap();
    let mut t = Track::new(Sound::Keys, 0);
    t.instrument = Some(synth);
    let mut note = Note::new(0., 60);
    note.len = 3.;
    t.patterns[0].push(note);
    let mut p = Project::blank();
    p.tracks.push(t);
    let mut engine = Engine::new(&p, 48000);
    let peak = (0..24000)
        .map(|i| engine.frame(i, false)[0].abs())
        .fold(0., f32::max);
    println!(
        "synth peak {peak}, errors {}",
        p.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .errors
            .load(Relaxed)
    );
    assert!(peak > 0.00001);
    p.capture().unwrap();
    drop(engine);
    let stream=Audio::configured(&p,4,"","",256).unwrap();
    stream.notes.push((67,100,0)).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    let live_peak=f32::from_bits(stream.state.peak.load(Relaxed));
    stream.notes.push((67,0,0)).unwrap();
    println!("live input peak {live_peak}");
    assert!(live_peak>0.00001);
    drop(stream);
    let file=std::env::temp_dir().join(format!("rustle-synth-{}.rustle",std::process::id()));
    p.save(&file).unwrap();
    drop(p);
    let saved=Project::load(&file).unwrap();
    std::fs::remove_file(file).unwrap();
    let slot=saved.tracks[0].instrument.as_ref().unwrap();
    let restored=crate::host::Insert::load_role(&slot.path,48000,&slot.data,true).unwrap();
    assert!(restored.live.is_some());
    drop(restored);
    // Some synthesizers also take audio and may serve as effects. The others are refused.
    let inputs = p_inputs(&path);
    assert_eq!(crate::host::Insert::load(&path, 48000, &[]).is_err(), inputs == 0);
}
fn p_inputs(path: &std::path::Path) -> u32 {
    let slot = crate::host::Insert::load_role(path, 48000, &[], true).unwrap();
    let live = slot.live.as_ref().unwrap().control.lock().unwrap();
    live.info.audio_inputs
}
#[test]
fn settings_and_export_dialogs() {
    use eframe::egui::*;
    let ctx = Context::default();
    let mut s = super::Studio::new(None);
    s.p = Project::demo();
    for tab in 0..7 {
        s.settings = tab != 6;
        s.config_tab = tab;
        s.export = tab == 6;
        for _ in 0..2 {
            let out = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.))),
                    ..Default::default()
                },
                |ctx| s.dialogs(ctx),
            );
            assert!(!out.shapes.is_empty());
        }
    }
}
#[test]
fn released_demo_roundtrip() {
    let original=Project::load(std::path::Path::new("Neon.rustle")).unwrap();
    let file=std::env::temp_dir().join(format!("rustle-preview-neon-{}.rustle",std::process::id()));
    assert!(!file.exists());
    original.save(&file).unwrap();
    let restored=Project::load(&file).unwrap();
    std::fs::remove_file(file).unwrap();
    assert_eq!(restored.tracks.len(),original.tracks.len());
    assert_eq!(restored.bpm,original.bpm);
    assert_eq!(restored.title,original.title);
}
#[test]
fn silent_playback_is_not_remembered() {
    let mut p: super::Prefs = serde_json::from_str(r#"{"driver":4,"buf":2048}"#).unwrap();
    p.wake();
    assert_eq!((p.driver, p.buf), (0, 0));
    let mut p: super::Prefs = serde_json::from_str(r#"{"driver":2,"buf":512}"#).unwrap();
    p.wake();
    assert_eq!((p.driver, p.buf), (2, 512));
}
#[test]
fn audio_changes_apply_at_once() {
    let mut s = super::Studio::new(None);
    let old = &s.a.as_ref().unwrap().state;
    old.run.store(true, Relaxed);
    old.looping.store(true, Relaxed);
    s.audio_draft.3 = 512;
    s.settle_audio(false);
    assert_eq!((s.prefs.buf, s.audio_error.is_none()), (512, true));
    // The song keeps playing on the new output.
    assert!(s.playing());
    assert!(s.a.as_ref().unwrap().state.looping.load(Relaxed));
    // A device that does not exist leaves the working one in place.
    s.audio_draft = (2, "Not a real device".into(), String::new(), 0);
    s.settle_audio(false);
    assert!(s.audio_error.is_some() && s.a.is_some());
    assert_eq!((s.prefs.driver, s.audio_draft.0, s.audio_draft.3), (4, 4, 512));
}
#[test]
fn moving_the_playhead_never_stops_the_song() {
    let mut s = super::Studio::new(None);
    s.p = Project::demo();
    s.a = Some(Audio::configured(&s.p, 4, "", "", 256).unwrap());
    s.play();
    let pause = || std::thread::sleep(std::time::Duration::from_millis(60));
    pause();
    s.scrub(4.);
    pause();
    let at = |s: &super::Studio| s.a.as_ref().unwrap().state.pos.load(Relaxed);
    let place = (4. * 15. * 48000. / s.p.bpm) as u64;
    // Silent and still while held, but still playing.
    s.a.as_ref().unwrap().state.peak.store(0, Relaxed);
    pause();
    assert!(s.playing() && at(&s) == place, "{} {place}", at(&s));
    assert_eq!(s.a.as_ref().unwrap().state.peak.load(Relaxed), 0);
    s.end_scrub();
    pause();
    assert!(s.playing() && at(&s) > place);
}
#[test]
fn dummy_transport() {
    let p = Project::demo();
    let mut a = Audio::configured(&p, 4, "", "", 256).unwrap();
    a.state.run.store(true, Relaxed);
    std::thread::sleep(std::time::Duration::from_millis(240));
    assert!(a.state.pos.load(Relaxed) > 0);
    assert!(a
        .record("", false, 0., &p.tracks[0], p.bpm, false, false)
        .is_err());
}
#[test]
#[ignore = "Requires local PortAudio and a Windows device"]
fn windows_backend() {
    let driver: usize = std::env::var("RUSTLE_DRIVER").unwrap().parse().unwrap();
    let outs = crate::driver::devices(driver, false).unwrap();
    println!("{:?}", outs);
    let output = std::env::var("RUSTLE_DRIVER_NAME").unwrap_or_default();
    let p = Project::demo();
    let a = Audio::configured(&p, driver, &output, "", 0).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(640));
    println!(
        "{} {} Hz {} callbacks",
        a.name,
        a.hz,
        a.state.count.load(Relaxed)
    );
    assert!(a.state.count.load(Relaxed) > 0);
}
#[test]
#[ignore = "Requires an isolated Windows audio route; opt in manually"]
fn audio() {
    let p = Project::demo();
    let a = Audio::open(&p, "", 0).unwrap();
    a.state.run.store(true, Relaxed);
    std::thread::sleep(std::time::Duration::from_secs(2));
    println!(
        "{} {} Hz {} callbacks {} frames peak {} errors {} inputs {:?}",
        a.name,
        a.hz,
        a.state.count.load(Relaxed),
        a.state.pos.load(Relaxed),
        f32::from_bits(a.state.peak.load(Relaxed)),
        a.state.errors.load(Relaxed),
        devices(true)
    );
    assert!(a.state.pos.load(Relaxed) > a.hz as u64);
    assert!(a.state.peak.load(Relaxed) > 0);
    assert_eq!(a.state.errors.load(Relaxed), 0)
}
#[test]
fn roundtrip() {
    let mut p = Project::demo();
    p.bars = 1;
    let dir = std::env::temp_dir().join(format!("rustle-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("test.rustle");
    p.save(&path).unwrap();
    p.save(&path).unwrap();
    let q = Project::load(&path.with_extension("rustle.bak")).unwrap();
    let w = dir.join("test.wav");
    println!(
        "{}",
        render::export(&q, &w, 48000, 32, false, false, false).unwrap()
    );
    let t = wav(&w, p.bpm, 0.).unwrap();
    let mut e = Engine::new(&p, 48000);
    assert_eq!(t.audio.len() as u64, e.len);
    for (i, &v) in t.audio.iter().enumerate() {
        assert_eq!(e.frame(i as u64, false), v)
    }
    let m = dir.join("test.mid");
    midi::write(&m, &p).unwrap();
    assert_eq!(midi::read(&m).unwrap().len(), 6);
    for bits in [16, 24] {
        render::export(&q, &w, 44100, bits, true, true, false).unwrap();
        assert!(wav(&w, 106., 0.).is_ok())
    }
    std::fs::remove_dir_all(dir).unwrap()
}
#[test]
fn impulse() {
    let mut t = Track::sample("impulse".into(), vec![[1., 1.], [0., 0.]], 48000, 120., 0.);
    t.echo = 0.5;
    t.level = 1.;
    t.auto = vec![[0., 0.], [8., 1.]];
    assert_eq!(t.gain(4.), 0.5);
    let mut fx = crate::dsp::Fx::new(&t, 48000., 120.);
    assert_eq!(fx.apply(&t, [1.; 2]), [1.; 2]);
    for _ in 1..18000 {
        assert_eq!(fx.apply(&t, [0.; 2]), [0.; 2])
    }
    assert_eq!(fx.apply(&t, [0.; 2]), [0.5; 2])
}
#[test]
fn bench() {
    for count in [6, 60, 120] {
        let mut p = Project::demo();
        p.tracks = p.tracks.iter().cycle().take(count).cloned().collect();
        let mut e = Engine::new(&p, 48000);
        let start = std::time::Instant::now();
        for i in 0..96000 {
            std::hint::black_box(e.frame(i, false));
        }
        println!("{count} tracks 2s {:?}", start.elapsed())
    }
}
#[test]
#[ignore = "Requires an isolated Windows audio route; opt in manually"]
fn loopback() {
    let p = Project::demo();
    let mut a = Audio::open(&p, "", 0).unwrap();
    a.record(
        &a.name.clone(),
        false,
        0.,
        &p.tracks[0],
        p.bpm,
        false,
        false,
    )
    .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(650));
    a.drain();
    a.state.run.store(false, Relaxed);
    let (_, _, v, _) = a.rec.take().unwrap();
    let peak = v.iter().map(|x| x[0].abs()).fold(0., f32::max);
    println!("WASAPI loopback {} frames peak {peak}", v.len());
    assert!(v.len() > 10000 && peak > 0.00001);
}
#[test]
fn tone() {
    let mut t = Track::new(Sound::Keys, 0);
    t.level = 1.;
    t.cutoff = 700.;
    let mut fx = crate::dsp::Fx::new(&t, 48000., 120.);
    let mut sum = 0.;
    for i in 0..48000 {
        let s = (std::f32::consts::TAU * i as f32 / 8.).sin();
        let v = fx.apply(&t, [s, s]);
        sum += v[0] * v[0];
        assert_eq!(v[0], v[1])
    }
    assert!(sum / 48000. < 0.015);
}
#[test]
fn edit() {
    use eframe::egui::*;
    let mut s = super::Studio::new(None);
    s.a = None;
    s.tab = 0;
    s.p = Project::demo();
    let ctx = Context::default();
    let frame = |s: &mut super::Studio, ev: Vec<Event>| {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024., 400.))),
                events: ev,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| s.lower(ui));
            },
        );
    };
    let click = |s: &mut super::Studio, x: f32, y: f32| {
        let pos = pos2(x, y);
        for pressed in [true, false] {
            frame(
                s,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
    };
    frame(&mut s, vec![]);
    let count = s.p.tracks[0].patterns[0].len();
    // The first free step of the first channel, right of its controls.
    let free = (0..16)
        .find(|&k| s.p.tracks[0].patterns[0].iter().all(|n| n.at as usize != k))
        .unwrap();
    let w = ((1024. - 16. - 14. - crate::rack::SIDE) / 16.).clamp(20., 74.);
    click(&mut s, 8. + crate::rack::SIDE + (free as f32 + 0.5) * w, 68.);
    assert_eq!(s.p.tracks[0].patterns[0].len(), count + 1);
    s.tab = 1;
    frame(&mut s, vec![]);
    let (grid, dx) = s.nav.roll.grid.unwrap();
    click(&mut s, grid.left() + dx * 1.5, grid.top() + 5.);
    assert_eq!(s.p.tracks[0].patterns[0].len(), count + 2);
    s.tab = 0;
    s.automate_control(0, "Pan", -1., 1., 0.5);
    frame(&mut s, vec![]);
    assert_eq!(s.nav.auto, Some((0, crate::automation::LANE, 0)));
}
#[test]
fn navigation() {
    use eframe::egui::*;
    let mut s = super::Studio::new(None);
    s.a = None;
    assert!(s.p.tracks.is_empty());
    s.push(Track::new(Sound::Keys, 0));
    let ctx = Context::default();
    let frame = |s: &mut super::Studio, events: Vec<Event>| {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 400.))),
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| s.playlist(ui));
            },
        );
    };
    let a = pos2(605., 120.);
    frame(&mut s, vec![Event::PointerMoved(a)]);
    let wheel = |modifiers, y| Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0., y),
        modifiers,
    };
    frame(&mut s, vec![wheel(Modifiers::CTRL, 1.)]);
    assert!(s.zoom > 1.);
    let x = s.nav.offset.x;
    assert!(x > 0.);
    frame(&mut s, vec![wheel(Modifiers::SHIFT, -1.)]);
    assert!(s.nav.offset.x > x);
    let x = s.nav.offset.x;
    frame(
        &mut s,
        vec![Event::PointerButton {
            pos: a,
            button: PointerButton::Middle,
            pressed: true,
            modifiers: Default::default(),
        }],
    );
    frame(&mut s, vec![Event::PointerMoved(a - vec2(36., 0.))]);
    assert!(s.nav.offset.x > x);
    let mut c = Clip::new(0., 16., 0);
    let orig = c.clone();
    crate::navigation::edit(&mut c, &orig, 0, vec2(32., 0.), 8., 1., false);
    crate::navigation::edit(&mut c, &orig, 1, vec2(-16., 0.), 8., 1., false);
    assert_eq!(c.envelope(2.), 0.5);
    assert_eq!(c.envelope(15.), 0.5);
    assert_eq!(c.envelope(8.), 1.);
    crate::navigation::edit(&mut c, &orig, 2, vec2(0., -30.), 8., 1., false);
    assert!((20. * c.gain.log10() - 6.).abs() < 0.01);
}
#[test]
fn tune() {
    let mut t = Track::new(Sound::Keys, 0);
    t.level = 1.;
    t.tune = 1.;
    let mut fx = crate::dsp::Fx::new(&t, 48000., 120.);
    let mut crossings = 0;
    let mut prev = 0.;
    for i in 0..96000 {
        let a = (i as f32 * std::f32::consts::TAU * 432. / 48000.).sin() * 0.5;
        let v = fx.apply(&t, [a, a])[0];
        if i >= 48000 && v >= 0. && prev < 0. {
            crossings += 1
        }
        prev = v;
    }
    println!("432 Hz -> {crossings} Hz");
    assert!((436..=444).contains(&crossings))
}
#[test]
#[ignore = "VST3 local"]
fn external_chain() {
    let path = std::env::var("RUSTLE_TEST_FX").unwrap();
    let mut p = Project::demo();
    p.bars = 1;
    p.tracks.truncate(1);
    let dir = std::env::temp_dir().join(format!("rustle-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let w = dir.join("dry.wav");
    render::export(&p, &w, 48000, 32, false, false, false).unwrap();
    let dry = wav(&w, p.bpm, 0.).unwrap();
    let mut fx = crate::host::Insert::load(std::path::Path::new(&path), 48000, &[]).unwrap();
    if fx.name.contains("Kotelnikov") || fx.name.contains("RCompressor") {
        let mut plug = fx.live.as_ref().unwrap().control.lock().unwrap();
        for p in plug.get_parameters().unwrap() {
            println!("{} {} {}", p.id, p.name, p.value);
            let name = p.name.to_lowercase();
            if name == "threshold" {
                fx.curves
                    .push((p.id, p.name.clone(), vec![[0., 0.25], [8., 0.45]]));
                plug.set_parameter(p.id, 0.25).unwrap()
            }
            if name == "gain" && fx.name.contains("RCompressor") {
                plug.set_parameter(p.id, 0.65).unwrap();
            }
            if name == "ratio" {
                plug.set_parameter(p.id, 0.75).unwrap()
            }
        }
    }
    p.tracks[0].inserts.push(fx);
    p.capture().unwrap();
    let file = dir.join("mix.rustle");
    p.save(&file).unwrap();
    let mut saved = Project::load(&file).unwrap();
    let slot = &mut saved.tracks[0].inserts[0];
    assert!(slot.live.is_none());
    let curves = slot.curves.clone();
    assert_eq!(curves, p.tracks[0].inserts[0].curves);
    *slot = crate::host::Insert::load(&slot.path, 48000, &slot.data).unwrap();
    slot.curves = curves;
    if slot.name.contains("RCompressor") {
        let mut plug = slot.live.as_ref().unwrap().control.lock().unwrap();
        for p in plug.get_parameters().unwrap() {
            println!("Restored {} {}", p.name, p.value);
        }
    }
    let mut e = Engine::new(&saved, 48000);
    for i in 0..48000 {
        let y = e.frame(i, false);
        assert!(y[0].is_finite());
    }
    let n = saved.tracks[0].inserts[0].errors.load(Relaxed);
    assert_eq!(n, 0);
    let w = dir.join("wet.wav");
    render::export(&saved, &w, 48000, 32, false, false, false).unwrap();
    let wet = wav(&w, p.bpm, 0.).unwrap();
    let diff: f32 = dry
        .audio
        .iter()
        .zip(wet.audio.iter())
        .map(|(x, y)| (x[0] - y[0]).powi(2))
        .sum();
    println!(
        "{} latency {} difference {} errors {n}",
        saved.tracks[0].inserts[0].name, e.latency, diff
    );
    assert!(diff > 0.001);
    assert!(wet.audio.iter().any(|a| a[0].abs() > 0.01));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn legacy_load() {
    let p = Project::load(std::path::Path::new("Neon.rustle")).unwrap();
    assert_eq!(p.tracks.len(), 9);
    assert!(p.tracks[0].audio.len() > 0);
}
#[test]
fn bus_effect() {
    let p = Project::demo();
    let mut q = p.clone();
    q.bus.width = 0.;
    q.bus.level = 0.25;
    let mut a = Engine::new(&p, 48000);
    let mut b = Engine::new(&q, 48000);
    for i in 0..6000 {
        let av = a.frame(i, false);
        let bv = b.frame(i, false);
        assert_eq!(bv[0], bv[1]);
        assert!((bv[0] - (av[0] + av[1]) * 0.125).abs() < 0.00001);
    }
}
#[test]
#[ignore = "VST3 local"]
fn editor_open() {
    let path = std::env::var("RUSTLE_TEST_FX").unwrap();
    let fx = crate::host::Insert::load(std::path::Path::new(&path), 48000, &[]).unwrap();
    let win = crate::host::Editor::open(fx.live.unwrap()).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(5));
    let size = win.0.control.lock().unwrap().get_editor_size().unwrap();
    println!("size {size:?}");
    assert!(size.0 > 100);
}

#[test]
fn folders_and_routing() {
    let mut p = Project::blank();
    p.bpm = 120.;
    let src = Track::sample("A".into(), vec![[0.25, 0.25]; 48000], 48000, 120., 0.);
    p.tracks.push(src);
    for _ in 0..2 {
        let mut t = Track::new(Sound::Keys, 1);
        t.level = 1.;
        t.clips.clear();
        p.tracks.push(t);
    }
    let baseline = Engine::new(&p, 48000).frame(100, false)[0];
    assert!(baseline > 0.);
    // A flat clip at half the fader sounds like the fader at half.
    let mut half = p.clone();
    half.bus.native.lanes.push(("Volume".into(), 0., 2., vec![[0., p.master / 4.], [64., p.master / 4.]]));
    let (clip, fader) = (Engine::new(&half, 48000).frame(100, false)[0], baseline * 0.5);
    assert!((clip - fader).abs() < 0.00001, "{clip} {fader}");
    assert!(p.route(0, 1, 1));
    // New projects stop at one level, but older files with deeper folders still play.
    assert!(!p.route(1, 2, 1));
    p.tracks[1].routing.parent = Some(2);
    assert!(!p.route(2, 0, 1));
    p.tracks[1].level = 0.5;
    assert!((Engine::new(&p, 48000).frame(100, false)[0] - baseline * 0.5).abs() < 0.00001);
    assert!(p.route(0, 2, 2));
    assert!((Engine::new(&p, 48000).frame(100, false)[0] - baseline).abs() < 0.00001);
    // Without the copy, which a sidechain now leaves in place.
    assert!(p.route(0, 2, 0) && p.route(0, 2, 3));
    assert!(Engine::new(&p, 48000).frame(200, false)[0] < baseline * 0.5);
    p.move_clip(0, 0, 1).unwrap();
    let path = std::env::temp_dir().join(format!("rustle-child-{}.rustle", std::process::id()));
    p.save(&path).unwrap();
    let restored = Project::load(&path).unwrap();
    assert_eq!(restored.tracks[1].routing.parent, Some(2));
    assert_eq!(
        restored.tracks[1].clips[0].source.as_ref().unwrap().name,
        "A"
    );
    assert!(Engine::new(&restored, 48000).frame(250, false)[0] > 0.);
    std::fs::remove_file(path).unwrap();
}
#[test]
fn loop_export_and_pitch() {
    let mut p = Project::blank();
    p.bpm = 120.;
    let a = (0..96000)
        .map(|k| [(k as f32 * std::f32::consts::TAU * 400. / 48000.).sin() * 0.5; 2])
        .collect();
    p.tracks
        .push(Track::sample("test".into(), a, 48000, 120., 0.));
    let path = std::env::temp_dir().join(format!("rustle-zone-{}.wav", std::process::id()));
    for pitch in [-12., 0., 12.] {
        p.tracks[0].pitch = pitch;
        render::section(&p, &path, 48000, 24, false, false, true, Some((10., 14.))).unwrap();
        let t = wav(&path, 120., 0.).unwrap();
        assert_eq!(t.audio.len(), 24000);
        let freq = t
            .audio
            .windows(2)
            .filter(|a| a[0][0] < 0. && a[1][0] >= 0.)
            .count()
            * 2;
        assert!(
            (freq as f32 - 400. * 2f32.powf(pitch / 12.)).abs() < 5.,
            "{freq}"
        );
    }
    let handle = std::fs::File::open(&path).unwrap();
    let m = render::section(&p, &path, 48000, 16, true, true, false, Some((8., 12.))).unwrap();
    assert!(m.contains("wav"));
    drop(handle);
    std::fs::remove_file(path).unwrap();
}
#[test]
fn cycle_and_return() {
    let mut s = super::Studio::new(None);
    s.p = Project::demo();
    s.zone = Some((2., 3.));
    s.update_zone();
    s.seek(2.5);
    s.play();
    std::thread::sleep(std::time::Duration::from_millis(450));
    let a = s.a.as_ref().unwrap();
    let unit = 15. * a.hz as f32 / s.p.bpm;
    let pos = a.state.pos.load(Relaxed) as f32 / unit;
    assert!((2.0..3.01).contains(&pos));
    s.stop();
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!((s.a.as_ref().unwrap().state.pos.load(Relaxed) as f32 / unit - 2.5).abs() < 0.001);
}
#[test]
fn peak_cache() {
    let mut wave = vec![[0.; 2]; 1000000];
    wave[502342] = [-0.8, 0.9];
    let t = Track::sample("test".into(), wave, 48000, 120., 0.);
    assert_eq!(t.range(200, 850000), [-0.8, 0.9]);
    assert_eq!(t.range(600000, 850000), [0., 0.]);
    let a = t.clone();
    assert!(std::sync::Arc::ptr_eq(&a.peaks, &t.peaks));
}

#[test]
fn gestures4() {
    use eframe::egui::*;
    let mut s = super::Studio::new(None);
    s.a = None;
    s.push(Track::new(Sound::Keys, 0));
    s.push(Track::new(Sound::Keys, 1));
    let ctx = Context::default();
    let frame = |s: &mut super::Studio, events: Vec<Event>, modifiers: Modifiers| {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 400.))),
                events,
                modifiers,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| s.playlist(ui));
            },
        );
    };
    let drag = |s: &mut super::Studio, a: Pos2, b: Pos2, button, mods| {
        frame(s, vec![Event::PointerMoved(a)], mods);
        frame(
            s,
            vec![Event::PointerButton {
                pos: a,
                button,
                pressed: true,
                modifiers: mods,
            }],
            mods,
        );
        frame(s, vec![Event::PointerMoved(b)], mods);
        frame(
            s,
            vec![Event::PointerButton {
                pos: b,
                button,
                pressed: false,
                modifiers: mods,
            }],
            mods,
        );
    };
    drag(
        &mut s,
        pos2(90., 127.),
        pos2(159., 127.),
        PointerButton::Primary,
        Modifiers::NONE,
    );
    assert!(s.p.tracks[0].level > 1.4);
    drag(
        &mut s,
        pos2(207., 127.),
        pos2(207., 97.),
        PointerButton::Primary,
        Modifiers::NONE,
    );
    assert!(s.p.tracks[0].pan > 0.1);
    drag(
        &mut s,
        pos2(19., 88.),
        pos2(19., 88.),
        PointerButton::Primary,
        Modifiers::NONE,
    );
    assert!(s.p.tracks[0].mute);
    drag(
        &mut s,
        pos2(19., 144.),
        pos2(19., 144.),
        PointerButton::Primary,
        Modifiers::NONE,
    );
    assert!(s.p.tracks[0].solo);
    drag(
        &mut s,
        pos2(267., 80.),
        pos2(402., 193.),
        PointerButton::Primary,
        Modifiers::CTRL,
    );
    assert_eq!(s.nav.selected.len(), 2);
    drag(
        &mut s,
        pos2(265., 80.),
        pos2(430., 127.),
        PointerButton::Secondary,
        Modifiers::NONE,
    );
    assert!(s.zone.is_some());
    assert_eq!(s.p.tracks[0].clips.len(), 1);
    s.nav.selected.clear();
    drag(
        &mut s,
        pos2(292., 98.),
        pos2(295., 200.),
        PointerButton::Primary,
        Modifiers::NONE,
    );
    assert_eq!(s.p.tracks[1].clips.len(), 2);
    let del = |s: &mut super::Studio| {
        let _ = ctx.run(
            RawInput {
                events: vec![
                    Event::Key {
                        key: Key::Delete,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    },
                    Event::Key {
                        key: Key::Delete,
                        physical_key: None,
                        pressed: false,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ctx| s.shortcuts(ctx),
        );
    };
    del(&mut s);
    assert_eq!(s.p.tracks[1].clips.len(), 1);
    del(&mut s);
    assert_eq!(s.p.tracks.len(), 2);
    drag(
        &mut s,
        pos2(48., 90.),
        pos2(48., 90.),
        PointerButton::Primary,
        Modifiers::NONE,
    );
    assert!(s.nav.track_focus);
    assert_eq!(s.sel, 0);
    del(&mut s);
    assert_eq!(s.p.tracks.len(), 1);
    del(&mut s);
    assert_eq!(s.p.tracks.len(), 1);
}
#[test]
fn automation_returns_to_manual_value() {
    let mut t = Track::new(Sound::Keys, 0);
    t.level = 0.75;
    t.auto = vec![[4., 0.2], [8., 0.6]];
    t.native
        .lanes
        .push(("Volume".into(), 0., 1., t.auto.clone()));
    let mut fx = crate::dsp::Fx::new(&t, 48000., 120.);
    for (x, v, gain) in [
        (0., 0.75, 1.),
        (4., 0.2, 0.2),
        (6., 0.4, 0.4),
        (8., 0.6, 0.6),
        (9., 0.75, 1.),
        (6., 0.4, 0.4),
        (2., 0.75, 1.),
    ] {
        fx.automate(&mut t, x);
        assert!((t.level - v).abs() < 0.0001);
        assert!((t.gain(x) - gain).abs() < 0.0001);
    }
}
#[test]
#[ignore = "Requires an isolated Windows audio route; opt in manually"]
fn live_take() {
    use eframe::egui::*;
    let mut s = super::Studio::new(None);
    s.p = Project::demo();
    s.a = Some(Audio::open(&s.p, "", 0).unwrap());
    s.sel = 1;
    s.prefs.input = s.a.as_ref().unwrap().name.clone();
    s.prefs.monitor = false;
    let ctx = Context::default();
    let key = |s: &mut super::Studio| {
        let _ = ctx.run(
            RawInput {
                modifiers: Modifiers::CTRL,
                events: vec![Event::Key {
                    key: Key::R,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::CTRL,
                }],
                ..Default::default()
            },
            |ctx| s.shortcuts(ctx),
        );
    };
    key(&mut s);
    assert!(s.recording());
    std::thread::sleep(std::time::Duration::from_millis(450));
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 600.))),
            events: vec![Event::Key {
                key: Key::R,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: Modifiers::CTRL,
            }],
            ..Default::default()
        },
        |ctx| {
            s.tick(ctx);
            CentralPanel::default().show(ctx, |ui| s.playlist(ui));
        },
    );
    assert!(s.record_peaks.len() > 100);
    assert!(s.record_peaks.iter().any(|v| v[1] > 0.00001));
    s.path = Some(std::env::temp_dir().join("test-live.rustle"));
    key(&mut s);
    assert!(!s.recording());
    assert_eq!(s.p.tracks.len(), 7);
    assert_eq!(s.p.tracks[6].routing.parent, Some(1));
    assert!(s.p.tracks[6].clips.last().unwrap().source.is_some());
    assert_eq!(s.sel, 1);
    s.prefs.nested = true;
    s.new_take();
    assert_eq!(s.p.tracks[7].routing.parent, Some(1));
    assert_eq!(s.p.tracks[6].clips.len(), 1);
}
#[test]
fn flp_copy() {
    let mut raw = b"FLhd".to_vec();
    raw.extend([6, 0, 0, 0, 0, 0, 1, 0, 96, 0]);
    raw.extend(b"FLdt");
    let mut evt = vec![156];
    evt.extend(120000u32.to_le_bytes());
    evt.extend([65, 1, 0, 224, 24]);
    let mut note = [0u8; 24];
    note[8] = 96;
    note[12] = 64;
    note[21] = 100;
    evt.extend(note);
    evt.extend([233, 32]);
    let mut clip = [0u8; 32];
    clip[5] = 80;
    clip[6] = 1;
    clip[7] = 80;
    clip[8] = 192;
    evt.extend(clip);
    raw.extend((evt.len() as u32).to_le_bytes());
    raw.extend(evt);
    let path = std::env::temp_dir().join(format!("example-{}.flp", std::process::id()));
    std::fs::write(&path, &raw).unwrap();
    let p = super::flp::parse(&path, &[]).unwrap().0;
    assert_eq!(p.bpm, 120.);
    assert_eq!(p.tracks[0].patterns[1][0].key, 64);
    assert_eq!(p.tracks[0].clips[0].len, 8.);
    assert_eq!(std::fs::read(&path).unwrap(), raw);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn precision_and_session() {
    let mut p = Project::arrangement();
    p.tracks[0].native.bands[3] = [1200., 4., 1.4];
    let path = std::env::temp_dir().join(format!("rustle05-{}.rustle", std::process::id()));
    p.save(&path).unwrap();
    let q = Project::load(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(q.tracks[0].native.bands, p.tracks[0].native.bands);
    assert_eq!(q.tracks[0].native.lanes, p.tracks[0].native.lanes);
    let mut c = Clip::new(0., 8., 0);
    c.fade = 4.;
    c.curve = 2.;
    assert!(c.envelope(2.) < 0.5);
    assert_eq!(c.envelope(4.), 1.);
}

fn of(name: &str, or: usize) -> usize {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or)
}
// RUSTLE_TEST_SONG with the first RUSTLE_TEST_CAP of its plug-ins.
pub fn some_of_a_song() -> Project {
    let t = std::time::Instant::now();
    let mut p = Project::load(std::env::var("RUSTLE_TEST_SONG").unwrap().as_ref()).unwrap();
    println!("read in {:?}", t.elapsed());
    let mut n = 0;
    for t in p.tracks.iter_mut().chain(std::iter::once(&mut p.bus)) {
        for s in t.instrument.iter_mut().chain(&mut t.inserts).filter(|s| !s.path.as_os_str().is_empty() && s.native().is_none()) {
            n += 1;
            if n > of("RUSTLE_TEST_CAP", 30) {
                *s = Default::default();
            }
        }
    }
    println!("{n} plug-ins");
    p
}
// A copy of a real song: how long it takes to open, and whether it plays in time right away.
#[test]
#[ignore = "Needs a song and its plug-ins"]
fn a_big_song_opens_and_plays() {
    use std::time::{Duration, Instant};
    let mut p = some_of_a_song();
    let t = Instant::now();
    let failed = super::revive(&mut p, 48000, &|_| ());
    println!("plug-ins, started in {:?}, failed {failed:?}", t.elapsed());
    std::thread::sleep(Duration::from_secs(of("RUSTLE_TEST_WAIT", 0) as u64));
    let t = Instant::now();
    let mut e = crate::engine::Engine::new(&p, 48000).live();
    println!("engine in {:?}", t.elapsed());
    crate::pool::hurry();
    for round in 0..2 {
        let (start, at) = (Instant::now(), of("RUSTLE_TEST_AT", 0) as u64 * 48000);
        let block = Duration::from_secs_f64(crate::host::N as f64 / 48000.);
        let mut took = vec![];
        let mut late = Duration::ZERO;
        for k in 0..of("RUSTLE_TEST_SECONDS", 8) as u32 * 188 {
            let due = block * k;
            while start.elapsed() < due {
                std::thread::sleep(Duration::from_micros(300));
            }
            let t = Instant::now();
            for f in 0..crate::host::N as u64 {
                std::hint::black_box(e.frame(at + k as u64 * crate::host::N as u64 + f, false));
            }
            took.push(t.elapsed().as_secs_f32() * 1000.);
            late = late.max(start.elapsed().saturating_sub(due + block));
        }
        let first = took.iter().take(188).fold(0f32, |a, b| a.max(*b));
        let over = took.iter().filter(|t| **t > 5.33).count();
        let mut s = took.clone();
        s.sort_by(f32::total_cmp);
        println!("round {round}: middle {:.2} ms, 99% {:.2}, longest {:.1}, longest of the first second {first:.1}, over {over} of {}, behind up to {late:?}", s[s.len() / 2], s[s.len() * 99 / 100], s[s.len() - 1], s.len());
    }
}
#[test]
#[ignore]
fn automatic_recall() {
    let path = std::env::var("RUSTLE_TEST_FX").unwrap();
    let mut p = Project::demo();
    let mut insert = crate::host::Insert::load(std::path::Path::new(&path), 48000, &[]).unwrap();
    insert.wet = 0.7;
    p.tracks[0].inserts.push(insert);
    p.capture().unwrap();
    let file = std::env::temp_dir().join(format!("rustle-auto-{}.rustle", std::process::id()));
    p.save(&file).unwrap();
    drop(p);
    let mut s = super::Studio::new(Some(file.clone()));
    let (rx, _, _) = s.opening.take().unwrap();
    let (p, _, errors) = rx
        .recv_timeout(std::time::Duration::from_secs(30))
        .unwrap()
        .unwrap();
    std::fs::remove_file(file).unwrap();
    assert!(errors.is_empty(), "{errors:?}");
    let slot = &p.tracks[0].inserts[0];
    assert!(slot.live.is_some());
    assert_eq!(slot.wet, 0.7);
}

#[test]
fn dummy_take_rejects_recording_without_adding_track() {
    let mut s = super::Studio::new(None);
    s.p = Project::demo();
    s.sel = 1;
    let tracks = s.p.tracks.len();
    s.record();
    assert!(!s.recording());
    assert_eq!(s.p.tracks.len(), tracks);
    assert!(s.status.contains("Dummy Audio"));
}
// Performance baseline. Run with:
//   cargo test --release perf_ -- --ignored --nocapture --test-threads 1
// The digest covers every output bit, so an optimization that alters the mix is visible.
fn digest(p: &Project, frames: u64) -> (u64, std::time::Duration, std::time::Duration) {
    let mut e = Engine::new(p, 48000);
    let start = std::time::Instant::now();
    let mut worst = std::time::Duration::ZERO;
    let mut hash = 0xcbf29ce484222325u64;
    let mut i = 0;
    while i < frames {
        let block = std::time::Instant::now();
        for _ in 0..crate::host::N {
            for v in e.frame(i, false) {
                hash = (hash ^ v.to_bits() as u64).wrapping_mul(0x100000001b3);
            }
            i += 1;
        }
        worst = worst.max(block.elapsed());
    }
    (hash, start.elapsed(), worst)
}
fn perf_audio(seconds: usize) -> Vec<Frame> {
    let mut x = 1u32;
    (0..48000 * seconds)
        .map(|i| {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            let a = (i as f32 * 0.0289).sin() * 0.3 + x as i32 as f32 / 2147483648. * 0.02;
            [a, a * 0.8]
        })
        .collect()
}
#[test]
#[ignore = "Performance measurement"]
fn perf_engine() {
    let mut synth = Project::arrangement();
    synth.tracks = synth.tracks.iter().cycle().take(60).cloned().collect();
    let audio = |n: usize, edit: &dyn Fn(usize, &mut Track)| {
        let mut p = Project::blank();
        p.bpm = 120.;
        for i in 0..n {
            let mut t = Track::sample("a".into(), perf_audio(12), 44100, 120., 0.);
            edit(i, &mut t);
            p.tracks.push(t);
        }
        p
    };
    for (name, p) in [
        ("demo song", crate::demo::song()),
        ("synth 60 tracks", synth),
        ("audio 40 tracks", audio(40, &|_, _| {})),
        ("audio 40 pitched", audio(40, &|i, t| t.pitch = 1. + (i % 5) as f32)),
        ("audio 40 muted clips", audio(40, &|_, t| t.clips[0].muted = true)),
        ("audio 20 full fx", audio(20, &|_, t| {
            t.eq = [2., -1., 3.];
            t.comp = 0.4;
            t.echo = 0.2;
            t.room = 0.2;
            t.drive = 0.1;
            t.cutoff = 9000.;
            t.native.bands[2][1] = 3.;
        })),
        ("silent 40 with fx", {
            // Only the last eight seconds are silent: this is where denormals used to pile up.
            let mut p = audio(40, &|_, t| {
                t.eq = [2., -1., 3.];
                t.echo = 0.2;
                t.room = 0.2;
                t.cutoff = 9000.;
                t.native.bands[2][1] = 3.;
            });
            for t in &mut p.tracks {
                t.clips[0].len = 0.5;
            }
            p
        }),
        ("audio 8 tuned", audio(8, &|_, t| t.tune = 0.8)),
    ] {
        let (hash, all, worst) = digest(&p, 960_000);
        println!("{name:22} 20s in {all:>10.2?}  worst block {worst:>9.2?}  digest {hash:016x}");
    }
}
#[test]
#[ignore = "Performance measurement"]
fn perf_files() {
    let mut p = Project::blank();
    p.bpm = 120.;
    p.bars = 16;
    for _ in 0..8 {
        p.tracks.push(Track::sample("a".into(), perf_audio(60), 48000, 120., 0.));
    }
    let dir = std::env::temp_dir().join(format!("rustle-perf-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("perf.rustle");
    p.save(&path).unwrap();
    let time = |name: &str, f: &dyn Fn()| {
        let mut all: Vec<_> = (0..5)
            .map(|_| {
                let start = std::time::Instant::now();
                f();
                start.elapsed()
            })
            .collect();
        all.sort();
        println!("{name:22} median {:>10.2?}", all[2]);
    };
    time("save 184 MB", &|| p.save(&path).unwrap());
    time("load 184 MB", &|| drop(Project::load(&path).unwrap()));
    let wave = dir.join("perf.wav");
    time("export normalized 32s", &|| {
        render::export(&p, &wave, 48000, 24, false, true, false).unwrap();
    });
    for file in [&path, &wave] {
        let hash = std::fs::read(file).unwrap().iter().fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ *b as u64).wrapping_mul(0x100000001b3)
        });
        println!("{:22} digest {hash:016x}", file.extension().unwrap().to_string_lossy());
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn native_panels_fit_small_windows() {
    use crate::native::Kind;
    use eframe::egui::*;
    let mut s = super::Studio::new(None);
    s.p = Project::demo();
    let at = s.p.tracks.len() - 1;
    for kind in crate::native::EFFECTS {
        s.p.tracks[at].inserts.push(kind.insert());
    }
    s.p.tracks[at].instrument = Some(Kind::Flux.insert());
    let count = s.p.tracks[at].inserts.len();
    for slot in (0..count).chain([crate::panels::SYNTH]) {
        let ctx = Context::default();
        s.fx.panels.open = vec![(at, slot)];
        // The smallest window that the app allows, at its default zoom.
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(888., 600.));
        for _ in 0..4 {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ctx| s.native_panels(ctx),
            );
        }
        let kind = s.p.tracks[at].slot_mut(slot).unwrap().native().unwrap();
        let id = Id::new(("native", at, slot, kind.info().0));
        let r = ctx.memory(|m| m.area_rect(id)).unwrap();
        assert!(screen.contains_rect(r), "{slot} {r:?}");
    }
    // Removing the track closes its editor instead of touching another one.
    s.p.tracks.truncate(at);
    s.native_panels(&Context::default());
    assert!(s.fx.panels.open.is_empty());
}

#[test]
#[ignore = "Uses the process-wide export state. Run it alone"]
fn export_reports_progress_and_cancels() {
    let p = Project::demo();
    let path = std::env::temp_dir().join(format!("rustle-cancel-{}.wav", std::process::id()));
    crate::render::begin(1);
    crate::render::section(&p, &path, 48000, 16, false, true, false, None).unwrap();
    assert_eq!(crate::render::done(), 1.);
    std::fs::remove_file(&path).unwrap();
    crate::render::begin(1);
    crate::render::cancel();
    let e = crate::render::section(&p, &path, 48000, 16, false, true, false, None);
    assert_eq!(e.unwrap_err(), "Export cancelled");
    assert!(!path.exists());
    let part = path.with_extension(format!("{}.wav.part", std::process::id()));
    assert!(!part.exists());
}

#[test]
fn the_wheel_turns_knobs() {
    use eframe::egui::*;
    let ctx = Context::default();
    let (mut a, mut b, mut time) = (0.5f32, 0.5f32, 1.);
    let mut offset = 0.;
    let mut frame = |at: Pos2, y: f32, shift: bool, a: &mut f32, b: &mut f32, wait: f64| {
        time += wait;
        let modifiers = Modifiers { shift, ..Default::default() };
        let mut events = vec![Event::PointerMoved(at)];
        if y != 0. {
            events.push(Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta: vec2(0., y),
                modifiers,
            });
        }
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(300., 200.))),
            time: Some(time),
            modifiers,
            events,
            ..Default::default()
        };
        let mut turning = false;
        let _ = ctx.run(input, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                let out = ScrollArea::vertical().show(ui, |ui| {
                    crate::ui::dial(ui, "A", a, 0., 1., 0.5, Color32::WHITE);
                    crate::ui::dial(ui, "B", b, 0., 1., 0.5, Color32::WHITE);
                    ui.allocate_space(vec2(100., 900.));
                });
                offset = out.state.offset.y;
            });
            turning = crate::navigation::rest_wheel(ctx);
        });
        (offset, turning)
    };
    let (knob, empty) = (pos2(40., 45.), pos2(250., 150.));
    for _ in 0..3 {
        frame(knob, 0., false, &mut a, &mut b, 0.02);
    }
    let (_, turning) = frame(knob, 1., false, &mut a, &mut b, 0.02);
    assert!(a > 0.5 && b == 0.5 && turning, "{a} {b}");
    let up = a - 0.5;
    frame(knob, -2., false, &mut a, &mut b, 0.02);
    assert!((a - (0.5 - up)).abs() < 1e-4);
    // Shift is finer, and the list below stays where it is.
    let before = a;
    let (offset, _) = frame(knob, 1., true, &mut a, &mut b, 0.02);
    assert!((a - before - up * 0.1).abs() < 1e-4 && offset == 0.);
    let (_, turning) = frame(knob, 0., false, &mut a, &mut b, 1.);
    assert!(!turning);
    // A knob that a scrolling list brings under the pointer is left alone.
    frame(empty, 0., false, &mut a, &mut b, 0.02);
    frame(empty, -1., false, &mut a, &mut b, 0.02);
    let held = (a, b);
    let mut offset = 0.;
    for _ in 0..5 {
        offset = frame(knob, -1., false, &mut a, &mut b, 0.02).0;
    }
    assert!(offset > 10. && held == (a, b), "{offset} {held:?} {a} {b}");
}


// Optional integration test. RUSTLE_TEST_CHAIN is a semicolon-separated list
// of installed effects. Exercise both track and master inserts in real time.
#[test]
#[ignore = "VST3 local"]
fn realtime_insert_chain() {
    use crate::host::{Editor, Insert, N};
    use std::time::{Duration, Instant};
    let mut p = Project::blank();
    let mut track = Track::sample("Signal".into(), perf_audio(6), 48000, p.bpm, 0.);
    for path in std::env::split_paths(&std::env::var_os("RUSTLE_TEST_CHAIN").unwrap()) {
        track.inserts.push(Insert::load(&path, 48000, &[]).unwrap());
    }
    assert!(track.inserts.len() >= 2);
    p.bus.inserts.push(track.inserts.pop().unwrap());
    p.tracks.push(track);
    let mut engine = Engine::new(&p, 48000);
    let live = p.tracks[0].inserts[0].live.clone().unwrap();
    let _editor = Editor::open(live).unwrap();
    let mut times = Vec::with_capacity(900);
    let mut peak = 0f32;
    let start = Instant::now();
    for block in 0..900 {
        let now = Instant::now();
        for j in 0..N {
            let frame = engine.frame((block * N + j) as u64, false);
            for s in frame {
                assert!(s.is_finite());
                peak = peak.max(s.abs());
            }
        }
        times.push(now.elapsed().as_micros());
        let next = Duration::from_secs_f64(((block + 1) * N) as f64 / 48000.);
        std::thread::sleep(next.saturating_sub(start.elapsed()));
    }
    times.sort_unstable();
    println!("full chain: 900 blocks, median {} us, p99 {} us, max {} us, {} late",
        times[450], times[891], times[899], times.iter().filter(|&&t| t > 5333).count());
    assert!(peak > 0.0001);
    for fx in p.tracks[0].inserts.iter().chain(&p.bus.inserts) {
        assert_eq!(fx.errors.load(Relaxed), 0, "{}", fx.name);
        assert!(!fx.disconnected(), "{}", fx.name);
    }
    p.capture().unwrap();
}
// What each effect costs, and how long the window takes to draw while nothing changes.
#[test]
#[ignore = "Performance measurement"]
fn perf_effects() {
    use crate::native::{starts, EFFECTS};
    let sound = perf_audio(4);
    for kind in EFFECTS {
        let mut v = kind.values(&[]);
        if let Some(s) = starts(kind).get(1) {
            crate::native::apply(kind, &mut v, s.1);
        }
        let mut slot = kind.insert();
        slot.data = kind.pack(&v, &[]);
        let mut unit = crate::native::Unit::new(&slot, 48000., 120.).unwrap();
        let start = std::time::Instant::now();
        let mut buf = [[0f32; 2]; crate::host::N];
        let mut hash = 0xcbf29ce484222325u64;
        for block in sound.chunks_exact(crate::host::N) {
            buf.copy_from_slice(block);
            unit.process(&slot, &mut buf, 0.);
            for v in buf.iter().flatten() {
                hash = (hash ^ v.to_bits() as u64).wrapping_mul(0x100000001b3);
            }
        }
        let share = start.elapsed().as_secs_f64() / 4.;
        println!("{:20} {:.2}% of one core  {hash:016x}", kind.info().1, share * 100.);
    }
}
// The same as on a real device: one block after the other at the time it is due, beside a
// window that is busy. Tells how late blocks get and what the waiting costs.
#[test]
#[ignore = "Performance measurement"]
fn a_song_at_its_own_pace() {
    use std::time::{Duration, Instant};
    let var = |k: &str| std::env::var(k).ok();
    let p = Project::load(var("RUSTLE_TEST_SONG").unwrap().as_ref()).unwrap().offline(48000).unwrap();
    let at = (var("RUSTLE_TEST_FROM").map_or(700., |v| v.parse::<f64>().unwrap()) * 48000. * 15. / p.bpm as f64) as u64 / 256 * 256;
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    for _ in 0..var("RUSTLE_TEST_BUSY").map_or(0, |v| v.parse().unwrap()) {
        let stop = stop.clone();
        std::thread::spawn(move || while !stop.load(Relaxed) { std::hint::spin_loop() });
    }
    let cost = std::thread::spawn(move || {
        crate::pool::hurry();
        let mut e = crate::engine::Engine::new(&p, 48000).live();
        let (start, mut cost) = (Instant::now(), vec![]);
        for b in 0..2800u64 {
            let due = Duration::from_nanos(b * 256 * 1_000_000_000 / 48000);
            std::thread::sleep(due.saturating_sub(start.elapsed()));
            let t = Instant::now();
            e.frame(at + b * 256, false);
            cost.push(t.elapsed().as_secs_f64() * 48000. / 2.56);
        }
        cost.split_off(400)
    }).join().unwrap();
    stop.store(true, Relaxed);
    let late = cost.iter().filter(|c| **c > 100.).count();
    let mut cost = cost;
    cost.sort_by(f64::total_cmp);
    let q = |u: f64| cost[(u * (cost.len() - 1) as f64) as usize];
    println!("pace mean {:.1}% median {:.1}% p95 {:.1}% p99 {:.1}% max {:.1}% late {late}", cost.iter().sum::<f64>() / cost.len() as f64, q(0.5), q(0.95), q(0.99), q(1.));
}
#[test]
#[ignore = "Performance measurement"]
fn perf_window() {
    let ctx = eframe::egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut s = super::Studio::new(None);
    s.landing = false;
    s.p = crate::demo::song();
    if let Ok(song) = std::env::var("RUSTLE_TEST_SONG") {
        s.p = Project::load(song.as_ref()).unwrap();
        s.audio_draft = (4, String::new(), String::new(), 0);
        s.settle_audio(false);
        s.prev = s.p.clone();
        s.seek(700.);
        s.play();
    }
    for (tab, name) in ["Channel Rack", "Piano Roll", "Mixer"].into_iter().enumerate() {
        s.tab = tab;
        let mut spent = [std::time::Duration::ZERO; 2];
        let mut shapes = 0;
        for i in 0..240 {
            let input = eframe::egui::RawInput {
                screen_rect: Some(eframe::egui::Rect::from_min_size(eframe::egui::Pos2::ZERO, eframe::egui::vec2(1920., 1040.))),
                time: Some((tab * 240 + i) as f64 / 60.),
                ..Default::default()
            };
            let start = std::time::Instant::now();
            let out = ctx.run(input, |ctx| eframe::App::update(&mut s, ctx, &mut frame));
            let laid = start.elapsed();
            shapes = out.shapes.len();
            if i == 0 && std::env::var("SHAPES").is_ok() {
                let mut kinds = std::collections::BTreeMap::<String, (usize, std::time::Duration)>::new();
                for s in &out.shapes {
                    let name = format!("{:?}", s.shape);
                    let name = name.split(['(', ' ']).next().unwrap().to_string();
                    let start = std::time::Instant::now();
                    let _ = ctx.tessellate(vec![s.clone()], 1.);
                    let k = kinds.entry(name).or_default();
                    (k.0, k.1) = (k.0 + 1, k.1 + start.elapsed());
                }
                println!("{kinds:?}");
            }
            let _ = ctx.tessellate(out.shapes, out.pixels_per_point);
            if i > 60 {
                spent[0] += laid;
                spent[1] += start.elapsed() - laid;
            }
        }
        println!("{name:14} layout {:.2?}  triangles {:.2?}  {shapes} shapes", spent[0] / 179, spent[1] / 179);
    }
}
// Which track and which effect of a song needs the time.
#[test]
#[ignore = "Performance measurement"]
fn perf_song() {
    let p = crate::demo::song();
    let time = |p: &Project| {
        let (_, all, worst) = digest(p, 480_000);
        (all.as_secs_f64() * 10., worst.as_secs_f64() * 1000.)
    };
    let mut one = p.clone();
    println!("whole song {:.1?}", time(&one));
    for t in &mut one.tracks {
        t.clips.clear();
        t.inserts.clear();
    }
    println!("no tracks {:.1?}", time(&one));
    one.bus.inserts.clear();
    println!("no master {:.1?}", time(&one));
    let mut e = Engine::new(&one, 48000);
    for second in 0..6u64 {
        let start = std::time::Instant::now();
        for i in 0..48000 {
            e.frame(second * 48000 + i, false);
        }
        println!("no: second {second}: {:.1?}", start.elapsed());
    }
    for t in &mut one.tracks {
        t.instrument = None;
    }
    println!("no instruments {:.1?}", time(&one));
    let mut e = Engine::new(&p, 48000);
    let mut slow = vec![];
    for b in 0..3000u64 {
        let start = std::time::Instant::now();
        for i in 0..crate::host::N as u64 {
            e.frame(b * crate::host::N as u64 + i, false);
        }
        slow.push((start.elapsed(), b));
    }
    slow.sort();
    println!("slowest whole {:.1?}  middle {:.1?}", &slow[2992..], slow[1500]);
    for i in 0..p.tracks.len() {
        one.tracks = p.tracks.clone();
        for (k, t) in one.tracks.iter_mut().enumerate() {
            if k != i {
                t.clips.clear();
                t.inserts.clear();
            }
        }
        let (all, worst) = time(&one);
        let t = &p.tracks[i];
        let names: Vec<_> = t.inserts.iter().map(|s| s.name.as_str()).collect();
        let inst = t.instrument.as_ref().map_or("", |s| s.name.as_str());
        println!("{:14} {all:5.1}%  worst {worst:5.2} ms  {inst}  {names:?}", t.name);
    }
}
#[test]
fn closing_a_project_returns_to_the_start_page() {
    let dir = std::env::temp_dir().join(format!("rustle-close-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Song.rustle");
    let mut s = super::Studio::new(None);
    s.landing = false;
    s.p = Project::demo();
    s.prev = s.p.clone();
    s.path = Some(path.clone());
    let count = s.p.tracks.len();
    (s.dirty, s.changed) = (true, true);
    s.close_project();
    // It asks first, and nothing happens until there is an answer.
    assert!(s.question.is_some() && !s.landing);
    s.answer(None);
    assert!(s.question.is_none() && !s.landing && s.dirty);
    s.close_project();
    s.answer(Some(true));
    assert!(s.landing && !s.dirty && !s.changed && s.path.is_none());
    assert!(s.undo.is_empty() && s.p.tracks.len() != count);
    // The work was saved and is on the list of recent projects.
    assert_eq!(s.prefs.recent[0], path);
    assert_eq!(Project::load(&path).unwrap().tracks.len(), count);
    // A demo song goes away without a question.
    s.landing = false;
    (s.demo, s.dirty) = (true, true);
    s.close_project();
    assert!(s.landing && s.path.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}
// What one turn of a knob costs the window in a real song: RUSTLE_TEST_SONG.
#[test]
#[ignore]
fn the_cost_of_a_change() {
    let p = Project::load(std::env::var("RUSTLE_TEST_SONG").unwrap().as_ref()).unwrap();
    let all = || p.tracks.iter().flat_map(|t| t.inserts.iter().chain(&t.instrument)).chain(&p.bus.inserts);
    let notes: usize = p.tracks.iter().flat_map(|t| &t.patterns).map(|n| n.len()).sum();
    println!(
        "{} tracks, {} clips, {notes} notes, {} plug-ins, {} effects of Rustle, their settings {} KB",
        p.tracks.len(),
        p.tracks.iter().map(|t| t.clips.len()).sum::<usize>(),
        all().filter(|v| v.native().is_none()).count(),
        all().filter(|v| v.native().is_some()).count(),
        all().map(|v| v.data.len()).sum::<usize>() >> 10,
    );
    let took = |name: &str, f: &mut dyn FnMut()| {
        let mut all: Vec<f64> = (0..30)
            .map(|_| {
                let t = std::time::Instant::now();
                f();
                t.elapsed().as_secs_f64() * 1000.
            })
            .collect();
        all.sort_by(f64::total_cmp);
        println!("{name}: {:.2} ms, worst {:.2} ms", all[15], all[29]);
    };
    took("copy of the song", &mut || drop(std::hint::black_box(p.clone())));
    let mut made = vec![];
    took("new engine", &mut || made.push(crate::engine::Engine::new(&p, 48000).live()));
    took("old engine away", &mut || drop(made.pop()));
    let mut s = super::Studio::new(None);
    s.p = p.clone();
    s.prev = p.clone();
    took("tidy", &mut || {
        s.tidy_tracks();
    });
    took("names", &mut || crate::co::name(&mut s.p));
    took("tuning", &mut || {
        s.p.carry_tuning(&s.prev);
    });

}
// How much of the time a real song needs, on one core and on several, and that both sound
// the same. RUSTLE_TEST_SONG, RUSTLE_TEST_FROM and RUSTLE_TEST_EXE say what to play.
#[test]
#[ignore]
fn the_cost_of_a_song() {
    let var = |k: &str| std::env::var(k).ok();
    let p = Project::load(var("RUSTLE_TEST_SONG").unwrap().as_ref()).unwrap();
    let hz = 48000;
    let from: f64 = var("RUSTLE_TEST_FROM").map_or(256., |v| v.parse().unwrap());
    let n = crate::host::N;
    let at = (from * hz as f64 * 15. / p.bpm as f64) as u64 / n as u64 * n as u64;
    let run = |alone: bool, p: &Project| {
        let mut e = crate::engine::Engine::new(p, hz).live();
        if alone {
            e.alone();
        }
        e.listen_in();
        let (mut cost, mut sum) = (vec![], 0f64);
        let mut each = vec![0f64; p.tracks.len()];
        for b in 0..2400u64 {
            let t = std::time::Instant::now();
            e.frame(at + b * n as u64, false);
            let us = t.elapsed().as_micros() as f64;
            for k in 0..n as u64 {
                sum += e.frame(at + b * n as u64 + k, false).iter().map(|v| (*v as f64).powi(2)).sum::<f64>();
            }
            for (k, v) in each.iter_mut().enumerate() {
                *v += e.heard(k).0.iter().map(|f| (f[0] as f64).powi(2)).sum::<f64>();
            }
            if b > 300 {
                cost.push(us * hz as f64 / (n as f64 * 1e6) * 100.);
            }
        }
        cost.sort_by(f64::total_cmp);
        let q = |u: f64| cost[(u * (cost.len() - 1) as f64) as usize];
        println!("{} mean {:.1}% median {:.1}% p95 {:.1}% p99 {:.1}% max {:.1}% rms {:.5}", if alone { "one core " } else { "all cores" }, cost.iter().sum::<f64>() / cost.len() as f64, q(0.5), q(0.95), q(0.99), q(1.), (sum / 1e6).sqrt());
        println!("track {}", p.tracks.iter().zip(&each).map(|(t, v)| format!("{} {:.4}", t.name, v.sqrt())).collect::<Vec<_>>().join(" | "));
    };
    let order = var("RUSTLE_TEST_ORDER").unwrap_or("1a".into());
    for c in order.chars() {
        run(c == '1', &p.offline(hz).unwrap());
    }
}
// Several cores must not change a single sample, whatever feeds what.
#[test]
fn several_cores_sound_like_one() {
    let mut p = Project::arrangement();
    let n = p.tracks.len();
    assert!(n > 4, "{n}");
    for (i, t) in p.tracks.iter_mut().enumerate() {
        t.inserts.push([crate::native::Kind::Reverb, crate::native::Kind::Compressor, crate::native::Kind::Delay][i % 3].insert());
    }
    // One track ducks another one, and two go through a third.
    assert!(p.route(0, 1, 3));
    p.make_bus(n - 1);
    assert!(p.route(2, n - 1, 2) && p.route(3, n - 1, 2));
    let p = p.offline(48000).unwrap();
    let (mut one, mut all) = (crate::engine::Engine::new(&p, 48000), crate::engine::Engine::new(&p, 48000));
    one.alone();
    let mut top = 0f32;
    for i in 0..48000 * 12 {
        let (a, b) = (one.frame(i, false), all.frame(i, false));
        assert_eq!(a.map(f32::to_bits), b.map(f32::to_bits), "sample {i}");
        top = top.max(a[0].abs());
    }
    assert!(top > 0.05, "{top}");
}
// A voice without effects has to come out as it was recorded, also while the song is edited.
#[test]
fn a_plain_voice_stays_as_it_is() {
    let hz = 48000;
    let mut seed = 7u32;
    let audio: Vec<Frame> = (0..hz * 4)
        .map(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            [(seed >> 8) as f32 / (1 << 24) as f32 * 0.4 - 0.2; 2]
        })
        .collect();
    let mut p = Project::blank();
    p.bpm = 112.;
    p.master = 1.;
    p.tracks = vec![Track::sample("Voice".into(), audio.clone(), hz, p.bpm, 0.), Track::new(Sound::Keys, 1)];
    p.tracks[0].level = 0.5;
    p.tracks[1].clips.clear();
    let mut e = crate::engine::Engine::new(&p, hz);
    for f in 0..hz as u64 * 3 {
        // Every few milliseconds something is changed: the name or another track.
        if f % 433 == 0 && f > 0 {
            p.tracks[0].name = format!("Voice {}", f / 1299);
            p.tracks[1].pan = (f % 5) as f32 * 0.1;
            let mut new = crate::engine::Engine::new(&p, hz);
            assert!(new.take_over(&mut e, true, f));
            e = new;
        }
        let (got, want) = (e.frame(f, false)[0], audio[f as usize][0] * 0.5);
        assert!((got - want).abs() < 1e-5, "{f}: {got} {want}");
    }
}
// A new tempo used to cut the end off a recording.
#[test]
fn a_recording_is_heard_to_its_end_at_any_tempo() {
    let hz = 8000;
    let mut p = Project::blank();
    p.bpm = 112.;
    p.tracks = vec![
        Track::sample("Voice".into(), vec![[0.2; 2]; hz as usize * 10], hz, p.bpm, 4.),
        Track::new(Sound::Kick, 0),
        Track::sample("Cut".into(), vec![[0.2; 2]; hz as usize * 4], hz, p.bpm, 0.),
    ];
    p.tracks[1].patterns[0].extend([Note::new(0., 36), Note::new(8., 36)]);
    // Another part of the same recording, and one that ends early on purpose.
    let mut c = p.tracks[2].clips[0].clone();
    (c.at, c.offset, c.len) = (40., 8., 8.);
    p.tracks[2].clips.push(c);
    let first = p.clone();
    let heard = |p: &Project, i: usize, j: usize| {
        let c = &p.tracks[i].clips[j];
        let s = 15. / p.bpm;
        (c.at, c.offset * s, c.len * s)
    };
    for bpm in [143., 70., 200., 90., 112.] {
        p.set_tempo(bpm);
        let (at, _, len) = heard(&p, 0, 0);
        assert!(at == 4. && (len - 10.).abs() < 0.01, "{bpm}: {len}");
        let n = p.tracks[0].patterns[0][0];
        assert!((n.len * 15. / bpm - 10.).abs() < 0.01);
        assert!(p.tracks[1].patterns[0][1].at == 8. && p.tracks[1].size == first.tracks[1].size);
        assert!((heard(&p, 2, 1).1 - heard(&first, 2, 1).1).abs() < 0.01);
        assert_eq!(p.tracks[2].clips[1].len, 8.);
        assert!(p.tracks.iter().flat_map(|t| &t.clips).all(|c| c.at + c.len <= p.bars as f32 * 16. + 0.1));
        let mut e = crate::engine::Engine::new(&p, hz);
        let end = ((4. * 15. / bpm + 9.95) * hz as f32) as u64;
        p.tracks[2].mute = true;
        assert!(e.frame(end, false)[0].abs() > 0.05, "{bpm}");
        p.tracks[2].mute = false;
    }
}
// Songs that were saved with a cut recording get its end back, and only that.
#[test]
fn a_cut_recording_gets_its_end_back() {
    let hz = 8000;
    let mut p = Project::blank();
    p.bpm = 112.;
    p.tracks = vec![
        Track::sample("Voice".into(), vec![[0.2; 2]; hz as usize * 10 + 77], hz, p.bpm, 0.),
        Track::sample("Trimmed".into(), vec![[0.2; 2]; hz as usize * 10 + 77], hz, p.bpm, 0.),
        Track::sample("Kick".into(), vec![[0.2; 2]; hz as usize], hz, p.bpm, 0.),
    ];
    p.tracks[1].clips[0].len = 30.;
    // A song that ends early on purpose stays as short as it is.
    let mut short = p.clone();
    short.bars = 1;
    (short.tracks[0].clips[0].at, short.bpm) = (20., 143.);
    short.tracks.truncate(1);
    short.restore_ends();
    assert!(short.bars == 1);
    short.set_tempo(200.);
    assert!(short.bars == 1);
    let mut pulled = p.tracks[0].clone();
    pulled.clips[0].len += 9.;
    p.tracks.push(pulled);
    let mut later = p.tracks[0].clone();
    (later.clips[0].offset, later.clips[0].at) = (8., 8.);
    later.clips[0].len -= 8.;
    p.tracks.push(later);
    p.tracks[2].patterns[0] = vec![Note::new(0., 60)];
    p.tracks[2].size = 16.;
    p.bpm = 143.;
    let path = std::env::temp_dir().join(format!("rustle-cut-{}.rustle", std::process::id()));
    p.save(&path).unwrap();
    let q = Project::load(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    let secs = |v: f32| v * 15. / 143.;
    assert!((secs(q.tracks[0].clips[0].len) - 10.0096).abs() < 0.01);
    assert!((secs(q.tracks[1].patterns[0][0].len) - 10.0096).abs() < 0.01);
    assert_eq!(q.tracks[1].clips[0].len, 30.);
    assert!((secs(q.tracks[3].clips[0].len) - 10.0096).abs() < 0.01);
    let c = &q.tracks[4].clips[0];
    assert!(c.offset == 8. && (secs(c.offset + c.len) - 10.0096).abs() < 0.01);
    assert_eq!(q.tracks[2].patterns[0][0].len, p.tracks[2].patterns[0][0].len);
}
// What opening a song of your own gives back: RUSTLE_TEST_SONG.
#[test]
#[ignore]
fn lengths_of_the_recordings_in_a_song() {
    let p = Project::load(std::env::var("RUSTLE_TEST_SONG").unwrap().as_ref()).unwrap();
    let s = 15. / p.bpm;
    println!("tempo {} bars {}", p.bpm, p.bars);
    for t in &p.tracks {
        for c in &t.clips {
            let a = c.source.as_deref().unwrap_or(t);
            let (full, n) = (a.audio.len() as f32 / a.hz.max(1) as f32, &t.patterns[c.pat]);
            let end = n.iter().map(|n| n.at + n.len).fold(0., f32::max);
            println!("{}: at {} from {:.2} s, heard {:.2} s, notes {} to {:.2} s, recording {full:.2} s", t.name, c.at, c.offset * s, c.len * s, n.len(), end * s);
        }
    }
}

#[test]
fn a_track_without_the_master_only_goes_where_it_is_sent() {
    let hz = 48000;
    let mut p = Project::blank();
    let wave = |f: f32| (0..hz).map(|i| [(i as f32 * f).sin() * 0.3; 2]).collect::<Vec<Frame>>();
    p.tracks.push(Track::sample("A".into(), wave(0.05), hz as u32, p.bpm, 0.));
    let mut bus = Track::new(Sound::Keys, 0);
    bus.clips.clear();
    bus.level = 1.;
    p.tracks.push(bus);
    let loud = |p: &Project| {
        let mut e = crate::engine::Engine::new(p, hz as u32);
        (0..9000u64).map(|n| e.frame(n, false)[0].abs()).fold(0., f32::max)
    };
    let whole = loud(&p);
    assert!(whole > 0.1 && p.route(0, usize::MAX, crate::project::CUT_OFF));
    assert_eq!(loud(&p), 0.);
    // Saved and opened it is the same.
    let file = std::env::temp_dir().join(format!("rustle-cut-{}.rustle", std::process::id()));
    p.save(&file).unwrap();
    let mut q = Project::load(&file).unwrap();
    let _ = std::fs::remove_file(&file);
    assert!(q.tracks[0].routing.cut && !q.tracks[1].routing.cut && q.tracks[0].native.lanes.is_empty());
    assert!(q.route(0, 1, 2));
    assert!(loud(&q) > whole * 0.3);
    assert!(q.route(0, usize::MAX, 0) && q.tracks[0].routing.sends.len() == 1);
    q.route(0, 1, 0);
    assert!((loud(&q) - whole).abs() < 1e-4);
}
#[test]
fn the_icon_of_a_track_is_kept() {
    let mut p = Project::blank();
    p.tracks.push(Track::new(Sound::Keys, 0));
    p.tracks.push(Track::new(Sound::Kick, 1));
    p.tracks[1].icon = crate::badge::find("rocket");
    let file = std::env::temp_dir().join(format!("rustle-icon-{}.rustle", std::process::id()));
    p.save(&file).unwrap();
    let q = Project::load(&file).unwrap();
    let _ = std::fs::remove_file(&file);
    let n = q.tracks.len();
    assert_eq!(crate::badge::name(q.tracks[n - 1].icon), "rocket");
    assert!(q.tracks[n - 2].icon == 0 && q.tracks[n - 1].native.lanes.is_empty());
    for i in 1..=u8::MAX {
        let Some(_) = crate::badge::glyph(i) else { break };
        assert_eq!(crate::badge::find(crate::badge::name(i)), i);
    }
}
// Ctrl and a click put clips together, in the Playlist as in the Piano Roll.
#[test]
fn ctrl_and_a_click_select_several() {
    use eframe::egui::*;
    let mut s = super::Studio::new(None);
    s.a = None;
    for i in 0..3 {
        let mut t = Track::new(Sound::Keys, i);
        t.clips = vec![Clip::new(0., 400., 0)];
        t.patterns[0] = vec![Note::new(0., 60), Note::new(4., 60), Note::new(8., 60)];
        s.push(t);
    }
    s.changed = false;
    let ctx = Context::default();
    let mut time = 0.;
    let mut click = |s: &mut super::Studio, pos: Pos2, modifiers: Modifiers, roll: bool| {
        let press = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers };
        for events in [vec![], vec![Event::PointerMoved(pos)], vec![press(true)], vec![], vec![press(false)], vec![]] {
            time += 0.4;
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 500.))), time: Some(time), modifiers, events, ..Default::default() };
            let _ = ctx.run(input, |ctx| {
                CentralPanel::default().show(ctx, |ui| if roll { s.lower(ui) } else { s.playlist(ui) });
            });
        }
    };
    let mut rows = [0.; 3];
    for y in (40..480).step_by(8) {
        s.clip = None;
        click(&mut s, pos2(700., y as f32), Modifiers::NONE, false);
        if s.clip == Some(0) {
            rows[s.sel] = y as f32;
        }
    }
    assert!(rows.iter().all(|y| *y > 0.), "{rows:?}");
    let spot = |k: usize| pos2(700., rows[k]);
    click(&mut s, spot(0), Modifiers::NONE, false);
    click(&mut s, spot(2), Modifiers::CTRL, false);
    let have = |s: &super::Studio| s.nav.selected.iter().copied().collect::<Vec<_>>();
    let sorted = |mut v: Vec<(usize, usize)>| { v.sort(); v };
    assert_eq!(sorted(have(&s)), [(0, 0), (2, 0)]);
    click(&mut s, spot(1), Modifiers::CTRL, false);
    click(&mut s, spot(0), Modifiers::CTRL, false);
    assert_eq!(sorted(have(&s)), [(1, 0), (2, 0)]);
    // The next click without Ctrl begins anew.
    click(&mut s, spot(0), Modifiers::NONE, false);
    assert!(s.p.tracks.iter().all(|t| t.clips.len() == 1 && t.clips[0].at == 0.));

    s.select(0);
    s.tab = 1;
    click(&mut s, pos2(2., 2.), Modifiers::NONE, true);
    let (grid, dx) = s.nav.roll.grid.unwrap();
    // The row of the notes is found by clicking with Ctrl, which never writes one.
    let y = (0..200).map(|k| grid.top() + 3. + k as f32 * 4.).take_while(|y| *y < grid.bottom()).find(|y| {
        s.nav.note_ids.clear();
        s.note = None;
        click(&mut s, pos2(grid.left() + dx * 0.3, *y), Modifiers::CTRL, true);
        s.nav.note_ids.len() == 1
    });
    let at = |k: f32| pos2(grid.left() + dx * (k + 0.3), y.expect("the notes are on the screen"));
    click(&mut s, at(0.), Modifiers::NONE, true);
    click(&mut s, at(8.), Modifiers::CTRL, true);
    assert_eq!(s.nav.note_ids.iter().copied().collect::<Vec<_>>(), [0, 2]);
    click(&mut s, at(0.), Modifiers::CTRL, true);
    assert_eq!(s.nav.note_ids.iter().copied().collect::<Vec<_>>(), [2]);
    assert_eq!(s.p.tracks[0].patterns[0].len(), 3);
}
// What the first seconds after opening a song cost, and again when everything is warm.
#[test]
#[ignore = "Performance measurement"]
fn perf_start() {
    let p = crate::demo::song();
    for round in 0..3 {
        let start = std::time::Instant::now();
        let mut e = Engine::new(&p, 48000);
        let made = start.elapsed();
        if round == 2 {
            e.alone();
        }
        let n = crate::host::N as u64;
        let mut each = vec![];
        for b in 0..1900u64 {
            let start = std::time::Instant::now();
            (0..n).for_each(|i| drop(e.frame(b * n + i, false)));
            each.push((start.elapsed(), b));
        }
        let all: std::time::Duration = each.iter().map(|e| e.0).sum();
        let thirds: Vec<_> = each.chunks(190).map(|c| c.iter().map(|e| e.0).sum::<std::time::Duration>()).collect();
        each.sort();
        println!("round {round}: made in {made:.1?}, 10 s in {all:.1?}, middle {:.1?}, slowest {:.1?}", each[950].0, &each[1892..]);
        println!("  by second {thirds:.1?}");
        if round == 0 {
            let start = std::time::Instant::now();
            for t in &p.tracks {
                if let Some(slot) = t.instrument.as_ref().filter(|i| i.native() == Some(crate::native::Kind::Vault)) {
                    crate::native::vault::fetch(&slot.data).wait();
                }
            }
            println!("  all instruments ready {:.1?} after that", start.elapsed());
        }
    }
}
// The song with every instrument ready, so that the digest does not depend on loading.
#[test]
#[ignore = "Performance measurement"]
fn perf_ready() {
    let p = crate::demo::song();
    for t in &p.tracks {
        if let Some(slot) = t.instrument.as_ref().filter(|i| i.native() == Some(crate::native::Kind::Vault)) {
            crate::native::vault::fetch(&slot.data).wait();
        }
    }
    for _ in 0..2 {
        println!("demo song, ready  digest {:016x}", digest(&p, 48000 * 20).0);
    }
}
#[test]
fn a_track_plays_through_the_channel_that_was_chosen() {
    let mut s = super::Studio::new(None);
    s.a = None;
    let tone = || (0..48000).map(|i| [(i as f32 * 0.05).sin() * 0.5; 2]).collect::<Vec<_>>();
    s.p.tracks = (0..3).map(|k| Track::sample(format!("T{k}"), tone(), 48000, 120., 0.)).collect();
    s.p.tracks[1].clips.clear();
    s.p.tracks[2].clips.clear();
    s.p.tracks.iter_mut().for_each(|t| t.level = 1.);
    let loud = |p: &Project| {
        let mut e = Engine::new(p, 48000);
        (0..20000).map(|i| e.frame(i, false)[0].abs()).fold(0f32, f32::max)
    };
    let own = loud(&s.p);
    s.choose_channel(0, 1);
    assert_eq!(s.p.channel_of(0), Some(1));
    assert!((loud(&s.p) - own).abs() < 0.01, "as loud as before, and not twice");
    s.p.tracks[1].level = 0.;
    assert_eq!(loud(&s.p), 0., "only through that channel");
    // No circle.
    s.choose_channel(1, 0);
    assert!(s.p.channel_of(1).is_none() && s.notice.take().is_some());
    // Another one takes its place, and other copies and sidechains stay.
    s.p.route(0, 2, 3);
    s.choose_channel(0, 3);
    assert_eq!((s.p.channel_of(0), s.p.tracks.len()), (Some(3), 4));
    assert!(s.p.tracks[3].offstage());
    assert_eq!(s.p.tracks[0].routing.sends, [(3, 1., false), (2, 1., true)]);
    s.choose_channel(0, 0);
    assert!(s.p.channel_of(0).is_none() && s.p.tracks[0].routing.to_master());
    assert!((loud(&s.p) - own).abs() < 0.01);
    // A subtrack stays where it is, gets no channel of its own, and is only heard through
    // the one that was chosen.
    s.p.tracks[0].routing.sends.clear();
    assert!(s.p.route(0, 1, 1) && s.p.channel_of(0) == Some(1));
    let strips = |p: &Project| (0..p.tracks.len()).filter(|&i| p.has_strip(i)).collect::<Vec<_>>();
    let before = strips(&s.p);
    s.choose_channel(0, 2);
    assert_eq!((s.p.channel_of(0), s.p.tracks[0].routing.parent, s.p.strip_of(0)), (Some(2), Some(1), 2));
    assert_eq!((strips(&s.p), s.p.tracks.len()), (before.clone(), 4));
    s.p.tracks[1].level = 0.;
    assert!((loud(&s.p) - own).abs() < 0.01);
    s.p.tracks[2].level = 0.;
    assert_eq!(loud(&s.p), 0.);
    // It is saved that way.
    let file = std::env::temp_dir().join(format!("rustle-channel-{}.rustle", std::process::id()));
    s.p.save(&file).unwrap();
    let q = Project::load(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert_eq!((q.channel_of(0), q.tracks[0].routing.parent), (Some(2), Some(1)));
    // Back to the main track.
    s.choose_channel(0, 1);
    assert!(s.p.channel_of(0) == Some(1) && !s.p.tracks[0].routing.cut && loud(&s.p) == 0.);
    // A main track without effects leaves the Mixer, and is back with its own channel.
    s.p.route(0, usize::MAX, 0);
    assert_eq!(strips(&s.p), [0, 1, 2, 3]);
    s.choose_channel(0, 2);
    assert_eq!((strips(&s.p), s.p.strip_of(0)), (vec![1, 2, 3], 2));
    s.choose_channel(0, 0);
    assert_eq!(strips(&s.p), [0, 1, 2, 3]);
}
#[test]
#[ignore = "Needs an MP3 in RUSTLE_TEST_MP3"]
fn an_mp3_travels_as_its_file() {
    let t = crate::library::decode(std::path::Path::new(&std::env::var("RUSTLE_TEST_MP3").unwrap()), 120., 0.).unwrap();
    let h = crate::co::doc_sum(&t.audio);
    let load = crate::co::store::load(h, &t.audio, true);
    let (a, same) = crate::co::store::open(h, &load).unwrap();
    println!("{} KB for {} KB of sound", load.len() / 1024, t.audio.len() * 8 / 1024);
    assert!(same && *a == *t.audio && load.len() * 4 < t.audio.len() * 8);
    assert!(crate::co::store::load(h, &t.audio, false).len() > load.len());
}
// What the window waits for when a take ends, in a song with two sounds of five minutes.
#[test]
#[ignore = "Performance measurement"]
fn perf_take() {
    let long = |f: f32| (0..44100 * 283).map(|i| [(i as f32 * f).sin() * 0.4, (i as f32 * f * 1.3).cos() * 0.3]).collect::<Vec<_>>();
    let mut s = super::Studio::new(None);
    s.a = None;
    s.p.tracks = vec![Track::sample("A".into(), long(0.011), 44100, 120., 0.), Track::sample("B".into(), long(0.017), 44100, 120., 0.)];
    let clock = |name: &str, f: &mut dyn FnMut()| {
        let t = std::time::Instant::now();
        f();
        println!("{name:20} {:.1?}", t.elapsed());
    };
    let file = std::env::temp_dir().join("rustle-perf-take.rustle");
    clock("save", &mut || s.p.save(&file).unwrap());
    let mut a = vec![];
    clock("copy of a take", &mut || a = long(0.02));
    let mut t = None;
    clock("take into a track", &mut || t = Some(Track::sample("T".into(), std::mem::take(&mut a), 48000, 120., 0.)));
    clock("clone of the song", &mut || drop(s.p.clone()));
    clock("new engine", &mut || drop(Engine::new(&s.p, 48000)));
    clock("peaks", &mut || drop(t.as_ref().unwrap().range(0, 100000)));
    clock("sum", &mut || drop(crate::co::doc_sum(&t.as_ref().unwrap().audio)));
    clock("validate", &mut || s.p.validate().unwrap());
    std::fs::remove_file(file).unwrap();
}
#[test]
fn large_songs_are_saved_less_often() {
    let mut p = Project::blank();
    assert_eq!(p.patience().as_secs(), 4);
    let t = Track::sample("A".into(), vec![[0.1; 2]; 12_500_000], 44100, 120., 0.);
    p.tracks = vec![t.clone(), t];
    // The same sound twice counts once.
    assert_eq!(p.patience().as_secs(), 20);
}
#[test]
fn a_lost_sound_device_is_opened_again() {
    use std::time::{Duration, Instant};
    let mut s = super::Studio::new(None);
    s.p = Project::blank();
    s.prefs.driver = 4;
    s.a = Some(Audio::configured(&s.p, 4, "", "", 0).unwrap());
    s.head = 20.;
    // From here on the sound card gets nothing and the counter stands still.
    s.a.as_ref().unwrap().state.faulted.store(true, Relaxed);
    std::thread::sleep(Duration::from_millis(60));
    let mut now = Instant::now();
    let mut go = |s: &mut super::Studio, n: usize| (0..n).for_each(|_| {
        now += Duration::from_millis(50);
        s.revive_audio(now);
    });
    go(&mut s, 12);
    // The playhead goes where it is put, even now.
    s.seek(32.);
    go(&mut s, 1);
    let a = s.a.as_ref().unwrap();
    let at = a.state.pos.load(Relaxed) as f32 * s.p.bpm / (15. * a.hz as f32);
    assert!((at - 32.).abs() < 0.01 && a.state.faulted.load(Relaxed));
    s.head = at;
    go(&mut s, 20);
    std::thread::sleep(Duration::from_millis(200));
    let a = s.a.as_ref().unwrap();
    let at = a.state.pos.load(Relaxed) as f32 * s.p.bpm / (15. * a.hz as f32);
    assert!(!a.state.faulted.load(Relaxed) && a.state.count.load(Relaxed) > 0 && (at - 32.).abs() < 0.01, "{at}");
}
