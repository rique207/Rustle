use super::*;
use crate::online::{self, Item};
use crate::project::Frame;
use crate::ui::StudioButton as _;
use egui::*;
use std::os::windows::process::CommandExt;
use std::path::Path;
use symphonia::core::{
    audio::SampleBuffer,
    codecs::{DecoderOptions, CODEC_TYPE_NULL},
    formats::FormatOptions,
    io::{MediaSource, MediaSourceStream},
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
    let path = &online::wait(path);
    let input = Box::new(fs::File::open(path).map_err(err)?);
    let (frames, rate) = read(input, path.extension().and_then(|x| x.to_str()), false)?;
    let name = online::title(path)
        .unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into());
    Ok(Track::sample(name, frames, rate, bpm, at))
}
// An MP3 in memory. One that is still arriving ends where its data ends.
pub fn decode_bytes(data: Vec<u8>, early: bool) -> Result<(Vec<Frame>, u32)> {
    read(Box::new(std::io::Cursor::new(data)), Some("mp3"), early)
}
fn read(input: Box<dyn MediaSource>, ext: Option<&str>, early: bool) -> Result<(Vec<Frame>, u32)> {
    let input = MediaSourceStream::new(input, Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = ext {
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
            Err(_) if early && !frames.is_empty() => break,
            Err(e) => return Err(err(e)),
        };
        if packet.track_id() != id {
            continue;
        }
        let buf = match decoder.decode(&packet) {
            Ok(b) => b,
            Err(_) if early && !frames.is_empty() => break,
            Err(e) => return Err(err(e)),
        };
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
    Ok((frames, rate))
}
#[derive(Default)]
pub struct Browser {
    online: bool,
    featured: bool,
    pub selected: Option<PathBuf>,
    pub loader: online::Loader,
    items: Vec<Item>,
    term: String,
    next: Option<usize>,
    retry: bool,
    request: Option<Receiver<Result<Reply>>>,
    pub message: String,
    // File type filter: all, audio, MIDI or projects.
    show: usize,
}
enum Reply {
    List(Vec<Item>, Option<usize>),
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
        .filter(Item::good)
        .collect();
    Ok(Reply::List(
        items,
        (page < obj["page_count"].as_u64().unwrap_or_default() as usize).then_some(page + 1),
    ))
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
        vec2(ui.available_width().max(40.), 24.),
        Sense::click_and_drag(),
    );
    if ui.is_rect_visible(r) {
        let p = ui.painter_at(r);
        p.rect_filled(
            r,
            0,
            if selected {
                ui::lit(ui)
            } else if res.hovered() {
                ui::lit(ui).gamma_multiply(0.5)
            } else {
                Color32::TRANSPARENT
            },
        );
        let icon = match kind(path) {
            1 => egui_phosphor::regular::WAVEFORM,
            2 => egui_phosphor::regular::MUSIC_NOTES,
            3 => egui_phosphor::regular::FILE_AUDIO,
            4 => egui_phosphor::regular::SLIDERS_HORIZONTAL,
            _ => egui_phosphor::regular::FOLDER,
        };
        p.text(
            r.left_center() + vec2(9., 0.),
            Align2::LEFT_CENTER,
            icon,
            FontId::proportional(15.),
            if selected { ac } else { ui::sub(ui) },
        );
        p.text(
            r.left_center() + vec2(32., 0.),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(13.),
            ui.visuals().text_color(),
        );
    }
    if kind(path) != 0 {
        res.dnd_set_drag_payload(path.to_owned());
        if res.dragged() {
            if let Some(pos) = ui.input(|s| s.pointer.interact_pos()) {
                let p = ui
                    .ctx()
                    .layer_painter(LayerId::new(Order::Tooltip, Id::new("sample-drag")));
                let r = Rect::from_min_size(pos + vec2(14., 12.), vec2(174., 32.));
                p.rect_filled(r, 8, ac);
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
    res.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(title)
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
                        ui.visuals().text_color()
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
        });

        let input = ui.add(
            TextEdit::singleline(&mut self.query)
                .desired_width(f32::INFINITY)
                .margin(vec2(9., 7.))
                .hint_text("Search"),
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
                std::thread::spawn(online::tidy);
                self.browser.items = online::remembered();
                let here = self.browser.items.clone();
                self.browser.loader.ahead(&here);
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
                        self.browser.loader.ahead(&v);
                        if self.browser.featured {
                            let last = v.clone();
                            std::thread::spawn(move || online::remember(&last));
                        }
                        for item in v {
                            if !self.browser.items.iter().any(|i| i.id == item.id) {
                                self.browser.items.push(item);
                            }
                        }
                        self.browser.message = format!("{} CC0 previews", self.browser.items.len());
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
                // The old list no longer takes the connection.
                self.browser.loader.stop();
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
                    self.add_folder();
                }
            });

            if self.browser.request.is_some() && self.browser.items.is_empty() {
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
                    self.browser.message.clear();
                    self.browser.selected = Some(item.path());
                    self.browser.loader.play(item);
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
        self.folders(ui, ac);
    }
    fn add_folder(&mut self) {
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
    fn folders(&mut self, ui: &mut Ui, ac: Color32) {
        use egui_phosphor::regular as icon;
        let mut open = None;
        let mut remove = None;
        ui.add_space(4.);
        ui.horizontal(|ui| {
            ui::txt(ui, "PLACES");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .small_button(icon::PLUS)
                    .on_hover_text("Add a sample folder")
                    .clicked()
                {
                    self.add_folder();
                }
            });
        });
        // The deepest pinned folder that holds the current one is the active place.
        let folder = self.prefs.folder.clone();
        let project = self
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.join("Samples"))
            .filter(|p| p.is_dir());
        let mut places: Vec<(Option<usize>, PathBuf, String)> = project
            .iter()
            .map(|p| (None, p.clone(), "Project samples".into()))
            .collect();
        for (j, p) in self.prefs.roots.iter().enumerate() {
            let name = p.file_name().unwrap_or(p.as_os_str());
            places.push((Some(j), p.clone(), name.to_string_lossy().into()));
        }
        let active = places
            .iter()
            .filter(|p| !folder.as_os_str().is_empty() && folder.starts_with(&p.1))
            .max_by_key(|p| p.1.components().count())
            .map(|p| p.1.clone());
        ScrollArea::vertical()
            .id_salt("roots")
            .max_height(134.)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                for (j, path, name) in &places {
                    let on = active.as_ref() == Some(path);
                    let (r, b) = ui
                        .allocate_exact_size(vec2(ui.available_width(), 26.), Sense::click());
                    let p = ui.painter_at(r);
                    if on || b.hovered() {
                        p.rect_filled(r, 8, ac.gamma_multiply(if on { 0.18 } else { 0.07 }));
                    }
                    p.text(
                        r.left_center() + vec2(8., 0.),
                        Align2::LEFT_CENTER,
                        if j.is_none() { icon::FOLDER_STAR } else { icon::FOLDER },
                        FontId::proportional(16.),
                        ac,
                    );
                    p.text(
                        r.left_center() + vec2(31., 0.),
                        Align2::LEFT_CENTER,
                        name,
                        FontId::proportional(13.),
                        ui.visuals().text_color(),
                    );
                    if b.clicked() {
                        open = Some(path.clone());
                    }
                    b.context_menu(|ui| {
                        if ui.key_button("Show in Explorer").clicked() {
                            reveal(path);
                            ui.close_menu();
                        }
                        if j.is_some() && ui.key_button("Remove from Places").clicked() {
                            remove = *j;
                            ui.close_menu();
                        }
                    });
                    b.on_hover_text(path.display().to_string());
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
        if places.is_empty() && folder.as_os_str().is_empty() {
            ui.add_space(12.);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(icon::FOLDER_PLUS).size(28.).color(ac));
                ui.label("Your samples, one click away");
                ui.add_space(4.);
                if ui.key_button("Add sample folder").clicked() {
                    self.add_folder();
                }
                if ui.key_button("Import one file…").clicked() {
                    self.browse();
                }
            });
            return;
        }
        ui.separator();

        if !folder.as_os_str().is_empty() {
            // Path from the active place down to here. Every part is a link.
            let base = active.clone().unwrap_or_else(|| folder.clone());
            let mut trail = vec![base.clone()];
            if let Ok(rest) = folder.strip_prefix(&base) {
                for part in rest.components() {
                    trail.push(trail.last().unwrap().join(part));
                }
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.;
                if ui
                    .small_button(icon::ARROW_UP)
                    .on_hover_text("Up one folder")
                    .clicked()
                {
                    open = folder.parent().map(Path::to_owned);
                }
                if ui
                    .small_button(icon::ARROW_CLOCKWISE)
                    .on_hover_text("Refresh")
                    .clicked()
                {
                    self.refresh();
                }
                // Keep the end of a deep path visible.
                let skip = trail.len().saturating_sub(2);
                if skip > 0 {
                    ui.weak("…");
                }
                for (k, path) in trail.iter().enumerate().skip(skip) {
                    if k > skip {
                        ui.weak(icon::CARET_RIGHT);
                    }
                    let name = path.file_name().unwrap_or(path.as_os_str());
                    let text = RichText::new(name.to_string_lossy()).size(13.);
                    let last = k + 1 == trail.len();
                    let link = ui
                        .add(
                            Label::new(if last { text.strong() } else { text })
                                .truncate()
                                .sense(Sense::click()),
                        )
                        .on_hover_text(path.display().to_string());
                    if !last && link.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        open = Some(path.clone());
                    }
                }
            });
        }
        if let Some(x) = open {
            self.import(x, 0.);
            self.query.clear();
            self.persist();
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 1.;
            ui.spacing_mut().button_padding.x = 6.;
            for (k, name) in ["All", "Audio", "MIDI", "Projects", "Presets"].iter().enumerate() {
                ui.choice(&mut self.browser.show, k, *name);
            }
        });
        let filter = self.query.to_lowercase();
        let show = self.browser.show;
        let found: Vec<usize> = self
            .files
            .iter()
            .enumerate()
            .filter(|(_, x)| {
                (show == 0 || kind(x) == 0 || kind(x) == show)
                    && (filter.is_empty()
                        || x.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_lowercase()
                            .contains(&filter))
            })
            .map(|(j, _)| j)
            .collect();
        if found.is_empty() {
            ui.add_space(10.);
            ui.vertical_centered(|ui| {
                ui.weak(if filter.is_empty() {
                    "Nothing to show in this folder"
                } else {
                    "No match in this folder"
                })
            });
        }
        let mut action = None;
        let mut sampler = None;
        ScrollArea::vertical().id_salt("local").show_rows(
            ui,
            30.,
            found.len(),
            |ui, range| {
                for j in range {
                    let x = &self.files[found[j]];
                    let n = if kind(x) == 0 {
                        x.file_name()
                    } else {
                        x.file_stem()
                    }
                    .unwrap_or_default()
                    .to_string_lossy();
                    let r = ui
                        .push_id(j, |ui| {
                            row(ui, x, &n, self.browser.selected.as_ref() == Some(x), ac)
                        })
                        .inner;
                    if r.clicked() || r.double_clicked() {
                        action = Some((x.clone(), r.double_clicked()));
                    }
                    r.context_menu(|ui| {
                        if kind(x) == 1 && ui.key_button("Add to Channel Rack").clicked() {
                            sampler = Some(x.clone());
                            ui.close_menu();
                        }
                        if matches!(kind(x), 1 | 2)
                            && ui.key_button("Add to Playlist at the playhead").clicked()
                        {
                            action = Some((x.clone(), true));
                            ui.close_menu();
                        }
                        if ui.key_button("Show in Explorer").clicked() {
                            reveal(x);
                            ui.close_menu();
                        }
                    });
                }
            },
        );
        if let Some(path) = sampler {
            self.expanded = false;
            self.add_sampler(&path);
        }
        if let Some((x, double)) = action {
            self.browser.selected = Some(x.clone());
            if !double && kind(&x) == 1 {
                match decode(&x, self.p.bpm, 0.) {
                    Ok(t) => self.audition(t),
                    Err(e) => self.notice = Some(e),
                }
            } else if double || kind(&x) == 0 {
                self.import(x, self.head)
            }
        }
    }
}
// Folder, audio, MIDI, project or track preset. The numbers match the filter buttons.
fn kind(path: &Path) -> usize {
    match path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
        .as_str()
    {
        "wav" | "mp3" | "flac" | "ogg" => 1,
        "mid" | "midi" => 2,
        "rustle" | "flp" => 3,
        "rst" => 4,
        _ => 0,
    }
}
pub fn reveal(path: &Path) {
    let mut c = std::process::Command::new("explorer.exe");
    if path.is_dir() {
        c.arg(path);
    } else {
        c.raw_arg(format!("/select,\"{}\"", path.display()));
    }
    let _ = c.spawn();
}

#[cfg(test)]
pub fn found(word: &str) -> Vec<Item> {
    match search(word, 1).unwrap() {
        Reply::List(rows, _) => rows,
    }
}
#[test]
#[ignore = "Live metadata only"]
fn openverse_search() {
    let Reply::List(rows, next) = search("rain", 1).unwrap();
    assert!(!rows.is_empty());
    let Reply::List(other, _) = search("rain", next.unwrap()).unwrap();
    assert!(other.iter().any(|a| !rows.iter().any(|b| a.id == b.id)));
}
