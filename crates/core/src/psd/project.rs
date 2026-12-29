use super::*;
use crate::{Content, Editor, Id, Item, Kind, Layer, Op, Project, Value, storage};
use std::{collections::BTreeMap, io, path::Path, sync::atomic::AtomicU64};

pub struct Prepared {
    doc: Document,
    source: PathBuf,
    assets: Vec<Op>,
}

impl Document {
    pub fn prepare(
        mut self,
        source: PathBuf,
        root: &Path,
        encode: fn(&Path, u32, u32, &[u8]) -> io::Result<()>,
        progress: impl Fn(f32),
    ) -> io::Result<Prepared> {
        let mut assets = Vec::new();
        let count = self.layers.len();
        for (i, p) in self.layers.iter_mut().enumerate() {
            if self.stop.load(Ordering::Relaxed) {
                return Err(io::Error::other("読み込みをやめました。"));
            }
            if p.folder {
                continue;
            }
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let file = root.join(format!(
                ".psd-{}-{}.png",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let item = Item::new(Id(Kind::Asset, 1), None)
                .with("type", Value::Choice("image".into()))
                .with("name", Value::Text(p.name.clone()));
            let result = encode(&file, p.size[0] as u32, p.size[1] as u32, &p.rgba)
                .and_then(|()| storage::import_asset(root, &file, item)?.finish());
            let removed = std::fs::remove_file(&file);
            assets.push(result?);
            removed?;
            p.rgba = Vec::new();
            progress((i + 1) as f32 / count as f32);
        }
        Ok(Prepared {
            doc: self,
            source,
            assets,
        })
    }

    pub fn operations(
        &self,
        project: &Project,
        root: &Path,
        stage: Id,
        index: usize,
        reload: Option<&[Id]>,
        encode: fn(&Path, u32, u32, &[u8]) -> io::Result<()>,
    ) -> io::Result<Vec<Op>> {
        let prepared = self.clone().prepare(PathBuf::new(), root, encode, |_| {})?;
        let mut next = project.clone();
        prepared
            .plan(&mut next, stage, index, reload)
            .map_err(io::Error::other)
    }
}

impl Prepared {
    pub fn apply(
        self,
        editor: &mut Editor,
        stage: Id,
        anchor: Id,
        reload: Option<u64>,
    ) -> crate::Checked<()> {
        if editor.active.is_some() {
            return Err("描き終えてから読み込んでください。");
        }
        let mut next = editor.project().clone();
        let at = next
            .layers
            .iter()
            .position(|l| l.uid() == anchor && l.stage == stage)
            .or_else(|| next.layers.iter().rposition(|l| l.stage == stage))
            .ok_or("取り込み先の層がありません。")?;
        let ids: Vec<_> = next
            .layers
            .iter()
            .filter(|l| {
                l.stage == stage
                    && reload.is_some()
                    && l.extra.get("psdGroup").and_then(|v| v.as_u64()) == reload
            })
            .map(Layer::uid)
            .collect();
        if reload.is_some() && !ids.contains(&anchor) {
            return Err("読み直す層がありません。");
        }
        let blank = reload.is_none()
            && next.layers.iter().all(|l| match &l.content {
                Content::Raster => {
                    !l.values.contains_key("text")
                        && l.tiles.values().all(|t| t.iter().all(|p| p[3] == 0))
                }
                Content::Vector(v) => v.is_empty(),
                Content::Folder => true,
                _ => false,
            });
        let replace = blank && next.layers.len() == 1 && next.reusable_drawing(at);
        if blank {
            next.width = self.doc.size[0] as u32;
            next.height = self.doc.size[1] as u32;
        }
        let mut ops = self.plan(&mut next, stage, at + 1, reload.map(|_| ids.as_slice()))?;
        if replace {
            ops.push(Op::Remove(next.layers[at].uid()));
        }
        let mut result = next.trial(
            &next.batch(crate::Origin::Screen, ops),
            &crate::Grant::manual(),
            false,
        )?;
        if reload.is_some() {
            result.workspace.selected = next.workspace.selected;
        }
        if result.revision == editor.project().revision && !result.same_art(editor.project()) {
            result.touch(None);
        }
        editor.commit(result);
        Ok(())
    }

    fn plan(
        self,
        project: &mut Project,
        stage: Id,
        index: usize,
        reload: Option<&[Id]>,
    ) -> crate::Checked<Vec<Op>> {
        let Self {
            doc,
            source,
            assets,
        } = self;
        let mut assets = assets.into_iter();
        let mut ops = Vec::new();
        let first = project.next_id(Kind::Layer).1;
        let mut asset = project.next_id(Kind::Asset);
        let mut targets = BTreeMap::new();
        let mut group = first;
        let mut order: Vec<_> = project.layers.iter().map(Layer::uid).collect();
        let mut linked = reload.unwrap_or_default().to_vec();
        if let Some(first_id) = linked.first() {
            let batch = project.layer(*first_id)?.extra.get("psdGroup");
            if batch.is_some() {
                linked = project
                    .layers
                    .iter()
                    .filter(|l| l.stage == stage && l.extra.get("psdGroup") == batch)
                    .map(Layer::uid)
                    .collect();
            }
        }
        for id in linked {
            let l = project.layer(id)?;
            if l.stage != stage {
                return Err("読み直す場面が違います。");
            }
            group = l
                .extra
                .get("psdGroup")
                .and_then(|v| v.as_u64())
                .unwrap_or(group);
            if let Some(key) = l.extra.get("psdKey").and_then(|v| v.as_str()) {
                targets.insert(key.to_owned(), id);
            }
        }
        let mut seen = BTreeMap::new();
        let mut keys = Vec::new();
        let mut ids = Vec::new();
        for (i, p) in doc.layers.iter().enumerate() {
            let base = if doc.flattened {
                "flat".to_owned()
            } else {
                format!(
                    "{}:{}",
                    p.folder,
                    p.number
                        .map_or_else(|| format!("name:{}", p.name), |n| n.to_string())
                )
            };
            let n = seen.entry(base.clone()).or_insert(0usize);
            let key = format!("{base}:{}", *n);
            *n += 1;
            let id = Id(Kind::Layer, first.checked_add(i as u64).ok_or(LIMIT)?);
            ids.push(targets.remove(&key).unwrap_or(id));
            keys.push(key);
        }
        for l in &mut project.layers {
            if targets.values().any(|id| *id == l.uid()) {
                l.extra.insert("psdMissing".into(), true.into());
            }
        }
        let mut upper = None;
        let mut above = vec![None; ids.len()];
        for (i, id) in ids.iter().enumerate().rev() {
            above[i] = upper;
            if id.1 < first {
                upper = Some(*id);
            }
        }
        let (w, h) = project.size();
        let offset = [
            (w as f64 - doc.size[0] as f64) / 2.,
            (h as f64 - doc.size[1] as f64) / 2.,
        ];
        for (i, p) in doc.layers.into_iter().enumerate() {
            let id = ids[i];
            let mut mark = p.marks.join("\n");
            if doc.flattened {
                mark = "一枚の画像".into();
            }
            let mut image = None;
            if !p.folder {
                let mut op = assets.next().ok_or(BAD)?;
                let Op::Imported(item, _) = &mut op else {
                    return Err(BAD);
                };
                item.id = asset;
                ops.push(op);
                image = Some(Value::Ref(Some(asset)));
                asset.1 = asset.1.checked_add(1).ok_or(LIMIT)?;
            }
            if let Some(l) = project.layers.iter_mut().find(|l| l.uid() == id) {
                l.extra.remove("psdMissing");
                l.extra.insert("psdMark".into(), mark.into());
                if let Some(image) = image {
                    ops.push(Op::Set(id.at("image"), image));
                }
                continue;
            }
            let mut l = Layer::screen(
                id.1,
                stage,
                p.name,
                if p.folder {
                    Content::Folder
                } else {
                    Content::Image
                },
            );
            l.parent = p.parent.map(|j| ids[j]);
            l.visible = p.visible;
            l.opacity = p.opacity;
            l.blend = p.blend;
            l.clip = p.clip;
            if let Some(n) = p.number {
                l.extra.insert("psdLayer".into(), n.into());
            }
            l.extra.insert("psdGroup".into(), group.into());
            l.extra.insert("psdKey".into(), keys[i].clone().into());
            l.extra.insert(
                "psdSource".into(),
                source.to_string_lossy().into_owned().into(),
            );
            l.extra.insert("psdMark".into(), mark.into());
            if let Some(image) = image {
                l.values.insert("image".into(), image);
                l.values
                    .insert("pin_base".into(), Value::Vec2([w as f64, h as f64]));
                l.values.insert("pin".into(), Value::Vec2([0.; 2]));
                for (key, value) in [
                    ("position.x", p.origin[0] as f64 + offset[0]),
                    ("position.y", p.origin[1] as f64 + offset[1]),
                    ("width", p.size[0] as f64),
                    ("height", p.size[1] as f64),
                ] {
                    l.values.insert(key.into(), Value::Number(value));
                }
            }
            let at = if reload.is_none() {
                index + i
            } else {
                above[i]
                    .and_then(|upper| order.iter().position(|x| *x == upper))
                    .or_else(|| {
                        ids[..i]
                            .last()
                            .and_then(|lower| order.iter().position(|x| x == lower).map(|n| n + 1))
                    })
                    .unwrap_or(index)
            };
            if at > order.len() {
                return Err(BAD);
            }
            order.insert(at, id);
            ops.push(Op::Layer(Box::new(l), at));
        }
        Ok(ops)
    }
}
