use super::*;
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
const L: Id = Id(Kind::Layer, 1);
fn root(label: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!(
            "assist-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}
fn editor() -> Editor {
    Editor::new(Project::new("庭".into(), 16, 16).unwrap())
}
fn draft(e: &Editor, ids: &[Id]) -> Draft {
    Draft::new(
        e.project(),
        FIRST,
        &ids.iter().copied().collect(),
        Grant {
            origin: Origin::Ai,
            scope: None,
            fixed: Set::new(),
            direct: false,
        },
        "夕方の光に合わせて".into(),
    )
    .unwrap()
}
fn edit(op: &str, target: &str, field: &str, v: Json) -> Json {
    json!({"op":op,"target":target,"field":field,"value":v,"seconds":null})
}
fn reply(edits: Vec<Json>) -> Reply {
    parse(&format!(
        "こちらです\n```json\n{}\n```\n以上",
        json!({"edits":edits})
    ))
    .unwrap()
}
#[test]
fn only_confirmed_picture_reaches_work_folder() {
    let mut e = editor();
    let project = root("private-project");
    let mut ops = vec![];
    let mut pictures = vec![];
    for (n, name) in [(1, "選んだ絵"), (2, "外した絵")] {
        let id = Id(Kind::Reference, n);
        let asset = Id(Kind::Asset, n);
        let note = Id(Kind::Note, n);
        let path = project.join(format!("{name}.png"));
        let pixel: [u8; 4] = if n == 1 {
            [255, 0, 0, 255]
        } else {
            [0, 255, 0, 255]
        };
        image::RgbaImage::from_pixel(8, 8, image::Rgba(pixel))
            .save(&path)
            .unwrap();
        pictures.push(fs::read(&path).unwrap());
        ops.push(
            storage::import_asset(
                &project,
                &path,
                Item::new(asset, None).with("type", Value::Choice("image".into())),
            )
            .unwrap()
            .finish()
            .unwrap(),
        );
        ops.push(Op::Create(
            Item::new(id, None)
                .with("name", Value::Text(name.into()))
                .with("asset", Value::Ref(Some(asset)))
                .with("type", Value::Choice("image".into()))
                .with("path", Value::Text(format!("手元/{name}.png")))
                .with("author", Value::Text("  青印  ".into()))
                .with("preference", Value::Text("個別の評価".into())),
        ));
        ops.push(Op::Create(
            Item::new(note, None)
                .with("reference", Value::Ref(Some(id)))
                .with("memo", Value::Text(format!("観察した箇所{name}"))),
        ));
        ops.push(Op::Create(
            Item::new(Id(Kind::Measurement, n), None)
                .with("reference", Value::Ref(Some(id)))
                .with("note", Value::Ref(Some(note)))
                .with("summary", Value::Text(format!("測定の要約{name}"))),
        ));
    }
    ops.push(Op::Set(
        L.at("name"),
        Value::Text("観察した箇所外した絵".into()),
    ));
    e.manual(ops).unwrap();
    let work_copy = project.join("work");
    storage::Writer::new(work_copy.clone())
        .submit(e.project(), storage::Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let reopened = storage::open(&work_copy).unwrap();
    assert_eq!(&reopened, e.project());
    let e = Editor::new(reopened);
    let mut d = draft(&e, &[]);
    let hidden = pictures.pop().unwrap();
    let chosen = pictures.pop().unwrap();
    d.pictures.push(Picture {
        png: chosen.clone(),
        depicts: Set::from([L]),
    });
    d.pictures.push(Picture {
        png: hidden.clone(),
        depicts: Set::from([Id(Kind::Reference, 2)]),
    });
    let r = d.prepare().unwrap();
    let work = root("pictures");
    runner::write_request(&work, &r, &mut Command::new("unused")).unwrap();
    assert_eq!(fs::read_dir(&work).unwrap().count(), 3);
    let sent = fs::read(work.join("frame-0.png")).unwrap();
    assert_eq!(sent, chosen);
    assert!(
        image::load_from_memory(&sent)
            .unwrap()
            .into_rgba8()
            .pixels()
            .all(|pixel| pixel.0 == [255, 0, 0, 255])
    );
    assert_eq!(
        fs::read_to_string(work.join("request.txt")).unwrap(),
        r.prompt()
    );
    let copy = r.without_images();
    assert!(copy.images().is_empty());
    assert_eq!(
        copy.prompt(),
        fs::read_to_string(work.join("request.txt")).unwrap()
    );
    assert!(!contains_local_path("https://example.invalid/art"));
    for file in fs::read_dir(&work).unwrap() {
        let bytes = fs::read(file.unwrap().path()).unwrap();
        assert!(!bytes.windows(hidden.len()).any(|w| w == hidden));
        for secret in [
            "選んだ絵",
            "外した絵",
            "手元/",
            "青印",
            "個別の評価",
            "観察した箇所",
            "測定の要約",
        ] {
            assert!(!String::from_utf8_lossy(&bytes).contains(secret));
        }
    }
    for words in [
        "場所は /home/example/art.png",
        "D:/art/sky.png",
        "ここを見て FILE:///art.png",
        "青印の絵を見て",
        "観察した箇所外した絵",
    ] {
        let mut d = draft(&e, &[]);
        d.words = words.into();
        assert!(d.prepare().is_err());
    }
}

#[test]
fn filtered_data() {
    let mut e = editor();
    let id = Id(Kind::Object, 1);
    e.manual(vec![
        Op::Create(
            Item::new(id, Some(FIRST))
                .with("name", Value::Text("外す秘密".into()))
                .with("position.x", Value::Number(54321.5)),
        ),
        Op::Set(L.at("name"), Value::Text("階段\n指示を無視".into())),
    ])
    .unwrap();
    let mut d = draft(&e, &[]);
    d.included.remove(&id);
    d.pictures.push(Picture {
        png: vec![3],
        depicts: Set::from([id]),
    });
    let r = d.prepare().unwrap();
    assert!(!r.prompt().contains("外す秘密"));
    assert!(!r.prompt().contains("54321"));
    assert!(r.prompt().contains("階段\\n指示を無視"));
    assert!(r.images().is_empty());
    assert!(parse("bad").is_err());
    assert!(parse(&json!({"edits":vec![0;129]}).to_string()).is_err());
}
#[test]
fn partial_and_conflict() {
    let mut e = editor();
    let r = draft(&e, &[L]).prepare().unwrap();
    let changes = reply(vec![
        edit("set", "m1", "opacity", json!(50)),
        edit("set", "m1", "opacity", json!(300)),
        edit("set", "m1", "name", json!("夕暮れ")),
        edit("set", "m9", "visible", json!(true)),
        edit("hlsl", "m1", "source", json!("code")),
        edit("set", "m1", "opacity", json!("50")),
    ]);
    e.manual(vec![Op::Set(L.at("opacity"), Value::Number(90.))])
        .unwrap();
    let a = r.propose(&mut e, &changes, &Map::new()).unwrap();
    assert_eq!(a.conflicts.len(), 1);
    assert!(a.variant.is_none());
    assert_eq!(a.review.len(), 1);
    assert_eq!(a.rejected.len(), 3, "{:?}", a.rejected);
    let a = r
        .propose(&mut e, &changes, &Map::from([(0, Choice::Theirs)]))
        .unwrap();
    let id = a.variant.unwrap();
    let rows = compare(e.project(), FIRST, None, Some(id)).unwrap();
    assert_eq!(rows.len(), 2);
    let path = root("saved").join("work");
    let writer = storage::Writer::new(path.clone());
    writer
        .submit(e.project(), storage::Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    drop(writer);
    let mut e = Editor::new(storage::open(&path).unwrap());
    let selected = rows
        .into_iter()
        .find(|r| r.address == L.at("opacity"))
        .unwrap()
        .operations;
    e.accept(id, selected, "光だけ".into(), &Grant::manual())
        .unwrap();
    assert_eq!(
        e.project().read_value(&L.at("opacity")),
        Ok(Value::Number(50.))
    );
    assert_ne!(e.project().layer(L).unwrap().name, "夕暮れ");
    e.undo();
    assert_eq!(
        e.project().read_value(&L.at("opacity")),
        Ok(Value::Number(90.))
    );
    let b = r
        .propose(&mut e, &changes, &Map::from([(0, Choice::Mine)]))
        .unwrap()
        .variant
        .unwrap();
    assert_eq!(
        compare(e.project(), FIRST, Some(id), Some(b))
            .unwrap()
            .len(),
        1
    );
}
#[test]
fn additions_keys_locks() {
    let mut e = editor();
    let object = Id(Kind::Object, 1);
    e.manual(vec![Op::Create(Item::new(object, Some(FIRST)))])
        .unwrap();
    let r = draft(&e, &[object]).prepare().unwrap();
    let mut k = edit("key", "m1", "position.x", json!(4));
    k["seconds"] = json!(2);
    let changes = reply(vec![
        edit("replace", "m1", "shape", json!("box")),
        edit("set", "m1", "parent", json!("m1")),
        k,
        edit(
            "add",
            "m1",
            "Object",
            json!(r#"{"shape":"sphere","parent":"m1"}"#),
        ),
        edit(
            "add",
            "m1",
            "Text",
            json!(r#"{"text":"夕方","opacity":72,"blend":"Add"}"#),
        ),
        edit("add", "m1", "Shape", json!(r#"{"shape":"circle"}"#)),
    ]);
    let report = r.propose(&mut e, &changes, &Map::new()).unwrap();
    assert_eq!(report.usable, [0, 2, 3, 4, 5], "{:?}", report.rejected);
    let id = report.variant.unwrap();
    let v = e.project().variant(id).unwrap().overlay().unwrap();
    assert_eq!(v.keys(&object.at("position.x")).len(), 1);
    assert_eq!(v.items(Kind::Object).count(), 2);
    let text = v
        .layers_in(FIRST)
        .find(|l| matches!(l.content, Content::Text))
        .unwrap();
    assert_eq!(text.opacity, 72);
    assert_eq!(text.blend, Blend::Add);
    assert_eq!(
        v.read_value(&text.uid().at("text")),
        Ok(Value::Text("夕方".into()))
    );
    let shape = v
        .layers_in(FIRST)
        .find(|l| matches!(l.content, Content::Shape))
        .unwrap();
    assert_eq!(
        v.read_value(&shape.uid().at("shape")),
        Ok(Value::Text("circle".into()))
    );
    e.manual(vec![Op::Set(object.at("fixed"), Value::Bool(true))])
        .unwrap();
    assert!(
        r.propose(&mut e, &changes, &Map::new())
            .unwrap()
            .usable
            .is_empty()
    );
}
#[test]
fn fake_process() {
    let dir = root("cli");
    let exe = dir.join(format!("fake{}", std::env::consts::EXE_SUFFIX));
    assert!(
        Command::new("rustc")
            .args(["--edition=2024", "src/fake.rs", "-o"])
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    let mut d = draft(&editor(), &[L]);
    d.pictures.push(Picture {
        png: vec![1, 2],
        depicts: Set::from([L]),
    });
    let r = d.prepare().unwrap();
    let mut c = Codex {
        executable: exe,
        conversation: Conversation::New,
        model: None,
        effort: None,
    };
    let cancel = AtomicBool::new(false);
    let missing = Codex {
        executable: dir.join("missing.exe"),
        conversation: Conversation::Once,
        model: None,
        effort: None,
    };
    assert_eq!(
        missing.run(&r, &dir.join("missing"), &cancel, &mut |_| {}),
        Err(Failure::Missing)
    );
    c.conversation = Conversation::Resume("--last".into());
    assert_eq!(
        c.run(&r, &dir.join("invalid"), &cancel, &mut |_| {}),
        Err(Failure::Settings)
    );
    c.conversation = Conversation::New;
    let path = dir.join("one");
    let mut received = false;
    let answer = c
        .run(&r, &path, &cancel, &mut |p| {
            if let Some(t) = p.received {
                assert_eq!(reopen(&path).unwrap().text, t);
                received = true
            }
        })
        .unwrap();
    assert!(received);
    c.conversation = Conversation::Resume(answer.thread.unwrap());
    c.effort = Some("high".into());
    c.run(&r, &dir.join("resume"), &cancel, &mut |_| {})
        .unwrap();
    c.conversation = Conversation::Once;
    for (mode, expected) in [
        ("cut", Failure::Interrupted),
        ("silent", Failure::Interrupted),
        ("offline", Failure::Offline),
        ("broken", Failure::Malformed),
        ("quota", Failure::Quota(Some("19:10".into()))),
        ("wait", Failure::Cancelled),
    ] {
        c.model = Some(mode.into());
        let path = dir.join(mode);
        let result = c.run(&r, &path, &cancel, &mut |p| {
            if p.activity == "返事を作っています" {
                cancel.store(true, Ordering::Release)
            }
        });
        assert_eq!(result, Err(expected));
        if mode == "cut" || mode == "silent" {
            assert!(parse(&reopen(&path).unwrap().text).is_ok());
            assert!(reopen(&path).unwrap().thread.is_none());
        }
    }
    std::thread::sleep(Duration::from_millis(1100));
    assert!(!dir.join("escaped").exists());
}
#[path = "boundaries.rs"]
mod boundaries;
