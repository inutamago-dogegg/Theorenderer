use super::*;
fn tree(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(root).unwrap() {
        let entry = entry.unwrap();
        let p = entry.path();
        if p.is_dir() {
            for (k, v) in tree(&p) {
                files.insert(PathBuf::from(entry.file_name()).join(k), v);
            }
        } else {
            files.insert(PathBuf::from(entry.file_name()), fs::read(p).unwrap());
        }
    }
    files
}
#[test]
fn independent_copies() {
    let parent = path();
    fs::create_dir_all(&parent).unwrap();
    let root = parent.join("絵");
    let mut e = complete();
    save(&root, &e.project, Create, |_| Ok(())).unwrap();
    let before = e.project.clone();
    e.manual(vec![set(MAT, "roughness", Number(0.25))]).unwrap();
    save(&root, &e.project, Save, |_| Ok(())).unwrap();
    let checkpoint = e.project.clone();
    e.manual(vec![set(MAT, "roughness", Number(0.75))]).unwrap();
    let (writer, _) = Writer::open(root.clone()).unwrap();
    writer.rename("春").unwrap();
    writer
        .enqueue(&e.project, Recovery, Some(&checkpoint), None)
        .recv()
        .unwrap()
        .unwrap();
    for err in [
        storage::duplicate(&root, "春").unwrap_err(),
        storage::check_move(&root).unwrap_err(),
    ] {
        assert_eq!(err.kind(), std::io::ErrorKind::WouldBlock);
    }
    drop(writer);
    fs::write(root.join("memo"), b"note").unwrap();
    fs::write(root.join(".title-1-2.tmp"), b"partial").unwrap();
    let original = tree(&root);
    let (copy, name) = storage::duplicate(&root, "春").unwrap();
    assert_eq!(copy, parent.join("絵 のコピー"));
    assert_eq!(name, "春 のコピー");
    assert_eq!(fs::read(copy.join("memo")).unwrap(), b"note");
    for file in [".edit.lock", ".write.lock", ".title-1-2.tmp"] {
        assert!(!copy.join(file).exists())
    }
    let state = resume(&copy).unwrap();
    assert!(state.continued);
    let id = &state.project.project_id;
    assert_ne!(id, &before.project_id);
    for (p, source) in [
        (&state.project, &e.project),
        (&state.checkpoint, &checkpoint),
        (state.undo.as_ref().unwrap(), &checkpoint),
        (&storage::previous(&copy).unwrap(), &before),
        (&storage::recover(&copy).unwrap(), &e.project),
    ] {
        assert_eq!(p.name, name);
        assert_eq!(&p.project_id, id);
        assert_eq!(&p.variant(VAR).unwrap().base.project_id, id);
        assert_eq!(p.asset(PIC).unwrap(), source.asset(PIC).unwrap());
        assert_eq!(&p.variant(VAR).unwrap().batch.project_id, id);
        assert_eq!(
            p.read_value(&MAT.at("roughness")),
            source.read_value(&MAT.at("roughness"))
        );
    }
    assert_eq!(
        storage::duplicate(&root, "春").unwrap(),
        (parent.join("絵 のコピー 2"), "春 のコピー 2".into())
    );
    let (next, _) = storage::duplicate(&copy, &name).unwrap();
    assert_ne!(&open(&next).unwrap().project_id, id);
    let mut changed = Editor::new(state.project);
    changed
        .manual(vec![set(MAT, "roughness", Number(0.4))])
        .unwrap();
    save(&copy, &changed.project, Save, |_| Ok(())).unwrap();
    assert_eq!(tree(&root), original);
    let frozen = tree(&copy);
    save(&root, &e.project, Save, |_| Ok(())).unwrap();
    assert_eq!(tree(&copy), frozen);
}

