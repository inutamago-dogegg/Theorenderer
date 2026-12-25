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
    if v["kind"] != "opacity-keys" {
        return Err(Error::other(NEW));
    }
    if let Some(items) = v["keys"]["keys"].as_array() {
        for k in items {
            if k["time"]["kind"] != "seconds" {
                return Err(Error::other(NEW));
            }
            if k["property"] != "opacity" {
                return Err(Error::other(format!(
                    "項目「{}」を開けません。アプリを更新してください。",
                    k["property"].as_str().unwrap_or_default()
                )));
            }
        }
    }
    Ok(())
}
fn decode_keys(bytes: &[u8]) -> Result<Motion> {
    check_kinds(&serde_json::from_slice(bytes)?)?;
    Ok(serde_json::from_slice::<Keys>(bytes)?.keys)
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
    let mut p = m.project.clone();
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
    let mut keys = decode_keys(&bytes)?;
    require(crc32fast::hash(&bytes) == m.motion_crc)?;
    let mut seen = std::collections::HashSet::new();
    for k in &keys.keys {
        require(
            ids.contains(&k.target)
                && k.id > 0
                && k.id <= keys.last_id
                && seen.insert(k.id)
                && (0.0..=255.).contains(&k.value)
                && k.time.seconds.is_finite(),
        )?;
    }
    keys.sort();
    require(
        keys.keys
            .windows(2)
            .all(|w| w[0].target != w[1].target || w[0].time.seconds < w[1].time.seconds),
    )?;
    p.motion = keys;
    tiles::load(root, &m, prefix, &mut p)?;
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
fn session(root: &Path, p: &Project, lease: &mut Lease) -> Result<()> {
    let lock = File::options()
        .read(true)
        .write(true)
        .open(root.join(".write.lock"))?;
    lock.try_lock()?;
    lease.verify(root)?;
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
    lease.replace(root, &tmp, "workspace.json")
}
pub fn title(root: &Path) -> Option<String> {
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
// POSIX rename is atomic, but the directory entries need their own sync.
fn replace_entry(tmp: &Path, root: &Path, name: &str) -> Result<()> {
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
    fs::rename(tmp, root.join(name))?;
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
fn publish(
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
    let mut base = tiles::Base::default();
    let mut checkpoint = tiles::Base::default();
    let mut prior_undo = tiles::Base::default();
    let mut pack = vec![];
    let mut parts = vec![("", p, 0, 0, 0)];
    if let Some(before) = undo {
        parts.push(("undo-", before, 0, 0, 0));
    }
    let mut lock = None;
    for step in STEPS {
        check(step)?;
        match step {
            Step::Prepare => {
                if mode == Mode::Create && lease.is_none() {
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
                if let Some(l) = &lease {
                    l.verify(root)?;
                }
                if mode != Mode::Create {
                    let bytes = fs::read(root.join("project.json"))?;
                    let current = manifest(&bytes)?;
                    let saved = open(root)?;
                    checkpoint.add(root, &current, "", &saved)?;
                    if let Ok(recovered) = recover(root) {
                        let r = manifest(&fs::read(root.join("recovery.json"))?)?;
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
                            let bytes =
                                base.encode(p, generation, &mut pack, &checkpoint, &prior_undo)?;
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
                if step == Step::Pixels {
                    tiles::flush(root, generation, &pack)?;
                }
            }
            Step::Backup => {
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
    let _ = cleanup(root);
    drop(lock);
    Ok(())
}
pub type Receipt = mpsc::Receiver<Result<()>>;
pub const CONFLICT: &str = "開いた後に作品が変更されました。上書きせず別の場所に保存してください。";
const ENTRIES: [&str; 4] = [
    "project.json",
    "recovery.json",
    "workspace.json",
    "title.json",
];
type Entries = [Option<Vec<u8>>; 4];
fn entries(root: &Path) -> Result<Entries> {
    let mut data = Entries::default();
    for (slot, name) in data.iter_mut().zip(ENTRIES) {
        match fs::read(root.join(name)) {
            Ok(b) => *slot = Some(b),
            Err(e) if e.kind() == ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
    }
    Ok(data)
}
struct Lease {
    _file: File,
    expected: Entries,
}
impl Lease {
    fn acquire(root: &Path) -> Result<Self> {
        let mut options = File::options();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(3); // Do not allow deletion of the locked file.
        }
        let file = options.open(root.join(".edit.lock"))?;
        file.try_lock().map_err(|e| match e {
            fs::TryLockError::WouldBlock => Error::from(ErrorKind::WouldBlock),
            fs::TryLockError::Error(e) => e,
        })?;
        Ok(Self {
            _file: file,
            expected: entries(root)?,
        })
    }
    fn verify(&self, root: &Path) -> Result<()> {
        if self.expected != entries(root)? {
            return Err(Error::other(CONFLICT));
        }
        Ok(())
    }
    fn replace(&mut self, root: &Path, tmp: &Path, name: &str) -> Result<()> {
        let bytes = fs::read(tmp)?;
        self.verify(root)?;
        replace_entry(tmp, root, name)?;
        self.expected[ENTRIES.iter().position(|n| *n == name).unwrap()] = Some(bytes);
        Ok(())
    }
    fn create(root: &Path, p: &Project) -> Result<Self> {
        fs::create_dir(root)?;
        let mut lease = Self::acquire(root)?;
        publish(root, p, Mode::Create, None, Some(&mut lease), |_| Ok(()))?;
        Ok(lease)
    }
}
type Owner = std::sync::Arc<std::sync::Mutex<Option<Lease>>>;
struct Job {
    owner: Owner,
    project: Project,
    mode: Mode,
    undo: Option<Project>,
    copy: Option<(PathBuf, Project)>,
    reply: mpsc::Sender<Result<()>>,
}
#[derive(Clone)]
pub struct Writer(mpsc::Sender<Job>, Owner, PathBuf);
impl Writer {
    // Display names belong to the folder, independently of painting history.
    pub fn rename(&self, name: &str) -> Result<()> {
        let root = &self.2;
        let mut owner = self.1.lock().unwrap();
        let lease = owner.as_mut().ok_or_else(|| Error::other(CONFLICT))?;
        lease.verify(root)?;
        if let Some(old) = &lease.expected[3] {
            version(old)?;
        }
        let tmp = root.join(format!(
            ".title-{}-{}.tmp",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        write(
            &tmp,
            &serde_json::to_vec(&serde_json::json!({"version":1,"name":name}))?,
        )?;
        lease.replace(root, &tmp, "title.json")
    }
    pub fn open(root: PathBuf) -> Result<(Self, Resume)> {
        let root = root.canonicalize()?;
        fs::metadata(root.join("project.json"))?;
        let lease = Lease::acquire(&root)?;
        let state = resume(&root)?;
        lease.verify(&root)?;
        Ok((Self::start(root, Some(lease)), state))
    }
    pub fn new(root: PathBuf) -> Self {
        Self::start(root, None)
    }
    fn start(root: PathBuf, lease: Option<Lease>) -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        let path = root.clone();
        thread::spawn(move || {
            for job in rx {
                let result = (|| {
                    if let Some((path, checkpoint)) = &job.copy {
                        if let Some(parent) = path.parent() {
                            fs::create_dir_all(parent)?;
                        }
                        let mut copy = Lease::create(path, checkpoint)?;
                        return publish(
                            path,
                            &job.project,
                            Mode::Recovery,
                            job.undo.as_ref(),
                            Some(&mut copy),
                            |_| Ok(()),
                        );
                    }
                    let mut owner = job.owner.lock().unwrap();
                    if job.mode == Mode::Create {
                        *owner = Some(Lease::create(&root, &job.project)?);
                        return Ok(());
                    }
                    let lease = owner.as_mut().ok_or_else(|| Error::other(CONFLICT))?;
                    if job.mode == Mode::WorkspaceOnly {
                        session(&root, &job.project, lease)
                    } else {
                        publish(
                            &root,
                            &job.project,
                            job.mode,
                            job.undo.as_ref(),
                            Some(lease),
                            |_| Ok(()),
                        )
                    }
                })();
                drop(job.owner);
                let _ = job.reply.send(result);
            }
        });
        Self(tx, std::sync::Arc::new(std::sync::Mutex::new(lease)), path)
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
            owner: self.1.clone(),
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
    for name in [
        "motion.json",
        "undo-motion.json",
        "workspace.json",
        "undo-workspace.json",
    ] {
        if let Ok(data) = fs::read(dir.join(name))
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
fn cleanup(root: &Path) -> Result<()> {
    let saved = manifest(&fs::read(root.join("project.json"))?)?;
    let current = saved.generation;
    let mut live = vec![saved];
    let mut keep = vec![current];
    for path in [
        folder(root, current).join("previous.json"),
        root.join("recovery.json"),
    ] {
        if path.try_exists()? {
            let m = manifest(&fs::read(&path)?)?;
            let n = m.generation;
            if path.ends_with("previous.json") || n > current {
                live.push(m);
                keep.push(n)
            }
        }
    }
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
