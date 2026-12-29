use super::*;
use std::process::{Command, Stdio};
use theo_core::Edit;

pub(super) fn small(f: impl FnOnce(&mut Reader<'_>)) {
    let mut editor = Editor::new(Project::new("小さな絵".into(), 16, 16).unwrap());
    editor.edit(Edit::Add("選択中".into())).unwrap();
    f(&mut Reader {
        editor: &mut editor,
        connection: &mut Connection::default(),
        allow: true,
        busy: None,
        arrived: None,
        cache: &RefCell::default(),
        last: &RefCell::default(),
        generation: "test",
        revision: 0,
        whole: false,
        selected: vec![Id(Kind::Layer, 2)],
    });
}
fn proposal() -> Call {
    Call {
        name: "create_variant".into(),
        input: json!({"name":"夕方","edits":[
            {"op":"set","target":"Layer:2","field":"opacity","value":153,"seconds":null},
            {"op":"set","target":"Layer:2","field":"name","value":"夕暮れ","seconds":null}
        ]}),
    }
}
fn submit(r: &mut Reader<'_>, call: &Call) -> Result<Confirmation> {
    let body = call.input.to_string();
    if let Some(reply) = r.previous("1", &body)? {
        return Ok(reply);
    }
    let mut draft = r.draft()?;
    r.stage(&mut draft, call)?;
    let result = r.preview(&draft, Mode::Diff)?.to_string();
    r.commit(
        draft,
        Mode::Diff,
        Record {
            id: "1".into(),
            time: None,
            body,
            result,
        },
    )
}
#[test]
fn all_or_nothing() {
    small(|r| {
        let before = r.editor.project().clone();
        let mut call = proposal();
        r.allow = false;
        assert!(matches!(submit(r, &call), Err(Error::Denied)));
        r.allow = true;
        for busy in ["編集中", "保存中", "比較中"] {
            r.busy = Some(busy);
            assert!(submit(r, &call).is_err());
        }
        r.busy = None;
        for (key, value) in [
            ("target", "Layer:1"),
            ("op", "remove"),
            ("op", "expression"),
            ("field", "path"),
            ("field", "opacity"),
        ] {
            call = proposal();
            call.input["edits"][1][key] = json!(value);
            assert!(matches!(
                submit(r, &call),
                Err(Error::Failed { index: 2, .. })
            ));
            assert!(before.same_art(r.editor.project()));
            assert_eq!(before.revision, r.editor.project().revision);
        }
        r.editor
            .manual(vec![theo_core::Op::Set(
                r.selected[0].at("fixed"),
                Value::Bool(true),
            )])
            .unwrap();
        let fixed = r.editor.project().clone();
        assert!(submit(r, &proposal()).is_err());
        assert!(fixed.same_art(r.editor.project()));
        assert_eq!(fixed.revision, r.editor.project().revision);
    })
}
#[test]
fn propose_once_and_undo() {
    small(|r| {
        let before = r.editor.project().clone();
        let base = r.base();
        let first = submit(r, &proposal()).unwrap();
        assert_eq!(first, submit(r, &proposal()).unwrap());
        assert!(matches!(r.previous("1", "別の内容"), Err(Error::Reused)));
        let p = r.editor.project();
        assert_eq!(p.items(Kind::Variant).count(), 1);
        assert_eq!(before.layers(), p.layers());
        assert_eq!(before.workspace.selected, p.workspace.selected);
        assert_eq!(before.workspace.time, p.workspace.time);
        let id = r.arrived.unwrap();
        assert_eq!(
            p.read_value(&id.at("name")),
            Ok(Value::Text("外部の案　夕方".into()))
        );
        // 続けて頼まれた二つ目の案は、読み直さずに同じ base で置ける。
        assert_eq!(base, r.base());
        let diff = r.compare(&json!({"variant":id})).unwrap();
        assert_eq!(diff["changes"][0]["can_accept"], true);
        assert_eq!(diff["changes"][0]["fields"][0]["label"], "不透明度 60%");
        assert_eq!(
            diff["changes"][0]["fields"][0]["proposed"],
            json!(Value::Number(153.))
        );
        r.selected.clear();
        assert!(
            !r.compare(&json!({"variant":id}))
                .unwrap()
                .to_string()
                .contains("夕暮れ")
        );
        r.editor.undo();
        assert!(r.editor.project().variant(id).is_err());
        assert_eq!(before.layers(), r.editor.project().layers());
        *r.connection = Connection::default();
        assert_eq!(r.status("1", None).unwrap(), RequestStatus::Unknown);
    })
}
#[test]
fn conflict_after_manual_edit() {
    small(|r| {
        submit(r, &proposal()).unwrap();
        let base = r.base();
        r.editor.edit(Edit::Opacity(71)).unwrap();
        assert_ne!(base, r.base());
        let diff = r.compare(&json!({"variant":r.arrived})).unwrap();
        assert_eq!(diff["changes"][0]["conflict"], true);
        assert_eq!(diff["changes"][0]["can_accept"], false);
        assert_eq!(diff["changes"][1]["can_accept"], true);
    });
}
#[test]
fn partial_adoption() {
    small(|r| {
        submit(r, &proposal()).unwrap();
        let before = r.editor.project().clone();
        let id = r.arrived.unwrap();
        r.editor
            .accept(
                id,
                BTreeSet::from([1]),
                String::new(),
                &theo_core::Grant::manual(),
            )
            .unwrap();
        let layer = r.editor.project().layer(r.selected[0]).unwrap();
        assert_eq!(layer.opacity, 153);
        assert_eq!(layer.name, "選択中");
        r.editor.undo();
        assert_eq!(before.layers(), r.editor.project().layers());
    })
}

fn query(reader: &Reader<'_>, input: Json) -> Json {
    reader
        .read(&Call {
            name: "read_fields".into(),
            input,
        })
        .unwrap()
}
#[test]
fn scope_and_committed_values() {
    let mut e = Editor::new(Project::new("小さな絵".into(), 16, 16).unwrap());
    e.edit(Edit::Rename("見せない名前".into())).unwrap();
    e.edit(Edit::Opacity(173)).unwrap();
    e.edit(Edit::Add("非表示の目印".into())).unwrap();
    e.edit(Edit::Visible(false)).unwrap();
    e.edit(Edit::Add("選択中".into())).unwrap();
    e.edit(Edit::Opacity(91)).unwrap();
    let id = Id(Kind::Layer, e.project().workspace.selected);
    let reference = Id(Kind::Reference, 1);
    e.manual(vec![
        theo_core::Op::Create(
            theo_core::Item::new(reference, None)
                .with("path", Value::Text("資料の目印".into()))
                .with("name", Value::Text("資料名の目印".into())),
        ),
        theo_core::Op::Create(
            theo_core::Item::new(Id(Kind::Note, 1), None)
                .with("reference", Value::Ref(Some(reference)))
                .with("memo", Value::Text("メモの目印".into())),
        ),
    ])
    .unwrap();
    e.begin([3., 3.]).unwrap();
    let last = RefCell::default();
    let cache = RefCell::default();
    let mut reader = Reader {
        editor: &mut e,
        connection: &mut Connection::default(),
        allow: false,
        busy: None,
        arrived: None,
        selected: vec![id],
        whole: false,
        generation: "a",
        revision: 0,
        last: &last,
        cache: &cache,
    };
    let args = json!({"addresses":[id.at("opacity"),["Layer:1","name"],["Layer:1","opacity"],["Layer:2","name"],["Note:1","memo"],["Reference:1","path"],["Reference:1","name"]]});
    let reply = query(&reader, args.clone());
    assert_eq!(
        reply["fields"][0]["value"],
        json!(
            reader
                .editor
                .project()
                .read_value(&id.at("opacity"))
                .unwrap()
        )
    );
    assert!(
        reply["fields"].as_array().unwrap()[1..]
            .iter()
            .all(|x| x == "範囲外")
    );
    assert!(!reply.to_string().contains("見せない名前"));
    reader.selected.clear();
    let empty = query(&reader, args.clone());
    assert_ne!(reply["base"], empty["base"]);
    assert_eq!(empty["fields"][0], "範囲外");
    reader.whole = true;
    let all = query(&reader, args);
    assert!(all.to_string().contains("見せない名前"));
    assert!(!all.to_string().contains("目印"));
    assert!(
        all["fields"].as_array().unwrap()[3..]
            .iter()
            .all(|x| x == "範囲外")
    );
    e.finish(true);
}

// 別プロセスの標準入出力だけを使う。親の環境変数は変更しない。
#[test]
fn protocol_child() {
    let Ok(mode) = env::var("OUTSIDE_TEST_CLIENT") else {
        return;
    };
    let args = if mode == "mcp" {
        vec!["mcp"]
    } else {
        vec!["cli", "inspect_selection"]
    };
    command(args.into_iter().map(Into::into).collect());
}
fn client(dir: &Path, mode: &str, session: Option<&Session>, reader: &mut Reader<'_>) -> Json {
    use std::io::{BufRead, BufReader};
    let mut child = Command::new(env::current_exe().unwrap())
        .args(["--nocapture", "protocol_child"])
        .env("OUTSIDE_TEST_CLIENT", mode)
        .env("THEORENDERER_CONFIG", dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    if mode == "mcp" {
        let pipe = child.stdin.as_mut().unwrap();
        writeln!(pipe,"{}",json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{},"capabilities":{},"protocolVersion":"2025-11-25"}})).unwrap();
        writeln!(pipe,"{}",json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"inspect_selection","arguments":{}}})).unwrap();
    }
    let out = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        for line in BufReader::new(out)
            .lines()
            .map_while(std::result::Result::ok)
        {
            if let Some(start) = line.find('{')
                && let Ok(value) = serde_json::from_str::<Json>(&line[start..])
                && value["id"] != 1
            {
                let _ = tx.send(value);
            }
        }
    });
    let end = std::time::Instant::now() + Duration::from_secs(30);
    let result = loop {
        if let Some(s) = session {
            s.owner.as_ref().unwrap().poll(reader, Duration::ZERO);
        }
        if let Ok(value) = rx.recv_timeout(Duration::from_millis(2)) {
            break Some(value);
        }
        if std::time::Instant::now() >= end {
            break None;
        }
    };
    drop(child.stdin.take());
    if result.is_none() {
        let _ = child.kill();
    }
    child.wait().unwrap();
    thread.join().unwrap();
    let v = result.unwrap();
    if mode == "mcp" {
        v["result"]["structuredContent"].clone()
    } else {
        v
    }
}
#[test]
fn connection_lifetime() {
    let dir = crate::ui::tests::root().join(random().unwrap());
    fs::create_dir_all(&dir).unwrap();
    let mut editor = Editor::new(Project::new("小さな絵".into(), 16, 16).unwrap());
    editor.begin([2., 2.]).unwrap();
    let p = &editor.project().clone();
    let cache = RefCell::default();
    let last = RefCell::default();
    let mut r = Reader {
        editor: &mut editor,
        connection: &mut Connection::default(),
        allow: false,
        busy: None,
        arrived: None,
        selected: vec![Id(Kind::Layer, 1)],
        whole: false,
        generation: "a",
        revision: 0,
        last: &last,
        cache: &cache,
    };
    let denied = |v: Json| {
        assert!(v.get("error").is_some());
        assert!(v.get("selection").is_none())
    };
    denied(client(&dir, "cli", None, &mut r));
    let session = Session::connect(&dir, p, Default::default()).unwrap();
    let previous = fs::read(&session.file).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&session.file).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let reply = client(&dir, "cli", Some(&session), &mut r);
    assert_eq!(reply["selection"][0]["id"], "Layer:1");
    assert_eq!(reply, client(&dir, "mcp", Some(&session), &mut r));
    drop(session);
    assert!(!dir.join(FILE).exists());
    denied(client(&dir, "cli", None, &mut r));
    let other = Project::new("別の作品".into(), 16, 16).unwrap();
    let replacement = Session::connect(&dir, &other, Default::default()).unwrap();
    fs::write(&replacement.file, previous).unwrap();
    let mut next = Editor::new(other);
    r.editor = &mut next;
    denied(client(&dir, "mcp", Some(&replacement), &mut r));
    drop(replacement);
    assert!(!dir.join(FILE).exists());
    denied(client(&dir, "mcp", None, &mut r));
    fs::remove_dir(dir).unwrap();
}

