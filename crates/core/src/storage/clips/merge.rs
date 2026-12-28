use super::*;

type Rows = BTreeMap<Id, (Item, Vec<String>)>;

fn rows(value: &Json, ids: &BTreeMap<Id, Id>) -> Result<Rows> {
    let list: Vec<(Item, Vec<String>)> = serde_json::from_value(value.clone())?;
    let mut out = Rows::new();
    let map = |id: &mut Id| {
        if let Some(&new) = ids.get(id) {
            *id = new;
        }
    };
    for (mut i, times) in list {
        map(&mut i.id);
        for value in i.values.values_mut() {
            match value {
                Value::Ref(Some(id)) => map(id),
                Value::List(list) => list.iter_mut().for_each(map),
                _ => (),
            }
        }
        require(out.insert(i.id, (i, times)).is_none())?;
    }
    Ok(out)
}

fn combine(base: Option<&Value>, remote: &Value, local: &Value, parts: &mut Json) -> Result<Value> {
    if remote == local || Some(remote) == base {
        return Ok(local.clone());
    }
    if let (Value::Text(a), Value::Text(b)) = (remote, local) {
        // 手で入れた空行は分割しない。前に合わせた文の境界だけを使う。
        let mut texts = vec![a.as_str()];
        if parts["hash"] == digest(a.as_bytes())
            && let Some(lengths) = parts["lengths"].as_array()
        {
            let mut rest = a.as_str();
            let mut saved = vec![];
            for len in lengths {
                let Some(n) = len.as_u64().and_then(|n| usize::try_from(n).ok()) else {
                    break;
                };
                let Some((text, tail)) = rest.split_at_checked(n) else {
                    break;
                };
                let Some(next) = tail.strip_prefix("\n\n") else {
                    break;
                };
                saved.push(text);
                rest = next;
            }
            if saved.len() == lengths.len() {
                saved.push(rest);
                texts = saved;
            }
        }
        if let Some(Value::Text(old)) = base
            && let Some(slot) = texts.iter_mut().find(|part| **part == old.as_str())
        {
            *slot = b;
        } else if !texts.contains(&b.as_str()) {
            texts.push(b);
        }
        let joined = texts.join("\n\n");
        let lengths: Vec<_> = texts[..texts.len() - 1].iter().map(|s| s.len()).collect();
        *parts = json!({"hash": digest(joined.as_bytes()), "lengths": lengths});
        return Ok(Value::Text(joined));
    }
    Err(problem(shelf::Error::Changed(PathBuf::new())))
}

// 作品の番号を棚の番号に戻してから、手元で直した欄だけを最新の記録に移す。
pub(super) fn items(seen: &mut Seen, local: &Json, meta: &mut Json) -> Result<Json> {
    let remote = &meta["items"];
    if remote.is_null() {
        return Ok(local.clone());
    }
    let bytes = fs::read(data()?.join("preferences").join(&seen.check))?;
    require(digest(&bytes) == seen.check)?;
    let previous: Json = serde_json::from_slice(&bytes)?;
    let local_base = rows(&previous, &BTreeMap::new())?;
    let mut out = rows(remote, &BTreeMap::new())?;
    // 初めて区間を残す二作品では、先に保存した側の資料番号が棚の番号になる。
    if let Some((reference, _)) = local_base
        .values()
        .find(|(i, _)| i.id.0 == Kind::Reference && song::clip(i).is_some())
    {
        let (other, _) = out
            .values()
            .find(|(i, _)| i.id.0 == Kind::Reference && song::clip(i) == song::clip(reference))
            .ok_or_else(|| Error::other(BAD))?;
        seen.ids.insert(reference.id, other.id);
    }
    let base = rows(&previous, &seen.ids)?;
    let raw = rows(local, &BTreeMap::new())?;
    let mut used: BTreeSet<_> = out.keys().chain(base.keys()).copied().collect();
    for &id in raw.keys() {
        let key = seen.ids.get(&id).copied().unwrap_or(id);
        if !local_base.contains_key(&id) && used.contains(&key) {
            let mut next = key;
            while used.contains(&next) || raw.contains_key(&next) {
                next.1 = next.1.checked_add(1).ok_or_else(|| Error::other(BAD))?;
            }
            seen.ids.insert(id, next);
            used.insert(next);
        } else {
            used.insert(key);
        }
    }
    let ours = rows(local, &seen.ids)?;
    for (id, old) in &base {
        if !ours.contains_key(id) && out.get(id) == Some(old) {
            out.remove(id);
        }
    }
    for (id, row) in ours {
        let Some(old) = base.get(&id) else {
            out.insert(id, row);
            continue;
        };
        if old == &row {
            continue;
        }
        let Some(current) = out.get_mut(&id) else {
            out.insert(id, row);
            continue;
        };
        if current == old {
            *current = row;
            continue;
        }
        for (key, before) in &old.0.values {
            if !row.0.values.contains_key(key) && current.0.values.get(key) == Some(before) {
                current.0.values.remove(key);
            }
        }
        let hidden = song::hidden(&row.0);
        for (key, value) in row.0.values {
            let before = old.0.values.get(&key);
            if before != Some(&value) {
                let merged = match current.0.values.get(&key) {
                    Some(other) if key == "memo" && id.0 == Kind::Note => {
                        let index = id.1.to_string();
                        require(meta["memoParts"].is_null() || meta["memoParts"].is_object())?;
                        let mut parts = meta["memoParts"][&index].clone();
                        let merged = combine(before, other, &value, &mut parts)?;
                        if !parts.is_null() {
                            meta["memoParts"][index] = parts;
                        }
                        merged
                    }
                    Some(other) => combine(before, other, &value, &mut Json::Null)?,
                    None => value,
                };
                current.0.values.insert(key, merged);
            }
        }
        if row.0.order != old.0.order {
            current.0.order = row.0.order;
        }
        if hidden != song::hidden(&old.0) {
            if hidden {
                current.0.extra.insert("theoSongHidden".into(), json!(true));
            } else {
                current.0.extra.remove("theoSongHidden");
            }
        }
        if row.1 != old.1 {
            current.1 = row.1;
        }
    }
    Ok(json!(out.into_values().collect::<Vec<_>>()))
}
