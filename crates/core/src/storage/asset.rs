use super::*;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Seek},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};

// 形式2の案では空配列を置き、実体は imports から復元する。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(from = "[u8;0]", into = "[u8;0]")]
pub struct AssetFile {
    path: PathBuf,
    pub(crate) hash: String,
    pub(crate) bytes: u64,
}
impl From<[u8; 0]> for AssetFile {
    fn from(_: [u8; 0]) -> Self {
        Self::default()
    }
}
impl From<AssetFile> for [u8; 0] {
    fn from(_: AssetFile) -> Self {
        []
    }
}
impl PartialEq for AssetFile {
    fn eq(&self, other: &Self) -> bool {
        self.hash == other.hash && self.bytes == other.bytes
    }
}
impl AssetFile {
    pub(crate) fn new(path: PathBuf, hash: String, bytes: u64) -> Self {
        Self { path, hash, bytes }
    }
    /// 原本を結び直す前に、作品に取り込んだ内容と照合する。
    pub fn matches_original(&self, path: &Path) -> Result<bool> {
        let mut file = File::open(path)?;
        Ok(file.metadata()?.len() == self.bytes
            && stream(&mut file, io::sink(), &AtomicBool::new(false))?.0 == self.hash)
    }
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }
    pub fn sha256(&self) -> &str {
        &self.hash
    }
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
    pub fn check(&self) -> Result<()> {
        tiles::local(self.path.parent().ok_or_else(|| Error::other(BAD))?)?;
        tiles::local(&self.path)?;
        let m = self.path.metadata()?;
        require(m.is_file() && m.len() == self.bytes)
    }
    /// 読み出し前に裏で一度照合し、同じハンドルを繰り返し使う。
    pub fn open_verified(&self) -> Result<File> {
        self.check()?;
        let mut file = File::open(&self.path)?;
        require(
            stream(&mut file, io::sink(), &AtomicBool::new(false))?
                == (self.hash.clone(), self.bytes),
        )?;
        file.rewind()?;
        Ok(file)
    }
    /// 必要な位置から読み、結果の確定前に照合の完了を待つ。
    pub fn open_checked(&self) -> Result<(File, thread::JoinHandle<Result<()>>)> {
        self.check()?;
        let file = File::open(&self.path)?;
        let asset = self.clone();
        let verified = thread::Builder::new().spawn(move || asset.open_verified().map(drop))?;
        Ok((file, verified))
    }
    pub(super) fn copy_to(&self, path: &Path) -> Result<()> {
        if self.path == path
            || self
                .path
                .parent()
                .and_then(|p| p.canonicalize().ok())
                .is_some_and(|p| path.parent().unwrap().canonicalize().is_ok_and(|d| d == p))
        {
            return Ok(());
        }
        self.check()?;
        let copy = stage(
            path.parent().unwrap(),
            &self.path,
            &AtomicBool::new(false),
            Some(self),
        )?;
        require(copy == *self)
    }
}
impl Project {
    pub fn asset_issues(&self) -> Vec<(Id, io::Error)> {
        self.world
            .items
            .keys()
            .filter(|id| id.0 == Kind::Asset)
            .filter_map(|&id| {
                self.asset_file(id)
                    .map_err(Error::other)
                    .and_then(AssetFile::check)
                    .err()
                    .map(|e| (id, e))
            })
            .collect()
    }
}
pub(super) fn stream(
    input: &mut File,
    mut out: impl Write,
    cancel: &AtomicBool,
) -> Result<(String, u64)> {
    let mut sha = Sha256::new();
    let mut buf = vec![0; 256 * 1024];
    let mut len = 0;
    loop {
        cancelled(cancel)?;
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])?;
        sha.update(&buf[..n]);
        len += n as u64;
    }
    Ok((format!("{:x}", sha.finalize()), len))
}
fn cancelled(flag: &AtomicBool) -> Result<()> {
    if flag.load(Ordering::Relaxed) {
        Err(ErrorKind::Interrupted.into())
    } else {
        Ok(())
    }
}
struct Pending(PathBuf);
impl Drop for Pending {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn stage(
    dir: &Path,
    source: &Path,
    cancel: &AtomicBool,
    expected: Option<&AssetFile>,
) -> Result<AssetFile> {
    stage_with_link(dir, source, cancel, expected, |from, to| {
        fs::hard_link(from, to)
    })
}

fn stage_with_link(
    dir: &Path,
    source: &Path,
    cancel: &AtomicBool,
    expected: Option<&AssetFile>,
    link: impl FnOnce(&Path, &Path) -> Result<()>,
) -> Result<AssetFile> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    cancelled(cancel)?;
    let mut input = File::open(source)?;
    let meta = input.metadata()?;
    require(meta.is_file() && meta.len() <= i64::MAX as u64)?;
    fs::create_dir_all(dir)?;
    tiles::local(dir)?;
    let path = dir.join(format!(
        ".import-{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let file = File::create_new(&path)?;
    let pending = Pending(path);
    let mut output = file;
    let (hash, bytes) = stream(&mut input, &mut output, cancel)?;
    require(bytes == meta.len() && input.metadata()?.modified().ok() == meta.modified().ok())?;
    let data = AssetFile::new(dir.join(&hash), hash, bytes);
    require(expected.is_none_or(|a| a == &data))?;
    output.sync_all()?;
    drop(output);
    cancelled(cancel)?;
    if link(&pending.0, &data.path).is_err() {
        if !tiles::exists(&data.path)? {
            fs::rename(&pending.0, &data.path)?;
            return Ok(data);
        }
        data.check()?;
        require(
            stream(&mut File::open(&data.path)?, io::sink(), cancel)? == (data.hash.clone(), bytes),
        )?;
    }
    Ok(data)
}

#[test]
fn import_without_hard_links() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("asset-rename-{}", std::process::id()));
    fs::create_dir_all(root.parent().unwrap())?;
    fs::create_dir(&root)?;
    let source = root.join("source");
    let dir = root.join("assets");
    fs::write(&source, b"image")?;
    let import = || {
        stage_with_link(&dir, &source, &AtomicBool::new(false), None, |_, _| {
            Err(ErrorKind::Unsupported.into())
        })
    };
    let asset = import()?;
    assert_eq!(fs::read(&asset.path)?, b"image");
    assert_eq!(import()?, asset);
    fs::write(&asset.path, b"other")?;
    assert!(import().is_err());
    assert_eq!(fs::read(&asset.path)?, b"other");
    assert_eq!(fs::read_dir(&dir)?.count(), 1);
    fs::remove_dir_all(root)
}
pub struct AssetImport {
    cancel: Arc<AtomicBool>,
    worker: thread::JoinHandle<Result<Op>>,
}
impl AssetImport {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
    pub fn is_finished(&self) -> bool {
        self.worker.is_finished()
    }
    pub fn finish(self) -> Result<Op> {
        self.worker.join().map_err(|_| Error::other(BAD))?
    }
}
pub fn import_asset(root: &Path, source: &Path, item: Item) -> Result<AssetImport> {
    require(item.id.0 == Kind::Asset)?;
    tiles::local(root)?;
    let dir = root.join("assets");
    let source = source.to_owned();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let worker = thread::Builder::new().spawn(move || {
        let file = stage(&dir, &source, &flag, None)?;
        Ok(Op::Imported(item, file))
    })?;
    Ok(AssetImport { cancel, worker })
}
