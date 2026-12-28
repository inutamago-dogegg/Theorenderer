use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
fn path() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
    fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap().join(format!(
        "past-{}-{:?}-{}",
        std::process::id(),
        thread::current().id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}
fn art(colors: &[u8]) -> Project {
    let mut p = Project::new("空".into(), 256, 64).unwrap();
    p.layers[0].tiles = colors
        .iter()
        .enumerate()
        .map(|(i, &c)| (i as u64, Arc::new(vec![[c, 0, 0, 255]; 4096])))
        .collect();
    p
}
fn clock(root: &Path, p: &Project) -> (Recorder, Arc<AtomicU64>) {
    let time = Arc::new(AtomicU64::new(1000));
    let copy = time.clone();
    (
        Recorder::new(
            root.into(),
            Some(p.clone()),
            Options {
                now: Arc::new(move || copy.load(Ordering::SeqCst)),
                ..Default::default()
            },
        ),
        time,
    )
}
fn create(root: &Path, p: &Project) -> Result<Writer> {
    let w = Writer::new(root.into());
    w.submit(p, Mode::Create).recv().unwrap()?;
    Ok(w)
}
#[test]
fn timing_and_shared_pixels() -> Result<()> {
    let root = path();
    let p = art(&[1, 1]);
    drop(create(&root, &p)?);
    let (w, _) = Writer::open(root.clone())?;
    assert!(w.past().list()?.is_empty());
    w.rename("青")?;
    w.submit(&p, Mode::WorkspaceOnly).recv().unwrap()?;
    drop(w);
    assert!(!root.join("history").exists() && !root.join("history-tiles").exists());
    let (mut r, time) = clock(&root, &p);
    let mut q = art(&[1, 2]);
    r.record(&q, Reason::Auto)?;
    let list = r.past.list()?;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].reason, Some(Reason::Opened));
    assert_eq!(tiles::count(&root)?, 1);
    time.fetch_add(600_001, Ordering::SeqCst);
    r.record(&q, Reason::Auto)?;
    assert_eq!(tiles::count(&root)?, 2);
    assert_eq!(r.past.list()?.len(), 2);
    r.record(&q, Reason::Saved)?;
    q.workspace.zoom = 2.;
    q.name = "夕焼け".into();
    q.revision += 1;
    q.project_id.push('x');
    r.record(&q, Reason::Saved)?;
    let list = r.past.list()?;
    assert_eq!(list.len(), 3);
    q.next = 50;
    q.issued.insert(Kind::Object, 45);
    q.workspace.selected = 49;
    let old = r.past.read(&list[0].id, &q)?;
    let again = r.past.read(&list[0].id, &q)?;
    assert!(Arc::ptr_eq(
        &old.layers[0].tiles[&0],
        &again.layers[0].tiles[&0]
    ));
    assert_eq!((old.next, old.issued[&Kind::Object]), (50, 45));
    assert_eq!((old.workspace.selected, old.workspace.zoom), (1, 2.));
    assert_eq!((old.name, old.project_id), (q.name, q.project_id));
    assert!(list.iter().any(|e| e.reason == Some(Reason::Saved)));
    Ok(())
}
#[test]
fn receipt_and_copy() -> Result<()> {
    let root = path();
    let p = art(&[1]);
    let w = create(&root, &p)?;
    let changed = |c| {
        let mut q = art(&[c]);
        q.project_id.clone_from(&p.project_id);
        q
    };
    w.submit(&changed(2), Mode::Recovery).recv().unwrap()?;
    let past = w.past();
    w.submit(&changed(3), Mode::Save).recv().unwrap()?;
    // 返事の後すぐ閉じても、残し終わるまで待つので、開き直せて前の形も揃う。
    drop(w);
    drop(Writer::open(root.clone())?);
    let first = past
        .list()?
        .into_iter()
        .find(|e| e.reason == Some(Reason::Opened))
        .unwrap();
    for c in 4..8 {
        save(&root, &changed(c), Mode::Save, |_| Ok(()))?;
    }
    assert!(past.read(&first.id, &p)?.same_art(&p));
    let (dest, _) = duplicate(&root, "空")?;
    let (copy, state) = Writer::open(dest)?;
    let old = copy.past().read(&first.id, &state.project)?;
    assert_ne!(old.project_id, p.project_id);
    assert_eq!(old.project_id, state.project.project_id);
    assert!(old.same_art(&p));
    Ok(())
}
#[test]
fn failure_is_separate() -> Result<()> {
    for name in ["history", "history-tiles"] {
        let root = path();
        let p = art(&[1]);
        let w = create(&root, &p)?;
        fs::write(root.join(name), b"x")?;
        let q = p.preview_opacity(120);
        w.submit(&q, Mode::Save).recv().unwrap()?;
        assert!(open(&root)?.same_art(&q));
        w.past().work.wait();
        assert!(w.take_past_notice().is_some());
        assert!(w.take_past_notice().is_none());
        assert!(w.keep(&q, Reason::BeforeAi).recv().unwrap().is_err());
    }
    Ok(())
}

