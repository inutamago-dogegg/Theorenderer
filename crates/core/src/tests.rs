use super::*;
use std::{fs, io, path::PathBuf};
use storage::{Mode::*, *};
fn editor() -> Editor {
    Editor::new(Project::new("作品".into(), 512, 128).unwrap())
}
fn root() -> PathBuf {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
    fs::create_dir_all(&path).unwrap();
    path.join(format!(
        "core-{}-{:?}-{}",
        std::process::id(),
        std::thread::current().id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}
fn sample() -> Project {
    let mut e = editor();
    e.edit(Edit::Add("上".into())).unwrap();
    e.workspace().brush.color = [255, 33, 5];
    e.begin([5., 6.]).unwrap();
    e.finish(false);
    e.edit(Edit::Key(0., 10)).unwrap();
    e.edit(Edit::Key(2., 210)).unwrap();
    let w = e.workspace();
    w.zoom = 1.75;
    w.pan = [2., 3.];
    w.layout = serde_json::json!({"left":150});
    w.time = 0.75;
    e.project
}
#[test]
fn continuous_stroke() {
    let mut e = editor();
    e.workspace().brush.opacity = 128;
    e.begin([10.5, 20.5]).unwrap();
    e.line([500.5, 20.5]).unwrap();
    e.line([10.5, 20.5]).unwrap();
    assert_eq!(e.finish(false), 8);
    for x in 11..500 {
        for y in 13..28 {
            assert_eq!(
                e.project.layers[0].pixel(x, y)[3],
                match y {
                    15..=25 => 128,
                    14 | 26 => 64,
                    _ => 0,
                }
            )
        }
    }
    let saved = e.project.clone();
    e.workspace().brush.erase = true;
    e.workspace().brush.opacity = 255;
    e.begin([15., 20.]).unwrap();
    assert_eq!(e.finish(false), 1);
    assert_eq!(e.project.layers[0].pixel(15, 20), [0; 4]);
    assert!(Arc::ptr_eq(
        &saved.layers[0].tiles[&5],
        &e.project.layers[0].tiles[&5]
    ));
    e.undo();
    assert_eq!(e.project.layers, saved.layers);
    e.redo();
    assert_eq!(e.project.layers[0].pixel(15, 20), [0; 4]);
}
#[test]
fn cancel_and_noop() {
    let mut e = editor();
    let before = e.project.clone();
    e.begin([5., 5.]).unwrap();
    e.finish(true);
    assert_eq!(e.project, before);
    e.workspace().brush.erase = true;
    e.begin([5., 5.]).unwrap();
    assert_eq!(e.finish(false), 0);
}
#[test]
fn layers_and_keys() {
    let mut e = Editor::new(sample());
    e.edit(Edit::Key(2., 110)).unwrap();
    e.edit(Edit::Rename("改".into())).unwrap();
    e.edit(Edit::Move(0)).unwrap();
    let l = &e.project.layers[0];
    assert_eq!((l.id, l.name.as_str()), (2, "改"));
    for (t, v) in [(-1., 10), (1., 60), (3., 110)] {
        assert_eq!(e.project.opacity(l, t), v)
    }
    e.edit(Edit::Visible(false)).unwrap();
    assert!(e.begin([1., 1.]).is_err());
    e.undo();
    e.edit(Edit::Opacity(87)).unwrap();
    e.edit(Edit::Delete).unwrap();
    e.undo();
    assert_eq!(e.project.layers[0].opacity, 87);
    e.redo();
    e.edit(Edit::Add("新".into())).unwrap();
    assert_eq!(e.project.workspace.selected, 3);
}
#[test]
fn failure_at_every_step() {
    let root = root();
    let p = sample();
    save(&root, &p, Create, |_| Ok(())).unwrap();
    let mut next = p.clone();
    next.name = "次".into();
    for stage in STEPS {
        let err = save(&root, &next, Save, |s| {
            if s == stage {
                Err(io::Error::other(format!("{s:?}")))
            } else {
                Ok(())
            }
        })
        .unwrap_err();
        assert_eq!(err.to_string(), format!("{stage:?}"));
        assert_eq!(open(&root).unwrap(), p);
    }
    save(&root, &next, Save, |_| Ok(())).unwrap();
    assert_eq!(previous(&root).unwrap(), p);
    assert_eq!(open(&root).unwrap(), next);
    assert!(save(&root, &p, Create, |_| Ok(())).is_err());
}
#[test]
fn corrupt_before_publish() {
    let root = root();
    let p = sample();
    save(&root, &p, Create, |_| Ok(())).unwrap();
    assert!(
        save(&root, &p, Save, |step| {
            if step == Step::Verify {
                fs::write(root.join("revision-2/pixels.bin"), [0])?
            }
            Ok(())
        })
        .is_err()
    );
    assert_eq!(open(&root).unwrap(), p)
}
#[test]
fn snapshots_and_recovery() {
    let root = root();
    let writer = Writer::new(root.clone());
    let p = sample();
    let mut e = Editor::new(p.clone());
    let saved = writer.submit(e.project(), Create);
    e.begin([10., 10.]).unwrap();
    e.finish(false);
    let recovery = writer.submit(e.project(), Recovery);
    e.edit(Edit::Rename("続き".into())).unwrap();
    saved.recv().unwrap().unwrap();
    recovery.recv().unwrap().unwrap();
    assert_eq!(open(&root).unwrap(), p);
    e.undo();
    assert_eq!(recover(&root).unwrap(), e.project);
    fs::write(root.join("revision-2/pixels.bin"), [1]).unwrap();
    assert!(recover(&root).is_err());
    assert_eq!(open(&root).unwrap(), p);
    fs::write(root.join("recovery.json"), "{").unwrap();
    assert_eq!(open(&root).unwrap(), p);
    fs::write(root.join("revision-1/workspace.json"), "{").unwrap();
    let loaded = open(&root).unwrap();
    assert_eq!(loaded.layers, p.layers);
    assert_eq!(loaded.workspace.zoom, 1.);
}
#[test]
fn future_formats_are_read_only() {
    for path in ["project.json", "revision-1/motion.json"] {
        let root = root();
        let p = sample();
        save(&root, &p, Create, |_| Ok(())).unwrap();
        let file = root.join(path);
        let future = br#"{"version":99}"#;
        fs::write(&file, future).unwrap();
        assert!(open(&root).unwrap_err().to_string().contains("新しい版"));
        assert!(save(&root, &p, Save, |_| Ok(())).is_err());
        assert_eq!(fs::read(file).unwrap(), future);
    }
}
#[test]
fn recovery_expires_only_after_publish() {
    let root = root();
    let p = sample();
    save(&root, &p, Create, |_| Ok(())).unwrap();
    let mut next = p.clone();
    next.name = "保存".into();
    save(&root, &next, Save, |_| Ok(())).unwrap();
    let mut later = next.clone();
    later.name = "続き".into();
    save(&root, &later, Recovery, |_| Ok(())).unwrap();
    assert!(
        save(&root, &later, Save, |s| if s == Step::Publish {
            Err(io::Error::other("停止"))
        } else {
            Ok(())
        })
        .is_err()
    );
    assert_eq!(previous(&root).unwrap(), p);
    assert_eq!(recover(&root).unwrap(), later);
    save(&root, &later, Save, |_| Ok(())).unwrap();
    assert!(recover(&root).is_err());
    assert_eq!(previous(&root).unwrap(), next);
    save(&root, &later, Recovery, |_| Ok(())).unwrap();
    assert_eq!(recover(&root).unwrap(), later);
}

#[test]
fn replace_broken_recovery_only() {
    let root = root();
    let p = sample();
    save(&root, &p, Create, |_| Ok(())).unwrap();
    let path = root.join("recovery.json");
    fs::write(&path, "{").unwrap();
    save(&root, &p, Recovery, |_| Ok(())).unwrap();
    assert_eq!(recover(&root).unwrap(), p);
    fs::write(&path, r#"{"version":99}"#).unwrap();
    assert!(save(&root, &p, Recovery, |_| Ok(())).is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), r#"{"version":99}"#);
}
#[test]
fn revisions_and_interruption() {
    let root = root();
    let mut p = sample();
    save(&root, &p, Create, |_| Ok(())).unwrap();
    let unknown = root.join("revision-99");
    fs::create_dir(&unknown).unwrap();
    fs::write(unknown.join("user"), "x").unwrap();
    p.name = "現行".into();
    save(&root, &p, Save, |_| Ok(())).unwrap();
    for step in STEPS {
        assert!(
            save(&root, &p, Save, |s| if s == step {
                Err(io::Error::other("停止"))
            } else {
                Ok(())
            })
            .is_err()
        );
        assert_eq!(open(&root).unwrap(), p);
        assert_eq!(previous(&root).unwrap(), sample());
    }
    for _ in 0..3 {
        save(&root, &p, Recovery, |_| Ok(())).unwrap();
    }
    assert_eq!(recover(&root).unwrap(), p);
    assert_eq!(previous(&root).unwrap(), sample());
    assert_eq!(
        fs::read_dir(&root)
            .unwrap()
            .filter(|e| e.as_ref().unwrap().path().is_dir())
            .count(),
        4
    );
    fs::write(root.join("revision-1/unknown"), "残す").unwrap();
    save(&root, &p, Save, |_| Ok(())).unwrap();
    assert!(root.join("revision-1/unknown").exists());
    assert!(unknown.join("user").exists());
    fs::write(root.join("recovery.json"), "{").unwrap();
    save(&root, &p, Save, |_| Ok(())).unwrap();
    assert_eq!(open(&root).unwrap(), p);
    assert_eq!(previous(&root).unwrap(), p);
}
#[test]
fn versioned_workspace_and_white() {
    let root = root();
    let mut p = sample();
    p.white = true;
    save(&root, &p, Create, |_| Ok(())).unwrap();
    assert_eq!(open(&root).unwrap(), p);
    let path = root.join("revision-1/workspace.json");
    let mut w: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(w["version"], 1);
    w["version"] = 2.into();
    fs::write(path, serde_json::to_vec(&w).unwrap()).unwrap();
    assert!(save(&root, &p, Save, |_| Ok(())).is_err());
}
#[test]
fn pressure_and_diagonal() {
    let mut e = editor();
    e.workspace().brush.diameter = 40.;
    e.begin_pressure([20.5, 32.5], Some(0.2)).unwrap();
    e.line_pressure([420.5, 32.5], None).unwrap();
    e.finish(false);
    let mut last = 0;
    for x in 20..=420 {
        let sum: u32 = (0..64)
            .map(|y| u32::from(e.project.layers[0].pixel(x, y)[3]))
            .sum();
        assert!((sum as i32 - ((8. + 0.08 * (x - 20) as f32) * 255.).round() as i32).abs() <= 2);
        if x > 20 {
            assert!((18..=22).contains(&(sum - last)))
        }
        last = sum;
    }
    let mut e = editor();
    e.begin([0.5, 0.5]).unwrap();
    e.line([511.5, 127.5]).unwrap();
    e.finish(false);
    for x in 0..512 {
        for y in 0..128 {
            let distance = (127. * x as f32 - 511. * y as f32).abs()
                / (511f32.powi(2) + 127f32.powi(2)).sqrt();
            assert!(
                (i32::from(e.project.layers[0].pixel(x, y)[3])
                    - ((6.5 - distance).clamp(0., 1.) * 255.).round() as i32)
                    .abs()
                    <= 1
            );
        }
    }
}

#[test]
fn checkpoint_supersedes_recovery_after_cleanup() {
    let root = root();
    let mut p = sample();
    save(&root, &p, Create, |_| Ok(())).unwrap();
    for i in 0..5 {
        p.name = format!("続き{i}");
        save(&root, &p, Recovery, |_| Ok(())).unwrap();
        assert_eq!(resume(&root).unwrap().project, p);
    }
    p.name = "保存した時点".into();
    save(&root, &p, Save, |_| Ok(())).unwrap();
    assert_eq!(resume(&root).unwrap().project, p);
    assert!(recover(&root).is_err());
}
