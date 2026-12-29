use super::*;
use read::{View, safe};
use theo_assist::Proposal;
use theo_core::{Grant, Op};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Compare {
    variant: Id,
    time: Option<f64>,
    base: Option<String>,
}
impl Reader<'_> {
    fn allowed(&self, view: &View<'_>, id: Id) -> bool {
        if !view.visible(id) {
            return false;
        }
        if matches!(id.0, Kind::Binding | Kind::EffectUse) {
            let Ok(item) = view.p.item(id) else {
                return false;
            };
            if let Some(owner) = item.link("object").or_else(|| item.link("layer")) {
                return view.visible(owner) && (self.whole || self.selected.contains(&owner));
            }
            return self.whole;
        }
        self.whole || self.selected.contains(&id)
    }
    pub(super) fn proposal(&self, input: &Json) -> Result<Proposal> {
        let mut envelope = input.clone();
        let name = envelope
            .as_object_mut()
            .and_then(|m| m.remove("name"))
            .ok_or_else(invalid)?;
        let name = name
            .as_str()
            .map(str::trim)
            .filter(|s| {
                !s.is_empty() && s.chars().count() <= 80 && !s.chars().any(char::is_control)
            })
            .ok_or_else(invalid)?;
        let reply = theo_assist::parse(&envelope.to_string()).map_err(|_| invalid())?;
        let p = self.editor.project();
        let stage = self.stage_id();
        let mut cache = self.cache.borrow_mut();
        let frame = theo_core::evaluate(p, stage, p.workspace.time.into(), &mut cache)
            .map_err(|_| Error::Busy)?;
        let view = View { p, frame };
        let request = theo_assist::Request::external(p, stage, |id| self.allowed(&view, id))
            .map_err(|_| Error::Denied)?;
        let (report, plan) = request
            .plan_external(p, &reply, name, self.whole)
            .map_err(|e| problem("proposal", e))?;
        let failed = |index: usize, reason: &str| Error::Failed {
            index: index + 1,
            reason: Box::new(problem("edit", &format!("変更{}　{reason}", index + 1))),
        };
        if let Some(&(index, reason)) = report.rejected.first() {
            return Err(failed(index, reason));
        }
        if let Some(c) = report.conflicts.first() {
            return Err(failed(c.index, "待つ間に変更されています。"));
        }
        plan.ok_or(Error::Denied)
    }

    pub(super) fn compare(&self, input: &Json) -> Result<Json> {
        let q: Compare = serde_json::from_value(input.clone()).map_err(|_| invalid())?;
        if let Some(base) = &q.base {
            self.check(base)?;
        }
        let p = self.editor.project();
        let time = q.time.unwrap_or(p.workspace.time);
        if time < 0. {
            return Err(invalid());
        }
        let id = q.variant;
        let v = p.variant(id).map_err(|_| Error::Missing)?;
        let stage = v.batch.stage.ok_or(Error::Missing)?;
        let right = v.overlay().map_err(|_| Error::Missing)?;
        let mut left_cache = theo_core::Cache::default();
        let mut right_cache = theo_core::Cache::default();
        fn view<'a>(p: &'a Project, frame: &'a theo_core::Frame) -> View<'a> {
            View { p, frame }
        }
        let left = view(
            p,
            theo_core::evaluate(p, stage, time.into(), &mut left_cache).map_err(|_| invalid())?,
        );
        let proposed = view(
            &right,
            theo_core::evaluate(&right, stage, time.into(), &mut right_cache)
                .map_err(|_| invalid())?,
        );
        let differences =
            theo_assist::compare(p, stage, None, Some(id)).map_err(|_| Error::Missing)?;
        let mut changes = vec![];
        for (number, op) in &v.batch.ops {
            let one = BTreeSet::from([*number]);
            let Ok(required) = v.required(&one) else {
                continue;
            };
            let mut all = required.clone();
            all.insert(*number);
            let result = Editor::new(p.clone()).accept(id, all, String::new(), &Grant::manual());
            let conflict = result == Err(theo_core::CONFLICT);
            let mut fields = vec![];
            for diff in differences.iter().filter(|d| d.operations.contains(number)) {
                if matches!(op,Op::Move(id,..) if *id==diff.address.0)
                    && diff.address.1 == "$order"
                    && self.allowed(&left, diff.address.0)
                    && self.allowed(&proposed, diff.address.0)
                {
                    let direction = if diff.before.as_ref().and_then(Json::as_u64)
                        < diff.after.as_ref().and_then(Json::as_u64)
                    {
                        "上へ"
                    } else {
                        "下へ"
                    };
                    fields.push(
                        json!({"address":diff.address,"label":format!("重なり順 {direction}")}),
                    );
                    continue;
                }
                let a = match op {
                    Op::PutKey(k) => k.addr(),
                    _ => diff.address.clone(),
                };
                if fields::lookup(&a).is_err() || matches!(a.1.as_str(), "source" | "path") {
                    continue;
                }
                let added = matches!(op, Op::Create(_) | Op::Layer(..))
                    && self.whole
                    && p.stage_of(a.0).is_err();
                if !added && !self.allowed(&left, a.0) {
                    continue;
                }
                if !self.allowed(&proposed, a.0) && !matches!(a.1.as_str(), "visible" | "opacity") {
                    continue;
                }
                let value = |view: &View<'_>| {
                    view.value(&a)
                        .filter(|v| safe(v, |i| self.allowed(view, i)))
                };
                let now = value(&left);
                let after = value(&proposed);
                if (added || now.is_some())
                    && let Some(after) = after
                {
                    let label = crate::ui::compare::proposed_text(&a, &after);
                    fields.push(json!({"address":a,"current":now,"proposed":after,"label":label}));
                }
            }
            changes.push(json!({"number":number,"fields":fields,"redacted":fields.is_empty(),"required":required,"conflict":conflict,"can_accept":result.is_ok()}));
        }
        Ok(json!({"base":self.base(),"variant":id,"time":time,"changes":changes}))
    }
}
