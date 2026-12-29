mod duplicate;
pub use duplicate::{check_move, duplicate};
mod publish;
use publish::{protect, publish};
mod writer;
use writer::Lease;
pub use writer::{CONFLICT, Receipt, Writer};
mod asset;
pub mod clips;
mod guard;
mod parts;
pub mod past;
mod tidy;
pub use asset::{AssetFile, AssetImport, import_asset};
mod tiles;
use super::*;
use std::{
    fs::{self, File},
    io::{self, Error, ErrorKind, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
};
type Result<T> = io::Result<T>;
const NEW: &str = "新しい版で作られています。アプリを更新してください";
const BAD: &str = "作品の一部を読み込めません";
fn require(ok: bool) -> Result<()> {
    if ok { Ok(()) } else { Err(Error::other(BAD)) }
}
#[derive(Serialize, Deserialize)]
struct Manifest {
    #[serde(default)]
    files: Vec<parts::Part>,
    #[serde(default)]
    checkpoint: Option<u64>,
    #[serde(default, flatten)]
    extra: Extra,
    version: u32,
    blend: String,
    generation: u64,
    project: Project,
    pixels_crc: u32,
    motion_crc: u32,
    workspace_crc: u32,
}
#[derive(Serialize, Deserialize)]
struct Keys {
    kind: String,
    version: u32,
    keys: Motion,
}
fn check_kinds(v: &serde_json::Value) -> Result<()> {
    let legacy = v["kind"] == "opacity-keys";
    if !legacy && v["kind"] != "tracks" {
        return Err(Error::other(NEW));
    }
    if let Some(items) = v["keys"]["keys"].as_array() {
        for k in items {
            if k["time"]["kind"] != "seconds" && (legacy || k["time"]["kind"] != "fraction") {
                return Err(Error::other(NEW));
            }
            let field = k["property"].as_str().unwrap_or_default();
            let id = if legacy {
                Id(Kind::Layer, 1)
            } else {
                serde_json::from_value(k["target"].clone()).map_err(|_| Error::other(NEW))?
            };
            if (legacy && field != "opacity") || fields::lookup(&id.at(field)).is_err() {
                return Err(Error::other(format!(
                    "項目「{field}」を開けません。アプリを更新してください。"
                )));
            }
        }
    }
    Ok(())
}
fn decode_keys(bytes: &[u8]) -> Result<Motion> {
    let mut v: serde_json::Value = serde_json::from_slice(bytes)?;
    check_kinds(&v)?;
    if v["kind"] == "opacity-keys" {
        for k in v["keys"]["keys"]
            .as_array_mut()
            .ok_or_else(|| Error::other(BAD))?
        {
            k["target"] = serde_json::to_value(Id(
                Kind::Layer,
                k["target"].as_u64().ok_or_else(|| Error::other(BAD))?,
            ))?;
            k["value"] = serde_json::to_value(Value::Number(
                k["value"].as_f64().ok_or_else(|| Error::other(BAD))?,
            ))?;
        }
    }
    Ok(serde_json::from_value::<Keys>(v)?.keys)
}
fn version(bytes: &[u8]) -> Result<()> {
    let v: serde_json::Value = serde_json::from_slice(bytes)?;
    match v["version"].as_u64() {
        Some(1) => Ok(()),
        Some(2..) => Err(Error::other(NEW)),
        _ => Err(Error::other(BAD)),
    }
}
fn manifest(bytes: &[u8]) -> Result<Manifest> {
    let v: serde_json::Value = serde_json::from_slice(bytes)?;
    match v["version"].as_u64() {
        Some(1..=3) => {}
        Some(4..) => return Err(Error::other(NEW)),
        _ => return Err(Error::other(BAD)),
    }
    let mut m: Manifest = serde_json::from_slice(bytes).map_err(|_| Error::other(NEW))?;
    m.project.manifest_extra = m.extra.clone();
    if m.version == 1 {
        m.project.project_id = digest(bytes);
        m.project.issued.insert(Kind::Stage, 1);
        m.project.revision = m.generation;
    } else {
        require(!m.project.project_id.is_empty())?;
    }
    require(m.blend == "sRGB")?;
    Ok(m)
}
fn folder(root: &Path, n: u64) -> PathBuf {
    root.join(format!("revision-{n}"))
}
fn read(root: &Path, entry: &str) -> Result<Project> {
    tiles::local(root)?;
    for name in [
        "title.json",
        "workspace.json",
        "project.json",
        "recovery.json",
    ] {
        let file = root.join(name);
        tiles::exists(&file)?;
    }
    let input = root.join(entry);
    tiles::local(input.parent().unwrap())?;
    tiles::local(&input)?;
    let m = manifest(&fs::read(input)?)?;
    let prefix = if entry.ends_with("undo.json") {
        "undo-"
    } else {
        ""
    };
    let dir = folder(root, m.generation);
    tiles::local(&dir)?;
    let mut p = m.project.clone();
    if m.version == 1
        && entry != "project.json"
        && let Ok(base) = fs::read(root.join("project.json"))
        && let Ok(main) = manifest(&base)
    {
        p.project_id = main.project.project_id;
    }
    parts::load(root, &mut p, &m.files)?;
    require(
        p.width > 0
            && p.height > 0
            && p.width.checked_mul(p.height).is_some()
            && !p.layers.is_empty()
            && p.next < u64::MAX,
    )?;
    let mut ids = std::collections::HashSet::new();
    for l in &p.layers {
        require(l.id > 0 && l.id < p.next && ids.insert(l.id))?
    }
    tiles::local(&dir.join(format!("{prefix}motion.json")))?;
    let work = dir.join(format!("{prefix}workspace.json"));
    tiles::exists(&work)?;
    let bytes = fs::read(dir.join(format!("{prefix}motion.json")))?;
    version(&bytes)?;
    let mut keys = decode_keys(&bytes)?;
    Arc::make_mut(&mut keys.keys).extend(p.motion.keys.iter().cloned());
    require(crc32fast::hash(&bytes) == m.motion_crc)?;
    let mut seen = std::collections::HashSet::new();
    for k in keys.keys.iter() {
        require(
            k.id > 0
                && k.id <= keys.last_id
                && seen.insert(k.id)
                && k.time.valid()
                && fields::lookup(&k.addr()).is_ok_and(|f| f.key && f.check(&k.value).is_ok())
                && (k.target.0 != Kind::Layer || ids.contains(&k.target.1)),
        )?;
    }
    keys.sort();
    require(
        keys.keys
            .windows(2)
            .all(|w| w[0].addr() != w[1].addr() || w[0].time.compare(w[1].time).is_lt()),
    )?;
    p.motion = keys;
    tiles::load(root, &m, prefix, &mut p)?;
    p.validate().map_err(Error::other)?;
    p.workspace = fs::read(dir.join(format!("{prefix}workspace.json")))
        .ok()
        .filter(|b| crc32fast::hash(b) == m.workspace_crc)
        .and_then(|b| serde_json::from_slice::<Workspace>(&b).ok())
        .filter(|w| {
            w.version == 1 && ids.contains(&w.selected) && w.zoom > 0. && w.brush.diameter > 0.
        })
        .unwrap_or_else(|| Workspace::new(p.layers[0].id));
    if matches!(entry, "project.json" | "recovery.json")
        && let Ok(bytes) = fs::read(root.join("workspace.json"))
        && let Ok(state) = serde_json::from_slice::<Session>(&bytes)
        && state.version == 1
        && state.generation == m.generation
        && state.workspace.version == 1
        && ids.contains(&state.workspace.selected)
        && state.workspace.zoom > 0.
        && state.workspace.brush.diameter > 0.
        && state.crc == crc32fast::hash(&serde_json::to_vec(&state.workspace)?)
    {
        p.workspace = state.workspace;
    }
    Ok(p)
}
#[derive(Serialize, Deserialize)]
struct Session {
    version: u32,
    generation: u64,
    workspace: Workspace,
    crc: u32,
}
struct WriteLock(File);
impl WriteLock {
    fn acquire(root: &Path) -> Result<Self> {
        let path = root.join(".write.lock");
        tiles::exists(&path)?;
        let file = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)?;
        file.try_lock()?;
        Ok(Self(file))
    }
}
impl Drop for WriteLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}
fn session(root: &Path, p: &Project, lease: &mut Lease) -> Result<()> {
    let _lock = WriteLock::acquire(root)?;
    lease.verify(root)?;
    let mut current = manifest(&fs::read(root.join("project.json"))?)?;
    if let Ok(data) = fs::read(root.join("recovery.json"))
        && let Ok(m) = manifest(&data)
        && m.generation > current.generation
        && recover(root).is_ok_and(|r| r.same_art(p))
    {
        current = m;
    }
    protect(&folder(root, current.generation))?;
    let path = root.join("workspace.json");
    if tiles::exists(&path)? {
        let bytes = fs::read(&path)?;
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes)
            && v["version"].as_u64().is_some_and(|n| n > 1)
        {
            return Err(Error::other(NEW));
        }
    }
    let tmp = root.join(format!(
        ".workspace-{}-{}.tmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let state = Session {
        version: 1,
        generation: current.generation,
        workspace: p.workspace.clone(),
        crc: crc32fast::hash(&serde_json::to_vec(&p.workspace)?),
    };
    write(&tmp, &serde_json::to_vec(&state)?)?;
    lease.replace(root, &tmp, "workspace.json")
}
pub fn title(root: &Path) -> Option<String> {
    tiles::local(root).ok()?;
    tiles::local(&root.join("title.json")).ok()?;
    let bytes = fs::read(root.join("title.json")).ok()?;
    version(&bytes).ok()?;
    let v: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    Some(v["name"].as_str()?.to_owned())
}
pub fn open(root: &Path) -> Result<Project> {
    let mut p = read(root, "project.json")?;
    if let Some(name) = title(root) {
        p.name = name;
    }
    Ok(p)
}
pub struct Resume {
    pub continued: bool,
    pub project: Project,
    pub checkpoint: Project,
    pub undo: Option<Project>,
    pub notice: Option<String>,
}
pub fn resume(root: &Path) -> Result<Resume> {
    let checkpoint = open(root)?;
    let mut result = Resume {
        continued: false,
        project: checkpoint.clone(),
        checkpoint,
        undo: None,
        notice: None,
    };
    let path = root.join("recovery.json");
    if !tiles::exists(&path)? {
        return Ok(result);
    }
    let saved = manifest(&fs::read(root.join("project.json"))?)?;
    let current = fs::read(path).and_then(|bytes| manifest(&bytes));
    if current
        .as_ref()
        .is_ok_and(|m| m.generation <= saved.generation)
    {
        return Ok(result);
    }
    match current.and_then(|m| {
        require(
            m.checkpoint.is_none_or(|g| g == saved.generation)
                && (m.version == 1 || m.project.project_id == saved.project.project_id),
        )?;
        Ok((m.generation, read(root, "recovery.json")?))
    }) {
        Ok((n, p)) => {
            result.continued = true;
            result.project = p;
            let undo = format!("revision-{n}/undo.json");
            if tiles::exists(&root.join(&undo))? {
                match read(root, &undo) {
                    Ok(before) => result.undo = Some(before),
                    Err(_) => {
                        result.notice = Some(
                            "戻す前の絵を読み込めません。作品フォルダを確認してください。".into(),
                        )
                    }
                }
            }
        }
        Err(e) => {
            result.notice = Some(if e.to_string().starts_with("項目「") {
                e.to_string()
            } else if e.to_string() == NEW {
                format!("{NEW}。")
            } else {
                "保存した後の変更を読み込めなかったため、保存した時点で開きました。作品フォルダを確認してください。".into()
            })
        }
    }
    if let Some(name) = title(root) {
        result.project.name.clone_from(&name);
        if let Some(old) = &mut result.undo {
            old.name = name;
        }
    }
    Ok(result)
}
pub fn previous(root: &Path) -> Result<Project> {
    tiles::local(root)?;
    tiles::local(&root.join("project.json"))?;
    let current = manifest(&fs::read(root.join("project.json"))?)?;
    read(
        root,
        &format!("revision-{}/previous.json", current.generation),
    )
}
pub fn recover(root: &Path) -> Result<Project> {
    tiles::local(root)?;
    tiles::local(&root.join("project.json"))?;
    tiles::local(&root.join("recovery.json"))?;
    let saved = manifest(&fs::read(root.join("project.json"))?)?;
    let recovery = manifest(&fs::read(root.join("recovery.json"))?)?;
    if recovery.generation <= saved.generation
        || recovery.checkpoint.is_some_and(|n| n != saved.generation)
        || recovery.version >= 2 && recovery.project.project_id != saved.project.project_id
    {
        return Err(Error::new(
            ErrorKind::NotFound,
            "保存した後の変更はありません",
        ));
    }
    read(root, "recovery.json")
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Create,
    Save,
    Recovery,
    WorkspaceOnly,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Step {
    Prepare,
    Pixels,
    Motion,
    Workspace,
    Manifest,
    Verify,
    Backup,
    Publish,
}

pub(super) const STEPS: [Step; 8] = [
    Step::Prepare,
    Step::Pixels,
    Step::Motion,
    Step::Workspace,
    Step::Manifest,
    Step::Verify,
    Step::Backup,
    Step::Publish,
];
// POSIX rename is atomic, but the directory entries need their own sync.
fn replace_entry(tmp: &Path, root: &Path, name: impl AsRef<Path>) -> Result<()> {
    let dest = root.join(name);
    tiles::local(root)?;
    tiles::local(tmp.parent().unwrap())?;
    tiles::local(tmp)?;
    tiles::exists(&dest)?;
    #[cfg(unix)]
    {
        File::open(tmp.parent().unwrap())?.sync_all()?;
        File::open(root)?.sync_all()?;
        if let Some(parent) = root.parent() {
            File::open(if parent.as_os_str().is_empty() {
                Path::new(".")
            } else {
                parent
            })?
            .sync_all()?;
        }
    }
    fs::rename(tmp, dest)?;
    #[cfg(unix)]
    {
        File::open(root)?.sync_all()?;
        if tmp.parent() != Some(root) {
            File::open(tmp.parent().unwrap())?.sync_all()?;
        }
    }
    Ok(())
}
fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    tiles::local(path.parent().unwrap())?;
    let mut f = File::create_new(path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    require(fs::read(path)? == bytes)
}
#[cfg(test)]
pub(super) fn save(
    root: &Path,
    p: &Project,
    mode: Mode,
    check: impl FnMut(Step) -> Result<()>,
) -> Result<()> {
    publish(root, p, mode, None, None, check)
}
