use super::*;

pub type LeftBehind = Vec<(Id, String)>;

impl Project {
    pub(super) fn keep_numbers(&mut self, now: &Self) {
        for (&k, &v) in &now.issued {
            let n = self.issued.entry(k).or_default();
            *n = (*n).max(v);
        }
        self.next = self.next.max(now.next);
        self.motion.last_id = self.motion.last_id.max(now.motion.last_id);
    }

    pub fn prepare_restore(&self, mut old: Self) -> Checked<(Self, LeftBehind)> {
        use Kind::*;
        old.keep_numbers(self);
        old.project_id.clone_from(&self.project_id);
        old.name.clone_from(&self.name);
        old.revision = self.revision;
        old.workspace.clone_from(&self.workspace);
        if !old.layers.iter().any(|l| l.id == old.workspace.selected) {
            let selected = old
                .layers_in(self.selected_stage())
                .next()
                .or_else(|| old.layers.first())
                .ok_or(INVALID)?
                .id;
            old.workspace.selected = selected;
        }
        old.stamp = Default::default();
        let keep = |k| matches!(k, Variant | Reference | Note | Measurement);
        let mut left = Vec::new();
        let past = old.world.clone();
        let w = Arc::make_mut(&mut old.world);
        w.clips = self.world.clips.clone();
        w.items.retain(|id, _| !keep(id.0) && id.0 != Asset);
        let variants = std::mem::take(&mut old.variants);
        for (&id, item) in &self.world.items {
            if !keep(id.0) {
                continue;
            }
            if item.stage.is_some_and(|s| !w.items.contains_key(&s)) {
                let name = match item.values.get("name") {
                    Some(Value::Text(s)) => s.clone(),
                    _ => ["memo", "summary", "path", "source"]
                        .into_iter()
                        .find_map(|k| match item.values.get(k) {
                            Some(Value::Text(s)) if !s.is_empty() => Some(s.clone()),
                            _ => None,
                        })
                        .unwrap_or_else(|| format!("項目 {}", id.1)),
                };
                left.push((id, name));
                continue;
            }
            w.items.insert(id, item.clone());
            if id.0 == Variant {
                old.variants
                    .insert(id, self.variants.get(&id).ok_or(MISSING)?.clone());
            }
        }
        // 捨てた資料のうち、絵からたどれる物だけを戻す。
        let mut refs = Vec::new();
        for l in &old.layers {
            refs.extend(l.values.values().flat_map(Value::refs));
            if let Content::Vector(lines) = &l.content {
                refs.extend(lines.iter().filter_map(|line| line.ink.image));
            }
        }
        for key in old.motion.keys.iter() {
            refs.push(key.target);
            refs.extend(key.value.refs());
        }
        for item in w.items.values() {
            refs.extend(item.values.values().flat_map(Value::refs));
            if item.id.0 == Object
                && let Some(mix) = motion_mix::read(item)?
            {
                refs.extend(mix.0.iter().filter_map(|c| c.source));
            }
        }
        w.assets.clear();
        while let Some(id) = refs.pop() {
            if w.items.contains_key(&id) || !(keep(id.0) || id.0 == Asset) {
                continue;
            }
            let source = if self.world.items.contains_key(&id) {
                &self.world
            } else {
                &past
            };
            let item = source.items.get(&id).ok_or(MISSING)?;
            if let Some(Value::Blob(hash)) = item.values.get("content") {
                w.assets.insert(
                    hash.clone(),
                    source.assets.get(hash).ok_or(MISSING)?.clone(),
                );
            }
            if id.0 == Variant {
                old.variants.insert(
                    id,
                    self.variants
                        .get(&id)
                        .or_else(|| variants.get(&id))
                        .ok_or(MISSING)?
                        .clone(),
                );
            }
            refs.extend(item.values.values().flat_map(Value::refs));
            w.items.insert(id, item.clone());
        }
        old.validate()?;
        Ok((old, left))
    }
}

