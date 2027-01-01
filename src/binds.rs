// Shortcuts the user can change. Every command listens to its original keys. A changed
// shortcut is translated to those keys before the commands look at the input.
use super::*;
use egui::*;

pub struct Command {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    ctrl: bool,
    key: Key,
}
const fn cmd(
    group: &'static str,
    id: &'static str,
    name: &'static str,
    ctrl: bool,
    key: Key,
) -> Command {
    Command {
        id,
        name,
        group,
        ctrl,
        key,
    }
}
pub static COMMANDS: [Command; 33] = [
    cmd("PLAYBACK", "play", "Play or stop", false, Key::Space),
    cmd("PLAYBACK", "record", "Record", true, Key::R),
    cmd("PLAYBACK", "mode", "Pattern or song", false, Key::L),
    cmd("PLAYBACK", "home", "Back to the start", false, Key::Home),
    cmd("PROJECT", "new", "New project", true, Key::N),
    cmd("PROJECT", "open", "Open", true, Key::O),
    cmd("PROJECT", "save", "Save", true, Key::S),
    cmd("PROJECT", "close", "Close project", true, Key::W),
    cmd("PROJECT", "export", "Export", true, Key::E),
    cmd("PROJECT", "undo", "Undo", true, Key::Z),
    cmd("PROJECT", "redo", "Redo", true, Key::Y),
    cmd("WINDOWS", "guide", "Shortcut list", false, Key::F1),
    cmd("WINDOWS", "wide", "Playlist only", false, Key::F5),
    cmd("WINDOWS", "rack", "Channel Rack", false, Key::F6),
    cmd("WINDOWS", "roll", "Piano Roll", false, Key::F7),
    cmd("WINDOWS", "effect", "Add effect", false, Key::F8),
    cmd("WINDOWS", "mixer", "Mixer", false, Key::F9),
    cmd("WINDOWS", "settings", "Settings", false, Key::F10),
    cmd("EDITING", "copy", "Copy", true, Key::C),
    cmd("EDITING", "cut", "Cut", true, Key::X),
    cmd("EDITING", "paste", "Paste", true, Key::V),
    cmd("EDITING", "again", "Duplicate", true, Key::B),
    cmd("EDITING", "delete", "Delete", false, Key::Delete),
    cmd("EDITING", "rename", "Track name and color", false, Key::F2),
    cmd("TOOLS", "draw", "Draw", false, Key::P),
    cmd("TOOLS", "paint", "Paint", false, Key::B),
    cmd("TOOLS", "slice", "Slice", false, Key::C),
    cmd("TOOLS", "erase", "Erase", false, Key::D),
    cmd("TOOLS", "select", "Select", false, Key::E),
    cmd("TOOLS", "slip", "Slip", false, Key::S),
    cmd("TOOLS", "mute", "Mute", false, Key::T),
    cmd("TOOLS", "zoom", "Zoom", false, Key::Z),
    cmd("TOOLS", "from", "Play from here", false, Key::Y),
];
// A changed shortcut: the command and its keys. Empty keys turn it off.
pub type Binds = Vec<(String, String)>;

