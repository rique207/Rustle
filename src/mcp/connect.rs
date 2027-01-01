// Writes Rustle into the settings of AI apps, once, so that it is there whenever they start.
use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Form {
    // {"mcpServers": {name: …}}, which most of them share.
    Usual,
    // {"servers": {name: {"type": "stdio", …}}}
    Code,
    Toml,
}
#[derive(Clone)]
pub struct App {
    pub name: &'static str,
    form: Form,
    // One app can have several, when more than one version of it was here.
    files: Vec<PathBuf>,
    pub on: bool,
}
const NAME: &str = "rustle";
const HEAD: &str = "[mcp_servers.rustle]";

fn places() -> Vec<(&'static str, Form, PathBuf)> {
    let dir = |k: &str| PathBuf::from(std::env::var_os(k).unwrap_or_default());
    let (home, roaming, local) = (dir("USERPROFILE"), dir("APPDATA"), dir("LOCALAPPDATA"));
    let desktop = "claude_desktop_config.json";
    let mut all = vec![("Claude", Form::Usual, roaming.join("Claude").join(desktop))];
    // Newer versions keep their files in a folder with a name that differs.
    let inside = |d: PathBuf| fs::read_dir(d).into_iter().flatten().flatten().map(|f| f.path());
    let named = |p: &PathBuf| p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with("claude_"));
    all.extend(inside(local.join("Claude-Data")).filter(named).map(|p| ("Claude", Form::Usual, p.join(desktop))));
    all.extend(inside(local.join("Packages")).filter(named).map(|p| ("Claude", Form::Usual, p.join("LocalCache/Roaming/Claude").join(desktop))));
    all.extend([
        ("Claude Code", Form::Usual, home.join(".claude.json")),
        ("ChatGPT Codex", Form::Toml, home.join(".codex").join("config.toml")),
        ("Cursor", Form::Usual, home.join(".cursor").join("mcp.json")),
        ("VS Code", Form::Code, roaming.join("Code").join("User").join("mcp.json")),
        ("Gemini CLI", Form::Usual, home.join(".gemini").join("settings.json")),
        ("Windsurf", Form::Usual, home.join(".codeium").join("windsurf").join("mcp_config.json")),
        ("LM Studio", Form::Usual, home.join(".lmstudio").join("mcp.json")),
    ]);
    // The app is here when its folder is. Claude Code only has a file of its own.
    all.retain(|(n, _, f)| if *n == "Claude Code" { f.is_file() } else { f.parent().is_some_and(|d| d.is_dir()) });
    all
}
pub fn apps() -> Vec<App> {
    gather(places())
}
fn gather(places: Vec<(&'static str, Form, PathBuf)>) -> Vec<App> {
    let mut all: Vec<App> = vec![];
    for (name, form, file) in places {
        let on = has(form, &fs::read_to_string(&file).unwrap_or_default());
        match all.iter_mut().find(|a| a.name == name) {
            Some(a) => {
                a.on &= on;
                a.files.push(file);
            }
            None => all.push(App { name, form, on, files: vec![file] }),
        }
    }
    all
}
fn group(form: Form) -> &'static str {
    if form == Form::Code { "servers" } else { "mcpServers" }
}
fn has(form: Form, text: &str) -> bool {
    match form {
        Form::Toml => text.lines().any(|l| l.trim() == HEAD),
        _ => serde_json::from_str::<Value>(text).is_ok_and(|v| !v[group(form)][NAME].is_null()),
    }
}
// The same settings with or without Rustle. Everything else stays.
fn edit(form: Form, text: &str, exe: &std::path::Path, on: bool) -> Result<String> {
    if form == Form::Toml {
        let mut out = vec![];
        let mut ours = false;
        for l in text.lines() {
            if l.trim_start().starts_with('[') {
                ours = l.trim() == HEAD;
            }
            if !ours {
                out.push(l);
            }
        }
        let mut out = out.join("\n").trim_end().to_owned();
        if on {
            // Text in single quotes needs no escapes, and a path never has one of these.
            out += &format!("\n\n{HEAD}\ncommand = '{}'\nargs = [\"--mcp\"]", exe.display());
        }
        return Ok(format!("{}\n", out.trim_start()));
    }
    let clean = text.trim_start_matches('\u{feff}');
    let mut v: Value = if clean.trim().is_empty() { json!({}) } else {
        serde_json::from_str(clean).map_err(|_| "Its settings file could not be read, so it was left alone.".to_string())?
    };
    let all = v.as_object_mut().ok_or("Its settings file has another form, so it was left alone.")?;
    let list = all.entry(group(form)).or_insert_with(|| json!({})).as_object_mut().ok_or("Its settings file has another form, so it was left alone.")?;
    if on {
        let mut own = json!({"command": exe, "args": ["--mcp"]});
        if form == Form::Code {
            own["type"] = "stdio".into();
        }
        list.insert(NAME.into(), own);
    } else {
        list.remove(NAME);
    }
    serde_json::to_string_pretty(&v).map_err(project::err)
}
impl App {
    pub fn set(&mut self, on: bool) -> Result<()> {
        let done: Vec<_> = self.files.iter().map(|f| self.write(f, on)).collect();
        done.into_iter().collect::<Result<()>>()?;
        self.on = on;
        Ok(())
    }
    fn write(&self, file: &std::path::Path, on: bool) -> Result<()> {
        let text = match fs::read_to_string(file) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e.to_string()),
        };
        let exe = std::env::current_exe().map_err(project::err)?;
        let new = edit(self.form, &text, &exe, on)?;
        if !text.is_empty() {
            let mut copy = file.as_os_str().to_owned();
            copy.push(".before-rustle");
            fs::write(copy, &text).map_err(project::err)?;
        }
        // Whole or not at all.
        let mut part = file.as_os_str().to_owned();
        part.push(format!(".{}.part", std::process::id()));
        fs::write(&part, new).map_err(project::err)?;
        fs::rename(&part, file).map_err(|e| {
            let _ = fs::remove_file(&part);
            e.to_string()
        })
    }
}
#[test]
fn one_app_is_one_row() {
    let dir = std::env::temp_dir().join(format!("rustle-apps-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let files = [dir.join("a.json"), dir.join("b.json")];
    fs::write(&files[0], "{\"theme\":1}").unwrap();
    let list = || gather(files.iter().map(|f| ("Claude", Form::Usual, f.clone())).chain([("Cursor", Form::Usual, dir.join("c.json"))]).collect());
    let mut all = list();
    assert!(all.len() == 2 && !all[0].on);
    all[0].set(true).unwrap();
    assert!(files.iter().all(|f| has(Form::Usual, &fs::read_to_string(f).unwrap())));
    assert!(list()[0].on && !list()[1].on);
    all[0].set(false).unwrap();
    assert!(!list()[0].on);
    let _ = fs::remove_dir_all(&dir);
}
#[test]
fn other_settings_stay() {
    let exe = std::path::Path::new(r"C:\Users\a b\Rustle.exe");
    let old = r#"{"theme":"dark","mcpServers":{"Roblox_Studio":{"command":"cmd.exe"}}}"#;
    let new = edit(Form::Usual, old, exe, true).unwrap();
    let v: Value = serde_json::from_str(&new).unwrap();
    assert!(has(Form::Usual, &new) && v["theme"] == "dark" && v["mcpServers"]["Roblox_Studio"]["command"] == "cmd.exe");
    assert_eq!(v["mcpServers"]["rustle"]["command"], exe.to_str().unwrap());
    let back: Value = serde_json::from_str(&edit(Form::Usual, &new, exe, false).unwrap()).unwrap();
    assert_eq!(back, serde_json::from_str::<Value>(old).unwrap());
    assert!(edit(Form::Usual, "{ // mine\n}", exe, true).is_err());
    assert!(has(Form::Code, &edit(Form::Code, "", exe, true).unwrap()));

    let old = "model = \"x\"\n\n[mcp_servers.node]\ncommand = \"node\"\n";
    let new = edit(Form::Toml, old, exe, true).unwrap();
    assert!(has(Form::Toml, &new) && new.contains(r"command = 'C:\Users\a b\Rustle.exe'"));
    assert_eq!(edit(Form::Toml, &new, exe, true).unwrap(), new);
    assert_eq!(edit(Form::Toml, &new, exe, false).unwrap(), old);
}
