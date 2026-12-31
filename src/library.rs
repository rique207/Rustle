use super::*;
use crate::ui::StudioButton as _;
use egui::*;
use std::os::windows::process::CommandExt;
use std::path::Path;
use symphonia::core::{
    audio::SampleBuffer,
    codecs::{DecoderOptions, CODEC_TYPE_NULL},
    formats::FormatOptions,
    io::MediaSourceStream,
    meta::MetadataOptions,
    probe::Hint,
};
pub fn decode(path: &Path, bpm: f32, at: f32) -> Result<Track> {
    if path
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("wav"))
    {
        return wav(path, bpm, at);
    }
    let input = MediaSourceStream::new(
        Box::new(fs::File::open(path).map_err(err)?),
        Default::default(),
    );
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|x| x.to_str()) {
        hint.with_extension(ext);
    }
    let mut reader = symphonia::default::get_probe()
        .format(
            &hint,
            input,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(err)?
        .format;
    let track = reader
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or("No audio")?;
    let id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(err)?;
    let mut frames = vec![];
    let mut rate = 0;
    loop {
        let packet = match reader.next_packet() {
            Ok(x) => x,
            Err(symphonia::core::errors::Error::IoError(e))
                if e.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break
            }
            Err(e) => return Err(err(e)),
        };
        if packet.track_id() != id {
            continue;
        }
        let buf = decoder.decode(&packet).map_err(err)?;
        let spec = *buf.spec();
        rate = spec.rate;
        let channels = spec.channels.count();
        if channels == 0 || rate == 0 {
            return Err("Invalid format".into());
        }
        let mut samples = SampleBuffer::<f32>::new(buf.capacity() as u64, spec);
        samples.copy_interleaved_ref(buf);
        for x in samples.samples().chunks_exact(channels) {
            frames.push([x[0], *x.get(1).unwrap_or(&x[0])]);
        }
    }
    if frames.is_empty() || frames.iter().flatten().any(|v| !v.is_finite()) {
        return Err("Invalid audio".into());
    }
    Ok(Track::sample(
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into(),
        frames,
        rate,
        bpm,
        at,
    ))
}
#[derive(Default)]
pub struct Browser {
    online: bool,
    featured: bool,
    selected: Option<PathBuf>,
    items: Vec<Item>,
    term: String,
    next: Option<usize>,
    retry: bool,
    request: Option<Receiver<Result<Reply>>>,
    message: String,
}
#[derive(Clone, serde::Deserialize)]
struct Item {
    id: String,
    title: String,
    url: String,
    creator: Option<String>,
    license: String,
    foreign_landing_url: String,
}
impl Item {
    fn path(&self) -> PathBuf {
        home().join("Openverse").join(format!("{}.mp3", self.id))
    }
}
enum Reply {
    List(Vec<Item>, Option<usize>),
    Sound(PathBuf, String),
}
fn get(url: &str, q: Option<&str>) -> Result<Vec<u8>> {
    let mut c = std::process::Command::new(
        PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows")?).join("System32/curl.exe"),
    );
    c.creation_flags(0x08000000).args([
        "-q",
        "--proto",
        "=https",
        "-fsS",
        "--max-filesize",
        "12582912",
        "--max-time",
        "20",
    ]);
    if let Some(q) = q {
        c.args(["-G", "--data-urlencode", &format!("q={q}")]);
    }
    let out = c.arg(url).output().map_err(err)?;
    if !out.status.success() {
        return Err("Service unavailable or request limit reached".into());
    }
    Ok(out.stdout)
}
fn search(query: &str, page: usize) -> Result<Reply> {
    let b = get(
        &format!("https://api.openverse.org/v1/audio/?license=cc0&source=freesound&page_size=20&page={page}"),
        Some(query),
    )?;
    let obj: serde_json::Value = serde_json::from_slice(&b).map_err(err)?;
    let items = obj["results"]
        .as_array()
        .ok_or("Invalid response")?
        .iter()
        .filter_map(|x| serde_json::from_value::<Item>(x.clone()).ok())
        .filter(|x| {
            x.license == "cc0"
                && x.url.starts_with("https://cdn.freesound.org/previews/")
                && x.url.ends_with(".mp3")
                && x.id.len() == 36
                && x.id.bytes().all(|v| v == b'-' || v.is_ascii_hexdigit())
        })
        .collect();
    Ok(Reply::List(
        items,
        (page < obj["page_count"].as_u64().unwrap_or_default() as usize).then_some(page + 1),
    ))
}
fn preview(item: Item) -> Result<Reply> {
    let path = item.path();
    fs::create_dir_all(path.parent().unwrap()).map_err(err)?;
    if !path.exists() {
        let bytes = get(&item.url, None)?;
        fs::write(&path, bytes).map_err(err)?;
    }
    Ok(Reply::Sound(path, item.title))
}
impl Browser {
    fn run(&mut self, job: impl FnOnce() -> Result<Reply> + Send + 'static) {
        if self.request.is_some() {
            return;
        }
        let (tx, rx) = channel();
        self.request = Some(rx);
        self.message.clear();
        std::thread::spawn(move || {
            let _ = tx.send(job());
        });
    }
}
fn row(ui: &mut Ui, path: &Path, title: &str, selected: bool, ac: Color32) -> Response {
    let (r, res) = ui.allocate_exact_size(
        vec2(ui.available_width().max(40.), 34.),
        Sense::click_and_drag(),
    );
    if ui.is_rect_visible(r) {
        let p = ui.painter_at(r);
        p.rect_filled(
            r,
            4,
            if selected {
                ac.gamma_multiply(0.23)
            } else if res.hovered() {
                ui.visuals().widgets.hovered.weak_bg_fill
            } else {
                ui.visuals().extreme_bg_color
            },
        );
        let icon = if path.is_dir() {
            egui_phosphor::regular::FOLDER
        } else {
            egui_phosphor::regular::WAVEFORM
        };
        p.text(
            r.left_center() + vec2(9., 0.),
            Align2::LEFT_CENTER,
            icon,
            FontId::proportional(17.),
            ac,
        );
        p.text(
            r.left_center() + vec2(34., 0.),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(13.),
            ui.visuals().text_color(),
        );
    }
    if path.is_file() {
        res.dnd_set_drag_payload(path.to_owned());
        if res.dragged() {
            if let Some(pos) = ui.input(|s| s.pointer.interact_pos()) {
                let p = ui
                    .ctx()
                    .layer_painter(LayerId::new(Order::Tooltip, Id::new("sample-drag")));
                let r = Rect::from_min_size(pos + vec2(14., 12.), vec2(174., 32.));
                p.rect_filled(r, 5, ac);
                p.text(
                    r.left_center() + vec2(8., 0.),
                    Align2::LEFT_CENTER,
                    title.chars().take(23).collect::<String>(),
                    FontId::proportional(13.),
                    Color32::BLACK,
                );
            }
        }
    }
    res.on_hover_cursor(CursorIcon::Grab).on_hover_text(title)
}
impl Studio {
    pub fn library(&mut self, ui: &mut Ui) {
        let ac = self.accent();
        self.grip(ui, 0, "Browser");
        ui.add_space(5.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.;
            for (key, title) in ["Folders", "Online"].into_iter().enumerate() {
                let selected = (key == 1) == self.browser.online;
                let b = ui.add(
                    Button::new(RichText::new(title).color(if selected {
                        ac
                    } else {
                        ui::sub(ui)
                    }))
                    .frame(false)
                    .min_size(vec2(54., 27.)),
                );
                if selected {
                    ui.painter()
                        .hline(b.rect.x_range(), b.rect.bottom(), (2., ac));
                }
                if b.clicked() {
                    if self.browser.online != (key == 1) {
                        self.query.clear();
                    }
                    self.browser.online = key == 1;
                }
            }
            if !self.browser.online && ui.key_button("+").on_hover_text("Pin folder").clicked() {
                if let Some(p) = FileDialog::new().pick_folder() {
                    if !self.prefs.roots.contains(&p) {
                        self.prefs.roots.push(p.clone());
                    }
                    self.import(p, 0.);
                    self.persist();
                }
            }
        });