#[test]
fn copy_first_version() {
    for fixture in ["v1", "v1-restore"] {
        let root = path();
        theocore::works::duplicate(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join(fixture),
            &root,
            |_| false,
        )
        .unwrap();
        let old = resume(&root).unwrap();
        let (copy, _) = storage::duplicate(&root, "春").unwrap();
        let new = resume(&copy).unwrap();
        assert_ne!(old.project.project_id, new.project.project_id);
        assert_eq!(new.project.project_id, new.checkpoint.project_id);
        assert_eq!(old.project.layers, new.project.layers);
        assert_eq!(old.undo.is_some(), new.undo.is_some());
        if let Some(undo) = new.undo {
            assert_eq!(undo.project_id, new.project.project_id)
        }
    }
}
#[test]
fn t11_migration() {
    let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/v1-restore");
    let restored = resume(&original).unwrap();
    let before = restored.undo.unwrap();
    assert_ne!(before.layers, restored.project.layers);
    let mut edit = Editor::new(before.clone());
    edit.restore(restored.project);
    edit.undo();
    assert_eq!(edit.project, before);

    let root = path();
    let input = tree(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/v1"));
    for (p, v) in &input {
        let dest = root.join(p);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::write(dest, v).unwrap();
    }
    let state = resume(&root).unwrap();
    assert!(state.continued);
    assert_eq!(tree(&root), input);
    let p = &state.project;
    assert_eq!(p.layers.iter().map(|l| l.id).collect::<Vec<_>>(), [1, 2]);
    assert!(p.layers.iter().all(|l| l.parent.is_none()
        && !l.fixed
        && l.content == Content::Raster
        && l.blend == Blend::Normal));
    assert_eq!(p.value(2, "opacity", 1.), Some(110.));
    assert_eq!(p.workspace.selected, 2);
    assert_eq!(p.workspace.time, 0.75);
    assert_ne!(state.checkpoint.layers, p.layers);
    assert_eq!(p.project_id, state.checkpoint.project_id);
    let mut e = Editor::new(p.clone());
    e.edit(Edit::Key(3., 19.75)).unwrap();
    let (writer, _) = Writer::open(root.clone()).unwrap();
    let mut workspace = p.clone();
    workspace.workspace.zoom = 2.25;
    writer
        .submit(&workspace, WorkspaceOnly)
        .recv()
        .unwrap()
        .unwrap();
    assert_eq!(resume(&root).unwrap().project.workspace.zoom, 2.25);
    assert_eq!(
        fs::read(root.join("recovery.json")).unwrap(),
        input[Path::new("recovery.json")]
    );
    writer.submit(p, WorkspaceOnly).recv().unwrap().unwrap();
    writer
        .enqueue(&e.project, Recovery, Some(p), None)
        .recv()
        .unwrap()
        .unwrap();
    let state2 = resume(&root).unwrap();
    assert_eq!(state2.undo.as_ref(), Some(p));
    assert_eq!(state2.project.value(2, "opacity", 2.5), Some(114.875));
    assert_eq!(
        fs::read(root.join("project.json")).unwrap(),
        input[Path::new("project.json")]
    );
    for name in ["昼", "夕方"] {
        e.edit(Edit::Rename(name.into())).unwrap();
        writer.submit(&e.project, Save).recv().unwrap().unwrap();
        assert_eq!(open(&root).unwrap(), e.project);
        if name == "昼" {
            assert_eq!(storage::previous(&root).unwrap(), state.checkpoint);
        }
    }
    let backup = resume(&root.join("legacy-v1")).unwrap();
    assert_eq!(backup.project, *p);
    assert_eq!(backup.checkpoint, state.checkpoint);
}
fn json(p: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(p).unwrap()).unwrap()
}
fn replace_part(root: &Path, entry: &str, kind: &str, change: impl FnOnce(&mut serde_json::Value)) {
    let dest = root.join(entry);
    let mut m = json(&dest);
    let part = m["files"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|f| f["kind"] == kind)
        .unwrap();
    let path = |hash: &str| root.join(kind).join(format!("{hash}.json"));
    let mut data = json(&path(part["hash"].as_str().unwrap()));
    change(&mut data);
    let bytes = serde_json::to_vec(&data).unwrap();
    let hash = digest(&bytes);
    fs::write(path(&hash), &bytes).unwrap();
    part["hash"] = hash.into();
    part["len"] = bytes.len().into();
    fs::write(dest, serde_json::to_vec(&m).unwrap()).unwrap();
}
#[test]
fn t12_unknown() {
    let invalid = path();
    save(&invalid, &basic().project, Create, |_| Ok(())).unwrap();
    replace_part(&invalid, "project.json", "scenes", |v| {
        let parent = v
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|x| x["id"] == "Object:1")
            .unwrap();
        parent["values"]["parent"] = serde_json::to_value(Ref(Some(B))).unwrap();
    });
    assert_eq!(open(&invalid).unwrap_err().to_string(), CYCLE);

    let mut e = complete();
    let b = e
        .project
        .batch(Origin::Screen, vec![Op::Set(y(), Number(2.))]);
    let mut legacy = serde_json::to_value(&b).unwrap();
    legacy["op_version"] = 0.into();
    legacy["ops"][0] = legacy["ops"][0][1].take();
    assert_eq!(
        Batch::decode(&serde_json::to_vec(&legacy).unwrap()).unwrap(),
        b
    );
    legacy["ops"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"Future":true}));
    assert!(Batch::decode(&serde_json::to_vec(&legacy).unwrap()).is_err());
    e.project
        .extra
        .insert("future".into(), serde_json::json!({"v":[4,2]}));
    e.project
        .item_mut(A)
        .unwrap()
        .extra
        .insert("hint".into(), 1.into());
    let root = path();
    save(&root, &e.project, Create, |_| Ok(())).unwrap();
    let p = open(&root).unwrap();
    assert_eq!(p, e.project);
    save(&root, &p, Recovery, |_| Ok(())).unwrap();
    replace_part(&root, "recovery.json", "variants", |v| {
        v["batch"]["ops"][0][1] = serde_json::json!({"Future":22})
    });
    let before = tree(&root);
    assert!(resume(&root).unwrap().notice.is_some());
    assert!(save(&root, &p, Recovery, |_| Ok(())).is_err());
    assert_eq!(before, tree(&root));
    replace_part(&root, "project.json", "scenes", |v| {
        v[0]["id"] = "Future:1".into()
    });
    assert!(open(&root).is_err());
    assert!(save(&root, &p, Save, |_| Ok(())).is_err());
    let file = root.join("project.json");
    let mut m = json(&file);
    m["version"] = 99.into();
    fs::write(&file, m.to_string()).unwrap();
    assert!(open(&root).is_err());
}
#[test]
fn t13_publication() {
    let mut e = complete();
    let root = path();
    let saved = e.project.clone();
    save(&root, &saved, Create, |_| Ok(())).unwrap();
    e.manual(vec![set(A, "name", Text("続き".into()))]).unwrap();
    let recovery = e.project.clone();
    save(&root, &recovery, Recovery, |_| Ok(())).unwrap();
    e.manual(vec![
        set(MAT, "roughness", Number(0.25)),
        set(NODE, "input", Number(9.)),
        set(REF, "source", Text("新".into())),
    ])
    .unwrap();
    for mode in [Save, Recovery] {
        for fault in storage::STEPS {
            let mut reached = false;
            let result = save(&root, &e.project, mode, |s| {
                if fault == s {
                    reached = true;
                    Err(std::io::Error::other("中断"))
                } else {
                    Ok(())
                }
            });
            assert!(reached && result.is_err());
            let r = resume(&root).unwrap();
            assert_eq!(r.checkpoint, saved);
            assert_eq!(r.project, recovery);
        }
    }
    let (writer, _) = Writer::open(root.clone()).unwrap();
    writer
        .enqueue(&saved, Recovery, Some(&recovery), None)
        .recv()
        .unwrap()
        .unwrap();
    drop(writer);
    let r = resume(&root).unwrap();
    let mut ed = Editor::new(r.undo.unwrap());
    ed.restore(r.project);
    ed.undo();
    assert_eq!(ed.project, recovery);
    let n = json(&root.join("recovery.json"))["generation"]
        .as_u64()
        .unwrap();
    let dir = root.join(format!("revision-{n}"));
    fs::write(dir.join("workspace.json"), b"broken").unwrap();
    assert!(resume(&root).unwrap().project.same_art(&saved));
    fs::write(dir.join("motion.json"), b"broken").unwrap();
    let r = resume(&root).unwrap();
    assert!(r.notice.is_some() && !r.continued);
    assert_eq!(r.project, saved);
}
#[test]
fn t14_lease() {
    for name in ["project.json", "recovery.json", "assets"] {
        let root = path();
        let mut e = complete();
        let p = e.project.clone();
        save(&root, &p, Create, |_| Ok(())).unwrap();
        save(&root, &p, Recovery, |_| Ok(())).unwrap();
        let (writer, _) = Writer::open(root.clone()).unwrap();
        assert!(Writer::open(root.clone()).is_err());
        assert_eq!(open(&root).unwrap(), p);
        let file = if name == "assets" {
            root.join(name).join(digest(&[1, 2, 3]))
        } else {
            root.join(name)
        };
        let mut data = fs::read(&file).unwrap();
        data.push(b' ');
        fs::write(&file, &data).unwrap();
        e.manual(vec![set(B, "name", Text("手元".into()))]).unwrap();
        assert!(writer.submit(&e.project, Recovery).recv().unwrap().is_err());
        assert_eq!(fs::read(file).unwrap(), data);
        let copy = path();
        writer
            .enqueue(&e.project, Recovery, None, Some((copy.clone(), p)))
            .recv()
            .unwrap()
            .unwrap();
        assert_eq!(resume(&copy).unwrap().project, e.project);
    }
}
#[test]
fn t15_reuse() {
    let root = path();
    let mut e = complete();
    let dup = Id(K::Asset, 2);
    e.manual(vec![Op::Asset(
        global(dup)
            .with("type", Choice("image".into()))
            .with("name", Text("別名".into())),
        Arc::new(vec![1, 2, 3]),
    )])
    .unwrap();
    save(&root, &e.project, Create, |_| Ok(())).unwrap();
    let before = tree(&root);
    assert_eq!(
        before
            .keys()
            .filter(|p| p.starts_with("assets")
                && p.extension().is_none()
                && !p.ends_with(".theorenderer"))
            .count(),
        1
    );
    let stray = root.join("materials/user.json");
    fs::write(&stray, b"memo").unwrap();
    e.manual(vec![set(MAT, "roughness", Number(0.25))]).unwrap();
    save(&root, &e.project, Save, |_| Ok(())).unwrap();
    for (p, data) in tree(&root) {
        if [
            "assets", "scenes", "pictures", "shaders", "variants", "motion", "tracks", "layers",
            "graphs", "notes",
        ]
        .iter()
        .any(|d| p.starts_with(d))
        {
            assert_eq!(before.get(&p), Some(&data))
        }
    }
    save(&root, &e.project, Recovery, |_| Ok(())).unwrap();
    assert_eq!(fs::read(&stray).unwrap(), b"memo");
    let p = resume(&root).unwrap().project;
    assert_eq!(
        p.variant(VAR)
            .unwrap()
            .overlay()
            .unwrap()
            .asset(PIC)
            .unwrap(),
        [1, 2, 3]
    );
}
