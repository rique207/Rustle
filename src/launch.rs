// The screen that opens first: the chosen song as a small Playlist, with all projects below it.
// The same picture grows into the screen that is shown while a project opens.
use super::*;
use crate::ui::{rgb, sub};
use egui::*;
use egui_phosphor::regular as icon;

// What the table shows of a project, noted when it is saved or opened.
#[derive(serde::Serialize, serde::Deserialize, Default, Clone)]
#[serde(default)]
pub struct Face {
    path: PathBuf,
    bpm: f32,
    bars: usize,
    tracks: usize,
    // Color, then start and length of each clip as parts of the song.
    rows: Vec<(usize, Vec<[f32; 2]>)>,
}
impl Face {
    pub fn new(path: PathBuf, p: &Project) -> Self {
        let end = p
            .tracks
            .iter()
            .flat_map(|t| &t.clips)
            .map(|c| c.at + c.len)
            .fold(16f32, f32::max);
        Self {
            path,
            bpm: p.bpm,
            bars: (end / 16.).ceil() as usize,
            tracks: p.tracks.len(),
            rows: p
                .tracks
                .iter()
                .filter(|t| !t.clips.is_empty())
                .take(12)
                .map(|t| {
                    let clips = t.clips.iter().take(48);
                    (t.color, clips.map(|c| [c.at / end, c.len / end]).collect())
                })
                .collect(),
        }
    }
    fn seconds(&self) -> f32 {
        self.bars as f32 * 240. / self.bpm.max(1.)
    }
}
// How the list was left.
#[derive(serde::Serialize, serde::Deserialize, Default, Clone)]
#[serde(default)]
pub struct Desk {
    sort: usize,
    flip: bool,
    // Rows instead of pictures.
    table: bool,
}
const MODIFIED: usize = 0;
const NAME: usize = 1;
const TEMPO: usize = 2;
const LENGTH: usize = 3;
const TRACKS: usize = 4;
const FOLDER: usize = 5;

// The buttons at the side. Each row carries its own, so that their order is free.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Go {
    New,
    Open,
    Friend,
    Demo,
    Settings,
    Updates,
}
enum Do {
    Open(PathBuf),
    Show(PathBuf),
    Forget(PathBuf),
}
// A project of the list. Without a time its file is gone.
struct Entry {
    path: PathBuf,
    name: String,
    folder: String,
    time: Option<u64>,
    face: Option<Face>,
}
#[derive(Clone, Default)]
struct State {
    find: String,
    pick: Option<PathBuf>,
    // The keyboard moved the selection, so it has to be scrolled into view.
    follow: bool,
    // What the large picture shows and when it changed to that.
    seen: Option<PathBuf>,
    since: f64,
    // When this screen appeared, and the last time it was drawn.
    born: f64,
    last: f64,
}

