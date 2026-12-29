use super::*;
use crate::{Content, Id, Item, Kind, Layer, Op, Project, Value, storage};
use std::{collections::BTreeMap, io, path::Path, sync::atomic::AtomicU64};

/// 作業中の作品と同じ版に対し、返った操作を一度の manual で適用する。
/// encode には描画側の PNG 書き出しを渡す。素材の準備も作業スレッドで行う。
impl Document {
    pub fn operations(
        &self,
        project: &Project,
        root: &Path,
        stage: Id,
        index: usize,
        reload: Option<&[Id]>,
        encode: fn(&Path, u32, u32, &[u8]) -> io::Result<()>,
    ) -> io::Result<Vec<Op>> {
        let mut targets = BTreeMap::new();
        let invalid = || io::Error::other("層の番号を一対一で照合できません。");
        if let Some(ids) = reload {
            for &id in ids {
                let l = project.layer(id).map_err(|_| invalid())?;
                let number = l
                    .extra
                    .get("psdLayer")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(invalid)?;
                if l.stage != stage || targets.insert(number, id).is_some() {
                    return Err(invalid());
                }
            }
            if ids.len() != self.layers.iter().filter(|p| !p.folder).count() {
                return Err(invalid());
            }
        }
        let mut ops = Vec::new();
        let first = project.next_id(Kind::Layer).1;
        let mut asset = project.next_id(Kind::Asset);

        for (i, p) in self.layers.iter().enumerate() {
            if self.stop.load(Ordering::Relaxed) {
                return Err(io::Error::other("読み込みをやめました。"));
            }
            if reload.is_some() && p.folder {
                continue;
            }
            let target = if reload.is_some() {
                let n = p.number.ok_or_else(invalid)? as u64;
                let id = targets.remove(&n).ok_or_else(invalid)?;
                if project.layer(id).map_err(|_| invalid())?.content != Content::Image {
                    return Err(invalid());
                }
                Some(id)
            } else {
                None
            };
            let mut l = Layer::screen(
                first.checked_add(i as u64).ok_or_else(invalid)?,
                stage,
                p.name.clone(),
                if p.folder {
                    Content::Folder
                } else {
                    Content::Image
                },
            );
            l.parent = match p.parent {
                Some(j) => Some(Id(
                    Kind::Layer,
                    first.checked_add(j as u64).ok_or_else(invalid)?,
                )),
                None => None,
            };
            l.visible = p.visible;
            l.opacity = p.opacity;
            l.blend = p.blend;
            l.clip = p.clip;
            if let Some(n) = p.number {
                l.extra.insert("psdLayer".into(), n.into());
            }
            if !p.folder {
                static NEXT: AtomicU64 = AtomicU64::new(0);
                let file = root.join(format!(
                    ".psd-{}-{}.png",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));

                let item = Item::new(asset, None)
                    .with("type", Value::Choice("image".into()))
                    .with("name", Value::Text(p.name.clone()));
                encode(&file, p.size[0] as u32, p.size[1] as u32, &p.rgba)?;
                let result =
                    storage::import_asset(root, &file, item).and_then(|task| task.finish());
                let removed = std::fs::remove_file(&file);
                ops.push(result?);
                removed?;
                let image = Value::Ref(Some(asset));
                asset.1 = asset.1.checked_add(1).ok_or_else(invalid)?;
                if let Some(id) = target {
                    ops.push(Op::Set(id.at("image"), image));
                    continue;
                }
                l.values.insert("image".into(), image);
                let (w, h) = project.size();
                l.values
                    .insert("pin_base".into(), Value::Vec2([w as f64, h as f64]));
                l.values.insert("pin".into(), Value::Vec2([0.; 2]));
                for (key, value) in [
                    ("position.x", p.origin[0] as f64),
                    ("position.y", p.origin[1] as f64),
                    ("width", p.size[0] as f64),
                    ("height", p.size[1] as f64),
                ] {
                    l.values.insert(key.into(), Value::Number(value));
                }
            }
            ops.push(Op::Layer(
                Box::new(l),
                index.checked_add(i).ok_or_else(invalid)?,
            ));
        }
        Ok(ops)
    }
}