impl Editor {
    pub fn restore_past(&mut self, old: Project) -> Checked<LeftBehind> {
        let (p, left) = self.project.prepare_restore(old)?;
        self.restore(p);
        Ok(left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn proposal(e: &mut Editor, stage: Id) -> Id {
        let p = e.project();
        let id = p.next_id(Kind::Variant);
        let ops = if stage == FIRST {
            vec![Op::Set(p.layers[0].uid().at("opacity"), Value::Number(80.))]
        } else {
            vec![]
        };
        e.propose(
            Item::new(id, Some(stage)).with("name", Value::Text("夕方".into())),
            p.batch(Origin::Screen, ops),
            &Grant::manual(),
        )
        .unwrap();
        id
    }

    #[test]
    fn keep_notes_and_proposals_without_reusing_numbers() {
        let mut e = Editor::new(Project::new("灯台".into(), 64, 64).unwrap());
        let old = e.project().clone();
        let id = proposal(&mut e, FIRST);
        let reference = Id(Kind::Reference, 1);
        let note = Id(Kind::Note, 1);
        let measure = Id(Kind::Measurement, 1);
        e.manual(vec![
            Op::Create(Item::new(reference, None).with("path", Value::Text("空.png".into()))),
            Op::Create(Item::new(note, None).with("reference", Value::Ref(Some(reference)))),
            Op::Create(Item::new(measure, None)),
        ])
        .unwrap();
        e.edit(Edit::Add("海".into())).unwrap();
        e.edit(Edit::Key(0., 50.)).unwrap();
        e.rename_project("港".into());
        let now = e.project().clone();
        assert!(e.restore_past(old.clone()).unwrap().is_empty());
        let p = e.project();
        assert_eq!(p.name, now.name);
        assert_eq!(p.revision, now.revision);
        assert_eq!(p.layers, old.layers);
        for item in [id, reference, note, measure] {
            assert_eq!(p.item(item).unwrap(), now.item(item).unwrap());
        }
        assert_eq!(
            p.variant(id).unwrap().overlay().unwrap().layers[0].opacity,
            80
        );
        let restored = p.clone();
        e.undo();
        assert!(e.project().same_art(&now));
        e.redo();
        assert!(e.project().same_art(&restored));
        e.accept_together(&BTreeMap::from([(id, BTreeSet::from([1]))]))
            .unwrap();
        assert_eq!(e.project().layers[0].opacity, 80);
        e.undo();
        assert!(e.project().same_art(&restored));
        let next = e.project().next_id(Kind::Note);
        e.manual(vec![Op::Create(
            Item::new(next, None).with("reference", Value::Ref(Some(reference))),
        )])
        .unwrap();
        assert_ne!(next, note);
        assert_ne!(proposal(&mut e, FIRST), id);
        e.edit(Edit::Add("山".into())).unwrap();
        e.edit(Edit::Key(1., 40.)).unwrap();
        assert!(e.project().next > now.next && e.project().motion.last_id > now.motion.last_id);
        e.project().validate().unwrap();
    }

    #[test]
    fn missing_stage_discarded_variant_and_invalid_restore() {
        let mut e = Editor::new(Project::new("灯台".into(), 64, 64).unwrap());
        let old = e.project().clone();
        let discarded = proposal(&mut e, FIRST);
        let with_variant = e.project().clone();
        e.undo();
        e.restore_past(with_variant).unwrap();
        assert!(e.project().variant(discarded).is_err());
        let stage = e.project().next_id(Kind::Stage);
        e.manual(vec![Op::Create(Item::new(stage, None))]).unwrap();
        let missing = proposal(&mut e, stage);
        let now = e.project().clone();
        let mut invalid = old.clone();
        invalid.layers[0].stage = Id(Kind::Stage, 99);
        assert!(e.restore_past(invalid).is_err());
        assert_eq!(e.project(), &now);
        assert_eq!(e.restore_past(old).unwrap(), vec![(missing, "夕方".into())]);
        assert!(e.project().variant(missing).is_err());
        e.undo();
        assert!(e.project().variant(missing).is_ok());
    }

    #[test]
    fn retain_both_asset_sources_without_reviving_discarded_references() {
        use Value::*;
        let mut e = Editor::new(Project::new("灯台".into(), 64, 64).unwrap());
        let asset = |n| Id(Kind::Asset, n);
        let reference = |n| Id(Kind::Reference, n);
        let import = |n| {
            Op::Asset(
                Item::new(asset(n), None).with("type", Choice("image".into())),
                Arc::new(vec![n as u8]),
            )
        };
        let link = |n| Op::Create(Item::new(reference(n), None).with("asset", Ref(Some(asset(n)))));
        let image = e.project().layers[0].uid().at("image");
        e.manual(vec![
            import(1),
            import(2),
            link(2),
            Op::Set(image, Ref(Some(asset(1)))),
        ])
        .unwrap();
        let old = e.project().clone();
        e.undo();
        e.manual(vec![import(3), link(3)]).unwrap();
        e.restore_past(old).unwrap();
        let p = e.project();
        assert!(p.item(reference(2)).is_err());
        assert!(p.asset_file(asset(2)).is_err());
        assert!(p.item(reference(3)).is_ok());
        for n in [1, 3] {
            assert_eq!(p.asset_file(asset(n)).unwrap().sha256(), digest(&[n as u8]));
        }
        assert_eq!(p.world.assets.len(), 2);
    }

    #[test]
    fn adoption_checks_the_original_base() {
        let mut e = Editor::new(Project::new("灯台".into(), 64, 64).unwrap());
        let old = e.project().clone();
        e.edit(Edit::Opacity(120)).unwrap();
        let id = proposal(&mut e, FIRST);
        e.restore_past(old).unwrap();
        let before = e.project().clone();
        assert_eq!(
            e.accept_together(&BTreeMap::from([(id, BTreeSet::from([1]))])),
            Err(variant::CONFLICT)
        );
        assert_eq!(e.project(), &before);
    }
}
