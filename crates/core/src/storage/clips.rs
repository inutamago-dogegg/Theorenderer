use super::*;
use serde_json::{Value as Json, json};
use std::{collections::BTreeSet, io::Read, sync::OnceLock};
use theocore::shelf::{self, Shelf, stream};

const TOOL: &str = "Theorenderer";
const LINK: &str = "theoClip";
const PENDING_RATING: &str = "theoPendingRating";
static CONFIG: OnceLock<PathBuf> = OnceLock::new();
pub fn configure(dir: PathBuf) {
    let _ = CONFIG.set(dir);
}

// 他の crate の試験から呼ばれるときは、この crate に cfg(test) が付かない。
fn test_profile(dir: &Path) -> Option<&Path> {
    if dir.ends_with("deps") {
        return dir.parent();
    }
    let build = dir.parent()?.parent()?;
    if dir.ends_with("out") && build.ends_with("build") {
        return build.parent();
    }
    None
}

fn test_root() -> Option<PathBuf> {
    static START: OnceLock<u128> = OnceLock::new();
    let run = START.get_or_init(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    });
    let name = format!("test-clips-{}-{run}", std::process::id());
    if let Some(base) = std::env::var_os("THEORENDERER_TEST_CLIPS") {
        return Some(PathBuf::from(base).join(name));
    }
    let exe = std::env::current_exe().expect("実行場所");
    let dir = exe.parent()?;
    let profile = match test_profile(dir) {
        Some(profile) => profile,
        None if cfg!(test) => dir.parent()?,
        None => return None,
    };
    Some(profile.join(name))
}
pub fn staging() -> Result<PathBuf> {
    let dir = data()?.join("reference-cache");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}
