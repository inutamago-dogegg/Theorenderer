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
            if !before.try_exists()? {
                continue;
            }
            tiles::local(&before)?;
            undo = manifest(&fs::read(&before)?)?;
            require(undo.generation == m.generation)?;
            out.insert(before);
            &undo
        };
        for name in ["pixels.bin", "motion.json", "workspace.json"] {
            let path = dir.join(format!("{prefix}{name}"));
            if path.try_exists()? {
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
        if !path.try_exists()? {
            continue;
        }
        tiles::local(&path)?;
        if let Ok(m) = manifest(&fs::read(path)?)
            && let Ok(mut paths) = files(root, entry, &m)
        {
            if entry == "project.json" {
                let previous = folder(root, m.generation).join("previous.json");
                if previous.try_exists()? {
                    tiles::local(&previous)?;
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
                if file.try_exists()? {
                    tiles::local(&file)?;
                }
                out.insert(file.clone(), fs::read(file).ok().map(|data| digest(&data)));
            }
        }
    }
    Ok(out)
}
pub(super) fn archive(root: &Path, saved: &Manifest, generation: u64) -> Result<()> {
    let dest = root.join("legacy-v1");
    if dest.try_exists()? {
        tiles::local(&dest)?;
        require(fs::read(dest.join("project.json"))? == fs::read(root.join("project.json"))?)?;
        open(&dest)?;
        return Ok(());
    }
    let dir = root.join(format!(".legacy-{generation}"));
    fs::create_dir(&dir)?;
    let mut paths = files(root, "project.json", saved)?;
    for name in ["workspace.json", "title.json"] {
        let path = root.join(name);
        if path.try_exists()? {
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
        fs::create_dir_all(dest.parent().unwrap())?;
        write(&dest, &fs::read(p)?)?;
    }
    let check = resume(&dir)?;
    require(check.checkpoint == open(root)?)?;
    fs::rename(dir, dest)
}
