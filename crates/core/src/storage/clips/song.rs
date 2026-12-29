//! 曲は棚の原本を指す資料。絵に使う Asset は作らない。
use super::*;
use sha2::{Digest, Sha256};
use std::io::{Seek, SeekFrom};

const SONG: &str = "theoSong";

pub fn clip(r: &Item) -> Option<&str> {
    r.extra.get(SONG)?["clip"].as_str()
}

fn hash(r: &Item) -> Option<&str> {
    r.extra.get(SONG)?["hash"].as_str()
}

pub(super) fn identity(r: &Item) -> String {
    clip(r).map(|id| format!("song:{id}")).unwrap_or_default()
}

fn invalid() -> Error {
    Error::new(ErrorKind::InvalidData, "曲の形式を確認できません")
}

fn format(file: &mut File) -> Result<&'static str> {
    let len = file.metadata()?.len();
    file.rewind()?;
    let mut head = [0; 12];
    file.read_exact(&mut head)?;
    if &head[..4] == b"RIFF" && &head[8..] == b"WAVE" {
        let end = u32::from_le_bytes(head[4..8].try_into().unwrap()) as u64 + 8;
        require(end <= len)?;
        let mut fmt = false;
        while file.stream_position()? + 8 <= end {
            let mut chunk = [0; 8];
            file.read_exact(&mut chunk)?;
            let n = u32::from_le_bytes(chunk[4..].try_into().unwrap()) as u64;
            require(file.stream_position()? + n <= end)?;
            match &chunk[..4] {
                b"fmt " => fmt = n >= 16,
                b"data" if fmt && n > 0 => return Ok("wav"),
                _ => {}
            }
            file.seek(SeekFrom::Current((n + n % 2) as i64))?;
        }
    } else if &head[..4] == b"fLaC" && head[4] & 127 == 0 && head[5..8] == [0, 0, 34] && len > 42 {
        return Ok("flac");
    } else if &head[..5] == b"OggS\0" && head[5] & 2 != 0 {
        file.seek(SeekFrom::Start(26))?;
        let mut count = [0];
        file.read_exact(&mut count)?;
        require(count[0] > 0)?;
        let mut segments = vec![0; usize::from(count[0])];
        file.read_exact(&mut segments)?;
        let page_size: u64 = segments.iter().map(|&n| u64::from(n)).sum();
        require(segments[0] >= 8 && file.stream_position()? + page_size <= len)?;
        let mut signature = [0; 8];
        file.read_exact(&mut signature)?;
        if &signature == b"OpusHead"
            || signature.starts_with(b"\x01vorbis")
            || signature.starts_with(b"\x7fFLAC")
        {
            return Ok("ogg");
        }
    } else if &head[4..8] == b"ftyp" {
        // mdat は飛ばす。末尾に moov がある曲も読む。
        file.rewind()?;
        if audio_track(file, len, 0)? {
            return Ok("m4a");
        }
    } else {
        let offset = if &head[..3] == b"ID3" {
            require(head[6..10].iter().all(|n| *n < 128))?;
            10 + head[6..10]
                .iter()
                .fold(0u64, |a, &b| a * 128 + u64::from(b))
        } else {
            0
        };
        file.seek(SeekFrom::Start(offset))?;
        let mut frame = [0; 4];
        file.read_exact(&mut frame)?;
        if frame[0] == 255
            && frame[1] & 0xe6 == 0xe2
            && frame[1] & 24 != 8
            && (1..15).contains(&(frame[2] >> 4))
            && frame[2] & 12 != 12
        {
            // Layer III の先頭フレームが途中で切れていないか確かめる。
            let version = (frame[1] >> 3) & 3;
            let index = usize::from(frame[2] >> 4) - 1;
            let rates: [u64; 3] = [44100, 48000, 32000];
            let rate = rates[usize::from((frame[2] >> 2) & 3)];
            let samples: u64 = if version == 3 {
                144000
                    * [
                        32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
                    ][index]
            } else {
                let scale = if version == 0 { 288000 } else { 144000 };
                scale * [8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160][index]
            };
            require(offset + samples / rate + u64::from((frame[2] >> 1) & 1) <= len)?;
            return Ok("mp3");
        }
    }
    Err(invalid())
}

