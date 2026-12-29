use super::{BAD, Group};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

const LIMIT: u64 = 1024 * 1024;
const IO: &str = "計算の棚を読み書きできません。保存先と空き容量を確認してください。";
const BIG: &str = "計算の組は1 MiBまでです。";

pub struct Library(pub(super) PathBuf);

impl Library {
    pub fn open() -> Result<Self, String> {
        Ok(Self(
            super::super::location()
                .map_err(|_| IO)?
                .join(".calculations"),
        ))
    }

    fn path(&self, key: &str) -> Result<PathBuf, String> {
        if key.len() != 32 || !key.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(BAD.into());
        }
        Ok(self.0.join(format!("{key}.json")))
    }

    /// 一覧は一件ずつ読む。壊れた組も一覧から消さない。
    pub fn keys(&self) -> Result<impl Iterator<Item = Result<String, String>>, String> {
        let entries = match fs::read_dir(&self.0) {
            Ok(entries) => Some(entries),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => return Err(IO.into()),
        };
        Ok(entries.into_iter().flatten().filter_map(|entry| {
            let Ok(entry) = entry else {
                return Some(Err(IO.into()));
            };
            let path = entry.path();
            if path.extension().is_some_and(|s| s == "json") {
                Some(
                    path.file_stem()
                        .and_then(|s| s.to_str())
                        .map(str::to_owned)
                        .ok_or_else(|| BAD.to_owned()),
                )
            } else {
                None
            }
        }))
    }
    pub fn read(&self, key: &str) -> Result<Group, String> {
        let path = self.path(key)?;
        let meta = fs::symlink_metadata(&path).map_err(|_| IO)?;
        if !meta.is_file() {
            return Err(BAD.into());
        }
        if meta.len() > LIMIT {
            return Err(BIG.into());
        }
        let mut bytes = Vec::new();
        File::open(path)
            .map_err(|_| IO)?
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| IO)?;
        if bytes.len() as u64 > LIMIT {
            return Err(BIG.into());
        }
        let group: Group = serde_json::from_slice(&bytes).map_err(|_| BAD)?;
        group.check()?;
        Ok(group)
    }

    pub fn save(&self, group: &Group) -> Result<String, String> {
        self.write(group, None)
    }

    pub fn remove(&self, key: &str) -> Result<Group, String> {
        let group = self.read(key)?;
        fs::remove_file(self.path(key)?).map_err(|_| IO)?;
        Ok(group)
    }

    pub fn replace(&self, key: &str, group: &Group) -> Result<(), String> {
        self.read(key)?;
        self.write(group, Some(key)).map(drop)
    }

    fn write(&self, group: &Group, replace: Option<&str>) -> Result<String, String> {
        group.check()?;
        let bytes = serde_json::to_vec(group).map_err(|_| BAD)?;
        if bytes.len() as u64 > LIMIT {
            return Err(BIG.into());
        }
        fs::create_dir_all(&self.0).map_err(|_| IO)?;
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| IO)?
            .as_nanos();
        let seed = format!(
            "{stamp}-{}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        );
        let id = &crate::digest(seed.as_bytes())[..32];
        let key = replace.unwrap_or(id);
        let dest = self.path(key)?;
        let tmp = self.0.join(format!("{id}.tmp"));
        let mut file = File::create_new(&tmp).map_err(|_| IO)?;
        let written = file.write_all(&bytes).and_then(|_| file.sync_all());
        drop(file);
        let result = written.and_then(|_| {
            // 同じIDの新規保存は上の create_new で一つだけが進む。
            if replace.is_none() && dest.try_exists()? {
                return Err(std::io::ErrorKind::AlreadyExists.into());
            }
            fs::rename(&tmp, dest)
        });
        let _ = fs::remove_file(tmp);
        result.map_err(|_| IO)?;
        Ok(key.to_owned())
    }
}
