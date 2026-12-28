use super::*;
use crate::storage::tiles::{exists, local};
use flate2::{Compression, bufread::DeflateDecoder, write::DeflateEncoder};
use std::io::{Read, Seek, SeekFrom};

const MAGIC: &[u8] = b"Theorenderer history tiles 1\n";
#[derive(Clone)]
struct Slot {
    path: PathBuf,
    offset: u64,
    len: usize,
}
type Pack = BTreeMap<String, Slot>;
// タイルごとに開き直すと、Windowsでは読むより開く方に時間がかかる。
pub(super) type Files = BTreeMap<PathBuf, File>;

impl Slot {
    fn bytes(&self, files: &mut Files) -> Result<Vec<u8>> {
        if !files.contains_key(&self.path) {
            local(&self.path)?;
            files.insert(self.path.clone(), File::open(&self.path)?);
        }
        let mut f = &files[&self.path];
        f.seek(SeekFrom::Start(self.offset))?;
        let mut b = vec![0; self.len];
        f.read_exact(&mut b)?;
        Ok(b)
    }
    fn decode(&self, hash: &str, files: &mut Files) -> Result<Vec<u8>> {
        let b = self.bytes(files)?;
        let mut decoder = DeflateDecoder::new(b.as_slice());
        let mut data = Vec::with_capacity(16384);
        decoder.by_ref().take(16385).read_to_end(&mut data)?;
        require(
            data.len() == 16384 && decoder.total_in() == b.len() as u64 && digest(&data) == hash,
        )?;
        Ok(data)
    }
}

fn stamp(path: &Path) -> Result<(u64, std::time::SystemTime)> {
    local(path.parent().ok_or_else(|| Error::other(BAD))?)?;
    local(path)?;
    let meta = path.metadata()?;
    Ok((meta.len(), meta.modified()?))
}
fn scan(path: &Path) -> Result<Pack> {
    local(path)?;
    require(path.is_file())?;
    let file = File::open(path)?;
    let end = file
        .metadata()?
        .len()
        .checked_sub(4)
        .ok_or_else(|| Error::other(BAD))?;
    let mut input = io::BufReader::new(file);
    let mut magic = [0; MAGIC.len()];
    input.read_exact(&mut magic)?;
    require(magic == MAGIC && end > MAGIC.len() as u64)?;
    let mut crc = crc32fast::Hasher::new();
    crc.update(&magic);
    let mut offset = MAGIC.len() as u64;
    let mut payload = [0; 32768];
    let mut pack = Pack::new();
    while offset < end {
        let mut header = [0; 68];
        input.read_exact(&mut header)?;
        crc.update(&header);
        offset += 68;
        let hash = std::str::from_utf8(&header[..64]).map_err(Error::other)?;
        require(
            hash.bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
        )?;
        let len = u32::from_le_bytes(header[64..].try_into().unwrap()) as usize;
        require((1..=payload.len()).contains(&len) && offset + len as u64 <= end)?;
        input.read_exact(&mut payload[..len])?;
        crc.update(&payload[..len]);
        let slot = Slot {
            path: path.into(),
            offset,
            len,
        };
        require(pack.insert(hash.into(), slot).is_none())?;
        offset += len as u64;
    }
    let mut tail = [0; 4];
    input.read_exact(&mut tail)?;
    require(crc.finalize().to_le_bytes() == tail)?;
    Ok(pack)
}