fn write(m: Modifiers, key: Key) -> String {
    let mut out = String::new();
    for (on, name) in [(m.ctrl, "Ctrl+"), (m.alt, "Alt+"), (m.shift, "Shift+")] {
        if on {
            out += name;
        }
    }
    out + key.name()
}
fn read(text: &str) -> Option<(Modifiers, Key)> {
    let mut m = Modifiers::NONE;
    let mut rest = text;
    loop {
        if let Some(r) = rest.strip_prefix("Ctrl+") {
            (m.ctrl, m.command, rest) = (true, true, r);
        } else if let Some(r) = rest.strip_prefix("Alt+") {
            (m.alt, rest) = (true, r);
        } else if let Some(r) = rest.strip_prefix("Shift+") {
            (m.shift, rest) = (true, r);
        } else {
            return Some((m, Key::from_name(rest)?));
        }
    }
}
impl Command {
    fn mods(&self) -> Modifiers {
        if self.ctrl {
            Modifiers::CTRL | Modifiers::COMMAND
        } else {
            Modifiers::NONE
        }
    }
    fn original(&self) -> String {
        write(self.mods(), self.key)
    }
}
pub fn find(id: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.id == id)
}
// The keys of a command as they are now.
pub fn keys(binds: &Binds, c: &Command) -> String {
    binds
        .iter()
        .find(|b| b.0 == c.id)
        .map_or_else(|| c.original(), |b| b.1.clone())
}
// Text for a list or a tooltip. A name that starts with @ is a command.
pub fn label(binds: &Binds, text: &str) -> String {
    match text.strip_prefix('@').and_then(find) {
        Some(c) => match keys(binds, c) {
            k if k.is_empty() => "None".into(),
            k => k.replace('+', " + "),
        },
        None => text.into(),
    }
}
// A tool and its key, for its tooltip.
pub fn hint(binds: &Binds, tool: &str) -> String {
    let c = COMMANDS.iter().find(|c| c.group == "TOOLS" && c.name == tool);
    match c.map(|c| keys(binds, c)).filter(|k| !k.is_empty()) {
        Some(k) => format!("{tool}  ·  {k}"),
        None => tool.into(),
    }
}
// A menu entry with its keys.
pub fn item(binds: &Binds, text: &str, id: &str) -> String {
    match find(id).map(|c| keys(binds, c)).filter(|k| !k.is_empty()) {
        Some(k) => format!("{text}    {k}"),
        None => text.into(),
    }
}
pub fn set(binds: &mut Binds, c: &Command, text: String) {
    // Two commands never share keys: the older one is left without.
    for other in COMMANDS.iter().filter(|o| o.id != c.id) {
        if !text.is_empty() && keys(binds, other) == text {
            binds.retain(|b| b.0 != other.id);
            binds.push((other.id.into(), String::new()));
        }
    }
    binds.retain(|b| b.0 != c.id);
    if text != c.original() {
        binds.push((c.id.into(), text));
    }
}
// The clipboard keys arrive as their own events.
fn pressed(e: &Event) -> Option<(Modifiers, Key)> {
    let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
    match e {
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => Some((*modifiers, *key)),
        Event::Copy => Some((ctrl, Key::C)),
        Event::Cut => Some((ctrl, Key::X)),
        Event::Paste(_) => Some((ctrl, Key::V)),
        _ => None,
    }
}
fn alike(a: Modifiers, b: Modifiers) -> bool {
    (a.ctrl, a.alt, a.shift) == (b.ctrl, b.alt, b.shift)
}
pub fn translate(input: &mut InputState, binds: &Binds) {
    if binds.is_empty() {
        return;
    }
    let mut held = None;
    let events = std::mem::take(&mut input.events);
    for e in events {
        let Some((m, key)) = pressed(&e) else {
            input.events.push(e);
            continue;
        };
        let hit = binds
            .iter()
            .filter(|b| read(&b.1).is_some_and(|(n, k)| k == key && alike(n, m)))
            .find_map(|b| find(&b.0));
        if let Some(c) = hit {
            let repeat = matches!(e, Event::Key { repeat: true, .. });
            held = Some(c.mods());
            input.events.push(Event::Key {
                key: c.key,
                physical_key: None,
                pressed: true,
                repeat,
                modifiers: c.mods(),
            });
            continue;
        }
        // Keys that moved elsewhere no longer do their old job.
        let gone = binds
            .iter()
            .filter_map(|b| find(&b.0))
            .any(|c| c.key == key && c.ctrl == m.ctrl && !m.alt);
        if !gone {
            input.events.push(e);
        }
    }
    if let Some(m) = held {
        input.modifiers = m;
    }
}
impl Studio {
    // Runs before every shortcut. Returns true while the settings wait for new keys.
    pub fn bind_keys(&mut self, ctx: &Context) -> bool {
        let Some(id) = self.rebind else {
            ctx.input_mut(|i| translate(i, &self.prefs.keys));
            return false;
        };
        let got = ctx.input_mut(|i| {
            let got = i.events.iter().find_map(pressed);
            i.events.retain(|e| pressed(e).is_none() && !matches!(e, Event::Text(_)));
            got
        });
        if !self.settings {
            self.rebind = None;
        }
        if let Some((m, key)) = got {
            self.rebind = None;
            if key != Key::Escape {
                if let Some(c) = find(id) {
                    set(&mut self.prefs.keys, c, write(m, key));
                }
            }
        }
        true
    }
    pub fn shortcuts_page(&mut self, ui: &mut Ui, ac: Color32) {
        ui.horizontal(|ui| {
            ui.weak("Click a shortcut, then press the new keys. Esc cancels.");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let changed = !self.prefs.keys.is_empty();
                if ui.add_enabled(changed, Button::new("Restore all")).clicked() {
                    self.prefs.keys.clear();
                    self.rebind = None;
                }
            });
        });
        let mut groups: Vec<&str> = COMMANDS.iter().map(|c| c.group).collect();
        groups.dedup();
        for title in groups {
            crate::dialogs::group(ui, title, |ui| {
                for c in COMMANDS.iter().filter(|c| c.group == title) {
                    crate::dialogs::field(ui, c.name, "", |ui| {
                        let waiting = self.rebind == Some(c.id);
                        let now = keys(&self.prefs.keys, c);
                        let text = if waiting {
                            "Press the keys…".to_owned()
                        } else if now.is_empty() {
                            "None".to_owned()
                        } else {
                            now.replace('+', " + ")
                        };
                        let mut button = Button::new(text)
                            .min_size(vec2(150., 27.))
                            .fill(ui.visuals().widgets.hovered.weak_bg_fill);
                        if waiting {
                            button = button.stroke((1.5, ac));
                        }
                        let r = ui.add(button);
                        if r.clicked() {
                            // Space and Enter would otherwise press the button again.
                            r.surrender_focus();
                            self.rebind = (!waiting).then_some(c.id);
                        }
                        r.on_hover_text("Right-click to leave it without keys")
                            .secondary_clicked()
                            .then(|| set(&mut self.prefs.keys, c, String::new()));
                        if self.prefs.keys.iter().any(|b| b.0 == c.id)
                            && ui
                                .button(egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE)
                                .on_hover_text(format!("Back to {}", c.original()))
                                .clicked()
                        {
                            set(&mut self.prefs.keys, c, c.original());
                        }
                    });
                }
            });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn press(binds: &Binds, m: Modifiers, key: Key) -> Vec<(bool, Key)> {
        let mut i = InputState::default();
        i.modifiers = m;
        i.events.push(Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: m,
        });
        translate(&mut i, binds);
        let list = i.events.iter().filter_map(pressed);
        list.map(|(_, k)| (i.modifiers.ctrl, k)).collect()
    }
    #[test]
    fn changed_shortcuts_replace_the_old_ones() {
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        let mut b = Binds::new();
        assert_eq!(press(&b, ctrl, Key::R), [(true, Key::R)]);
        // Record moves to F6, which the Channel Rack had.
        set(&mut b, find("record").unwrap(), "F6".into());
        assert_eq!(press(&b, Modifiers::NONE, Key::F6), [(true, Key::R)]);
        assert_eq!(press(&b, ctrl, Key::R), []);
        assert_eq!(keys(&b, find("rack").unwrap()), "");
        // Other keys are untouched, and a restored command works as before.
        assert_eq!(press(&b, Modifiers::NONE, Key::F7), [(false, Key::F7)]);
        for id in ["record", "rack"] {
            let c = find(id).unwrap();
            set(&mut b, c, c.original());
        }
        assert!(b.is_empty());
        let shift = ctrl | Modifiers::SHIFT;
        set(&mut b, find("redo").unwrap(), write(shift, Key::Z));
        assert_eq!(press(&b, shift, Key::Z), [(true, Key::Y)]);
        assert_eq!(press(&b, ctrl, Key::Z), [(true, Key::Z)]);
    }
    #[test]
    fn every_name_can_be_read_back() {
        for c in &COMMANDS {
            let (m, k) = read(&c.original()).unwrap();
            assert!(k == c.key && m.ctrl == c.ctrl, "{}", c.id);
        }
    }
}
