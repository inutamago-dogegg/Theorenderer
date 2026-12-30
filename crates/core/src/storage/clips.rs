use super::*;
use serde_json::{Value as Json, json};
use std::{collections::BTreeSet, io::Read, sync::OnceLock};
use theocore::shelf::{self, Shelf, stream};

pub mod calculations;
mod merge;
pub mod song;

fn retry<T>(
    mut write: impl FnMut() -> std::result::Result<T, shelf::Error>,
) -> std::result::Result<T, shelf::Error> {
    for _ in 0..2 {
        match write() {
            Err(shelf::Error::Busy(_)) => std::thread::sleep(std::time::Duration::from_millis(80)),
            result => return result,
        }
    }
    write()
}

pub const TOOL: &str = "Theorenderer";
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
    if !dir.ends_with("out") {
        return None;
    }
    // cargo の版により build/<名前>/out と build/<名前>/<番号>/out の二通りがある。
    let build = dir
        .ancestors()
        .skip(2)
        .take(2)
        .find(|at| at.ends_with("build"))?;
    build.parent()
}

#[cfg(test)]
static SHARED_TEST_ROOT: OnceLock<PathBuf> = OnceLock::new();
fn test_root() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(root) = SHARED_TEST_ROOT.get() {
        return Some(root.clone());
    }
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
/// 取り込みの途中の写しは、棚に入った後は要らない。前に閉じるまでに残った分を消す。
/// ほかの窓が使っている間は触らない。棚に無い物は残す。
pub fn tidy_cache() -> Result<Option<thread::JoinHandle<Result<()>>>> {
    static USING: std::sync::OnceLock<File> = std::sync::OnceLock::new();
    let dir = staging()?;
    let (lock, alone) = set_aside(&dir)?;
    let _ = USING.set(lock);
    if !alone {
        return Ok(None);
    }
    Ok(Some(thread::Builder::new().spawn(move || {
        crate::priority::background();
        drop_shelved(&dir.join("old"), &open_shelf()?)
    })?))
}
fn set_aside(dir: &Path) -> Result<(File, bool)> {
    tiles::local(dir)?;
    let lock = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(".use"))?;
    let alone = lock.try_lock().is_ok();
    let old = dir.join("old");
    if alone {
        fs::create_dir_all(&old)?;
        for entry in fs::read_dir(dir)?.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if name.starts_with("transfer-") && entry.file_type()?.is_dir() {
                let _ = fs::remove_dir_all(entry.path());
            } else if name.starts_with(".paste-") && entry.file_type()?.is_file() {
                let _ = fs::remove_file(entry.path());
            }
        }
        for entry in fs::read_dir(dir.join("assets"))
            .into_iter()
            .flatten()
            .flatten()
        {
            if !entry.file_type()?.is_file() {
                continue;
            }
            if entry.file_name().to_string_lossy().starts_with(".import-") {
                let _ = fs::remove_file(entry.path());
            } else {
                let _ = fs::rename(entry.path(), old.join(entry.file_name()));
            }
        }
        lock.unlock()?;
    }
    lock.lock_shared()?;
    Ok((lock, alone))
}
fn drop_shelved(old: &Path, shelf: &Shelf) -> Result<()> {
    let mut sizes = BTreeMap::<u64, BTreeSet<String>>::new();
    for entry in fs::read_dir(old)?.flatten() {
        if let Ok(name) = entry.file_name().into_string() {
            sizes
                .entry(entry.metadata()?.len())
                .or_default()
                .insert(name);
        }
    }
    if sizes.is_empty() {
        return Ok(());
    }
    let stop = std::sync::atomic::AtomicBool::new(false);
    for clip in shelf.list().map_err(problem)?.items {
        let Ok((count, missing)) = shelf.frames(&clip.id) else {
            continue;
        };
        for n in (0..count).filter(|n| missing.binary_search(n).is_err()) {
            let Ok(mut file) = shelf.frame(&clip.id, n) else {
                continue;
            };
            let Some(names) = sizes.get_mut(&file.metadata()?.len()) else {
                continue;
            };
            if names.is_empty() {
                continue;
            }
            let (hash, _) = asset::stream(&mut file, io::sink(), &stop)?;
            if names.remove(&hash) {
                fs::remove_file(old.join(hash))?;
            }
        }
    }
    Ok(())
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
pub const PENDING_MESSAGE: &str = "棚にはまだ保存できていません。入力はここに残っています。\n少し待ってから「保存」を押してください";

#[derive(Debug)]
struct ShelfBusy;
impl std::fmt::Display for ShelfBusy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(PENDING_MESSAGE)
    }
}
impl std::error::Error for ShelfBusy {}

pub fn busy(e: &Error) -> bool {
    e.get_ref().is_some_and(|cause| cause.is::<ShelfBusy>())
}

