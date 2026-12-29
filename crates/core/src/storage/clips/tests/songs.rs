use super::*;

const R: Id = Id(Kind::Reference, 1);
const N: Id = Id(Kind::Note, 1);

fn wav(period: u8) -> Vec<u8> {
    // 8 kHz、8 bit、モノラル。試験ごとに周期を変えた自作の矩形波。
    let mut bytes = b"RIFF\x64\x1f\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x40\x1f\0\0".to_vec();
    bytes.extend((0..8000).map(|n| {
        if n / i32::from(period) % 2 == 0 {
            136u8
        } else {
            120
        }
    }));
    bytes
}

fn blank() -> Editor {
    Editor::new(Project::new("絵".into(), 8, 8).unwrap())
}

#[test]
fn existing_picture_and_its_notes_survive_adding_a_song() -> Result<()> {
    let (dir, old) = sample("絵だけの作品")?;
    let work = dir.0.join("work");
    save(&work, &old, Mode::Create, |_| Ok(()))?;
    let mut e = Editor::new(open(&work)?);
    save(&work, e.project(), Mode::Save, |_| Ok(()))?;
    assert_eq!(open(&work)?, old);
    let input = dir.0.join("input.wav");
    fs::write(&input, wav(29))?;
    let r = song::import(&mut e, &input, |_, _| true)?;
    let n = song::note(e.project(), r, 0.25.into(), 0.5.into(), "区間".into(), None)?;
    let id = n.id;
    e.manual(vec![Op::Create(n)]).map_err(Error::other)?;
    save(&work, e.project(), Mode::Save, |_| Ok(()))?;
    let opened = open(&work)?;
    assert_eq!(opened.layers, old.layers);
    assert_eq!(opened.item(R).unwrap(), old.item(R).unwrap());
    assert_eq!(opened.item(N).unwrap(), old.item(N).unwrap());
    assert_eq!(label(opened.item(id).unwrap(), "memo"), "区間");
    let mut other = blank();
    song::take(&mut other, song::clip(opened.item(r).unwrap()).unwrap())?;
    assert_eq!(other.project().item(N).unwrap().link("reference"), Some(R));
    Ok(())
}

fn silence() -> Vec<u8> {
    // 自作の無音16サンプル。STREAMINFO と固定値のフレームを一つずつ書く。
    let mut bytes = b"fLaC\x80\0\0\x22\0\x10\0\x10".to_vec();
    bytes.extend([0; 6]);
    bytes.extend(((8000u64 << 44) | (15 << 36) | 16).to_be_bytes());
    bytes.extend([0; 16]);
    let mut frame = vec![0xffu8, 0xf8, 0x64, 0x08, 0, 15];
    let mut header = 0u8;
    for b in &frame {
        header ^= *b;
        for _ in 0..8 {
            header = (header << 1) ^ if header & 128 != 0 { 7 } else { 0 };
        }
    }
    frame.extend([header, 0, 0, 0]);
    let mut crc = 0u16;
    for b in &frame {
        crc ^= u16::from(*b) << 8;
        for _ in 0..8 {
            crc = (crc << 1) ^ if crc & 0x8000 != 0 { 0x8005 } else { 0 };
        }
    }
    bytes.extend(frame);
    bytes.extend(crc.to_be_bytes());
    bytes
}

#[test]
fn flac_original_round_trips_without_transcoding() -> Result<()> {
    let bytes = silence();
    let dir = scratch()?;
    let path = dir.0.join("input.flac");
    fs::write(&path, &bytes)?;
    let mut e = blank();
    let r = song::import(&mut e, &path, |_, _| true)?;
    fs::remove_file(path)?;
    let id = song::clip(e.project().item(r).unwrap()).unwrap();
    let mut other = blank();
    song::take(&mut other, id)?;
    let mut copy = vec![];
    song::source(other.project().item(R).unwrap())?.read_to_end(&mut copy)?;
    assert_eq!(copy, bytes);
    Ok(())
}

pub(super) fn sample_song(period: u8) -> Result<(Scratch, Project)> {
    let (dir, e) = song_editor(period)?;
    Ok((dir, e.project().clone()))
}

fn song_editor(period: u8) -> Result<(Scratch, Editor)> {
    let dir = scratch()?;
    let path = dir.0.join("input.bin");
    fs::write(&path, wav(period))?;
    let mut e = blank();
    let id = song::import(&mut e, &path, |_, _| true)?;
    assert_eq!(song::import(&mut e, &path, |_, _| true)?, id);
    assert_eq!(e.project().items(Kind::Reference).count(), 1);
    fs::remove_file(path)?;
    let n = song::note(
        e.project(),
        id,
        Time::fraction(1, 8).unwrap(),
        Time::fraction(3, 8).unwrap(),
        "感想欄".into(),
        None,
    )?;
    e.manual(vec![Op::Create(n)]).map_err(Error::other)?;
    Ok((dir, e))
}

