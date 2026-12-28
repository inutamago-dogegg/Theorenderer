use super::*;
use std::collections::BTreeSet;

impl Project {
    pub fn asset_hashes(&self) -> BTreeSet<String> {
        let mut hashes: BTreeSet<_> = self.world.assets.keys().cloned().collect();
        for v in self.variants.values() {
            hashes.extend(v.base.world.assets.keys().cloned());
            for (_, op) in &v.batch.ops {
                if let Op::Imported(_, file) = op {
                    hashes.insert(file.sha256().to_owned());
                }
            }
        }
        hashes
    }
}

impl Editor {
    pub fn loose_assets(&self, root: &Path, restore: bool) -> Result<Vec<(String, u64)>> {
        tiles::local(root)?;
        let dir = root.join(if restore {
            "退避した素材"
        } else {
            "assets"
        });
        if !tiles::exists(&dir)? {
            return Ok(vec![]);
        }
        tiles::local(&dir)?;
        let mut live = BTreeSet::new();
        if !restore {
            live.extend(self.project.asset_hashes());
            live.extend(past::used_assets(root)?);
            for change in self.undo.iter().chain(&self.redo) {
                if let Change::Restore(p) | Change::Batch(p) = change {
                    live.extend(p.asset_hashes());
                }
            }
            tiles::local(&root.join("project.json"))?;
            let saved = manifest(&fs::read(root.join("project.json"))?)?;
            for file in [
                root.join("project.json"),
                root.join("recovery.json"),
                folder(root, saved.generation).join("previous.json"),
            ] {
                if !tiles::exists(&file)? {
                    continue;
                }
                tiles::local(&file)?;
                for part in parts::references(root, &manifest(&fs::read(file)?)?)? {
                    let path = part.path(root)?;
                    if path.parent() == Some(dir.as_path()) {
                        live.insert(path.file_name().unwrap().to_string_lossy().into_owned());
                    }
                }
            }
        }
        let mut list = vec![];
        for entry in fs::read_dir(dir)? {
            let e = entry?;
            let name = e.file_name().to_string_lossy().into_owned();
            if name.len() == 64
                && name.bytes().all(|b| b.is_ascii_hexdigit())
                && !live.contains(&name.to_ascii_lowercase())
                && e.file_type()?.is_file()
            {
                list.push((name, e.metadata()?.len()));
            }
        }
        list.sort();
        Ok(list)
    }
    pub fn move_loose_assets(
        &self,
        root: &Path,
        restore: bool,
        list: &[(String, u64)],
    ) -> Result<()> {
        require(self.loose_assets(root, restore)? == list)?;
        let mut from = root.join("assets");
        let mut to = root.join("退避した素材");
        if restore {
            std::mem::swap(&mut from, &mut to)
        }
        if !tiles::exists(&to)? {
            fs::create_dir(&to)?
        }
        tiles::local(&to)?;
        for (name, bytes) in list {
            let src = from.join(name);
            tiles::local(&src)?;
            AssetFile::new(src.clone(), name.clone(), *bytes).open_verified()?;
            if tiles::exists(&to.join(name))? {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "移動先に同じ名前の素材があります。",
                ));
            }
        }
        for (name, _) in list {
            let src = from.join(name);
            let dst = to.join(name);
            fs::hard_link(&src, &dst)?;
            if let Err(e) = fs::remove_file(src) {
                let _ = fs::remove_file(dst);
                return Err(e);
            }
        }
        Ok(())
    }
}

#[test]
fn moved_project_keeps_assets_and_tidy_can_be_undone() -> Result<()> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/tmp")
        .join(format!(
            "tidy-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    fs::create_dir_all(&base)?;
    let root = base.join("制作");
    let writer = Writer::new(root.clone());
    let mut editor = Editor::new(Project::new("素材".into(), 64, 64).unwrap());
    writer
        .submit(editor.project(), Mode::Create)
        .recv()
        .unwrap()?;
    let source = base.join("素材.png");
    let id = Id(Kind::Asset, 1);
    let item = Item::new(id, None).with("type", Value::Choice("image".into()));
    fs::write(&source, b"first")?;
    let op = import_asset(&root, &source, item.clone())?.finish()?;
    editor.manual(vec![op]).unwrap();
    fs::write(&source, b"other")?;
    import_asset(&root, &source, item)?.finish()?;
    let loose = editor.loose_assets(&root, false)?;
    assert_eq!(loose.len(), 1);
    editor.move_loose_assets(&root, false, &loose)?;
    assert!(editor.loose_assets(&root, false)?.is_empty());
    assert_eq!(editor.loose_assets(&root, true)?, loose);
    editor.move_loose_assets(&root, true, &loose)?;
    assert_eq!(editor.loose_assets(&root, false)?, loose);
    fs::write(&source, b"third")?;
    import_asset(
        &root,
        &source,
        Item::new(id, None).with("type", Value::Choice("image".into())),
    )?
    .finish()?;
    let both = editor.loose_assets(&root, false)?;
    assert_eq!(both.len(), 2);
    let conflict = root.join("退避した素材").join(&both[1].0);
    fs::write(&conflict, b"keep")?;
    assert!(editor.move_loose_assets(&root, false, &both).is_err());
    assert_eq!(editor.loose_assets(&root, false)?, both);
    assert_eq!(fs::read(conflict)?, b"keep");
    let copy = base.join("持ち出し");
    writer
        .enqueue(
            editor.project(),
            Mode::Recovery,
            None,
            Some((copy.clone(), editor.project().clone())),
        )
        .recv()
        .unwrap()?;
    let moved = base.join("移動後");
    fs::rename(copy, &moved)?;
    fs::remove_file(source)?;
    let p = resume(&moved)?.project;
    let mut file = p.asset_file(id).unwrap().open_verified()?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut file, &mut bytes)?;
    assert_eq!(bytes, b"first");
    Ok(())
}
