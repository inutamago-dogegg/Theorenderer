use super::*;
use crate::variant::Adoption;
use std::collections::{BTreeSet, HashSet};
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Part {
    pub(super) kind: String,
    pub(super) hash: String,
    pub(super) len: u64,
}
impl Part {
    pub(super) fn path(&self, root: &Path) -> Result<PathBuf> {
        require(matches!(
            self.kind.as_str(),
            "tracks"
                | "layers"
                | "assets"
                | "scenes"
                | "materials"
                | "graphs"
                | "notes"
                | "variants"
                | "motion"
                | "shaders"
                | "pictures"
        ))?;
        require(
            self.hash.len() == 64
                && self
                    .hash
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
        )?;
        let dir = root.join(&self.kind);
        tiles::exists(&dir)?;
        let ext = match self.kind.as_str() {
            "assets" | "pictures" => "",
            "shaders" => ".hlsl",
            _ => ".json",
        };
        let path = dir.join(format!("{}{ext}", self.hash));
        tiles::exists(&path)?;
        Ok(path)
    }
    pub(super) fn load(&self, root: &Path) -> Result<Vec<u8>> {
        let b = fs::read(self.path(root)?)?;
        require(b.len() as u64 == self.len && digest(&b) == self.hash)?;
        Ok(b)
    }
}
struct Store<'a> {
    root: &'a Path,
    past: Option<&'a mut past::Snapshot>,
    files: BTreeSet<Part>,
}
impl Store<'_> {
    fn put(&mut self, kind: &str, data: &[u8]) -> Result<String> {
        let file = Part {
            kind: kind.into(),
            len: data.len() as u64,
            hash: digest(data),
        };
        if let Some(past) = &mut self.past {
            past.text(&file, data)?;
            let hash = file.hash.clone();
            self.files.insert(file);
            return Ok(hash);
        }
        let path = file.path(self.root)?;
        if !tiles::exists(&path)? {
            let parent = path.parent().unwrap();
            if !tiles::exists(parent)? {
                fs::create_dir(parent)?;
                write(&parent.join(".theorenderer"), kind.as_bytes())?;
            }
            tiles::local(parent)?;
            let tmp = parent.join(format!(".{}-{}.tmp", file.hash, std::process::id()));
            if tiles::exists(&tmp)? {
                return Err(Error::new(ErrorKind::AlreadyExists, BAD));
            }
            write(&tmp, data)?;
            replace_entry(&tmp, parent, path.file_name().unwrap())?;
        } else {
            require(fs::read(path)? == data)?
        }
        let hash = file.hash.clone();
        self.files.insert(file);
        Ok(hash)
    }
    fn picture(&mut self, tiles: &Tiles) -> Result<BTreeMap<u64, String>> {
        tiles
            .iter()
            .map(|(&pos, t)| {
                let hash = if let Some(past) = &mut self.past {
                    let hash = past.tile(t)?;
                    self.files.insert(Part {
                        kind: "pictures".into(),
                        hash: hash.clone(),
                        len: 16384,
                    });
                    hash
                } else {
                    self.put("pictures", t.as_flattened())?
                };
                Ok((pos, hash))
            })
            .collect()
    }
    fn asset(&mut self, data: &AssetFile) -> Result<String> {
        let part = Part {
            kind: "assets".into(),
            hash: data.hash.clone(),
            len: data.bytes,
        };
        if !self.files.contains(&part) {
            if self.past.is_none() {
                data.copy_to(&part.path(self.root)?)?;
            } else {
                AssetFile::new(part.path(self.root)?, part.hash.clone(), part.len).check()?;
            }
            self.files.insert(part);
        }
        Ok(data.hash.clone())
    }
    fn assets(&mut self, p: &Project) -> Result<()> {
        for (hash, data) in &p.world.assets {
            require(*hash == self.asset(data)?)?
        }
        Ok(())
    }
    fn variant(&mut self, id: Id, v: &Variant) -> Result<()> {
        let mut base = if self.past.is_some() {
            clips::past(&v.base)?
        } else {
            clips::project(&v.base, false, false)?
        };
        self.assets(&base)?;
        let mut pictures = BTreeMap::new();
        for l in &v.base.layers {
            if !l.tiles.is_empty() {
                pictures.insert(l.id, self.picture(&l.tiles)?);
            }
        }
        let mut patches = BTreeMap::new();
        let mut batch = v.batch.clone();
        if self.past.is_some() {
            base.project_id.clear();
            base.name.clear();
            batch.project_id.clear();
        }
        let mut imports = BTreeMap::new();
        for (n, op) in &mut batch.ops {
            match op {
                Op::Imported(_, data) => {
                    imports.insert(*n, self.asset(data)?);
                }
                Op::PatchTiles(_, tiles) => {
                    patches.insert(*n, self.picture(tiles)?);
                    tiles.clear()
                }
                _ => {}
            }
        }
        let record = SavedVariant {
            extra: v.extra.clone(),
            id,
            items: base.world.items.values().cloned().collect(),
            assets: base.world.assets.keys().cloned().collect(),
            base,
            keys: v.base.motion.clone(),
            batch: serde_json::to_value(batch)?,
            history: v.history.clone(),
            groups: v.groups.clone(),
            pictures,
            patches,
            imports,
        };
        self.put("variants", &serde_json::to_vec(&record)?)?;
        Ok(())
    }
}
#[derive(Serialize, Deserialize)]
struct SavedVariant {
    #[serde(default, flatten)]
    extra: Extra,
    id: Id,
    base: Project,
    items: Vec<Arc<Item>>,
    assets: Vec<String>,
    keys: Motion,
    batch: serde_json::Value,
    history: Vec<Adoption>,
    groups: BTreeMap<String, Vec<u64>>,
    pictures: BTreeMap<u64, BTreeMap<u64, String>>,
    patches: BTreeMap<u64, BTreeMap<u64, String>>,
    imports: BTreeMap<u64, String>,
}
fn group(i: &Item) -> (&'static str, Option<Id>) {
    use Kind as K;
    match i.id.0 {
        K::Asset | K::Note | K::Reference | K::Measurement => {
            ("notes", Some(i.link("reference").unwrap_or(i.id)))
        }
        K::Material | K::Effect => ("materials", Some(i.id)),
        K::Graph | K::Node | K::Wire => ("graphs", i.link("graph").or(i.stage)),
        K::Correction => ("motion", i.stage),
        K::Stage => ("scenes", Some(i.id)),
        _ => ("scenes", i.stage),
    }
}