fn problem(e: shelf::Error) -> Error {
    match e {
        shelf::Error::Changed(_) => Error::other(
            "ほかの画面で資料が変わりました。\n入力は残っています。内容を確認して、もう一度保存してください",
        ),
        shelf::Error::Busy(_) => Error::new(ErrorKind::WouldBlock, ShelfBusy),
        shelf::Error::Full(_) => {
            Error::new(ErrorKind::StorageFull, "資料を保存する空きがありません")
        }
        shelf::Error::TooLarge(_) => {
            Error::other("資料の情報は8 MiB、画像や動画は合計64 GiBまでです。入力は残っています")
        }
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
    let Ok(config) = data() else {
        return shelf::default_dir().map_err(problem);
    };
    let settings = config.join("reference-shelf.json");
    match fs::read(settings) {
        Ok(bytes) => {
            let path: PathBuf = serde_json::from_slice(&bytes)?;
            require(path.is_absolute())?;
            Ok(path)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => shelf::default_dir().map_err(problem),
        Err(e) => Err(e),
    }
}
pub fn can_choose_shelf() -> bool {
    test_root().is_none()
        && std::env::var_os("THEORENDERER_SHELF").is_none()
        && std::env::var_os("THEORENDERER_REPLAY").is_none()
}
pub fn choose_shelf(path: &Path) -> Result<()> {
    require(can_choose_shelf() && path.is_absolute())?;
    Shelf::open(path, TOOL)
        .map_err(problem)?
        .list()
        .map_err(problem)?;
    let dir = data()?;
    fs::create_dir_all(&dir)?;
    let tmp = dir.join("reference-shelf.json.tmp");
    fs::write(&tmp, serde_json::to_vec(path)?)?;
    fs::rename(tmp, dir.join("reference-shelf.json"))
}
pub fn open_shelf() -> Result<Shelf> {
    Shelf::open(location()?, TOOL).map_err(problem)
}
pub fn list() -> Result<shelf::Listing> {
    let shelf = open_shelf()?;
    let mut listing = shelf.list().map_err(problem)?;
    let mut latest = BTreeMap::new();
    let mut hidden = BTreeSet::new();
    for row in &listing.items {
        if row.removed || row.tool.as_deref() != Some(TOOL) {
            continue;
        }
        let Ok(info) = shelf.info(&row.id) else {
            continue;
        };
        let meta = &info["theorenderer"];
        // 連番は一枚目が同じでも、続きが異なる別の資料になり得る。
        if info.get("frames").is_some() {
            continue;
        }
        let Some(hash) = meta["hash"].as_str() else {
            continue;
        };
        let Some(items) = meta["items"].as_array() else {
            continue;
        };
        let Some(reference) = items.iter().find_map(|pair| {
            serde_json::from_value::<Item>(pair[0].clone())
                .ok()
                .filter(|i| i.id.0 == Kind::Reference)
        }) else {
            continue;
        };
        let group = (
            hash.to_owned(),
            reference.id,
            label(&reference, "source"),
            label(&reference, "path"),
            meta["asset"].to_string(),
        );
        let Ok(time) =
            fs::metadata(location()?.join(&row.id).join("clip.json")).and_then(|m| m.modified())
        else {
            continue;
        };
        let candidate = (time, row.id.clone());
        if let Some(old) = latest.insert(group.clone(), candidate.clone()) {
            hidden.insert(old.clone().min(candidate.clone()).1);
            latest.insert(group, old.max(candidate));
        }
    }
    listing.items.retain(|i| !hidden.contains(&i.id));
    Ok(listing)
}
pub fn caption<'a>(kind: &str, notes: impl Iterator<Item = &'a Item>) -> String {
    let mut caption = match kind {
        "sequence" => "連番",
        "video" => "動画",
        "gif" => "GIF",
        "web" => "ページ",
        _ => "画像",
    }
    .to_owned();
    for note in notes {
        if let Some(Value::Text(category)) = note.values.get("category")
            && !category.is_empty()
            && !caption.split(['　', '・']).any(|v| v == category)
        {
            caption.push(if caption.contains('　') {
                '・'
            } else {
                '　'
            });
            caption.push_str(category);
        }
    }
    caption
}

pub fn preview_source(id: &str) -> Result<(PathBuf, String)> {
    let shelf = open_shelf()?;
    let info = shelf.info(id).map_err(problem)?;
    let ext = info["ext"].as_str().ok_or_else(|| Error::other(BAD))?;
    require(matches!(
        ext,
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "mp4" | "mov" | "webm"
    ))?;
    shelf.frame(id, 0).map_err(problem)?;
    let kind = match ext {
        _ if info["frames"].is_array() => "sequence",
        "mp4" | "mov" | "webm" => "video",
        "gif" => "gif",
        _ => "image",
    };
    let notes = info["theorenderer"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|pair| serde_json::from_value::<Item>(pair[0].clone()).ok())
        .filter(|i| i.id.0 == Kind::Note)
        .collect::<Vec<_>>();
    Ok((
        location()?.join(id).join(format!("original.{ext}")),
        caption(kind, notes.iter()),
    ))
}

pub fn clip_id(p: &Project, r: &Item) -> Option<String> {
    if let Some(key) = web_identity(r) {
        return Some(p.world.clips.0.lock().ok()?.get(&(r.id, key))?.clip.clone());
    }
    if let Some(id) = song::clip(r) {
        return Some(id.to_owned());
    }
    let file = p.asset_file(r.link("asset")?).ok()?;
    let guard = p.world.clips.0.lock().ok()?;
    Some(guard.get(&(r.id, file.hash.clone()))?.clip.clone())
}
fn web_identity(r: &Item) -> Option<String> {
    (r.link("asset").is_none()
        && matches!(r.values.get("type"), Some(Value::Choice(t)) if t == "web"))
    .then(|| format!("web:{}", label(r, "source")))
}

pub fn visibility(id: &str, show: bool) -> Result<()> {
    let shelf = open_shelf()?;
    retry(|| if show { shelf.show(id) } else { shelf.hide(id) }).map_err(problem)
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
            && found["frames"] == info["frames"]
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
// 棚へ渡す間だけの置き場には、写しを書かず同じ中身を指す。できない所だけ写す。
fn lend(file: &AssetFile, to: &Path) -> Result<()> {
    let mut input = file.open_verified()?;
    if fs::hard_link(file.path(), to).is_err() {
        io::copy(&mut input, &mut File::create_new(to)?)?;
    }
    Ok(())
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
        let dir = tmp.0.join(&id);
        fs::create_dir(&dir)?;
        write(&dir.join("info.json"), &bounded(&info)?)?;
        let ext = info["ext"].as_str().ok_or_else(|| Error::other(BAD))?;
        lend(file, &dir.join(format!("original.{ext}")))?;
        match retry(|| s.add(&tmp.0, &id, &id, None)) {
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
    let mut ids: BTreeSet<_> = i
        .values
        .values()
        .flat_map(Value::refs)
        .filter(|k| k.0 == Kind::Asset)
        .collect();
    if i.id.0 == Kind::Object
        && let Ok(Some(mix)) = crate::motion_mix::read(i)
    {
        ids.extend(mix.0.iter().filter_map(|c| c.source));
    }
    ids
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

// 作品を先に公開した場合は、再開時に済んだ変更を二重に送らない。
fn receipt(clip: &str, mark: &str, base: &str, check: &str) -> Result<PathBuf> {
    let key = digest(&serde_json::to_vec(&(clip, mark, base, check))?);
    Ok(data()?.join("preferences").join(format!("saved-{key}")))
}

fn remember(seen: &Seen, saved: &Seen) -> Result<()> {
    let path = receipt(&seen.clip, &seen.mark, &seen.check, &saved.check)?;
    let tmp = scratch()?;
    let file = tmp.0.join("receipt");
    let ids: Vec<_> = saved.ids.iter().collect();
    write(&file, &serde_json::to_vec(&(&saved.mark, ids))?)?;
    if let Err(e) = fs::rename(file, &path)
        && !path.exists()
    {
        return Err(e);
    }
    Ok(())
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
        return Ok("gif");
    }
    Ok(if bytes.starts_with(b"\xff\xd8") {
        "jpg"
    } else if bytes.starts_with(b"RIFF") && &bytes[8..] == b"WEBP" {
        "webp"
    } else if bytes.starts_with(&[26, 69, 223, 163]) {
        "webm"
    } else if matches!(i.values.get("type"),Some(Value::Choice(t)) if t=="video") {
        if label(i, "name").to_ascii_lowercase().ends_with(".mov") || &bytes[8..] == b"qt  " {
            "mov"
        } else {
            "mp4"
        }
    } else {
        "png"
    })
}
#[derive(Clone, Default, Debug)]
pub(crate) struct Session(Arc<std::sync::Mutex<Entries>>);
type Entries = BTreeMap<(Id, String), Seen>;
impl PartialEq for Session {
    // 棚の印は窓ごとの保存状態。作品や取り消し履歴の比較には含めない。
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
#[derive(Clone, Debug)]
struct Seen {
    clip: String,
    mark: String,
    check: String,
    ids: BTreeMap<Id, Id>,
    frames: BTreeMap<Id, Json>,
    missing: Vec<usize>,
    title: String,
    order: Vec<Id>,
    fps: Option<f64>,
}
fn rate(r: &Item) -> Option<f64> {
    r.values
        .get("fps")
        .and_then(|v| v.number().ok())
        .filter(|n| *n > 0.)
}
fn frame_ids(r: &Item) -> Vec<Id> {
    match r.values.get("frames") {
        Some(Value::List(v)) => v.clone(),
        _ => vec![],
    }
}
fn bounded(info: &Json) -> Result<Vec<u8>> {
    let bytes = serde_json::to_vec(info)?;
    if bytes.len() > 8 * 1024 * 1024 {
        return Err(Error::other(
            "資料の情報が8 MiBを超えました。\n入力は残っています。囲みや測定結果の量を確認してください",
        ));
    }
    Ok(bytes)
}
fn sequence_clip(s: &Shelf, files: &[&AssetFile], mut info: Json) -> Result<String> {
    let id = key(&digest(&bounded(&info)?));
    if s.info(&id).is_ok() {
        verify(s, &id, &info, files[0])?;
        let (count, missing) = s.frames(&id).map_err(problem)?;
        require(count == files.len() && missing.is_empty())?;
        let dir = location()?.join(&id);
        for (index, file) in files.iter().enumerate().skip(1) {
            let name = info["frames"][index]["name"]
                .as_str()
                .ok_or_else(|| Error::other(BAD))?;
            AssetFile::new(dir.join(name), file.hash.clone(), file.bytes).open_verified()?;
        }
        return Ok(id);
    }
    let tmp = scratch()?;
    let dir = tmp.0.join(&id);
    fs::create_dir_all(dir.join("frames"))?;
    info["id"] = json!(id);
    write(&dir.join("info.json"), &bounded(&info)?)?;
    for (index, f) in files.iter().enumerate() {
        let name = info["frames"][index]["name"]
            .as_str()
            .ok_or_else(|| Error::other(BAD))?;
        lend(f, &dir.join(name))?;
    }
    retry(|| s.add(&tmp.0, &id, &id, None)).map_err(problem)?;
    Ok(id)
}
fn members(p: &Project, r: &Item, ids: &BTreeSet<Id>) -> BTreeSet<Id> {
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
            m.link("reference").is_none() && m.link("note").is_some_and(|n| selected.contains(&n))
        })
        .map(|m| m.id)
        .collect();
    selected.extend(measurements);

    selected
}
fn contents(
    p: &Project,
    r: &Item,
    selected: &BTreeSet<Id>,
) -> Result<(Json, BTreeMap<String, Value>)> {
    let mut records = vec![];
    let mut ratings = BTreeMap::new();
    for &id in selected {
        let mut i = p.item(id).map_err(Error::other)?.clone();
        if id == r.id {
            i.extra.remove(PENDING_RATING);
            for k in ["preference", "readability", "fit"] {
                if let Some((key, value)) = i.values.remove_entry(k) {
                    ratings.insert(key, value);
                }
            }
        }
        let seconds = rational(&mut i)?;
        records.push((i, seconds));
    }
    Ok((json!(records), ratings))
}
pub(super) fn split(p: &Project) -> Result<Project> {
    project(p, true, true)
}
pub(super) fn project(p: &Project, live: bool, retry_busy: bool) -> Result<Project> {
    project_inner(p, live, retry_busy, false)
}
pub(super) fn past(p: &Project) -> Result<Project> {
    project_inner(p, false, false, true)
}
fn project_inner(p: &Project, live: bool, retry_busy: bool, readonly: bool) -> Result<Project> {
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
        let selected = members(p, r, &ids);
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
        let (record, ratings) = contents(p, r, &selected)?;
        for id in selected {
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

        let mut links = vec![];
        let check = digest(&bounded(&record)?);
        let sequence = match r.values.get("frames") {
            Some(Value::List(v)) if !v.is_empty() => Some(v),
            _ => None,
        };
        let order = sequence
            .cloned()
            .unwrap_or_else(|| ids.iter().copied().collect());
        require(order.len() <= 10_000)?;
        let first = order.first().copied();
        let file = first
            .map(|id| p.asset_file(id).map_err(Error::other))
            .transpose()?;
        let identity = (
            r.id,
            file.map(|f| f.hash.clone())
                .or_else(|| web_identity(r))
                .unwrap_or_else(|| song::identity(r)),
        );
        let previous = p.world.clips.0.lock().unwrap().get(&identity).cloned();
        if sequence.is_some()
            && previous.is_none()
            && p.world
                .clips
                .0
                .lock()
                .unwrap()
                .iter()
                .any(|((id, _), entry)| *id == r.id && !entry.frames.is_empty())
        {
            return Err(Error::other("連番の一枚目は変更できません"));
        }
        if readonly && previous.is_none() {
            return Err(Error::other("資料を保存してから前の形を残してください"));
        }
        let mut note = None;
        let mut frames = BTreeMap::new();
        if let Some(mut seen) = previous {
            if live
                && check != seen.check
                && (song::clip(r).is_none() || shelf.inspect(&seen.clip).is_ok())
            {
                let original = seen.clone();
                prefs(&record)?;
                let mut changes = 0;
                loop {
                    seen = original.clone();
                    let (mut info, mark) = shelf.inspect(&seen.clip).map_err(problem)?;
                    if !info["theorenderer"].is_object() && !info["theorenderer"].is_null() {
                        return Err(Error::other(BAD));
                    }
                    // 旧形式の作品にはまだ控えがない。更新前の世代も開けるようにする。
                    if let Some(old) = info["theorenderer"].get("items").filter(|v| v.is_array()) {
                        prefs(old)?;
                    }
                    let merged = merge::items(&mut seen, &record, &mut info["theorenderer"])?;
                    info["theorenderer"]["items"] = merged;
                    if let (Some(id), Some(f)) = (first, file) {
                        info["theorenderer"]["asset"] =
                            json!(seen.ids.get(&id).copied().unwrap_or(id));
                        info["theorenderer"]["hash"] = json!(f.hash);
                    }
                    let title = label(r, "name");
                    if title != seen.title {
                        if song::clip(r).is_none() || info["tool"] == TOOL {
                            info["title"] = json!(title);
                        }
                        seen.title = title;
                    }
                    if sequence.is_some() && (seen.order != order || seen.fps != rate(r)) {
                        require(
                            seen.order.first() == order.first() && seen.order.len() == order.len(),
                        )?;
                        let current = info["frames"].as_array().ok_or_else(|| Error::other(BAD))?;
                        let by_name: BTreeMap<_, _> = current
                            .iter()
                            .map(|v| (v["name"].as_str().unwrap_or_default(), v))
                            .collect();
                        let mut rows = current.clone();
                        let mut present = order.iter();
                        for (index, row) in rows.iter_mut().enumerate() {
                            if seen.missing.binary_search(&index).is_ok()
                                && current.len() != order.len()
                            {
                                continue;
                            }
                            let key = present.next().ok_or_else(|| Error::other(BAD))?;
                            let entry =
                                seen.frames.get_mut(key).ok_or_else(|| Error::other(BAD))?;
                            let name = entry["name"].as_str().ok_or_else(|| Error::other(BAD))?;
                            *row = (*by_name.get(name).ok_or_else(|| Error::other(BAD))?).clone();
                            if seen.fps != rate(r)
                                && let Some(fps) = rate(r)
                            {
                                row["duration"] = json!(1000. / fps);
                            }
                            entry.clone_from(row);
                        }
                        require(present.next().is_none())?;
                        info["frames"] = Json::Array(rows);
                        seen.order = order.clone();
                        seen.fps = rate(r);
                    }
                    bounded(&info)?;
                    let update = || shelf.update(&seen.clip, &mark, info.clone());
                    match if retry_busy { retry(update) } else { update() } {
                        Ok(mark) => {
                            seen.mark = mark;
                            seen.check = check.clone();
                            if retry_busy {
                                remember(&original, &seen)?;
                            }
                            break;
                        }
                        Err(shelf::Error::Changed(_)) if changes < 8 => changes += 1,
                        Err(e) => return Err(problem(e)),
                    }
                }
                p.world
                    .clips
                    .0
                    .lock()
                    .unwrap()
                    .insert(identity.clone(), seen.clone());
            }
            frames = seen.frames;
            if let Some(id) = first {
                links.push((id, seen.clip))
            } else {
                note = Some(seen.clip)
            }
        } else if let (Some(id), Some(file)) = (first, file) {
            let ext = media_type(file, p.item(id).map_err(Error::other)?)?;
            let mut info = json!({"version":1,"title":label(r,"name"),"ext":ext,"size":file.bytes,
                "theorenderer":{"items":record,"asset":id,"hash":file.hash}});
            let clip = if sequence.is_some() {
                let mut files = vec![];
                let mut rows = vec![];
                for (n, &asset) in order.iter().enumerate() {
                    let f = p.asset_file(asset).map_err(Error::other)?;
                    require(media_type(f, p.item(asset).map_err(Error::other)?)? == ext)?;
                    let name = if n == 0 {
                        format!("original.{ext}")
                    } else {
                        format!("frames/{:06}.{ext}", n + 1)
                    };
                    let mut row = json!({"name":name,"size":f.bytes});
                    if let Some(fps) = r
                        .values
                        .get("fps")
                        .and_then(|v| v.number().ok())
                        .filter(|v| *v > 0.)
                    {
                        row["duration"] = json!(1000. / fps)
                    }
                    frames.insert(asset, row.clone());
                    rows.push(row);
                    files.push(f);
                }
                info["frames"] = Json::Array(rows);
                sequence_clip(&shelf, &files, info)?
            } else {
                bounded(&info)?;
                publish_clip(&shelf, file, info)?
            };
            links.push((id, clip));
        } else {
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
                    let root = staging()?;
                    match retry(|| shelf.snapshot(&root, &id, info.clone(), None)) {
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
        let clip = note
            .as_ref()
            .or_else(|| links.first().map(|v| &v.1))
            .unwrap();
        if live && !p.world.clips.0.lock().unwrap().contains_key(&identity) {
            let mark = shelf.inspect(clip).map_err(problem)?.1;
            p.world.clips.0.lock().unwrap().insert(
                identity.clone(),
                Seen {
                    clip: clip.clone(),
                    mark,
                    check: check.clone(),
                    ids: BTreeMap::new(),
                    missing: vec![],
                    title: label(r, "name"),
                    order: order.clone(),
                    fps: rate(r),
                    frames: frames.clone(),
                },
            );
        }
        let binding = p.world.clips.0.lock().unwrap().get(&identity).cloned();
        let stamp = binding.as_ref().map(|v| &v.mark);
        let pending = binding
            .as_ref()
            .filter(|v| v.check != check)
            .map(|v| &v.check);
        let mapping: Vec<_> = binding.iter().flat_map(|v| v.ids.iter()).collect();
        // 履歴の復元用。作品には内容を入れず、手元の控えの印だけ残す。
        if !readonly {
            prefs(&record)?;
        }
        let names: Vec<_> = frames.iter().map(|(id, row)| (id, &row["name"])).collect();
        let pref = if ratings.is_empty() {
            r.extra
                .get(PENDING_RATING)
                .and_then(Json::as_str)
                .map(str::to_owned)
        } else {
            Some(if readonly {
                digest(&serde_json::to_vec(&json!(ratings))?)
            } else {
                prefs(&json!(ratings))?
            })
        };
        let stub = Arc::make_mut(world.items.get_mut(&r.id).unwrap());
        stub.extra.insert(
            LINK.into(),
            json!({"note":note,"files":links,"check":check,"names":names,"rating":pref,"stamp":stamp,"pending":pending,"mapping":mapping}),
        );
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
    let clip = link["note"]
        .as_str()
        .or_else(|| links.first().map(|v| v.1.as_str()))
        .ok_or_else(|| Error::other(BAD))?;
    let (info, mark) = match shelf.inspect(clip) {
        Ok(pair) => pair,
        // 旧版も書ける、素材を持たない資料のリンク。控えが曲の場合だけ復元する。
        Err(_) if links.is_empty() => (Json::Null, String::new()),
        Err(e) => return Err(problem(e)),
    };
    let mut mark = link["stamp"].as_str().map(str::to_owned).unwrap_or(mark);
    let check = link["check"].as_str().ok_or_else(|| Error::other(BAD))?;
    require(check.len() == 64 && check.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let mut record = info["theorenderer"]["items"].clone();
    if check != digest(&serde_json::to_vec(&record)?) {
        let bytes = fs::read(data()?.join("preferences").join(check))?;
        require(digest(&bytes) == check)?;
        record = serde_json::from_slice(&bytes)?;
    }
    let mut frames = BTreeMap::new();
    let mut hash = String::new();
    let mut gaps = vec![];
    for (asset, name) in &links {
        let other;
        let info = if name == clip {
            &info
        } else {
            other = shelf.info(name).map_err(problem)?;
            &other
        };
        let (count, missing) = shelf.frames(name).map_err(problem)?;
        gaps.clone_from(&missing);
        let rows = info["frames"].as_array();
        let mapping: Vec<(Id, String)> = if count > 1 || rows.is_some() {
            serde_json::from_value(link["names"].clone())?
        } else {
            vec![(
                *asset,
                format!("original.{}", info["ext"].as_str().unwrap_or_default()),
            )]
        };
        require(count == rows.map_or(1, Vec::len))?;
        let indices: BTreeMap<_, _> = rows
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(n, r)| (r["name"].as_str().unwrap_or_default(), n))
            .collect();
        let allowed = asset_ids(&world.items[&id]);
        for (key, path) in mapping {
            require(allowed.contains(&key))?;
            let index = if let Some(rows) = rows {
                let n = *indices
                    .get(path.as_str())
                    .ok_or_else(|| Error::other(BAD))?;
                frames.insert(key, rows[n].clone());
                n
            } else {
                0
            };
            let Some(Value::Blob(h)) = world
                .items
                .get(&key)
                .ok_or_else(|| Error::other(BAD))?
                .values
                .get("content")
            else {
                return Err(Error::other(BAD));
            };
            if key == *asset {
                hash = h.clone()
            }
            if missing.binary_search(&index).is_ok() {
                continue;
            }
            let data = world.assets.get_mut(h).ok_or_else(|| Error::other(BAD))?;
            if data.path().as_os_str().is_empty() {
                let mut input = if index == 0 {
                    shelf.frame(name, index).map_err(problem)?
                } else {
                    File::open(location()?.join(name).join(&path))?
                };
                require(
                    asset::stream(
                        &mut input,
                        io::sink(),
                        &std::sync::atomic::AtomicBool::new(false),
                    )? == (h.clone(), data.bytes),
                )?;
                *data = AssetFile::new(location()?.join(name).join(path), h.clone(), data.bytes);
            }
        }
    }
    let records: Vec<(Item, Vec<String>)> = serde_json::from_value(record)?;
    if info.is_null() {
        require(
            records
                .iter()
                .any(|(i, _)| i.id == id && song::clip(i) == Some(clip)),
        )?;
    }
    let allowed = asset_ids(&world.items[&id]);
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
                Kind::Asset => allowed.contains(&i.id),
                _ => false,
            } && world.items.contains_key(&i.id),
        )?;
        world.items.insert(i.id, Arc::new(i));
    }
    if links.len() <= 1 {
        let r = &world.items[&id];
        let mut ids = serde_json::from_value::<Vec<(Id, Id)>>(
            link.get("mapping").cloned().unwrap_or_else(|| json!([])),
        )?;
        let mut baseline = check;
        let mut title = label(r, "name");
        let mut order = frame_ids(r);
        let mut fps = rate(r);
        if let Some(base) = link["pending"].as_str() {
            require(base.len() == 64 && base.bytes().all(|b| b.is_ascii_hexdigit()))?;
            let path = receipt(clip, &mark, base, check)?;
            if let Ok(bytes) = fs::read(path) {
                (mark, ids) = serde_json::from_slice(&bytes)?;
            } else {
                baseline = base;
                let bytes = fs::read(data()?.join("preferences").join(base))?;
                require(digest(&bytes) == base)?;
                let rows: Vec<(Item, Vec<String>)> = serde_json::from_slice(&bytes)?;
                let (old, _) = rows
                    .iter()
                    .find(|(i, _)| i.id == id)
                    .ok_or_else(|| Error::other(BAD))?;
                title = label(old, "name");
                order = frame_ids(old);
                fps = rate(old);
            }
        }
        if let Some(key) = web_identity(r) {
            require(links.is_empty())?;
            hash = key;
        } else if song::clip(r).is_some() {
            require(song::clip(r) == Some(clip) && links.is_empty())?;
            hash = song::identity(r);
        }
        world.clips.0.lock().unwrap().insert(
            (id, hash),
            Seen {
                clip: clip.to_owned(),
                mark,
                check: baseline.to_owned(),
                ids: ids.into_iter().collect(),
                missing: gaps,
                title,
                order,
                fps,
                frames,
            },
        );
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
    // 保存時の cleanup が残すのは現在、直前、現在より新しい自動保存だけ。
    let recovery = root.join("recovery.json");
    if tiles::exists(&recovery)?
        && manifest(&fs::read(recovery)?)?.generation
            > manifest(&fs::read(root.join("project.json"))?)?.generation
    {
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
        if entry == "project.json" {
            entries.push(format!("revision-{}/previous.json", m.generation));
        }
        if !entry.ends_with("/undo.json") {
            entries.push(format!("revision-{}/undo.json", m.generation));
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
pub fn intervals(p: &Project, r: &Item, ids: &[Id]) -> Vec<f64> {
    let fallback = 1. / rate(r).unwrap_or(24.);
    let Ok(guard) = p.world.clips.0.lock() else {
        return vec![];
    };
    let Some(seen) = r
        .link("asset")
        .and_then(|id| p.asset_file(id).ok())
        .and_then(|file| guard.get(&(r.id, file.hash.clone())))
    else {
        return vec![];
    };
    if rate(r) != seen.fps {
        return vec![];
    }
    ids.iter()
        .map(|id| {
            seen.frames
                .get(id)
                .and_then(|v| v["duration"].as_f64())
                .map(|ms| ms / 1000.)
                .unwrap_or(fallback)
        })
        .collect()
}
pub fn frame_notice(p: &Project, i: &Item) -> Option<String> {
    let key = (i.id, p.asset_file(i.link("asset")?).ok()?.hash.clone());
    let guard = p.world.clips.0.lock().ok()?;
    let gaps = &guard.get(&key)?.missing;
    if gaps.is_empty() {
        return None;
    }
    let numbers = gaps
        .iter()
        .map(|n| (n + 1).to_string())
        .collect::<Vec<_>>()
        .join("、");
    Some(format!(
        "{numbers}枚目が見つかりません。残りの画像を表示します"
    ))
}
pub fn take(p: &Project, clip: &str) -> Result<(Id, Vec<Op>)> {
    let (id, ops, binding) = take_with(p, clip, |_, _| true)?;
    binding.attach(p);
    Ok((id, ops))
}

#[derive(Debug)]
pub struct Binding((Id, String), Seen);
impl Binding {
    pub fn attach(self, p: &Project) {
        p.world.clips.0.lock().unwrap().insert(self.0, self.1);
    }
}
/// ネットから残した物の、元のページ。
fn page_of(info: &Json) -> Option<&str> {
    info["url"].as_str().filter(|u| u.starts_with("https://"))
}
/// 棚の情報から、作品に置く新しい資料を作る。
fn fresh(id: Id, kind: &str, info: &Json) -> Item {
    let field = |v: &Json| Value::Text(v.as_str().unwrap_or_default().into());
    let name = info["title"].as_str().filter(|s| !s.is_empty());
    let mut r = Item::new(id, None)
        .with("name", Value::Text(name.unwrap_or("名前のない資料").into()))
        .with("type", Value::Choice(kind.into()));
    if let Some(url) = page_of(info) {
        r = r
            .with("source", Value::Text(url.into()))
            .with("author", field(&info["author"]))
            .with("insight", field(&info["found"]["near"]));
    }
    r
}
/// 棚に書いてある資料と記録を、この作品の空いた番号へ移す。戻り値の組は、新しい番号から元の番号。
fn renumber(
    p: &Project,
    meta: &Json,
    id: Id,
    asset: Option<Id>,
) -> Result<(Vec<Item>, BTreeMap<Id, Id>)> {
    let records: Vec<(Item, Vec<String>)> = serde_json::from_value(meta["items"].clone())?;
    let mut ids = BTreeMap::new();
    let mut mapping = BTreeMap::new();
    let mut next = p.next_id(Kind::Note);
    let mut measure = p.next_id(Kind::Measurement);
    for (i, _) in &records {
        let new = match (i.id.0, asset) {
            (Kind::Asset, Some(asset)) if json!(i.id) == meta["asset"] => asset,
            (Kind::Asset, _) => continue,
            (Kind::Reference, _) => id,
            (Kind::Note, _) => {
                next.1 += 1;
                Id(Kind::Note, next.1 - 1)
            }
            (Kind::Measurement, _) => {
                measure.1 += 1;
                Id(Kind::Measurement, measure.1 - 1)
            }
            _ => return Err(Error::other(BAD)),
        };
        ids.insert(i.id, new);
        mapping.insert(new, i.id);
    }
    let mut items = vec![];
    for (mut i, _) in records {
        let Some(&new) = ids.get(&i.id) else { continue };
        i.id = new;
        if Some(new) == asset {
            items.push(i);
            continue;
        }
        let frames = new == id && i.values.contains_key("frames");
        for (k, v) in &mut i.values {
            match v {
                // 連番の写しは、下で新しく作り直す。
                _ if frames && k == "frames" => (),
                Value::Ref(Some(_)) if frames => (),
                Value::Ref(Some(key)) => *key = *ids.get(key).ok_or_else(|| Error::other(BAD))?,
                Value::List(list) => {
                    *list = list.iter().filter_map(|k| ids.get(k).copied()).collect()
                }
                _ => {}
            }
        }
        items.push(i);
    }
    Ok((items, mapping))
}
/// リンクだけの資料を、ページを指す資料として作品に置く。
fn take_page(
    p: &Project,
    clip: &str,
    shelf: &Shelf,
    info: &Json,
    mark: String,
) -> Result<(Id, Vec<Op>, Binding)> {
    let id = p.next_id(Kind::Reference);
    let meta = &info["theorenderer"];
    let (items, ids) = if meta["items"].is_array() {
        renumber(p, meta, id, None)?
    } else {
        (vec![fresh(id, "web", info)], BTreeMap::new())
    };
    let ops: Vec<_> = items.into_iter().map(Op::Create).collect();
    let mut preview = Editor::new(p.clone());
    preview.manual(ops.clone()).map_err(Error::other)?;
    let p = preview.project();
    let r = p.item(id).map_err(Error::other)?;
    let (record, _) = contents(p, r, &members(p, r, &asset_ids(r)))?;
    bounded(&record)?;
    let check = prefs(&record)?;
    if shelf.inspect(clip).map_err(problem)?.1 != mark {
        return Err(problem(shelf::Error::Changed(PathBuf::new())));
    }
    let seen = Seen {
        clip: clip.into(),
        mark,
        check,
        ids,
        frames: BTreeMap::new(),
        missing: vec![],
        title: label(r, "name"),
        order: vec![],
        fps: None,
    };
    let key = web_identity(r).ok_or_else(|| Error::other(BAD))?;
    Ok((id, ops, Binding((id, key), seen)))
}
pub fn take_with(
    p: &Project,
    clip: &str,
    mut progress: impl FnMut(usize, usize) -> bool,
) -> Result<(Id, Vec<Op>, Binding)> {
    let shelf = open_shelf()?;
    let (info, mark) = shelf.inspect(clip).map_err(problem)?;
    let ext = info["ext"].as_str().ok_or_else(|| Error::other(BAD))?;
    let kind = match ext {
        "png" | "jpg" | "jpeg" | "webp" | "gif" => "image",
        "mp4" | "webm" | "mov" => "video",
        _ if page_of(&info).is_some() => return take_page(p, clip, &shelf, &info, mark),
        _ => return Err(Error::other("この資料は画像や動画として開けません")),
    };
    if let Some(rows) = info["frames"].as_array()
        && !progress(0, rows.len())
    {
        return Err(Error::from(ErrorKind::Interrupted));
    }
    let mut source = shelf.frame(clip, 0).map_err(problem)?;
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
    let mut mapping = BTreeMap::new();
    let meta = &info["theorenderer"];
    if meta["hash"].as_str() == Some(file.sha256()) && meta["items"].is_array() {
        let (items, ids) = renumber(p, meta, id, Some(asset))?;
        mapping = ids;
        for mut i in items {
            if i.id == asset {
                ops[0] = Op::Imported(i, file.clone());
                continue;
            }
            if i.id == id && i.values.contains_key("frames") {
                i.values.remove("frames");
                i.values.remove("fps");
                i.values
                    .insert("type".into(), Value::Choice("image".into()));
                i.values.insert("asset".into(), Value::Ref(Some(asset)));
            }
            ops.push(Op::Create(i));
        }
    } else {
        let mut r = fresh(id, kind, &info).with("asset", Value::Ref(Some(asset)));
        if page_of(&info).is_none() {
            let tool = info["tool"].as_str().unwrap_or_default();
            r = r.with("source", Value::Text(tool.into()));
        }
        ops.push(Op::Create(r));
    }
    let mut frames = BTreeMap::new();
    let mut gaps = vec![];
    let mut imported_ids = Vec::new();
    if let Some(rows) = info["frames"].as_array() {
        let (total, missing) = shelf.frames(clip).map_err(problem)?;
        require(total == rows.len())?;
        gaps.clone_from(&missing);
        for (index, row) in rows.iter().enumerate() {
            if !progress(index, total) {
                return Err(Error::from(ErrorKind::Interrupted));
            }
            if missing.binary_search(&index).is_ok() {
                continue;
            }
            let key = Id(
                Kind::Asset,
                asset
                    .1
                    .checked_add(imported_ids.len() as u64)
                    .ok_or_else(|| Error::other(BAD))?,
            );
            if index > 0 {
                let path = location()?
                    .join(clip)
                    .join(row["name"].as_str().ok_or_else(|| Error::other(BAD))?);
                let mut input = File::open(&path)?;
                let (hash, len) = asset::stream(
                    &mut input,
                    io::sink(),
                    &std::sync::atomic::AtomicBool::new(false),
                )?;
                require(row["size"] == len)?;
                ops.push(Op::Imported(
                    Item::new(key, None).with("type", Value::Choice("image".into())),
                    AssetFile::new(path, hash, len),
                ));
            }
            imported_ids.push(key);
            frames.insert(key, row.clone());
        }
        if let Some(Op::Create(r)) = ops
            .iter_mut()
            .find(|op| matches!(op,Op::Create(i) if i.id==id))
        {
            r.values
                .insert("type".into(), Value::Choice("sequence".into()));
            r.values.insert("frames".into(), Value::List(imported_ids));
            let duration = rows[0]["duration"].as_f64().unwrap_or(1000. / 24.);
            r.values
                .insert("fps".into(), Value::Number(1000. / duration));
        }
        ops.sort_by_key(|op| !matches!(op, Op::Imported(..)));
    } else if ext == "gif" {
        for op in &mut ops {
            if let Op::Create(r) = op
                && r.id == id
            {
                r.values.insert("type".into(), Value::Choice("gif".into()));
            }
        }
    }
    let mut preview = Editor::new(p.clone());
    preview.manual(ops.clone()).map_err(Error::other)?;
    let p = preview.project();
    let r = p.item(id).map_err(Error::other)?;
    let (record, _) = contents(p, r, &members(p, r, &asset_ids(r)))?;
    bounded(&record)?;
    let check = prefs(&record)?;
    if let Some(rows) = info["frames"].as_array()
        && !progress(rows.len(), rows.len())
    {
        return Err(Error::from(ErrorKind::Interrupted));
    }
    if shelf.inspect(clip).map_err(problem)?.1 != mark {
        return Err(problem(shelf::Error::Changed(PathBuf::new())));
    }
    let binding = Binding(
        (id, file.hash.clone()),
        Seen {
            clip: clip.into(),
            mark,
            check,
            ids: mapping,
            missing: gaps,
            title: label(r, "name"),
            order: frame_ids(r),
            fps: rate(r),
            frames,
        },
    );
    Ok((id, ops, binding))
}

#[cfg(test)]
mod tests {
    use super::*;
    mod concurrent;
    mod songs;
    #[test]
    fn contents_separates_all_ratings() -> Result<()> {
        let mut p = Project::new("テスト".into(), 8, 8).unwrap();
        let id = Id(Kind::Reference, 1);
        let r = Item::new(id, None)
            .with("preference", Value::Text("欄A".into()))
            .with("readability", Value::Text("欄B".into()))
            .with("fit", Value::Text("欄C".into()));
        Arc::make_mut(&mut p.world)
            .items
            .insert(id, Arc::new(r.clone()));
        let (records, ratings) = contents(&p, &r, &BTreeSet::from([id]))?;
        assert_eq!(ratings, r.values);
        let body = records.to_string();
        for marker in ["欄A", "欄B", "欄C"] {
            assert!(!body.contains(marker));
        }
        Ok(())
    }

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
    fn number(p: &Project) -> Result<String> {
        let stub = split(p)?;
        Ok(
            stub.item(Id(Kind::Reference, 1)).unwrap().extra[LINK]["files"][0][1]
                .as_str()
                .unwrap()
                .to_owned(),
        )
    }
    fn memo(e: &mut Editor, text: &str) -> Result<()> {
        e.manual(vec![Op::Set(
            Id(Kind::Note, 1).at("memo"),
            Value::Text(text.into()),
        )])
        .map_err(Error::other)
    }
    #[test]
    fn list_only_shows_last_legacy_version() -> Result<()> {
        let (_dir, p) = sample("過去の版")?;
        let old = number(&p)?;
        let mut other = p.clone();
        Arc::make_mut(&mut other.world).clips = Session::default();
        let mut editor = Editor::new(other);
        memo(&mut editor, "別の版")?;
        let new = number(editor.project())?;
        assert_ne!(old, new);
        let path = location()?.join(&old).join("clip.json");
        File::options()
            .write(true)
            .open(path)?
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000))?;
        let rows = list()?.items;
        assert!(rows.iter().any(|i| i.id == new));
        assert!(!rows.iter().any(|i| i.id == old));
        assert_eq!(
            rows.iter().filter(|i| i.id == old || i.id == new).count(),
            1
        );
        let latest = open_shelf()?.info(&new).map_err(problem)?;
        assert!(
            latest["theorenderer"]["items"]
                .to_string()
                .contains("別の版")
        );
        assert!(preview_source(&new)?.0.is_file());
        assert!(open_shelf()?.info(&old).is_ok());
        Ok(())
    }
    #[test]
    fn two_windows_keep_input_and_foreign_fields() -> Result<()> {
        let (dir, p) = sample("同時編集")?;
        let work = dir.0.join("work");
        save(&work, &p, Mode::Create, |_| Ok(()))?;
        let id = number(&p)?;
        let shelf = open_shelf()?;
        let mut left = Editor::new(open(&work)?);
        let mut right = Editor::new(open(&work)?);
        let (mut info, mark) = shelf.inspect(&id).map_err(problem)?;
        info["other"] = json!({"color":[2,3]});
        info["theorenderer"]["extension"] = json!(true);
        shelf.update(&id, &mark, info.clone()).map_err(problem)?;
        memo(&mut left, "左")?;
        assert!(matches!(
            shelf.update(&id, &mark, info.clone()),
            Err(shelf::Error::Changed(_))
        ));
        assert_eq!(shelf.info(&id).map_err(problem)?, info);
        assert_eq!(number(left.project())?, id);
        memo(&mut right, "右")?;
        project(right.project(), true, false)?;
        let merged = shelf.info(&id).map_err(problem)?;
        assert!(merged.to_string().contains("左"));
        assert!(merged.to_string().contains("右"));
        assert_eq!(
            label(right.project().item(Id(Kind::Note, 1)).unwrap(), "memo"),
            "右"
        );
        memo(&mut right, "右の続き")?;
        assert_eq!(number(right.project())?, id);
        let after = shelf.info(&id).map_err(problem)?;
        for field in ["other", "tool", "id", "version", "cameFrom", "ext", "size"] {
            assert_eq!(after[field], info[field]);
        }
        assert_eq!(after["theorenderer"]["extension"], true);
        assert!(after["theorenderer"]["items"].to_string().contains("左"));
        assert!(
            after["theorenderer"]["items"]
                .to_string()
                .contains("右の続き")
        );
        Ok(())
    }
    #[test]
    fn busy_writer_does_not_block_more_input() -> Result<()> {
        let (dir, p) = sample("待機")?;
        let work = dir.0.join("work");
        save(&work, &p, Mode::Create, |_| Ok(()))?;
        let id = number(&p)?;
        let before = open_shelf()?.info(&id).map_err(problem)?;
        let lock = hold(&id)?;
        let shelf = open_shelf()?;
        let (_, mark) = shelf.inspect(&id).map_err(problem)?;
        assert!(matches!(
            shelf.update(&id, &mark, before.clone()),
            Err(shelf::Error::Busy(_))
        ));
        assert_eq!(shelf.info(&id).map_err(problem)?, before);
        let (writer, state) = Writer::open(work)?;
        let mut editor = Editor::new(state.project);
        memo(&mut editor, "途中")?;
        let reply = writer.submit(editor.project(), Mode::Save);
        memo(&mut editor, "続き")?;
        assert!(matches!(reply.try_recv(), Err(mpsc::TryRecvError::Empty)));
        let start = std::time::Instant::now();
        while label(
            open(&dir.0.join("work"))?.item(Id(Kind::Note, 1)).unwrap(),
            "memo",
        ) != "途中"
        {
            assert!(start.elapsed() < std::time::Duration::from_secs(15));
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(shelf.info(&id).map_err(problem)?, before);
        drop(lock);
        reply.recv().unwrap()?;
        assert!(
            shelf
                .info(&id)
                .map_err(problem)?
                .to_string()
                .contains("途中")
        );
        writer
            .submit(editor.project(), Mode::Save)
            .recv()
            .unwrap()?;
        assert!(
            open_shelf()?
                .info(&id)
                .map_err(problem)?
                .to_string()
                .contains("続き")
        );
        Ok(())
    }
    fn hold(id: &str) -> Result<File> {
        use sha2::{Digest, Sha256};
        let root = location()?.canonicalize()?;
        #[cfg(unix)]
        let name = {
            use std::os::unix::fs::MetadataExt;
            format!("theo-shelf-locks-{}", root.metadata()?.uid())
        };
        #[cfg(not(unix))]
        let name = "theo-shelf-locks";
        #[cfg(windows)]
        let hash = digest(root.to_string_lossy().to_lowercase().as_bytes());
        #[cfg(not(windows))]
        let hash = digest(root.as_os_str().as_encoded_bytes());
        let slot = Sha256::digest(id.as_bytes())[0] % 64;
        let locks = std::env::temp_dir().join(name);
        fs::create_dir_all(&locks)?;
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(locks.join(format!("{hash}-{slot}.lock")))?;
        lock.try_lock().map_err(Error::other)?;
        Ok(lock)
    }
    fn sequence_sample(label: &str, count: u64) -> Result<(Scratch, Project)> {
        // 同じ枚数でも、並行する試験が棚の同じコマを消さないようにする。
        let (dir, p) = sample(label)?;
        let first = Id(Kind::Asset, 1);
        let r = Id(Kind::Reference, 1);
        let file = p.asset_file(first).unwrap().clone();
        let ids: Vec<_> = (1..=count).map(|n| Id(Kind::Asset, n)).collect();
        let mut ops: Vec<_> = ids
            .iter()
            .skip(1)
            .map(|&id| {
                Op::Imported(
                    Item::new(id, None).with("type", Value::Choice("image".into())),
                    file.clone(),
                )
            })
            .collect();
        ops.extend([
            Op::Set(r.at("type"), Value::Choice("sequence".into())),
            Op::Set(r.at("frames"), Value::List(ids)),
            Op::Set(r.at("fps"), Value::Number(25.)),
        ]);
        let mut editor = Editor::new(p);
        editor.manual(ops).map_err(Error::other)?;
        Ok((dir, editor.project().clone()))
    }
    #[test]
    fn sequence_keeps_time_order_and_missing_frames() -> Result<()> {
        let (dir, p) = sequence_sample("連番の並べ替え", 4)?;
        let id = number(&p)?;
        let shelf = open_shelf()?;
        let work = dir.0.join("work");
        save(&work, &p, Mode::Create, |_| Ok(()))?;
        assert_eq!(open(&work)?, p);
        let mut editor = Editor::new(p);
        let r = Id(Kind::Reference, 1);
        let mut ids = frame_ids(editor.project().item(r).unwrap());
        ids.swap(1, 2);
        editor
            .manual(vec![
                Op::Set(r.at("frames"), Value::List(ids)),
                Op::Set(r.at("fps"), Value::Number(20.)),
            ])
            .map_err(Error::other)?;
        assert_eq!(number(editor.project())?, id);
        let info = shelf.info(&id).map_err(problem)?;
        assert_eq!(info["frames"][1]["name"], "frames/000003.png");
        assert_eq!(info["frames"][1]["duration"], json!(50.));
        fs::remove_file(location()?.join(&id).join("frames/000003.png"))?;
        assert_eq!(shelf.frames(&id).map_err(problem)?, (4, vec![1]));
        let mut other = Editor::new(Project::new("別の絵".into(), 8, 8).unwrap());
        let (key, ops) = take(other.project(), &id)?;
        other.manual(ops).map_err(Error::other)?;
        let p = other.project();
        let item = p.item(key).unwrap();
        assert_eq!(frame_ids(item).len(), 3);
        assert!(frame_notice(p, item).unwrap().contains("2枚目"));
        assert_eq!(intervals(p, item, &frame_ids(item)), vec![0.05; 3]);
        assert_eq!(number(p)?, id);
        Ok(())
    }
    #[test]
    fn incomplete_sequence_cannot_replace_intact_import() -> Result<()> {
        let (_dir, p) = sequence_sample("連番の欠落", 3)?;
        let id = number(&p)?;
        fs::remove_file(location()?.join(&id).join("frames/000003.png"))?;
        let mut fresh = p.clone();
        Arc::make_mut(&mut fresh.world).clips = Session::default();
        assert!(number(&fresh).is_err());
        assert!(fresh.world.clips.0.lock().unwrap().is_empty());
        Ok(())
    }
    #[test]
    fn discarded_sequence_does_not_bind_next_reference() -> Result<()> {
        let (_dir, p) = sequence_sample("連番の破棄", 3)?;
        let id = number(&p)?;
        let other = Project::new("別の絵".into(), 8, 8).unwrap();
        let (_, _, binding) = take_with(&other, &id, |_, _| true)?;
        drop(binding);
        assert!(other.world.clips.0.lock().unwrap().is_empty());
        Ok(())
    }
    #[test]
    fn thousands_of_small_frames_cancel_without_commit() -> Result<()> {
        let (_dir, p) = sequence_sample("連番の中断", 2048)?;
        let id = number(&p)?;
        let before = open_shelf()?.inspect(&id).map_err(problem)?;
        let other = Project::new("別の絵".into(), 8, 8).unwrap();
        let result = take_with(&other, &id, |n, total| {
            assert_eq!(total, 2048);
            n < 1024
        });
        assert_eq!(result.unwrap_err().kind(), ErrorKind::Interrupted);
        assert!(other.world.clips.0.lock().unwrap().is_empty());
        assert_eq!(other.items(Kind::Reference).count(), 0);
        assert_eq!(open_shelf()?.inspect(&id).map_err(problem)?, before);
        Ok(())
    }
    #[test]
    fn measurement_limit_keeps_previous_record() -> Result<()> {
        let (dir, p) = sample("測定")?;
        let mut e = Editor::new(p);
        let m = Id(Kind::Measurement, 1);
        e.manual(vec![Op::Create(
            Item::new(m, None)
                .with("reference", Value::Ref(Some(Id(Kind::Reference, 1))))
                .with("summary", Value::Text("色".repeat(400_000))),
        )])
        .map_err(Error::other)?;
        let work = dir.0.join("work");
        save(&work, e.project(), Mode::Create, |_| Ok(()))?;
        assert_eq!(&open(&work)?, e.project());
        let id = number(e.project())?;
        let before = open_shelf()?.inspect(&id).map_err(problem)?;
        e.manual(vec![Op::Set(
            m.at("summary"),
            Value::Text("光".repeat(3_000_000)),
        )])
        .map_err(Error::other)?;
        assert!(
            number(e.project())
                .unwrap_err()
                .to_string()
                .contains("8 MiB")
        );
        assert_eq!(open_shelf()?.inspect(&id).map_err(problem)?, before);
        Ok(())
    }
    #[test]
    fn gif_and_mov_can_be_selected_again() -> Result<()> {
        for (ext, kind, bytes) in [
            ("gif", "image", b"GIF89a".as_slice()),
            ("mov", "video", b"0000ftypqt  ".as_slice()),
        ] {
            let dir = scratch()?;
            let path = dir.0.join(format!("input.{ext}"));
            fs::write(&path, bytes)?;
            let a = Id(Kind::Asset, 1);
            let mut editor = Editor::new(Project::new("絵".into(), 8, 8).unwrap());
            editor
                .manual(vec![
                    import_asset(
                        &dir.0,
                        &path,
                        Item::new(a, None).with("type", Value::Choice(kind.into())),
                    )?
                    .finish()?,
                    Op::Create(
                        Item::new(Id(Kind::Reference, 1), None).with("asset", Value::Ref(Some(a))),
                    ),
                ])
                .map_err(Error::other)?;
            let id = number(editor.project())?;
            assert_eq!(open_shelf()?.info(&id).map_err(problem)?["ext"], ext);
            let (_, ops) = take(editor.project(), &id)?;
            editor.manual(ops).map_err(Error::other)?;
        }
        Ok(())
    }
    #[test]
    fn copies_and_bin_leave_the_shelf_intact() -> Result<()> {
        let (dir, p) = sample("作品一覧")?;
        let work = dir.0.join("work");
        save(&work, &p, Mode::Create, |_| Ok(()))?;
        let r = Id(Kind::Reference, 1);
        let link = split(&p)?.item(r).unwrap().extra[LINK].clone();
        let clip = link["files"][0][1].as_str().unwrap();
        let (copy, _) = crate::storage::duplicate(&work, "春")?;
        let bin = dir.0.join("bin");
        let job = theocore::works::MoveJob::with(work, move |path| {
            crate::storage::check_move(path)?;
            fs::rename(path, bin)?;
            Ok(None)
        });
        assert!(
            job.wait(std::time::Duration::from_secs(10))
                .unwrap()
                .unwrap()
                .is_none()
        );
        let copied = open(&copy)?;
        assert_eq!(split(&copied)?.item(r).unwrap().extra[LINK], link);
        assert!(!missing(copied.item(r).unwrap()));
        assert!(open_shelf()?.source(clip).is_ok());
        assert!(
            open_shelf()?
                .info(clip)
                .map_err(problem)?
                .to_string()
                .contains("感想欄")
        );
        take(&copied, clip)?;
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
    fn leftover_copies_go_only_when_the_shelf_has_the_same_bytes() -> Result<()> {
        let tmp = scratch()?;
        let cache = tmp.0.join("cache");
        let assets = cache.join("assets");
        fs::create_dir_all(cache.join("transfer-1-2-3"))?;
        fs::create_dir_all(&assets)?;
        let shelf = Shelf::open(tmp.0.join("shelf"), TOOL).map_err(problem)?;
        let put = |bytes: &[u8]| -> Result<AssetFile> {
            let hash = digest(bytes);
            fs::write(assets.join(&hash), bytes)?;
            Ok(AssetFile::new(assets.join(&hash), hash, bytes.len() as u64))
        };
        let kept = put(b"only here")?;
        let shelved = put(b"on shelf!")?;
        let info = json!({"version":1,"title":"海","ext":"png","size":shelved.bytes,
            "theorenderer":{"items":[],"asset":1,"hash":shelved.hash}});
        let id = publish_clip(&shelf, &shelved, info)?;
        let (first, alone) = set_aside(&cache)?;
        assert!(alone);
        // 使っている窓がある間は、写しに触らない。
        let late = put(b"in use now")?;
        assert!(!set_aside(&cache)?.1);
        assert!(late.path().exists());
        drop(first);
        drop_shelved(&cache.join("old"), &shelf)?;
        assert!(!cache.join("transfer-1-2-3").exists());
        assert!(!cache.join("old").join(&shelved.hash).exists());
        assert_eq!(fs::read(cache.join("old").join(&kept.hash))?, b"only here");
        let mut bytes = vec![];
        shelf
            .source(&id)
            .map_err(problem)?
            .read_to_end(&mut bytes)?;
        assert_eq!(bytes, b"on shelf!");
        Ok(())
    }
    #[test]
    fn migration_uses_only_retained_revisions() -> Result<()> {
        let dir = scratch()?;
        let work = dir.0.join("work");
        let p = Project::new("保存".into(), 8, 8).unwrap();
        for mode in [Mode::Create, Mode::Recovery, Mode::Save, Mode::Save] {
            save(&work, &p, mode, |_| Ok(()))?;
        }
        let old = manifest(&fs::read(work.join("recovery.json"))?)?;
        assert!(!folder(&work, old.generation).exists());
        let (_, state) = Writer::open(work)?;
        assert!(state.notice.is_none(), "{:?}", state.notice);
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
        let (writer, state) = Writer::open(work.clone())?;
        assert_eq!(state.project, p);
        assert!(!asset.exists());
        // Windows でも .edit.lock を含む全ファイルを読めるようにする。
        drop(writer);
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
    fn clip_test_profile_covers_cargo_layouts() {
        let profile = Path::new("target/debug");
        for subdir in [
            "deps",
            "build/theo_assist-123/out",
            "build/theo-assist/0123456789abcdef/out",
        ] {
            assert_eq!(test_profile(&profile.join(subdir)), Some(profile));
        }
        assert_eq!(test_profile(profile), None);
        assert_eq!(test_profile(Path::new("dist/app/out")), None);
    }
}
