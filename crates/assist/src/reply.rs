use super::*;
pub const OUTSIDE: &str = "範囲外を除外";
const LIMIT: usize = 128;
const BAD: &str = "変更の種類、項目、値、秒の指定を確認してください。";
const ACTIONS: &[&str] = &[
    "set",
    "add",
    "replace",
    "material",
    "light",
    "effect",
    "key",
    "key_hold",
    "key_linear",
    "wire",
    "connect",
    "text",
    "shape",
    "panel",
    "move",
    "hlsl",
    "expression",
];
pub fn schema() -> Json {
    json!({"type":"object","additionalProperties":false,"required":["edits"],"properties":{"edits":{"type":"array","maxItems":LIMIT,"items":{"type":"object","additionalProperties":false,"required":["op","target","field","value","seconds"],"properties":{
 "op":{"description":"key はキーの値、key_hold は保持、key_linear は直線。いずれも秒と値を指定。connect は配線の追加。target と field が入力先、value は[出力元の印,項目]。panel は画面の部品の panel_ 項目。add の field は bar 棒ゲージ、ring 円ゲージ、number 数字、frame 枠、row 横に並ぶ枠、Raster 空のレイヤー、Vector ベクター、Folder フォルダ。move は重なり順。field は above（上）か below（下）、value は同じフォルダのレイヤーの印。","type":"string","enum":ACTIONS},"target":{"type":"string"},"field":{"type":"string"},
 "value":{"description":"追加時は項目辞書をJSON文字列にする。それ以外は値そのもの。","anyOf":[{"type":"string"},{"type":"number"},{"type":"boolean"},{"type":"null"},{"type":"array","items":{"anyOf":[{"type":"string"},{"type":"number"},{"type":"array","items":{"type":"number"}}]}}]},
 "seconds":{"type":["number","null"]}}}}}})
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    edits: Vec<Json>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    op: String,
    target: String,
    field: String,
    value: Json,
    seconds: Json,
}
pub struct Reply(Vec<Json>);
impl Reply {
    pub fn into_edits(self) -> Vec<Json> {
        self.0
    }
}
pub type Proposal = (Item, Batch, Grant);
/// 囲みでは書きかけの返事や説明文から一部分だけを拾わない。
pub fn parse_contours(text: &str) -> Checked<Reply> {
    if text.len() > 131_072 {
        return Err(BAD);
    }
    let e: Envelope = serde_json::from_str(text).map_err(|_| BAD)?;
    if e.edits.is_empty() || e.edits.len() > LIMIT {
        return Err(BAD);
    }
    Ok(Reply(e.edits))
}
pub fn parse(text: &str) -> Checked<Reply> {
    if text.len() > 2_000_000 {
        return Err(BAD);
    }
    let read = |s: &str| serde_json::from_str::<Envelope>(s.trim()).ok();
    let e = read(text)
        .or_else(|| {
            text.split("```")
                .skip(1)
                .step_by(2)
                .find_map(|s| read(s.strip_prefix("json").unwrap_or(s)))
        })
        .ok_or(BAD)?;
    if e.edits.is_empty() || e.edits.len() > LIMIT {
        return Err(BAD);
    }
    Ok(Reply(e.edits))
}
/// 書きかけの返事から、書き終わった変更だけを取り出して閉じる。一つも無ければ None。
pub fn arrived(text: &str) -> Option<(usize, String)> {
    let (_, rest) = text.split_once("\"edits\"")?;
    let rest = rest.trim_start().strip_prefix(':')?;
    let mut rest = rest.trim_start().strip_prefix('[')?;
    let mut edits = Vec::new();
    loop {
        let mut next = serde_json::Deserializer::from_str(rest).into_iter::<Json>();
        let Some(Ok(edit @ Json::Object(_))) = next.next() else {
            break;
        };
        edits.push(edit);
        rest = rest[next.byte_offset()..].trim_start();
        let Some(after) = rest.strip_prefix(',') else {
            break;
        };
        rest = after;
    }
    (!edits.is_empty()).then(|| (edits.len(), json!({ "edits": edits }).to_string()))
}
#[derive(Debug)]
pub struct ReviewOnly {
    pub index: usize,
    pub target: Id,
    pub language: String,
    pub code: String,
}
#[derive(Debug)]
pub struct Conflict {
    pub index: usize,
    pub address: Addr,
    pub before: Option<Value>,
    pub current: Option<Value>,
    pub proposed: Value,
    pub time: Option<Time>,
}
#[derive(Clone, Copy)]
pub enum Choice {
    Mine,
    Theirs,
}
#[derive(Default)]
pub struct Report {
    pub usable: Vec<usize>,
    pub rejected: Vec<(usize, &'static str)>,
    pub review: Vec<ReviewOnly>,
    pub conflicts: Vec<Conflict>,
    pub variant: Option<Id>,
}
fn key(p: &Project, a: &Addr, t: Time) -> Option<Key> {
    p.keys(a)
        .iter()
        .find(|k| k.time.compare(t).is_eq())
        .cloned()
}
fn decode<T: serde::de::DeserializeOwned>(j: &Json) -> Checked<T> {
    serde_json::from_value(j.clone()).map_err(|_| BAD)
}
/// 足す図形の書き方をそろえる。頂点があれば、アプリの多角形と同じ、点を直せる面にする。
fn shape((w, h): (u32, u32), fields: &mut Map<String, Json>) -> Checked<Option<Line>> {
    if fields.contains_key("gradient_start") {
        // 始点と終点がキャンバスの位置を決めている。重ねてずらさない。
        fields.retain(|k, _| !k.starts_with("position."));
        return Ok(None);
    }
    let Some(points) = fields.remove("points") else {
        match fields.get("shape").and_then(Json::as_str) {
            None | Some("rectangle" | "circle") => {}
            Some("ellipse") => {
                fields.insert("shape".into(), json!("circle"));
            }
            _ => return Err(BAD),
        }
        return Ok(None);
    };
    let points: Vec<[f64; 2]> = decode(&points)?;
    let (w, h) = (f64::from(w), f64::from(h));
    if !(3..=256).contains(&points.len())
        || points
            .iter()
            .any(|[x, y]| !(-w..=2. * w).contains(x) || !(-h..=2. * h).contains(y))
    {
        return Err(BAD);
    }
    let color = match fields.remove("color") {
        Some(c) => c
            .as_str()
            .and_then(color)
            .and_then(|c| hex(&c))
            .and_then(|text| {
                u32::from_str_radix(text.get(1..7)?, 16)
                    .ok()
                    .zip(color(&text))
            })
            .map(|(rgb, c)| {
                let [_, r, g, b] = rgb.to_be_bytes();
                [r, g, b, (c[3] * 255.).round() as u8]
            })
            .ok_or(BAD)?,
        None => [255; 4],
    };
    // 頂点が場所と大きさを決めている。
    fields.retain(|k, _| {
        !k.starts_with("position.")
            && !matches!(
                k.as_str(),
                "shape" | "width" | "height" | "radius" | "stroke" | "outline"
            )
    });
    Ok(Some(Line {
        style: Default::default(),
        id: 1,
        points: points
            .into_iter()
            .map(|xy| theo_core::drawing::point(xy, 0.5))
            .collect(),
        closed: true,
        fill: Some(color),
        ink: Ink {
            version: 1,
            tip: "round".into(),
            image: None,
            color,
            spacing: 1.,
            pressure: vec![],
            scatter: 0.,
            mix: 0.,
            seed: 0,
        },
    }))
}
impl Request {
    /// 接続先には依頼文や画像を作らず、画面で許した ID だけを印にする。
    pub fn external(p: &Project, stage: Id, allowed: impl Fn(Id) -> bool) -> Checked<Self> {
        let mut draft = Draft::new(
            p,
            stage,
            &Set::new(),
            Grant {
                origin: Origin::Ai,
                direct: false,
                ..Grant::manual()
            },
            String::new(),
        )?;
        draft.included.retain(|&id| allowed(id));
        draft
            .grant
            .scope
            .as_mut()
            .ok_or(INVALID)?
            .retain(|id| draft.included.contains(id));
        let marks = draft
            .included
            .into_iter()
            .map(|id| (format!("{:?}:{}", id.0, id.1), id))
            .collect();
        Ok(Self {
            limits: None,
            base: draft.base,
            stage,
            grant: draft.grant,
            marks,
            excluded_fields: Set::new(),
            prompt: String::new(),
            images: vec![],
        })
    }
    fn mark(&self, j: &Json) -> Checked<Id> {
        self.marks
            .get(j.as_str().ok_or(BAD)?)
            .copied()
            .ok_or(MISSING)
    }
    fn value(&self, a: &Addr, j: &Json) -> Checked<Value> {
        let f = lookup(a)?;
        if self.excluded_fields.contains(a)
            || matches!(
                f.name,
                "fixed" | "source" | "out" | "panel_kind" | "panel_part"
            )
        {
            return Err(LOCKED);
        }
        let v = match f.ty {
            Type::Ref(_) => Value::Ref(if j.is_null() {
                None
            } else {
                Some(self.mark(j)?)
            }),
            Type::Address if j.as_array().is_some_and(|x| x.len() == 2) => {
                let target = self.mark(&j[0])?.at(j[1].as_str().ok_or(BAD)?);
                if self.excluded_fields.contains(&target) {
                    return Err(LOCKED);
                }
                Value::Address(target)
            }
            Type::Time => Value::Time(Time::from(j.as_f64().ok_or(BAD)?)),
            Type::Choice(_) => Value::Choice(decode(j)?),
            Type::Address => return Err(BAD),
            Type::Color if j.is_string() => Value::Color(color(j.as_str().ok_or(BAD)?).ok_or(BAD)?),
            _ if supported(&f.ty) => decode(&json!({(format!("{:?}",f.ty)):j}))?,
            _ => return Err(BAD),
        };
        f.check(&v)?;
        Ok(v)
    }
    fn add(&self, p: &Project, e: &Edit, children: &mut Vec<Layer>) -> Checked<(Id, Op)> {
        let panel = layout::PARTS.into_iter().find(|(kind, _)| *kind == e.field);
        let k = match e.field.as_str() {
            _ if panel.is_some() => Kind::Layer,
            "Object" => Kind::Object,
            "Light" => Kind::Light,
            "Material" => Kind::Material,
            "Binding" => Kind::Binding,
            "Effect" => Kind::Effect,
            "EffectUse" => Kind::EffectUse,
            "Wire" => Kind::Wire,
            "Text" | "Shape" | "Raster" | "Vector" | "Folder" => Kind::Layer,
            _ => return Err(BAD),
        };
        let id = p.next_id(k);
        let mut fields: Map<String, Json> =
            serde_json::from_str(e.value.as_str().ok_or(BAD)?).map_err(|_| BAD)?;
        let place = self.place(p, k, &mut fields)?;
        let area = if e.field == "Shape" {
            shape(p.stage_size(self.stage), &mut fields)?
        } else {
            None
        };
        let mut item = Item::new(id, Some(self.stage));
        for (name, j) in fields {
            if j.as_str().is_some_and(contains_local_path) {
                return Err(BAD);
            }
            let mut v = self.value(&id.at(&name), &j)?;
            if j.is_string() && (e.field == "Text" || panel.is_some()) {
                v = theo_core::fields::seen(v);
            }
            item.values.insert(name, v);
        }
        if e.field == "Text" {
            item.values
                .entry("align".into())
                .or_insert_with(|| Value::Text("中央".into()));
        }
        if k == Kind::Layer {
            let (content, label) = match e.field.as_str() {
                "Text" => (Content::Text, "文字"),
                "Raster" => (Content::Raster, "レイヤー"),
                "Vector" => (Content::Vector(Vec::new()), "ベクター"),
                "Folder" => (Content::Folder, "フォルダ"),
                _ => (
                    area.map_or(Content::Shape, |line| Content::Vector(vec![line])),
                    "図形",
                ),
            };
            let l = if let Some((kind, name)) = panel {
                if kind == "row" && id.1 > u64::MAX - 5 {
                    return Err(INVALID);
                }
                *children = layout::panel_layers(p, self.stage, kind, name, || "");
                children.remove(0)
            } else {
                Layer::screen(id.1, self.stage, label.into(), content)
            };
            if item
                .values
                .keys()
                .any(|name| name.starts_with("panel_") && !l.values.contains_key(name))
            {
                return Err(BAD);
            }
            if (e.field != "Text" && item.values.contains_key("text"))
                || (l.content != Content::Shape && item.values.contains_key("shape"))
            {
                return Err(BAD);
            }
            // Let core assign built-in layer fields on a private copy. The final
            // single Layer operation still passes through the AI grant below.
            let mut scratch = Editor::new(p.clone());
            let mut ops = vec![Op::Layer(Box::new(l), p.layers().len())];
            ops.extend(
                item.values
                    .into_iter()
                    .map(|(name, v)| Op::Set(id.at(&name), v)),
            );
            scratch.manual(ops)?;
            let mut l = scratch.project().layer(id)?.clone();
            let (at, parent) = place.unwrap_or((p.layers().len(), l.parent));
            l.parent = parent;
            return Ok((id, Op::Layer(Box::new(l), at)));
        }
        Ok((id, Op::Create(item)))
    }
    /// 足すレイヤーを入れる所。背景のような物は、前からある絵の下へ入れる。
    fn place(
        &self,
        p: &Project,
        kind: Kind,
        fields: &mut Map<String, Json>,
    ) -> Checked<Option<(usize, Option<Id>)>> {
        let (below, above) = (fields.remove("below"), fields.remove("above"));
        let (mark, up) = match (&below, &above) {
            (None, None) => return Ok(None),
            (Some(mark), None) => (mark, 0),
            (None, Some(mark)) => (mark, 1),
            _ => return Err(BAD),
        };
        let id = self.mark(mark)?;
        if kind != Kind::Layer || id.0 != Kind::Layer {
            return Err(BAD);
        }
        let next = p.layer(id)?;
        if next.stage != self.stage {
            return Err(MISSING);
        }
        let at = p
            .layers()
            .iter()
            .position(|l| l.uid() == id)
            .ok_or(MISSING)?
            + up;
        // 既存の切り抜きの元を、追加したレイヤーに変えない。
        if p.layers()[at..]
            .iter()
            .find(|l| l.stage == next.stage && l.parent == next.parent)
            .is_some_and(|l| l.clip)
        {
            return Err(OUTSIDE);
        }
        Ok(Some((at, next.parent)))
    }
    pub fn propose(
        &self,
        editor: &mut Editor,
        reply: &Reply,
        choices: &Map<usize, Choice>,
    ) -> Checked<Report> {
        let (report, plan) = self.plan(editor.project(), reply, choices, None)?;
        if let Some((meta, batch, grant)) = plan {
            editor.propose(meta, batch, &grant)?;
        }
        Ok(report)
    }
    /// 効果の追加だけの手順にも、依頼時の範囲と固定を適用する。
    pub fn plan_step(
        &self,
        current: &Project,
        edits: Vec<Json>,
        effect: Option<Id>,
    ) -> Checked<Proposal> {
        // 囲んだ所や時間だけを頼まれた時は、手順をまとめて掛けない。
        if self
            .limits
            .as_ref()
            .is_some_and(|l| l.area.is_some() || l.times.is_some())
            || current.selected_stage() != self.stage
            || edits.len() > LIMIT
        {
            return Err(OUTSIDE);
        }
        if let Some(owner) = effect
            && (!matches!(owner.0, Kind::Layer | Kind::Object)
                || current.project_id != self.base.project_id
                || !self
                    .grant
                    .scope
                    .as_ref()
                    .is_some_and(|s| s.contains(&owner))
                || self.grant.fixed.contains(&owner)
                || current.fixed().contains(&owner)
                || current.stage_of(owner)? != self.base.stage_of(owner)?)
        {
            return Err(OUTSIDE);
        }
        let mut anchor = None;
        let mut added = false;
        for edit in &edits {
            match (edit["op"].as_str(), edit["field"].as_str()) {
                (Some("set"), _) => {}
                (Some("add"), Some("Text" | "Shape")) if !added => {
                    added = true;
                    let chosen = edit["value"]
                        .as_str()
                        .and_then(|v| serde_json::from_str::<Json>(v).ok())
                        .is_some_and(|v| v.get("below").or(v.get("above")).is_some());
                    if chosen {
                        continue;
                    }
                    let id = self.mark(&edit["target"])?;
                    if id == self.stage {
                        continue;
                    }
                    let layer = current.layer(id)?;
                    let at = current
                        .layers()
                        .iter()
                        .position(|l| l.uid() == id)
                        .ok_or(MISSING)?
                        + 1;
                    // 既存の切り抜きの元を、追加したレイヤーに変えない。
                    if current.layers()[at..]
                        .iter()
                        .find(|l| l.stage == layer.stage && l.parent == layer.parent)
                        .is_some_and(|l| l.clip)
                    {
                        return Err(OUTSIDE);
                    }
                    anchor = Some((at, layer.parent));
                }
                _ => return Err(BAD),
            }
        }
        let (mut meta, mut batch, grant) = if edits.is_empty() {
            effect.ok_or(BAD)?;
            (
                Item::new(current.next_id(Kind::Variant), Some(self.stage)),
                current.batch(Origin::Ai, vec![]),
                self.grant.clone(),
            )
        } else {
            self.plan_external(current, &Reply(edits), "", true)?
                .1
                .ok_or(BAD)?
        };
        if let Some((at, parent)) = anchor {
            for (_, op) in &mut batch.ops {
                if let Op::Layer(layer, index) = op {
                    layer.parent = parent;
                    *index = at;
                }
            }
        }
        meta.values.remove("name");
        batch.extra.insert("recipeStep".into(), Json::Bool(true));
        Ok((meta, batch, grant))
    }
    pub fn plan_external(
        &self,
        current: &Project,
        reply: &Reply,
        name: &str,
        whole: bool,
    ) -> Checked<(Report, Option<Proposal>)> {
        if contains_local_path(name) {
            return Err(BAD);
        }
        self.plan(current, reply, &Map::new(), Some((name, whole)))
    }
    fn plan(
        &self,
        current: &Project,
        reply: &Reply,
        choices: &Map<usize, Choice>,
        external: Option<(&str, bool)>,
    ) -> Checked<(Report, Option<Proposal>)> {
        if current.project_id != self.base.project_id {
            return Err(MISSING);
        }
        current.item(self.stage)?;
        let mut grant = self.grant.clone();
        grant.fixed.extend(current.fixed());
        let mut meta = Item::new(current.next_id(Kind::Variant), Some(self.stage));
        if let Some((name, _)) = external {
            meta = meta.with("name", Value::Text(format!("外部の案　{name}")));
        }
        let mut report = Report::default();
        let mut preview = current.clone();
        let mut batch = current.batch(Origin::Ai, vec![]);
        for (index, j) in reply.0.iter().enumerate() {
            let result = (|| -> Checked<()> {
                if j.get("seconds").is_none() || j.get("value").is_none() {
                    return Err(BAD);
                }
                let mut e: Edit = decode(j)?;
                if e.op == "connect" {
                    e.value =
                        Json::String(json!({"from":e.value,"to":[e.target,e.field]}).to_string());
                    e.op = "add".into();
                    e.field = "Wire".into();
                }
                if let Some((_, whole)) = external {
                    if matches!(e.op.as_str(), "delete" | "remove" | "clear" | "drop_key") {
                        return Err("外部の案では削除できません。");
                    }
                    if e.op == "add" && !whole {
                        return Err("選んだ物だけのときは追加できません。");
                    }
                    if matches!(e.op.as_str(), "expression" | "hlsl")
                        || matches!(e.field.as_str(), "source" | "path")
                        || e.value.as_str().is_some_and(contains_local_path)
                    {
                        return Err("ファイルや式は指定できません。");
                    }
                }
                let id = *self.marks.get(&e.target).ok_or(if self.limits.is_some() {
                    OUTSIDE
                } else if external.is_some() {
                    "許した範囲の外です。"
                } else {
                    MISSING
                })?;
                if self.limits.as_ref().is_some_and(|l| l.area.is_some())
                    && !grant.scope.as_ref().is_some_and(|s| s.contains(&id))
                {
                    return Err(OUTSIDE);
                }
                if !grant.scope.as_ref().is_some_and(|s| s.contains(&id))
                    || grant.fixed.contains(&id)
                {
                    return Err(LOCKED);
                }
                if current.stage_of(id)? != self.base.stage_of(id)? {
                    return Err(MISSING);
                }
                let is_key = matches!(e.op.as_str(), "key" | "key_hold" | "key_linear");
                if !ACTIONS.contains(&e.op.as_str()) || (!is_key && !e.seconds.is_null()) {
                    return Err(BAD);
                }
                let area = self.limits.as_ref().and_then(|l| l.area.as_ref());
                if let Some(limits) = &self.limits
                    && (e.op == "add" && external.is_none()
                        || area.is_some() && (e.op != "set" || e.field != "pixels")
                        || area.is_none()
                            && limits.times.is_some_and(|[a, b]| {
                                !is_key || !e.seconds.as_f64().is_some_and(|t| t >= a && t < b)
                            }))
                {
                    return Err(OUTSIDE);
                }
                if matches!(e.op.as_str(), "hlsl" | "expression") || e.field == "source" {
                    report.review.push(ReviewOnly {
                        index,
                        target: id,
                        language: e.op,
                        code: decode(&e.value)?,
                    });
                    return Ok(());
                }
                let mut candidate = grant.clone();
                let mut clipped = false;
                let mut children = Vec::new();
                let op = if let Some(area) = area {
                    let layer = preview.layer(id)?;
                    let times = self.limits.as_ref().and_then(|l| l.times);
                    if !can_paint(&preview, id, times)
                        || self.base.layer(id)?.timed_pixels != current.layer(id)?.timed_pixels
                        || area.size() != preview.size()
                        || self.base.size() != preview.size()
                        || self.excluded_fields.contains(&id.at("pixels"))
                    {
                        return Err(OUTSIDE);
                    }
                    let mut pixels = Vec::new();
                    let mut tiles = Tiles::new();
                    for row in e.value.as_array().ok_or(BAD)? {
                        let (x, y, r, g, b, a): (u32, u32, u8, u8, u8, u8) = decode(row)?;
                        if area.at(x, y) == 0 {
                            clipped = true;
                            continue;
                        }
                        if self.base.layer(id)?.pixel(x, y) != current.layer(id)?.pixel(x, y) {
                            return Err("待つ間に変わった画素");
                        }
                        if times.is_some() {
                            pixels.push((x, y, [r, g, b, a]));
                            continue;
                        }
                        let key = (u64::from(y / SIDE) << 32) | u64::from(x / SIDE);
                        let tile = tiles.entry(key).or_insert_with(|| {
                            layer
                                .tiles()
                                .get(&key)
                                .cloned()
                                .unwrap_or_else(|| vec![[0; 4]; (SIDE * SIDE) as usize].into())
                        });
                        std::sync::Arc::make_mut(tile)[((y % SIDE) * SIDE + x % SIDE) as usize] =
                            [r, g, b, a];
                    }
                    if let Some(times) = times {
                        if pixels.is_empty() {
                            return Err(OUTSIDE);
                        }
                        Op::TimedPixels(id, TimedPixels { times, pixels })
                    } else {
                        if tiles.is_empty() {
                            return Err(OUTSIDE);
                        }
                        Op::PatchTiles(id, tiles)
                    }
                } else if e.op == "move" {
                    let anchor = self.mark(&e.value)?;
                    if anchor == id || !matches!(e.field.as_str(), "above" | "below") {
                        return Err(BAD);
                    }
                    let parent = current.layer(id)?.parent;
                    let layers = preview.layers();
                    let index = |uid| layers.iter().position(|l| l.uid() == uid).ok_or(MISSING);
                    let from = index(id)?;
                    let at = index(anchor)?;
                    let scope = grant.scope.as_ref().ok_or(LOCKED)?;
                    let last = from.max(at);
                    let clipped_above = layers[last + 1..]
                        .iter()
                        .find(|l| l.stage == self.stage && l.parent == parent)
                        .filter(|l| l.clip);
                    for l in layers[from.min(at)..=last].iter().chain(clipped_above) {
                        if l.stage != self.stage
                            || l.parent != parent
                            || !scope.contains(&l.uid())
                            || grant.fixed.contains(&l.uid())
                        {
                            return Err(LOCKED);
                        }
                    }
                    if current.layers().iter().map(Layer::uid).ne(self
                        .base
                        .layers()
                        .iter()
                        .map(Layer::uid))
                    {
                        return Err("待つ間にレイヤーの重なり順が変わりました。");
                    }
                    let to = at - usize::from(from < at) + usize::from(e.field == "above");
                    if to == from {
                        return Err("すでにこの重なり順です。");
                    }
                    Op::Move(id, parent, to as i64)
                } else if e.op == "add" {
                    let (new, op) = self.add(&preview, &e, &mut children)?;
                    candidate.scope.as_mut().ok_or(LOCKED)?.insert(new);
                    op
                } else {
                    let a = id.at(&e.field);
                    if (e.op == "panel" || e.field.starts_with("panel_"))
                        && !current.layer(id)?.values.contains_key(&e.field)
                    {
                        return Err("この画面の部品にはその項目がありません。");
                    }
                    let valid = match e.op.as_str() {
                        "panel" => e.field.starts_with("panel_"),
                        "replace" => id.0 == Kind::Object && e.field == "shape",
                        "material" => matches!(id.0, Kind::Binding | Kind::Material),
                        "light" => id.0 == Kind::Light,
                        "effect" => matches!(id.0, Kind::Effect | Kind::EffectUse),
                        "wire" => id.0 == Kind::Wire,
                        "text" => matches!(current.layer(id)?.content, Content::Text),
                        "shape" => matches!(current.layer(id)?.content, Content::Shape),
                        "set" => true,
                        _ if is_key => lookup(&a)?.key,
                        _ => false,
                    };
                    if !valid {
                        return Err(BAD);
                    }
                    let mut v = self.value(&a, &e.value)?;
                    if e.value.is_string() {
                        v = current.kept_color(&a, v);
                    }
                    if id.0 == Kind::Layer
                        && matches!(e.field.as_str(), "text" | "shape")
                        && !matches!(
                            (&current.layer(id)?.content, e.field.as_str()),
                            (Content::Text, "text") | (Content::Shape, "shape")
                        )
                    {
                        return Err(BAD);
                    }
                    let time = if is_key {
                        Some(Time::from(
                            e.seconds.as_f64().filter(|s| *s >= 0.).ok_or(BAD)?,
                        ))
                    } else {
                        None
                    };
                    let read = |p: &Project| match time {
                        Some(t) => key(p, &a, t).map(|k| k.value),
                        None => p.read_value(&a).ok(),
                    };
                    let before = read(&self.base);
                    let now = read(current);
                    let changed = match time {
                        Some(t) => key(&self.base, &a, t) != key(current, &a, t),
                        None => before != now,
                    };
                    if changed && (time.is_some() || now.as_ref() != Some(&v)) {
                        match choices.get(&index) {
                            Some(Choice::Mine) => return Ok(()),
                            Some(Choice::Theirs) => {}
                            None => {
                                report.conflicts.push(Conflict {
                                    index,
                                    address: a,
                                    before,
                                    current: now,
                                    proposed: v,
                                    time,
                                });
                                return Ok(());
                            }
                        }
                    }
                    if let Some(t) = time {
                        let mut k = key(&preview, &a, t).unwrap_or_else(|| {
                            Key::new(preview.next_id(Kind::Key).1, a.clone(), t, v.clone())
                        });
                        if let Some(times) = self.limits.as_ref().and_then(|l| l.times) {
                            if current.keys(&a).iter().any(|key| key.accent.is_some())
                                || current.motion_factor(id, "motion.speed") != 1.
                                || k.active_range
                                    .as_ref()
                                    .is_some_and(|(range, _)| *range != times)
                            {
                                return Err(OUTSIDE);
                            }
                            k.active_range.get_or_insert_with(|| {
                                (times, key(current, &a, t).map(|old| Box::new(old.value)))
                            });
                        }
                        k.curve = match e.op.as_str() {
                            "key_hold" => Curve::Hold,
                            "key_linear" => Curve::Linear,
                            _ => k.curve,
                        };
                        k.value = v;
                        k.manual = false;
                        Op::PutKey(k)
                    } else {
                        Op::Set(a, v)
                    }
                };
                let mut trial = batch.clone();
                trial.ops.push((index as u64 + 1, op));
                // 一つの依頼から生じた子の番号は、ほかの依頼の番号と重ねない。
                let mut extra = Vec::new();
                for (n, child) in children.into_iter().enumerate() {
                    let number = LIMIT + trial.ops.len();
                    candidate.scope.as_mut().ok_or(LOCKED)?.insert(child.uid());
                    trial.ops.push((
                        number as u64 + 1,
                        Op::Layer(Box::new(child), preview.layers().len() + 1 + n),
                    ));
                    extra.push(number);
                }
                let mut test = Editor::new(current.clone());
                test.propose(meta.clone(), trial.clone(), &candidate)?;
                let variant = test.project().variant(meta.id)?;
                // Core can redirect a shared edit to a local assignment. Never silently
                // bypass that assignment's omissions or conflict check.
                if let (Some((_, Op::Set(requested, _))), Some((_, Op::Set(actual, _)))) =
                    (trial.ops.last(), variant.batch.ops.last())
                    && requested != actual
                {
                    return Err(LOCKED);
                }
                preview = variant.overlay()?;
                grant = candidate;
                batch = trial;
                if clipped {
                    report.rejected.push((index, OUTSIDE));
                }
                report.usable.push(index);
                report.usable.extend(extra);
                Ok(())
            })();
            if let Err(reason) = result {
                report.rejected.push((index, reason))
            }
        }
        if external.is_some() && (!report.rejected.is_empty() || !report.review.is_empty()) {
            return Ok((report, None));
        }
        if report.conflicts.is_empty() && !batch.ops.is_empty() {
            if report.rejected.iter().any(|(_, reason)| *reason == OUTSIDE) {
                meta.extra.insert("outsideOmitted".into(), Json::Bool(true));
            }
            report.variant = Some(meta.id);
            return Ok((report, Some((meta, batch, grant))));
        }
        Ok((report, None))
    }
}
