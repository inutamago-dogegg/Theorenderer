use super::*;
use std::io::Read;
use theo_core::{Frame, Kind, sparks};

pub(super) fn prepare(p: &Project, stage: Id, f: &Frame) -> Result<Option<Project>> {
    let (w, h) = p.size();
    let mut scene = None;
    sparks::at_time(p, stage, f, |id| {
        if scene.is_none() {
            let mut assets = HashMap::new();
            let mut left = 256_000_000u64;
            for (a, v) in &f.values {
                if matches!(a.0.0, Kind::Object | Kind::Binding)
                    && let Some(asset @ Id(Kind::Asset, _)) = v.value.id()
                    && !assets.contains_key(&asset)
                {
                    let file = p.asset_file(asset)?;
                    left = left
                        .checked_sub(file.bytes())
                        .ok_or("面を読み込むには素材が大きすぎます。")?;
                    let mut bytes = vec![];
                    file.open_verified()
                        .map_err(|_| theo_core::MISSING)?
                        .take(file.bytes() + 1)
                        .read_to_end(&mut bytes)
                        .map_err(|_| theo_core::MISSING)?;
                    if bytes.len() as u64 != file.bytes() {
                        return Err(theo_core::INVALID);
                    }
                    assets.insert(asset, bytes);
                }
            }
            scene = Some(
                scene::Scene::from_frame(f, w, h, &assets)
                    .map_err(|_| "粒が出る面を読み込めません。")?,
            );
        }
        Ok(scene
            .as_ref()
            .ok_or(theo_core::MISSING)?
            .projected_triangles(id)
            .take(100_001)
            .map(|t| {
                t.map(|p| {
                    [
                        (1. + p.x as f64) * w as f64 / 2.,
                        (1. - p.y as f64) * h as f64 / 2.,
                    ]
                })
            })
            .collect())
    })
    .map_err(Error::other)
}

#[test]
fn sparks_seek_and_export() {
    use theo_core::Value;
    use theo_core::{Editor, FIRST, Key, Op};
    let r = Renderer::new().unwrap();
    let mut e = Editor::new(Project::new("光".into(), 96, 96).unwrap());
    let before = r.frame(e.project(), 0.25).unwrap();
    let l = sparks::layer(e.project(), FIRST, [48., 70.], sparks::Preset::Sparks);
    let id = l.uid();
    e.manual(vec![Op::Layer(Box::new(l), 1)]).unwrap();
    e.manual(vec![Op::PutKey(Key::new(
        0,
        id.at("spark_speed"),
        0.25.into(),
        Value::Number(110.),
    ))])
    .unwrap();
    let p = e.project();
    let _ = r.frame(p, 0.).unwrap();
    let expected = r.frame(p, 0.25).unwrap();
    assert_ne!(before, expected);
    let _ = r.frame(p, 0.5).unwrap();
    assert_eq!(expected, r.frame(p, 0.25).unwrap());
    r.release_images();
    assert_eq!(expected, r.frame(p, 0.25).unwrap());
    assert_ne!(png(p, 0.25).unwrap(), png(p, 0.).unwrap());
    e.undo();
    e.undo();
    assert_eq!(before, r.frame(e.project(), 0.25).unwrap());
}