#[test]
fn moved_original_keeps_interval_after_fps_change_and_reopen() -> Result<()> {
    let (dir, p) = sample_song(13)?;
    let work = dir.0.join("work");
    let mut e = Editor::new(p);
    e.set_fps(30.0.into()).map_err(Error::other)?;
    save(&work, e.project(), Mode::Create, |_| Ok(()))?;
    inspect(&work, &wav(13))?;
    let opened = open(&work)?;
    assert_eq!(&opened, e.project());
    let mut bytes = vec![];
    song::source(opened.item(R).unwrap())?.read_to_end(&mut bytes)?;
    assert_eq!(bytes, wav(13));
    let n = opened.item(N).unwrap();
    assert_eq!(
        n.values["start"],
        Value::Time(Time::fraction(1, 8).unwrap())
    );
    assert!(!n.values.contains_key("region") && !n.values.contains_key("category"));
    assert_eq!(opened.items(Kind::Asset).count(), 0);
    let clip = song::clip(opened.item(R).unwrap()).unwrap();
    let mut other = blank();
    song::take(&mut other, clip)?;
    assert_eq!(other.project().item(N).unwrap(), n);
    visibility(clip, false)?;
    let away = open(&work)?;
    assert!(song::source(away.item(R).unwrap()).is_err());
    assert_eq!(away.item(N).unwrap(), n);
    save(&work, &away, Mode::Save, |_| Ok(()))?;
    visibility(clip, true)?;
    assert_eq!(open(&work)?.item(N).unwrap(), n);
    Ok(())
}

#[test]
fn undo_interval_edit_move_hide_and_delete() -> Result<()> {
    let (_dir, mut e) = song_editor(17)?;
    let before = e.project().item(N).unwrap().clone();
    e.undo();
    assert!(e.project().item(N).is_err());
    e.redo();
    assert_eq!(e.project().item(N).unwrap(), &before);
    e.manual(vec![
        Op::Set(N.at("end"), Value::Time(0.75.into())),
        Op::Set(N.at("memo"), Value::Text("変更".into())),
    ])
    .map_err(Error::other)?;
    e.manual(vec![Op::Move(N, None, 4)]).map_err(Error::other)?;
    song::set_hidden(&mut e, N, true)?;
    assert!(song::hidden(e.project().item(N).unwrap()));
    e.manual(vec![Op::Remove(N)]).map_err(Error::other)?;
    assert!(e.project().item(N).is_err());
    e.undo();
    assert!(song::hidden(e.project().item(N).unwrap()));
    e.undo();
    assert!(!song::hidden(e.project().item(N).unwrap()));
    assert_eq!(e.project().item(N).unwrap().order, 4);
    e.undo();
    assert_eq!(label(e.project().item(N).unwrap(), "memo"), "変更");
    e.undo();
    assert_eq!(e.project().item(N).unwrap(), &before);
    Ok(())
}

#[test]
fn cancelled_copy_and_false_extension_leave_no_song() -> Result<()> {
    let dir = scratch()?;
    let path = dir.0.join("input.wav");
    let mut e = blank();
    fs::write(&path, b"not a wave file")?;
    assert!(song::import(&mut e, &path, |_, _| true).is_err());
    // MP3 の先頭だけが残り、最初のフレームすら読み切れない。
    fs::write(&path, b"\xff\xfb\x90\x00\0\0\0\0\0\0\0\0")?;
    assert!(song::import(&mut e, &path, |_, _| true).is_err());
    let bytes = wav(19);
    fs::write(&path, &bytes)?;
    let mut scanned = false;
    let error = song::import(&mut e, &path, |done, total| {
        if done == total {
            if scanned {
                return false;
            }
            scanned = true;
        }
        true
    })
    .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Interrupted);
    assert!(open_shelf()?.info(&key(&digest(&bytes))).is_err());
    assert_eq!(e.project().items(Kind::Reference).count(), 0);
    Ok(())
}

