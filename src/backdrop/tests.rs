use super::*;
use looks::THEMES;

fn recipe(p: &Prefs, size: [usize; 2]) -> Recipe {
    let vis = p.visuals();
    Recipe {
        skin: p.skin.safe(),
        dark: vis.dark_mode,
        ink: vis.text_color(),
        tint: [vis.panel_fill, vis.extreme_bg_color, vis.window_fill],
        size,
        ppp: 1.,
    }
}
fn bench(name: &str, f: impl Fn(usize, usize) -> [f32; 3] + Sync) -> Bench {
    Bench { source: Some((name.into(), Arc::new(Canvas::draw(96, 64, f)))), placed: None }
}
#[test]
fn text_stays_readable_on_every_picture() {
    let spots = |x: usize, y: usize, s: usize| ((x * 7919 + y * 104729 + s * 31) * 2654435761 % 4294967296) as f32 / 4294967296.;
    let mut pictures = [
        bench("a", |_, _| [1.; 3]),
        bench("a", |_, _| [0.; 3]),
        bench("a", |x, y| [spots(x, y, 0).round(), spots(x, y, 1).round(), spots(x, y, 2).round()]),
        bench("a", |x, _| [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [1., 1., 0.], [0., 1., 1.], [1., 0., 1.]][x / 16]),
    ];
    let mut p = Prefs::default();
    for i in 0..THEMES.len() {
        p.wear(i);
        for (clear, washed) in [(None, 0.), (Some(0.05), 1.), (Some(1.), 0.), (Some(1.), 1.)] {
            for (frost, blur, dim, color) in [(18., 0., 0.1, 1.), (0., 0., 0., 2.), (60., 60., 0.9, 0.)] {
                p.skin = Skin { source: PICTURE, image: "a".into(), washed, frost, blur, dim, color, ..Default::default() };
                p.skin.wash = [250, 20, 90];
                if let Some(c) = clear {
                    p.skin.clear = [c; 3];
                }
                let o = recipe(&p, [128, 80]);
                let own = o.tint.map(|t| contrast(o.ink, t));
                assert!(own[0] > 6.9, "{} {own:?}", THEMES[i].name);
                for (n, b) in pictures.iter_mut().enumerate() {
                    b.placed = None;
                    let baked = b.bake(&o);
                    for k in 0..3 {
                        let Some(img) = &baked.images[k] else {
                            assert_eq!(p.skin.clear[k], 0.);
                            continue;
                        };
                        let least = img.pixels.iter().map(|c| contrast(*c, o.ink)).fold(21., f32::min);
                        assert!(least >= 7., "{} picture {n} surface {k}: {least}", THEMES[i].name);
                    }
                    assert!(baked.images[1].is_some() && baked.images[3].is_some());
                }
            }
        }
    }
}
// The shader of the windows holds the same line for whatever is under them.
#[test]
fn windows_keep_their_contrast() {
    let mut p = Prefs::default();
    for i in 0..THEMES.len() {
        p.wear(i);
        let (tint, ink) = (floats(p.visuals().window_fill), p.visuals().text_color());
        for clear in [0.2, 0.45, 1.] {
            let lim = limits(ink);
            for n in 0..125 {
                let under = [n % 5, n / 5 % 5, n / 25].map(|v| v as f32 / 4.);
                let c = bytes(keep(mix(under, tint, 1. - clear), lim));
                assert!(contrast(c, ink) >= 7., "{} {}", THEMES[i].name, contrast(c, ink));
            }
        }
    }
}
#[test]
fn pictures_fit_the_window() {
    let mut p = Prefs::default();
    p.skin = Skin { source: PICTURE, image: "a".into(), dim: 0., ..Default::default() };
    // Red on the left half, blue on the right one.
    let mut b = bench("a", |x, _| if x < 48 { [1., 0., 0.] } else { [0., 0., 1.] });
    let mut show = |fit, at: [f32; 2]| {
        (p.skin.fit, p.skin.at) = (fit, at);
        b.place(&recipe(&p, [64, 64])).unwrap()
    };
    let c = show(0, [0.; 2]);
    assert!(c.at(20, 5)[0] > 0.9 && c.at(60, 60)[2] > 0.9);
    // Moved, the same window shows more of the right half.
    assert!(show(0, [1.; 2]).at(20, 5)[2] > 0.9);
    let c = show(1, [0.5; 2]);
    let rest = floats(p_back());
    assert_eq!(c.at(5, 2), rest);
    assert!(c.at(5, 32)[0] > 0.9 && c.at(60, 32)[2] > 0.9);
    let c = show(2, [0.; 2]);
    assert!(c.at(4, 4)[0] > 0.9 && c.at(28, 4)[2] > 0.9 && c.at(36, 4)[0] > 0.9);
    // Blurring keeps the brightness, also at the edges.
    let mut c = Canvas::draw(40, 30, |_, _| [0.4, 0.5, 0.6]);
    c.soften(7.3);
    assert!((c.w, c.h) == (40, 30) && c.px.iter().all(|p| (p[0] - 0.4).abs() < 1e-3 && (p[2] - 0.6).abs() < 1e-3));
}
fn p_back() -> Color32 {
    Prefs::default().visuals().extreme_bg_color
}
#[test]
fn settings_survive_and_old_ones_load() {
    let old: Prefs = serde_json::from_str(r#"{"light":true,"theme":3,"accent":5,"scale":0.9}"#).unwrap();
    assert!(old.skin == Skin::default() && old.looks.is_empty() && old.skin.source == NONE);
    let mut p = Prefs::default();
    p.skin = Skin { source: SCENE, scene: 4, clear: [0.1, 0.2, 0.5], rim: 0.4, corners: 2, ..Default::default() };
    p.looks.push(Look { name: "Mine".into(), theme: 11, skin: p.skin.clone(), ..Default::default() });
    let back: Prefs = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
    assert!(back.skin == p.skin && back.looks == p.looks);
    // Files edited by hand.
    let odd: Skin = serde_json::from_str(r#"{"source":99,"scene":70,"clear":[9,-3,0.2],"image":"..\\..\\prefs.json","fit":8,"density":7}"#).unwrap();
    let odd = odd.safe();
    assert_eq!((odd.source, odd.scene, odd.clear, odd.fit, odd.density), (PICTURE, 7, [CLEAREST[0], 0., 0.2], 3, 2));
    assert!(odd.image.is_empty());
    let mut nan = Skin::default();
    (nan.blur, nan.at) = (f32::NAN, [f32::INFINITY, 0.2]);
    assert!(nan.safe().blur == 0. && nan.safe().at == [0.5, 0.2]);
    // Colors change with the tint, lightness does not.
    p.wear(0);
    p.skin.washed = 1.;
    let c = p.visuals().panel_fill;
    assert!(c != THEMES[0].panel && (luma(floats(c)) - luma(floats(THEMES[0].panel))).abs() < 0.004);
}
#[test]
fn pictures_from_files() {
    let dir = std::env::temp_dir().join(format!("rustle-backdrop-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("photo.png");
    let mut enc = png::Encoder::new(fs::File::create(&file).unwrap(), 30, 20);
    enc.set_color(png::ColorType::Rgb);
    let data: Vec<u8> = (0..600).flat_map(|i| if i % 30 < 15 { [200, 10, 10] } else { [10, 10, 200] }).collect();
    enc.write_header().unwrap().write_image_data(&data).unwrap();
    let c = picture::load(&file, 100).unwrap();
    assert!((c.w, c.h) == (30, 20) && c.at(3, 3)[0] > 0.7 && c.at(25, 3)[2] > 0.7);
    assert_eq!(picture::load(&file, 15).unwrap().w, 15);
    // Damaged, empty and missing files end in a sentence, not in a crash.
    let all = fs::read(&file).unwrap();
    for (name, bytes) in [("text.jpg", &b"not a picture"[..]), ("empty.png", &[]), ("cut.png", &all[..40])] {
        fs::write(dir.join(name), bytes).unwrap();
        assert_eq!(picture::load(&dir.join(name), 100).err().as_deref(), Some(picture::UNREADABLE), "{name}");
    }
    let mut p = Prefs::default();
    p.skin = Skin { source: PICTURE, image: "0000000000000000.jpg".into(), ..Default::default() };
    let baked = Bench::default().bake(&recipe(&p, [64, 64]));
    assert!(baked.trouble.is_some_and(|t| t.contains("missing")) && baked.images.iter().all(|i| i.is_none()));
    // A look travels as a file, with or without its picture.
    let look = Look { name: "Dusk".into(), theme: 5, skin: Skin { source: SCENE, scene: 4, ..Default::default() }, ..Default::default() };
    let to = dir.join("dusk.json");
    look.write(&to, true).unwrap();
    assert_eq!(Look::read(&to).unwrap(), (look.clone(), None));
    let mut lone = look;
    (lone.skin.source, lone.skin.image) = (PICTURE, "0000000000000000.jpg".into());
    lone.write(&to, false).unwrap();
    let (got, note) = Look::read(&to).unwrap();
    assert!(got.skin.source == NONE && note.is_some());
    fs::write(&to, "[1,2]").unwrap();
    assert!(Look::read(&to).is_err());
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn fills_become_glass_without_adding_up() {
    let ctx = Context::default();
    let mut p = Prefs::default();
    p.skin = Skin { source: PLAIN, clear: [0.3, 0.3, 0.4], corners: 2, ..Default::default() };
    let run = |p: &Prefs| {
        let out = ctx.run(
            RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400., 300.))), ..Default::default() },
            |ctx| {
                ctx.set_visuals(p.visuals());
                dress(ctx, p);
                CentralPanel::default().show(ctx, |ui| {
                    let c = ui.visuals().panel_fill;
                    ui.painter().rect_filled(Rect::from_min_size(pos2(40., 30.), vec2(100., 60.)), 3, c);
                });
                Window::new("w").fixed_pos([100., 100.]).show(ctx, |ui| ui.label("Text"));
            },
        );
        let (mut skins, mut calls, mut round) = (vec![], 0, 0);
        fn walk(s: &Shape, skins: &mut Vec<Rect>, calls: &mut usize, round: &mut u8) {
            match s {
                Shape::Vec(v) => v.iter().for_each(|s| walk(s, skins, calls, round)),
                Shape::Callback(_) => *calls += 1,
                Shape::Rect(r) => {
                    if let Some(b) = &r.brush {
                        assert_eq!(r.fill, Color32::WHITE);
                        skins.push(b.uv);
                        *round = r.corner_radius.nw.max(*round);
                    }
                }
                _ => {}
            }
        }
        out.shapes.iter().for_each(|s| walk(&s.shape, &mut skins, &mut calls, &mut round));
        (skins, calls, round)
    };
    // The textures come from another thread.
    let end = Instant::now() + Duration::from_secs(20);
    let mut got = run(&p);
    // A window is not drawn in its first frame.
    while (got.0.len() < 2 || got.1 < 2) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
        got = run(&p);
    }
    let (skins, calls, round) = got;
    assert_eq!((skins.len(), calls, round), (2, 2, 6));
    // Each shows the part of the background that is behind it.
    assert!(skins[0].min.x.abs() < 0.01 && (skins[1].min.x - 0.1).abs() < 0.01);
    // Switched off, nothing of it is left.
    p.skin = Skin { clear: [0.; 3], ..Default::default() };
    assert_eq!(run(&p), (vec![], 0, 0));
    assert_eq!(ctx.style().visuals.panel_fill, p.visuals().panel_fill);
}
#[test]
fn marks_are_unique() {
    let mut p = Prefs::default();
    for i in 0..THEMES.len() {
        p.wear(i);
        let mut vis = p.visuals();
        let was = [vis.panel_fill, vis.extreme_bg_color, vis.window_fill];
        let m = marks(&mut vis);
        assert!(m[0] != m[1] && m[1] != m[2] && m[0] != m[2]);
        for (a, b) in m.iter().zip(was) {
            assert!(*a != Color32::WHITE && *a != Color32::BLACK && *a != vis.widgets.inactive.weak_bg_fill);
            assert!((0..3).all(|k| a[k].abs_diff(b[k]) < 6), "{} {a:?} {b:?}", THEMES[i].name);
        }
    }
}
#[test]
fn the_page_draws_in_every_state() {
    let ctx = Context::default();
    let mut fonts = FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    ctx.set_fonts(fonts);
    let mut s = Studio::new(None);
    s.a = None;
    (s.settings, s.config_tab) = (true, 4);
    s.prefs.looks = vec![Look { name: "One".into(), ..Default::default() }];
    for source in 0..4 {
        for corners in 0..3 {
            s.prefs.skin = Skin { source, corners, density: corners, clear: [0.2, 0.2, 0.3 * corners as f32 / 2.], ..Default::default() };
            s.prefs.wear(corners * 6);
            for _ in 0..3 {
                let out = ctx.run(
                    RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(888., 600.))), ..Default::default() },
                    |ctx| {
                        ctx.set_visuals(s.prefs.visuals());
                        s.dress(ctx);
                        s.dialogs(ctx);
                    },
                );
                assert!(!out.shapes.is_empty());
            }
            let r = ctx.memory(|m| m.area_rect(Id::new("settings"))).unwrap();
            assert!(r.width() <= 888. && r.height() <= 600., "{r:?}");
        }
    }
}
#[test]
fn every_background_has_light_and_shade() {
    for i in 0..scenes::NAMES.len() {
        for light in [false, true] {
            let c = scenes::draw(i, 160, 100, light);
            let mean = c.px.iter().map(|p| luma(*p).powf(1. / 2.2)).sum::<f32>() / c.px.len() as f32;
            assert!(c.px.iter().flatten().all(|v| v.is_finite()));
            assert!(if light { mean > 0.5 } else { mean < 0.5 }, "{} {mean}", scenes::NAMES[i]);
        }
    }
}
// Black lines on flat colors are the hardest case for notes and text on top of them.
#[test]
fn drawings_step_back() {
    let mut p = Prefs::default();
    let line = |x: usize, y: usize| if (x + y) % 9 == 0 { [0.; 3] } else { [1., 0.85, 0.8] };
    let f = picture::facts(&Canvas::draw(90, 60, line));
    assert!(f.busy > 0.5 && f.accent.is_none());
    let f = picture::facts(&Canvas::draw(90, 60, |x, _| if x < 60 { [0.9, 0.2, 0.4] } else { [0.5; 3] }));
    assert!(f.busy < 0.1 && f.accent.is_some_and(|c| c[0] > 200 && c[1] < 80));
    for theme in [0, 3, 11, 12] {
        p.wear(theme);
        p.skin = Skin { source: PICTURE, image: "a".into(), clear: [1.; 3], frost: 0., dim: 0., ..Default::default() };
        let img = bench("a", line).bake(&recipe(&p, [960, 640])).images[1].take().unwrap();
        let l: Vec<f32> = img.pixels.iter().map(|c| luma(floats(*c)).powf(1. / 2.2)).collect();
        let near = (0..l.len() - 1).filter(|i| (i + 1) % img.size[0] != 0).map(|i| (l[i] - l[i + 1]).abs()).fold(0., f32::max);
        assert!(near < 0.05, "{} {near}", THEMES[theme].name);
    }
}
