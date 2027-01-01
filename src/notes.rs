// Project notes: pages made of blocks, saved next to the project as a Markdown text file.
use super::*;
use crate::co::{doc::{json, read}, files::{NOTE, NOTES}};
use crate::ui::{rgb, sub, txt, StudioButton as _};
use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::*;
use egui_phosphor::regular as icon;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Text,
    Title(u8),
    Bullet,
    Number,
    Todo(bool),
    Quote,
    Divider,
}
use Kind::*;
const KINDS: [(Kind, &str, &str, &str); 9] = [
    (Text, "Text", icon::TEXT_T, ""),
    (Title(1), "Heading 1", icon::TEXT_H_ONE, "#"),
    (Title(2), "Heading 2", icon::TEXT_H_TWO, "##"),
    (Title(3), "Heading 3", icon::TEXT_H_THREE, "###"),
    (Bullet, "Bulleted list", icon::LIST_BULLETS, "-"),
    (Number, "Numbered list", icon::LIST_NUMBERS, "1."),
    (Todo(false), "To-do", icon::CHECK_SQUARE, "[]"),
    (Quote, "Quote", icon::QUOTES, ">"),
    (Divider, "Divider", icon::MINUS, "---"),
];
impl Kind {
    fn list(self) -> bool {
        matches!(self, Bullet | Number | Todo(_))
    }
    fn size(self) -> f32 {
        match self {
            Title(1) => 24.,
            Title(2) => 19.,
            Title(_) => 16.,
            _ => 14.,
        }
    }
}
#[derive(Clone, PartialEq, Debug)]
struct Block {
    id: u64,
    kind: Kind,
    indent: u8,
    text: String,
}
#[derive(Clone, PartialEq, Debug)]
struct Page {
    title: String,
    blocks: Vec<Block>,
}
pub struct Book {
    pages: Vec<Page>,
    page: usize,
    next: u64,
    // Block to edit next, and where its cursor goes.
    focus: Option<(u64, usize)>,
    // Choice in the "/" menu, and a block whose menu was closed with Escape.
    choice: usize,
    quiet: Option<u64>,
    // Structure changes that Ctrl Z takes back. Typing is undone by the text field itself.
    undo: Vec<(Vec<Page>, usize)>,
    pub changed: Option<Instant>,
}
impl Default for Book {
    fn default() -> Self {
        Self::parse("")
    }
}
// What a line of Markdown means, and how many bytes the marker takes.
fn marker(line: &str) -> (Kind, usize) {
    for (mark, kind) in [
        ("# ", Title(1)),
        ("## ", Title(2)),
        ("### ", Title(3)),
        ("- [ ] ", Todo(false)),
        ("- [x] ", Todo(true)),
        ("- [X] ", Todo(true)),
        ("[ ] ", Todo(false)),
        ("[] ", Todo(false)),
        ("[x] ", Todo(true)),
        ("- ", Bullet),
        ("* ", Bullet),
        ("> ", Quote),
    ] {
        if line.starts_with(mark) {
            return (kind, mark.len());
        }
    }
    if line.trim_end() == "---" {
        return (Divider, line.len());
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=3).contains(&digits) && line[digits..].starts_with(". ") {
        return (Number, digits + 2);
    }
    (Text, 0)
}
fn read_line(line: &str) -> (Kind, u8, String) {
    let body = line.trim_start_matches(' ');
    let (kind, skip) = marker(body);
    if kind.list() {
        let indent = ((line.len() - body.len()) / 2).min(4) as u8;
        return (kind, indent, body[skip..].to_owned());
    }
    let (kind, skip) = marker(line);
    if kind != Text {
        return (kind, 0, line[skip..].to_owned());
    }
    // A backslash keeps ordinary text that looks like a marker.
    let text = line
        .strip_prefix('\\')
        .filter(|rest| needs_escape(rest))
        .unwrap_or(line);
    (Text, 0, text.to_owned())
}
fn needs_escape(text: &str) -> bool {
    text.starts_with('\\')
        || text.starts_with("<!-- page:")
        || marker(text).0 != Text
        || marker(text.trim_start_matches(' ')).0.list()
}
impl Book {
    pub fn parse(source: &str) -> Self {
        let mut book = Self {
            pages: vec![],
            page: 0,
            // Friends write in the same notes, each with numbers of their own.
            next: crate::co::doc::fresh() >> 12,
            focus: None,
            choice: 0,
            quiet: None,
            undo: vec![],
            changed: None,
        };
        for line in source.lines() {
            if let Some(title) = line
                .strip_prefix("<!-- page: ")
                .and_then(|l| l.strip_suffix(" -->"))
            {
                book.pages.push(Page {
                    title: title.to_owned(),
                    blocks: vec![],
                });
                continue;
            }
            if book.pages.is_empty() {
                book.pages.push(Page {
                    title: "Notes".into(),
                    blocks: vec![],
                });
            }
            let (kind, indent, text) = read_line(line);
            let block = book.block(kind, indent, text);
            book.pages.last_mut().unwrap().blocks.push(block);
        }
        if book.pages.is_empty() {
            book.pages.push(Page {
                title: "Notes".into(),
                blocks: vec![],
            });
        }
        for i in 0..book.pages.len() {
            if book.pages[i].blocks.is_empty() {
                let block = book.block(Text, 0, String::new());
                book.pages[i].blocks.push(block);
            }
        }
        book
    }
    pub fn text(&self) -> String {
        if self.is_empty() {
            return String::new();
        }
        let mut out = String::new();
        for page in &self.pages {
            let title = page.title.replace("-->", "").replace(['\n', '\r'], " ");
            out += &format!("<!-- page: {} -->\n", title.trim());
            for (j, b) in page.blocks.iter().enumerate() {
                out += &"  ".repeat(b.indent as usize);
                match b.kind {
                    Text if needs_escape(&b.text) => out += "\\",
                    Text => {}
                    Title(n) => out += &format!("{} ", "#".repeat(n as usize)),
                    Bullet => out += "- ",
                    Number => out += &format!("{}. ", number(&page.blocks, j)),
                    Todo(done) => out += if done { "- [x] " } else { "- [ ] " },
                    Quote => out += "> ",
                    Divider => out += "---",
                }
                out += &b.text;
                out.push('\n');
            }
        }
        out
    }
    // For friends: the pages with the numbers of their blocks, and each block by itself.
    pub fn share(&self) -> Vec<(String, Vec<u8>)> {
        let pages: Vec<(&str, Vec<u64>)> = self.pages.iter().map(|p| (&p.title[..], p.blocks.iter().map(|b| b.id).collect())).collect();
        let mut out = vec![(NOTES.to_owned(), json(&pages))];
        for b in self.pages.iter().flat_map(|p| &p.blocks) {
            let kind = match b.kind {
                Text => 0,
                Title(n) => n.clamp(1, 3),
                Bullet => 4,
                Number => 5,
                Todo(done) => 6 + done as u8,
                Quote => 8,
                Divider => 9,
            };
            out.push((format!("{NOTE}{}", b.id), json(&(kind, b.indent, &b.text))));
        }
        out
    }
    // The notes as they are for everybody. False when nothing is new.
    pub fn take<'a>(&mut self, get: &dyn Fn(&str) -> Option<&'a [u8]>, mut all: std::collections::BTreeSet<u64>) -> bool {
        let Some(list) = get(NOTES).and_then(|v| read::<Vec<(String, Vec<u64>)>>(v)) else { return false };
        let block = |id: u64| {
            let (kind, indent, text) = read::<(u8, u8, String)>(get(&format!("{NOTE}{id}"))?)?;
            let kind = match kind {
                n @ 1..=3 => Title(n),
                4 => Bullet,
                5 => Number,
                6 | 7 => Todo(kind == 7),
                8 => Quote,
                9 => Divider,
                _ => Text,
            };
            Some(Block { id, kind, indent: indent.min(4), text })
        };
        let mut pages: Vec<Page> = list
            .into_iter()
            .map(|(title, ids)| Page { title, blocks: ids.into_iter().filter(|id| all.remove(id)).filter_map(block).collect() })
            .collect();
        // Written by two people at once, so the list of one of them does not know these.
        if let Some(p) = pages.last_mut() {
            p.blocks.extend(all.into_iter().filter_map(block));
        }
        for p in pages.iter_mut().filter(|p| p.blocks.is_empty()) {
            p.blocks.push(self.block(Text, 0, String::new()));
        }
        if pages.is_empty() || pages == self.pages {
            return false;
        }
        self.page = self.page.min(pages.len() - 1);
        self.pages = pages;
        // A step back would take away what the others wrote.
        self.undo.clear();
        true
    }
    pub fn is_empty(&self) -> bool {
        self.pages.len() == 1
            && self.pages[0].title == "Notes"
            && self.pages[0]
                .blocks
                .iter()
                .all(|b| b.kind == Text && b.text.is_empty())
    }
    fn block(&mut self, kind: Kind, indent: u8, text: String) -> Block {
        self.next += 1;
        Block {
            id: self.next,
            kind,
            indent,
            text,
        }
    }
    #[cfg(test)]
    pub fn add(&mut self, line: &str) {
        let (kind, indent, text) = read_line(line);
        let b = self.block(kind, indent, text);
        self.blocks().push(b);
        self.touch();
    }
    fn blocks(&mut self) -> &mut Vec<Block> {
        &mut self.pages[self.page].blocks
    }
    fn touch(&mut self) {
        self.changed = Some(Instant::now());
    }
    fn remember(&mut self) {
        self.undo.push((self.pages.clone(), self.page));
        if self.undo.len() > 60 {
            self.undo.remove(0);
        }
    }
    fn take_back(&mut self) -> bool {
        let Some((pages, page)) = self.undo.pop() else {
            return false;
        };
        self.pages = pages;
        self.page = page;
        self.touch();
        true
    }
    // Turn line breaks in a block into blocks. One comes from Enter, more from a paste.
    fn split(&mut self, j: usize) {
        let text = self.blocks()[j].text.replace('\r', "");
        if !text.contains('\n') {
            return;
        }
        let Block { kind, indent, .. } = self.blocks()[j];
        let lines: Vec<&str> = text.split('\n').collect();
        if lines.len() == 2 {
            if kind.list() && lines.iter().all(|l| l.is_empty()) {
                // Enter on an empty item leaves the list.
                let b = &mut self.blocks()[j];
                b.text.clear();
                if indent > 0 {
                    b.indent -= 1;
                } else {
                    b.kind = Text;
                }
                self.focus = Some((self.pages[self.page].blocks[j].id, 0));
                return;
            }
            let (next, depth) = match kind {
                Todo(_) => (Todo(false), indent),
                Bullet | Number => (kind, indent),
                _ => (Text, 0),
            };
            // Enter before a heading or quote moves it down instead of turning it into text.
            let (first, second) = if lines[0].is_empty() && !lines[1].is_empty() {
                (next, kind)
            } else {
                (kind, next)
            };
            let new = self.block(second, depth, lines[1].to_owned());
            self.focus = Some((new.id, 0));
            let b = &mut self.blocks()[j];
            b.text = lines[0].to_owned();
            b.kind = first;
            self.blocks().insert(j + 1, new);
            return;
        }
        let mut at = j;
        for (k, line) in lines.iter().enumerate() {
            if k == 0 {
                let (new, depth, body) = read_line(line);
                let b = &mut self.blocks()[j];
                if b.kind == Text && new != Text {
                    (b.kind, b.indent, b.text) = (new, depth, body);
                } else {
                    b.text = line.to_string();
                }
                continue;
            }
            if k + 1 == lines.len() && line.is_empty() {
                break;
            }
            let (new, depth, body) = read_line(line);
            let block = self.block(new, depth, body);
            at += 1;
            self.blocks().insert(at, block);
        }
        let last = &self.pages[self.page].blocks[at];
        self.focus = Some((last.id, last.text.chars().count()));
    }
    // Backspace at the start of a block.
    fn back(&mut self, j: usize) {
        let b = &mut self.blocks()[j];
        let id = b.id;
        if b.indent > 0 {
            b.indent -= 1;
        } else if b.kind != Text {
            b.kind = Text;
        } else if j > 0 {
            let text = self.blocks()[j].text.clone();
            let above = &mut self.blocks()[j - 1];
            if above.kind == Divider {
                self.blocks().remove(j - 1);
                self.focus = Some((id, 0));
            } else {
                let end = above.text.chars().count();
                let to = above.id;
                above.text += &text;
                self.blocks().remove(j);
                self.focus = Some((to, end));
            }
            return;
        }
        self.focus = Some((id, 0));
    }
    fn turn(&mut self, j: usize, kind: Kind) {
        let b = &mut self.blocks()[j];
        let id = b.id;
        b.kind = kind;
        if !kind.list() {
            b.indent = 0;
        }
        let end = b.text.chars().count();
        self.focus = Some((id, end));
        if kind == Divider {
            self.blocks()[j].text.clear();
            if j + 1 == self.blocks().len() {
                let next = self.block(Text, 0, String::new());
                self.blocks().push(next);
            }
            self.focus = Some((self.pages[self.page].blocks[j + 1].id, 0));
        }
    }
    fn shift(&mut self, j: usize, up: bool) {
        let to = if up { j.wrapping_sub(1) } else { j + 1 };
        if to < self.blocks().len() {
            self.remember();
            self.blocks().swap(j, to);
            self.touch();
        }
    }
    fn delete(&mut self, j: usize) {
        self.remember();
        self.blocks().remove(j);
        if self.blocks().is_empty() {
            let b = self.block(Text, 0, String::new());
            self.blocks().push(b);
        }
        self.touch();
    }
    fn add_page(&mut self, title: &str, source: &str) {
        self.remember();
        let mut blocks = vec![];
        for line in source.lines() {
            let (kind, indent, text) = read_line(line);
            blocks.push(self.block(kind, indent, text));
        }
        if blocks.is_empty() {
            blocks.push(self.block(Text, 0, String::new()));
        }
        self.focus = Some((blocks[0].id, blocks[0].text.chars().count()));
        self.pages.push(Page {
            title: title.into(),
            blocks,
        });
        self.page = self.pages.len() - 1;
        self.touch();
    }
    fn progress(&self, i: usize) -> Option<(usize, usize)> {
        let all: Vec<bool> = self.pages[i]
            .blocks
            .iter()
            .filter_map(|b| match b.kind {
                Todo(done) => Some(done),
                _ => None,
            })
            .collect();
        (!all.is_empty()).then(|| (all.iter().filter(|d| **d).count(), all.len()))
    }

    pub fn show(&mut self, ui: &mut Ui, ac: Color32, clock: &str) {
        let full = ui.available_rect_before_wrap();
        let side = if full.width() > 520. { 178. } else { 0. };
        if side > 0. {
            let inside = ui.layer_id().order != Order::Background;
            let corner = if inside { ui.visuals().window_corner_radius.sw } else { 0 };
            let r = Rect::from_min_size(full.min, vec2(side, full.height()));
            ui.painter()
                .rect_filled(r, CornerRadius { sw: corner, ..CornerRadius::ZERO }, ui.visuals().extreme_bg_color.gamma_multiply(0.6));
            ui.scope_builder(UiBuilder::new().max_rect(r.shrink(9.)), |ui| {
                self.sidebar(ui, ac)
            });
        }
        let body = Rect::from_min_max(full.min + vec2(side, 0.), full.max);
        ui.scope_builder(UiBuilder::new().max_rect(body.shrink2(vec2(16., 10.))), |ui| {
            if side == 0. {
                ui.menu_button(
                    format!("{}  {}", crate::lang::own(&self.pages[self.page].title), icon::CARET_DOWN),
                    |ui| self.sidebar(ui, ac),
                );
            }
            ScrollArea::vertical()
                .id_salt(("note-page", self.page))
                .auto_shrink([false, false])
                .drag_to_scroll(false)
                .show(ui, |ui| self.editor(ui, ac, clock));
        });
    }
    fn sidebar(&mut self, ui: &mut Ui, ac: Color32) {
        ui.set_width(160.);
        txt(ui, "PAGES");
        ui.add_space(2.);
        let mut remove = None;
        let mut copy = None;
        for i in 0..self.pages.len() {
            let (r, b) = ui.allocate_exact_size(vec2(160., 30.), Sense::click());
            let on = i == self.page;
            let p = ui.painter_at(r);
            if on || b.hovered() {
                p.rect_filled(r, 6, ac.gamma_multiply(if on { 0.2 } else { 0.08 }));
            }
            p.text(
                r.left_center() + vec2(15., 0.),
                Align2::CENTER_CENTER,
                icon::NOTE,
                FontId::proportional(15.),
                if on { ac } else { sub(ui) },
            );
            let tag = self.progress(i).map(|(a, n)| format!("{a}/{n}"));
            let title = &self.pages[i].title;
            let mut job = text::LayoutJob::simple_singleline(
                if title.trim().is_empty() {
                    "Untitled".into()
                } else {
                    title.clone()
                },
                FontId::proportional(13.5),
                ui.visuals().text_color(),
            );
            job.wrap =
                text::TextWrapping::truncate_at_width(if tag.is_some() { 92. } else { 124. });
            let line = p.layout_job(job);
            p.galley(
                r.left_center() + vec2(29., -line.size().y / 2.),
                line,
                Color32::WHITE,
            );
            if let Some(tag) = tag {
                p.text(
                    r.right_center() - vec2(8., 0.),
                    Align2::RIGHT_CENTER,
                    tag,
                    FontId::proportional(11.),
                    sub(ui),
                );
            }
            if b.clicked() {
                self.page = i;
                self.focus = None;
            }
            b.context_menu(|ui| {
                if ui.key_button("Duplicate page").clicked() {
                    copy = Some(i);
                    ui.close_menu();
                }
                if ui.key_button("Delete page").clicked() {
                    remove = Some(i);
                    ui.close_menu();
                }
            });
        }
        ui.add_space(4.);
        ui.menu_button(format!("{}  New page", icon::PLUS), |ui| {
            for (name, title, source) in [
                ("Blank", "Untitled", ""),
                (
                    "Song checklist",
                    "Song checklist",
                    "## Writing\n- [ ] Main idea\n- [ ] Drums\n- [ ] Bass\n- [ ] Arrangement\n## Finishing\n- [ ] Mix balance\n- [ ] Check on headphones and phone\n- [ ] Export",
                ),
                (
                    "Mix notes",
                    "Mix notes",
                    "## Low end\n- \n## Vocals\n- \n## Space\n- \n## To fix\n- [ ] ",
                ),
                (
                    "Lyrics",
                    "Lyrics",
                    "## Verse 1\n\n## Chorus\n\n## Verse 2\n\n## Bridge\n",
                ),
            ] {
                if ui.key_button(name).clicked() {
                    self.add_page(title, source);
                    ui.close_menu();
                }
            }
        });
        if let Some(i) = copy {
            self.remember();
            let mut page = self.pages[i].clone();
            page.title += " copy";
            for b in &mut page.blocks {
                self.next += 1;
                b.id = self.next;
            }
            self.pages.insert(i + 1, page);
            self.page = i + 1;
            self.touch();
        }
        if let Some(i) = remove {
            self.remember();
            self.pages.remove(i);
            if self.pages.is_empty() {
                let block = self.block(Text, 0, String::new());
                self.pages.push(Page {
                    title: "Notes".into(),
                    blocks: vec![block],
                });
            }
            self.page = self.page.min(self.pages.len() - 1);
            self.touch();
        }
    }
    fn editor(&mut self, ui: &mut Ui, ac: Color32, clock: &str) {
        let width = ui.available_width() - 12.;
        ui.spacing_mut().item_spacing.y = 3.;
        let title = ui.add(
            TextEdit::singleline(&mut self.pages[self.page].title)
                .id(Id::new(("note-title", self.page)))
                .frame(false)
                .font(FontId::proportional(28.))
                .hint_text("Untitled")
                .desired_width(width),
        );
        if title.changed() {
            self.touch();
        }
        if title.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            self.focus = Some((self.blocks()[0].id, 0));
        }
        if let Some((done, all)) = self.progress(self.page) {
            let (r, _) = ui.allocate_exact_size(vec2(width, 16.), Sense::hover());
            let bar = Rect::from_min_size(r.min + vec2(4., 6.), vec2(width - 60., 4.));
            let p = ui.painter();
            p.rect_filled(bar, 6, ui.visuals().extreme_bg_color);
            let mut full = bar;
            full.set_width(bar.width() * done as f32 / all as f32);
            p.rect_filled(full, 6, ac);
            p.text(
                r.right_center() - vec2(4., 0.),
                Align2::RIGHT_CENTER,
                format!("{done} of {all}"),
                FontId::proportional(11.),
                sub(ui),
            );
        }
        ui.add_space(6.);

        let text_id = |id: u64| Id::new(("note-block", id));
        let ctx = ui.ctx().clone();
        let focused = ctx.memory(|m| m.focused());
        let active = self
            .blocks()
            .iter()
            .position(|b| focused == Some(text_id(b.id)));
        // Rows of the active block in the last frame, to leave it with the arrow keys.
        let rows_id = Id::new("note-rows");
        let mut structural = false;
        let mut slash = None;
        if let Some(j) = active {
            let b = self.blocks()[j].clone();
            let cursor = TextEditState::load(&ctx, text_id(b.id))
                .and_then(|s| s.cursor.char_range())
                .map(|r| r.sorted());
            let start = cursor.is_some_and(|c| c[0].index == 0 && c[1].index == 0);
            let found = b
                .text
                .strip_prefix('/')
                .filter(|_| self.quiet != Some(b.id))
                .map(|q| self.menu(q));
            if let Some(list) = found.filter(|l| !l.is_empty()) {
                self.choice = self.choice.min(list.len() - 1);
                let (up, down, enter, esc) = ctx.input_mut(|i| {
                    (
                        i.consume_key(Modifiers::NONE, Key::ArrowUp),
                        i.consume_key(Modifiers::NONE, Key::ArrowDown),
                        i.consume_key(Modifiers::NONE, Key::Enter),
                        i.consume_key(Modifiers::NONE, Key::Escape),
                    )
                });
                if up {
                    self.choice = (self.choice + list.len() - 1) % list.len();
                }
                if down {
                    self.choice = (self.choice + 1) % list.len();
                }
                if esc {
                    self.quiet = Some(b.id);
                } else if enter {
                    self.pick(j, list[self.choice], clock);
                    structural = true;
                } else {
                    slash = Some((j, list));
                }
            } else {
                let (back, tab, untab, up, down, raise, lower, check, undo) = ctx.input_mut(|i| {
                    (
                        start && i.consume_key(Modifiers::NONE, Key::Backspace),
                        i.consume_key(Modifiers::NONE, Key::Tab),
                        i.consume_key(Modifiers::SHIFT, Key::Tab),
                        i.key_pressed(Key::ArrowUp) && i.modifiers.is_none(),
                        i.key_pressed(Key::ArrowDown) && i.modifiers.is_none(),
                        i.consume_key(Modifiers::ALT, Key::ArrowUp),
                        i.consume_key(Modifiers::ALT, Key::ArrowDown),
                        i.consume_key(Modifiers::CTRL, Key::Enter),
                        i.modifiers.ctrl
                            && i.key_pressed(Key::Z)
                            && !i.modifiers.shift,
                    )
                });
                let (row, rows) = ctx
                    .data(|d| d.get_temp::<(usize, usize)>(rows_id))
                    .unwrap_or((0, 1));
                if undo && !self.undo.is_empty() {
                    ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Z));
                    structural = self.take_back();
                } else if back {
                    self.remember();
                    self.back(j);
                    structural = true;
                } else if untab {
                    self.blocks()[j].indent = b.indent.saturating_sub(1);
                    self.touch();
                } else if tab && b.kind.list() {
                    self.blocks()[j].indent = (b.indent + 1).min(4);
                    self.touch();
                } else if raise || lower {
                    self.shift(j, raise);
                    self.focus = Some((b.id, cursor.map_or(0, |c| c[1].index)));
                    structural = true;
                } else if check {
                    if let Todo(done) = b.kind {
                        self.blocks()[j].kind = Todo(!done);
                        self.touch();
                    }
                } else if up && row == 0 || down && row + 1 >= rows {
                    // Dividers hold no text, so step over them.
                    let list = &self.pages[self.page].blocks;
                    let next = if up {
                        list[..j].iter().rev().find(|b| b.kind != Divider)
                    } else {
                        list[j + 1..].iter().find(|b| b.kind != Divider)
                    };
                    if let Some(b) = next {
                        let at = cursor.map_or(0, |c| c[1].index);
                        self.focus = Some((b.id, at.min(b.text.chars().count())));
                        ctx.input_mut(|i| {
                            i.consume_key(
                                Modifiers::NONE,
                                if up { Key::ArrowUp } else { Key::ArrowDown },
                            )
                        });
                    }
                }
            }
        }
        if structural {
            self.touch();
        }
        if let Some((id, at)) = self.focus.take() {
            let id = text_id(id);
            let mut state = TextEditState::load(&ctx, id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new(at))));
            state.store(&ctx, id);
            ctx.memory_mut(|m| m.request_focus(id));
            ctx.request_repaint();
        }

        let mut split = None;
        let mut convert = None;
        let mut command = None;
        let mut anchor = None;
        for j in 0..self.pages[self.page].blocks.len() {
            let count = number(&self.pages[self.page].blocks, j);
            let b = &mut self.pages[self.page].blocks[j];
            let pad = 24. + b.indent as f32 * 22.;
            let lead = match b.kind {
                Bullet | Number | Todo(_) => 26.,
                Quote => 14.,
                _ => 0.,
            };
            if let Title(n) = b.kind {
                if j > 0 {
                    ui.add_space(12. - 3. * n as f32);
                }
            }
            let size = b.kind.size();
            let row = ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.;
                ui.add_space(pad + lead);
                if b.kind == Divider {
                    let (r, _) =
                        ui.allocate_exact_size(vec2(width - pad, 18.), Sense::hover());
                    ui.painter()
                        .hline(r.x_range(), r.center().y, (1., sub(ui).gamma_multiply(0.45)));
                    return;
                }
                let done = b.kind == Todo(true);
                let ink = if done || b.kind == Quote {
                    sub(ui)
                } else {
                    ui.visuals().text_color()
                };
                let mut layout = |ui: &Ui, text: &str, wrap: f32| {
                    let mut job = text::LayoutJob::default();
                    job.wrap.max_width = wrap;
                    job.append(
                        text,
                        0.,
                        TextFormat {
                            font_id: FontId::proportional(size),
                            color: ink,
                            strikethrough: if done {
                                Stroke::new(1f32, ink)
                            } else {
                                Stroke::NONE
                            },
                            ..Default::default()
                        },
                    );
                    ui.fonts(|f| f.layout_job(job))
                };
                let out = TextEdit::multiline(&mut b.text)
                    .id(text_id(b.id))
                    .frame(false)
                    .desired_rows(1)
                    // Tab changes the indent instead of leaving the block.
                    .lock_focus(true)
                    .margin(vec2(4., 3.))
                    .desired_width(width - pad - lead - 8.)
                    .hint_text(match b.kind {
                        Title(_) => "Heading",
                        Todo(_) => "To-do",
                        Bullet | Number => "List",
                        Quote => "Quote",
                        _ if active == Some(j) => "Write, or press / for blocks",
                        _ => "",
                    })
                    .font(FontId::proportional(size))
                    .layouter(&mut layout)
                    .show(ui);
                if let Some(c) = out.cursor_range {
                    ctx.data_mut(|d| {
                        d.insert_temp(rows_id, (c.primary.rcursor.row, out.galley.rows.len()))
                    });
                }
                if out.response.changed() {
                    self.changed = Some(Instant::now());
                    if b.text.contains('\n') {
                        split = Some(j);
                    } else if b.kind == Text {
                        let (kind, skip) = marker(&b.text);
                        if kind != Text {
                            convert = Some((j, kind, skip));
                        }
                    }
                    if !b.text.starts_with('/') {
                        self.quiet = None;
                    }
                }
                if slash.as_ref().is_some_and(|s| s.0 == j) {
                    anchor = Some(out.response.rect.left_bottom());
                }
            });
            let r = row.response.rect;
            let line = r.top() + 3. + size * 0.62;
            let mark = pos2(r.left() + pad + 11., line);
            let p = ui.painter();
            match b.kind {
                Bullet => {
                    let c = ui.visuals().text_color();
                    if b.indent % 2 == 0 {
                        p.circle_filled(mark, 2.8, c);
                    } else {
                        p.circle_stroke(mark, 2.8, (1.2, c));
                    }
                }
                Number => {
                    p.text(
                        mark + vec2(9., 0.),
                        Align2::RIGHT_CENTER,
                        format!("{count}."),
                        FontId::proportional(13.5),
                        sub(ui),
                    );
                }
                Todo(done) => {
                    let tick = Rect::from_center_size(mark, vec2(16., 16.));
                    let hit = ui
                        .interact(tick.expand(3.), text_id(b.id).with("tick"), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    let t = ctx.animate_bool_with_time(hit.id, done, 0.12);
                    let p = ui.painter();
                    p.rect_filled(tick, 6, ac.gamma_multiply(t));
                    p.rect_stroke(
                        tick,
                        4,
                        (1.4, if done || hit.hovered() { ac } else { sub(ui) }),
                        StrokeKind::Inside,
                    );
                    if done {
                        p.text(
                            tick.center(),
                            Align2::CENTER_CENTER,
                            icon::CHECK,
                            FontId::proportional(12.),
                            rgb(20, 22, 26),
                        );
                    }
                    if hit.clicked() {
                        b.kind = Todo(!done);
                        self.changed = Some(Instant::now());
                    }
                }
                Quote => {
                    p.rect_filled(
                        Rect::from_min_max(
                            pos2(r.left() + pad + 3., r.top() + 2.),
                            pos2(r.left() + pad + 6., r.bottom() - 2.),
                        ),
                        1,
                        ac,
                    );
                }
                _ => {}
            }
            // The handle at the left edge appears with the pointer.
            let grip = Rect::from_center_size(pos2(r.left() + 10., line), vec2(20., 22.));
            let zone = Rect::from_min_max(r.min, pos2(r.left() + width, r.bottom()));
            let hit = ui
                .interact(grip, text_id(b.id).with("grip"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if ui.rect_contains_pointer(zone) || active == Some(j) {
                ui.painter().text(
                    grip.center(),
                    Align2::CENTER_CENTER,
                    icon::DOTS_SIX_VERTICAL,
                    FontId::proportional(15.),
                    sub(ui).gamma_multiply(if hit.hovered() { 1. } else { 0.55 }),
                );
            }
            let popup = hit.id.with("menu");
            if hit.clicked() {
                ctx.memory_mut(|m| m.toggle_popup(popup));
            }
            popup::popup_below_widget(
                ui,
                popup,
                &hit,
                popup::PopupCloseBehavior::CloseOnClick,
                |ui| {
                    ui.set_min_width(170.);
                    txt(ui, "TURN INTO");
                    for (k, (_, name, glyph, _)) in KINDS.iter().enumerate() {
                        if ui.key_button(format!("{glyph}   {name}")).clicked() {
                            command = Some((j, k));
                        }
                    }
                    ui.separator();
                    for (k, name) in [
                        (100, "Move up"),
                        (101, "Move down"),
                        (102, "Duplicate"),
                        (103, "Delete"),
                    ] {
                        if ui.key_button(name).clicked() {
                            command = Some((j, k));
                        }
                    }
                },
            );
            hit.on_hover_text("Options");
        }
        // The empty space below continues the page.
        let rest = vec2(width, ui.available_height().max(80.));
        let (_, below) = ui.allocate_exact_size(rest, Sense::click());
        if below.clicked() {
            let last = self.blocks().last().unwrap().clone();
            if last.kind == Text && last.text.is_empty() {
                self.focus = Some((last.id, 0));
            } else {
                let b = self.block(Text, 0, String::new());
                self.focus = Some((b.id, 0));
                self.blocks().push(b);
                self.touch();
            }
        }

        if let (Some((j, list)), Some(at)) = (slash, anchor) {
            let mut hit = None;
            Area::new(Id::new("note-slash"))
                .order(Order::Foreground)
                .fixed_pos(at + vec2(0., 2.))
                .constrain(true)
                .show(&ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_width(210.);
                        ui.spacing_mut().item_spacing.y = 1.;
                        for (n, &k) in list.iter().enumerate() {
                            let (r, b) = ui.allocate_exact_size(vec2(210., 27.), Sense::click());
                            let p = ui.painter();
                            if n == self.choice || b.hovered() {
                                p.rect_filled(r, 6, ac.gamma_multiply(0.22));
                            }
                            let (name, glyph, hint) = entry(k);
                            for (x, text, size, align, ink) in [
                                (13., glyph, 16., Align2::CENTER_CENTER, ac),
                                (
                                    30.,
                                    name,
                                    13.5,
                                    Align2::LEFT_CENTER,
                                    ui.visuals().text_color(),
                                ),
                                (202., hint, 11., Align2::RIGHT_CENTER, sub(ui)),
                            ] {
                                p.text(
                                    r.left_center() + vec2(x, 0.),
                                    align,
                                    text,
                                    FontId::proportional(size),
                                    ink,
                                );
                            }
                            if b.clicked() {
                                hit = Some(k);
                            }
                        }
                    });
                });
            if let Some(k) = hit {
                self.pick(j, k, clock);
                self.touch();
            }
        } else if let Some((j, kind, skip)) = convert {
            self.remember();
            let b = &mut self.blocks()[j];
            b.text.drain(..skip);
            self.turn(j, kind);
            if kind != Divider {
                self.focus = Some((self.pages[self.page].blocks[j].id, 0));
            }
        } else if let Some(j) = split {
            self.remember();
            // The snapshot should hold the block as it was before the line break.
            if let Some((pages, page)) = self.undo.last_mut() {
                let b = &mut pages[*page].blocks[j];
                b.text = b.text.replace('\n', " ");
            }
            self.split(j);
        }
        if let Some((j, k)) = command {
            match k {
                100 => self.shift(j, true),
                101 => self.shift(j, false),
                102 => {
                    self.remember();
                    let b = self.blocks()[j].clone();
                    let b = self.block(b.kind, b.indent, b.text);
                    self.blocks().insert(j + 1, b);
                    self.touch();
                }
                103 => self.delete(j),
                k => {
                    self.remember();
                    self.turn(j, KINDS[k].0);
                    self.touch();
                }
            }
        }
        if self.focus.is_some() {
            ctx.request_repaint();
        }
    }
    // Entries of the "/" menu that match the typed word. The last one inserts the song time.
    fn menu(&self, query: &str) -> Vec<usize> {
        let q = query.trim().to_lowercase();
        (0..=KINDS.len())
            .filter(|&k| entry(k).0.to_lowercase().contains(&q))
            .collect()
    }
    fn pick(&mut self, j: usize, k: usize, clock: &str) {
        self.remember();
        self.choice = 0;
        let b = &mut self.blocks()[j];
        b.text.clear();
        if let Some(kind) = KINDS.get(k) {
            self.turn(j, kind.0);
        } else {
            b.text = format!("{clock}  ");
            self.focus = Some((
                self.pages[self.page].blocks[j].id,
                clock.chars().count() + 2,
            ));
        }
    }
}
fn entry(k: usize) -> (&'static str, &'static str, &'static str) {
    KINDS
        .get(k)
        .map_or(("Song position", icon::CLOCK, "now"), |x| (x.1, x.2, x.3))
}
// Position of a numbered item inside its list.
fn number(blocks: &[Block], j: usize) -> usize {
    let level = blocks[j].indent;
    let mut n = 1;
    for b in blocks[..j].iter().rev() {
        if b.kind.list() && b.indent > level {
            continue;
        }
        if b.kind != Number || b.indent != level {
            break;
        }
        n += 1;
    }
    n
}
impl Studio {
    pub fn write_notes(&mut self) {
        let Some(path) = &self.path else { return };
        let file = path.with_extension("rustle.notes.txt");
        if self.notes.is_empty() && !file.exists() {
            self.notes.changed = None;
            return;
        }
        match fs::write(file, self.notes.text()) {
            Ok(()) => self.notes.changed = None,
            Err(e) => {
                self.notes.changed = None;
                self.notice = Some(format!("Notes could not be saved: {e}"));
            }
        }
    }
    pub fn keep_notes(&mut self) {
        if let Some(at) = self.notes.changed {
            if self.path.is_none() {
                // Without a project file the notes are saved together with the first save.
                self.dirty |= !self.demo;
            } else if at.elapsed().as_millis() > 700 {
                self.write_notes();
            }
        }
    }
    pub fn notes_window(&mut self, ctx: &Context) {
        if !self.notepad || self.landing {
            return;
        }
        let ac = self.accent();
        let ms = (self.head * 15000. / self.p.bpm) as usize;
        let clock = format!("{}:{:02}", ms / 60000, ms / 1000 % 60);
        if !self.notes_out {
            self.notes_inside(ctx, ac, &clock);
            return;
        }
        let mut builder = ViewportBuilder::default();
        if let Some(at) = crate::dialogs::middle(ctx, Id::new("notes-out"), [780., 580.]) {
            builder = builder.with_position(at);
        }
        ctx.show_viewport_immediate(
            ViewportId::from_hash_of("notes"),
            builder
                .with_title(format!("Notes  ·  {}", self.p.title))
                .with_inner_size([780., 580.])
                .with_min_inner_size([340., 260.]),
            |ctx, _| {
                CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(ctx.style().visuals.panel_fill))
                    .show(ctx, |ui| self.notes.show(ui, ac, &clock));
                if ctx.input(|i| i.viewport().close_requested()) {
                    (self.notepad, self.notes_out) = (false, false);
                    self.write_notes();
                }
            },
        );
    }
    // Inside the program, so that it has the glass and the background of every other window.
    fn notes_inside(&mut self, ctx: &Context, ac: Color32, clock: &str) {
        const HEAD: f32 = 40.;
        let screen = ctx.screen_rect();
        let size = vec2(780., 560.).min(screen.size() - vec2(40., 40.));
        let (mut close, mut out) = (false, false);
        let id = Id::new("notepad");
        let mut window = Window::new("Notes");
        if crate::dialogs::opening(ctx, id, true) {
            let size = ctx.memory(|m| m.area_rect(id)).map_or(size, |r| r.size());
            window = window.current_pos(screen.center() - size / 2.);
        }
        window
            .id(id)
            .title_bar(false)
            .collapsible(false)
            .resizable(true)
            .default_rect(Rect::from_center_size(screen.center(), size))
            .min_size([340., 260.])
            .max_size(screen.size() - vec2(20., 20.))
            .frame(egui::Frame::window(&ctx.style()).inner_margin(0.))
            .show(ctx, |ui| {
                let all = ui.available_rect_before_wrap();
                let head = Rect::from_min_size(all.min, vec2(all.width(), HEAD));
                let round = ui.visuals().window_corner_radius;
                let ink = ui.visuals().text_color();
                let dark = ui.visuals().extreme_bg_color.gamma_multiply(0.55);
                let p = ui.painter();
                p.rect_filled(head, CornerRadius { sw: 0, se: 0, ..round }, dark);
                p.hline(head.x_range(), head.bottom(), (1., ink.gamma_multiply(0.08)));
                let y = head.center().y;
                p.text(pos2(head.left() + 23., y), Align2::CENTER_CENTER, icon::NOTEPAD, FontId::proportional(18.), ac);
                let r = p.text(pos2(head.left() + 42., y), Align2::LEFT_CENTER, "Notes", FontId::proportional(15.), ink);
                let room = Rect::from_min_max(pos2(r.right() + 12., head.top()), head.right_bottom() - vec2(84., 0.));
                p.with_clip_rect(room.intersect(ui.clip_rect())).text(
                    pos2(room.left(), y + 1.),
                    Align2::LEFT_CENTER,
                    &self.p.title,
                    FontId::proportional(12.5),
                    sub(ui),
                );
                for (k, glyph, hint) in [(0, icon::X, "Close"), (1, icon::ARROW_SQUARE_OUT, "Open in a window of its own, for another screen")] {
                    let r = Rect::from_center_size(pos2(head.right() - 22. - 32. * k as f32, y), vec2(28., 28.));
                    let b = ui.interact(r, ui.id().with(("notes-head", k)), Sense::click());
                    if b.hovered() {
                        ui.painter().rect_filled(r, 8, ink.gamma_multiply(0.1));
                    }
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, glyph, FontId::proportional(15.), ink);
                    if b.on_hover_text(hint).clicked() {
                        if k == 0 { close = true } else { out = true }
                    }
                }
                let body = Rect::from_min_max(pos2(all.left(), head.bottom() + 1.), all.max);
                ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
                    ui.set_clip_rect(body.intersect(ui.clip_rect()));
                    self.notes.show(ui, ac, clock)
                });
                ui.advance_cursor_after_rect(all);
            });
        self.notes_out = out;
        if close {
            self.notepad = false;
            self.write_notes();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::PAL;
    fn shape(b: &Book) -> Vec<(Kind, u8, String)> {
        b.pages[b.page]
            .blocks
            .iter()
            .map(|b| (b.kind, b.indent, b.text.clone()))
            .collect()
    }
    #[test]
    fn notes_survive_a_round_trip() {
        let source = "<!-- page: Ideas -->\n# Hook\nplain\n\n- one\n  - two\n1. a\n2. b\n- [ ] open\n- [x] done\n> said\n---\n\\# not a heading\n<!-- page: Lyrics -->\nla la\n";
        let book = Book::parse(source);
        assert_eq!(book.pages.len(), 2);
        assert_eq!(book.pages[0].blocks.len(), 12);
        assert_eq!(book.pages[0].blocks[11].text, "# not a heading");
        assert_eq!(book.text(), source);
        // Files from older versions are plain text.
        let old = Book::parse("cue at 1:20\n  indented\n\nlast");
        assert_eq!(old.pages[0].title, "Notes");
        assert_eq!(old.pages[0].blocks[1].text, "  indented");
        let again = Book::parse(&old.text());
        assert_eq!(shape(&again), shape(&old));
        assert!(Book::default().text().is_empty());
        for odd in ["\\", "\\\\x", "- ", "  - x", "<!-- page: no -->", "1. x", "---"] {
            let mut b = Book::default();
            b.blocks()[0].text = odd.into();
            assert_eq!(shape(&Book::parse(&b.text())), shape(&b), "{odd}");
        }
    }
    struct Pad {
        ctx: Context,
        book: Book,
    }
    impl Pad {
        fn send(&mut self, events: Vec<Event>, modifiers: Modifiers) {
            for events in [events, vec![]] {
                let _ = self.ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(780., 580.))),
                        events,
                        modifiers,
                        focused: true,
                        ..Default::default()
                    },
                    |ctx| {
                        CentralPanel::default()
                            .show(ctx, |ui| self.book.show(ui, PAL[0], "1:05"));
                    },
                );
            }
        }
        fn key(&mut self, key: Key, modifiers: Modifiers) {
            let press = |pressed| Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            };
            self.send(vec![press(true), press(false)], modifiers);
        }
        fn write(&mut self, text: &str) {
            for c in text.chars() {
                self.send(vec![Event::Text(c.into())], Modifiers::NONE);
            }
        }
    }
    #[test]
    fn typing_builds_blocks() {
        let mut book = Book::default();
        book.focus = Some((book.pages[0].blocks[0].id, 0));
        let mut p = Pad {
            ctx: Context::default(),
            book,
        };
        let none = Modifiers::NONE;
        p.send(vec![], none);
        p.write("# Plan");
        p.key(Key::Enter, none);
        p.write("- kick");
        p.key(Key::Enter, none);
        p.write("snare");
        p.key(Key::Tab, none);
        p.key(Key::Enter, none);
        // Empty item: first back one level, then out of the list.
        p.key(Key::Enter, none);
        p.key(Key::Enter, none);
        p.write("/to");
        p.key(Key::Enter, none);
        p.write("mix");
        p.key(Key::Enter, Modifiers::CTRL);
        let want = |list: &[(Kind, u8, &str)]| -> Vec<(Kind, u8, String)> {
            list.iter().map(|x| (x.0, x.1, x.2.into())).collect()
        };
        assert_eq!(
            shape(&p.book),
            want(&[
                (Title(1), 0, "Plan"),
                (Bullet, 0, "kick"),
                (Bullet, 1, "snare"),
                (Todo(true), 0, "mix"),
            ])
        );
        // Backspace at the start: item to text, then joined with the line above.
        p.key(Key::Home, none);
        p.key(Key::Backspace, none);
        p.key(Key::Backspace, none);
        assert_eq!(shape(&p.book).last().unwrap(), &(Bullet, 1, "snaremix".into()));
        // The cursor stays at the seam.
        p.write("+");
        assert_eq!(shape(&p.book).last().unwrap().2, "snare+mix");
        p.key(Key::ArrowUp, Modifiers::ALT);
        assert_eq!(shape(&p.book)[1].2, "snare+mix");
        p.key(Key::ArrowUp, none);
        p.write("!");
        assert_eq!(shape(&p.book)[0].0, Title(1));
        assert!(shape(&p.book)[0].2.contains('!'));
    }
    #[test]
    fn pasted_lists_become_blocks() {
        let mut book = Book::default();
        book.blocks()[0].text = "- a\n- [ ] b\n## c\n".into();
        book.split(0);
        assert_eq!(
            shape(&book),
            [
                (Bullet, 0, "a".into()),
                (Todo(false), 0, "b".into()),
                (Title(2), 0, "c".into()),
            ]
        );
        book.delete(0);
        assert_eq!(book.pages[0].blocks.len(), 2);
        assert!(book.take_back());
        assert_eq!(book.pages[0].blocks.len(), 3);
    }
    #[test]
    fn notes_written_before_the_first_save_are_kept() {
        let dir = std::env::temp_dir().join(format!("rustle-notes-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut s = Studio::new(None);
        s.a = None;
        s.notes = Book::parse("remember me");
        s.notes.touch();
        s.keep_notes();
        assert!(s.dirty);
        s.path = Some(dir.join("song.rustle"));
        assert!(s.save(false));
        let text = fs::read_to_string(dir.join("song.rustle.notes.txt")).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert!(text.contains("remember me"));
    }
}
