use super::*;
pub(super) fn publish(
    root: &Path,
    p: &Project,
    mode: Mode,
    undo: Option<&Project>,
    mut lease: Option<&mut Lease>,
    mut check: impl FnMut(Step) -> Result<()>,
) -> Result<()> {
    let entry = if mode == Mode::Recovery {
        "recovery.json"
    } else {
        "project.json"
    };
    let mut generation = 1;
    let mut dir = PathBuf::new();
    let mut old = None;
    let mut obsolete = std::collections::BTreeSet::new();
    let mut source_generation = None;
    let mut legacy = None;
    let mut base = tiles::Base::default();
    let mut checkpoint = tiles::Base::default();
    let mut prior_undo = tiles::Base::default();
    let mut pack = vec![];
    let mut parts = vec![("", p, 0, 0, 0)];
    if let Some(before) = undo {
        parts.push(("undo-", before, 0, 0, 0));
    }
    let mut lock = None;
    let mut shelf_pending = false;
    for step in STEPS {
        check(step)?;
        match step {
            Step::Prepare => {
                if mode == Mode::Create && lease.is_none() {
                    fs::create_dir(root)?
                }
                tiles::local(root)?;
                lock = Some(WriteLock::acquire(root)?);
                if let Some(l) = &lease {
                    l.verify(root)?;
                }
                if mode != Mode::Create {
                    tiles::local(&root.join("project.json"))?;
                    let bytes = fs::read(root.join("project.json"))?;
                    let current = manifest(&bytes)?;
                    source_generation = Some(current.generation);
                    let saved = open(root)?;
                    if mode == Mode::Save {
                        let previous = folder(root, current.generation).join("previous.json");
                        if tiles::exists(&previous)? {
                            let before = manifest(&fs::read(previous)?)?;
                            if let Ok(refs) = parts::references(root, &before) {
                                obsolete.extend(refs)
                            }
                        }
                    }
                    if current.version == 1 {
                        legacy = Some(current.generation);
                    }
                    checkpoint.add(root, &current, "", &saved)?;
                    if let Ok(recovered) = recover(root) {
                        let r = manifest(&fs::read(root.join("recovery.json"))?)?;
                        obsolete.extend(parts::references(root, &r)?);
                        base.add(root, &r, "", &recovered)?;
                        let undo_path = format!("revision-{}/undo.json", r.generation);
                        if let Ok(before) = read(root, &undo_path) {
                            let m = manifest(&fs::read(root.join(undo_path))?)?;
                            prior_undo.add(root, &m, "undo-", &before)?;
                        }
                    }
                    protect(&folder(root, current.generation))?;
                    generation = current
                        .generation
                        .checked_add(1)
                        .ok_or_else(|| Error::other(BAD))?;
                    old = Some(bytes);
                    if tiles::exists(&root.join("recovery.json"))? {
                        let bytes = fs::read(root.join("recovery.json"))?;
                        if let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                            if let Ok(m) = manifest(&bytes)
                                && m.version >= 2
                                && m.generation > current.generation
                            {
                                let mut candidate = m.project.clone();
                                parts::load(root, &mut candidate, &m.files)?;
                                candidate.motion.last_id = candidate
                                    .motion
                                    .keys
                                    .iter()
                                    .map(|k| k.id)
                                    .max()
                                    .unwrap_or(0);
                                candidate.motion.sort();
                                candidate.validate().map_err(Error::other)?;
                                let revision = folder(root, m.generation);
                                tiles::exists(&revision)?;
                                let undo = revision.join("undo.json");
                                if tiles::exists(&undo)? {
                                    let saved = manifest(&fs::read(undo)?)?;
                                    let mut before = saved.project.clone();
                                    parts::load(root, &mut before, &saved.files)?;
                                }
                            }
                            if manifest(&bytes).is_err() && value["version"].as_u64().is_some() {
                                return Err(Error::other(NEW));
                            }
                            if value["version"].as_u64().is_some_and(|v| v > 3) {
                                return Err(Error::other(NEW));
                            }
                            if let Some(n) = value["generation"].as_u64() {
                                generation = generation
                                    .max(n.checked_add(1).ok_or_else(|| Error::other(BAD))?);
                                protect(&folder(root, n))?;
                            }
                        }
                    }
                }
                loop {
                    dir = folder(root, generation);
                    match fs::create_dir(&dir) {
                        Ok(()) => {
                            write(
                                &dir.join(".theorenderer"),
                                format!("revision-{generation}").as_bytes(),
                            )?;
                            break;
                        }
                        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                            generation =
                                generation.checked_add(1).ok_or_else(|| Error::other(BAD))?
                        }
                        Err(e) => return Err(e),
                    }
                }
            }
            Step::Pixels | Step::Motion | Step::Workspace | Step::Manifest | Step::Verify => {
                for (prefix, project, pc, mc, wc) in &mut parts {
                    let p = *project;
                    let path = |name: &str| dir.join(format!("{prefix}{name}"));
                    let name = if prefix.is_empty() {
                        "pending.json"
                    } else {
                        "undo.json"
                    };
                    match step {
                        Step::Pixels => {
                            let bytes =
                                base.encode(p, generation, &mut pack, &checkpoint, &prior_undo)?;
                            *pc = crc32fast::hash(&bytes);
                            write(&path("pixels.bin"), &bytes)?;
                        }
                        Step::Motion => {
                            let bytes = serde_json::to_vec(&Keys {
                                kind: "tracks".into(),
                                version: 1,
                                keys: parts::index_motion(p),
                            })?;
                            *mc = crc32fast::hash(&bytes);
                            write(&path("motion.json"), &bytes)?;
                        }
                        Step::Workspace => {
                            let bytes = serde_json::to_vec(&p.workspace)?;
                            *wc = crc32fast::hash(&bytes);
                            write(&path("workspace.json"), &bytes)?;
                        }
                        Step::Manifest => {
                            p.validate().map_err(Error::other)?;
                            let projected = match clips::project(p, prefix.is_empty(), false) {
                                Err(e) if prefix.is_empty() && clips::busy(&e) => {
                                    // 棚の順番を待つ間も、作品と手元の控えから再開できるようにする。
                                    shelf_pending = true;
                                    clips::project(p, false, false)?
                                }
                                result => result?,
                            };
                            let (project, files) = parts::save_parts(root, &projected)?;
                            let m = Manifest {
                                version: if p
                                    .items(Kind::Paint)
                                    .any(|i| i.values.contains_key("faceLines"))
                                    || p.items(Kind::Object)
                                        .any(|i| i.values.contains_key("useMorph"))
                                {
                                    3
                                } else {
                                    2
                                },
                                files,
                                extra: p.manifest_extra.clone(),
                                checkpoint: if mode == Mode::Recovery {
                                    source_generation
                                } else {
                                    None
                                },
                                blend: "sRGB".into(),
                                generation,
                                project,
                                pixels_crc: *pc,
                                motion_crc: *mc,
                                workspace_crc: *wc,
                            };
                            write(&dir.join(name), &serde_json::to_vec(&m)?)?;
                        }
                        Step::Verify => {
                            require(read(root, &format!("revision-{generation}/{name}"))? == *p)?
                        }
                        _ => unreachable!(),
                    }
                }
                if step == Step::Pixels {
                    tiles::flush(root, generation, &pack)?;
                }
            }
            Step::Backup => {
                if legacy.is_some() {
                    guard::archive(root, &manifest(old.as_ref().unwrap())?, generation)?;
                }
                if mode == Mode::Save {
                    let path = dir.join("previous.json");
                    write(&path, old.as_ref().unwrap())?;
                }
            }
            Step::Publish => {
                #[cfg(feature = "replay")]
                if mode == Mode::Recovery
                    && let Some(marker) = std::env::var_os("THEORENDERER_REPLAY_PENDING")
                {
                    fs::write(marker, entry)?;
                    std::thread::sleep(std::time::Duration::from_secs(30));
                    return Err(std::io::Error::other("replay timeout"));
                }
                if let Some(l) = &mut lease {
                    l.replace(root, &dir.join("pending.json"), entry)?
                } else {
                    replace_entry(&dir.join("pending.json"), root, entry)?;
                }
            }
        }
    }
    let _ = cleanup(root, obsolete);
    if let Some(l) = lease {
        l.watched = guard::watch(root)?;
    }
    drop(lock);
    if shelf_pending {
        clips::split(p)?;
    }
    Ok(())
}
pub(super) fn protect(dir: &Path) -> Result<()> {
    if !tiles::exists(dir)? {
        return Ok(());
    }
    for name in [
        "motion.json",
        "undo-motion.json",
        "workspace.json",
        "undo-workspace.json",
    ] {
        if tiles::exists(&dir.join(name))?
            && let Ok(data) = fs::read(dir.join(name))
            && let Ok(v) = serde_json::from_slice::<serde_json::Value>(&data)
        {
            if v["version"].as_u64().is_some_and(|n| n > 1) {
                return Err(Error::other(NEW));
            }
            if name.ends_with("motion.json") {
                check_kinds(&v)?
            }
        }
    }
    Ok(())
}
fn cleanup(root: &Path, obsolete: std::collections::BTreeSet<parts::Part>) -> Result<()> {
    let saved = manifest(&fs::read(root.join("project.json"))?)?;
    let current = saved.generation;
    let mut live = vec![saved];
    let mut keep = vec![current];
    for path in [
        folder(root, current).join("previous.json"),
        root.join("recovery.json"),
    ] {
        if tiles::exists(&path)? {
            let m = manifest(&fs::read(&path)?)?;
            let n = m.generation;
            if path.ends_with("previous.json") || n > current {
                live.push(m);
                keep.push(n)
            }
        }
    }
    parts::collect(root, &live, obsolete)?;
    tiles::collect(root, &live)?;
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        let Some(n) = name
            .to_str()
            .and_then(|s| s.strip_prefix("revision-"))
            .and_then(|s| s.parse::<u64>().ok())
        else {
            continue;
        };
        if keep.contains(&n)
            || path != folder(root, n)
            || !entry.file_type()?.is_dir()
            || path.symlink_metadata()?.file_type().is_symlink()
        {
            continue;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if path.symlink_metadata()?.file_attributes() & 0x400 != 0 {
                continue;
            }
        }
        let marker = path.join(".theorenderer");
        if tiles::local(&marker).is_err()
            || fs::read_to_string(&marker).ok() != Some(format!("revision-{n}"))
            || protect(&path).is_err()
        {
            continue;
        }
        let files = fs::read_dir(&path)?.collect::<Result<Vec<_>>>()?;
        if files.iter().any(|f| {
            tiles::local(&f.path()).is_err()
                || !f.file_type().is_ok_and(|k| k.is_file())
                || !matches!(
                    f.file_name().to_str(),
                    Some(
                        ".theorenderer"
                            | "pixels.bin"
                            | "motion.json"
                            | "workspace.json"
                            | "previous.json"
                            | "pending.json"
                            | "undo.json"
                            | "undo-motion.json"
                            | "undo-workspace.json"
                            | "undo-pixels.bin"
                    )
                )
        }) {
            continue;
        }
        for f in files {
            if f.path() != marker {
                fs::remove_file(f.path())?
            }
        }
        fs::remove_file(marker)?;
        fs::remove_dir(path)?;
    }
    Ok(())
}