fn audio_track(file: &mut File, end: u64, depth: usize) -> Result<bool> {
    let mut audio = false;
    while file.stream_position()? + 8 <= end {
        let start = file.stream_position()?;
        let mut head = [0; 8];
        file.read_exact(&mut head)?;
        let size = match u32::from_be_bytes(head[..4].try_into().unwrap()) {
            0 => end - start,
            1 => {
                let mut wide = [0; 8];
                file.read_exact(&mut wide)?;
                u64::from_be_bytes(wide)
            }
            n => u64::from(n),
        };
        let next = start.checked_add(size).ok_or_else(invalid)?;
        require(next <= end && next >= file.stream_position()?)?;
        if depth < 3 && &head[4..] == [b"moov", b"trak", b"mdia"][depth] {
            audio |= audio_track(file, next, depth + 1)?;
        } else if depth == 3 && &head[4..] == b"hdlr" && file.stream_position()? + 12 <= next {
            let mut handler = [0; 12];
            file.read_exact(&mut handler)?;
            match &handler[8..] {
                b"soun" => audio = true,
                b"vide" => return Err(invalid()),
                _ => {}
            }
        }
        file.seek(SeekFrom::Start(next))?;
    }
    Ok(audio)
}

fn scan(file: &mut File, progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<(String, u64)> {
    let total = file.metadata()?.len();
    file.rewind()?;
    let mut sha = Sha256::new();
    let mut buf = vec![0; 256 * 1024];
    let mut done = 0;
    loop {
        if !progress(done, total) {
            return Err(ErrorKind::Interrupted.into());
        }
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
        done += n as u64;
    }
    require(done == total)?;
    file.rewind()?;
    Ok((format!("{:x}", sha.finalize()), total))
}

/// 開けない理由は呼び出すたびに調べる。再生の可否は保存しない。
pub fn source(r: &Item) -> Result<File> {
    let id = clip(r).ok_or_else(invalid)?;
    let mut file = original(&open_shelf()?, id)?;
    format(&mut file)?;
    if Some(scan(&mut file, &mut |_, _| true)?.0.as_str()) != hash(r) {
        return Err(Error::other("棚の曲が入れ替わっています"));
    }
    Ok(file)
}

fn existing(p: &Project, digest: &str) -> Option<Id> {
    p.items(Kind::Reference)
        .find(|r| hash(r) == Some(digest))
        .map(|r| r.id)
}

/// 棚の曲をそのまま使う。追加全体を一度で取り消せる。
pub fn take(editor: &mut Editor, id: &str) -> Result<Id> {
    require(editor.active.is_none())?;
    let shelf = open_shelf()?;
    let (info, mark) = shelf.inspect(id).map_err(problem)?;
    let mut file = original(&shelf, id)?;
    format(&mut file)?;
    let (digest, size) = scan(&mut file, &mut |_, _| true)?;
    require(info["size"] == size && info.get("frames").is_none())?;
    if let Some(r) = existing(editor.project(), &digest) {
        return Ok(r);
    }
    let p = editor.project();
    let reference = p.next_id(Kind::Reference);
    let mut mapping = BTreeMap::new();
    let mut ops = vec![];
    let meta = &info["theorenderer"];
    if meta["items"].is_array() {
        let rows: Vec<(Item, Vec<String>)> = serde_json::from_value(meta["items"].clone())?;
        let old = rows
            .iter()
            .find(|(i, _)| i.id.0 == Kind::Reference)
            .ok_or_else(invalid)?
            .0
            .id;
        let mut next = p.next_id(Kind::Note);
        for (mut i, times) in rows {
            let previous = i.id;
            if previous == old {
                require(hash(&i) == Some(digest.as_str()))?;
                i.extra.get_mut(SONG).unwrap()["clip"] = json!(id);
                i.id = reference;
            } else {
                require(i.id.0 == Kind::Note && i.link("reference") == Some(old))?;
                i.values
                    .insert("reference".into(), Value::Ref(Some(reference)));
                i.id = next;
                next.1 = next.1.checked_add(1).ok_or_else(invalid)?;
            }
            for k in times {
                if let Some(Value::Time(t)) = i.values.get_mut(&k) {
                    *t = t.seconds().into();
                }
            }
            mapping.insert(i.id, previous);
            ops.push(Op::Create(i));
        }
    } else {
        require(meta["items"].is_null())?;
        let mut r = Item::new(reference, None)
            .with(
                "name",
                Value::Text(info["title"].as_str().unwrap_or("名前のない資料").into()),
            )
            .with("path", Value::Text(format!("shelf:{id}")));
        r.extra
            .insert(SONG.into(), json!({"clip":id,"hash":digest}));
        ops.push(Op::Create(r));
    }
    let mut preview = Editor::new(p.clone());
    preview.manual(ops.clone()).map_err(Error::other)?;
    let p = preview.project();
    let r = p.item(reference).map_err(Error::other)?;
    let (record, _) = contents(p, r, &members(p, r, &BTreeSet::new()))?;
    bounded(&record)?;
    let binding = Binding(
        (reference, identity(r)),
        Seen {
            clip: id.into(),
            mark: mark.clone(),
            check: prefs(&record)?,
            ids: mapping,
            missing: vec![],
            title: label(r, "name"),
            order: vec![],
            fps: None,
            frames: BTreeMap::new(),
        },
    );
    require(shelf.inspect(id).map_err(problem)?.1 == mark)?;
    editor.manual(ops).map_err(Error::other)?;
    binding.attach(editor.project());
    Ok(reference)
}

/// false で取り消す。公開前に写しそのものの照合値を確かめる。
pub fn import(
    editor: &mut Editor,
    path: &Path,
    progress: impl FnMut(u64, u64) -> bool,
) -> Result<Id> {
    import_with_status(editor, path, None, progress).map(|v| v.0)
}

/// 原本を選び直すときは別の曲を新規追加しない。戻した場合だけ true。
pub fn import_with_status(
    editor: &mut Editor,
    path: &Path,
    missing: Option<Id>,
    mut progress: impl FnMut(u64, u64) -> bool,
) -> Result<(Id, bool)> {
    require(editor.active.is_none())?;
    let mut file = File::open(path)?;
    let ext = format(&mut file)?;
    let (digest, size) = scan(&mut file, &mut progress)?;
    let shelf = open_shelf()?;
    if let Some(r) = missing.or_else(|| existing(editor.project(), &digest)) {
        let item = editor.project().item(r).map_err(Error::other)?;
        if hash(item) != Some(digest.as_str()) {
            return Err(mismatch());
        }
        let id = clip(item).ok_or_else(invalid)?;
        let restored = verify_or_restore(&shelf, id, ext, &digest, size, &mut file, &mut progress)?;
        return Ok((r, restored));
    }
    let id = key(&digest);
    if shelf.info(&id).is_ok() {
        let restored =
            verify_or_restore(&shelf, &id, ext, &digest, size, &mut file, &mut progress)?;
        return Ok((take(editor, &id)?, restored));
    }
    for row in shelf.list().map_err(problem)?.items {
        if row.removed {
            if row.id == id {
                return Err(Error::other("同じ曲が棚で非表示になっています"));
            }
            continue;
        }
        let Ok(info) = shelf.info(&row.id) else {
            continue;
        };
        if info["size"] == size
            && info["ext"] == ext
            && recorded_hash(&info) == Some(digest.as_str())
        {
            let restored = verify_or_restore(
                &shelf,
                &row.id,
                ext,
                &digest,
                size,
                &mut file,
                &mut progress,
            )?;
            return Ok((take(editor, &row.id)?, restored));
        }
        if info["size"] == size
            && info.get("frames").is_none()
            && let Ok(mut other) = original(&shelf, &row.id)
            && scan(&mut other, &mut progress)?.0 == digest
        {
            return Ok((take(editor, &row.id)?, false));
        }
    }
    require(size <= stream::MAX)?;
    let title = path.file_stem().unwrap_or_default().to_string_lossy();
    let mut req = json!({"id":id,"offset":0,"info":{"version":1,"id":id,"title":title,"size":size,"ext":ext,"theorenderer":{"hash":digest}}});
    if matches!(ext, "flac" | "m4a") {
        publish_audio(&mut file, &id, ext, &mut req["info"], &mut progress)?;
        return Ok((take(editor, &id)?, false));
    }
    let tmp = scratch()?;
    let mut buf = vec![0; stream::PART];
    let mut sha = Sha256::new();
    let mut done = 0u64;
    loop {
        if !progress(done, size) {
            return Err(ErrorKind::Interrupted.into());
        }
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        req["offset"] = json!(done);
        stream::chunk(&tmp.0, &req, &buf[..n]).map_err(problem)?;
        sha.update(&buf[..n]);
        done += n as u64;
    }
    require(done == size && format!("{:x}", sha.finalize()) == digest)?;
    stream::finish(&tmp.0, &req).map_err(problem)?;
    match retry(|| shelf.add_with(&tmp.0, &id, &id, None, &mut progress)) {
        Ok(()) => {}
        Err(shelf::Error::Cancelled) => return Err(ErrorKind::Interrupted.into()),
        Err(shelf::Error::Exists(_)) => {
            let mut other = shelf.source(&id).map_err(problem)?;
            require(scan(&mut other, &mut progress)?.0 == digest)?;
        }
        Err(e) => return Err(problem(e)),
    }
    Ok((take(editor, &id)?, false))
}

fn recorded_hash(info: &Json) -> Option<&str> {
    let meta = &info["theorenderer"];
    meta["hash"].as_str().or_else(|| {
        meta["items"].as_array()?.iter().find_map(|row| {
            let song = &row[0][SONG];
            if song["clip"] != info["id"] {
                return None;
            }
            song["hash"].as_str()
        })
    })
}

fn mismatch() -> Error {
    Error::new(
        ErrorKind::InvalidInput,
        "同じ曲か確認できません。記録は残っています。同じ原本を選んでください",
    )
}

fn verify_or_restore(
    shelf: &Shelf,
    id: &str,
    ext: &str,
    digest: &str,
    size: u64,
    input: &mut File,
    progress: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<bool> {
    require(size <= stream::MAX)?;
    let info = shelf.info(id).map_err(problem)?;
    let dest = location()?.join(id).join(format!("original.{ext}"));
    if dest.try_exists()? {
        if scan(&mut original(shelf, id)?, progress)?.0 != digest {
            return Err(mismatch());
        }
        return Ok(false);
    }
    let recorded = recorded_hash(&info);
    if info["ext"] != ext
        || info["size"] != size
        || info.get("frames").is_some()
        || recorded != Some(digest)
    {
        return Err(mismatch());
    }
    let root = location()?;
    let _lock = copy_lock(&root, id)?;
    let tmp = copy_audio(&root, input, id, ext, size, digest, progress)?;
    require(shelf.info(id).map_err(problem)? == info)?;
    // 完成したファイルだけを公開する。別の窓が先に戻した原本は上書きしない。
    fs::hard_link(tmp.0.join(format!("original.{ext}")), dest)?;
    #[cfg(unix)]
    File::open(root.join(id))?.sync_all()?;
    Ok(true)
}

// 共通棚の単一ファイルの一覧・更新はこの二形式も扱えるが、
// stream の原本名の検査にはまだない。固定名以外は組み立てない。
pub fn original(s: &Shelf, id: &str) -> Result<File> {
    let info = s
        .info(id)
        .map_err(|_| Error::other("棚に曲の記録が見つかりません"))?;
    let name = match info["ext"].as_str() {
        Some("flac") => "original.flac",
        Some("m4a") => "original.m4a",
        _ => {
            return s
                .source(id)
                .map_err(|_| Error::other("棚の曲が見つからないか、読み取れません"));
        }
    };
    let path = location()?.join(id).join(name);
    if !path.is_file() {
        return Err(Error::other("棚の曲が見つからないか、読み取れません"));
    }
    shelf::safe(&path).map_err(problem)?;
    let f = File::open(path).map_err(|_| Error::other("棚の曲が見つからないか、読み取れません"))?;
    let metadata = f.metadata()?;
    if info["size"] != metadata.len() {
        return Err(Error::other("棚の曲の大きさが変わっています"));
    }
    Ok(f)
}

fn publish_audio(
    input: &mut File,
    id: &str,
    ext: &str,
    info: &mut Json,
    progress: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<()> {
    let root = location()?;
    fs::create_dir_all(&root)?;
    shelf::safe(&root).map_err(problem)?;
    let _lock = copy_lock(&root, id)?;
    let mut tmp = copy_audio(
        &root,
        input,
        id,
        ext,
        info["size"].as_u64().ok_or_else(invalid)?,
        info["theorenderer"]["hash"].as_str().ok_or_else(invalid)?,
        progress,
    )?;
    info["tool"] = json!(TOOL);
    write(&tmp.0.join("clip.json"), &bounded(info)?)?;
    if let Ok(mut ignore) = File::create_new(root.join(".gitignore")) {
        ignore.write_all(b"*\n")?;
    }
    require(!root.join(id).try_exists()?)?;
    fs::rename(&tmp.0, root.join(id))?;
    tmp.0.clear();
    #[cfg(unix)]
    File::open(root)?.sync_all()?;
    Ok(())
}

// 鍵のファイルは残し、同じ番号の全員が同じファイルをロックする。
fn copy_lock(root: &Path, id: &str) -> Result<File> {
    let path = root.join(format!(".song-{id}.lock"));
    if path.try_exists()? {
        shelf::safe(&path).map_err(problem)?;
    }
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .read(true)
        .open(path)?;
    lock.try_lock().map_err(|e| match e {
        std::fs::TryLockError::WouldBlock => {
            Error::new(ErrorKind::WouldBlock, "ほかの窓がこの曲を追加しています")
        }
        std::fs::TryLockError::Error(e) => e,
    })?;
    Ok(lock)
}

fn copy_audio(
    root: &Path,
    input: &mut File,
    id: &str,
    ext: &str,
    size: u64,
    digest: &str,
    progress: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<Scratch> {
    // この版の専用作業場所だけを鍵の下で再利用する。旧版の .番号.part は触らない。
    let path = root.join(format!(".song-{id}.copy"));
    if path.try_exists()? {
        shelf::safe(&path).map_err(problem)?;
        fs::remove_dir_all(&path)?;
    }
    fs::create_dir(&path)?;
    let tmp = Scratch(path);
    let mut out = File::create_new(tmp.0.join(format!("original.{ext}")))?;
    input.rewind()?;
    let mut buf = vec![0; 256 * 1024];
    let mut sha = Sha256::new();
    let mut done = 0;
    loop {
        if !progress(done, size) {
            return Err(ErrorKind::Interrupted.into());
        }
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        done += n as u64;
        require(done <= size)?;
        sha.update(&buf[..n]);
        out.write_all(&buf[..n])?;
    }
    require(done == size && digest == format!("{:x}", sha.finalize()))?;
    out.sync_all()?;
    Ok(tmp)
}

pub fn hidden(item: &Item) -> bool {
    item.extra.get("theoSongHidden") == Some(&Json::Bool(true))
}

/// 作品の中だけで曲や区間を隠す。棚全体の表示は clips::visibility が扱う。
pub fn set_hidden(editor: &mut Editor, id: Id, hide: bool) -> Result<()> {
    require(editor.active.is_none())?;
    let mut p = editor.project().clone();
    let item = p.item(id).map_err(Error::other)?;
    let reference = if id.0 == Kind::Note {
        item.link("reference").ok_or_else(invalid)?
    } else {
        id
    };
    require(clip(p.item(reference).map_err(Error::other)?).is_some())?;
    if hidden(item) == hide {
        return Ok(());
    }
    let i = p.item_mut(id).map_err(Error::other)?;
    if hide {
        i.extra.insert("theoSongHidden".into(), json!(true));
    } else {
        i.extra.remove("theoSongHidden");
    }
    p.revision = p.revision.checked_add(1).ok_or_else(invalid)?;
    editor.commit(p);
    Ok(())
}

/// 曲の時刻を分数秒で渡す。長さが未取得でも区間を残せる。
pub fn note(
    p: &Project,
    reference: Id,
    start: Time,
    end: Time,
    memo: String,
    category: Option<String>,
) -> Result<Item> {
    require(
        clip(p.item(reference).map_err(Error::other)?).is_some()
            && start.valid()
            && end.valid()
            && start.seconds() >= 0.
            && start.compare(end).is_lt(),
    )?;
    let mut item = Item::new(p.next_id(Kind::Note), None)
        .with("reference", Value::Ref(Some(reference)))
        .with("start", Value::Time(start))
        .with("end", Value::Time(end))
        .with("memo", Value::Text(memo));
    if let Some(value) = category {
        item = item.with("category", Value::Text(value));
    }
    Ok(item)
}