fn data() -> Result<PathBuf> {
    test_root()
        .or_else(|| std::env::var_os("THEORENDERER_CONFIG").map(PathBuf::from))
        .or_else(|| CONFIG.get().cloned())
        .filter(|p| p.is_absolute())
        .ok_or_else(|| Error::other("設定の保存先を確認してください"))
}
fn problem(e: shelf::Error) -> Error {
    match e {
        shelf::Error::Full(_) => {
            Error::new(ErrorKind::StorageFull, "資料を保存する空きがありません")
        }
        shelf::Error::TooLarge(_) => Error::other("資料が大きすぎて棚に置けません"),
        _ => Error::other("資料棚を読み書きできません。保存先を確認してください"),
    }
}
fn location() -> Result<PathBuf> {
    if let Some(dir) = test_root() {
        return Ok(dir.join("clips"));
    }
    if let Some(dir) = std::env::var_os("THEORENDERER_SHELF") {
        let path = PathBuf::from(dir);
        require(path.is_absolute())?;
        return Ok(path);
    }
    require(std::env::var_os("THEORENDERER_REPLAY").is_none())?;
    shelf::default_dir().map_err(problem)
}
fn open_shelf() -> Result<Shelf> {
    Shelf::open(location()?, TOOL).map_err(problem)
}
pub fn list() -> Result<shelf::Listing> {
    open_shelf()?.list().map_err(problem)
}
pub fn visibility(id: &str, show: bool) -> Result<()> {
    let shelf = open_shelf()?;
    if show { shelf.show(id) } else { shelf.hide(id) }.map_err(problem)
}
fn label(i: &Item, key: &str) -> String {
    match i.values.get(key) {
        Some(Value::Text(s)) => s.clone(),
        _ => String::new(),
    }
}
fn key(hash: &str) -> String {
    format!(
        "{}-{}-{}-{}-{}",
        &hash[..8],
        &hash[8..12],
        &hash[12..16],
        &hash[16..20],
        &hash[20..32]
    )
}
fn verify(s: &Shelf, id: &str, info: &Json, file: &AssetFile) -> Result<()> {
    let found = s.info(id).map_err(problem)?;
    require(
        found["tool"] == TOOL
            && found["theorenderer"] == info["theorenderer"]
            && found["ext"] == info["ext"]
            && found["size"] == info["size"],
    )?;
    let mut source = s.source(id).map_err(problem)?;
    require(
        asset::stream(
            &mut source,
            io::sink(),
            &std::sync::atomic::AtomicBool::new(false),
        )? == (file.hash.clone(), file.bytes),
    )
}
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn scratch() -> Result<Scratch> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let path = staging()?.join(format!(
        "transfer-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    fs::create_dir(&path)?;
    Ok(Scratch(path))
}
fn publish_clip(s: &Shelf, file: &AssetFile, mut info: Json) -> Result<String> {
    let hash = digest(&serde_json::to_vec(&info)?);
    for n in 0..32 {
        let id = key(&if n == 0 {
            hash.clone()
        } else {
            digest(format!("{hash}-{n}").as_bytes())
        });
        if s.info(&id).is_ok() {
            if verify(s, &id, &info, file).is_ok() {
                return Ok(id);
            }
            continue;
        }
        let tmp = scratch()?;
        info["id"] = json!(id);
        let mut req = json!({"id":id,"offset":0,"info":info});
        let mut input = file.open_verified()?;
        let mut buf = vec![0; stream::PART];
        let mut offset = 0u64;
        loop {
            let len = input.read(&mut buf)?;
            if len == 0 {
                break;
            }
            req["offset"] = json!(offset);
            stream::chunk(&tmp.0, &req, &buf[..len]).map_err(problem)?;
            offset += len as u64;
        }
        require(offset == file.bytes)?;
        stream::finish(&tmp.0, &req).map_err(problem)?;
        match s.add(&tmp.0, &id, &id, None) {
            Ok(()) => {}
            Err(shelf::Error::Exists(_) | shelf::Error::Unfinished(_)) => continue,
            Err(e) => return Err(problem(e)),
        }
        verify(s, &id, &info, file)?;
        return Ok(id);
    }
    Err(Error::other("資料の番号を割り当てられません"))
}
fn asset_ids(i: &Item) -> BTreeSet<Id> {
    i.values
        .values()
        .flat_map(Value::refs)
        .filter(|k| k.0 == Kind::Asset)
        .collect()
}
fn artwork(p: &Project) -> BTreeSet<Id> {
    let mut ids: BTreeSet<_> = p
        .world
        .items
        .values()
        .filter(|i| i.id.0 != Kind::Reference)
        .flat_map(|i| asset_ids(i))
        .collect();
    for layer in &p.layers {
        ids.extend(layer.values.values().flat_map(Value::refs));
        if let Content::Vector(lines) = &layer.content {
            ids.extend(lines.iter().filter_map(|l| l.ink.image))
        }
    }
    ids.extend(p.motion.keys.iter().flat_map(|k| k.value.refs()));
    ids
}
fn prefs(value: &Json) -> Result<String> {
    let bytes = serde_json::to_vec(value)?;
    let hash = digest(&bytes);
    let dir = data()?.join("preferences");
    fs::create_dir_all(&dir)?;
    let path = dir.join(&hash);
    if !path.exists() {
        let tmp = scratch()?;
        let file = tmp.0.join("preference");
        write(&file, &bytes)?;
        if let Err(e) = fs::rename(file, &path)
            && !path.exists()
        {
            return Err(e);
        }
    }
    require(fs::read(path)? == bytes)?;
    Ok(hash)
}
fn rational(i: &mut Item) -> Result<Vec<String>> {
    let mut changed = vec![];
    for (k, v) in &mut i.values {
        if let Value::Time(t @ Time::Seconds { .. }) = v {
            let x = t.seconds();
            let mut den = 1u64;
            while (x * den as f64).fract() != 0. {
                den = den.checked_mul(2).ok_or_else(|| Error::other(BAD))?;
            }
            *t = Time::fraction((x * den as f64) as i64, den).map_err(Error::other)?;
            require(t.seconds() == x)?;
            changed.push(k.clone());
        }
    }
    Ok(changed)
}
fn media_type(file: &AssetFile, i: &Item) -> Result<&'static str> {
    let mut bytes = [0; 12];
    let mut input = File::open(file.path())?;
    let len = file.bytes.min(bytes.len() as u64) as usize;
    input.read_exact(&mut bytes[..len])?;
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Err(Error::new(
            ErrorKind::Unsupported,
            "GIFは資料棚に置けません",
        ));
    }
    Ok(if bytes.starts_with(b"\xff\xd8") {
        "jpg"
    } else if bytes.starts_with(b"RIFF") && &bytes[8..] == b"WEBP" {
        "webp"
    } else if bytes.starts_with(&[26, 69, 223, 163]) {
        "webm"
    } else if matches!(i.values.get("type"),Some(Value::Choice(t)) if t=="video") {
        "mp4"
    } else {
        "png"
    })
}
pub(super) fn split(p: &Project) -> Result<Project> {
    let mut out = p.clone();
    if p.items(Kind::Reference).next().is_none() {
        return Ok(out);
    }
    let art = artwork(p);
    let world = Arc::make_mut(&mut out.world);
    let mut external = BTreeSet::new();
    for r in p.items(Kind::Reference) {
        let ids = asset_ids(r);
        external.extend(ids.difference(&art).copied());
        let mut records = vec![];
        let mut ratings = BTreeMap::new();
        let mut selected = ids.clone();
        selected.insert(r.id);
        selected.extend(
            p.world
                .items
                .values()
                .filter(|i| {
                    matches!(i.id.0, Kind::Note | Kind::Measurement)
                        && i.link("reference") == Some(r.id)
                })
                .map(|i| i.id),
        );
        let measurements: Vec<_> = p
            .items(Kind::Measurement)
            .filter(|m| {
                m.link("reference").is_none()
                    && m.link("note").is_some_and(|n| selected.contains(&n))
            })
            .map(|m| m.id)
            .collect();
        selected.extend(measurements);
        if missing(r) {
            // 古い番号で読み戻すと消える編集を、保存済みにしない。
            for id in selected {
                let item = p.item(id).map_err(Error::other)?;
                if item.values.values().any(|v| matches!(v, Value::Text(_))) {
                    return Err(Error::other(
                        "資料の変更を保存できません。資料を棚に戻してから開き直してください。",
                    ));
                }
            }
            continue;
        }
        let shelf = open_shelf()?;
        for id in selected {
            let mut i = p.item(id).map_err(Error::other)?.clone();
            if id == r.id {
                i.extra.remove(PENDING_RATING);
                for k in ["preference", "readability", "fit"] {
                    if let Some(v) = i.values.remove(k) {
                        ratings.insert(k, v);
                    }
                }
            }
            let seconds = rational(&mut i)?;
            records.push((i, seconds));
            let stub = Arc::make_mut(world.items.get_mut(&id).unwrap());
            stub.extra.clear();
            stub.values.retain(|k, v| {
                matches!(
                    k.as_str(),
                    "type"
                        | "asset"
                        | "frames"
                        | "fps"
                        | "reference"
                        | "note"
                        | "region"
                        | "color"
                        | "shape"
                        | "start"
                        | "end"
                        | "bytes"
                        | "content"
                        | "related"
                        | "order"
                ) && !matches!(v, Value::Text(_))
            });
        }
        let record = json!(records);
        let mut links = vec![];
        for id in &ids {
            let file = p.asset_file(*id).map_err(Error::other)?;
            let ext = media_type(file, p.item(*id).map_err(Error::other)?)?;
            let info = json!({"version":1,"title":label(r,"name"),"ext":ext,"size":file.bytes,
                "theorenderer":{"items":record,"asset":id,"hash":file.hash}});
            let clip = publish_clip(&shelf, file, info)?;
            links.push((*id, clip));
        }
        let mut note = None;
        if links.is_empty() {
            let info = json!({"title":label(r,"name"),"theorenderer":{"items":record},
                "snapshot":{"format":"theo-structure","version":1,"nodes":[{"id":"1","text":"資料"}],"edges":[]}});
            let hash = digest(&serde_json::to_vec(&info)?);
            for n in 0..32 {
                let id = if n == 0 {
                    key(&hash)
                } else {
                    key(&digest(format!("{hash}-{n}").as_bytes()))
                };
                if shelf.info(&id).is_err() {
                    match shelf.snapshot(&staging()?, &id, info.clone(), None) {
                        Ok(()) => {}
                        Err(shelf::Error::Exists(_) | shelf::Error::Unfinished(_)) => continue,
                        Err(e) => return Err(problem(e)),
                    }
                }
                let saved = shelf.info(&id).map_err(problem)?;
                if saved["tool"] == TOOL && saved["theorenderer"]["items"] == record {
                    note = Some(id);
                    break;
                }
            }
            require(note.is_some())?;
        }
        let pref = if ratings.is_empty() {
            r.extra
                .get(PENDING_RATING)
                .and_then(Json::as_str)
                .map(str::to_owned)
        } else {
            Some(prefs(&json!(ratings))?)
        };
        let stub = Arc::make_mut(world.items.get_mut(&r.id).unwrap());
        stub.extra.insert(LINK.into(),json!({"note":note,"files":links,"check":digest(&serde_json::to_vec(&record)?),"rating":pref}));
    }
    let keep: BTreeSet<_> = p
        .items(Kind::Asset)
        .filter(|a| !external.contains(&a.id))
        .filter_map(|a| p.asset_file(a.id).ok())
        .map(|a| a.hash.clone())
        .collect();
    world.assets.retain(|h, _| keep.contains(h));
    Ok(out)
}
fn restore_one(world: &mut World, id: Id, link: &Json) -> Result<()> {
    let shelf = open_shelf()?;
    let links: Vec<(Id, String)> = serde_json::from_value(link["files"].clone())?;
    let mut record = Json::Null;
    if let Some(clip) = link["note"].as_str() {
        record = shelf.info(clip).map_err(problem)?["theorenderer"]["items"].clone();
        require(link["check"] == digest(&serde_json::to_vec(&record)?))?;
    }
    for (asset, clip) in links {
        let info = shelf.info(&clip).map_err(problem)?;
        let meta = &info["theorenderer"];
        require(
            meta["asset"] == json!(asset)
                && link["check"] == digest(&serde_json::to_vec(&meta["items"])?),
        )?;
        let data = world
            .assets
            .get_mut(meta["hash"].as_str().unwrap_or_default())
            .ok_or_else(|| Error::other(BAD))?;
        verify(&shelf, &clip, &info, data)?;
        if data.path().as_os_str().is_empty() {
            let ext = info["ext"].as_str().ok_or_else(|| Error::other(BAD))?;
            *data = AssetFile::new(
                location()?.join(clip).join(format!("original.{ext}")),
                data.hash.clone(),
                data.bytes,
            );
        }
        record = meta["items"].clone();
    }
    let records: Vec<(Item, Vec<String>)> = serde_json::from_value(record)?;
    for (mut i, seconds) in records {
        for k in seconds {
            if let Some(Value::Time(t)) = i.values.get_mut(&k) {
                *t = t.seconds().into()
            }
        }
        if i.id == id
            && let Some(hash) = link["rating"].as_str()
        {
            require(hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()))?;
            let path = data()?.join("preferences").join(hash);
            match fs::read(path) {
                Ok(bytes) => {
                    require(digest(&bytes) == hash)?;
                    let ratings = serde_json::from_slice::<BTreeMap<String, Value>>(&bytes)?;
                    require(
                        ratings
                            .keys()
                            .all(|k| matches!(k.as_str(), "preference" | "readability" | "fit")),
                    )?;
                    i.values.extend(ratings);
                }
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    i.extra.insert(PENDING_RATING.into(), json!(hash));
                }
                Err(e) => return Err(e),
            }
        }
        require(
            match i.id.0 {
                Kind::Reference => i.id == id,
                Kind::Note => i.link("reference") == Some(id),
                Kind::Measurement => {
                    i.link("reference") == Some(id)
                        || i.link("note")
                            .and_then(|n| world.items.get(&n))
                            .is_some_and(|n| n.link("reference") == Some(id))
                }
                Kind::Asset => asset_ids(&world.items[&id]).contains(&i.id),
                _ => false,
            } && world.items.contains_key(&i.id),
        )?;
        world.items.insert(i.id, Arc::new(i));
    }
    Ok(())
}
pub(super) fn restore(world: &mut World) -> Result<()> {
    let links: Vec<_> = world
        .items
        .values()
        .filter(|i| i.id.0 == Kind::Reference)
        .filter_map(|i| Some((i.id, i.extra.get(LINK)?.clone())))
        .collect();
    if links.is_empty() {
        return Ok(());
    }
    for (id, link) in links {
        for asset in asset_ids(&world.items[&id]) {
            let item = world.items.get(&asset).ok_or_else(|| Error::other(BAD))?;
            if let (Some(Value::Blob(hash)), Some(Value::Int(len))) =
                (item.values.get("content"), item.values.get("bytes"))
            {
                world
                    .assets
                    .entry(hash.clone())
                    .or_insert_with(|| AssetFile::new(PathBuf::new(), hash.clone(), *len as u64));
            }
        }
        let mut candidate = world.clone();
        if restore_one(&mut candidate, id, &link).is_ok() {
            *world = candidate;
        }
    }
    Ok(())
}
pub fn missing(i: &Item) -> bool {
    i.extra.contains_key(LINK)
}

