use super::*;
const PAGE: usize = 32;
pub(super) fn operations() -> Vec<Operation> {
    let op = |name: &str, description: &str, input| Operation {
        name: name.into(),
        description: description.into(),
        input,
        kind: bridge::Kind::Read,
        undoable: false,
        destructive: false,
        timeout: None,
    };
    let id = json!({"type":"string","description":"種類付きID（Layer:1 など）"});
    let address = json!({"type":"array","items":{"type":"string"},"minItems":2,"maxItems":2});
    let mut schema = theo_assist::schema();
    schema["properties"]["name"] = json!({"type":"string","minLength":1,"maxLength":80});
    schema["required"] = json!(["name", "edits"]);
    let mut create = op(
        "create_variant",
        "先に inspect_selection と read_fields を呼び、base と新しい request を添えます。name は案名。edits の target は種類付きID。value は型名を外した数値、真偽、文字列、配列、参照はID、端子は[ID,項目]。色は画面で見える色を #RRGGBB か #RRGGBBAA で書く。read_fields が返す色の配列は、明るさに比例した値。足すレイヤーは一番手前に入り、辞書の below か above に種類付きIDを書くと、そのレイヤーの下か上に入る。position は、キャンバスの左上から右と下へ測る。Shape は中心の位置。Text は、足すと中央揃えになり、position.x が文字の真ん中、position.y が一行目の上端。align に \"先頭\" か \"末尾\" を書くと、position.x が左端か右端になる。大きさは inspect_selection の canvas。足す Shape の shape は \"rectangle\" か \"circle\"(width と height で楕円になる)。山や屋根のような形は points に頂点を[[x,y],…]で並べ、color で塗る。空や光のぼかしは gradient_start と gradient_end に[x,y]、gradient_on0、gradient_color0、gradient_pos0(0〜100)、gradient_on1…で二色以上を置く。gradient_circle が true なら始点が中心、終点までが半径。points と gradient はどちらもキャンバスの位置で、キャンバス全体に描くので、position、width、height は付けない。透ける端の色は #RRGGBB00。キーだけ seconds に秒、ほかは null。追加と新しい配線はキャンバス全体を許可したときだけ。選択時の材質は Binding を指定。削除、ファイル、式は禁止。現在の作品には反映せず確認待ちにします。",
        schema,
    );
    create.kind = bridge::Kind::Change;
    create.undoable = true;
    vec![
        create,
        op(
            "render_preview",
            "絵を一枚、PNGで見ます。準備中なら ticket だけで再照会します。",
            json!({"type":"object","properties":{"base":{"type":"string"},"stage":id,"time":{"type":"number","minimum":0},"long_edge":{"type":"integer","minimum":1,"maximum":1024},"ticket":{"type":"string"}},"additionalProperties":false}),
        ),
        op(
            "compare_variants",
            "今の絵と案の変更、依存、衝突を調べます。",
            json!({"type":"object","properties":{"variant":id,"base":{"type":"string"},"time":{"type":"number","minimum":0}},"required":["variant"],"additionalProperties":false}),
        ),
        op(
            "inspect_selection",
            "今のキャンバス、時刻、選んだ物と直接参照する物を確認します。",
            json!({"type":"object","properties":{"offset":{"type":"integer","minimum":0}},"additionalProperties":false}),
        ),
        op(
            "read_fields",
            "ids または addresses（例 [[\"Layer:1\",\"opacity\"]]）を指定。続きは同じ入力に next の値を offset として加えます。",
            json!({"type":"object","properties":{"ids":{"type":"array","items":id,"maxItems":256},"addresses":{"type":"array","items":address,"maxItems":256},"offset":{"type":"integer","minimum":0}},"oneOf":[{"required":["ids"]},{"required":["addresses"]}],"additionalProperties":false}),
        ),
    ]
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    ids: Option<Vec<Id>>,
    addresses: Option<Vec<Addr>>,
    #[serde(default)]
    offset: usize,
}

pub(super) struct View<'a> {
    pub(super) p: &'a Project,
    pub(super) frame: &'a theo_core::Frame,
}
impl View<'_> {
    pub(super) fn value(&self, a: &Addr) -> Option<Value> {
        let raw = self.p.read_value(a).ok()?;
        let v = self.frame.values.get(a).map_or(raw, |r| r.value.clone());
        Some(self.p.light_color(a, v))
    }
    pub(super) fn visible(&self, mut id: Id) -> bool {
        match id.0 {
            Kind::Reference
            | Kind::Note
            | Kind::Measurement
            | Kind::Variant
            | Kind::Asset
            | Kind::Key => false,
            Kind::Layer => self
                .p
                .layer(id)
                .is_ok_and(|l| self.p.layer_opacity(self.frame, l).is_ok_and(|x| x > 0)),
            Kind::Object | Kind::Light => loop {
                if self.p.stage_of(id).is_err()
                    || self.value(&id.at("visible")) == Some(Value::Bool(false))
                {
                    return false;
                }
                let Some(parent) = self.value(&id.at("parent")).and_then(|v| v.id()) else {
                    return true;
                };
                id = parent;
            },
            _ => self.p.item(id).is_ok(),
        }
    }
    fn name(&self, id: Id) -> String {
        match self.value(&id.at("name")) {
            Some(Value::Text(s)) if !s.is_empty() => s,
            _ => format!("{:?}:{}", id.0, id.1),
        }
    }
    fn describe(&self, id: Id) -> Json {
        json!({"id":id,"kind":id.0,"name":self.name(id),"fixed":self.value(&id.at("fixed"))==Some(Value::Bool(true))})
    }
    fn direct(&self, id: Id) -> BTreeSet<Id> {
        let mut refs = BTreeSet::new();
        for f in fields::fields_for(id.0) {
            if !matches!(
                f.ty,
                fields::Type::Ref(_)
                    | fields::Type::List(_)
                    | fields::Type::Address
                    | fields::Type::Frames
                    | fields::Type::Element
            ) {
                continue;
            }
            match self.value(&id.at(f.name)) {
                Some(
                    Value::Ref(Some(target))
                    | Value::Address(Addr(target, _))
                    | Value::Element(target, _),
                ) => {
                    refs.insert(target);
                }
                Some(Value::List(ids)) => refs.extend(ids),
                Some(Value::Frames(frames)) => refs.extend(frames.into_iter().map(|x| x.0)),
                _ => {}
            }
        }
        if id.0 == Kind::Object {
            for b in self
                .p
                .items(Kind::Binding)
                .filter(|b| b.link("object") == Some(id))
            {
                refs.insert(b.id);
                refs.extend(b.link("material"));
            }
        }
        for effect in self
            .p
            .items(Kind::EffectUse)
            .filter(|item| item.link("object") == Some(id) || item.link("layer") == Some(id))
        {
            refs.insert(effect.id);
        }
        refs.retain(|&i| self.visible(i));
        refs
    }
}