        let input = ui.add(
            TextEdit::singleline(&mut self.query)
                .desired_width(f32::INFINITY)
                .margin(vec2(9., 7.))
                .hint_text("Search sounds…"),
        );
        if self.browser.online {
            if self.browser.term.is_empty() && self.browser.request.is_none() {
                let terms = [
                    "rain",
                    "impact",
                    "whoosh",
                    "ambient wind",
                    "footsteps",
                    "ocean waves",
                ];
                let seed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs() as usize;
                let query = terms[seed % terms.len()].to_owned();
                self.browser.term = query.clone();
                self.browser.featured = true;
                self.browser.run(move || search(&query, 1));
            }
            if self.browser.featured {
                ui.strong("For you");
            }
            if let Some(rx) = self.browser.request.take() {
                match rx.try_recv() {
                    Ok(Ok(Reply::List(v, next))) => {
                        self.browser.next = next;
                        self.browser.retry = false;
                        for item in v {
                            if !self.browser.items.iter().any(|i| i.id == item.id) {
                                self.browser.items.push(item);
                            }
                        }
                        self.browser.message = format!("{} CC0 previews", self.browser.items.len());
                    }
                    Ok(Ok(Reply::Sound(path, title))) => {
                        self.browser.selected = Some(path.clone());
                        match decode(&path, self.p.bpm, 0.) {
                            Ok(mut t) => {
                                t.name = title;
                                self.audition(t)
                            }
                            Err(e) => self.browser.message = e,
                        }
                    }
                    Ok(Err(e)) => {
                        self.browser.retry = true;
                        self.browser.message = e;
                    }
                    Err(TryRecvError::Empty) => self.browser.request = Some(rx),
                    _ => self.browser.message = "Search interrupted".into(),
                }
            }
            if (ui.key_button("Search Openverse").clicked()
                || input.lost_focus() && ui.input(|s| s.key_pressed(Key::Enter)))
                && !self.query.trim().is_empty()
            {
                let q = self.query.clone();
                // Dropping the previous receiver prevents late suggestions replacing a search.
                self.browser.request = None;
                self.browser.featured = false;
                self.browser.items.clear();
                self.browser.term = q.clone();
                self.browser.next = Some(1);
                self.browser.run(move || search(&q, 1));
            }
            ui.horizontal(|ui| {
                if ui
                    .key_button("Link downloaded sounds…")
                    .on_hover_text("Choose your local Splice or Pixabay folder")
                    .clicked()
                {
                    if let Some(dir) = FileDialog::new().pick_folder() {
                        if !self.prefs.roots.contains(&dir) {
                            self.prefs.roots.push(dir.clone());
                        }
                        self.browser.online = false;
                        self.query.clear();
                        self.import(dir, 0.);
                        self.persist();
                    }
                }
            });

            if self.browser.request.is_some() {
                ui.spinner();
            }
            if !self.browser.message.ends_with("CC0 previews") {
                ui.small(&self.browser.message);
            }
            ScrollArea::vertical().id_salt("online").show(ui, |ui| {
                let mut play = None;
                for item in &self.browser.items {
                    let p = item.path();
                    let r = row(
                        ui,
                        &p,
                        &item.title,
                        self.browser.selected.as_ref() == Some(&p),
                        ac,
                    );
                    if r.clicked() {
                        play = Some(item.clone());
                        continue;
                    }
                    r.context_menu(|ui| {
                        ui.label(format!(
                            "{}  ·  CC0",
                            item.creator.as_deref().unwrap_or("Freesound")
                        ));
                        if item
                            .foreign_landing_url
                            .starts_with("https://freesound.org/")
                        {
                            ui.hyperlink_to("Source on Freesound", &item.foreign_landing_url);
                        }
                    });
                }
                if let Some(item) = play {
                    self.browser.run(move || preview(item));
                }
                if let Some(page) = self.browser.next {
                    if self.browser.request.is_none() {
                        let more = ui.key_button("Load more");
                        if more.clicked() || (!self.browser.retry && ui.is_rect_visible(more.rect))
                        {
                            let q = self.browser.term.clone();
                            self.browser.run(move || search(&q, page));
                        }
                    }
                }
            });
            return;
        }
        ui.separator();
        let mut open = None;
        let mut remove = None;
        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()) {
            if ui.key_button("Project samples").clicked() {
                open = Some(dir.join("Samples"));
            }
        }
        ScrollArea::vertical()
            .id_salt("roots")
            .max_height(122.)
            .show(ui, |ui| {
                for (j, p) in self.prefs.roots.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui
                            .add_sized(
                                [ui.available_width() - 32., 24.],
                                Button::new(p.file_name().unwrap_or_default().to_string_lossy())
                                    .truncate(),
                            )
                            .on_hover_text(p.display().to_string())
                            .clicked()
                        {
                            open = Some(p.clone());
                        }
                        if ui
                            .small_button("×")
                            .on_hover_text("Unpin without deleting files")
                            .clicked()
                        {
                            remove = Some(j);
                        }
                    });
                }
            });
        if let Some(j) = remove {
            let p = self.prefs.roots.remove(j);
            if self.prefs.folder.starts_with(p) {
                self.prefs.folder = PathBuf::new();
                self.files.clear();
            }
            self.persist();
        }
        if let Some(x) = open {
            self.import(x, 0.);
            self.query.clear();
            self.persist();
        }
        if !self.prefs.folder.as_os_str().is_empty() {
            ui.horizontal(|ui| {
                if ui.small_button("↑").clicked() {
                    if let Some(p) = self.prefs.folder.parent() {
                        self.import(p.to_owned(), 0.);
                    }
                }
                if ui.key_button("Import…").clicked() {
                    self.browse();
                }
                if ui.small_button("↻").clicked() {
                    self.refresh();
                }
            });
            ui.add(Label::new(self.prefs.folder.display().to_string()).truncate());
        }
        if self.files.is_empty() {
            ui.add_space(12.);
            let w = ui.available_width();
            if ui
                .add_sized([w, 33.], Button::new("+   Add sample folder"))
                .clicked()
            {
                if let Some(dir) = FileDialog::new().pick_folder() {
                    if !self.prefs.roots.contains(&dir) {
                        self.prefs.roots.push(dir.clone());
                    }
                    self.import(dir, 0.);
                    self.persist();
                }
            }
            if ui
                .add_sized([w, 30.], Button::new("Import audio…").frame(false))
                .clicked()
            {
                self.browse();
            }
        }
        let mut action = None;
        let filter = self.query.to_lowercase();
        let found = if filter.is_empty() {
            None
        } else {
            Some(
                self.files
                    .iter()
                    .filter(|x| {
                        x.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_lowercase()
                            .contains(&filter)
                    })
                    .collect::<Vec<_>>(),
            )
        };
        let count = found.as_ref().map_or(self.files.len(), Vec::len);
        ScrollArea::vertical()
            .id_salt("local")
            .show_rows(ui, 34., count, |ui, range| {
                for j in range {
                    let x = if let Some(paths) = &found {
                        paths[j]
                    } else {
                        &self.files[j]
                    };
                    let n = x.file_name().unwrap_or_default().to_string_lossy();
                    let r = ui
                        .push_id(j, |ui| {
                            row(ui, x, &n, self.browser.selected.as_ref() == Some(x), ac)
                        })
                        .inner;
                    if r.clicked() || r.double_clicked() {
                        action = Some((x.clone(), r.double_clicked()));
                    }
                }
            });
        if let Some((x, double)) = action {
            self.browser.selected = Some(x.clone());
            if !double
                && x.extension().is_some_and(|s| {
                    matches!(
                        s.to_string_lossy().to_lowercase().as_str(),
                        "wav" | "mp3" | "flac" | "ogg"
                    )
                })
            {
                match decode(&x, self.p.bpm, 0.) {
                    Ok(t) => self.audition(t),
                    Err(e) => self.notice = Some(e),
                }
            } else {
                self.import(x, self.head)
            }
        }
    }
}

#[test]
#[ignore = "Live metadata only"]
fn openverse_search() {
    let Reply::List(rows, next) = search("rain", 1).unwrap() else {
        panic!()
    };
    assert!(!rows.is_empty());
    let Reply::List(other, _) = search("rain", next.unwrap()).unwrap() else {
        panic!()
    };
    assert!(other.iter().any(|a| !rows.iter().any(|b| a.id == b.id)));
}