#[test]
fn parts_and_variant() -> Result<()> {
    use Value::*;
    let root = path();
    let mut e = Editor::new(art(&[31]));
    let asset = Id(Kind::Asset, 1);
    let reference = Id(Kind::Reference, 1);
    let object = Id(Kind::Object, 1);
    let mut text = Layer::screen(2, FIRST, "題".into(), Content::Text);
    text.values.insert("text".into(), Text("海".into()));
    let line = Line {
        style: Default::default(),
        id: 1,
        points: vec![drawing::point([1., 2.], 2.)],
        closed: false,
        fill: None,
        ink: Ink {
            version: 1,
            tip: "画像".into(),
            image: Some(asset),
            color: [255; 4],
            spacing: 1.,
            pressure: vec![[0., 0.], [1., 1.]],
            scatter: 0.,
            mix: 0.,
            seed: 1,
        },
    };
    e.manual(vec![
        Op::Asset(
            Item::new(asset, None).with("type", Choice("image".into())),
            Arc::new(vec![1, 2, 3]),
        ),
        Op::Create(
            Item::new(reference, None)
                .with("asset", Ref(Some(asset)))
                .with("source", Text("海辺".into())),
        ),
        Op::Create(
            Item::new(Id(Kind::Note, 1), None)
                .with("reference", Ref(Some(reference)))
                .with("memo", Text("夕方".into())),
        ),
        Op::Create(Item::new(object, Some(FIRST))),
        Op::Layer(Box::new(text), 1),
        Op::Layer(
            Box::new(Layer::screen(
                3,
                FIRST,
                "波".into(),
                Content::Vector(vec![line]),
            )),
            2,
        ),
        Op::PutKey(Key::new(1, object.at("position.y"), 0.0.into(), Number(3.))),
        Op::PutKey(Key::new(
            2,
            Id(Kind::Layer, 1).at("opacity"),
            0.0.into(),
            Number(0.5),
        )),
    ])
    .unwrap();
    let grant = Grant {
        origin: Origin::Ai,
        direct: false,
        ..Grant::manual()
    };
    let batch = e.project().batch(
        grant.origin,
        vec![Op::PatchTiles(
            Id(Kind::Layer, 1),
            art(&[55]).layers[0].tiles.clone(),
        )],
    );
    e.propose(Item::new(Id(Kind::Variant, 1), Some(FIRST)), batch, &grant)
        .unwrap();
    let p = e.project();
    let w = create(&root, p)?;
    w.keep(p, Reason::BeforeAi).recv().unwrap()?;
    let past = w.past();
    let id = past.list()?.remove(0).id;
    let q = past.read(&id, p)?;
    assert!(p.same_art(&q));
    assert!(past.used_assets()?.contains(&digest(&[1, 2, 3])));
    assert_eq!(tiles::count(&root)?, 2);
    // 今の作品から外しても、前の形が使う素材は「使っていない素材」に出さない。
    let plain = art(&[31]);
    let mut plain = Project {
        project_id: p.project_id.clone(),
        ..plain
    };
    plain.issued.clone_from(&p.issued);
    for _ in 0..2 {
        w.submit(&plain, Mode::Save).recv().unwrap()?;
    }
    past.work.wait();
    assert!(Editor::new(plain).loose_assets(&root, false)?.is_empty());
    assert!(past.read(&id, p)?.same_art(p));
    drop(w);
    let (dest, _) = duplicate(&root, "海")?;
    let (w, state) = Writer::open(dest)?;
    let q = w.past().read(&id, &state.project)?;
    assert_eq!(q.project_id, state.project.project_id);
    assert_eq!(q.name, state.project.name);
    let v = q.variant(Id(Kind::Variant, 1)).unwrap();
    assert_eq!(v.base.project_id, q.project_id);
    assert_eq!(v.overlay().unwrap().layers[0].pixel(0, 0), [55, 0, 0, 255]);
    Ok(())
}

