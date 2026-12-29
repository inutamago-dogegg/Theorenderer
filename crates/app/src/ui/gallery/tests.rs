use super::*;
use crate::ui::tests::root;

/// 移した直後の画面を写すために、一件を移した形にする。ごみ箱もファイルも触らない。
pub(in crate::ui) fn show_moved(app: &mut Studio, index: usize) {
    let card = app.recent.remove(index);
    app.gallery.removed = Some(Removed {
        card,
        index,
        restore: Some(Box::new(|| Ok(()))),
    });
}

#[test]
fn move_and_retry() {
    let base = root();
    let mut app = Studio::new(base.join("config"), base.clone(), None);
    for name in ["春", "夏", "秋"] {
        let path = base.join(name);
        let p = Project::new(name.into(), 8, 8).unwrap();
        storage::Writer::new(path.clone())
            .submit(&p, Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        app.register(path, name.into(), None);
    }
    let entry = app.recent[1].entry.clone();
    let path = entry.path.clone();
    let bin = base.join("bin");
    let target = bin.clone();
    let (send, rx) = std::sync::mpsc::channel();
    let job = move_job(path.clone(), move |p| {
        rx.recv().unwrap();
        fs::rename(p, target)?;
        Ok(None)
    });
    app.gallery.jobs.push(Pending {
        entry,
        job: Job::Move(job, 0),
    });
    assert!(app.gallery.busy(&path).is_some());
    assert!(app.gallery.busy(&base.join("春")).is_none());
    app.open(path.clone());
    assert!(app.doc.is_none());
    send.send(()).unwrap();
    app.poll_gallery(&Context::default(), true);
    assert_eq!(app.recent.len(), 2);
    assert!(app.gallery.removed.as_ref().unwrap().restore.is_none());
    app.restore_work();
    assert_eq!(app.recent.len(), 2);
    let dest = path.clone();
    app.gallery.removed.as_mut().unwrap().restore = Some(Box::new(move || {
        if dest.try_exists()? {
            return Err(MoveIssue::Occupied);
        }
        fs::rename(&bin, &dest)?;
        Ok(())
    }));
    assert!(!path.exists());
    fs::write(&path, b"keep").unwrap();
    app.restore_work();
    assert!(!app.error.is_empty());
    assert!(app.gallery.removed.as_ref().unwrap().restore.is_some());
    assert_eq!(fs::read(&path).unwrap(), b"keep");
    fs::remove_file(&path).unwrap();
    app.restore_work();
    assert!(path.join("project.json").is_file());
    let (rows, _) = load(&app.config).unwrap();
    assert_eq!(
        rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        ["秋", "夏", "春"]
    );
}

/// 自分で作った架空の作品一つだけを、本物のごみ箱へ送って戻す。ほかの物は触らず、空にもしない。
#[test]
#[ignore = "本物のごみ箱を使うため、手動で流す"]
fn real_bin_roundtrip() {
    fn tree(root: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
        let mut found = std::collections::BTreeMap::new();
        let mut dirs = vec![root.to_path_buf()];
        while let Some(dir) = dirs.pop() {
            for f in fs::read_dir(dir).unwrap() {
                let path = f.unwrap().path();
                if path.is_dir() {
                    dirs.push(path)
                } else {
                    let name = path.strip_prefix(root).unwrap().to_path_buf();
                    found.insert(name, fs::read(&path).unwrap());
                }
            }
        }
        found
    }
    // 試験の場所はWindowsの長い書き方で、ごみ箱は受け付けない。画面で選ぶ場所と同じ、ふつうの書き方にする。
    let base = root().to_string_lossy().into_owned();
    let base = PathBuf::from(base.strip_prefix(r"\\?\").unwrap_or(&base));
    let path = base.join("ごみ箱の試験の作品");
    let p = Project::new("ごみ箱の試験".into(), 8, 8).unwrap();
    storage::Writer::new(path.clone())
        .submit(&p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let before = tree(&path);
    let mut app = Studio::new(base.join("config"), base.clone(), None);
    app.register(path.clone(), "ごみ箱の試験".into(), None);
    app.card_action(app.recent[0].entry.clone(), "ごみ箱に移動");
    app.poll_gallery(&Context::default(), true);
    assert_eq!(app.error, "");
    assert!(app.recent.is_empty() && !path.exists());
    app.restore_work();
    assert_eq!(app.error, "");
    assert_eq!(app.recent.len(), 1);
    assert_eq!(tree(&path), before);
}

#[test]
fn refuse_foreign_and_link() {
    let base = root();
    let foreign = base.join("春");
    fs::create_dir(&foreign).unwrap();
    fs::write(foreign.join("project.json"), b"{}").unwrap();
    let refused = |path| {
        let e = wait(&move_job(path, |_| Ok(None))).unwrap_err();
        assert!(!move_error("春", e).contains("ごみ箱が使えません"));
    };
    refused(foreign.clone());
    let real = base.join("夏");
    let p = Project::new("夏".into(), 8, 8).unwrap();
    storage::Writer::new(real.clone())
        .submit(&p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let link = base.join("link");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&real, &link).unwrap();
    #[cfg(windows)]
    if std::os::windows::fs::symlink_dir(&real, &link).is_err() {
        return;
    }
    refused(link);
    assert!(real.exists());
}

#[test]
fn reasons() {
    let err = || io::Error::other("試験");
    for (e, why) in [
        (
            MoveIssue::TooBig(err()),
            "ごみ箱に入る大きさを超えています。",
        ),
        (MoveIssue::TooLong(err()), "ファイルの場所が深すぎます。"),
        (MoveIssue::Denied(err()), "保存先に書き込めません。"),
        (
            MoveIssue::Unavailable(err()),
            "この場所ではごみ箱が使えません。",
        ),
    ] {
        assert_eq!(
            move_error("春", e),
            format!("「春」をごみ箱に移せません。{why}")
        );
    }
    assert_eq!(
        move_error("春", io::Error::from(io::ErrorKind::WouldBlock).into()),
        "「春」を別のウィンドウで閉じてからごみ箱に移動してください。"
    );
}