// 入口を一つずつ置き換える。全世代で照合が終わるまで旧部品には触れない。
pub(super) fn migrate(
    root: &Path,
    lease: &Lease,
    mut check: impl FnMut(Step) -> Result<()>,
) -> Result<bool> {
    let mut entries = vec!["project.json".to_string()];
    if tiles::exists(&root.join("recovery.json"))? {
        entries.push("recovery.json".into())
    }
    let mut seen = BTreeSet::new();
    let mut replacements = vec![];
    let mut live = BTreeSet::new();
    let mut checked_entries = Vec::new();
    let mut obsolete = BTreeSet::new();
    while let Some(entry) = entries.pop() {
        if !seen.insert(entry.clone()) {
            continue;
        }
        let path = root.join(&entry);
        tiles::local(path.parent().unwrap())?;
        if !tiles::exists(&path)? {
            continue;
        }
        let bytes = fs::read(&path)?;
        checked_entries.push(entry.clone());
        let mut m = manifest(&bytes)?;
        if m.version != 2 {
            return Ok(false);
        }
        for name in ["previous.json", "undo.json"] {
            entries.push(format!("revision-{}/{name}", m.generation));
        }
        if m.files
            .iter()
            .any(|f| f.kind == "notes" || f.kind == "variants")
        {
            let old_notes = m
                .files
                .iter()
                .filter(|f| f.kind == "notes")
                .map(|f| f.load(root))
                .collect::<Result<Vec<_>>>()?;
            let old_ref = |i: &Item| i.id.0 == Kind::Reference && !missing(i);
            let legacy = old_notes.iter().any(|b| {
                serde_json::from_slice::<Vec<Item>>(b).is_ok_and(|v| v.iter().any(old_ref))
            });
            if !legacy && !m.files.iter().any(|f| f.kind == "variants") {
                live.extend(m.files);
                continue;
            }
            let p = read(root, &entry)?;
            let needs = |p: &Project| p.items(Kind::Reference).any(|r| !missing(r));
            if legacy || p.variants.values().any(|v| needs(&v.base)) {
                check(Step::Prepare)?;
                for r in p.items(Kind::Reference).filter(|r| !missing(r)) {
                    for a in asset_ids(r) {
                        p.asset_file(a).map_err(Error::other)?.open_verified()?;
                    }
                }
                let (header, files) = parts::save(root, &p)?;
                if files != m.files {
                    obsolete.extend(m.files);
                    m.files = files;
                    m.project = header;
                    let encoded = serde_json::to_vec(&m)?;
                    let mut probe = manifest(&encoded)?.project;
                    parts::load(root, &mut probe, &m.files)?;
                    require(probe.world == p.world && probe.variants == p.variants)?;
                    replacements.push((path, bytes, encoded));
                }
            }
        }
        live.extend(m.files);
    }
    // 途中で止まっても、次に開いたときに未使用になった部品だけを整理する。
    let Ok(config) = data() else {
        require(replacements.is_empty())?;
        return Ok(false);
    };
    let journal = config
        .join("clip-migration")
        .join(digest(root.canonicalize()?.as_os_str().as_encoded_bytes()));
    if journal.exists() {
        let pending: BTreeSet<parts::Part> = serde_json::from_slice(&fs::read(&journal)?)?;
        obsolete.extend(pending);
    }
    if replacements.is_empty() && obsolete.is_empty() {
        return Ok(false);
    }
    let _lock = WriteLock::acquire(root)?;
    lease.verify(root)?;
    if !replacements.is_empty() {
        let dir = journal.parent().unwrap();
        fs::create_dir_all(dir)?;
        let tmp = scratch()?;
        let path = tmp.0.join("cleanup");
        write(&path, &serde_json::to_vec(&obsolete)?)?;
        replace_entry(&path, dir, journal.file_name().unwrap())?;
    }
    for (path, before, after) in replacements {
        let parent = path.parent().unwrap();
        let tmp = parent.join(format!(
            ".clips-{}-{}.tmp",
            std::process::id(),
            digest(&after)
        ));
        if tiles::exists(&tmp)? {
            require(fs::read(&tmp)? == after)?
        } else {
            write(&tmp, &after)?
        }
        check(Step::Publish)?;
        require(fs::read(&path)? == before)?;
        replace_entry(&tmp, parent, path.file_name().unwrap())?;
    }
    check(Step::Backup)?;
    for entry in checked_entries {
        let p = read(root, &entry)?;
        require(
            !p.items(Kind::Reference).any(missing)
                && !p
                    .variants
                    .values()
                    .any(|v| v.base.items(Kind::Reference).any(missing)),
        )?;
    }
    for f in obsolete.difference(&live) {
        if !matches!(f.kind.as_str(), "notes" | "variants" | "assets") {
            continue;
        }
        let path = f.path(root)?;
        if !tiles::exists(&path)? {
            continue;
        }
        if f.kind == "assets" {
            AssetFile::new(path.clone(), f.hash.clone(), f.len).open_verified()?;
        } else {
            f.load(root)?;
        }
        fs::remove_file(path)?;
    }
    fs::remove_file(journal)?;
    Ok(true)
}

