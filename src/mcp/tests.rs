use super::*;

fn studio() -> Studio {
    let mut s = Studio::new(None);
    s.p = Project::blank();
    s
}
fn call(s: &mut Studio, tool: &str, args: Value) -> Result<Value> {
    let step = s.ai_call(tool, &args)?;
    let start = Instant::now();
    let done = match step {
        Step::Done(v) => v,
        Step::Later(mut work) => loop {
            if let Some(r) = work(s) {
                break r?;
            }
            assert!(start.elapsed().as_secs() < 60, "{tool} never ends");
            std::thread::sleep(Duration::from_millis(5));
        },
    };
    Ok(done)
}
fn ok(s: &mut Studio, tool: &str, args: Value) -> Value {
    call(s, tool, args).unwrap_or_else(|e| panic!("{tool}: {e}"))
}
#[test]
fn an_ai_builds_a_beat() {
    let mut s = studio();
    ok(&mut s, "set_song", json!({"bpm": 142, "bars": 8}));
    let v = ok(&mut s, "add_track", json!({"name": "Drums", "instrument": "Trap Kit", "level_db": -4}));
    assert_eq!(v["level_db"], -4.);
    let v = ok(&mut s, "write_notes", json!({
        "track": "drums", "grid": {"kick": "X..x..X.|..x.....", "Snare": "....X...", "42": "x.x.5.x.", "open hat": "..............x."}, "play_until": 128,
    }));
    assert_eq!((v["length"].as_f64(), v["clips_with_it"].as_u64()), (Some(16.), Some(8)), "{v}");
    ok(&mut s, "add_track", json!({"name": "808", "instrument": "Night Piano"}));
    ok(&mut s, "write_notes", json!({"track": 2, "length": 32, "notes": [[0, "C2", 6, 0.9], [8, 36, 4], {"at": 16, "key": "Eb2", "len": 8, "vel": 100}], "play_at": [0, 32, 64, 96]}));
    assert_eq!(s.p.tracks[1].patterns[0].iter().map(|n| n.key).collect::<Vec<_>>(), [36, 36, 39]);
    assert!((s.p.tracks[1].patterns[0][2].vel - 100. / 127.).abs() < 1e-3);
    ok(&mut s, "add_effect", json!({"track": "808", "effect": "Compressor", "settings": {"Threshold": "-20 dB", "Ratio": 4}, "mix": 0.8}));
    let v = ok(&mut s, "get_effect", json!({"track": "808", "effect": "Compressor"}));
    assert!(v["settings"]["Threshold"].as_str().unwrap().starts_with("-20.0 dB"), "{v}");
    ok(&mut s, "set_effect", json!({"track": "808", "effect": 1, "sidechain_from": "Drums"}));
    assert!(s.p.tracks[0].routing.sends.iter().any(|e| e.0 == 1 && e.2));
    ok(&mut s, "add_track", json!({"name": "Space", "bus": true}));
    ok(&mut s, "add_effect", json!({"track": "Space", "effect": "Reverb"}));
    ok(&mut s, "route", json!({"from": "808", "to": "Space", "level_db": -12}));
    ok(&mut s, "automate", json!({"track": "808", "target": "Volume", "points": [[0, -20], [32, 0]]}));
    ok(&mut s, "automate", json!({"track": "Space", "effect": "Reverb", "target": "Mix", "points": [[0, 0.1], [64, "60%"]]}));
    ok(&mut s, "add_effect", json!({"track": "master", "effect": "Limiter"}));
    let v = ok(&mut s, "make_idea", json!({"part": "Melody", "style": "Trap", "key": "C", "scale": "Minor", "bars": 4}));
    assert!(v["notes"].as_u64() > Some(2), "{v}");
    let v = ok(&mut s, "measure", json!({"from": 0, "to": 64}));
    assert!(v["mix"]["lufs"].as_f64().unwrap() > -40. && v["tracks"].as_array().unwrap().len() == 4, "{v}");
    // The master belongs to what is heard.
    let loud = v["mix"]["lufs"].as_f64().unwrap();
    ok(&mut s, "edit_track", json!({"track": "master", "level_db": -20}));
    let v = ok(&mut s, "measure", json!({"from": 0, "to": 64}));
    assert!(v["mix"]["lufs"].as_f64().unwrap() < loud - 10., "{v}");
    let v = ok(&mut s, "get_track", json!({"track": "808"}));
    assert_eq!(v["patterns"][0]["notes"].as_array().unwrap().len(), 3);
    assert_eq!(v["automation"][0]["target"], "Volume");
    s.p.validate().unwrap();
}
#[test]
fn a_mistake_changes_nothing() {
    let mut s = studio();
    ok(&mut s, "add_track", json!({"name": "Keys", "instrument": "Soft Rhodes"}));
    let print = |s: &Studio| bincode::serialize(&s.p).unwrap();
    let before = print(&s);
    for (tool, args) in [
        ("write_notes", json!({"track": "Keys", "notes": [[0, 60], [4, 900]]})),
        ("write_notes", json!({"track": "Nobody", "notes": []})),
        ("write_notes", json!({"track": 1, "grid": {"kick": "x?"}})),
        ("write_notes", json!({"track": 1, "pattern": 7, "notes": []})),
        ("add_track", json!({"name": "B", "instrument": "No such thing"})),
        ("add_track", json!({"name": "B", "instrument": "Soft Rhodes", "level_db": 40})),
        ("add_effect", json!({"track": 1, "effect": "Compressor", "settings": {"Ratio": 9000}})),
        ("add_effect", json!({"track": 1, "effect": "Compressor", "settings": {"Colour": 1}})),
        ("arrange", json!({"track": 1, "clips": [{"at": -4}]})),
        ("set_song", json!({"bpm": 120, "bars": 0})),
        ("route", json!({"from": 1, "to": 1})),
        ("edit_clip", json!({"track": 1, "clip": 5})),
        ("do_all", json!({"steps": [{"tool": "set_song", "args": {"bpm": 90}}, {"tool": "delete_track", "args": {"track": 9}}]})),
        ("do_all", json!({"steps": [{"tool": "set_song", "args": {"bpm": 90}}, {"tool": "export", "args": {"path": "C:\\x.wav"}}]})),
        ("settings", json!({"set": {"ffmpeg": "C:\\bad.exe"}})),
        ("nothing", json!({})),
    ] {
        assert!(call(&mut s, tool, args.clone()).is_err(), "{tool} {args}");
        assert!(before == print(&s), "{tool} {args} left something behind");
    }
}
#[test]
fn clips_are_cut_and_copied() {
    let mut s = studio();
    ok(&mut s, "do_all", json!({"steps": [
        {"tool": "add_track", "args": {"name": "Keys", "instrument": "Soft Rhodes"}},
        {"tool": "write_notes", "args": {"track": "Keys", "notes": [[0, 60], [20, 64]]}},
        {"tool": "arrange", "args": {"track": "Keys", "clips": [{"at": 0, "times": 2}, 128]}},
    ]}));
    assert_eq!(s.p.tracks[0].clips.iter().map(|c| (c.at, c.len)).collect::<Vec<_>>(), [(0., 32.), (32., 32.), (128., 32.)]);
    assert_eq!(s.p.bars, 10.max(s.p.bars));
    let v = ok(&mut s, "edit_clip", json!({"track": 1, "clip": 1, "split_at": 8}));
    assert_eq!(v["clips"][3]["offset"], 8.);
    ok(&mut s, "edit_clip", json!({"track": 1, "clip": 1, "delete": true}));
    let v = ok(&mut s, "duplicate_track", json!({"track": 1}));
    assert_eq!(v["name"], "Keys copy");
    ok(&mut s, "edit_track", json!({"track": 2, "parent": "Keys"}));
    assert_eq!(s.p.tracks[1].routing.parent, Some(0));
    let v = ok(&mut s, "edit_track", json!({"track": 2, "parent": "none", "sound": {"swing": 0.2}}));
    assert!(v["parent"].is_null());
}
#[test]
fn songs_are_written_to_files() {
    let dir = std::env::temp_dir().join(format!("rustle-mcp-{}", std::process::id()));
    let mut s = studio();
    ok(&mut s, "add_track", json!({"name": "Keys", "instrument": "Soft Rhodes"}));
    ok(&mut s, "write_notes", json!({"track": 1, "notes": [[0, 60, 4]], "play_at": [0]}));
    (s.changed, s.dirty) = (false, true);
    assert!(call(&mut s, "new_song", json!({"title": "Other", "folder": dir})).unwrap_err().contains("save_song"));
    let song = dir.join("One").join("One.rustle");
    ok(&mut s, "save_song", json!({"path": song}));
    assert!(call(&mut s, "export", json!({"path": song})).is_err());
    let wav = dir.join("mix.wav");
    ok(&mut s, "export", json!({"path": wav, "to": 16}));
    assert!(fs::metadata(&wav).unwrap().len() > 50_000);
    assert!(call(&mut s, "export", json!({"path": wav, "to": 16})).unwrap_err().contains("overwrite"));
    ok(&mut s, "export_midi", json!({"path": dir.join("notes.mid")}));
    let v = ok(&mut s, "add_audio", json!({"path": wav, "at": 32}));
    assert_eq!(v["added"][0]["instrument"], "audio");
    ok(&mut s, "song_notes", json!({"text": "First verse"}));
    assert!(ok(&mut s, "song_notes", json!({}))["text"].as_str().unwrap().contains("First verse"));
    s.changed = false;
    let v = ok(&mut s, "new_song", json!({"title": "Two: nice?", "folder": dir, "bpm": 99}));
    assert_eq!((v["bpm"].as_f64(), v["tracks"].as_array().unwrap().len()), (Some(99.), 0));
    assert!(dir.join("Two  nice").is_dir());
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn apps_get_proper_answers() {
    let call = |tool: &str, a: &Value| if a["bad"] == true { Err("No".to_string()) } else if tool == "look" { Ok(json!({"picture": "AAAA", "text": {}})) } else { Ok(json!({"tool": tool})) };
    let ask = |v: Value| respond(&v.to_string(), &call);
    let v = ask(json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}})).unwrap();
    assert_eq!((&v["id"], &v["result"]["protocolVersion"]), (&json!(0), &json!("2025-06-18")));
    assert!(ask(json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none());
    let v = ask(json!({"jsonrpc": "2.0", "id": "a", "method": "tools/list"})).unwrap();
    let tools = v["result"]["tools"].as_array().unwrap();
    let mut names: Vec<_> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), tools.len());
    for t in tools {
        let p = t["inputSchema"]["properties"].as_object().unwrap();
        assert!(t["inputSchema"]["required"].as_array().unwrap().iter().all(|k| p.contains_key(k.as_str().unwrap())), "{t}");
    }
    let run = |args: Value, name: &str| ask(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": args}})).unwrap();
    assert_eq!(run(json!({}), "get_song")["result"]["isError"], false);
    assert_eq!(run(json!({"bad": true}), "get_song")["result"]["isError"], true);
    assert_eq!(run(json!({}), "look")["result"]["content"][0]["type"], "image");
    assert_eq!(run(json!({}), "fly")["error"]["code"], -32602);
    assert_eq!(ask(json!({"id": 2, "method": "odd"})).unwrap()["error"]["code"], -32601);
    assert_eq!(respond("{", &call).unwrap()["error"]["code"], -32700);
}
// Only those who know the word get in.
#[test]
fn strangers_stay_outside() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = listener.local_addr().unwrap();
    let (tx, rx) = channel::<Ask>();
    std::thread::spawn(move || {
        let ctx = egui::Context::default();
        for s in listener.incoming().take(2) {
            serve(s.unwrap(), "secret", &true.into(), &tx, &ctx);
        }
    });
    let say = |first: &str| {
        let mut out = TcpStream::connect(at).unwrap();
        let _ = out.write_all(format!("{first}\n{}\n", json!({"tool": "ping"})).as_bytes());
        line(&mut BufReader::new(out))
    };
    assert_eq!(say("POST / HTTP/1.1"), None);
    assert!(say("secret").unwrap().contains("ok"));
    assert!(rx.try_recv().is_err());
}
#[test]
fn a_mistake_leaves_nothing_selected_that_is_gone() {
    let mut s = studio();
    ok(&mut s, "add_track", json!({"name": "Bass", "instrument": "Soft Rhodes"}));
    let many: Vec<_> = (0..50_001).map(|k| json!([k % 16, 40])).collect();
    assert!(call(&mut s, "write_notes", json!({"track": 1, "pattern": 2, "notes": many})).is_err());
    assert!(s.pat < s.p.tracks[s.sel].patterns.len());
}