// Year, month, day, hour and minute on the clock of this computer.
fn clock(seconds: u64) -> [u16; 5] {
    #[link(name = "kernel32")]
    extern "system" {
        fn FileTimeToLocalFileTime(from: *const u64, to: *mut u64) -> i32;
        fn FileTimeToSystemTime(from: *const u64, to: *mut u16) -> i32;
    }
    let (utc, mut local, mut t) = ((seconds + 11644473600) * 10000000, 0u64, [0u16; 8]);
    unsafe {
        FileTimeToLocalFileTime(&utc, &mut local);
        FileTimeToSystemTime(&local, t.as_mut_ptr());
    }
    [t[0], t[1], t[3], t[4], t[5]]
}
fn now() -> u64 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    t.unwrap_or_default().as_secs()
}
fn date([year, month, day, ..]: [u16; 5]) -> String {
    let names = "JanFebMarAprMayJunJulAugSepOctNovDec";
    let k = (month.clamp(1, 12) as usize - 1) * 3;
    format!("{day} {} {year}", &names[k..k + 3])
}
fn when(t: [u16; 5], today: [u16; 5], yesterday: [u16; 5]) -> String {
    if t[..3] == today[..3] {
        format!("Today {:02}:{:02}", t[3], t[4])
    } else if t[..3] == yesterday[..3] {
        format!("Yesterday {:02}:{:02}", t[3], t[4])
    } else {
        date(t)
    }
}
fn modified(seconds: u64) -> String {
    let now = now();
    when(clock(seconds), clock(now), clock(now.saturating_sub(86400)))
}
fn length(seconds: f32) -> String {
    let s = seconds.round() as usize;
    format!("{}:{:02}", s / 60, s % 60)
}
// When the file was last saved. None when it is gone. Asks the disk now and then only.
fn saved(ctx: &Context, path: &Path) -> Option<u64> {
    let id = Id::new(("saved", path));
    let known = ctx.data(|d| d.get_temp::<(Instant, Option<u64>)>(id));
    if let Some((_, v)) = known.filter(|k| k.0.elapsed().as_secs() < 10) {
        return v;
    }
    let v = fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|t| t.as_secs());
    ctx.data_mut(|d| d.insert_temp(id, (Instant::now(), v)));
    v
}
fn title(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into()
}
// The end of a long path says more than its start.
fn tail(folder: &str) -> String {
    let parts: Vec<_> = folder.split('\\').collect();
    if parts.len() < 5 {
        return folder.into();
    }
    format!("…\\{}", parts[parts.len() - 3..].join("\\"))
}
fn arrange(list: &mut [Entry], desk: &Desk) {
    let of = |e: &Entry, v: fn(&Face) -> f32| e.face.as_ref().map_or(f32::MAX, v);
    list.sort_by(|a, b| {
        let by = |v: fn(&Face) -> f32| of(a, v).total_cmp(&of(b, v));
        let order = match desk.sort {
            NAME => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            TEMPO => by(|f| f.bpm),
            LENGTH => by(Face::seconds),
            TRACKS => by(|f| f.tracks as f32),
            FOLDER => a.folder.to_lowercase().cmp(&b.folder.to_lowercase()),
            // Newest first.
            _ => b.time.cmp(&a.time),
        };
        if desk.flip { order.reverse() } else { order }
    });
}
// One line of text that is cut where its room ends. Returns its width.
fn line(p: &Painter, r: Rect, text: &str, font: FontId, c: Color32) -> f32 {
    let mut job = text::LayoutJob::simple_singleline(text.into(), font, c);
    job.wrap = text::TextWrapping::truncate_at_width(r.width().max(1.));
    let g = p.layout_job(job);
    let size = g.size();
    p.galley(pos2(r.left(), r.center().y - size.y / 2.), g, c);
    size.x
}
fn word(size: f32) -> FontId {
    FontId::proportional(size)
}
fn figure(size: f32) -> FontId {
    FontId::monospace(size)
}
// The arrangement in small.
fn art(p: &Painter, r: Rect, face: Option<&Face>, most: f32, gap: f32, fade: f32) {
    let Some(f) = face.filter(|f| !f.rows.is_empty()) else {
        return;
    };
    let h = (r.height() / f.rows.len() as f32).min(most);
    let top = r.center().y - h * f.rows.len() as f32 / 2.;
    for (i, (color, clips)) in f.rows.iter().enumerate() {
        for [at, len] in clips {
            p.rect_filled(
                Rect::from_min_size(
                    pos2(r.left() + at * r.width(), top + i as f32 * h),
                    vec2((len * r.width() - gap).max(1.), (h - gap).max(1.)),
                ),
                if h > 9. { 3 } else { 1 },
                crate::backdrop::hue(color % 8).gamma_multiply(0.82 * fade),
            );
        }
    }
}
fn tint(ui: &Ui, much: f32) -> Color32 {
    ui.visuals().text_color().gamma_multiply(much)
}
// Selected and hovered rows and tiles look the same everywhere.
fn mark(ui: &Ui, r: Rect, on: bool, hot: bool, ac: Color32) {
    if on || hot {
        ui.painter().rect_filled(r, 8, tint(ui, if on { 0.13 } else { 0.06 }));
    }
    if on {
        let bar = Rect::from_center_size(r.left_center() + vec2(5., 0.), vec2(3., r.height() - 14.));
        ui.painter().rect_filled(bar, 2, ac);
    }
}
fn rule(ui: &Ui, r: Rect) {
    let c = ui.visuals().widgets.noninteractive.bg_stroke.color;
    ui.painter().rect_filled(r, 0, c);
}
// The one button of a place that matters most.
pub fn main_button(ui: &mut Ui, text: &str, wide: f32, on: bool, ac: Color32) -> Response {
    let (r, b) = ui.allocate_exact_size(vec2(wide, 28.), Sense::click());
    let c = if !on {
        tint(ui, 0.08)
    } else if b.hovered() {
        ac.lerp_to_gamma(Color32::WHITE, 0.12)
    } else {
        ac
    };
    ui.painter().rect_filled(r, 8, c);
    let ink = if on { rgb(26, 23, 22) } else { sub(ui) };
    ui.painter().text(r.center(), Align2::CENTER_CENTER, text, word(13.), ink);
    b
}
fn plain_button(ui: &mut Ui, text: &str, wide: f32) -> Response {
    let (r, b) = ui.allocate_exact_size(vec2(wide, 28.), Sense::click());
    ui.painter().rect_filled(r, 8, tint(ui, if b.hovered() { 0.16 } else { 0.09 }));
    let ink = ui.visuals().text_color();
    ui.painter().text(r.center(), Align2::CENTER_CENTER, text, word(13.), ink);
    b
}
// Drawn for the exact pixels it covers, because its lines are thin.
pub fn crab(ctx: &Context, size: f32) -> TextureHandle {
    let n = ((size * ctx.pixels_per_point()).round() as usize).max(16);
    let id = Id::new(("crab", n));
    ctx.data_mut(|d| d.get_temp::<TextureHandle>(id)).unwrap_or_else(|| {
        let image = ColorImage::from_rgba_unmultiplied([n; 2], &crate::crab::mark(n));
        let tex = ctx.load_texture("Crab", image, TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
        tex
    })
}
fn menu(r: &Response, e: &Entry, todo: &mut Option<Do>) {
    r.context_menu(|ui| {
        if ui.add_enabled(e.time.is_some(), Button::new("Open")).clicked() {
            *todo = Some(Do::Open(e.path.clone()));
            ui.close_menu();
        }
        if ui.button("Show in folder").clicked() {
            *todo = Some(Do::Show(e.path.clone()));
            ui.close_menu();
        }
        if ui
            .button("Remove from this list")
            .on_hover_text("The project itself is not deleted")
            .clicked()
        {
            *todo = Some(Do::Forget(e.path.clone()));
            ui.close_menu();
        }
    });
}
fn ease(u: f32) -> f32 {
    1. - (1. - u.clamp(0., 1.)).powi(3)
}
fn mix(a: Rect, b: Rect, u: f32) -> Rect {
    Rect::from_min_max(a.min.lerp(b.min, u), a.max.lerp(b.max, u))
}
struct Look {
    back: Color32,
    panel: Color32,
    ink: Color32,
    accent: Color32,
}
impl Look {
    fn new(v: &Visuals, accent: Color32) -> Self {
        Self { back: v.extreme_bg_color, panel: v.panel_fill, ink: v.text_color(), accent }
    }
}
// A song drawn like the Playlist does it. Clips light up as the playhead passes them.
// `grown` draws the grid in at the start.
fn song(p: &Painter, r: Rect, face: Option<&Face>, l: &Look, head: f32, grown: f32, round: u8) {
    const RULER: f32 = 22.;
    let p = &p.with_clip_rect(r.intersect(p.clip_rect()));
    p.rect_filled(r, round, l.back);
    let top = CornerRadius { nw: round, ne: round, sw: 0, se: 0 };
    p.rect_filled(r.with_max_y(r.top() + RULER), top, l.panel.lerp_to_gamma(l.back, 0.35));
    let bars = face.map_or(32, |f| f.bars).max(4) as f32;
    let mut step = 1.;
    while r.width() / bars * step < 54. {
        step *= 2.;
    }
    let faint = |k: f32| l.ink.gamma_multiply(k * grown);
    for k in 0..=(bars / step) as usize {
        let bar = k as f32 * step;
        let x = r.left() + bar / bars * r.width();
        let tall = r.top() + (r.height()) * ease(grown * 1.6 - k as f32 * step / bars * 0.6);
        p.vline(x, r.top()..=tall, (1., faint(0.09)));
        p.text(
            pos2(x + 6., r.top() + RULER / 2.),
            Align2::LEFT_CENTER,
            format!("{}", bar + 1.),
            word(10.5),
            faint(0.55),
        );
        let half = x + r.width() * step / bars / 2.;
        p.vline(half, r.top() + RULER..=tall.max(r.top() + RULER), (1., faint(0.035)));
    }
    let rows = face.map_or(0, |f| f.rows.len());
    let body = r.height() - RULER;
    let h = if rows == 0 { 44. } else { (body / rows as f32).clamp(20., 58.) };
    for i in 1..=(body / h) as usize {
        let y = r.top() + RULER + i as f32 * h;
        p.hline(r.left()..=r.left() + r.width() * ease(grown * 1.5 - i as f32 * 0.04), y, (1., faint(0.055)));
    }
    let play = r.left() + head * r.width();
    let title = (h * 0.24).clamp(4., 13.);
    for (i, (color, clips)) in face.iter().flat_map(|f| &f.rows).enumerate() {
        let c = crate::backdrop::hue(color % 8);
        for [at, len] in clips {
            let x = r.left() + at * r.width();
            let clip = Rect::from_min_size(
                pos2(x + 1., r.top() + RULER + i as f32 * h + 2.),
                vec2((len * r.width() - 2.).max(2.), h - 4.),
            );
            // It takes a moment from grey to full color.
            let lit = ((play - x) / (r.width() * 0.05)).clamp(0., 1.);
            let shade = c.lerp_to_gamma(l.back, 0.72 * (1. - lit));
            let tone = 4.min((clip.width() / 3.) as u8);
            p.rect_filled(clip, tone, shade.gamma_multiply(0.24));
            let bar = clip.with_max_y(clip.top() + title);
            p.rect_filled(bar, CornerRadius { nw: tone, ne: tone, sw: 0, se: 0 }, shade.gamma_multiply(0.92));
            p.rect_stroke(clip, tone, (1., shade.gamma_multiply(0.55)), StrokeKind::Inside);
        }
    }
    if head > 0. && head < 1. {
        beam(p, play, r, l.accent, 1.);
    }
}
// The playhead with a trail of light behind it.
fn beam(p: &Painter, x: f32, r: Rect, c: Color32, k: f32) {
    let mut m = Mesh::default();
    for (at, a) in [(x - 90., 0.), (x, 0.22 * k)] {
        m.colored_vertex(pos2(at, r.top()), c.gamma_multiply(a));
        m.colored_vertex(pos2(at, r.bottom()), c.gamma_multiply(a));
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    p.add(m);
    p.vline(x, r.y_range(), (2., c.gamma_multiply(k)));
    let tip = vec![pos2(x - 6., r.top()), pos2(x + 6., r.top()), pos2(x, r.top() + 8.)];
    p.add(Shape::convex_polygon(tip, c.gamma_multiply(k), Stroke::NONE));
}
// Darkens the lower part of a picture so that words can be read on it.
fn shadow(p: &Painter, r: Rect, c: Color32, round: u8) {
    let edge = r.bottom() - round as f32;
    let mut m = Mesh::default();
    for (y, a) in [(r.top(), 0.), (r.top() + r.height() * 0.6, 0.86), (edge, 0.97)] {
        m.colored_vertex(pos2(r.left(), y), c.gamma_multiply(a));
        m.colored_vertex(pos2(r.right(), y), c.gamma_multiply(a));
    }
    for k in [0, 2] {
        m.add_triangle(k, k + 1, k + 2);
        m.add_triangle(k + 1, k + 2, k + 3);
    }
    p.add(m);
    let foot = CornerRadius { nw: 0, ne: 0, sw: round, se: round };
    p.rect_filled(r.with_min_y(edge), foot, c.gamma_multiply(0.97));
}
// The large words at the bottom of the opening screen.
fn caption(ctx: &Context, p: &Painter, r: Rect, name: &str, text: &str, l: &Look, k: f32) {
    let whole = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
    shadow(p, r.with_min_y(r.bottom() - (r.height() * 0.5).min(260.)), l.back, 0);
    let o = pos2(r.left() + 40., r.bottom() - 104.);
    p.image(crab(ctx, 64.).id(), Rect::from_min_size(o, vec2(64., 64.)), whole, Color32::WHITE.gamma_multiply(k));
    let row = |y: f32, h: f32| Rect::from_min_size(o + vec2(82., y), vec2((r.width() - 170.).max(40.), h));
    line(p, row(4., 34.), name, word(27.), l.ink.gamma_multiply(k));
    line(p, row(38., 20.), text, word(13.), l.ink.gamma_multiply(0.62 * k));
}
#[derive(Clone, Copy)]
struct Wait {
    last: f64,
    age: f32,
    head: f32,
}
fn hero_id() -> Id {
    Id::new("launch-hero")
}
// Shown while a project is read and its plug-ins start. The playhead is the progress.
fn waiting(ctx: &Context, face: Option<&Face>, from: Option<Rect>, name: &str, step: &str, ac: Color32) {
    // "2/5   ·   Name" is the second of five plug-ins.
    let part = step.split_once('·').and_then(|(n, name)| {
        let (a, b) = n.trim().split_once('/')?;
        Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?, name.trim()))
    });
    let text = match part {
        Some((a, b, plugin)) => format!("{plugin}  ({a} of {b})"),
        None => step.into(),
    };
    let now = ctx.input(|i| i.time);
    let id = Id::new("launch-waiting");
    let old = ctx.data(|d| d.get_temp::<Wait>(id)).filter(|w| now - w.last < 0.7);
    let mut w = old.unwrap_or(Wait { last: now, age: 0., head: 0. });
    let dt = ((now - w.last) as f32).min(0.05);
    w.last = now;
    w.age += dt;
    let goal = match part {
        Some((a, b, _)) => 0.3 + 0.66 * (a - 0.5) / b,
        // Nobody knows how long reading takes: quick at first, then ever slower.
        None => 0.3 * (1. - (-w.age / 0.9).exp()),
    };
    w.head += (goal - w.head).max(0.) * (1. - (-dt * 7.).exp());
    ctx.data_mut(|d| d.insert_temp(id, w));
    let speed = crate::panels::motion(ctx);
    let u = if speed > 0. { ease(w.age / (0.4 * speed)) } else { 1. };
    let l = Look::new(&ctx.style().visuals, ac);
    let back = egui::Frame::NONE.fill(l.panel.lerp_to_gamma(l.back, u));
    CentralPanel::default().frame(back).show(ctx, |ui| {
        let full = ui.max_rect();
        let r = from.map_or(full, |f| mix(f, full, u));
        let round = (10. * (1. - u)) as u8;
        song(ui.painter(), r, face, &l, w.head.max(0.004), 1., round);
        caption(ctx, ui.painter(), r, name, &text, &l, u);
    });
}
// What is drawn over the workspace while it appears: the playhead runs across the window
// and uncovers it.
pub struct Arrive {
    face: Option<Face>,
    name: String,
    text: String,
    // A new song first draws its empty grid.
    fresh: bool,
    age: f32,
}
impl Arrive {
    pub fn new(p: &Project, name: String, text: &str, fresh: bool) -> Self {
        let face = Face::new(PathBuf::new(), p);
        Self {
            face: (!face.rows.is_empty() && !fresh).then_some(face),
            name,
            text: text.into(),
            fresh,
            age: 0.,
        }
    }
    // For pictures: as it is this long before or after its start.
    #[cfg(feature = "png")]
    pub fn at(mut self, age: f32) -> Self {
        self.age = age;
        self
    }
}

