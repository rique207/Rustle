// The window of the installer. The setup file brings Rustle along, lets it draw this, and
// does the work itself, in silence.
use crate::{crab, splash::Stage};
use eframe::egui::{self, *};
use std::{os::windows::process::CommandExt, path::PathBuf, process::Child, time::Instant};

const ZOOM: f32 = 1.4;
const SIZE: Vec2 = vec2(Stage::SIZE[0] * ZOOM, Stage::SIZE[1] * ZOOM);
const INK: Color32 = Color32::from_rgb(33, 28, 27);
const BONE: Color32 = Color32::from_rgb(251, 244, 228);
// How long the keys take to go down, when Windows is faster than that.
const SCALE: f32 = 1.8;
enum Step {
    Ask,
    Work(Child, Instant),
    Done,
    Failed,
}
// The card of the opening: the crab runs in, and plays a scale while Rustle is installed.
pub struct Setup {
    file: PathBuf,
    place: PathBuf,
    step: Step,
    // An older version is already there.
    old: bool,
    born: Instant,
    // When the crab last struck its key.
    beat: Instant,
    stage: Option<Stage>,
    tex: Option<TextureHandle>,
    shown: (i32, usize),
}
fn font(size: f32) -> FontId {
    FontId::proportional(size * ZOOM)
}
// The letters of the opening.
fn fonts() -> FontDefinitions {
    let mut f = crate::fonts("");
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\bahnschrift.ttf") {
        f.font_data.insert("Card".into(), FontData::from_owned(bytes).into());
        f.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "Card".into());
    }
    f
}
impl Setup {
    pub fn new(file: PathBuf) -> Self {
        let home = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default();
        let place = home.join("Programs").join("Rustle");
        let now = Instant::now();
        let old = place.join("Rustle.exe").is_file();
        Self { file, old, place, step: Step::Ask, born: now, beat: now, stage: None, tex: None, shown: (-1, 0) }
    }
    fn start(&mut self) {
        let child = std::process::Command::new(&self.file).arg("/S").creation_flags(0x0800_0000).spawn();
        self.step = child.map_or(Step::Failed, |c| Step::Work(c, Instant::now()));
    }
    // The drawing of the crab, and how many keys are down.
    fn moment(&self) -> (i32, usize) {
        let t = self.born.elapsed().as_secs_f32();
        match &self.step {
            Step::Work(_, since) => {
                let t = since.elapsed().as_secs_f32();
                // It strikes again and again, a key goes down each time.
                let swing = 21 + (t / SCALE * 12. * 12.) as i32 % 12;
                (swing, ((t / SCALE * 12.) as usize).clamp(1, 11))
            }
            Step::Done => (Stage::drawing(self.beat.elapsed().as_secs_f32() + 1.), 12),
            _ => (Stage::drawing(t), 0),
        }
    }
    fn button(&self, ui: &mut Ui, r: Rect, text: &str) -> bool {
        let b = ui.interact(r, ui.id().with(text), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let ppp = ui.ctx().pixels_per_point();
        let id = Id::new(("paper", b.hovered()));
        let tex = ui.data(|d| d.get_temp::<TextureHandle>(id)).unwrap_or_else(|| {
            let (size, px) = Stage::button([r.width() / ZOOM, r.height() / ZOOM], ZOOM * ppp, b.hovered(), b.hovered() as u32 * 7);
            let image = ColorImage::from_rgba_premultiplied(size, &px);
            let tex = ui.ctx().load_texture("paper", image, TextureOptions::LINEAR);
            ui.data_mut(|d| d.insert_temp(id, tex.clone()));
            tex
        });
        let r = if b.is_pointer_button_down_on() { r.translate(vec2(1., 2.)) } else { r };
        ui.painter().image(tex.id(), r, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE);
        ui.painter().text(r.center(), Align2::CENTER_CENTER, text, font(14.5), BONE);
        b.clicked()
    }
    pub fn show(&mut self, ctx: &Context) {
        if let Step::Work(child, since) = &mut self.step {
            match child.try_wait() {
                Ok(None) => {}
                Ok(Some(code)) if code.success() => {
                    if since.elapsed().as_secs_f32() > SCALE {
                        self.step = Step::Done;
                        self.beat = Instant::now();
                    }
                }
                _ => self.step = Step::Failed,
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(20));
        let scale = ZOOM * ctx.pixels_per_point();
        if self.stage.as_ref().is_none_or(|s| s.scale() != scale) {
            (self.stage, self.shown) = (Some(Stage::new(scale)), (-1, 0));
        }
        let now = self.moment();
        if now != self.shown || self.tex.is_none() {
            self.shown = now;
            let (size, px) = self.stage.as_mut().unwrap().draw(now.0, now.1);
            let image = ColorImage::from_rgba_premultiplied(size, &px);
            match &mut self.tex {
                Some(t) => t.set(image, TextureOptions::NEAREST),
                None => self.tex = Some(ctx.load_texture("card", image, TextureOptions::NEAREST)),
            }
        }
        let tex = self.tex.as_ref().unwrap().id();
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let all = Rect::from_min_size(Pos2::ZERO, SIZE);
            let p = ui.painter().clone();
            p.image(tex, all, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE);
            // The window has no frame, so the card itself moves it.
            if ui.interact(all, ui.id().with("move"), Sense::drag()).drag_started() {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
            let busy = matches!(self.step, Step::Work(..));
            if !busy {
                let r = Rect::from_center_size(all.right_top() + vec2(-24., 24.) * ZOOM, Vec2::splat(26. * ZOOM));
                let b = ui.interact(r, ui.id().with("close"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                let (c, k) = (r.center(), if b.hovered() { 6.5 } else { 5.5 } * ZOOM);
                let pen = Stroke::new(1.9 * ZOOM, INK);
                p.line_segment([c + vec2(-k, -k + 0.5), c + vec2(k - 0.4, k)], pen);
                p.line_segment([c + vec2(k, -k), c + vec2(-k + 0.3, k - 0.6)], pen);
                if b.clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
            // Words wait until the crab has run through.
            if self.born.elapsed().as_secs_f32() * 24. < Stage::HERE as f32 {
                return;
            }
            let say = |y: f32, size: f32, text: &str| {
                let g = p.layout(text.into(), font(size), INK, 190. * ZOOM);
                p.galley(pos2(20., y) * ZOOM, g, INK);
            };
            let at = Rect::from_min_size(pos2(17., Stage::FLOOR - 62.) * ZOOM, vec2(150., 38.) * ZOOM);
            match &self.step {
                Step::Ask if self.old => {
                    say(58., 19., "A new version\nis here.");
                    say(109., 11.5, "Your songs and settings stay.");
                    if self.button(ui, at, "Update") {
                        self.start();
                    }
                }
                Step::Ask => {
                    say(58., 19., "A music studio\nfor your computer.");
                    say(109., 11.5, "Free and open source.");
                    if self.button(ui, at, "Install") {
                        self.start();
                    }
                }
                Step::Work(..) => {
                    say(58., 19., "Installing\u{2026}");
                    say(86., 11.5, "When the last key is down,\nit is done.");
                }
                Step::Done => {
                    say(58., 19., "Ready.");
                    say(86., 11.5, "You find Rustle on the desktop\nand in the Start menu.");
                    if self.button(ui, at, "Open Rustle") {
                        let _ = std::process::Command::new(self.place.join("Rustle.exe")).current_dir(&self.place).spawn();
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                }
                Step::Failed => {
                    say(58., 19., "That did not work.");
                    say(86., 11.5, "If Rustle is open, save your song,\nclose it and try again.");
                    if self.button(ui, at, "Try again") {
                        self.start();
                    }
                }
            }
        });
    }
}
impl eframe::App for Setup {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        #[cfg(feature = "png")]
        self.picture(ctx);
        self.show(ctx);
    }
}
// Pictures of the pages, to be looked at.
#[cfg(feature = "png")]
impl Setup {
    fn picture(&mut self, ctx: &Context) {
        let n = ctx.cumulative_pass_nr();
        let page = n / 40;
        if n % 40 == 1 {
            self.old = page == 1;
            self.beat = Instant::now();
            self.born = Instant::now() - std::time::Duration::from_secs(1);
            self.step = match page {
                2 => Step::Work(
                    std::process::Command::new("ping").args(["-n", "9", "127.0.0.1"]).creation_flags(0x0800_0000).spawn().unwrap(),
                    Instant::now(),
                ),
                3 => Step::Done,
                4 => Step::Failed,
                _ => Step::Ask,
            };
        }
        if n % 40 == 36 {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
        }
        for e in ctx.input(|i| i.events.clone()) {
            if let Event::Screenshot { image, .. } = e {
                let file = std::fs::File::create(format!("setup{page}.png")).unwrap();
                let mut enc = png::Encoder::new(file, image.width() as u32, image.height() as u32);
                enc.set_color(png::ColorType::Rgba);
                let data: Vec<u8> = image.pixels.iter().flat_map(|x| x.to_array()).collect();
                enc.write_header().unwrap().write_image_data(&data).unwrap();
            }
        }
        if page > 4 {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}
pub fn run(file: PathBuf) -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size(SIZE)
            .with_resizable(false)
            .with_decorations(false)
            .with_icon(egui::IconData { rgba: crab::icon(64), width: 64, height: 64 }),
        centered: true,
        ..Default::default()
    };
    eframe::run_native("Rustle Setup", options, Box::new(move |cc| {
        cc.egui_ctx.set_fonts(fonts());
        cc.egui_ctx.set_theme(Theme::Dark);
        Ok(Box::new(Setup::new(file)))
    }))
}
// Every page fits, with and without an older version.
#[test]
fn the_installer_draws_every_page() {
    for old in [false, true] {
        for k in 0..3 {
            let ctx = Context::default();
            ctx.set_fonts(fonts());
            let mut s = Setup::new("none.exe".into());
            s.old = old;
            s.born = Instant::now() - std::time::Duration::from_secs(1);
            s.step = [Step::Ask, Step::Done, Step::Failed].into_iter().nth(k).unwrap();
            for t in 0..3 {
                let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)), time: Some(t as f64), ..Default::default() };
                let out = ctx.run(input, |ctx| s.show(ctx));
                let mut lines: Vec<Rect> = out.shapes.iter().filter_map(|c| match &c.shape {
                    Shape::Text(t) => Some(t.visual_bounding_rect()),
                    _ => None,
                }).collect();
                assert!(lines.len() >= 2);
                lines.sort_by(|a, b| a.top().total_cmp(&b.top()));
                for r in &lines {
                    assert!(Rect::from_min_size(Pos2::ZERO, SIZE).contains_rect(*r), "{r:?}");
                }
                for (i, a) in lines.iter().enumerate() {
                    assert!(lines[i + 1..].iter().all(|b| !a.shrink(1.).intersects(b.shrink(1.))), "{k} {lines:?}");
                }
            }
        }
    }
}
