use super::*;
#[derive(Debug)]
pub struct Difference {
    pub address: Addr,
    pub before: Option<Json>,
    pub after: Option<Json>,
    /// 右側の案からこの変更を採るための操作番号。
    pub operations: Set<u64>,
}
fn snapshot(p: &Project, stage: Id) -> Map<Addr, Json> {
    let mut out = Map::new();
    for (index, layer) in p.layers_in(stage).enumerate() {
        out.insert(layer.uid().at("$order"), json!(index));
    }
    for id in objects(p, stage).into_iter().chain(
        KINDS
            .iter()
            .flat_map(|&k| p.items(k))
            .filter(|i| i.stage.is_none() && i.id.0 != Kind::Stage)
            .map(|i| i.id),
    ) {
        out.insert(id.at("$exists"), json!(true));
        if let Ok(i) = p.item(id) {
            out.insert(id.at("$order"), json!(i.order));
        }
        if let Ok(l) = p.layer(id) {
            out.insert(id.at("$content"), json!(l.content));
            if !l.timed_pixels.is_empty() {
                out.insert(id.at("$tile.timed"), json!(l.timed_pixels));
            }
            for (tile, pixels) in l.tiles() {
                out.insert(
                    id.at(&format!("$tile.{tile}")),
                    json!(digest(pixels.as_flattened())),
                );
            }
        }
        for f in fields_for(id.0) {
            let a = id.at(f.name);
            if let Ok(v) = p.read_value(&a) {
                out.insert(a.clone(), json!(v));
            }
            for k in p.keys(&a) {
                out.insert(id.at(&format!("$key.{}", k.id)), json!(k));
            }
        }
    }
    out
}
fn applies(op: &Op, a: &Addr, base: &Project) -> bool {
    match op {
        Op::Set(x, _) | Op::Clear(x) => x == a,
        Op::Stop(x, _) => {
            x == a
                || base
                    .keys(x)
                    .iter()
                    .any(|k| k.target == a.0 && a.1 == format!("$key.{}", k.id))
        }
        Op::PutKey(k) => k.target == a.0 && a.1 == format!("$key.{}", k.id),
        Op::DropKey(n) => a.1 == format!("$key.{n}"),
        Op::Layer(l, _) => l.uid() == a.0,
        Op::Lines(id, _) => *id == a.0 && a.1 == "$content",
        Op::TimedPixels(id, _) => *id == a.0 && a.1 == "$tile.timed",
        Op::Create(i) | Op::Imported(i, _) => i.id == a.0,
        Op::Remove(id) => *id == a.0,
        Op::Move(id, ..) => *id == a.0 && matches!(a.1.as_str(), "parent" | "$order"),
        Op::PatchTiles(id, tiles) => {
            *id == a.0
                && a.1
                    .strip_prefix("$tile.")
                    .and_then(|s| s.parse::<u64>().ok())
                    .is_some_and(|n| tiles.contains_key(&n))
        }
    }
}
/// None は現在の本編。採用は Editor::accept に右の案と選んだ operations を渡す。
pub fn compare(
    p: &Project,
    stage: Id,
    left: Option<Id>,
    right: Option<Id>,
) -> Checked<Vec<Difference>> {
    if stage.0 != Kind::Stage {
        return Err(INVALID);
    }
    p.item(stage)?;
    let view = |id: Option<Id>| -> Checked<_> {
        if let Some(id) = id {
            let v = p.variant(id)?;
            if v.batch.stage != Some(stage) {
                return Err(MISSING);
            }
            Ok(snapshot(&v.overlay()?, stage))
        } else {
            Ok(snapshot(p, stage))
        }
    };
    let a = view(left)?;
    let b = view(right)?;
    let variant = right.map(|id| p.variant(id)).transpose()?;
    // 間に物が増減して番号だけがずれたレイヤーは、重なり順の変更として数えない。
    let order = |x: &Map<Addr, Json>, y: &Map<Addr, Json>| {
        let mut found: Vec<_> = x
            .iter()
            .filter(|(k, _)| k.0.0 == Kind::Layer && k.1 == "$order" && y.contains_key(*k))
            .map(|(k, v)| (v.as_u64(), k.0))
            .collect();
        found.sort();
        found.into_iter().map(|(_, id)| id).collect::<Vec<_>>()
    };
    let shifted = order(&a, &b) == order(&b, &a);
    let mut rows = vec![];
    for addr in a.keys().chain(b.keys()).collect::<Set<_>>() {
        if a.get(addr) == b.get(addr)
            || shifted
                && addr.0.0 == Kind::Layer
                && addr.1 == "$order"
                && a.contains_key(addr)
                && b.contains_key(addr)
        {
            continue;
        }
        let mut operations = Set::new();
        if let Some(v) = variant {
            for (n, op) in &v.batch.ops {
                if applies(op, addr, &v.base) && !v.history.iter().any(|h| h.items.contains(n)) {
                    operations.insert(*n);
                }
            }
        }
        rows.push(Difference {
            address: addr.clone(),
            before: a.get(addr).cloned(),
            after: b.get(addr).cloned(),
            operations,
        });
    }
    Ok(rows)
}
