use super::*;
use std::{
    fs::{self, File},
    io::{self, Error, ErrorKind, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
};
type Result<T> = io::Result<T>;
const NEW: &str = "新しい版で作られています";
const BAD: &str = "作品のデータが壊れています";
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
    let bytes = fs::read(dir.join("motion.json"))?;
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
    let pixels = fs::read(dir.join("pixels.bin"))?;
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
    p.workspace = fs::read(dir.join("workspace.json"))
        .ok()
        .filter(|b| crc32fast::hash(b) == m.workspace_crc)
        .and_then(|b| serde_json::from_slice::<Workspace>(&b).ok())
        .filter(|w| ids.contains(&w.selected) && w.zoom > 0. && w.brush.diameter > 0.)
        .unwrap_or_else(|| Workspace::new(p.layers[0].id));
    Ok(p)
}
pub fn open(root: &Path) -> Result<Project> {
    read(root, "project.json")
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
        return Err(Error::new(ErrorKind::NotFound, "未保存の続きはありません"));
    }
    read(root, "recovery.json")
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Create,
    Save,
    Recovery,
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
    let mut pixels = vec![];
    let mut motion = vec![];
    let mut workspace = vec![];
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
                    generation = current
                        .generation
                        .checked_add(1)
                        .ok_or_else(|| Error::other(BAD))?;
                    old = Some(bytes);
                    if mode == Mode::Recovery && root.join(entry).try_exists()? {
                        read(root, "recovery.json")?;
                    }
                }
                loop {
                    dir = folder(root, generation);
                    match fs::create_dir(&dir) {
                        Ok(()) => break,
                        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                            generation =
                                generation.checked_add(1).ok_or_else(|| Error::other(BAD))?
                        }
                        Err(e) => return Err(e),
                    }
                }
            }
            Step::Pixels => {
                for layer in &p.layers {
                    for (&k, tile) in &layer.tiles {
                        pixels.extend(layer.id.to_le_bytes());
                        pixels.extend(k.to_le_bytes());
                        pixels.extend_from_slice(tile.as_flattened());
                    }
                }
                write(&dir.join("pixels.bin"), &pixels)?;
            }
            Step::Motion => {
                motion = serde_json::to_vec(&Keys {
                    kind: "opacity-keys".into(),
                    version: 1,
                    keys: p.motion.clone(),
                })?;
                write(&dir.join("motion.json"), &motion)?;
            }
            Step::Workspace => {
                workspace = serde_json::to_vec(&p.workspace)?;
                write(&dir.join("workspace.json"), &workspace)?;
            }
            Step::Manifest => {
                let m = self::Manifest {
                    version: 1,
                    blend: "sRGB".into(),
                    generation,
                    project: p.clone(),
                    pixels_crc: crc32fast::hash(&pixels),
                    motion_crc: crc32fast::hash(&motion),
                    workspace_crc: crc32fast::hash(&workspace),
                };
                write(&dir.join("pending.json"), &serde_json::to_vec(&m)?)?;
            }
            Step::Verify => {
                require(read(root, &format!("revision-{generation}/pending.json"))? == *p)?;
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
    drop(lock);
    Ok(())
}
pub type Receipt = mpsc::Receiver<Result<()>>;
type Job = (Project, Mode, mpsc::Sender<Result<()>>);
pub struct Writer(mpsc::Sender<Job>);
impl Writer {
    pub fn new(root: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        thread::spawn(move || {
            for (p, mode, reply) in rx {
                let _ = reply.send(save(&root, &p, mode, |_| Ok(())));
            }
        });
        Self(tx)
    }
    pub fn submit(&self, p: &Project, mode: Mode) -> Receipt {
        let (tx, rx) = mpsc::channel();
        self.0
            .send((p.clone(), mode, tx))
            .expect("保存処理が停止しました");
        rx
    }
}
