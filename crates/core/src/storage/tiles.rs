use super::*;
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use std::{
    collections::{HashMap, HashSet},
    io::{Read, Seek, SeekFrom},
};
const SIZE: usize = 4096 * 4;
const HEADER: &[u8] = b"Theorenderer tiles v1\n";
#[derive(Clone, Copy)]
struct Address {
    pack: u64,
    slot: u32,
    crc: u32,
}
type Index = BTreeMap<(u64, u64), Address>;
fn path(root: &Path, n: u64) -> PathBuf {
    root.join(format!("theorenderer-{n}.tiles"))
}
pub(super) fn local(path: &Path) -> Result<()> {
    let meta = path.symlink_metadata()?;
    require(!meta.is_symlink())?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        require(meta.file_attributes() & 0x400 == 0)?;
    }
    Ok(())
}
// リンク先がなくても、作品内のリンクを「未作成」として扱わない。
pub(super) fn exists(path: &Path) -> Result<bool> {
    match local(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}
fn index(root: &Path, m: &Manifest, prefix: &str) -> Result<Index> {
    let dir = folder(root, m.generation);
    local(&dir)?;
    let file = dir.join(format!("{prefix}pixels.bin"));
    local(&file)?;
    let data = fs::read(file)?;
    require(crc32fast::hash(&data) == m.pixels_crc)?;
    let mut result = Index::new();
    let mut input = DeflateDecoder::new(data.as_slice());
    let mut buf = [0; 32];
    let mut count = [0; 8];
    input.read_exact(&mut count)?;
    for _ in 0..u64::from_le_bytes(count) {
        input.read_exact(&mut buf)?;
        let number = |i: usize| u64::from_le_bytes(buf[i..i + 8].try_into().unwrap());
        let (id, k) = (number(0), number(8));
        let a = Address {
            pack: number(16),
            slot: u32::from_le_bytes(buf[24..28].try_into().unwrap()),
            crc: u32::from_le_bytes(buf[28..].try_into().unwrap()),
        };
        require(a.pack > 0 && a.pack <= m.generation && result.insert((id, k), a).is_none())?;
    }
    require(input.read(&mut buf)? == 0)?;
    Ok(result)
}
pub(super) fn load(root: &Path, m: &Manifest, prefix: &str, p: &mut Project) -> Result<()> {
    let mut files = HashMap::new();
    for ((id, k), a) in index(root, m, prefix)? {
        let (w, h) = p.stage_size(p.layer(Id(Kind::Layer, id)).map_err(Error::other)?.stage);
        require((k as u32) < w.div_ceil(SIDE) && (k >> 32) < u64::from(h.div_ceil(SIDE)))?;
        let l = p
            .layers
            .iter_mut()
            .find(|l| l.id == id)
            .ok_or_else(|| Error::other(BAD))?;
        let f = match files.entry(a.pack) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => {
                let file = path(root, a.pack);
                local(&file)?;
                let mut f = File::open(file)?;
                let mut header = [0; HEADER.len()];
                f.read_exact(&mut header)?;
                require(header == HEADER)?;
                e.insert((f, 0u32))
            }
        };
        if f.1 != a.slot {
            f.0.seek(SeekFrom::Start(
                HEADER.len() as u64 + u64::from(a.slot) * SIZE as u64,
            ))?;
        }
        f.1 = a.slot.saturating_add(1);
        let mut tile = vec![[0; 4]; 4096];
        f.0.read_exact(tile.as_flattened_mut())?;
        require(crc32fast::hash(tile.as_flattened()) == a.crc)?;
        l.tiles.insert(k, Arc::new(tile));
    }
    Ok(())
}
// 同じ位置の画素が一致する場合だけ、作品内の既存データを使う。
#[derive(Default)]
pub(super) struct Base {
    tiles: HashMap<(u64, u64), (Tile, Address)>,
}
impl Base {
    pub fn add(&mut self, root: &Path, m: &Manifest, prefix: &str, p: &Project) -> Result<()> {
        let refs = index(root, m, prefix)?;
        for l in &p.layers {
            for (&k, t) in &l.tiles {
                let key = (l.id, k);
                self.tiles.insert(
                    key,
                    (t.clone(), *refs.get(&key).ok_or_else(|| Error::other(BAD))?),
                );
            }
        }
        Ok(())
    }
    pub fn encode(
        &self,
        p: &Project,
        generation: u64,
        pack: &mut Vec<u8>,
        checkpoint: &Self,
        prior_undo: &Self,
    ) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        let count: u64 = p.layers.iter().map(|l| l.tiles.len() as u64).sum();
        out.write_all(&count.to_le_bytes())?;
        for l in &p.layers {
            for (&k, t) in &l.tiles {
                let a = if let Some((_, a)) = [self, checkpoint, prior_undo]
                    .into_iter()
                    .find_map(|b| b.tiles.get(&(l.id, k)).filter(|(old, _)| old == t))
                {
                    *a
                } else {
                    if pack.is_empty() {
                        pack.extend_from_slice(HEADER);
                    }
                    let slot =
                        u32::try_from((pack.len() - HEADER.len()) / SIZE).map_err(Error::other)?;
                    pack.extend_from_slice(t.as_flattened());
                    Address {
                        pack: generation,
                        slot,
                        crc: crc32fast::hash(t.as_flattened()),
                    }
                };
                for v in [l.id, k, a.pack] {
                    out.write_all(&v.to_le_bytes())?
                }
                out.write_all(&a.slot.to_le_bytes())?;
                out.write_all(&a.crc.to_le_bytes())?;
            }
        }
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(&out)?;
        encoder.finish()
    }
}
pub(super) fn flush(root: &Path, n: u64, bytes: &[u8]) -> Result<()> {
    if !bytes.is_empty() {
        write(&path(root, n), bytes)?
    }
    Ok(())
}
pub(super) fn collect(root: &Path, live: &[Manifest]) -> Result<()> {
    let mut keep = HashSet::new();
    for m in live {
        keep.extend(index(root, m, "")?.values().map(|r| r.pack));
        let undo = folder(root, m.generation).join("undo.json");
        if exists(&undo)? {
            let u = manifest(&fs::read(undo)?)?;
            require(u.generation == m.generation)?;
            keep.extend(index(root, &u, "undo-")?.values().map(|r| r.pack));
        }
    }
    for e in fs::read_dir(root)? {
        let e = e?;
        let file = e.path();
        let Some(n) = e.file_name().to_str().and_then(|s| {
            s.strip_prefix("theorenderer-")?
                .strip_suffix(".tiles")?
                .parse::<u64>()
                .ok()
        }) else {
            continue;
        };
        if keep.contains(&n)
            || file != path(root, n)
            || !e.file_type()?.is_file()
            || local(&file).is_err()
        {
            continue;
        }
        let mut header = [0; HEADER.len()];
        if File::open(&file)?.read_exact(&mut header).is_ok() && header == HEADER {
            fs::remove_file(file)?;
        }
    }
    Ok(())
}

pub(super) fn paths(root: &Path, m: &Manifest, prefix: &str) -> Result<Vec<PathBuf>> {
    Ok(index(root, m, prefix)?
        .values()
        .map(|a| path(root, a.pack))
        .collect())
}
