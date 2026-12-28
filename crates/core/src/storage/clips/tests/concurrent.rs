use super::*;
use std::time::{Duration, Instant};

fn wait_for(mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(45));
        thread::sleep(Duration::from_millis(20));
    }
}

fn window(dir: &Path, side: &str, case: &str) -> Result<()> {
    let work = dir.join(side);
    let (writer, state) = Writer::open(work)?;
    let mut editor = Editor::new(state.project);
    let left = side == "left";
    let lock = if left && case == "close" {
        Some(hold(&number(editor.project())?)?)
    } else {
        None
    };
    let started = Instant::now();
    if left && case == "fields" {
        editor
            .manual(vec![Op::Set(
                Id(Kind::Reference, 1).at("name"),
                Value::Text("左の題".into()),
            )])
            .map_err(Error::other)?;
    } else {
        memo(&mut editor, if left { "左の文" } else { "右の文" })?;
    }
    fs::write(dir.join(format!("{side}.ready")), [])?;
    wait_for(|| dir.join("left.ready").exists() && dir.join("right.ready").exists());
    if let Some(lock) = lock {
        // 右の窓が棚を待つ間に作品の自動保存だけで開き直せる。
        wait_for(|| {
            recover(&dir.join("right"))
                .is_ok_and(|p| label(p.item(Id(Kind::Note, 1)).unwrap(), "memo") == "右の文")
        });
        assert!(started.elapsed() >= Duration::from_secs(2));
        drop(lock);
    }
    let closing = !left && case == "close";
    let receipt = writer.submit(
        editor.project(),
        if closing { Mode::Recovery } else { Mode::Save },
    );
    drop(editor);
    drop(writer);
    receipt.recv().unwrap()?;
    Ok(())
}

#[test]
fn two_processes_share_one_clip() -> Result<()> {
    if let Some(path) = std::env::var_os("THEO_CLIP_WINDOW") {
        let dir = PathBuf::from(path).canonicalize()?;
        let root = dir.parent().unwrap().parent().unwrap();
        assert!(
            root.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("test-clips-")
        );
        assert_eq!(
            dir.parent().unwrap().file_name().unwrap(),
            "reference-cache"
        );
        SHARED_TEST_ROOT.set(root.to_owned()).unwrap();
        return window(
            &dir,
            &std::env::var("THEO_SIDE").unwrap(),
            &std::env::var("THEO_CASE").unwrap(),
        );
    }
    for case in ["fields", "memo", "close", "song"] {
        let (dir, p) = if case == "song" {
            songs::sample_song(11)?
        } else {
            sample(&format!("二窓-{case}"))?
        };
        let left = dir.0.join("left");
        let right = dir.0.join("right");
        save(&left, &p, Mode::Create, |_| Ok(()))?;
        save(&right, &p, Mode::Create, |_| Ok(()))?;
        let id = if case == "song" {
            song::clip(p.item(Id(Kind::Reference, 1)).unwrap())
                .unwrap()
                .to_owned()
        } else {
            number(&p)?
        };
        let spawn = |side: &str| {
            std::process::Command::new(std::env::current_exe()?)
                .arg("two_processes_share_one_clip")
                .env("THEO_CLIP_WINDOW", &dir.0)
                .env("THEO_CASE", case)
                .env("THEO_SIDE", side)
                .env("THEORENDERER_CONFIG", dir.0.join("config"))
                .env("THEORENDERER_PROJECTS", &dir.0)
                .spawn()
        };
        let mut a = spawn("left")?;
        let mut b = match spawn("right") {
            Ok(child) => child,
            Err(e) => {
                let _ = a.kill();
                let _ = a.wait();
                return Err(e);
            }
        };
        let results = (a.wait()?, b.wait()?);
        assert!(results.0.success() && results.1.success());
        let a = open(&left)?;
        let b = if case == "close" {
            recover(&right)?
        } else {
            open(&right)?
        };
        let n = Id(Kind::Note, 1);
        assert_eq!(label(b.item(n).unwrap(), "memo"), "右の文");
        let (item, field, expected) = if case == "fields" {
            (Id(Kind::Reference, 1), "name", "左の題")
        } else {
            (n, "memo", "左の文")
        };
        assert_eq!(label(a.item(item).unwrap(), field), expected);
        let info = open_shelf()?.info(&id).map_err(problem)?;
        let saved = info["theorenderer"]["items"].to_string();
        assert_eq!(saved.matches(expected).count(), 1);
        assert_eq!(saved.matches("右の文").count(), 1);
        let mut reader = Editor::new(Project::new("棚から開く".into(), 8, 8).unwrap());
        if case == "song" {
            song::take(&mut reader, &id)?;
        } else {
            let (_, ops) = take(reader.project(), &id)?;
            reader.manual(ops).map_err(Error::other)?;
        }
        let text = label(reader.project().item(n).unwrap(), "memo");
        if case == "fields" {
            assert_eq!(text, "右の文");
            assert_eq!(label(reader.project().item(item).unwrap(), field), expected);
        } else {
            assert!(matches!(
                text.as_str(),
                "左の文\n\n右の文" | "右の文\n\n左の文"
            ));
        }
        if case == "song" {
            assert_eq!(
                song::clip(b.item(Id(Kind::Reference, 1)).unwrap()),
                Some(id.as_str())
            );
        } else {
            assert_eq!(number(&b)?, id);
        }
        assert_eq!(open_shelf()?.info(&id).map_err(problem)?, info);
    }
    Ok(())
}