#[test]
fn foreign_original_and_unknown_fields_survive_annotation() -> Result<()> {
    let dir = scratch()?;
    let bytes = wav(23);
    let id = key(&digest(b"foreign-song"));
    let info = json!({"id":id,"version":1,"title":"音","ext":"wav","size":bytes.len(),"theorenone":{"unknown":[1,2]},"future":{"a":true}});
    let req = json!({"id":id,"offset":0,"info":info});
    stream::chunk(&dir.0, &req, &bytes).map_err(problem)?;
    stream::finish(&dir.0, &req).map_err(problem)?;
    let shelf = Shelf::open(location()?, "別のツール").map_err(problem)?;
    shelf.add(&dir.0, &id, &id, None).map_err(problem)?;
    let mut e = blank();
    song::take(&mut e, &id)?;
    let n = song::note(
        e.project(),
        R,
        0.25.into(),
        0.5.into(),
        "感想欄".into(),
        Some("光".into()),
    )?;
    e.manual(vec![
        Op::Create(n),
        Op::Set(R.at("name"), Value::Text("作品での題".into())),
    ])
    .map_err(Error::other)?;
    split(e.project())?;
    let saved = shelf.info(&id).map_err(problem)?;
    for k in ["theorenone", "future", "title", "ext", "size"] {
        assert_eq!(saved[k], info[k]);
    }
    let mut original = vec![];
    shelf
        .source(&id)
        .map_err(problem)?
        .read_to_end(&mut original)?;
    assert_eq!(original, bytes);
    let mut reader = blank();
    song::take(&mut reader, &id)?;
    assert_eq!(label(reader.project().item(N).unwrap(), "memo"), "感想欄");
    Ok(())
}

#[test]
fn first_intervals_from_two_projects_stay_with_the_same_song() -> Result<()> {
    let (dir, picture) = sample("別の資料がある作品")?;
    let path = dir.0.join("input.wav");
    fs::write(&path, wav(31))?;
    let mut a = Editor::new(picture);
    let mut b = blank();
    let r = song::import(&mut a, &path, |_, _| true)?;
    let id = song::clip(a.project().item(r).unwrap()).unwrap().to_owned();
    song::take(&mut b, &id)?;
    for (editor, reference, text) in [(&mut a, r, "前"), (&mut b, R, "後")] {
        let n = song::note(
            editor.project(),
            reference,
            0.1.into(),
            0.2.into(),
            text.into(),
            None,
        )?;
        editor.manual(vec![Op::Create(n)]).map_err(Error::other)?;
        split(editor.project())?;
    }
    let mut reader = blank();
    song::take(&mut reader, &id)?;
    let notes: BTreeSet<_> = reader
        .project()
        .items(Kind::Note)
        .map(|n| label(n, "memo"))
        .collect();
    assert_eq!(notes, BTreeSet::from(["前".to_owned(), "後".to_owned()]));
    Ok(())
}

#[test]
fn missing_original_is_reported_and_memo_remains_editable() -> Result<()> {
    let (dir, p) = sample_song(43)?;
    let work = dir.0.join("work");
    save(&work, &p, Mode::Create, |_| Ok(()))?;
    let id = song::clip(p.item(R).unwrap()).unwrap();
    fs::remove_file(location()?.join(id).join("original.wav"))?;
    let mut e = Editor::new(open(&work)?);
    assert!(song::source(e.project().item(R).unwrap()).is_err());
    // 照合記録のない旧い棚では、名前とサイズが同じでも復元しない。
    let meta = location()?.join(id).join("clip.json");
    let saved = fs::read(&meta)?;
    let mut old: Json = serde_json::from_slice(&saved)?;
    old["theorenderer"] = json!({});
    fs::write(&meta, serde_json::to_vec(&old)?)?;
    let path = dir.0.join("input.wav");
    fs::write(&path, wav(43))?;
    assert!(song::import(&mut e, &path, |_, _| true).is_err());
    assert!(!location()?.join(id).join("original.wav").exists());
    fs::write(meta, saved)?;
    e.manual(vec![Op::Set(N.at("memo"), Value::Text("追記".into()))])
        .map_err(Error::other)?;
    save(&work, e.project(), Mode::Save, |_| Ok(()))?;
    assert_eq!(label(open(&work)?.item(N).unwrap(), "memo"), "追記");
    Ok(())
}

