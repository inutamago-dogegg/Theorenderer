use super::*;
use std::collections::{BTreeMap, BTreeSet};

// 入口の変更だけでなく、表示中の版から読んだ実体の差し替えも検出する。
fn files(root: &Path, entry: &str, m: &Manifest) -> Result<BTreeSet<PathBuf>> {
    let mut out = BTreeSet::new();
    out.insert(root.join(entry));
    let dir = folder(root, m.generation);
    tiles::local(&dir)?;
    for prefix in ["", "undo-"] {
        let before = dir.join("undo.json");
        let undo;
        let source = if prefix.is_empty() {
            m
        } else {
            if !tiles::exists(&before)? {
                continue;
            }
            undo = manifest(&fs::read(&before)?)?;
            require(undo.generation == m.generation)?;
            out.insert(before);
            &undo
        };
        for name in ["pixels.bin", "motion.json", "workspace.json"] {
            let path = dir.join(format!("{prefix}{name}"));
            if tiles::exists(&path)? {
                out.insert(path);
            }
        }
        for f in &source.files {
            out.insert(f.path(root)?);
        }
        out.extend(tiles::paths(root, source, prefix)?);
    }
    Ok(out)
}
pub(super) type Watched = BTreeMap<PathBuf, Option<String>>;
pub(super) fn watch(root: &Path) -> Result<Watched> {
    let mut out = Watched::new();
    for entry in ["project.json", "recovery.json"] {
        let path = root.join(entry);
        if !tiles::exists(&path)? {
            continue;
        }
        if let Ok(m) = manifest(&fs::read(path)?)
            && let Ok(mut paths) = files(root, entry, &m)
        {
            if entry == "project.json" {
                let previous = folder(root, m.generation).join("previous.json");
                if tiles::exists(&previous)? {
                    paths.insert(previous.clone());
                    if let Ok(old) = manifest(&fs::read(&previous)?)
                        && let Ok(more) = files(root, entry, &old)
                    {
                        paths.extend(more);
                    }
                }
            }
            for file in paths {
                if out.contains_key(&file) {
                    continue;
                }
                tiles::exists(&file)?;
                let stamp = if file.parent().is_some_and(|dir| dir == root.join("assets")) {
                    fs::metadata(&file)
                        .ok()
                        .map(|m| format!("{}:{:?}", m.len(), m.modified().ok()))
                } else {
                    fs::read(&file).ok().map(|data| digest(&data))
                };
                out.insert(file, stamp);
            }
        }
    }
    Ok(out)
}
pub(super) fn archive(root: &Path, saved: &Manifest, generation: u64) -> Result<()> {
    let dest = root.join("legacy-v1");
    if tiles::exists(&dest)? {
        tiles::local(&dest.join("project.json"))?;
        require(fs::read(dest.join("project.json"))? == fs::read(root.join("project.json"))?)?;
        open(&dest)?;
        return Ok(());
    }
    let dir = root.join(format!(".legacy-{generation}"));
    fs::create_dir(&dir)?;
    let mut paths = files(root, "project.json", saved)?;
    for name in ["workspace.json", "title.json"] {
        let path = root.join(name);
        if tiles::exists(&path)? {
            paths.insert(path);
        }
    }
    if let Ok(r) = fs::read(root.join("recovery.json"))
        && let Ok(m) = manifest(&r)
        && m.version == 1
        && m.generation > saved.generation
        && recover(root).is_ok()
    {
        paths.extend(files(root, "recovery.json", &m)?);
    }
    for p in paths {
        tiles::local(&p)?;
        let dest = dir.join(p.strip_prefix(root).map_err(Error::other)?);
        let parent = dest.parent().unwrap();
        if !tiles::exists(parent)? {
            fs::create_dir(parent)?;
        }
        write(&dest, &fs::read(p)?)?;
    }
    let check = resume(&dir)?;
    require(check.checkpoint == open(root)?)?;
    #[cfg(unix)]
    {
        // 退避した世代内の索引と控えを先に確定し、最後に退避先を公開する。
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                File::open(entry.path())?.sync_all()?;
            }
        }
        File::open(&dir)?.sync_all()?;
    }
    replace_entry(&dir, root, "legacy-v1")
}