impl Studio {
    pub fn wait_screen(&self, ctx: &Context, step: &str) {
        let face = self.prefs.faces.iter().find(|f| title(&f.path) == self.opening_name);
        let from = ctx.data(|d| d.get_temp::<Rect>(hero_id())).filter(|_| self.landing);
        waiting(ctx, face, from, &self.opening_name, step, self.prefs.color());
    }
    pub fn arriving(&mut self, ctx: &Context) {
        let ac = self.accent();
        let speed = crate::panels::motion(ctx);
        let Some(a) = self.arrive.as_mut().filter(|_| speed > 0.) else {
            self.arrive = None;
            return;
        };
        // Reading a large song may hold up a frame, which must not swallow the movement.
        a.age += ctx.input(|i| i.stable_dt).min(0.034) / speed;
        let hold = if a.fresh { 0.5 } else { 0.06 };
        let u = (a.age - hold) / 0.62;
        if u >= 1. {
            self.arrive = None;
            return;
        }
        ctx.request_repaint();
        let u = u.max(0.);
        // Slow at both ends.
        let run = u * u * (3. - 2. * u);
        let r = ctx.screen_rect();
        let l = Look::new(&ctx.style().visuals, ac);
        let layer = LayerId::new(Order::Tooltip, Id::new("arriving"));
        let x = r.left() + run * r.width();
        let p = ctx.layer_painter(layer).with_clip_rect(r.with_min_x(x));
        let grown = if a.fresh { ease(a.age / 0.45) } else { 1. };
        song(&p, r, a.face.as_ref(), &l, 1., grown, 0);
        caption(ctx, &p, r, &crate::lang::own(&a.name), &a.text, &l, grown);
        if u > 0. {
            beam(&ctx.layer_painter(layer), x, r, ac, 1. - (u - 0.8).max(0.) * 5.);
        }
    }
    pub fn note_face(&mut self) {
        let Some(path) = self.path.clone() else { return };
        let recent = &self.prefs.recent;
        self.prefs
            .faces
            .retain(|f| f.path != path && recent.contains(&f.path));
        self.prefs.faces.push(Face::new(path, &self.p));
    }
    pub fn welcome(&mut self, ctx: &Context) {
        let ac = self.accent();
        let id = Id::new("launch");
        let mut state = ctx.data(|d| d.get_temp::<State>(id)).unwrap_or_default();
        let mut todo = None;
        let busy = self.launch_busy();
        self.launch_keys(ctx, busy);
        self.launch_drop(ctx);
        self.launch_rail(ctx, ac);

        let mut list: Vec<Entry> = self
            .prefs
            .recent
            .iter()
            .map(|path| Entry {
                name: title(path),
                folder: path.parent().unwrap_or(Path::new("")).display().to_string(),
                time: saved(ctx, path),
                face: self.prefs.faces.iter().find(|f| f.path == *path).cloned(),
                path: path.clone(),
            })
            .collect();
        arrange(&mut list, &self.prefs.desk);
        let want = state.find.trim().to_lowercase();
        list.retain(|e| {
            e.name.to_lowercase().contains(&want) || e.folder.to_lowercase().contains(&want)
        });
        let at = |s: &State| list.iter().position(|e| Some(&e.path) == s.pick.as_ref());
        if at(&state).is_none() {
            state.pick = list.first().map(|e| e.path.clone());
        }
        let chosen = at(&state);
        let any = !self.prefs.recent.is_empty();
        let time = ctx.input(|i| i.time);
        if time - state.last > 1.5 {
            (state.born, state.since) = (time, time);
        }
        state.last = time;
        if state.seen != state.pick {
            state.seen = state.pick.clone();
            state.since = time;
        }
        CentralPanel::default()
            .frame(egui::Frame::NONE.fill(ctx.style().visuals.panel_fill))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                self.launch_recover(ui);
                self.launch_shared(ui, ac);
                if !any {
                    self.launch_first(ui, ac);
                    return;
                }
                hero(ui, chosen.map(|i| &list[i]), &state, ac, &mut todo);
                self.launch_head(ui, &mut state, list.len(), ac);
                let columns = if !self.prefs.desk.table {
                    (((ui.available_width() - 24.) / 212.).floor() as usize).max(1)
                } else {
                    1
                };
                if !busy && !ctx.memory(|m| m.any_popup_open()) {
                    let mut to = chosen.unwrap_or(0) as i32;
                    let old = to;
                    ctx.input(|i| {
                        for (key, by) in [
                            (Key::ArrowDown, columns as i32),
                            (Key::ArrowUp, -(columns as i32)),
                            (Key::PageDown, 10),
                            (Key::PageUp, -10),
                        ] {
                            to += by * i.num_presses(key) as i32;
                        }
                        // In the search field these move the cursor.
                        if state.find.is_empty() {
                            if columns > 1 {
                                to += i.num_presses(Key::ArrowRight) as i32;
                                to -= i.num_presses(Key::ArrowLeft) as i32;
                            }
                            if i.key_pressed(Key::Home) {
                                to = 0;
                            }
                            if i.key_pressed(Key::End) {
                                to = i32::MAX;
                            }
                        }
                    });
                    to = to.min(list.len() as i32 - 1).max(0);
                    if to != old {
                        state.pick = list.get(to as usize).map(|e| e.path.clone());
                        state.follow = true;
                    }
                    // On a button that was reached with Tab, Enter presses that button only.
                    let free = ctx.memory(|m| m.focused().is_none_or(|f| f == Id::new("launch-find")));
                    if free && ctx.input(|i| i.key_pressed(Key::Enter)) {
                        if let Some(e) = at(&state).map(|i| &list[i]).filter(|e| e.time.is_some()) {
                            todo = Some(Do::Open(e.path.clone()));
                        }
                    }
                }
                if list.is_empty() {
                    ui.add_space(14.);
                    ui.horizontal(|ui| {
                        ui.add_space(16.);
                        let text = format!("No project matches \"{}\".", state.find.trim());
                        ui.label(RichText::new(text).color(sub(ui)));
                    });
                } else if !self.prefs.desk.table {
                    tiles(ui, &list, &mut state, columns, ac, &mut todo);
                } else {
                    self.launch_table(ui, &list, &mut state, ac, &mut todo);
                }
            });
        ctx.data_mut(|d| d.insert_temp(id, state));
        match todo {
            Some(Do::Open(path)) => self.import(path, 0.),
            Some(Do::Show(path)) => library::reveal(&path),
            Some(Do::Forget(path)) => {
                self.prefs.recent.retain(|p| *p != path);
                self.prefs.faces.retain(|f| f.path != path);
                if !cfg!(test) {
                    self.persist();
                }
            }
            None => {}
        }
        self.notice_window(ctx);
        self.dialogs(ctx);
    }
    // A window is open above this screen, and the keyboard belongs to it.
    fn launch_busy(&self) -> bool {
        self.settings || self.updates || self.co.open || self.nav.guide || self.notice.is_some() || self.question.is_some()
    }
    fn launch_keys(&mut self, ctx: &Context, busy: bool) {
        if self.rebind.is_some() {
            self.bind_keys(ctx);
            return;
        }
        if busy {
            return;
        }
        self.bind_keys(ctx);
        let pressed = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if pressed(Modifiers::CTRL, Key::N) {
            self.create_project(false);
        } else if pressed(Modifiers::CTRL, Key::O) {
            self.launch_open();
        } else if pressed(Modifiers::NONE, Key::F10) {
            self.settings = true;
        }
    }
    fn launch_open(&mut self) {
        if let Some(x) = open_dialog().pick_file() {
            self.import(x, 0.)
        }
    }
    // A project opens. Sounds and MIDI files start a song of their own.
    fn launch_drop(&mut self, ctx: &Context) {
        let (files, over) = ctx.input(|i| {
            let files: Vec<PathBuf> =
                i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect();
            (files, !i.raw.hovered_files.is_empty())
        });
        if over {
            let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("launch-drop")));
            p.rect_stroke(ctx.screen_rect(), 0, (3., self.accent()), StrokeKind::Inside);
        }
        for x in files {
            // The folder of a project stands for the project in it.
            let x = if x.is_dir() {
                let inside = fs::read_dir(&x).into_iter().flatten().flatten().map(|f| f.path());
                match inside.filter(|p| p.extension().is_some_and(|e| e == "rustle")).max_by_key(
                    |p| fs::metadata(p).and_then(|m| m.modified()).ok(),
                ) {
                    Some(p) => p,
                    None => {
                        self.notice = Some("There is no Rustle project in that folder.".into());
                        return;
                    }
                }
            } else {
                x
            };
            let kind = x.extension().unwrap_or_default().to_string_lossy().to_lowercase();
            let project = matches!(kind.as_str(), "rustle" | "bak" | "flp");
            self.import(x, 0.);
            if project {
                return;
            }
            if self.changed {
                self.landing = false;
            }
        }
    }
    fn launch_rail(&mut self, ctx: &Context, ac: Color32) {
        SidePanel::left("launch")
            .exact_width(RAIL)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(ctx.style().visuals.panel_fill))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let ink = ui.visuals().text_color();
                let (r, _) = ui.allocate_exact_size(vec2(RAIL, 84.), Sense::hover());
                let whole = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
                let logo = Rect::from_center_size(pos2(r.left() + 40., r.top() + 42.), vec2(48., 48.));
                ui.painter().image(crab(ctx, 48.).id(), logo, whole, Color32::WHITE);
                let at = |y: f32| Rect::from_min_size(r.min + vec2(74., y), vec2(120., 22.));
                line(ui.painter(), at(21.), "Rustle", word(19.), ink);
                line(ui.painter(), at(42.), update::VERSION, figure(11.), sub(ui));
                let keys = |id: &str| {
                    let c = binds::find(id).map(|c| binds::keys(&self.prefs.keys, c));
                    c.unwrap_or_default()
                };
                let ready = self.ready.as_ref().map(|r| r.0.clone());
                let rows = [
                    (Go::New, icon::PLUS, "New project", keys("new")),
                    (Go::Open, icon::FOLDER_OPEN, "Open", keys("open")),
                    (Go::Friend, icon::USERS_THREE, "Enter a friend's song", String::new()),
                    (Go::Demo, icon::MUSIC_NOTES, "Demo song", String::new()),
                    (Go::Settings, icon::GEAR_SIX, "Settings", keys("settings")),
                    (Go::Updates, icon::DOWNLOAD_SIMPLE, "Updates", ready.clone().unwrap_or_default()),
                ];
                for (go, glyph, name, side) in rows {
                    if go == Go::Settings {
                        ui.add_space(8.);
                        let (r, _) = ui.allocate_exact_size(vec2(RAIL, 1.), Sense::hover());
                        rule(ui, r.shrink2(vec2(16., 0.)));
                        ui.add_space(8.);
                    }
                    let first = go == Go::New;
                    let (r, b) =
                        ui.allocate_exact_size(vec2(RAIL, if first { 46. } else { 36. }), Sense::click());
                    let r = r.shrink2(vec2(12., if first { 3. } else { 1. }));
                    let hot = ui.ctx().animate_bool_with_time(b.id, b.hovered() || b.has_focus(), 0.12);
                    let p = ui.painter();
                    // The first one is what most people come for.
                    let (fill, tone, quiet) = if first {
                        let dark = rgb(26, 23, 22);
                        (ac.lerp_to_gamma(Color32::WHITE, 0.14 * hot), dark, dark.gamma_multiply(0.65))
                    } else {
                        (tint(ui, 0.08 * hot), ink, sub(ui))
                    };
                    p.rect_filled(r, 8, fill);
                    let mark = if first { tone } else { sub(ui).lerp_to_gamma(ac, hot) };
                    p.text(r.left_center() + vec2(20., 0.), Align2::CENTER_CENTER, glyph, word(17.), mark);
                    line(p, r.with_min_x(r.left() + 40.), name, word(13.5), tone);
                    let fresh = go == Go::Updates && ready.is_some();
                    p.text(
                        r.right_center() - vec2(12., 0.),
                        Align2::RIGHT_CENTER,
                        side,
                        figure(11.),
                        if fresh { ac } else { quiet },
                    );
                    let b = b.on_hover_cursor(CursorIcon::PointingHand);
                    if b.clicked() {
                        match go {
                            Go::New => self.create_project(false),
                            Go::Open => self.launch_open(),
                            Go::Friend => self.co.open = true,
                            Go::Demo => self.create_project(true),
                            Go::Settings => self.settings = true,
                            Go::Updates => self.open_updates(),
                        }
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.add_space(14.);
                    if self.status != "Ready" {
                        ui.horizontal_wrapped(|ui| {
                            ui.add_space(16.);
                            ui.label(RichText::new(&self.status).size(12.).color(sub(ui)));
                        });
                    }
                });
            });
    }
    // The first time there is nothing to list: an empty Playlist waits for a song.
    fn launch_first(&mut self, ui: &mut Ui, ac: Color32) {
        let time = ui.input(|i| i.time);
        let born = ui.ctx().data(|d| d.get_temp::<State>(Id::new("launch"))).map_or(time, |s| s.born);
        let age = age(ui.ctx(), time - born, 1.4);
        let l = Look::new(ui.visuals(), ac);
        let r = ui.available_rect_before_wrap().shrink(16.).with_min_x(ui.max_rect().left() + 4.);
        ui.data_mut(|d| d.insert_temp(hero_id(), r));
        song(ui.painter(), r, None, &l, age, ease(age * 1.6), 10);
        let block = Rect::from_center_size(r.center(), vec2(r.width().min(560.), 190.));
        ui.painter().rect_filled(block.expand2(vec2(10., 14.)), 12, l.back.gamma_multiply(0.94));
        let mut ui = ui.new_child(UiBuilder::new().max_rect(block).layout(Layout::top_down(Align::Center)));
        let ui = &mut ui;
        ui.spacing_mut().item_spacing = vec2(8., 8.);
        ui.add_space(8.);
        ui.label(RichText::new("Your first song starts here").size(25.));
        ui.label(
            RichText::new("A new project asks for a folder. The song, its recordings and its exports are kept there.")
                .color(sub(ui)),
        );
        ui.add_space(12.);
        ui.horizontal(|ui| {
            ui.add_space((block.width() - 336.).max(0.) / 2.);
            if main_button(ui, "New project", 120., true, ac).clicked() {
                self.create_project(false);
            }
            if plain_button(ui, "Open", 90.).clicked() {
                self.launch_open();
            }
            if plain_button(ui, "Demo song", 110.).clicked() {
                self.create_project(true);
            }
        });
        ui.add_space(12.);
        ui.label(
            RichText::new("Or drop files here: Rustle and FL Studio projects, audio, MIDI.").color(sub(ui)),
        );
    }
    // Copies that Rustle keeps by itself, when they are newer than every saved project.
    fn launch_recover(&mut self, ui: &mut Ui) {
        let ac = self.accent();
        let ctx = ui.ctx().clone();
        let last = self.prefs.recent.iter().filter_map(|p| saved(&ctx, p)).max();
        for (label, name) in [
            ("Unsaved work", "Autosave.rustle"),
            ("Unsaved work, one step earlier", "Autosave.rustle.bak"),
        ] {
            let file = home().join(name);
            let Some(time) = saved(&ctx, &file).filter(|t| last.is_none_or(|l| *t > l)) else {
                continue;
            };
            let (r, b) =
                ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::click());
            let r = r.with_min_y(r.top() + 8.).with_max_x(r.right() - 16.).with_min_x(r.left() + 4.);
            ui.painter().rect_filled(r, 8, ac.gamma_multiply(if b.hovered() { 0.26 } else { 0.15 }));
            let left = r.left() + 14.;
            let p = ui.painter();
            let w = line(p, r.with_min_x(left), label, word(13.), ui.visuals().text_color());
            line(p, r.with_min_x(left + w + 14.), &modified(time), figure(12.), sub(ui));
            p.text(
                r.right_center() - vec2(14., 0.),
                Align2::RIGHT_CENTER,
                "Recover",
                word(13.),
                ui.visuals().text_color(),
            );
            if b.clicked() {
                self.import(file, 0.);
            }
        }
    }
    // Songs of friends, below the own ones. One click goes back in, without the invite.
    fn launch_shared(&mut self, ui: &mut Ui, ac: Color32) {
        let list = self.co_shared();
        if list.is_empty() {
            return;
        }
        let mut go = None;
        let mut gone = None;
        TopBottomPanel::bottom("launch-shared").exact_height(118.).show_separator_line(false).frame(egui::Frame::NONE).show_inside(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.), Sense::hover());
            rule(ui, r.with_max_y(r.top() + 1.).with_min_x(r.left() + 8.).with_max_x(r.right() - 16.));
            let ink = ui.visuals().text_color();
            let w = line(ui.painter(), r.with_min_x(r.left() + 8.), "Shared projects", word(15.), ink);
            line(ui.painter(), r.with_min_x(r.left() + 18. + w), &list.len().to_string(), figure(12.), sub(ui));
            ScrollArea::horizontal().id_salt("shared").auto_shrink([false, true]).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(4.);
                    for s in &list {
                        let (r, b) = ui.allocate_exact_size(vec2(244., 68.), Sense::click());
                        let b = b.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Enter this song again. Your friend has to have it open.");
                        b.context_menu(|ui| {
                            if ui.button("Enter").clicked() {
                                go = Some(s.code.clone());
                                ui.close_menu();
                            }
                            if ui.button("Remove from this list").clicked() {
                                gone = Some(s.code.clone());
                                ui.close_menu();
                            }
                        });
                        if b.clicked() {
                            go = Some(s.code.clone());
                        }
                        let hot = ui.ctx().animate_bool_with_time(b.id, b.hovered() || b.has_focus(), 0.12);
                        let (r, p, v) = (r.shrink(4.), ui.painter(), ui.visuals());
                        p.rect_filled(r, 10, v.extreme_bg_color.lerp_to_gamma(v.text_color(), 0.05 * hot));
                        p.text(r.left_center() + vec2(25., 0.), Align2::CENTER_CENTER, icon::USERS_THREE, word(20.), sub(ui).lerp_to_gamma(ac, hot));
                        let at = |y: f32| Rect::from_min_max(pos2(r.left() + 48., r.top() + y), pos2(r.right() - 12., r.top() + y + 18.));
                        line(p, at(12.), &crate::lang::own(&s.title), word(13.5), ink);
                        let who = line(p, at(31.).with_max_x(r.left() + 130.), &crate::lang::own(&s.host), word(11.5), sub(ui));
                        line(p, at(31.).with_min_x(r.left() + 58. + who), &modified(s.time), word(11.5), sub(ui));
                    }
                });
            });
        });
        if let Some(code) = gone {
            self.co_forget(&code);
        }
        if let Some(code) = go.filter(|_| !self.launch_busy()) {
            self.co_join(&code, &ui.ctx().clone());
        }
    }
    fn launch_head(&mut self, ui: &mut Ui, state: &mut State, shown: usize, ac: Color32) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.), Sense::hover());
        let ink = ui.visuals().text_color();
        let all = self.prefs.recent.len();
        let w = line(ui.painter(), r.with_min_x(r.left() + 8.), "Projects", word(15.), ink);
        let count = if shown == all { all.to_string() } else { format!("{shown} of {all}") };
        let at = r.left() + 8. + w + 10.;
        line(ui.painter(), r.with_min_x(at), &count, figure(12.), sub(ui));
        let mut right = ui.new_child(
            UiBuilder::new()
                .max_rect(r.shrink2(vec2(16., 10.)))
                .layout(Layout::right_to_left(Align::Center)),
        );
        let ui = &mut right;
        let field = Id::new("launch-find");
        let find = ui.add(
            TextEdit::singleline(&mut state.find)
                .id(field)
                .hint_text("Search")
                .margin(Margin::symmetric(8, 5))
                .desired_width(170.)
                .background_color(tint(ui, 0.07)),
        );
        // Typing anywhere searches.
        let quiet = ui.ctx().memory(|m| m.focused().is_none());
        if quiet && !self.launch_busy() {
            let typed: String = ui.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        Event::Text(t) if !t.trim().is_empty() => Some(t.as_str()),
                        _ => None,
                    })
                    .collect()
            });
            if !typed.is_empty() {
                state.find += &typed;
                find.request_focus();
                let mut cursor = text_edit::TextEditState::default();
                let end = text::CCursor::new(state.find.chars().count());
                cursor.cursor.set_char_range(Some(text::CCursorRange::one(end)));
                cursor.store(ui.ctx(), field);
            }
        }
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            state.find.clear();
        }
        ui.add_space(12.);
        ui.spacing_mut().item_spacing.x = 3.;
        for (glyph, hint, table) in [(icon::LIST, "List", true), (icon::SQUARES_FOUR, "Pictures", false)] {
            let on = self.prefs.desk.table == table;
            if crate::ui::button(ui, glyph, on, ac).on_hover_text(hint).clicked() && !on {
                self.prefs.desk.table = table;
                state.born = ui.input(|i| i.time);
                self.launch_keep();
            }
        }
    }
    fn launch_keep(&self) {
        if !cfg!(test) {
            self.persist();
        }
    }
    fn launch_table(
        &mut self,
        ui: &mut Ui,
        list: &[Entry],
        state: &mut State,
        ac: Color32,
        todo: &mut Option<Do>,
    ) {
        let wide = ui.available_width() - 16.;
        // What is less important leaves first when the window gets narrow.
        let folder = wide > 780.;
        let strip = if wide > 640. { 132. } else { 96. };
        let fixed = 16. + strip + 14. + 138. + 62. + 62. + 58. + 16.;
        let rest = (wide - fixed).max(120.);
        let name = if folder { (rest * 0.5).max(160.) } else { rest };
        let mut x = ui.max_rect().left() + 16. + strip + 14.;
        let mut columns: Vec<(usize, &str, Rangef)> = vec![];
        for (kind, text, w) in [
            (NAME, "Name", name),
            (MODIFIED, "Modified", 138.),
            (TEMPO, "Tempo", 62.),
            (LENGTH, "Length", 62.),
            (TRACKS, "Tracks", 58.),
            (FOLDER, "Folder", if folder { rest - name } else { 0. }),
        ] {
            if w > 0. {
                columns.push((kind, text, Rangef::new(x, x + w - 12.)));
                x += w;
            }
        }
        // Numbers stand at the right side of their column.
        let right = |kind: usize| matches!(kind, TEMPO | LENGTH | TRACKS);
        let (head, _) = ui.allocate_exact_size(vec2(wide, 25.), Sense::hover());
        for &(kind, text, x) in &columns {
            let cell = Rect::from_x_y_ranges(x, head.y_range());
            let b = ui.interact(cell.expand2(vec2(6., 0.)), Id::new(("launch-sort", kind)), Sense::click());
            let on = self.prefs.desk.sort == kind;
            let c = if on || b.hovered() { ui.visuals().text_color() } else { sub(ui) };
            let g = ui.painter().layout_no_wrap(text.into(), word(12.), c);
            let w = g.size().x;
            let left = if right(kind) { x.max - w } else { x.min };
            ui.painter().galley(pos2(left, head.center().y - g.size().y / 2.), g, c);
            if on {
                // Points down where the largest or newest stands first.
                let down = self.prefs.desk.flip != (kind == MODIFIED);
                let k = if down { 1. } else { -1. };
                let o = pos2(if right(kind) { left - 9. } else { left + w + 9. }, head.center().y + 0.5);
                let shape = vec![o + vec2(-3.5, -2. * k), o + vec2(3.5, -2. * k), o + vec2(0., 2.5 * k)];
                ui.painter().add(Shape::convex_polygon(shape, c, Stroke::NONE));
            }
            if b.clicked() {
                let desk = &mut self.prefs.desk;
                desk.flip = on && !desk.flip;
                desk.sort = kind;
                state.follow = true;
                self.launch_keep();
            }
        }
        let well = ui.available_rect_before_wrap().with_max_x(ui.max_rect().right() - 16.).with_min_x(ui.max_rect().left() + 4.);
        ui.painter().rect_filled(well.with_max_y(well.bottom() + 12.), 10, ui.visuals().extreme_bg_color);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let (ink, soft) = (ui.visuals().text_color(), sub(ui));
            for e in list {
                let (r, b) = ui.allocate_exact_size(vec2(wide, 32.), Sense::click());
                let on = state.pick.as_ref() == Some(&e.path);
                if on && state.follow {
                    ui.scroll_to_rect(r, None);
                    state.follow = false;
                }
                touch(&b, e, state, todo);
                if !ui.is_rect_visible(r) {
                    continue;
                }
                mark(ui, r.with_min_x(r.left() + 7.).with_max_x(r.right() - 3.).shrink2(vec2(0., 1.)), on, b.hovered(), ac);
                let here = e.time.is_some();
                let fade = if here { 1. } else { 0.35 };
                let p = ui.painter();
                let small = Rect::from_min_size(r.min + vec2(16., 6.), vec2(strip, 20.));
                art(p, small, e.face.as_ref(), 5., 0.7, fade);
                for &(kind, _, x) in &columns {
                    let cell = Rect::from_x_y_ranges(x, r.y_range());
                    let f = e.face.as_ref();
                    let (text, font) = match kind {
                        NAME => (crate::lang::own(&e.name), word(13.5)),
                        MODIFIED => match e.time {
                            Some(t) => (modified(t), figure(12.)),
                            None => ("File not found".into(), word(12.5)),
                        },
                        TEMPO => (f.map_or(String::new(), |f| format!("{:.0}", f.bpm)), figure(12.)),
                        LENGTH => (f.map_or(String::new(), |f| length(f.seconds())), figure(12.)),
                        TRACKS => (f.map_or(String::new(), |f| f.tracks.to_string()), figure(12.)),
                        _ => (tail(&e.folder), word(12.5)),
                    };
                    let c = if kind == NAME && here { ink } else { soft };
                    let c = if here { c } else { c.gamma_multiply(0.75) };
                    if right(kind) {
                        p.text(cell.right_center(), Align2::RIGHT_CENTER, text, font, c);
                    } else {
                        line(p, cell, &text, font, c);
                    }
                }
            }
            ui.add_space(12.);
        });
    }
    // Example projects for the pictures of this screen.
    #[cfg(feature = "png")]
    pub fn show_launch(&mut self, count: usize, pictures: bool) {
        self.prefs.desk = Desk { table: !pictures, ..Default::default() };
        let dir = std::env::temp_dir().join("RustlePictures").join("projects");
        self.prefs.recent.clear();
        self.prefs.faces.clear();
        let names = [
            "Paper Lanterns", "Rainy Tape", "Sunday Drive", "Paper Moon", "Low Tide", "Lost Demo",
            "A Very Long Project Name That Does Not Fit In Its Column", "bus stop 3", "Ana vocal take",
            "Kitchen", "Untitled 12", "Slow Train", "Glass", "Overpass", "June", "Second Floor",
        ];
        for (i, name) in names.into_iter().enumerate().take(count) {
            let dir = dir.join(["Songs", "Sketches", "Mixes for Ana"][i % 3]).join(name);
            let _ = fs::create_dir_all(&dir);
            let path = dir.join(format!("{name}.rustle"));
            if i != 5 {
                let _ = fs::write(&path, "");
                let age = Duration::from_secs([600, 9000, 90000, 400000][i.min(3)] * (1 + i as u64 / 3 * i as u64));
                let file = fs::File::options().write(true).open(&path);
                let _ = file.and_then(|f| f.set_modified(std::time::SystemTime::now() - age));
            }
            let mut f = Face::new(path.clone(), &self.p);
            f.bpm = [106., 92., 120., 84., 174., 140., 98.][i % 7];
            f.bars = 16 + i * 37 % 90;
            f.tracks = 3 + i * 5 % 19;
            let n = f.rows.len().max(1);
            f.rows.rotate_left(i % n);
            f.rows.truncate((n - i % 5).max(1));
            if i != 4 {
                self.prefs.faces.push(f);
            }
            self.prefs.recent.push(path);
        }
        self.co.pretend_shared(4, now());
        self.landing = true;
    }
}
// What the mouse does to a row or a tile.
fn touch(b: &Response, e: &Entry, state: &mut State, todo: &mut Option<Do>) {
    if b.clicked() || b.secondary_clicked() {
        state.pick = Some(e.path.clone());
    }
    if b.double_clicked() && e.time.is_some() {
        *todo = Some(Do::Open(e.path.clone()));
    }
    menu(b, e, todo);
}
fn tiles(
    ui: &mut Ui,
    list: &[Entry],
    state: &mut State,
    columns: usize,
    ac: Color32,
    todo: &mut Option<Do>,
) {
    let wide = ui.available_width();
    let now = ui.input(|i| i.time) - state.born;
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        let w = ((wide - 12.) / columns as f32).floor();
        for (n, row) in list.chunks(columns).enumerate() {
            ui.horizontal(|ui| {
                for (k, e) in row.iter().enumerate() {
                    let (r, b) = ui.allocate_exact_size(vec2(w, 154.), Sense::click());
                    let on = state.pick.as_ref() == Some(&e.path);
                    if on && state.follow {
                        ui.scroll_to_rect(r, None);
                        state.follow = false;
                    }
                    touch(&b, e, state, todo);
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    // Cards come up one after the other when the screen appears.
                    let come = age(ui.ctx(), now - 0.03 * (n * columns + k).min(16) as f64, 0.3);
                    let hot = ui.ctx().animate_bool_with_time(b.id.with("hot"), b.hovered(), 0.12);
                    let sel = ui.ctx().animate_bool_with_time(b.id.with("on"), on, 0.14);
                    let r = r.shrink2(vec2(4., 4.)).translate(vec2(0., 16. * (1. - ease(come)) - 2. * hot));
                    let mut p = ui.painter().clone();
                    p.multiply_opacity(ease(come));
                    let here = e.time.is_some();
                    let v = ui.visuals();
                    p.rect_filled(r, 10, v.extreme_bg_color.lerp_to_gamma(v.text_color(), 0.05 * hot + 0.03 * sel));
                    let shot = Rect::from_min_max(r.min + vec2(10., 10.), pos2(r.right() - 10., r.bottom() - 48.));
                    art(&p, shot, e.face.as_ref(), 13., 1.5, if here { 1. } else { 0.35 });
                    if e.face.as_ref().is_none_or(|f| f.rows.is_empty()) {
                        p.text(shot.center(), Align2::CENTER_CENTER, icon::MUSIC_NOTES, word(26.), tint(ui, 0.16));
                    }
                    if sel > 0. {
                        p.rect_stroke(r, 10, (1.6, ac.gamma_multiply(sel)), StrokeKind::Inside);
                    }
                    let at = |y: f32| {
                        Rect::from_min_size(pos2(r.left() + 12., r.bottom() - y), vec2(r.width() - 24., 18.))
                    };
                    let (ink, soft) = (ui.visuals().text_color(), sub(ui));
                    line(&p, at(42.), &crate::lang::own(&e.name), word(13.5), if here { ink } else { soft });
                    let tempo = e.face.as_ref().map_or(String::new(), |f| format!("{:.0} bpm", f.bpm));
                    p.text(at(23.).right_center(), Align2::RIGHT_CENTER, &tempo, word(11.5), soft);
                    let when = e.time.map_or("File not found".into(), modified);
                    line(&p, at(23.).with_max_x(r.right() - 70.), &when, word(11.5), soft);
                }
            });
        }
        ui.add_space(12.);
    });
}
const RAIL: f32 = 212.;
// How far a movement of some length has come. Asks for the next frame until it is over.
fn age(ctx: &Context, since: f64, length: f32) -> f32 {
    let speed = crate::panels::motion(ctx);
    if speed <= 0. {
        return 1.;
    }
    let u = since as f32 / (length * speed);
    if u < 1. {
        ctx.request_repaint();
    }
    u.clamp(0., 1.)
}
// The chosen song in large. The playhead runs through it once and gives it its colors.
fn hero(ui: &mut Ui, e: Option<&Entry>, state: &State, ac: Color32, todo: &mut Option<Do>) {
    let tall = (ui.ctx().screen_rect().height() * 0.4).clamp(190., 400.);
    let (r, b) = ui.allocate_exact_size(vec2(ui.available_width(), tall), Sense::click());
    let r = Rect::from_min_max(r.min + vec2(4., 16.), r.max - vec2(16., 0.));
    ui.data_mut(|d| d.insert_temp(hero_id(), r));
    let l = Look::new(ui.visuals(), ac);
    let since = ui.input(|i| i.time) - state.since;
    let u = age(ui.ctx(), since, 1.1);
    let run = u * u * (3. - 2. * u);
    let grown = ease(age(ui.ctx(), ui.input(|i| i.time) - state.born, 0.6));
    let face = e.and_then(|e| e.face.as_ref());
    song(ui.painter(), r, face, &l, if face.is_some() { run } else { 1. }, grown, 10);
    let Some(e) = e else { return };
    let here = e.time.is_some();
    if b.double_clicked() && here {
        *todo = Some(Do::Open(e.path.clone()));
    }
    menu(&b, e, todo);
    shadow(ui.painter(), r.with_min_y(r.bottom() - (r.height() * 0.62).min(170.)), l.back, 10);
    let come = ease(age(ui.ctx(), since, 0.35));
    let mut p = ui.painter().clone();
    p.multiply_opacity(come);
    let buttons = if here { 230. } else { 190. };
    let left = r.left() + 22. - 14. * (1. - come);
    let row = |y: f32, h: f32| {
        Rect::from_min_max(pos2(left, r.bottom() - y), pos2(r.right() - buttons - 26., r.bottom() - y + h))
    };
    line(&p, row(76., 34.), &crate::lang::own(&e.name), word(27.), l.ink);
    let mut parts = vec![e.time.map_or("File not found".into(), modified)];
    match &e.face {
        Some(f) => {
            parts.push(format!("{} BPM", (f.bpm * 100.).round() / 100.));
            parts.push(length(f.seconds()));
            parts.push(format!("{} bars", f.bars));
            parts.push(format!("{} track{}", f.tracks, if f.tracks == 1 { "" } else { "s" }));
        }
        None => parts.push("No preview until it is opened".into()),
    }
    line(&p, row(38., 20.), &parts.join("   ·   "), word(12.5), sub(ui));
    let place = Rect::from_min_max(
        pos2(r.right() - 20. - buttons, r.bottom() - 58.),
        pos2(r.right() - 20., r.bottom() - 18.),
    );
    let mut ui = ui.new_child(UiBuilder::new().max_rect(place).layout(Layout::right_to_left(Align::Center)));
    let ui = &mut ui;
    ui.spacing_mut().item_spacing.x = 8.;
    if here {
        if big_button(ui, icon::PLAY, "Open", ac).clicked() {
            *todo = Some(Do::Open(e.path.clone()));
        }
        if plain_button(ui, "Show in folder", 116.).on_hover_text(&e.folder).clicked() {
            *todo = Some(Do::Show(e.path.clone()));
        }
    } else if plain_button(ui, "Remove from this list", 160.).clicked() {
        *todo = Some(Do::Forget(e.path.clone()));
    }
}
fn big_button(ui: &mut Ui, glyph: &str, text: &str, ac: Color32) -> Response {
    let (r, b) = ui.allocate_exact_size(vec2(104., 38.), Sense::click());
    let hot = ui.ctx().animate_bool_with_time(b.id, b.hovered(), 0.12);
    let p = ui.painter();
    p.rect_filled(r.expand(1.5 * hot), 9, ac.lerp_to_gamma(Color32::WHITE, 0.14 * hot));
    let ink = rgb(26, 23, 22);
    p.text(r.left_center() + vec2(28., 0.), Align2::CENTER_CENTER, glyph, word(16.), ink);
    p.text(r.left_center() + vec2(43., 0.), Align2::LEFT_CENTER, text, word(15.), ink);
    b.on_hover_cursor(CursorIcon::PointingHand)
}