pub(super) fn safe(v: &Value, allowed: impl Fn(Id) -> bool) -> bool {
    match v {
        Value::Ref(Some(i)) | Value::Address(Addr(i, _)) | Value::Element(i, _) => allowed(*i),
        Value::Frames(list) => list.iter().all(|(i, _)| allowed(*i)),
        Value::List(list) => list.iter().copied().all(allowed),
        Value::Blob(_) => false,
        _ => true,
    }
}
impl Reader<'_> {
    pub(super) fn answer(&self, c: &Call) -> Result<Json> {
        let invalid = || Error::Invalid {
            field: "input".into(),
        };
        let q: Query = serde_json::from_value(c.input.clone()).map_err(|_| invalid())?;
        let p = self.editor.project();
        let stage = self
            .selected
            .first()
            .and_then(|&i| p.stage_of(i).ok().flatten())
            .unwrap_or_else(|| p.selected_stage());
        let mut cache = self.cache.borrow_mut();
        let frame = theo_core::evaluate(p, stage, p.workspace.time.into(), &mut cache)
            .map_err(|_| Error::Busy)?;
        let view = View { p, frame };
        let selected: Vec<_> = self
            .selected
            .iter()
            .copied()
            .filter(|&i| view.visible(i))
            .collect();
        let base = self.base();
        let mut reply =
            json!({"base":base,"stage":stage,"canvas":p.stage_size(stage),"time":p.workspace.time});
        let mut names = BTreeSet::new();
        let mut rows = Vec::new();
        let key = match (c.name.as_str(), q.ids, q.addresses) {
            ("inspect_selection", None, None) => {
                for &id in selected.iter().skip(q.offset).take(PAGE + 1) {
                    let mut row = view.describe(id);
                    if rows.len() < PAGE {
                        names.insert(compare::name(p, id));
                    }
                    row["references"] = Json::Array(
                        view.direct(id)
                            .into_iter()
                            .map(|i| view.describe(i))
                            .collect(),
                    );
                    rows.push(row);
                }
                "selection"
            }
            ("read_fields", ids, addresses) => {
                let mut scope: BTreeSet<_> = selected.iter().copied().collect();
                if !self.whole {
                    for &id in &selected {
                        scope.extend(view.direct(id))
                    }
                }
                let allowed = |id| (self.whole || scope.contains(&id)) && view.visible(id);
                let requests: Vec<Addr> = match (ids, addresses) {
                    (Some(ids), None) if ids.len() <= 256 => ids
                        .into_iter()
                        .flat_map(|id| {
                            if !allowed(id) {
                                return vec![id.at("")];
                            }
                            fields::fields_for(id.0).map(|f| id.at(f.name)).collect()
                        })
                        .collect(),
                    (None, Some(a)) if a.len() <= 256 => a,
                    _ => return Err(invalid()),
                };
                for a in requests.into_iter().skip(q.offset).take(PAGE + 1) {
                    let row = if allowed(a.0)
                        && let Ok(f) = fields::lookup(&a)
                        && let Some(v) = view.value(&a)
                        && safe(&v, allowed)
                    {
                        if rows.len() < PAGE {
                            names.insert(compare::name(p, a.0));
                        }
                        json!({"address":a,"value":v,"type":format!("{:?}",f.ty),"unit":f.unit,"range":f.range,"key":f.key,"wire":f.wire,"label":f.label})
                    } else {
                        json!("範囲外")
                    };
                    rows.push(row);
                }
                "fields"
            }
            _ => return Err(invalid()),
        };
        if rows.len() > PAGE {
            rows.pop();
            reply["next"] = json!(q.offset + PAGE)
        }
        reply[key] = Json::Array(rows);
        if !names.is_empty() {
            *self.last.borrow_mut() = Some(format!(
                "最後に読まれた時刻　{}　{}",
                local(SystemTime::now()),
                names.into_iter().collect::<Vec<_>>().join("、")
            ));
        }
        Ok(reply)
    }
}
