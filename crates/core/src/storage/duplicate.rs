use super::*;
use theocore::works;

pub fn check_move(root: &Path) -> Result<()> {
    tiles::local(root)?;
    let entry = root.join("project.json");
    tiles::local(&entry)?;
    manifest(&fs::read(entry)?)?;
    drop(Lease::acquire(root)?);
    Ok(())
}

pub fn duplicate(root: &Path, name: &str) -> Result<(PathBuf, String)> {
    copy_with(root, name, rewrite)
}

fn copy_with(
    root: &Path,
    name: &str,
    prepare: impl FnOnce(&Path, &str, &str) -> Result<()>,
) -> Result<(PathBuf, String)> {
    let lease = Lease::acquire(root)?;
    let parent = root.parent().ok_or(ErrorKind::InvalidInput)?;
    let stem = format!(
        "{} のコピー",
        root.file_name()
            .and_then(|s| s.to_str())
            .ok_or(ErrorKind::InvalidInput)?
    );
    let folder = works::unique(parent, &stem).map_err(|e| match e {
        works::UniqueIssue::Read(e) => e,
        _ => Error::other("フォルダの名前を使えません"),
    })?;
    let title = format!("{name} のコピー{}", &folder[stem.len()..]);
    let dest = parent.join(folder);
    let mut id = Project::new(title.clone(), 1, 1)
        .map_err(Error::other)?
        .project_id;
    let old = manifest(&fs::read(root.join("project.json"))?)?;
    if id == old.project.project_id {
        id.push_str("-copy");
    }
    let tmp = parent.join(format!(".copy-{id}.tmp"));
    works::duplicate(root, &tmp, |p| {
        let file = p.file_name().unwrap_or_default().to_string_lossy();
        matches!(file.as_ref(), ".edit.lock" | ".write.lock")
            || file.starts_with('.') && file.ends_with(".tmp")
            || file == "pending.json" && p.parent().is_some_and(revision)
    })?;
    let result = (|| {
        prepare(&tmp, &id, &title)?;
        lease.verify(root)?;
        if dest.try_exists()? {
            return Err(ErrorKind::AlreadyExists.into());
        }
        settle(&tmp, &dest)?;
        Ok((dest, title))
    })();
    result.inspect_err(|_| {
        let _ = fs::remove_dir_all(tmp);
    })
}

// 書き終えた直後のファイルをほかのソフトが調べている間、Windowsではフォルダの名前を変えられない。
fn settle(tmp: &Path, dest: &Path) -> Result<()> {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(3);
    loop {
        match fs::rename(tmp, dest) {
            Err(e)
                if cfg!(windows)
                    && matches!(e.raw_os_error(), Some(5 | 32))
                    && std::time::Instant::now() < end
                    && !dest.try_exists()? =>
            {
                std::thread::sleep(std::time::Duration::from_millis(50))
            }
            r => return r,
        }
    }
}

fn revision(path: &Path) -> bool {
    path.file_name()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_prefix("revision-"))
        .is_some_and(|n| n.parse::<u64>().is_ok())
}

fn rewrite(root: &Path, id: &str, name: &str) -> Result<()> {
    let mut entries = vec![root.join("project.json"), root.join("recovery.json")];
    for e in fs::read_dir(root)? {
        let path = e?.path();
        if revision(&path) && path.is_dir() {
            entries.extend([path.join("previous.json"), path.join("undo.json")]);
        }
    }
    let mut replaced = std::collections::BTreeSet::new();
    for entry in entries {
        if !entry.try_exists()? {
            continue;
        }
        let mut m = manifest(&fs::read(&entry)?)?;
        // 一つ前の版が持つ、さらに前への控え。指す版は掃除済みで、案の部品もないことがある。
        if entry.ends_with("previous.json") && !folder(root, m.generation).try_exists()? {
            continue;
        }
        // 第1版は入口のハッシュが番号になる。読み込み時に補った値ごと第2版にして全世代に同じ番号を明記する。
        m.version = 2;
        m.project.project_id = id.into();
        m.project.name = name.into();
        for part in m.files.iter_mut().filter(|p| p.kind == "variants") {
            let mut v: serde_json::Value = serde_json::from_slice(&part.load(root)?)?;
            require(v["base"].is_object() && v["batch"].is_object())?;
            v["base"]["project_id"] = id.into();
            v["batch"]["project_id"] = id.into();
            let data = serde_json::to_vec(&v)?;
            replaced.insert(part.path(root)?);
            part.hash = digest(&data);
            part.len = data.len() as u64;
            let path = part.path(root)?;
            if path.try_exists()? {
                require(fs::read(path)? == data)?
            } else {
                write(&path, &data)?
            }
        }
        fs::write(entry, serde_json::to_vec(&m)?)?;
    }
    for file in replaced {
        fs::remove_file(file)?
    }
    let legacy = root.join("legacy-v1");
    if legacy.join("project.json").is_file() {
        rewrite(&legacy, id, name)?
    }
    let title = root.join("title.json");
    let mut data = if title.try_exists()? {
        let bytes = fs::read(&title)?;
        version(&bytes)?;
        serde_json::from_slice(&bytes)?
    } else {
        serde_json::json!({"version":1})
    };
    require(data.is_object())?;
    data["name"] = name.into();
    fs::write(title, serde_json::to_vec(&data)?)?;
    let state = resume(root)?;
    require(state.notice.is_none() && state.project.project_id == id)?;
    let saved = manifest(&fs::read(root.join("project.json"))?)?;
    if folder(root, saved.generation)
        .join("previous.json")
        .try_exists()?
    {
        previous(root)?;
    }
    Ok(())
}

#[test]
fn failed_write_removes_staging_folder() {
    let p = Project::new("春".into(), 8, 8).unwrap();
    let parent = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/tmp")
        .join(&p.project_id);
    fs::create_dir_all(&parent).unwrap();
    let root = parent.join("春");
    save(&root, &p, Mode::Create, |_| Ok(())).unwrap();
    let e = copy_with(&root, "春", |_, _, _| Err(ErrorKind::StorageFull.into())).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::StorageFull);
    assert_eq!(fs::read_dir(parent).unwrap().count(), 1);
}