#[test]
fn project_list() {
    let day = [2026, 3, 9, 14, 5];
    assert_eq!(when(day, day, [2026, 3, 8, 0, 0]), "Today 14:05");
    assert_eq!(when(day, [2026, 3, 10, 1, 0], day), "Yesterday 14:05");
    assert_eq!(when(day, [2026, 4, 9, 1, 0], [2026, 4, 8, 1, 0]), "9 Mar 2026");
    assert_eq!(clock(1_000_000_000)[..2], [2001, 9]);
    assert_eq!(length(127.6), "2:08");
    assert_eq!(tail(r"D:\Music\Song"), r"D:\Music\Song");
    assert_eq!(tail(r"C:\Users\me\Music\Songs\One"), r"…\Music\Songs\One");
    let mut s = Studio::new(None);
    s.prefs.faces.clear();
    s.p = Project::demo();
    for name in ["a", "b", "a"] {
        s.path = Some(PathBuf::from(format!("{name}.rustle")));
        s.remember();
    }
    assert_eq!(s.prefs.faces.len(), 2);
    let f = &s.prefs.faces[1];
    assert!(f.path == Path::new("a.rustle") && f.tracks == s.p.tracks.len());
    assert!(f.rows.iter().flat_map(|r| &r.1).all(|c| c[0] >= 0. && c[0] + c[1] <= 1.001));
    // Every column sorts both ways, and what is not known stays at one end.
    let entry = |name: &str, time, bpm: Option<f32>| Entry {
        path: name.into(),
        name: name.into(),
        folder: String::new(),
        time,
        face: bpm.map(|bpm| Face { bpm, ..Default::default() }),
    };
    let mut list = [entry("b", Some(5), Some(90.)), entry("A", None, None), entry("c", Some(9), Some(80.))];
    for (sort, flip, want) in
        [(MODIFIED, false, "cbA"), (NAME, false, "Abc"), (NAME, true, "cbA"), (TEMPO, false, "cbA")]
    {
        arrange(&mut list, &Desk { sort, flip, table: false });
        assert_eq!(list.iter().map(|e| e.name.as_str()).collect::<String>(), want);
    }
}
#[test]
fn the_first_screen_works_with_the_keyboard() {
    let mut s = Studio::new(None);
    s.landing = true;
    let ctx = Context::default();
    let press = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let mut time = 0.;
    let mut show = |s: &mut Studio, size: Vec2, events: Vec<Event>| {
        time += 0.1;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(time),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| s.welcome(ctx));
        ctx.data(|d| d.get_temp::<State>(Id::new("launch"))).unwrap()
    };
    let small = vec2(888., 600.);
    assert!(show(&mut s, small, vec![]).pick.is_none());
    // Files that do not exist: they can be selected but not opened.
    s.prefs.recent = ["one", "two", "three"].map(|n| format!("{n}.rustle").into()).to_vec();
    for size in [small, vec2(800., 540.), vec2(2100., 1100.)] {
        for pictures in [false, true] {
            s.prefs.desk.table = !pictures;
            show(&mut s, size, vec![]);
        }
    }
    s.prefs.desk = Desk { sort: NAME, table: true, ..Default::default() };
    let name = |s: &State| title(s.pick.as_ref().unwrap());
    show(&mut s, small, vec![press(Key::Home)]);
    assert_eq!(name(&show(&mut s, small, vec![])), "one");
    assert_eq!(name(&show(&mut s, small, vec![press(Key::ArrowDown)])), "three");
    show(&mut s, small, vec![press(Key::Enter)]);
    assert!(s.opening.is_none() && s.landing);
    // Typing searches at once.
    show(&mut s, small, vec![Event::Text("tw".into())]);
    let state = show(&mut s, small, vec![]);
    assert_eq!((state.find.as_str(), name(&state).as_str()), ("tw", "two"));
    assert_eq!(show(&mut s, small, vec![Event::Text("x".into())]).find, "twx");
    assert_eq!(show(&mut s, small, vec![press(Key::Escape)]).find, "");
}
// The page finds a place of the screen where some text stands.
#[test]
fn a_song_of_a_friend_opens_with_one_click() {
    let mut s = Studio::new(None);
    s.landing = true;
    let ctx = Context::default();
    let mut time = 0.;
    let mut show = |s: &mut Studio, events: Vec<Event>| {
        time += 0.1;
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 700.)));
        let out = ctx.run(RawInput { screen_rect, time: Some(time), events, ..Default::default() }, |ctx| s.welcome(ctx));
        out.shapes.into_iter().filter_map(|c| if let Shape::Text(t) = c.shape { Some((t.galley.text().to_owned(), t.pos)) } else { None }).collect::<Vec<_>>()
    };
    let find = |all: &[(String, Pos2)], n: &str| all.iter().find(|t| t.0 == n).map(|t| t.1);
    show(&mut s, vec![]);
    assert!(find(&show(&mut s, vec![]), "Shared projects").is_none(), "nothing to show yet");
    // With and without songs of my own.
    for own in [vec![], vec![PathBuf::from("one.rustle")]] {
        s.prefs.recent = own.clone();
        s.co.known_song("not an invite", "Night Bus", "Kinn");
        show(&mut s, vec![]);
        let all = show(&mut s, vec![]);
        let (head, song) = (find(&all, "Shared projects").unwrap(), find(&all, "Night Bus").unwrap());
        assert!(song.y > head.y && song.y < 700. && find(&all, "Kinn").is_some());
        if !own.is_empty() {
            assert!(find(&all, "Projects").unwrap().y < head.y);
        }
        assert_eq!(s.co.tried, 0);
        for pressed in [true, false] {
            let at = song + vec2(6., 6.);
            show(&mut s, vec![Event::PointerMoved(at)]);
            show(&mut s, vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
        }
        assert_eq!(std::mem::take(&mut s.co.tried), 1);
    }
    s.co_forget("not an invite");
    assert!(s.co_shared().is_empty());
}
#[test]
fn every_button_at_the_side_does_what_it_says() {
    fn place(shape: &Shape, name: &str) -> Option<Pos2> {
        match shape {
            Shape::Text(t) if t.galley.text() == name => Some(t.pos + t.galley.size() / 2.),
            Shape::Vec(all) => all.iter().find_map(|s| place(s, name)),
            _ => None,
        }
    }
    // New project and Open ask Windows for a place, so they are not pressed here.
    for (name, want) in [("Enter a friend's song", Go::Friend), ("Demo song", Go::Demo), ("Settings", Go::Settings), ("Updates", Go::Updates)] {
        let mut s = Studio::new(None);
        s.landing = true;
        // With a project in the list there is only one "Demo song" on the screen.
        s.prefs.recent = vec!["one.rustle".into()];
        // With an update at hand, nobody asks the network for one.
        s.ready = Some(("9.9.9".into(), PathBuf::new(), String::new()));
        let ctx = Context::default();
        let mut time = 0.;
        let mut show = |s: &mut Studio, events: Vec<Event>| {
            time += 0.1;
            let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 700.)));
            ctx.run(RawInput { screen_rect, time: Some(time), events, ..Default::default() }, |ctx| s.welcome(ctx))
        };
        show(&mut s, vec![]);
        let out = show(&mut s, vec![]);
        let at = out.shapes.iter().find_map(|c| place(&c.shape, name)).unwrap_or_else(|| panic!("no {name}"));
        let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        show(&mut s, vec![Event::PointerMoved(at)]);
        show(&mut s, vec![button(true)]);
        show(&mut s, vec![button(false)]);
        let got = [(s.co.open, Go::Friend), (s.demo, Go::Demo), (s.settings, Go::Settings), (s.updates, Go::Updates)];
        let got: Vec<Go> = got.into_iter().filter(|g| g.0).map(|g| g.1).collect();
        assert_eq!(got, [want], "{name}");
    }
}
#[test]
fn keys_belong_to_the_window_in_front() {
    let mut s = Studio::new(None);
    s.landing = true;
    assert!(!s.launch_busy());
    s.co.open = true;
    assert!(s.launch_busy());
}
#[test]
fn enter_on_a_button_does_not_open_the_song_as_well() {
    let file = std::env::temp_dir().join(format!("rustle-enter-{}.rustle", std::process::id()));
    fs::write(&file, "").unwrap();
    for (tabs, settings) in [(5, true), (0, false)] {
        let mut s = Studio::new(None);
        s.landing = true;
        s.prefs.recent = vec![file.clone()];
        let ctx = Context::default();
        let mut time = 0.;
        let mut show = |s: &mut Studio, key: Option<Key>| {
            time += 0.1;
            let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 700.)));
            let press = |key| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
            let events = key.map(press).into_iter().collect();
            let _ = ctx.run(RawInput { screen_rect, time: Some(time), events, ..Default::default() }, |ctx| s.welcome(ctx));
        };
        show(&mut s, None);
        for _ in 0..tabs {
            show(&mut s, Some(Key::Tab));
        }
        show(&mut s, Some(Key::Enter));
        let opened = s.opening.is_some() || s.notice.is_some();
        assert_eq!((s.settings, opened), (settings, !settings), "{tabs} tabs");
    }
    let _ = fs::remove_file(file);
}