#[test]
fn wait_for_a_short_save() {
    let start = Instant::now();
    let mut since = None;
    assert!(!hold(&mut since, false, start));
    assert!(hold(&mut since, true, start));
    assert!(hold(&mut since, true, start + HOLD / 2));
    // 長い保存では待たせ続けず、送り直すよう返す。
    assert!(!hold(&mut since, true, start + HOLD));
    assert!(!hold(&mut since, false, start + HOLD));
    assert!(hold(&mut since, true, start + HOLD * 2));
}
#[test]
fn names_as_on_screen() {
    let mut editor = Editor::new(Project::new("小さな絵".into(), 16, 16).unwrap());
    let ball = Id(Kind::Object, 1);
    let part = Id(Kind::Binding, 1);
    let material = Id(Kind::Material, 1);
    let ops = vec![
        theo_core::Op::Create(theo_core::Item::new(material, None)),
        theo_core::Op::Create(
            theo_core::Item::new(ball, Some(theo_core::FIRST))
                .with("name", Value::Text("月".into())),
        ),
        theo_core::Op::Create(
            theo_core::Item::new(part, Some(theo_core::FIRST))
                .with("object", Value::Ref(Some(ball)))
                .with("material", Value::Ref(Some(material))),
        ),
    ];
    editor.manual(ops).unwrap();
    let p = editor.project();
    assert_eq!(compare::name(p, part), "月の材質");
    assert_eq!(compare::name(p, material), "材質 1");
    assert_eq!(
        <Reader<'_> as Tool>::message(&Error::AppRequired),
        "アプリで作品を開き、「外部AIの接続設定」でつないでください"
    );
}