pub(super) fn index_motion(p: &Project) -> Motion {
    let mut out = p.motion.clone();
    if out.keys.iter().any(|k| k.target.0 != Kind::Layer) {
        Arc::make_mut(&mut out.keys).retain(|k| k.target.0 == Kind::Layer);
    }
    out
}
pub(super) fn save(root: &Path, p: &Project) -> Result<(Project, Vec<Part>)> {
    p.validate().map_err(Error::other)?;
    let projected = clips::split(p)?;
    save_parts(root, &projected)
}
pub(super) fn save_parts(root: &Path, p: &Project) -> Result<(Project, Vec<Part>)> {
    split_into(root, p, None)
}
pub(super) fn split_into(
    root: &Path,
    p: &Project,
    past: Option<&mut past::Snapshot>,
) -> Result<(Project, Vec<Part>)> {
    let mut s = Store {
        root,
        past,
        files: BTreeSet::new(),
    };
    s.assets(p)?;
    let mut header = p.clone();
    if p.item(FIRST).is_err() {
        header.extra.insert("firstStageRemoved".into(), true.into());
    }
    if p.layers
        .iter()
        .any(|l| l.content != Content::Raster || !l.values.is_empty())
    {
        for (n, l) in p.layers.iter().enumerate() {
            s.put("layers", &serde_json::to_vec(&(n, l))?)?;
        }
        header.layers.clear();
    }
    let mut tracks = BTreeMap::<_, Vec<&Key>>::new();
    for k in p.motion.keys.iter().filter(|k| k.target.0 != Kind::Layer) {
        tracks
            .entry(p.stage_of(k.target).map_err(Error::other)?)
            .or_default()
            .push(k);
    }
    for keys in tracks.values() {
        s.put("tracks",&serde_json::to_vec(&serde_json::json!({"kind":"tracks","version":1,"keys":{"last_id":keys.iter().map(|k|k.id).max(),"keys":keys}}))?)?;
    }
    let mut groups = BTreeMap::<_, Vec<Item>>::new();
    for i in p.world.items.values() {
        if **i == Item::new(FIRST, None) {
            continue;
        }
        let mut item = (**i).clone();
        if matches!(i.id.0, Kind::Effect | Kind::Node)
            && let Some(Value::Text(code)) = item.values.get("source")
        {
            let hash = s.put("shaders", code.as_bytes())?;
            item.values.insert("source".into(), Value::Blob(hash));
        }
        groups.entry(group(i)).or_default().push(item)
    }
    for ((kind, _), items) in groups {
        s.put(kind, &serde_json::to_vec(&items)?)?;
    }
    for (&id, v) in &p.variants {
        s.variant(id, v)?
    }
    Ok((header, s.files.into_iter().collect()))
}
type Blobs = BTreeMap<String, Arc<Vec<u8>>>;
fn from_pictures(refs: &BTreeMap<u64, String>, blobs: &Blobs) -> Result<Tiles> {
    refs.iter()
        .map(|(&pos, hash)| {
            let data = blobs.get(hash).ok_or_else(|| Error::other(BAD))?;
            require(data.len() == 16384)?;
            Ok((pos, Arc::new(data.as_chunks::<4>().0.to_vec())))
        })
        .collect()
}
pub(super) fn load(root: &Path, p: &mut Project, parts: &[Part]) -> Result<()> {
    load_from(root, p, parts, |f| f.load(root), false)
}
pub(super) fn load_from(
    root: &Path,
    p: &mut Project,
    parts: &[Part],
    mut get: impl FnMut(&Part) -> Result<Vec<u8>>,
    past: bool,
) -> Result<()> {
    let mut layers = BTreeMap::new();
    let mut assets = BTreeMap::new();
    let mut blobs = Blobs::new();
    let mut world = World::default();
    if p.extra
        .remove("firstStageRemoved")
        .and_then(|v| v.as_bool())
        == Some(true)
    {
        world.items.remove(&FIRST);
    }
    let mut seen = HashSet::new();
    for f in parts
        .iter()
        .filter(|f| matches!(f.kind.as_str(), "assets" | "pictures" | "shaders"))
    {
        if f.kind == "assets" {
            let path = f.path(root)?;
            require(
                f.len <= i64::MAX as u64
                    && assets
                        .insert(f.hash.clone(), AssetFile::new(path, f.hash.clone(), f.len))
                        .is_none(),
            )?;
        } else {
            blobs.insert(f.hash.clone(), Arc::new(get(f)?));
        }
    }
    let asset = |hash: &str| assets.get(hash).cloned().ok_or_else(|| Error::other(BAD));
    let blob = |hash: &str| blobs.get(hash).cloned().ok_or_else(|| Error::other(BAD));
    for f in parts {
        match f.kind.as_str() {
            "assets" | "pictures" | "shaders" => continue,
            "layers" => {
                let (n, l): (usize, Layer) =
                    serde_json::from_slice(&get(f)?).map_err(|_| Error::other(NEW))?;
                require(layers.insert(n, l).is_none())?;
            }
            "tracks" => {
                let data = get(f)?;
                version(&data)?;
                let keys = decode_keys(&data)?;
                Arc::make_mut(&mut p.motion.keys).extend(keys.keys.iter().cloned());
            }
            "variants" => {
                let mut v: SavedVariant =
                    serde_json::from_slice(&get(f)?).map_err(|_| Error::other(NEW))?;
                let mut batch =
                    Batch::decode(&serde_json::to_vec(&v.batch)?).map_err(Error::other)?;
                if past {
                    v.base.project_id = p.project_id.clone();
                    v.base.name.clone_from(&p.name);
                    batch.project_id = p.project_id.clone();
                }
                for (n, op) in &mut batch.ops {
                    match op {
                        Op::PatchTiles(_, patch) => {
                            *patch = from_pictures(
                                v.patches.get(n).ok_or_else(|| Error::other(BAD))?,
                                &blobs,
                            )?
                        }
                        Op::Imported(_, data) => {
                            *data = asset(v.imports.get(n).ok_or_else(|| Error::other(BAD))?)?
                        }
                        _ => {}
                    }
                }
                let mut base = World::default();
                base.items.clear();
                for item in v.items {
                    require(base.items.insert(item.id, item).is_none())?;
                }
                for hash in v.assets {
                    base.assets.insert(hash.clone(), asset(&hash)?);
                }
                clips::restore(&mut base)?;
                v.base.world = Arc::new(base);
                v.base.motion = v.keys;
                for l in &mut v.base.layers {
                    if let Some(t) = v.pictures.remove(&l.id) {
                        l.tiles = from_pictures(&t, &blobs)?;
                    }
                }
                require(v.pictures.is_empty())?;
                v.base.validate().map_err(Error::other)?;
                let proposal = Variant {
                    extra: v.extra,
                    base: Arc::new(v.base),
                    batch,
                    groups: v.groups,
                    history: v.history,
                };
                proposal.overlay().map_err(Error::other)?;
                require(p.variants.insert(v.id, Arc::new(proposal)).is_none())?;
            }
            _ => {
                let items: Vec<Item> =
                    serde_json::from_slice(&get(f)?).map_err(|_| Error::other(NEW))?;
                for mut i in items {
                    require(seen.insert(i.id) && group(&i).0 == f.kind)?;
                    if let Some(Value::Blob(hash)) = i.values.get("source") {
                        let code = String::from_utf8(blob(hash)?.as_ref().clone())
                            .map_err(Error::other)?;
                        i.values.insert("source".into(), Value::Text(code));
                    }
                    if let Some(Value::Blob(hash)) = i.values.get("content")
                        && assets.contains_key(hash)
                    {
                        world.assets.insert(hash.clone(), asset(hash)?);
                    }
                    world.items.insert(i.id, Arc::new(i));
                }
            }
        }
    }
    if !layers.is_empty() {
        require(p.layers.is_empty() && layers.keys().copied().eq(0..layers.len()))?;
        p.layers = layers.into_values().collect();
    }
    clips::restore(&mut world)?;
    p.world = Arc::new(world);
    for id in p.variants.keys() {
        require(id.0 == Kind::Variant && p.item(*id).is_ok())?
    }
    Ok(())
}

// 掃除の候補は、今回外れた入口が実際に指していた内容だけ。
pub(super) fn references(root: &Path, m: &Manifest) -> Result<BTreeSet<Part>> {
    let mut refs = BTreeSet::from_iter(m.files.iter().cloned());
    let dir = folder(root, m.generation);
    tiles::local(&dir)?;
    let undo = dir.join("undo.json");
    if tiles::exists(&undo)? {
        let u = manifest(&fs::read(undo)?)?;
        require(u.generation == m.generation)?;
        refs.extend(u.files)
    }
    Ok(refs)
}
pub(super) fn collect(root: &Path, live: &[Manifest], mut obsolete: BTreeSet<Part>) -> Result<()> {
    for m in live {
        for part in references(root, m)? {
            obsolete.remove(&part);
        }
    }
    for part in obsolete {
        if part.kind == "assets" {
            continue;
        }
        let path = part.path(root)?;
        let marker = path.parent().unwrap().join(".theorenderer");
        if tiles::local(&marker).is_ok()
            && fs::read_to_string(marker).ok().as_ref() == Some(&part.kind)
            && part.load(root).is_ok()
        {
            fs::remove_file(path)?
        }
    }
    Ok(())
}