fn stop(at: Stage) -> impl FnMut(Stage) -> Result<()> {
    move |step| {
        if step == at {
            Err(Error::other("中断"))
        } else {
            Ok(())
        }
    }
}
fn baseline() -> Result<(PathBuf, Project, Project)> {
    let root = path();
    let p = art(&[1]);
    let q = p.preview_opacity(99);
    save(&root, &p, Mode::Create, |_| Ok(()))?;
    save(&root, &q, Mode::Recovery, |_| Ok(()))?;
    Ok((root, p, q))
}
fn reopen(root: &Path, p: &Project, q: &Project) -> Result<()> {
    let (w, state) = Writer::open(root.into())?;
    assert!(open(root)?.same_art(p) && state.project.same_art(q) && recover(root)?.same_art(q));
    let past = w.past();
    let list = past.list()?;
    assert!(!list.is_empty());
    for entry in list {
        past.read(&entry.id, p)?;
    }
    Ok(())
}
#[test]
fn interrupted_point() -> Result<()> {
    for at in [
        Stage::BeforePack,
        Stage::AfterPack,
        Stage::BeforePoint,
        Stage::AfterPoint,
    ] {
        let (root, p, q) = baseline()?;
        let (mut r, _) = clock(&root, &p);
        r.record(&p, Reason::Auto)?;
        assert!(
            r.record_with(&art(&[2]), Reason::Saved, None, &mut stop(at))
                .is_err()
        );
        drop(r);
        reopen(&root, &p, &q)?;
    }
    Ok(())
}
#[test]
fn proposals_left_behind_survive_pruning() -> Result<()> {
    use crate::{Editor, Grant, Item, Op, Origin, Value};
    let root = path();
    let old = Project::new("灯台".into(), 64, 64).unwrap();
    drop(create(&root, &old)?);
    let (mut r, time) = clock(&root, &old);
    let mut e = Editor::new(old.clone());
    let mut left_ids = vec![];
    // 同じ日に二度、別の場面に置いた案を残して戻す。
    for _ in 0..2 {
        let stage = e.project().next_id(Kind::Stage);
        e.manual(vec![Op::Create(Item::new(stage, None))]).unwrap();
        let id = e.project().next_id(Kind::Variant);
        e.propose(
            Item::new(id, Some(stage)).with("name", Value::Text("夕方".into())),
            e.project().batch(Origin::Screen, vec![]),
            &Grant::manual(),
        )
        .unwrap();
        time.fetch_add(60_000, Ordering::SeqCst);
        let before = e.project().clone();
        let left = e.restore_past(old.clone()).unwrap();
        r.record_named(&before, Reason::BeforeRestore, left_name(&left))?;
        time.fetch_add(60_000, Ordering::SeqCst);
        r.record(e.project(), Reason::Restored)?;
        left_ids.extend(left.into_iter().map(|(id, _)| id));
    }
    assert_eq!(left_ids.len(), 2);
    // 今の絵も、この日の最後の形も別にある。
    r.record(&art(&[9]), Reason::Saved)?;
    time.fetch_add(40 * 86_400_000, Ordering::SeqCst);
    r.record(&art(&[8]), Reason::Saved)?;
    let count = r.past.list()?.len();
    r.past.clean(540, &mut |_| Ok(()))?;
    let points = r.past.list()?;
    assert!(points.len() < count);
    for id in left_ids {
        assert!(points.iter().any(|e| {
            r.past
                .read(&e.id, &old)
                .is_ok_and(|p| p.variant(id).is_ok())
        }));
    }
    Ok(())
}
fn aged(root: &Path, p: &Project) -> Result<Recorder> {
    let (mut r, time) = clock(root, p);
    r.record(p, Reason::Auto)?;
    for colors in [&[2, 3][..], &[4], &[2], &[5]] {
        time.fetch_add(601_000, Ordering::SeqCst);
        r.record(&art(colors), Reason::Auto)?;
    }
    time.fetch_add(10 * 86_400_000, Ordering::SeqCst);
    Ok(r)
}
#[test]
fn pruning_and_interrupted_compaction() -> Result<()> {
    for at in [
        Some(Stage::BeforePack),
        Some(Stage::AfterPack),
        Some(Stage::BeforeRemove),
        Some(Stage::AfterRemove),
        None,
    ] {
        let (root, p, q) = baseline()?;
        let r = aged(&root, &p)?;
        assert_eq!(tiles::count(&root)?, 5);
        if let Some(at) = at {
            assert!(r.past.clean(540, &mut stop(at)).is_err());
        } else {
            r.past.clean(540, &mut |_| Ok(()))?;
            assert_eq!(tiles::count(&root)?, 3);
            assert_eq!(r.past.list()?.len(), 3);
            assert!(!root.join("history-tiles/2.tiles").exists());
            assert!(!root.join("history-tiles/3.tiles").exists());
        }
        drop(r);
        reopen(&root, &p, &q)?;
    }
    Ok(())
}
fn tree(root: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>> {
    let mut files = BTreeMap::new();
    for dir in ["history", "history-tiles"] {
        for entry in fs::read_dir(root.join(dir))? {
            let path = entry?.path();
            if path.is_file() {
                files.insert(path.clone(), fs::read(path)?);
            }
        }
    }
    Ok(files)
}
#[test]
fn repair_pixels_without_replacing_unknown_files() -> Result<()> {
    let (root, p, _) = baseline()?;
    let (mut r, _) = clock(&root, &p);
    r.record(&p, Reason::Auto)?;
    let dir = root.join("history-tiles");
    let first = r.past.list()?.remove(0).id;
    let bad = dir.join("1.tiles");
    fs::write(&bad, b"newer")?;
    // メモリにある画素を使わず、ファイルだけで読む。
    let fresh = || Past::new(root.clone(), Options::default());
    assert!(fresh().read(&first, &p).is_err());
    r.record(&p, Reason::Saved)?;
    assert_eq!(fs::read(&bad)?, b"newer");
    assert!(fresh().read(&first, &p)?.same_art(&p));
    assert!(r.past.clean(540, &mut |_| Ok(())).is_err());
    assert_eq!(fs::read(&bad)?, b"newer");
    Ok(())
}

#[test]
fn temporary_files_and_version() -> Result<()> {
    let (root, p, _) = baseline()?;
    let (mut r, _) = clock(&root, &p);
    r.record(&p, Reason::Auto)?;
    let dir = root.join("history-tiles");
    for name in [".past-9.tmp", ".past-09.tmp", "other.tmp", "01.tiles"] {
        fs::write(dir.join(name), b"x")?;
    }
    r.past.clean(540, &mut |_| Ok(()))?;
    assert!(!dir.join(".past-9.tmp").exists());
    for name in [".past-09.tmp", "other.tmp", "01.tiles"] {
        assert_eq!(fs::read(dir.join(name))?, b"x");
    }
    let before = tree(&root)?;
    let first = r.past.list()?.remove(0).id;
    assert!(r.past.size() > 0);
    assert!(r.past.read(&first, &p)?.same_art(&p));
    assert_eq!(before, tree(&root)?);
    let mut raw = r.past.reader()?.read(&first, None).map_err(Error::other)?;
    raw.insert("header".into(), r#"{"version":99}"#.into());
    let error = decode(
        &root,
        &raw,
        &tiles::Index::default(),
        &Shared::default(),
        &p,
    )
    .unwrap_err();
    assert_eq!(error.to_string(), NEW);
    Ok(())
}

#[test]
fn damaged_history_stops_cleanup() -> Result<()> {
    for ext in ["point", "pack", "tiles"] {
        let (root, p, _) = baseline()?;
        let r = aged(&root, &p)?;
        let path = tree(&root)?
            .into_keys()
            .rfind(|p| p.extension().is_some_and(|s| s == ext))
            .unwrap();
        fs::write(path, b"unknown version")?;
        let before = tree(&root)?;
        assert!(r.past.clean(0, &mut |_| Ok(())).is_err());
        assert_eq!(tree(&root)?, before);
        let reader = Past::new(root, Default::default());
        // 参照先の一覧は時点の記録だけで分かるので、画素の束の傷では止めない。
        assert_eq!(reader.used_assets().is_err(), ext != "tiles");
        assert!(
            reader
                .list()?
                .iter()
                .any(|e| reader.read(&e.id, &p).is_ok())
        );
    }
    Ok(())
}

#[test]
fn next_edit_stops_cleanup_and_it_resumes() -> Result<()> {
    let (root, p, q) = baseline()?;
    let mut r = aged(&root, &p)?;
    *r.past.offset.lock().unwrap() = Some(540);
    let before = tree(&root)?;
    r.past.work.wanted.store(1, Ordering::SeqCst);
    r.tidy();
    assert_eq!(tree(&root)?, before);
    assert!(r.untidy() && r.past.notice.lock().unwrap().is_none());
    r.past.work.wanted.store(0, Ordering::SeqCst);
    r.tidy();
    assert!(!r.untidy());
    assert_eq!(r.past.list()?.len(), 3);
    drop(r);
    reopen(&root, &p, &q)
}