pub use theocore::shelf::Listing;

// 棚の番号や元の作品の採番を、開いている作品の番号として使わない。
pub fn take(p: &Project, clip: &str) -> Result<(Id, Vec<Op>)> {
    let shelf = open_shelf()?;
    let info = shelf.info(clip).map_err(problem)?;
    let ext = info["ext"].as_str().ok_or_else(|| Error::other(BAD))?;
    let kind = match ext {
        "png" | "jpg" | "jpeg" | "webp" => "image",
        "mp4" | "webm" => "video",
        _ => return Err(Error::other("この資料は画像や動画として開けません")),
    };
    let mut source = shelf.source(clip).map_err(problem)?;
    let (hash, len) = asset::stream(
        &mut source,
        io::sink(),
        &std::sync::atomic::AtomicBool::new(false),
    )?;
    let file = AssetFile::new(
        location()?.join(clip).join(format!("original.{ext}")),
        hash,
        len,
    );
    let asset = p.next_id(Kind::Asset);
    let id = p.next_id(Kind::Reference);
    let mut ops = vec![Op::Imported(
        Item::new(asset, None).with("type", Value::Choice(kind.into())),
        file.clone(),
    )];
    let meta = &info["theorenderer"];
    if info["tool"] == TOOL
        && meta["hash"].as_str() == Some(file.sha256())
        && meta["items"].is_array()
    {
        let records: Vec<(Item, Vec<String>)> = serde_json::from_value(meta["items"].clone())?;
        let mut ids = BTreeMap::new();
        let mut next = p.next_id(Kind::Note);
        let mut measure = p.next_id(Kind::Measurement);
        for (i, _) in &records {
            let new = match i.id.0 {
                Kind::Asset if json!(i.id) == meta["asset"] => asset,
                Kind::Asset => continue,
                Kind::Reference => id,
                Kind::Note => {
                    next.1 += 1;
                    Id(Kind::Note, next.1 - 1)
                }
                Kind::Measurement => {
                    measure.1 += 1;
                    Id(Kind::Measurement, measure.1 - 1)
                }
                _ => return Err(Error::other(BAD)),
            };
            ids.insert(i.id, new);
        }
        for (mut i, _) in records {
            let Some(&new) = ids.get(&i.id) else { continue };
            i.id = new;
            if new == asset {
                ops[0] = Op::Imported(i, file.clone());
                continue;
            }
            if new == id && i.values.contains_key("frames") {
                i.values.remove("frames");
                i.values.remove("fps");
                i.values
                    .insert("type".into(), Value::Choice("image".into()));
                i.values.insert("asset".into(), Value::Ref(Some(asset)));
            } else {
                for v in i.values.values_mut() {
                    match v {
                        Value::Ref(Some(key)) => {
                            *key = *ids.get(key).ok_or_else(|| Error::other(BAD))?
                        }
                        Value::List(list) => {
                            *list = list.iter().filter_map(|k| ids.get(k).copied()).collect()
                        }
                        _ => {}
                    }
                }
            }
            ops.push(Op::Create(i));
        }
    } else {
        let name = info["title"].as_str().unwrap_or("名前のない資料");
        ops.push(Op::Create(
            Item::new(id, None)
                .with("name", Value::Text(name.into()))
                .with("type", Value::Choice(kind.into()))
                .with("asset", Value::Ref(Some(asset)))
                .with(
                    "source",
                    Value::Text(info["tool"].as_str().unwrap_or_default().into()),
                ),
        ));
    }
    Ok((id, ops))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(label: &str) -> Result<(Scratch, Project)> {
        let dir = scratch()?;
        let input = dir.0.join("sample.png");
        // 一画素の自作画像。色を変えて別の資料にする。
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut chunk = |tag: &[u8], bytes: &[u8]| {
            png.extend((bytes.len() as u32).to_be_bytes());
            png.extend(tag);
            png.extend(bytes);
            png.extend(crc32fast::hash(&[tag, bytes].concat()).to_be_bytes());
        };
        chunk(b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]);
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        let color = crc32fast::hash(label.as_bytes()).to_be_bytes();
        encoder.write_all(&[0, color[0], color[1], color[2]])?;
        chunk(b"IDAT", &encoder.finish()?);
        chunk(b"IEND", &[]);
        fs::write(&input, png)?;
        let mut editor = Editor::new(Project::new("テスト".into(), 8, 8).unwrap());
        let a = Id(Kind::Asset, 1);
        let r = Id(Kind::Reference, 1);
        let n = Id(Kind::Note, 1);
        editor
            .manual(vec![
                import_asset(
                    &dir.0,
                    &input,
                    Item::new(a, None).with("type", Value::Choice("image".into())),
                )?
                .finish()?,
                Op::Create(
                    Item::new(r, None)
                        .with("asset", Value::Ref(Some(a)))
                        .with("path", Value::Text("手元/原本.png".into()))
                        .with("preference", Value::Text("評価欄".into())),
                ),
                Op::Create(
                    Item::new(n, None)
                        .with("reference", Value::Ref(Some(r)))
                        .with("memo", Value::Text("感想欄".into()))
                        .with("start", Value::Time(0.3.into()))
                        .with("color", Value::Color([0.2, 0., 0., 1.])),
                ),
            ])
            .map_err(Error::other)?;
        Ok((dir, editor.project().clone()))
    }
    fn inspect(dir: &Path, secret: &[u8]) -> Result<()> {
        for e in fs::read_dir(dir)? {
            let path = e?.path();
            if path.is_dir() {
                inspect(&path, secret)?
            } else {
                let bytes = fs::read(path)?;
                for word in [
                    secret,
                    "手元/原本".as_bytes(),
                    "感想欄".as_bytes(),
                    "評価欄".as_bytes(),
                ] {
                    assert!(!bytes.windows(word.len()).any(|w| w == word));
                }
            }
        }
        Ok(())
    }
    #[test]
    fn portable_work_and_missing_clip() -> Result<()> {
        let (dir, p) = sample("共有")?;
        let work = dir.0.join("work");
        save(&work, &p, Mode::Create, |_| Ok(()))?;
        inspect(&work, &fs::read(dir.0.join("sample.png"))?)?;
        assert_eq!(open(&work)?, p);
        let projected = split(&p)?;
        let r = Id(Kind::Reference, 1);
        let link = &projected.item(r).unwrap().extra[LINK];
        let clip = link["files"][0][1].as_str().unwrap();
        let info = open_shelf()?.info(clip).map_err(problem)?.to_string();
        assert!(info.contains("fraction") && info.contains("感想欄") && !info.contains("評価欄"));
        let mut other = Editor::new(Project::new("別の絵".into(), 8, 8).unwrap());
        let (_, ops) = take(other.project(), clip)?;
        other.manual(ops).map_err(Error::other)?;
        assert_eq!(
            label(other.project().items(Kind::Note).next().unwrap(), "memo"),
            "感想欄"
        );
        visibility(clip, false)?;
        let away = open(&work)?;
        assert!(missing(away.item(r).unwrap()));
        assert_eq!(p.layers, away.layers);
        let copy = dir.0.join("copy");
        save(&copy, &away, Mode::Create, |_| Ok(()))?;
        inspect(&copy, &fs::read(dir.0.join("sample.png"))?)?;
        visibility(clip, true)?;
        assert_eq!(open(&copy)?, p);
        assert_eq!(open(&work)?, p);
        fs::remove_dir_all(&work)?;
        assert!(open_shelf()?.source(clip).is_ok());
        Ok(())
    }
    #[test]
    fn absent_rating_keeps_shelf_and_link() -> Result<()> {
        let (_dir, p) = sample("別")?;
        let r = Id(Kind::Reference, 1);
        let mut projected = split(&p)?;
        let mut link = projected.item(r).unwrap().extra[LINK].clone();
        link["rating"] = json!(digest(b"unavailable-rating"));
        let world = Arc::make_mut(&mut projected.world);
        Arc::make_mut(world.items.get_mut(&r).unwrap())
            .extra
            .insert(LINK.into(), link.clone());
        restore(world)?;
        let header = projected;
        assert!(!missing(header.item(r).unwrap()));
        assert_eq!(label(header.item(r).unwrap(), "path"), "手元/原本.png");
        assert_eq!(split(&header)?.item(r).unwrap().extra[LINK], link);
        Ok(())
    }
    #[test]
    fn collision_keeps_foreign_fields_and_reuses_verified_copy() -> Result<()> {
        let (dir, p) = sample("他")?;
        let file = p.asset_file(Id(Kind::Asset, 1)).unwrap();
        let info =
            json!({"version":1,"ext":"png","size":file.bytes,"theorenderer":{"hash":file.hash}});
        let occupied = key(&digest(&serde_json::to_vec(&info)?));
        let foreign = Shelf::open(location()?, "別のツール").map_err(problem)?;
        let mut other = info.clone();
        other["id"] = json!(occupied);
        other["other"] = json!({"unknown":[1,2,3]});
        let request = json!({"id":occupied,"offset":0,"info":other});
        let temp = dir.0.join("source");
        stream::chunk(&temp, &request, &fs::read(file.path())?).map_err(problem)?;
        stream::finish(&temp, &request).map_err(problem)?;
        foreign
            .add(&temp, &occupied, &occupied, None)
            .map_err(problem)?;
        let before = foreign.info(&occupied).map_err(problem)?;
        let shelf = open_shelf()?;
        let chosen = publish_clip(&shelf, file, info.clone())?;
        assert_ne!(chosen, occupied);
        assert_eq!(publish_clip(&shelf, file, info)?, chosen);
        assert_eq!(foreign.info(&occupied).map_err(problem)?, before);
        assert!(
            list()?
                .items
                .iter()
                .any(|i| i.id == occupied && i.tool.as_deref() == Some("別のツール"))
        );
        let (_, ops) = take(&p, &occupied)?;
        let mut editor = Editor::new(p);
        editor.manual(ops).map_err(Error::other)?;
        assert_eq!(editor.project().items(Kind::Reference).count(), 2);
        Ok(())
    }
    #[test]
    fn migration_keeps_original_until_verified() -> Result<()> {
        let (dir, p) = sample("移行")?;
        let work = dir.0.join("work");
        save(&work, &p, Mode::Create, |_| Ok(()))?;
        let path = work.join("project.json");
        let mut old = manifest(&fs::read(&path)?)?;
        (old.project, old.files) = parts::save_parts(&work, &p)?;
        let original = serde_json::to_vec(&old)?;
        fs::write(&path, &original)?;
        let asset = open(&work)?
            .asset_file(Id(Kind::Asset, 1))
            .unwrap()
            .path()
            .to_owned();
        let bytes = fs::read(&asset)?;
        for (step, kind) in [
            (Step::Prepare, ErrorKind::StorageFull),
            (Step::Publish, ErrorKind::Interrupted),
        ] {
            let lease = Lease::acquire(&work)?;
            let failure = migrate(&work, &lease, |at| {
                if at == step { Err(kind.into()) } else { Ok(()) }
            });
            assert_eq!(failure.unwrap_err().kind(), kind);
            assert_eq!(fs::read(&path)?, original);
            assert_eq!(fs::read(&asset)?, bytes);
        }
        fs::write(&asset, b"x")?;
        assert!(migrate(&work, &Lease::acquire(&work)?, |_| Ok(())).is_err());
        assert_eq!(fs::read(&path)?, original);
        fs::write(&asset, &bytes)?;
        {
            let lease = Lease::acquire(&work)?;
            assert!(
                migrate(&work, &lease, |step| if step == Step::Backup {
                    Err(ErrorKind::Interrupted.into())
                } else {
                    Ok(())
                })
                .is_err()
            );
            assert_eq!(open(&work)?, p);
            assert!(asset.exists());
        }
        let (_writer, state) = Writer::open(work.clone())?;
        assert_eq!(state.project, p);
        assert!(!asset.exists());
        inspect(&work, &bytes)?;
        Ok(())
    }

    #[test]
    fn clip_cache_and_shelf_share_an_isolated_root() {
        let root = test_root().unwrap();
        assert!(root.is_absolute());
        assert_eq!(data().unwrap(), root);
        assert_eq!(location().unwrap(), root.join("clips"));
        if let Some(base) = std::env::var_os("THEORENDERER_TEST_CLIPS") {
            assert_eq!(root.parent(), Some(Path::new(&base)));
        }
    }

    #[test]
    fn clip_test_profile_covers_both_cargo_layouts() {
        let profile = Path::new("target/debug");
        for subdir in ["deps", "build/theo_assist-123/out"] {
            assert_eq!(test_profile(&profile.join(subdir)), Some(profile));
        }
        assert_eq!(test_profile(profile), None);
        assert_eq!(test_profile(Path::new("dist/app/out")), None);
    }
}