#[test]
fn handwritten_paragraphs_survive_repeated_edits() -> Result<()> {
    let (dir, p) = sample("感想の空行")?;
    let work = dir.0.join("work");
    save(&work, &p, Mode::Create, |_| Ok(()))?;
    let id = number(&p)?;
    let mut left = Editor::new(open(&work)?);
    let mut right = Editor::new(open(&work)?);
    memo(&mut left, "感想欄\n\n左の続き")?;
    split(left.project())?;
    memo(&mut right, "右の文\n\n続き")?;
    split(right.project())?;
    memo(&mut right, "右の文\n\n書き直し")?;
    split(right.project())?;
    let mut reader = Editor::new(Project::new("読み直し".into(), 8, 8).unwrap());
    let (_, ops) = take(reader.project(), &id)?;
    reader.manual(ops).map_err(Error::other)?;
    let note = reader.project().items(Kind::Note).next().unwrap();
    assert_eq!(
        label(note, "memo"),
        "感想欄\n\n左の続き\n\n右の文\n\n書き直し"
    );
    Ok(())
}

#[test]
fn visibility_retries_without_changing_the_record() -> Result<()> {
    let (_dir, p) = sample("表示待ち")?;
    let id = number(&p)?;
    let shelf = open_shelf()?;
    let before = shelf.info(&id).map_err(problem)?;
    for show in [false, true] {
        let lock = hold(&id)?;
        let result = thread::scope(|scope| {
            let pending = scope.spawn(|| visibility(&id, show));
            thread::sleep(Duration::from_millis(2200));
            drop(lock);
            pending.join().unwrap()
        });
        result?;
        assert_eq!(location()?.join(&id).exists(), show);
    }
    assert_eq!(shelf.info(&id).map_err(problem)?, before);
    Ok(())
}

#[test]
fn reopen_after_repeated_busy() -> Result<()> {
    let (dir, p) = sample("再開待ち")?;
    let work = dir.0.join("work");
    save(&work, &p, Mode::Create, |_| Ok(()))?;
    let id = number(&p)?;
    let lock = hold(&id)?;
    let mut editor = Editor::new(p);
    memo(&mut editor, "待っている文")?;
    let error = save(&work, editor.project(), Mode::Recovery, |_| Ok(())).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::WouldBlock);
    assert!(error.to_string().contains("入力はここに残っています"));
    drop(editor);
    drop(lock);
    let resumed = recover(&work)?;
    assert_eq!(
        label(resumed.item(Id(Kind::Note, 1)).unwrap(), "memo"),
        "待っている文"
    );
    save(&work, &resumed, Mode::Save, |_| Ok(()))?;
    assert_eq!(open(&work)?, resumed);
    assert!(
        open_shelf()?
            .info(&id)
            .map_err(problem)?
            .to_string()
            .contains("待っている文")
    );
    Ok(())
}

#[test]
fn imported_note_uses_the_shelf_id() -> Result<()> {
    let (_first, p) = sample("元の資料")?;
    let clip = number(&p)?;
    let (_second, other) = sample("別の資料")?;
    let mut editor = Editor::new(other);
    let (_, ops) = take(editor.project(), &clip)?;
    editor.manual(ops).map_err(Error::other)?;
    editor
        .manual(vec![Op::Set(
            Id(Kind::Note, 2).at("memo"),
            Value::Text("別の窓".into()),
        )])
        .map_err(Error::other)?;
    let mut original = Editor::new(p);
    memo(&mut original, "元の窓")?;
    split(original.project())?;
    split(editor.project())?;
    let mut reader = Editor::new(Project::new("読み直し".into(), 8, 8).unwrap());
    let (_, ops) = take(reader.project(), &clip)?;
    reader.manual(ops).map_err(Error::other)?;
    let note = reader.project().items(Kind::Note).next().unwrap();
    assert_eq!(label(note, "memo"), "元の窓\n\n別の窓");
    Ok(())
}