#[test]
fn earlier_picture_comes_back_and_the_song_stays() -> Result<()> {
    let dir = scratch()?;
    let work = dir.0.join("work");
    let mut e = blank();
    let writer = crate::storage::Writer::new(work);
    let save = |e: &Editor, mode| writer.submit(e.project(), mode).recv().unwrap();
    save(&e, Mode::Create)?;
    let input = dir.0.join("input.wav");
    fs::write(&input, wav(41))?;
    let r = song::import(&mut e, &input, |_, _| true)?;
    save(&e, Mode::Save)?;
    // 前の形を残した後に、区間と言葉を足し、絵を変える。
    writer
        .keep(e.project(), crate::storage::past::Reason::Saved)
        .recv()
        .unwrap()?;
    let n = song::note(
        e.project(),
        r,
        0.25.into(),
        0.5.into(),
        "雨の前".into(),
        None,
    )?;
    let id = n.id;
    e.manual(vec![Op::Create(n)]).map_err(Error::other)?;
    e.edit(crate::Edit::Opacity(70)).unwrap();
    save(&e, Mode::Save)?;
    writer
        .keep(e.project(), crate::storage::past::Reason::BeforeRestore)
        .recv()
        .unwrap()?;
    let past = writer.past();
    let points = past.list()?;
    let earlier = points
        .iter()
        .filter_map(|p| past.read(&p.id, e.project()).ok())
        .rfind(|p| p.layers[0].opacity == 255 && p.item(r).is_ok())
        .expect("曲を足した後の形");
    assert!(earlier.item(id).is_err());
    assert!(e.restore_past(earlier).unwrap().is_empty());
    assert_eq!(e.project().layers[0].opacity, 255);
    assert_eq!(label(e.project().item(id).unwrap(), "memo"), "雨の前");
    song::source(e.project().item(r).unwrap())?;
    save(&e, Mode::Save)
}

#[test]
fn interrupted_song_can_be_added_without_disturbing_another_copy() -> Result<()> {
    let dir = scratch()?;
    let mut bytes = silence();
    // STREAMINFO の後に空のパディングを追加し、別の試験と番号を分ける。
    bytes[4] = 0;
    bytes.splice(42..42, [0x81, 0, 0, 0]);
    let path = dir.0.join("音.flac");
    fs::write(&path, &bytes)?;
    let root = location()?;
    let id = key(&digest(&bytes));
    let legacy = root.join(format!(".{id}.part"));
    let pending = root.join(format!(".song-{id}.copy"));
    fs::create_dir_all(&legacy)?;
    fs::create_dir(&pending)?;
    for folder in [&legacy, &pending] {
        fs::write(folder.join("original.flac"), b"fLaC")?;
    }
    let lock = File::create_new(root.join(format!(".song-{id}.lock")))?;
    lock.try_lock().map_err(Error::other)?;
    let mut e = blank();
    assert_eq!(
        song::import(&mut e, &path, |_, _| true).unwrap_err().kind(),
        ErrorKind::WouldBlock
    );
    assert_eq!(fs::read(pending.join("original.flac"))?, b"fLaC");
    drop(lock);
    let r = song::import(&mut e, &path, |_, _| true)?;
    assert_eq!(song::clip(e.project().item(r).unwrap()), Some(id.as_str()));
    assert_eq!(fs::read(root.join(id).join("original.flac"))?, bytes);
    assert_eq!(fs::read(legacy.join("original.flac"))?, b"fLaC");
    Ok(())
}

#[test]
fn only_identical_audio_restores_the_original_and_keeps_the_interval() -> Result<()> {
    let (dir, mut e) = song_editor(47)?;
    e.manual(vec![
        Op::Set(R.at("name"), Value::Text("窓の光".into())),
        Op::Set(R.at("order"), Value::Int(8)),
    ])
    .map_err(Error::other)?;
    split(e.project())?;
    let before = e.project().clone();
    let id = song::clip(before.item(R).unwrap()).unwrap();
    let folder = location()?.join(id);
    let info = fs::read(folder.join("clip.json"))?;
    let original = folder.join("original.wav");
    fs::remove_file(&original)?;
    let path = dir.0.join("input.bin");
    fs::write(&path, wav(48))?;
    assert!(song::import_with_status(&mut e, &path, Some(R), |_, _| true).is_err());
    assert!(!original.exists());
    assert_eq!(e.project(), &before);
    assert_eq!(fs::read(folder.join("clip.json"))?, info);
    fs::write(&path, wav(47))?;
    assert_eq!(song::import(&mut e, &path, |_, _| true)?, R);
    assert_eq!(fs::read(original)?, wav(47));
    assert_eq!(fs::read(folder.join("clip.json"))?, info);
    assert_eq!(e.project(), &before);
    let mut reopened = blank();
    song::take(&mut reopened, id)?;
    assert_eq!(reopened.project().item(N).unwrap(), before.item(N).unwrap());
    Ok(())
}