#[derive(Default)]
pub(super) struct Index {
    slots: Pack,
    packs: BTreeMap<PathBuf, Pack>,
    temp: Vec<PathBuf>,
    last: u64,
    modified: BTreeMap<PathBuf, (u64, std::time::SystemTime)>,
}
impl Index {
    pub(super) fn open(root: &Path) -> Result<Self> {
        Self::scan(root, None)
    }
    /// 全部の画素をほどいて確かめる。読めない束が一つでもあれば失敗する。
    pub(super) fn verified(root: &Path, check: &mut Check<'_>) -> Result<Self> {
        Self::scan(root, Some(check))
    }
    fn scan(root: &Path, mut strict: Option<&mut Check<'_>>) -> Result<Self> {
        let dir = root.join("history-tiles");
        let mut out = Self::default();
        if !exists(&dir)? {
            return Ok(out);
        }
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let temp = name.starts_with(".past-");
            let number = if temp {
                name.strip_prefix(".past-")
                    .and_then(|s| s.strip_suffix(".tmp"))
            } else {
                name.strip_suffix(".tiles")
            };
            let Some(n) = number.and_then(|s| {
                s.parse::<u64>()
                    .ok()
                    .filter(|n| *n > 0 && n.to_string() == s)
            }) else {
                continue;
            };
            out.last = out.last.max(n);
            if temp {
                if local(&path).is_ok() && path.is_file() {
                    out.temp.push(path)
                }
                continue;
            }
            match scan(&path) {
                Ok(pack) => {
                    if let Some(check) = &mut strict {
                        let mut files = Files::new();
                        for (i, (hash, slot)) in pack.iter().enumerate() {
                            if i % 256 == 0 {
                                check(Stage::Reading)?;
                            }
                            slot.decode(hash, &mut files)?;
                        }
                    }
                    out.modified.insert(path.clone(), stamp(&path)?);
                    out.slots.extend(pack.clone());
                    out.packs.insert(path, pack);
                }
                Err(e) if strict.is_some() => return Err(e),
                Err(_) => {}
            }
        }
        Ok(out)
    }
    pub(super) fn read(&self, hash: &str, files: &mut Files) -> Result<Vec<u8>> {
        self.slots
            .get(hash)
            .ok_or_else(|| Error::other(BAD))?
            .decode(hash, files)
    }
    pub(super) fn contains(&self, used: &BTreeSet<String>) -> Result<()> {
        require(used.iter().all(|h| self.slots.contains_key(h)))
    }
    pub(super) fn add(
        &mut self,
        root: &Path,
        tiles: &BTreeMap<String, Tile>,
        check: &mut Check<'_>,
    ) -> Result<()> {
        if self
            .modified
            .iter()
            .any(|(path, old)| stamp(path).as_ref().ok() != Some(old))
        {
            *self = Self::open(root)?;
        }
        let mut bytes = MAGIC.to_vec();
        for (hash, t) in tiles {
            if self.slots.contains_key(hash) {
                continue;
            }
            let mut encoder = DeflateEncoder::new(Vec::new(), Compression::fast());
            encoder.write_all(t.as_flattened())?;
            append(&mut bytes, hash, &encoder.finish()?);
        }
        if bytes.len() > MAGIC.len() {
            self.publish(root, bytes, check)?
        }
        Ok(())
    }
    fn publish(&mut self, root: &Path, mut bytes: Vec<u8>, check: &mut Check<'_>) -> Result<()> {
        let dir = root.join("history-tiles");
        if !exists(&dir)? {
            fs::create_dir(&dir)?
        }
        local(&dir)?;
        self.last = self.last.checked_add(1).ok_or_else(|| Error::other(BAD))?;
        let tmp = dir.join(format!(".past-{}.tmp", self.last));
        let name = format!("{}.tiles", self.last);
        let path = dir.join(&name);
        require(!exists(&path)?)?;
        bytes.extend_from_slice(&crc32fast::hash(&bytes).to_le_bytes());
        write(&tmp, &bytes)?;
        check(Stage::BeforePack)?;
        replace_entry(&tmp, &dir, name)?;
        check(Stage::AfterPack)?;
        let pack = scan(&path)?;
        self.modified.insert(path.clone(), stamp(&path)?);
        self.slots.extend(pack.clone());
        self.packs.insert(path, pack);
        Ok(())
    }
    pub(super) fn clean(
        &mut self,
        root: &Path,
        used: &BTreeSet<String>,
        check: &mut Check<'_>,
    ) -> Result<()> {
        self.contains(used)?;
        for path in &self.temp {
            local(path)?;
            fs::remove_file(path)?
        }
        for (path, pack) in std::mem::take(&mut self.packs) {
            let keep = pack.keys().filter(|h| used.contains(*h)).count();
            if keep * 2 > pack.len() {
                continue;
            }
            if keep > 0 {
                let mut bytes = MAGIC.to_vec();
                let mut files = Files::new();
                for (hash, slot) in &pack {
                    if used.contains(hash) {
                        append(&mut bytes, hash, &slot.bytes(&mut files)?)
                    }
                }
                self.publish(root, bytes, check)?;
            }
            check(Stage::BeforeRemove)?;
            local(&path)?;
            fs::remove_file(path)?;
            check(Stage::AfterRemove)?;
        }
        Ok(())
    }
}
#[cfg(test)]
pub(super) fn count(root: &Path) -> Result<usize> {
    Ok(Index::verified(root, &mut |_| Ok(()))?
        .packs
        .values()
        .map(|p| p.len())
        .sum())
}
fn append(bytes: &mut Vec<u8>, hash: &str, data: &[u8]) {
    bytes.extend_from_slice(hash.as_bytes());
    bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
    bytes.extend_from_slice(data);
}
