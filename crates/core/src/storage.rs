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
fn version(bytes: &[u8]) -> Result<()> {
    let v: serde_json::Value = serde_json::from_slice(bytes)?;
    match v["version"].as_u64() {
        Some(1) => Ok(()),
        Some(2..) => Err(Error::other(NEW)),
        _ => Err(Error::other(BAD)),
    }
}
fn manifest(bytes: &[u8]) -> Result<Manifest> {
    version(bytes)?;
    let m: Manifest = serde_json::from_slice(bytes)?;
    require(m.blend == "sRGB")?;
    Ok(m)
}
fn folder(root: &Path, n: u64) -> PathBuf {
    root.join(format!("revision-{n}"))
}
fn read(root: &Path, entry: &str) -> Result<Project> {
    let m = manifest(&fs::read(root.join(entry))?)?;
    let prefix = if entry.ends_with("undo.json") {
        "undo-"
    } else {
        ""
    };
    let dir = folder(root, m.generation);
    let mut p = m.project;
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
    let bytes = fs::read(dir.join(format!("{prefix}motion.json")))?;
    version(&bytes)?;
    let keys: Keys = serde_json::from_slice(&bytes)?;
    if keys.kind != "opacity-keys" {
        return Err(Error::other(NEW));
    }
    require(crc32fast::hash(&bytes) == m.motion_crc)?;
    for (id, track) in &keys.keys.0 {
        require(ids.contains(id) && !track.is_empty() && track.windows(2).all(|w| w[0].0 < w[1].0))?
    }
    p.motion = keys.keys;
    let pixels = fs::read(dir.join(format!("{prefix}pixels.bin")))?;
    require(crc32fast::hash(&pixels) == m.pixels_crc)?;
    let (records, tail) = pixels.as_chunks::<{ 16 + 4096 * 4 }>();
    for record in records {
        let id = u64::from_le_bytes(record[..8].try_into().unwrap());
        let k = u64::from_le_bytes(record[8..16].try_into().unwrap());
        require(
            (k as u32) < p.width.div_ceil(SIDE) && (k >> 32) < u64::from(p.height.div_ceil(SIDE)),
        )?;
        let l = p
            .layers
            .iter_mut()
            .find(|l| l.id == id)
            .ok_or_else(|| Error::other(BAD))?;
        require(
            l.tiles
                .insert(k, Arc::new(record[16..].as_chunks::<4>().0.to_vec()))
                .is_none(),
        )?;
    }
    require(tail.is_empty())?;
    p.workspace = fs::read(dir.join(format!("{prefix}workspace.json")))
        .ok()
        .filter(|b| crc32fast::hash(b) == m.workspace_crc)
        .and_then(|b| serde_json::from_slice::<Workspace>(&b).ok())
        .filter(|w| {
            w.version == 1 && ids.contains(&w.selected) && w.zoom > 0. && w.brush.diameter > 0.
        })
        .unwrap_or_else(|| Workspace::new(p.layers[0].id));
    if entry == "project.json"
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
fn session(root: &Path, p: &Project) -> Result<()> {
    let lock = File::options()
        .read(true)
        .write(true)
        .open(root.join(".write.lock"))?;
    lock.try_lock()?;
    let current = manifest(&fs::read(root.join("project.json"))?)?;
    protect(&folder(root, current.generation))?;
    let path = root.join("workspace.json");
    if path.try_exists()? {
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
    fs::rename(tmp, path)
}
pub fn open(root: &Path) -> Result<Project> {
    read(root, "project.json")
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
    if !path.try_exists()? {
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
    match current.and_then(|m| Ok((m.generation, read(root, "recovery.json")?))) {
        Ok((n, p)) => {
            result.continued = true;
            result.project = p;
            let undo = format!("revision-{n}/undo.json");
            if root.join(&undo).exists() {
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
            result.notice = Some(if e.to_string() == NEW {
                format!("{NEW}。")
            } else {
                "保存した後の変更を読み込めなかったため、保存した時点で開きました。作品フォルダを確認してください。".into()
            })
        }
    }
    Ok(result)
}
pub fn previous(root: &Path) -> Result<Project> {
    let current = manifest(&fs::read(root.join("project.json"))?)?;
    read(
        root,
        &format!("revision-{}/previous.json", current.generation),
    )
}
pub fn recover(root: &Path) -> Result<Project> {
    let saved = manifest(&fs::read(root.join("project.json"))?)?;
    let recovery = manifest(&fs::read(root.join("recovery.json"))?)?;
    if recovery.generation <= saved.generation {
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
fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut f = File::create_new(path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    require(fs::read(path)? == bytes)
}
pub(super) fn save(
    root: &Path,
    p: &Project,
    mode: Mode,
    check: impl FnMut(Step) -> Result<()>,
) -> Result<()> {
    publish(root, p, mode, None, check)
}
fn publish(
    root: &Path,
    p: &Project,
    mode: Mode,
    undo: Option<&Project>,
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
    let mut parts = vec![("", p, 0, 0, 0)];
    if let Some(before) = undo {
        parts.push(("undo-", before, 0, 0, 0));
    }
    let mut lock = None;
    for step in STEPS {
        check(step)?;
        match step {
            Step::Prepare => {
                if mode == Mode::Create {
                    fs::create_dir(root)?
                }
                let file = File::options()
                    .create(true)
                    .truncate(false)
                    .read(true)
                    .write(true)
                    .open(root.join(".write.lock"))?;
                file.try_lock()?;
                lock = Some(file);
                if mode != Mode::Create {
                    let bytes = fs::read(root.join("project.json"))?;
                    let current = manifest(&bytes)?;
                    open(root)?;
                    protect(&folder(root, current.generation))?;
                    generation = current
                        .generation
                        .checked_add(1)
                        .ok_or_else(|| Error::other(BAD))?;
                    old = Some(bytes);
                    if root.join("recovery.json").try_exists()? {
                        let bytes = fs::read(root.join("recovery.json"))?;
                        if let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                            if value["version"].as_u64().is_some_and(|v| v > 1) {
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
                            let mut bytes = vec![];
                            for layer in &p.layers {
                                for (&k, tile) in &layer.tiles {
                                    bytes.extend(layer.id.to_le_bytes());
                                    bytes.extend(k.to_le_bytes());
                                    bytes.extend_from_slice(tile.as_flattened());
                                }
                            }
                            *pc = crc32fast::hash(&bytes);
                            write(&path("pixels.bin"), &bytes)?;
                        }
                        Step::Motion => {
                            let bytes = serde_json::to_vec(&Keys {
                                kind: "opacity-keys".into(),
                                version: 1,
                                keys: p.motion.clone(),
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
                            let m = Manifest {
                                version: 1,
                                blend: "sRGB".into(),
                                generation,
                                project: p.clone(),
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
            }
            Step::Backup => {
                if mode == Mode::Save {
                    let path = dir.join("previous.json");
                    write(&path, old.as_ref().unwrap())?;
                }
            }
            Step::Publish => {
                fs::rename(dir.join("pending.json"), root.join(entry))?;
            }
        }
    }
    let _ = cleanup(root);
    drop(lock);
    Ok(())
}
pub type Receipt = mpsc::Receiver<Result<()>>;
struct Job {
    project: Project,
    mode: Mode,
    undo: Option<Project>,
    copy: Option<(PathBuf, Project)>,
    reply: mpsc::Sender<Result<()>>,
}
pub struct Writer(mpsc::Sender<Job>);
impl Writer {
    pub fn new(root: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        thread::spawn(move || {
            for job in rx {
                let result = if let Some((path, checkpoint)) = job.copy {
                    path.parent()
                        .map_or(Ok(()), fs::create_dir_all)
                        .and_then(|()| save(&path, &checkpoint, Mode::Create, |_| Ok(())))
                        .and_then(|()| {
                            publish(
                                &path,
                                &job.project,
                                Mode::Recovery,
                                job.undo.as_ref(),
                                |_| Ok(()),
                            )
                        })
                } else if job.mode == Mode::WorkspaceOnly {
                    session(&root, &job.project)
                } else {
                    publish(&root, &job.project, job.mode, job.undo.as_ref(), |_| Ok(()))
                };
                let _ = job.reply.send(result);
            }
        });
        Self(tx)
    }
    pub fn submit(&self, p: &Project, mode: Mode) -> Receipt {
        self.enqueue(p, mode, None, None)
    }
    pub fn enqueue(
        &self,
        p: &Project,
        mode: Mode,
        undo: Option<&Project>,
        copy: Option<(PathBuf, Project)>,
    ) -> Receipt {
        let (tx, rx) = mpsc::channel();
        let _ = self.0.send(Job {
            project: p.clone(),
            mode,
            undo: undo.cloned(),
            copy,
            reply: tx,
        });
        rx
    }
}
fn protect(dir: &Path) -> Result<()> {
    for name in ["motion.json", "workspace.json"] {
        if let Ok(data) = fs::read(dir.join(name))
            && let Ok(v) = serde_json::from_slice::<serde_json::Value>(&data)
            && (v["version"].as_u64().is_some_and(|n| n > 1)
                || name == "motion.json" && v["kind"].as_str().is_some_and(|s| s != "opacity-keys"))
        {
            return Err(Error::other(NEW));
        }
    }
    Ok(())
}
fn cleanup(root: &Path) -> Result<()> {
    let current = manifest(&fs::read(root.join("project.json"))?)?.generation;
    let mut keep = vec![current];
    for path in [
        folder(root, current).join("previous.json"),
        root.join("recovery.json"),
    ] {
        if path.try_exists()? {
            let n = manifest(&fs::read(&path)?)?.generation;
            if path.ends_with("previous.json") || n > current {
                keep.push(n)
            }
        }
    }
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
        if fs::read_to_string(&marker).ok() != Some(format!("revision-{n}"))
            || protect(&path).is_err()
        {
            continue;
        }
        let files = fs::read_dir(&path)?.collect::<Result<Vec<_>>>()?;
        if files.iter().any(|f| {
            !f.file_type().is_ok_and(|k| k.is_file())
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
