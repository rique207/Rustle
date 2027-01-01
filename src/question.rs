// Questions in the look of Rustle. Nothing waits for them: what was asked about goes on once
// there is an answer.
use super::*;
use crate::dialogs::Sheet;
use crate::launch::main_button;
use egui::*;
use egui_phosphor::regular as icon;

pub enum Then {
    LeaveFriends,
    Close,
    // The file, and how much of what comes up was agreed to: 1 the download, 2 silent effects.
    Export(PathBuf, u8),
    Video(PathBuf),
    Quit,
}
pub struct Question {
    text: String,
    yes: &'static str,
    // Going on in another way. Without one there is only "Cancel".
    no: Option<&'static str>,
    then: Then,
}
impl Studio {
    pub fn ask(&mut self, text: String, yes: &'static str, no: Option<&'static str>, then: Then) {
        match ask::answer(&text) {
            Some(Some(yes)) => self.answered(then, yes),
            Some(None) => {}
            None => self.question = Some(Question { text, yes, no, then }),
        }
    }
    // None leaves everything as it is.
    pub fn answer(&mut self, yes: Option<bool>) {
        if let (Some(q), Some(yes)) = (self.question.take(), yes) {
            self.answered(q.then, yes);
        }
    }
    fn answered(&mut self, then: Then, yes: bool) {
        match then {
            Then::Close => {
                if !yes || self.save(false) {
                    self.leave_project();
                }
            }
            _ if !yes => {}
            Then::LeaveFriends => self.co_part(),
            Then::Export(path, agreed) => self.render_to(path, agreed),
            Then::Video(file) => {
                let (tx, rx) = channel();
                self.preparing = Some((file, rx));
                std::thread::spawn(move || {
                    let _ = tx.send(video::prepare());
                });
            }
            Then::Quit => {
                self.backup();
                self.exit = true;
            }
        }
    }
    pub fn question_window(&mut self, ctx: &Context) {
        if self.exit {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        let ac = self.accent();
        let mut open = self.question.is_some();
        let mut answer = None;
        // The text stays while the window fades away.
        let id = Id::new("question-text");
        if let Some(q) = &self.question {
            ctx.data_mut(|d| d.insert_temp(id, (q.text.clone(), q.yes, q.no)));
        }
        let Some((text, yes, no)) = ctx.data(|d| d.get_temp::<(String, &'static str, Option<&'static str>)>(id)) else {
            return;
        };
        Sheet::new("question", icon::QUESTION, "Rustle").width(400.).show(ctx, ac, &mut open, |ui| {
            ui.add_space(4.);
            ui.label(RichText::new(text).size(14.));
            ui.add_space(14.);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.;
                let n = 2. + no.is_some() as u8 as f32;
                let w = (ui.available_width() - 8. * (n - 1.)) / n;
                if main_button(ui, "Cancel", w, false, ac).clicked() {
                    answer = Some(None);
                }
                if no.is_some_and(|no| main_button(ui, no, w, false, ac).clicked()) {
                    answer = Some(Some(false));
                }
                if main_button(ui, yes, w, true, ac).clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                    answer = Some(Some(true));
                }
            });
        });
        if self.question.is_none() {
            return;
        }
        if let Some(a) = answer {
            self.answer(a);
        } else if !open {
            self.question = None;
        }
        // Joining friends needed the song that was open to be closed first.
        if self.question.is_none() {
            if let Some(text) = self.co.wish.take().filter(|_| self.landing) {
                self.co_join(&text, ctx);
            }
        }
    }
}