#[test]
fn hold_opacity_until_the_next_key() {
    small(|r| {
        let mut c = proposal();
        c.input["edits"] = json!([
            {"op":"key_hold","target":"Layer:2","field":"opacity","seconds":0,"value":180},
            {"op":"key_linear","target":"Layer:2","field":"opacity","seconds":1,"value":60}
        ]);
        submit(r, &c).unwrap();
        let a = r.selected[0].at("opacity");
        assert!(r.editor.project().keys(&a).is_empty());
        let p = r
            .editor
            .project()
            .variant(r.arrived.unwrap())
            .unwrap()
            .overlay()
            .unwrap();
        let mut cache = theo_core::Cache::default();
        for (t, v) in [(0.5, 180.), (1., 60.)] {
            let frame = theo_core::evaluate(&p, r.stage_id(), t.into(), &mut cache).unwrap();
            assert_eq!(frame.values[&a].value, Value::Number(v));
        }
    })
}

#[test]
fn connect_clock_and_refuse_a_loop_without_leaving_a_partial_wire() {
    small(|r| {
        r.whole = true;
        let stage = r.stage_id();
        r.editor
            .manual(
                ["time", "wave", "wave"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, op)| {
                        theo_core::Op::Create(
                            theo_core::Item::new(Id(Kind::Node, i as u64 + 1), Some(stage))
                                .with("op", Value::Choice(op.into())),
                        )
                    })
                    .collect(),
            )
            .unwrap();
        let wire = |from: &str, to: &str| json!({"op":"connect","target":to,"field":"clock","value":[from,"out"],"seconds":null});
        let mut c = proposal();
        let before = r.editor.project().revision;
        c.input["edits"] = json!([wire("Node:2", "Node:3"), wire("Node:3", "Node:2")]);
        assert!(matches!(submit(r, &c), Err(Error::Failed { index: 2, .. })));
        assert_eq!(r.editor.project().revision, before);
        c.input["edits"] = json!([wire("Node:1", "Node:2")]);
        submit(r, &c).unwrap();
        let p = r
            .editor
            .project()
            .variant(r.arrived.unwrap())
            .unwrap()
            .overlay()
            .unwrap();
        let mut cache = theo_core::Cache::default();
        let frame = theo_core::evaluate(&p, stage, 0.75.into(), &mut cache).unwrap();
        assert_eq!(
            frame.values[&Id(Kind::Node, 2).at("clock")].value,
            Value::Number(0.75)
        );
    });
}

#[test]
fn add_and_reorder_only_permitted_layers_then_undo_together() {
    small(|r| {
        let before = r.editor.project().layers().to_vec();
        let mut c = proposal();
        c.input["edits"] = json!([
            {"op":"move","target":"Layer:2","field":"below","value":"Layer:1","seconds":null},
            {"op":"add","target":"Layer:2","field":"Folder","value":"{}","seconds":null}
        ]);
        assert!(matches!(submit(r, &c), Err(Error::Failed { index: 1, .. })));
        r.whole = true;
        submit(r, &c).unwrap();
        let id = r.arrived.unwrap();
        assert_eq!(r.editor.project().layers(), before);
        r.editor
            .accept(
                id,
                BTreeSet::from([1, 2]),
                String::new(),
                &theo_core::Grant::manual(),
            )
            .unwrap();
        let layers = r.editor.project().layers();
        assert_eq!(layers[0].uid(), r.selected[0]);
        assert_eq!(layers[2].content, theo_core::Content::Folder);
        r.editor.undo();
        assert_eq!(r.editor.project().layers(), before);
        r.editor.edit(Edit::Move(0)).unwrap();
        assert!(
            r.editor
                .accept(
                    id,
                    BTreeSet::from([1]),
                    String::new(),
                    &theo_core::Grant::manual()
                )
                .is_err()
        );
    })
}

#[test]
fn invalid_edits_leave_the_drawing_and_pending_ideas_alone() {
    small(|r| {
        r.whole = true;
        let before = r.editor.project().clone();
        for bad in [
            json!({"op":"key_hold","target":"Layer:2","field":"opacity","value":12,"seconds":-1}),
            json!({"op":"connect","target":"Layer:2","field":"opacity","value":["Node:99","out"],"seconds":null}),
            json!({"op":"panel","target":"Layer:2","field":"panel_value","value":12,"seconds":null}),
            json!({"op":"move","target":"Layer:2","field":"above","value":1,"seconds":null}),
            json!({"op":"set","target":"Layer:2","field":"pixels","value":[[0,0,0,0,0,255]],"seconds":null}),
        ] {
            let mut c = proposal();
            c.input["edits"][1] = bad;
            assert!(matches!(submit(r, &c), Err(Error::Failed { index: 2, .. })));
            assert_eq!(r.editor.project().revision, before.revision);
            assert!(r.editor.project().same_art(&before));
        }
    });
}
