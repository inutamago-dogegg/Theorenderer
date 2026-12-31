use super::*;
use crate::ui::widgets::Choices as _;
pub(super) mod effects;
mod look;
mod motion;
pub(super) mod pivot;
use glam::{EulerRot, Mat4, Quat, Vec3};
use render::scene::{Scene, coast};
use std::{collections::HashMap, io::Read};
use theo_core::{Content, Id as Obj, Item, Kind, Layer, Op, Time, Value};

pub(super) fn register(r: &mut Registry) {
    r.sample(registry::Sample {
        name: "天窓海岸",
        build: |n| coast::coast(n.into()).map_err(|e| e.to_string()),
    });
    r.screen("scene", "3D", draw);
    for (id, name, panel) in [
        ("scene.place", "物の名前と配置", 0usize),
        ("scene.material", "材質と共有の色", 1),
        ("scene.light", "光と空　朝・昼・夕方", 2),
        ("scene.camera", "撮影", 3),
        ("scene.effects", "効果を重ねる・並べ替える", 4),
    ] {
        r.command(registry::Command {
            id,
            name,
            screen: Some("scene"),
            key: None,
            run: match panel {
                0 => |d| d.state.scene.panel = 0,
                1 => |d| d.state.scene.panel = 1,
                2 => |d| d.state.scene.panel = 2,
                3 => |d| d.state.scene.panel = 3,
                _ => |d| d.state.scene.panel = 4,
            },
        });
    }
    for screen in ["canvas", "scene"] {
        r.receiver(incoming::Receiver {
            target: incoming::Target::Screen(screen),
            kind: incoming::Kind::Glb,
            run: imported,
        });
    }
}
const SHAPES: [(&str, &str); 6] = [
    ("球", "sphere"),
    ("箱", "box"),
    ("平面", "plane"),
    ("円柱", "cylinder"),
    ("円錐", "cone"),
    ("輪", "torus"),
];
const POS: [&str; 3] = ["position.x", "position.y", "position.z"];
const ROT: [&str; 3] = ["rotation.x", "rotation.y", "rotation.z"];
const SCALE: [&str; 3] = ["scale.x", "scale.y", "scale.z"];
pub(super) fn selected(d: &Doc) -> Vec<Obj> {
    d.selection()
        .into_iter()
        .filter(|id| {
            matches!(id.0, Kind::Object | Kind::Light | Kind::Camera)
                && d.displayed().item(*id).is_ok()
        })
        .collect()
}
fn name(i: &Item) -> &str {
    if let Some(Value::Text(s)) = i.values.get("name") {
        s
    } else {
        match i.id.0 {
            Kind::Material => "名前のない材質",
            Kind::Camera => "カメラ",
            Kind::Light => "光",
            Kind::Sky => "空",
            _ => "グループ",
        }
    }
}
fn parent(p: &Project, id: Obj) -> Option<Obj> {
    p.item(id).ok()?.link("parent")
}
fn ancestors(p: &Project, id: Obj) -> impl Iterator<Item = Obj> + '_ {
    std::iter::successors(Some(id), move |&x| parent(p, x))
}
pub(super) fn roots(d: &Doc) -> Vec<Obj> {
    let ids = selected(d);
    ids.iter()
        .copied()
        .filter(|&id| {
            !ancestors(d.displayed(), id)
                .skip(1)
                .any(|x| ids.contains(&x))
        })
        .collect()
}
fn resolve(d: &Doc, id: Obj) -> Obj {
    ancestors(d.displayed(), id)
        .take_while(|x| Some(x) != d.state.groups.last())
        .last()
        .unwrap_or(id)
}
fn choose(d: &mut Doc, id: Obj, shift: bool, double: bool) {
    d.state.screen = Some("scene");
    let mut pick = resolve(d, id);
    if double
        && d.displayed()
            .items(Kind::Object)
            .any(|i| i.link("parent") == Some(pick))
    {
        d.state.groups.push(pick);
        d.state.scene.last = None;
        pick = resolve(d, id);
    }
    let mut ids = if shift { selected(d) } else { vec![] };
    if ids.contains(&pick) {
        ids.retain(|x| *x != pick)
    } else {
        ids.push(pick)
    }
    d.state.scene.scroll = true;
    d.select(ids);
}
fn apply(d: &mut Doc, ops: Vec<Op>, ids: Vec<Obj>) {
    if ops.is_empty() {
        return;
    }
    let rev = d.editor.project().revision;
    d.apply_ops(ops);
    if d.editor.project().revision != rev {
        d.state.scene.scroll = true;
        d.select(ids)
    }
}
fn vector(id: Obj, keys: [&str; 3], v: Vec3) -> Vec<Op> {
    keys.into_iter()
        .zip(v.to_array())
        .map(|(k, x)| Op::Set(id.at(k), Value::Number(x as f64)))
        .collect()
}
fn camera(id: Obj, s: Obj) -> Item {
    Item::new(id, Some(s))
        .with("name", Value::Text("カメラ".into()))
        // 真正面では箱も床も厚みが見えない。斜め上から置いた物を見る。
        .with("position.x", Value::Number(3.32))
        .with("position.y", Value::Number(1.55))
        .with("position.z", Value::Number(4.75))
        .with("rotation.x", Value::Number(-15.))
        .with("rotation.y", Value::Number(35.))
}
fn insert(d: &mut Doc, item: Item, replace: Option<Obj>) {
    insert_with(d, item, replace, vec![], false)
}
pub(super) fn insert_generated(d: &mut Doc, item: Item, ops: Vec<Op>) {
    insert_with(d, item, None, ops, false)
}
#[cfg(feature = "replay")]
pub(super) fn brush_trial(d: &mut Doc) {
    primitive(d, "箱", "box", None);
    d.activate(REG.tools.iter().find(|t| t.key == Key::B).unwrap());
    d.state.drawing.surface.enabled = true;
}
fn primitive(d: &mut Doc, label: &str, shape: &str, replace: Option<Obj>) {
    let p = d.editor.project();
    // 同じ形を続けて置いても、一覧や相手選びで見分けられるようにする。
    let taken = |label: &str| {
        p.items(Kind::Object).any(|i| {
            i.stage == Some(p.selected_stage()) && Some(i.id) != replace && name(i) == label
        })
    };
    let label = (1..)
        .map(|n| {
            if n == 1 {
                label.into()
            } else {
                format!("{label} {n}")
            }
        })
        .find(|label| !taken(label))
        .unwrap();
    let mut item = Item::new(p.next_id(Kind::Object), Some(p.selected_stage()))
        .with("name", Value::Text(label))
        .with("shape", Value::Choice(shape.into()));
    // カメラと同じ高さの平面は、真横から見えて消える。ほかの形の底へ敷く。
    if shape == "plane" && replace.is_none() {
        item = item
            .with("position.y", Value::Number(-0.5))
            .with("scale.x", Value::Number(8.))
            .with("scale.z", Value::Number(8.));
    }
    insert_with(d, item, replace, vec![], true);
}

fn initial_surface(p: &Project, id: Obj, ops: &mut Vec<Op>) {
    let stage = p.selected_stage();
    let mat = p.next_id(Kind::Material);
    ops.extend(look::assign(p, &[id], None));
    ops.push(Op::Set(
        mat.at("color"),
        Value::Color([0.32, 0.32, 0.32, 1.]),
    ));
    ops.push(Op::Set(mat.at("roughness"), Value::Number(0.78)));

    // 光は舞台全体に届くので、置いてある物や設定済みの光を変えない。
    if p.item(stage).ok().and_then(|s| s.link("sky")).is_some()
        || [Kind::Object, Kind::Light, Kind::Sky]
            .into_iter()
            .any(|kind| p.items(kind).any(|i| i.stage == Some(stage)))
    {
        return;
    }
    let sky = p.next_id(Kind::Sky);
    ops.push(Op::Create(
        Item::new(sky, Some(stage))
            .with("name", Value::Text("空".into()))
            .with("ambient", Value::Color([0.24, 0.24, 0.24, 1.])),
    ));
    ops.push(Op::Set(stage.at("sky"), Value::Ref(Some(sky))));
    ops.push(Op::Create(
        Item::new(p.next_id(Kind::Light), Some(stage))
            .with("name", Value::Text("日差し".into()))
            .with("type", Value::Choice("directional".into()))
            .with("rotation.x", Value::Number(-38.))
            .with("rotation.y", Value::Number(-35.))
            .with("intensity", Value::Number(3.2)),
    ));
}
fn covers_paper(p: &Project, layer: &Layer) -> bool {
    if !layer.visible || layer.opacity != 255 || layer.mask.is_some() {
        return false;
    }
    let (w, h) = layer.dot_size(p.size()).unwrap_or(p.size());
    match &layer.content {
        Content::Raster => {
            let side = theo_core::SIDE;
            (0..h.div_ceil(side)).all(|y| {
                (0..w.div_ceil(side)).all(|x| {
                    let key = (u64::from(y) << 32) | u64::from(x);
                    layer.tiles().get(&key).is_some_and(|tile| {
                        tile.chunks_exact(side as usize)
                            .take((h - y * side) as usize)
                            .all(|row| {
                                row.iter()
                                    .take((w - x * side) as usize)
                                    .all(|c| c[3] == 255)
                            })
                    })
                })
            })
        }
        Content::Vector(lines) if lines.iter().any(|l| l.closed && l.fill.is_some()) => {
            theo_core::drawing::raster(
                &theo_core::drawing::at_frame(
                    lines,
                    theo_core::drawing::frame_number(p, p.workspace.time),
                ),
                w,
                h,
            )
            .iter()
            .all(|c| c[3] == 255)
        }
        _ => false,
    }
}

fn behind_drawing(p: &Project, mut index: usize) -> Option<usize> {
    let layers = p.layers();
    let drawing = layers.get(index)?;
    match &drawing.content {
        Content::Raster if !drawing.tiles().is_empty() => {}
        Content::Vector(lines) if !lines.is_empty() => {}
        _ => return None,
    }
    // 切り抜きの途中に3Dを挟むと、直下の絵を参照できなくなる。
    loop {
        let layer = &layers[index];
        if !layer.clip {
            return (!covers_paper(p, layer)).then_some(index);
        }
        index = layers[..index]
            .iter()
            .rposition(|l| l.stage == drawing.stage && l.parent == drawing.parent)?;
    }
}

fn rebind_lines(p: &Project, id: Obj, ops: &mut Vec<Op>) -> Result<(), String> {
    use render::scene::surface;
    let mut paints = p
        .items(Kind::Paint)
        .filter(|i| i.link("object") == Some(id) && i.values.contains_key("faceLines"))
        .peekable();
    if paints.peek().is_none() {
        return Ok(());
    }
    let pose = |project: &Project| -> Result<Scene, String> {
        let mut cache = theo_core::Cache::default();
        let f = theo_core::evaluate(
            project,
            project.selected_stage(),
            p.workspace.time.into(),
            &mut cache,
        )?;
        surface::scene(project, f).map_err(|e| e.to_string())
    };
    let mut after = theo_core::Editor::new(p.clone());
    after.manual(ops.clone())?;
    let before = pose(p)?;
    let next = pose(after.project())?;
    for item in paints {
        let (op, _) =
            surface::lines::rebind(item, &before, &next, 0.01).map_err(|e| e.to_string())?;
        ops.push(op);
    }
    Ok(())
}
fn insert_with(
    d: &mut Doc,
    mut item: Item,
    replace: Option<Obj>,
    mut ops: Vec<Op>,
    basic_shape: bool,
) {
    let p = d.editor.project();
    let s = p.selected_stage();
    let id = item.id;
    if let Some(old) = replace {
        if old.0 != Kind::Object || p.item(old).is_err() {
            return;
        }
        for k in ["shape", "part", "model"] {
            if let Some(v) = item.values.get(k) {
                let a = old.at(k);
                if !p.keys(&a).is_empty() {
                    let time = p.workspace.time * p.motion_factor(old, "motion.speed");
                    let mut key = theo_core::Key::new(0, a.clone(), time.into(), v.clone());
                    key.curve = theo_core::Curve::Hold;
                    ops.push(Op::PutKey(key));
                }
                ops.push(Op::Set(a, v.clone()))
            } else if p.item(old).unwrap().values.contains_key(k) {
                ops.push(Op::Set(
                    old.at(k),
                    if k == "model" {
                        Value::Ref(None)
                    } else {
                        Value::Text(String::new())
                    },
                ))
            }
        }
        if item.link("model").is_some() {
            ops.push(Op::Set(old.at("useMorph"), Value::Bool(true)));
        }
        if let Err(e) = rebind_lines(p, old, &mut ops) {
            d.error = e;
            return;
        }
        if let Some(model) = item.link("model")
            && let Some((mix, missing)) = super::motion::bands::transfer(p, old, model, &ops)
        {
            match d.editor.replace_with_motion(old, ops, mix) {
                Ok(()) => {
                    d.changed();
                    d.select(vec![old]);
                    if !missing.is_empty() {
                        d.error = format!("動きが合わない部位　{}", missing.join("、"));
                    }
                }
                Err(e) => d.error = e.into(),
            }
        } else {
            apply(d, ops, vec![old]);
        }
        return;
    }
    let mut resume = None;
    let new_scene = !p
        .layers_in(s)
        .any(|l| matches!(l.content, Content::Scene3D));
    if new_scene {
        let mut layer = Layer::screen(p.next_id(Kind::Layer).1, s, "3D".into(), Content::Scene3D);
        let mut at = p.layers().len();
        if id.0 == Kind::Object
            && let Some(index) = behind_drawing(p, d.selected_index())
        {
            at = index;
            layer.parent = p.layers()[index].parent;
            resume = Some((layer.id, p.workspace.selected));
        } else if p.layers_in(s).any(|l| match &l.content {
            Content::Raster => !l.tiles().is_empty(),
            Content::Vector(lines) => !lines.is_empty(),
            _ => true,
        }) {
            // 絵の手前に置いた物が、空の色で絵を隠さないようにする。
            ops.push(Op::Set(s.at("clearSky"), Value::Bool(true)));
        }
        ops.push(Op::Layer(Box::new(layer), at));
    }
    if p.item(s).ok().and_then(|i| i.link("camera")).is_none() && id.0 != Kind::Camera {
        let cam = p.next_id(Kind::Camera);
        ops.push(Op::Create(camera(cam, s)));
        ops.push(Op::Set(s.at("camera"), Value::Ref(Some(cam))));
    }
    if id.0 == Kind::Object {
        let mut at = d.state.scene.picture.as_ref().map_or(Vec3::ZERO, |pic| {
            if d.state.scene.side {
                d.state
                    .scene
                    .focus
                    .unwrap_or_else(|| pic.work.transform_point3(Vec3::NEG_Z * 6.))
            } else {
                pic.cam.transform_point3(Vec3::NEG_Z * 6.)
            }
        });
        // 前に置いた物の中へ埋もれないよう、空いた所まで横へずらす。
        if basic_shape && !item.values.contains_key("position.y") {
            let mut cache = Default::default();
            if let Ok(f) = theo_core::evaluate(p, s, p.workspace.time.into(), &mut cache) {
                let taken: Vec<_> = p
                    .items(Kind::Object)
                    .filter(|i| {
                        i.stage == Some(s)
                            && i.values.get("shape") != Some(&Value::Choice("plane".into()))
                    })
                    .map(|i| world(f, i.id).w_axis.truncate())
                    .collect();
                while taken.iter().any(|x| x.distance(at) < 1.) {
                    at.x += 1.3;
                }
            }
        }
        if let Some(up) = selected(d).last().and_then(|&child| parent(p, child))
            && !item.values.contains_key("parent")
        {
            let mut cache = Default::default();
            if let Ok(f) = theo_core::evaluate(p, s, p.workspace.time.into(), &mut cache) {
                at = world(f, up).inverse().transform_point3(at);
            }
            item.values.insert("parent".into(), Value::Ref(Some(up)));
        }
        for (k, x) in POS.into_iter().zip(at.to_array()) {
            item.values
                .entry(k.into())
                .or_insert(Value::Number((x as f64 * 100.).round() / 100.));
        }
    }
    if matches!(item.values.get("part"),Some(Value::Text(part)) if part=="空へ続く階段") {
        item.values.remove("part");
        item = item
            .with("shape", Value::Choice("group".into()))
            .with("name", Value::Text("階段と手すり".into()));
        ops.push(Op::Create(item));
        ops.extend(coast::Preset::stair_parts(id, s).map(Op::Create));
    } else {
        ops.push(Op::Create(item));
    }
    if basic_shape {
        initial_surface(p, id, &mut ops);
    }
    if id.0 == Kind::Camera {
        ops.push(Op::Set(s.at("camera"), Value::Ref(Some(id))))
    }
    d.state.screen = Some("scene");
    apply(d, ops, vec![id]);
    if new_scene && d.displayed().item(id).is_ok() {
        d.state.scene.resume_drawing = resume;
    }
    if d.error == NEED_OBJECT && d.displayed().item(id).is_ok() {
        d.error.clear();
    }
}
pub(super) fn validate_glb(file: &storage::AssetFile) -> Result<(), String> {
    let mut bytes = vec![];
    if file
        .open_verified()
        .and_then(|mut f| f.read_to_end(&mut bytes))
        .is_err()
    {
        return Err("GLBを書き出し直してください。".into());
    }
    let model = render::scene::Model::read(&bytes, 0, 0.);
    if model.is_empty() {
        if model.warnings.is_empty() {
            return Err(
                "GLBに表示できる面がありません。三角形の面を含めて書き出し直してください。".into(),
            );
        }
        return Err(format!(
            "GLBの立体を読み込めません（{}）。",
            model.warnings.join("、")
        ));
    }
    Ok(())
}
fn import_map(d: &mut Doc, path: PathBuf, targets: Vec<theo_core::Addr>) {
    let sky = targets.first().is_some_and(|a| a.0.0 == Kind::Sky);
    import_picture(d, path, jobs::Import::Assign(targets), sky)
}
pub(super) fn drop_environment(d: &mut Doc, path: PathBuf) {
    let stage = d.displayed().selected_stage();
    import_picture(d, path, jobs::Import::Environment(stage), true)
}
pub(super) fn assign_environment(p: &Project, stage: Obj, asset: Obj, ops: &mut Vec<Op>) {
    if !p.layers_in(stage).any(|l| l.content == Content::Scene3D) {
        let layer = Layer::screen(
            p.next_id(Kind::Layer).1,
            stage,
            "3D".into(),
            Content::Scene3D,
        );
        ops.push(Op::Layer(Box::new(layer), p.layers().len()));
    }
    if p.item(stage).ok().and_then(|s| s.link("camera")).is_none() {
        let cam = p.next_id(Kind::Camera);
        ops.push(Op::Create(camera(cam, stage)));
        ops.push(Op::Set(stage.at("camera"), Value::Ref(Some(cam))));
    }
    let sky = p
        .item(stage)
        .ok()
        .and_then(|s| s.link("sky"))
        .unwrap_or_else(|| {
            let id = p.next_id(Kind::Sky);
            ops.push(Op::Create(
                Item::new(id, Some(stage)).with("name", Value::Text("空".into())),
            ));
            ops.push(Op::Set(stage.at("sky"), Value::Ref(Some(id))));
            id
        });
    ops.push(Op::Set(sky.at("image"), Value::Ref(Some(asset))));
    ops.push(Op::Set(stage.at("clearSky"), Value::Bool(false)));
}
fn import_picture(d: &mut Doc, path: PathBuf, action: jobs::Import, sky: bool) {
    const MAX_SKY_BYTES: u64 = 128 << 20;
    const TOO_LARGE: &str = "環境画像は128 MiB以内のものを選んでください。";
    if sky && path.metadata().is_ok_and(|m| m.len() > MAX_SKY_BYTES) {
        d.error = TOO_LARGE.into();
        return;
    }
    let hdr = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("hdr"));
    d.import_checked(path, "image", action, move |file| {
        if sky && file.bytes() > MAX_SKY_BYTES {
            return Err(TOO_LARGE.into());
        }
        let mut bytes = vec![];
        if file
            .open_verified()
            .and_then(|mut f| f.read_to_end(&mut bytes))
            .is_err()
        {
            return Err("別の画像を選んでください。".into());
        }
        if sky {
            return render::scene::check_environment(&bytes, hdr).map_err(|e| e.to_string());
        }
        if !render::scene::valid_image(&bytes) {
            return Err("PNGかJPEGの画像に保存し直してください。".into());
        }
        Ok(())
    })
}
fn imported(d: &mut Doc, input: incoming::Input, _: Pos2) {
    match input {
        incoming::Input::File(path) => {
            d.import_checked(path, "glb", jobs::Import::Model, |_| Ok(()))
        }
        asset @ incoming::Input::Asset(_) => place_asset(d, asset, None),
        _ => {}
    }
}
pub(super) fn place_model(d: &mut Doc, ops: Vec<Op>) {
    let [Op::Imported(item, _)] = ops.as_slice() else {
        return;
    };
    let obj = model_object(d.editor.project(), item.id, name(item));
    insert_with(d, obj, None, ops, false);
}
fn model_object(p: &Project, asset: Obj, title: &str) -> Item {
    Item::new(p.next_id(Kind::Object), Some(p.selected_stage()))
        .with("name", Value::Text(title.into()))
        .with("shape", Value::Choice("glb".into()))
        .with("useMorph", Value::Bool(true))
        .with("model", Value::Ref(Some(asset)))
}
fn place_asset(d: &mut Doc, input: incoming::Input, old: Option<Obj>) {
    if let incoming::Input::Asset(asset) = input {
        let p = d.editor.project();
        let title = p.item(asset).map(name).unwrap_or("立体");
        let obj = model_object(p, asset, title);
        insert(d, obj, old);
    }
}

fn world(f: &theo_core::Frame, id: Obj) -> Mat4 {
    if let Some(rows) = f.transforms.get(&id) {
        return Mat4::from_cols_array_2d(&rows.map(|r| r.map(|x| x as f32))).transpose();
    }
    let read = |keys: [&str; 3]| {
        Vec3::from_array(keys.map(|k| {
            f.values
                .get(&id.at(k))
                .and_then(|r| r.value.number().ok())
                .unwrap_or(0.) as f32
        }))
    };
    let a = read(ROT) * std::f32::consts::PI / 180.;
    Mat4::from_rotation_translation(Quat::from_euler(EulerRot::ZYX, a.z, a.y, a.x), read(POS))
}
fn local_ops(id: Obj, m: Mat4) -> Vec<Op> {
    let (scale, q, t) = m.to_scale_rotation_translation();
    let (z, y, x) = q.to_euler(EulerRot::ZYX);
    let mut ops = vector(id, POS, t);
    ops.extend(vector(
        id,
        ROT,
        Vec3::new(x, y, z) * 180. / std::f32::consts::PI,
    ));
    if id.0 == Kind::Object {
        ops.extend(vector(id, SCALE, scale))
    }
    ops
}
pub(super) fn can_group(d: &Doc, split: bool) -> bool {
    let ids = roots(d);
    !ids.is_empty()
        && ids.iter().all(|id| id.0 == Kind::Object)
        && (!split
            || d.displayed()
                .items(Kind::Object)
                .any(|item| item.link("parent").is_some_and(|id| ids.contains(&id))))
}
pub(super) fn group(d: &mut Doc, split: bool) {
    let p = d.editor.project();
    let ids = roots(d);
    if ids.is_empty() || ids.iter().any(|i| i.0 != Kind::Object) {
        return;
    }
    let mut cache = Default::default();
    let Ok(f) = theo_core::evaluate(p, p.selected_stage(), p.workspace.time.into(), &mut cache)
    else {
        return;
    };
    let mut ops = vec![];
    let mut next = vec![];
    if split {
        for id in ids {
            let up = parent(p, id);
            let inv = up.map_or(Mat4::IDENTITY, |a| world(f, a).inverse());
            let mut any = false;
            for i in p
                .items(Kind::Object)
                .filter(|i| i.link("parent") == Some(id))
            {
                any = true;
                ops.push(Op::Set(i.id.at("parent"), Value::Ref(up)));
                ops.extend(local_ops(i.id, inv * world(f, i.id)));
                next.push(i.id)
            }
            if any
                && !matches!(p.item(id).unwrap().values.get("shape"),Some(Value::Choice(s)) if s!="group")
            {
                ops.push(Op::Remove(id))
            }
        }
    } else {
        let id = p.next_id(Kind::Object);
        let up = parent(p, ids[0]).filter(|a| ids.iter().all(|&i| parent(p, i) == Some(*a)));
        let basis = up.map_or(Mat4::IDENTITY, |a| world(f, a));
        let pivot = if ids
            .iter()
            .any(|i| POS.iter().any(|k| !p.keys(&i.at(k)).is_empty()))
        {
            Vec3::ZERO
        } else {
            basis.inverse().transform_point3(center(f, &ids))
        };
        let mut item = Item::new(id, Some(p.selected_stage()))
            .with("name", Value::Text("グループ".into()))
            .with("shape", Value::Choice("group".into()));
        for (k, v) in POS.into_iter().zip(pivot.to_array()) {
            item.values.insert(k.into(), Value::Number(v as f64));
        }
        if let Some(a) = up {
            item = item.with("parent", Value::Ref(Some(a)))
        }
        ops.push(Op::Create(item));
        for i in ids {
            ops.push(Op::Set(i.at("parent"), Value::Ref(Some(id))));
            if parent(p, i) != up || pivot != Vec3::ZERO {
                ops.extend(vector(
                    i,
                    POS,
                    basis
                        .inverse()
                        .transform_point3(world(f, i).w_axis.truncate())
                        - pivot,
                ));
                if parent(p, i) != up {
                    ops.extend(local_ops(i, world(f, i)).into_iter().skip(3))
                }
            }
        }
        next.push(id)
    }
    apply(d, ops, next)
}
pub(super) fn copies(d: &mut Doc, delete: bool) {
    let ids = roots(d);
    let p = d.editor.project();
    let mut ops = vec![];
    let mut next = vec![];
    let mut list: Vec<_> = [Kind::Object, Kind::Camera, Kind::Light]
        .into_iter()
        .flat_map(|k| p.items(k))
        .filter(|i| ancestors(p, i.id).any(|a| ids.contains(&a)))
        .collect();
    list.sort_by_key(|i| ancestors(p, i.id).count());
    let mut map = HashMap::new();
    let keys = |id: Obj| {
        theo_core::fields::fields_for(id.0).flat_map(move |field| p.keys(&id.at(field.name)))
    };
    if delete {
        for i in &list {
            ops.extend(keys(i.id).map(|k| Op::DropKey(k.id)));
        }
        for b in p
            .items(Kind::Binding)
            .filter(|b| list.iter().any(|i| Some(i.id) == b.link("object")))
        {
            ops.push(Op::Remove(b.id))
        }
        for e in p
            .items(Kind::EffectUse)
            .filter(|e| list.iter().any(|i| Some(i.id) == e.link("object")))
        {
            ops.extend(keys(e.id).map(|k| Op::DropKey(k.id)));
            ops.push(Op::Remove(e.id));
        }
        for i in list.into_iter().rev() {
            ops.push(Op::Remove(i.id))
        }
    } else {
        for i in list {
            let mut c = i.clone();
            let k = i.id.0;
            c.id = Obj(
                k,
                p.next_id(k).1 + map.keys().filter(|x: &&Obj| x.0 == k).count() as u64,
            );
            map.insert(i.id, c.id);
            if let Some(a) = i.link("parent").and_then(|a| map.get(&a)) {
                c = c.with("parent", Value::Ref(Some(*a)))
            }
            if ids.contains(&i.id) {
                next.push(c.id);
                let x = i
                    .values
                    .get(POS[0])
                    .and_then(|v| v.number().ok())
                    .unwrap_or(0.);
                c = c
                    .with(POS[0], Value::Number(x + 0.5))
                    .with("name", Value::Text(format!("{} の写し", name(i))))
            }
            let copy = c.id;
            ops.push(Op::Create(c));
            for k in keys(i.id) {
                let mut key = k.clone();
                key.id = 0;
                key.target = copy;
                if ids.contains(&i.id)
                    && key.property == POS[0]
                    && let Value::Number(x) = &mut key.value
                {
                    *x += 0.5;
                }
                ops.push(Op::PutKey(key));
            }
        }
        for (n, (b, id)) in p
            .items(Kind::Binding)
            .filter_map(|b| Some((b, *map.get(&b.link("object")?)?)))
            .enumerate()
        {
            let mut c = b.clone();
            c.id = Obj(Kind::Binding, p.next_id(Kind::Binding).1 + n as u64);
            ops.push(Op::Create(c.with("object", Value::Ref(Some(id)))))
        }
    }
    for (n, (e, id)) in p
        .items(Kind::EffectUse)
        .filter_map(|e| Some((e, *map.get(&e.link("object")?)?)))
        .enumerate()
    {
        let mut copy = e.clone();
        copy.id = Obj(Kind::EffectUse, p.next_id(Kind::EffectUse).1 + n as u64);
        ops.push(Op::Create(copy.with("object", Value::Ref(Some(id)))));
    }
    apply(d, ops, next)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Audition {
    Light(usize),
    Effect(usize),
}
#[derive(Default)]
pub struct State {
    pub(super) calculated: Option<render::scene::PreviewScene>,
    pub(super) open_add: bool,
    pub(super) reveal: Option<&'static str>,
    pub(super) sections: std::collections::BTreeSet<String>,
    panel: usize,
    /// 設定の欄を最後に出した時に選んでいた物。
    shown: Vec<Obj>,
    pub(super) previous: Vec<Obj>,
    // 新しい3Dの層と、筆に戻る先。切り抜きの土台とは限らない。
    pub(super) resume_drawing: Option<(u64, u64)>,
    scope: usize,
    drawing_effects: bool,
    warning: Option<Obj>,
    highlight: Vec<Obj>,
    folded: std::collections::BTreeSet<Obj>,
    pub(super) audition: Option<Audition>,
    image: Option<(Vec<Obj>, &'static str)>,
    painter: Option<render::scene::Painter>,
    thumbs: HashMap<&'static str, TextureHandle>,
    pub(super) browsing: bool,
    scroll: bool,
    listed_object: Option<Obj>,
    list_height: f32,
    search: String,
    replacing: Option<Obj>,
    file: Option<std::sync::mpsc::Receiver<Option<PathBuf>>>,
    pub(super) mode: usize,
    pub(super) layer_mode: Option<usize>,
    pub(super) layer_drag: Option<pivot::LayerDrag>,
    pub(super) focus_selection: bool,
    pub(super) side: bool,
    orbit: Option<Mat4>,
    focus: Option<Vec3>,
    last: Option<(Pos2, Vec<Obj>)>,
    drag: Option<Drag>,
    picture: Option<Picture>,
}
impl State {
    #[cfg(any(test, all(windows, feature = "replay")))]
    pub(in crate::ui) fn current_scene(&self, stamp: u64) -> Option<&Scene> {
        let pic = self.picture.as_ref().filter(|p| p.stamp.0 == stamp)?;
        Some(if self.side { &pic.side } else { &pic.scene })
    }
    pub(super) fn reveal_section(&mut self, title: &'static str) {
        self.panel = 0;
        self.sections.insert(title.to_owned());
        self.reveal = Some(title);
    }
    #[cfg(test)]
    pub(super) fn coast_ball(&self, rect: Rect) -> Pos2 {
        project(
            self.picture.as_ref().unwrap().scene.view_projection(),
            rect,
            Vec3::new(1.3, 4.25, -1.45),
        )
    }
    pub(super) fn save_view(&self, layout: &mut serde_json::Value) {
        layout["sceneView"] = serde_json::json!({
            "sections":self.sections,
            "side":self.side,
            "orbit":self.orbit.map(|m|m.to_cols_array()),
            "focus":self.focus.map(|v|v.to_array()),
            "previous":self.previous,
            "resumeDrawing":self.resume_drawing,
        });
    }
    pub(super) fn load_view(&mut self, layout: &serde_json::Value) {
        let view = &layout["sceneView"];
        self.sections = serde_json::from_value(view["sections"].clone()).unwrap_or_default();
        self.side = view["side"].as_bool().unwrap_or(false);
        self.previous = serde_json::from_value(view["previous"].clone()).unwrap_or_default();
        self.resume_drawing =
            serde_json::from_value(view["resumeDrawing"].clone()).unwrap_or_default();
        self.orbit = serde_json::from_value::<[f32; 16]>(view["orbit"].clone())
            .ok()
            .map(|a| Mat4::from_cols_array(&a))
            .filter(|m| m.is_finite() && m.inverse().is_finite());
        self.focus = serde_json::from_value::<[f32; 3]>(view["focus"].clone())
            .ok()
            .map(Vec3::from_array)
            .filter(|v| v.is_finite());
    }
    pub(super) fn has_motion(&self) -> bool {
        self.picture.as_ref().is_some_and(|p| {
            p.scene
                .motions
                .values()
                .any(|m| m.clips.iter().any(|c| c.1 > 0.))
        })
    }
}
pub(super) fn escape(d: &mut Doc) {
    d.state.scene.last = None;
    if d.state.scene.drag.take().is_none() && !d.previewing() {
        let group = d.state.groups.pop();
        d.select(group)
    }
}
const NEED_OBJECT: &str = "動かす物を追加";

pub(super) fn end_drag(d: &mut Doc) {
    d.state.scene.drag = None;
}
pub(super) fn activate(d: &mut Doc, mode: usize) {
    d.finish_field_change();
    d.state.scene.layer_mode = None;
    d.cancel_mark();
    d.state.drawing.drag = None;
    d.state.scene.mode = mode;
    if d.displayed()
        .layers_in(d.displayed().selected_stage())
        .any(|l| l.content == Content::Scene3D)
    {
        if d.screen_id() != "scene" {
            let stage = d.displayed().selected_stage();
            let mut previous = std::mem::take(&mut d.state.scene.previous);
            previous.retain(|id| {
                d.displayed()
                    .item(*id)
                    .is_ok_and(|item| item.stage == Some(stage))
            });
            d.select(previous);
        }
        d.state.screen = Some("scene");
    } else {
        d.error = NEED_OBJECT.into();
    }
}
pub(super) fn add_menu(d: &mut Doc, ui: &mut Ui) {
    let button = ui.button("追加").on_hover_text("立体・画面の部品を追加");
    if std::mem::take(&mut d.state.scene.open_add) {
        Popup::open_id(ui.ctx(), Id::unique("scene-add"));
    }
    Popup::menu(&button)
        .id(Id::unique("scene-add"))
        .show(|ui| menu(d, ui, None));
    #[cfg(feature = "replay")]
    super::replay::mark("追加", &button);
}
pub(super) fn effect_switch(d: &mut Doc, ui: &mut Ui) {
    if ui.choice(d.state.scene.drawing_effects, "効果").clicked() {
        d.state.scene.drawing_effects ^= true;
        if d.state.scene.drawing_effects {
            d.state.scene.scope = 1;
        } else if d.state.scene.audition.take().is_some() {
            d.cancel_preview();
        }
    }
}
pub(super) fn drawing_effects(d: &mut Doc, ui: &mut Ui) -> bool {
    if !d.state.scene.drawing_effects {
        return false;
    }
    ScrollArea::vertical()
        .id_salt("drawing.effects")
        .min_scrolled_height(0.)
        .show(ui, |ui| effects::panel(d, ui, vec![]));
    true
}
pub(super) fn effect_menu(d: &mut Doc, ui: &mut Ui) {
    effects::clipboard(d, ui);
}

pub(super) fn transform_rows(d: &mut Doc, ui: &mut Ui, rows: &mut Vec<registry::Row>) {
    let mut shown = Vec::new();
    for (title, names) in [("位置", POS), ("回転", ROT), ("大きさ", SCALE)] {
        let axes = names.map(|name| {
            rows.iter()
                .find(|r| r.field.name == name && matches!(r.value, Value::Number(_)))
        });
        if let [Some(x), Some(y), Some(z)] = axes {
            ui.scope(|ui| {
                if ui.available_width() < 258. {
                    ui.style_mut().override_font_id = Some(FontId::proportional(12.));
                }
                d.transform_row(ui, title, [x, y, z]);
            });
            shown.extend(names);
        }
    }
    if shown.contains(&"position.y")
        && let Some(y) = rows.iter().find(|r| r.field.name == "position.y")
    {
        if y.field.kind == Kind::Object {
            ui.push_id("placement-color", |ui| look::color(d, ui, &y.ids));
        }
        nodes::height(d, ui, y);
    }
    rows.retain(|r| !shown.contains(&r.field.name));
}

fn shape_object(d: &Doc) -> Option<Obj> {
    let ids = d.selection();
    let [id] = ids.as_slice() else { return None };
    let p = d.displayed();
    (id.0 == Kind::Object
        && !p.fixed().contains(id)
        && matches!(p.item(*id).ok()?.values.get("shape"), Some(Value::Choice(s)) if s != "group"))
    .then_some(*id)
}

pub(super) fn settings(d: &mut Doc, ui: &mut Ui) {
    ui.spacing_mut().interact_size.y = 24.;
    ui.spacing_mut().button_padding.y = 1.;
    ui.spacing_mut().item_spacing.y = 2.;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 1.;
        ui.spacing_mut().button_padding.x = TAB_PAD;
        let shape = shape_object(d);
        if shape.is_none() && d.state.scene.panel == 5 {
            d.state.scene.panel = 0;
        }
        for (i, title) in [
            (0, "配置"),
            (5, "形"),
            (1, "材質"),
            (2, "光と空"),
            (3, "撮影"),
            (4, "効果"),
        ] {
            if i != 5 || shape.is_some() {
                let _tab = ui.choose(&mut d.state.scene.panel, i, title);
                #[cfg(feature = "replay")]
                crate::ui::replay::mark(title, &_tab);
            }
        }
        if d.state.scene.panel != 5 || d.state.nodes.faces != shape {
            nodes::end_faces(d);
        }
    });
    ui.separator();
    if d.state.scene.audition.is_some_and(|trial| match trial {
        Audition::Light(_) => d.state.scene.panel != 2,
        Audition::Effect(_) => d.state.scene.panel != 4,
    }) {
        d.state.scene.audition = None;
        d.cancel_preview();
    }
    let ids = selected(d);
    // カメラと光は、選んだ時にそれぞれの欄を出す。
    if d.state.scene.shown != ids {
        match ids[..] {
            [Obj(Kind::Camera, _)] => d.state.scene.panel = 3,
            [Obj(Kind::Light, _)] => d.state.scene.panel = 2,
            _ if matches!(
                d.state.scene.shown[..],
                [Obj(Kind::Camera | Kind::Light, _)]
            ) && !ids.is_empty() =>
            {
                d.state.scene.panel = 0
            }
            _ => {}
        }
        d.state.scene.shown.clone_from(&ids);
    }
    if d.state.scene.panel > 1 || !ids.iter().any(|id| d.state.scene.highlight.contains(id)) {
        d.state.scene.highlight.clear();
    }
    ui.spacing_mut().scroll.dormant_handle_opacity = 0.95;
    ui.spacing_mut().scroll.floating_width = 6.;
    ScrollArea::vertical()
        .id_salt((d.state.scene.panel, &ids))
        // 短い案内だけのときもスクロールバーを欄の右端に置く。
        .auto_shrink([false, true])
        // 時間のグラフを開いたときも、実際に見える範囲の中央に寄せる。
        .min_scrolled_height(0.)
        .scroll_bar_visibility(
            eframe::egui::containers::scroll_area::ScrollBarVisibility::AlwaysVisible,
        )
        .show(ui, |ui| {
            if d.state.scene.panel == 0 {
                calculations::settings(d, ui);
            }
            if d.state.scene.panel == 5 {
                if let Some(id) = shape_object(d) {
                    nodes::shape_settings(d, ui, id);
                }
                return;
            }
            if d.state.scene.panel == 4 {
                effects::panel(d, ui, ids);
                return;
            }
            if d.state.scene.panel != 0 {
                look::panel(d, ui, ids);
                return;
            }
            if ids.is_empty() {
                ui.label("物を選ぶ");
                return;
            }
            if let [id] = ids.as_slice() {
                ui.horizontal_wrapped(|ui| {
                    let mut title = name(d.displayed().item(*id).unwrap()).to_owned();
                    ui.spacing_mut().item_spacing.x = 3.;
                    ui.spacing_mut().button_padding.x = 3.;
                    let width = (ui.available_width() - 120.).max(44.);
                    if registry::draft(
                        ui,
                        &mut title,
                        |ui, text| {
                            ui.add(
                                TextEdit::singleline(text)
                                    .id(Id::unique("scene-object-name"))
                                    .desired_width(width)
                                    .font(TextStyle::Button),
                            )
                            .accessible_name("物の名前")
                        },
                        false,
                    ) {
                        d.apply_ops(vec![Op::Set(id.at("name"), Value::Text(title))]);
                    }
                    if id.0 == Kind::Object {
                        ui.menu_button("形を差し替える", |ui| menu(d, ui, Some(*id)));
                    }
                });
                if id.0 == Kind::Camera {
                    let p = d.displayed();
                    let stage = p.selected_stage();
                    let active = p.item(stage).ok().and_then(|i| i.link("camera")) == Some(*id);
                    if ui.choice(active, "このカメラで撮る").clicked() && !active {
                        d.apply_ops(vec![Op::Set(stage.at("camera"), Value::Ref(Some(*id)))])
                    }
                }
            }
            ui.spacing_mut().item_spacing.y = 2.;
            ui.spacing_mut().item_spacing.x = 4.;
            ui.spacing_mut().button_padding.x = 3.;
            let mut rows = d.rows();
            transform_rows(d, ui, &mut rows);
            if ids.iter().all(|id| id.0 == Kind::Object) {
                rows.retain(|r| {
                    !matches!(
                        r.field.name,
                        "shape"
                            | "part"
                            | "model"
                            | "motionClip"
                            | "motionStart"
                            | "motionHold"
                            | "parent"
                            | "fixed"
                            | "visible"
                    ) && (r.field.name != "name" || ids.len() != 1)
                });
                rows.retain(|r| {
                    r.ids
                        .iter()
                        .all(|&id| registry::applies(d.displayed(), id, r.field.name))
                });
                d.object_fields(ui, &rows, &REG);
                pivot::switch(d, ui, &roots(d));
                if let [id] = ids.as_slice() {
                    ui.scope(|ui| motion::panel(d, ui, *id));
                }
            } else {
                rows.sort_by_key(|row| match row.field.name {
                    "name" => 0,
                    key => [POS, ROT, SCALE]
                        .iter()
                        .flatten()
                        .position(|&k| k == key)
                        .map_or(10, |i| i + 1),
                });
                let mut section = "";
                for row in rows {
                    if row.field.name == "name" && ids.len() == 1 {
                        continue;
                    }
                    if placement_field(row.field.name) {
                        let heading = if POS.contains(&row.field.name) {
                            "位置"
                        } else if ROT.contains(&row.field.name) {
                            "向き"
                        } else if SCALE.contains(&row.field.name) {
                            "大きさ"
                        } else {
                            "その他"
                        };
                        if heading != section {
                            if !section.is_empty() {
                                ui.separator();
                            }
                            ui.strong(heading);
                            section = heading;
                        }
                        if matches!(row.field.name, "projection" | "type" | "color") {
                            look::fields(d, ui, &ids, &[row.field.name])
                        } else {
                            d.show_row(ui, &row, &REG)
                        }
                    }
                }
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("選んだ物の案を頼む").clicked() {
                    d.state.compare.ask.open = true;
                }
                if ui
                    .button("複製")
                    .on_hover_text(bindings::label(ui.ctx(), "duplicate"))
                    .clicked()
                {
                    copies(d, false)
                }
                if ui
                    .button("削除")
                    .on_hover_text(bindings::label(ui.ctx(), "delete"))
                    .clicked()
                {
                    copies(d, true)
                }
            });
        });
}
pub(super) fn needs_reveal(d: &Doc) -> bool {
    d.state.scene.scroll || selected(d).last().copied() != d.state.scene.listed_object
}

fn object_columns(row: Rect, depth: usize) -> (Rect, Rect) {
    let indent = (depth.min(5) as f32 * 12.).min((row.width() - 148.).max(0.));
    let center = row.left_center() + vec2(78. + indent, 0.);
    let toggle = Rect::from_center_size(center, Vec2::splat(24.));
    let name = Rect::from_min_max(pos2(center.x + 22., row.top()), row.max);
    (toggle, name)
}

#[test]
fn object_names_follow_the_layer_thumbnail_and_leave_room_to_unfold() {
    let row = Rect::from_min_size(Pos2::ZERO, vec2(220., 30.));
    let (toggle, name) = object_columns(row, 0);
    let (nested, child) = object_columns(row.translate(vec2(0., 30.)), 1);
    assert_eq!(name.left(), 60. + 36. + 4.);
    assert!(toggle.right() <= name.left() && nested.right() <= child.left());
    assert!(name.left() < child.left() && row.right() >= child.right());
}

pub(super) fn tree(
    d: &mut Doc,
    ui: &mut Ui,
    row_h: f32,
    layer_id: u64,
    mut layer_row: impl FnMut(&mut Doc, &mut Ui, usize, usize),
) {
    let ids = roots(d);
    let can_group = !ids.is_empty() && ids.iter().all(|x| x.0 == Kind::Object);

    let p = d.displayed();
    let s = p.selected_stage();
    let mut items: Vec<_> = [Kind::Object, Kind::Camera, Kind::Light]
        .into_iter()
        .flat_map(|k| p.items(k))
        .filter(|i| i.stage == Some(s))
        .map(|i| {
            let mut path: Vec<_> = ancestors(p, i.id).collect();
            path.reverse();
            (
                path,
                i.id,
                name(i).to_owned(),
                i.values.get("visible") != Some(&Value::Bool(false)),
                i.values.get("fixed") == Some(&Value::Bool(true)),
            )
        })
        .collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    let parents: std::collections::BTreeSet<_> = items
        .iter()
        .filter_map(|(path, ..)| path.iter().rev().nth(1).copied())
        .collect();
    let sel = selected(d);
    let drawing = d.painting_surface();
    let current = sel.last().copied();
    // 同じ物を選んだまま欄を縮めても、その行が一覧の外に残らないようにする。
    let height = ui.clip_rect().height().round();
    let reveal = current != d.state.scene.listed_object || height < d.state.scene.list_height;
    d.state.scene.list_height = height;
    d.state.scene.listed_object = current;
    if current.is_none() {
        d.state.scene.scroll = false;
    }
    if reveal && let Some(id) = current {
        let path: Vec<_> = ancestors(d.displayed(), id).skip(1).collect();
        for parent in path {
            d.state.scene.folded.remove(&parent);
        }
    }
    for (path, id, title, visible, fixed) in items {
        if path
            .iter()
            .any(|a| *a != id && d.state.scene.folded.contains(a))
        {
            continue;
        }
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::hover());
        let active = sel.contains(&id);
        let painter = ui.painter_at(rect);
        if d.state.scene.highlight.contains(&id) {
            painter.rect_filled(rect, 0, Color32::from_rgb(198, 225, 239));
        }
        if active {
            painter.rect_filled(rect, 0, Color32::from_rgb(255, 229, 202));
            if !drawing {
                painter.rect_filled(Rect::from_min_size(rect.min, vec2(3., row_h)), 0, RED);
            }
        }
        painter.hline(
            rect.x_range(),
            rect.bottom(),
            Stroke::new(1., Color32::from_gray(181)),
        );
        let at = rect.left_center();
        if id.0 == Kind::Object {
            for (x, key, flag, on, off, kind) in [
                (
                    18.,
                    "visible",
                    visible,
                    "隠す",
                    "表示",
                    doc::layers::Icon::Eye(visible),
                ),
                (
                    45.,
                    "fixed",
                    fixed,
                    "解除",
                    "固定",
                    doc::layers::Icon::Lock(fixed),
                ),
            ] {
                let mut area = ui.new_child(
                    UiBuilder::new()
                        .id_salt((id, key))
                        .max_rect(Rect::from_center_size(at + vec2(x, 0.), vec2(27., 26.))),
                );
                if doc::layers::icon(
                    &mut area,
                    kind,
                    &format!("{}を{}", title, if flag { on } else { off }),
                    true,
                )
                .clicked()
                {
                    d.apply_ops(vec![Op::Set(id.at(key), Value::Bool(!flag))]);
                }
            }
        }
        // 目と鍵の右から親の縮小図一つ分を取り、組と物で同じ名前の列を使う。
        let (toggle_rect, name_rect) = object_columns(rect, path.len() - 1);
        if parents.contains(&id) {
            let folded = d.state.scene.folded.contains(&id);
            let toggle = ui.place(
                toggle_rect,
                Button::new(if folded { "▶" } else { "▼" }).frame(false),
            );
            let label = format!("{}を{}", title, if folded { "開く" } else { "畳む" });
            toggle.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
            if toggle.on_hover_text(label).clicked() && !d.state.scene.folded.remove(&id) {
                d.state.scene.folded.insert(id);
            }
        }
        let mut right = rect.right() - 5.;
        if d.state
            .scene
            .picture
            .as_ref()
            .and_then(|pic| pic.scene.motions.get(&id))
            .is_some_and(|info| !info.warnings.is_empty())
        {
            let button = ui.place(
                Rect::from_center_size(pos2(right - 12., rect.center().y), vec2(24., 23.)),
                Button::new("!").frame(false),
            );
            let label = format!("{}の読み込みを確認", title);
            button.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
            if button.on_hover_text(label).clicked() {
                d.editor.workspace().selected = layer_id;
                d.state.screen = Some("scene");
                d.select(vec![id]);
                d.state.scene.panel = 0;
                d.state.scene.warning = Some(id);
            }
            right -= 25.;
        }
        let text_at = name_rect.left_center();
        painter.text(
            text_at,
            Align2::LEFT_CENTER,
            fitted(ui, &title, (right - text_at.x).max(0.), 13.),
            FontId::proportional(13.),
            DARK,
        );
        let r = ui.interact(
            Rect::from_min_max(
                pos2(toggle_rect.right(), rect.top()),
                pos2(right, rect.bottom()),
            ),
            ui.scope_id().with(("object", id)),
            Sense::click(),
        );
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &title));
        if current == Some(id) && (reveal || d.state.scene.scroll) {
            // 選んだ物の上に残せる行を数え、先頭の行を不透明度の下に揃える。
            let above = ((rect.top() - ui.clip_rect().top()) / row_h)
                .round()
                .clamp(0., (height / row_h).floor().max(1.) - 1.);
            ui.scroll_to_rect(
                rect.translate(vec2(0., -above * row_h)),
                Some(eframe::egui::Align::Min),
            );
            d.state.scene.scroll = false;
        }
        if r.clicked() {
            // 不透明度と「…」も、選んだ物が入っている層に合わせる。
            d.editor.workspace().selected = layer_id;
            choose(d, id, ui.input(|i| i.modifiers.shift), r.double_clicked());
        }
        if r.secondary_clicked() && !active {
            d.editor.workspace().selected = layer_id;
            d.state.screen = Some("scene");
            d.select(vec![id]);
        }
        calculations::drop_on(d, ui, &r, id);
        r.context_menu(|ui| {
            effect_menu(d, ui);
            if let Some(node) = calculations::source(d, &[id]) {
                calculations::menu(d, ui, node);
            }
            let mut draft = title.clone();
            if registry::draft(
                ui,
                &mut draft,
                |ui, text| {
                    ui.text_edit_singleline(text)
                        .accessible_name("名前を変える")
                },
                false,
            ) {
                d.apply_ops(vec![Op::Set(id.at("name"), Value::Text(draft))]);
            }
            if active
                && can_group
                && ids.len() >= 2
                && ui
                    .button("グループにする")
                    .on_hover_text(bindings::label(ui.ctx(), "group"))
                    .clicked()
            {
                group(d, false);
                ui.close();
            }
            if parents.contains(&id)
                && ui
                    .button("グループを解除")
                    .on_hover_text(bindings::label(ui.ctx(), "ungroup"))
                    .clicked()
            {
                group(d, true);
                ui.close();
            }
        });
        r.on_hover_text(title);
        if !d.state.scene.folded.contains(&id) {
            d.face_row(ui, id);
            let attached: Vec<_> = d
                .editor
                .project()
                .layers()
                .iter()
                .enumerate()
                .rev()
                .filter(|(_, l)| {
                    l.stage == s && l.values.get("follow").and_then(Value::id) == Some(id)
                })
                .map(|(i, _)| i)
                .collect();
            for i in attached {
                layer_row(d, ui, i, path.len());
            }
        }
    }
}
fn placement_field(key: &str) -> bool {
    !matches!(
        key,
        "shape"
            | "part"
            | "model"
            | "motionClip"
            | "motionStart"
            | "motionHold"
            | "parent"
            | "fixed"
            | "visible"
            | "dark"
            | "bright"
            | "duotone"
    )
}
const LIGHT: &str = "光";
const CAMERA: &str = "カメラ";
fn add_light(d: &mut Doc) {
    let p = d.editor.project();
    let s = p.selected_stage();
    let light = p.next_id(Kind::Light);
    insert(
        d,
        Item::new(light, Some(s))
            .with("name", Value::Text("光".into()))
            .with("type", Value::Choice("point".into()))
            .with("position.y", Value::Number(2.)),
        None,
    );
}
fn add_camera(d: &mut Doc) {
    let p = d.editor.project();
    let item = camera(p.next_id(Kind::Camera), p.selected_stage());
    insert(d, item, None);
}
const GLB: &str = "GLBを選ぶ…";
fn pick_glb(d: &mut Doc, old: Option<Obj>) {
    let (tx, rx) = std::sync::mpsc::channel();
    d.state.scene.file = Some(rx);
    d.state.scene.replacing = old;
    std::thread::spawn(move || {
        let _ = tx.send(
            rfd::FileDialog::new()
                .add_filter("GLB", &["glb"])
                .pick_file(),
        );
    });
}
pub(super) fn shape_choice(d: &Doc, out: &mut commands::Choices) {
    if let Some(id) = shape_object(d) {
        let mut words =
            String::from("押し出し 面を押し出す 形の足し引き 合わせる 抜く 重なりだけ残す 寸法");
        for (key, label) in [("cornerRadius", " 角の丸み"), ("detail", " 細部の量")] {
            if registry::applies(d.displayed(), id, key) {
                words.push_str(label);
            }
        }
        out.selected("立体の形", &words, |d| {
            d.settings_hidden = false;
            d.show_pane(doc::Tab::Settings);
            d.state.screen = Some("scene");
            d.state.scene.panel = 5;
        });
    }
}
pub(super) fn choices(d: &Doc, out: &mut commands::Choices) {
    if d.state.scene.file.is_none() {
        out.run(GLB, "3d model import モデル", |d| pick_glb(d, None));
    }
    for (i, v) in coast::catalog().iter().enumerate() {
        out.run(&format!("{}を追加", v.name), v.category, move |d| {
            let p = d.editor.project();
            let item = coast::catalog()[i].object(p.next_id(Kind::Object), p.selected_stage());
            insert(d, item, None);
        });
    }

    let ids = selected(d);
    shape_choice(d, out);
    for (label, shape) in SHAPES {
        out.run(
            &format!("{label}を追加"),
            &format!("立体 mesh add {shape}"),
            move |d| primitive(d, label, shape, None),
        );
        if let [id] = ids.as_slice()
            && id.0 == Kind::Object
        {
            let id = *id;
            out.selected(&format!("{label}に差し替える"), shape, move |d| {
                primitive(d, label, shape, Some(id))
            });
        }
    }
    out.run(&format!("{LIGHT}を追加"), "light 光源", add_light);
    out.run(&format!("{CAMERA}を追加"), "camera", add_camera);
    if d.screen_id() != "scene" {
        return;
    }
    if d.state.scene.side {
        for (label, run) in VIEW {
            out.run(label, "reset view align camera 構図", run);
        }
        out.run("完成画面で効果を見る", "effects", |d| {
            set_view(d, false)
        });
    }
    if !d.state.groups.is_empty() {
        out.run("グループの外へ", "group", escape);
    }
    if !ids.is_empty() && matches!(d.state.scene.mode, 1 | 2) {
        pivot::choices(d, out, &ids);
    }
    if !ids.is_empty() {
        out.selected("選んだ物の案を頼む", "AI", |d| {
            d.state.compare.ask.open = true
        });
    }
    if let [id] = ids.as_slice()
        && id.0 == Kind::Camera
    {
        let id = *id;
        let stage = d.displayed().selected_stage();
        if d.displayed()
            .item(stage)
            .ok()
            .and_then(|i| i.link("camera"))
            != Some(id)
        {
            out.selected("このカメラで撮る", "active camera", move |d| {
                d.apply_ops(vec![Op::Set(stage.at("camera"), Value::Ref(Some(id)))])
            });
        }
    }
    if let Some(first) = ids.first() {
        for field in theo_core::fields::fields_for(first.0) {
            use theo_core::fields::Type;
            if placement_field(field.name)
                && ids
                    .iter()
                    .all(|&id| registry::applies(d.displayed(), id, field.name))
                && matches!(
                    field.ty,
                    Type::Number
                        | Type::Int
                        | Type::Text
                        | Type::Choice(_)
                        | Type::Bool
                        | Type::Color
                        | Type::Vec2
                        | Type::Vec3
                )
                && ids
                    .iter()
                    .all(|id| d.displayed().read_value(&id.at(field.name)).is_ok())
            {
                out.field(ids.clone(), field.name, "配置");
            }
        }
    }
    if let [id] = ids.as_slice()
        && id.0 == Kind::Object
    {
        motion::choices(d, out, *id);
        let id = *id;
        out.selected("GLBに差し替える", "model", move |d| {
            pick_glb(d, Some(id))
        });
        for v in coast::catalog() {
            out.selected(
                &format!("{}に差し替える", v.name),
                v.category,
                move |d| {
                    let p = d.editor.project();
                    let item = v.object(p.next_id(Kind::Object), p.selected_stage());
                    insert(d, item, Some(id));
                },
            );
        }
    }
    look::choices(d, out, &ids);
    effects::choices(d, out, ids);
}
fn menu(d: &mut Doc, ui: &mut Ui, old: Option<Obj>) {
    ui.set_width(268.);
    let p = d.editor.project();
    let s = p.selected_stage();
    let id = p.next_id(Kind::Object);
    if let Some(target) = old {
        let candidates: Vec<_> = p.items(Kind::Object)
            .filter(|i| i.stage == Some(s) && i.id != target
                && matches!(i.values.get("shape"), Some(Value::Choice(shape)) if shape != "group"))
            .cloned().collect();
        if !candidates.is_empty() {
            ui.menu_button("作品の中から", |ui| {
                ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                    for item in candidates {
                        if ui.button(name(&item)).clicked() {
                            insert(d, item, old);
                            ui.close();
                            break;
                        }
                    }
                });
            });
        }
    }

    if !std::mem::replace(&mut d.state.scene.browsing, true) {
        ui.ctx().request_repaint();
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.;
        for (label, shape) in SHAPES {
            let button = d.state.scene.tile(ui, label, 43., |g| {
                render::scene::coast::shape_thumbnail(shape, g)
            });
            if button.clicked() {
                primitive(d, label, shape, old);
                ui.close()
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        if old.is_none() {
            if ui.button(LIGHT).clicked() {
                add_light(d);
                ui.close()
            }
            if ui.button(CAMERA).clicked() {
                add_camera(d);
                ui.close()
            }
        }
        if ui.button(GLB).clicked() {
            pick_glb(d, old);
            ui.close()
        }
    });
    if old.is_none() {
        d.spark_tiles(ui);
    }
    ui.separator();
    if old.is_none() {
        d.panel_menu(ui);
    }
    ui.add(TextEdit::singleline(&mut d.state.scene.search).hint_text("名前・分類で検索"));
    ScrollArea::vertical().max_height(320.).show(ui, |ui| {
        let found: Vec<_> = coast::catalog()
            .iter()
            .filter(|v| format!("{}{}", v.category, v.name).contains(&d.state.scene.search))
            .collect();
        for group in found.chunk_by(|a, b| a.category == b.category) {
            ui.strong(group[0].category);
            for line in group.chunks(3) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.;
                    for v in line {
                        let button = d.state.scene.tile(ui, v.name, 84., |g| v.thumbnail(g));
                        if button.clicked() {
                            insert(d, v.object(id, s), old);
                            ui.close()
                        }
                    }
                });
            }
        }
        if found.is_empty() {
            ui.label("一致する物がありません");
        }
    });
}
fn paint_image(ui: &Ui, t: &TextureHandle, r: Rect) {
    ui.painter().image(
        t.id(),
        r,
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        Color32::WHITE,
    );
}

struct Picture {
    stamp: (u64, f64, Mat4, u32, bool),
    scene: Scene,
    side: Scene,
    tex: Option<TextureHandle>,
    outlines: HashMap<Obj, Vec<Pos2>>,
    region: Option<(Rect, Rect)>,
    cam: Mat4,
    work: Mat4,
}
impl State {
    /// 絵の下に名前を添えた、置ける物の一つ。
    fn tile(
        &mut self,
        ui: &mut Ui,
        name: &'static str,
        width: f32,
        make: impl FnOnce(&render::scene::Painter) -> std::io::Result<Vec<u8>>,
    ) -> Response {
        let picture = width.min(64.);
        let (rect, hit) = ui.allocate_exact_size(vec2(width, picture + 20.), Sense::click());
        hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        #[cfg(feature = "replay")]
        super::replay::mark(name, &hit);
        if !ui.is_rect_visible(rect) {
            return hit;
        }
        if hit.hovered() || hit.has_focus() {
            ui.painter().rect_filled(rect, 3, PANEL);
        }
        if let Some(g) = &self.painter {
            let texture = self.thumbs.entry(name).or_insert_with(|| {
                let pix = make(g).unwrap_or_else(|_| vec![0; 128 * 128 * 4]);
                ui.ctx().load_texture(
                    name,
                    ColorImage::from_rgba_unmultiplied([128, 128], &pix),
                    Default::default(),
                )
            });
            let at = Rect::from_center_size(
                rect.center_top() + vec2(0., picture / 2. + 1.),
                Vec2::splat(picture - 4.),
            );
            paint_image(ui, texture, at);
        }
        ui.painter().text(
            rect.center_bottom() - vec2(0., 2.),
            Align2::CENTER_BOTTOM,
            name,
            FontId::proportional(12.),
            DARK,
        );
        hit
    }
    pub(super) fn prepare(&mut self, r: &render::Renderer) {
        self.painter
            .get_or_insert_with(|| render::scene::Painter::new(r));
    }
    fn refresh(
        &mut self,
        p: &Project,
        f: &theo_core::Frame,
        ui: &Ui,
        w: u32,
    ) -> Result<(), String> {
        let Some(g) = &self.painter else {
            return Ok(());
        };
        let Some(id) = p.item(f.stage)?.link("camera") else {
            self.picture = None;
            return Ok(());
        };
        let cam = world(f, id);
        let work = self.orbit.unwrap_or(cam);
        let stamp = (
            f.render_stamp(),
            p.workspace.time,
            work,
            w,
            self.drag.is_some(),
        );
        if self.picture.as_ref().is_some_and(|i| i.stamp == stamp) {
            return Ok(());
        }
        let combined = super::has_combination(p);
        let calculated = self.calculated.as_ref().and_then(|c| c.get(f));
        if combined && calculated.is_none() {
            return Ok(());
        }
        // 配置のドラッグ中は既存の三角形を使い、確定時に両視点を描き直す。
        if !combined
            && self.drag.as_ref().is_some_and(|drag| {
                !drag.base.is_empty() && drag.base.iter().all(|(id, _, _)| id.0 == Kind::Object)
            })
            && let Some(pic) = &mut self.picture
            && pic.stamp.1 == p.workspace.time
            && pic.stamp.2 == work
            && pic.stamp.3 == w
            && pic.scene.update_transforms(f).is_ok()
            && pic.side.update_transforms(f).is_ok()
        {
            pic.outlines.clear();
            if let Some(tex) = &mut pic.tex {
                let Some(pixels) = g.try_rgba(&pic.side, w, tex.resolution()[1] as u32) else {
                    ui.ctx().request_repaint();
                    return Ok(());
                };
                let pixels = pixels.map_err(|e| e.to_string())?;
                tex.set(
                    ColorImage::from_rgba_unmultiplied(tex.resolution(), &pixels),
                    Default::default(),
                );
            }
            pic.stamp = stamp;
            return Ok(());
        }
        let mut files = HashMap::new();
        let mut missing = HashMap::new();
        if !combined {
            for asset in p
                .items(Kind::Object)
                .filter(|o| o.stage == Some(f.stage))
                .filter_map(|o| o.link("model"))
                .chain(
                    f.values
                        .iter()
                        .filter(|(a, _)| matches!(a.0.0, Kind::Binding | Kind::Sky))
                        .filter_map(|(_, v)| v.value.id().filter(|id| id.0 == Kind::Asset)),
                )
            {
                if files.contains_key(&asset) {
                    continue;
                }
                let mut bytes = vec![];
                if p.asset_file(asset)
                    .ok()
                    .and_then(|a| a.open_verified().ok())
                    .and_then(|mut file| file.read_to_end(&mut bytes).ok())
                    .is_none()
                {
                    for obj in p
                        .items(Kind::Object)
                        .filter(|i| i.link("model") == Some(asset))
                    {
                        missing.insert(obj.id.at("visible"), Value::Bool(false));
                    }
                    continue;
                }
                files.insert(asset, std::sync::Arc::new(bytes));
            }
        }
        let (pw, ph) = p.size();
        let h = ((w as f32 * ph as f32 / pw as f32).round() as u32).clamp(1, 1440);
        let scene = if let Some(scene) = calculated.filter(|_| combined) {
            scene.clone()
        } else {
            Scene::from_frame_with(f, pw, ph, &files, &missing).map_err(|e| e.to_string())?
        };
        let settings = local_ops(id, work)
            .into_iter()
            .filter_map(|op| {
                if let Op::Set(a, v) = op {
                    Some((a, v))
                } else {
                    None
                }
            })
            .chain(missing.clone())
            .collect();
        let side = if w > 1 {
            scene
                .with_camera(f, w, h, &settings)
                .map_err(|e| e.to_string())?
        } else {
            scene.clone()
        };
        let tex = if w > 1 {
            let Some(pixels) = g.try_rgba(&side, w, h) else {
                ui.ctx().request_repaint();
                return Ok(());
            };
            let pixels = pixels.map_err(|e| e.to_string())?;
            Some(ui.ctx().load_texture(
                "シーン",
                ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &pixels),
                Default::default(),
            ))
        } else {
            None
        };
        self.picture = Some(Picture {
            outlines: Default::default(),
            region: None,
            stamp,
            scene,
            side,
            tex,
            cam,
            work,
        });
        if !missing.is_empty() {
            return Err("立体の読み込みに失敗しました。一覧からGLBを差し替えてください。".into());
        }
        Ok(())
    }
}
fn project(m: Mat4, r: Rect, v: Vec3) -> Pos2 {
    let a = m.project_point3(v);
    r.center() + vec2(a.x * r.width(), -a.y * r.height()) * 0.5
}
fn point(m: Mat4, r: Rect, q: Pos2, z: f32) -> Vec3 {
    let t = (q - r.min) / r.size();
    m.inverse()
        .project_point3(Vec3::new(2. * t.x - 1., 1. - 2. * t.y, z))
}
fn center(f: &theo_core::Frame, ids: &[Obj]) -> Vec3 {
    ids.iter()
        .map(|&id| world(f, id).w_axis.truncate())
        .sum::<Vec3>()
        / ids.len().max(1) as f32
}
struct Drag {
    start: Pos2,
    mask: usize,
    base: Vec<(Obj, Mat4, Mat4)>,
    pivot: Vec3,
    mode: usize,
}
fn movement(drag: &Drag, delta: Vec2, mut v: Vec3, snap: bool, individual: bool) -> Vec<Op> {
    let step = |x: f32, s: f32| if snap { (x / s).round() * s } else { x };
    let mut scale = Vec3::ONE;
    let mut axis = Vec3::ZERO;
    for i in 0..3 {
        if drag.mask & (1 << i) == 0 {
            v[i] = 0.
        } else {
            v[i] = step(v[i], 0.1);
            scale[i] = step(1. + (delta.x - delta.y) / 100., 0.1).max(0.01);
            axis[i] = 1.
        }
    }
    let mut ops = vec![];
    for &(id, m, inv) in &drag.base {
        let pivot = if individual {
            m.w_axis.truncate()
        } else {
            drag.pivot
        };
        let t = Mat4::from_translation(pivot);
        let next = match drag.mode {
            1 => {
                t * Mat4::from_axis_angle(
                    if drag.mask == 7 {
                        Vec3::Y
                    } else {
                        axis.normalize()
                    },
                    step(delta.x - delta.y, 15.).to_radians(),
                ) * t.inverse()
                    * m
            }
            2 if individual => m * Mat4::from_scale(scale),
            2 => t * Mat4::from_scale(scale) * t.inverse() * m,
            _ => Mat4::from_translation(v) * m,
        };
        if drag.mode == 0 {
            // 横へ動かしただけで、高さの途中にキーや手直しを足さない。
            let before = (inv * m).w_axis.truncate();
            let after = (inv * next).w_axis.truncate();
            for (i, field) in POS.into_iter().enumerate() {
                if before[i] != after[i] {
                    ops.push(Op::Set(id.at(field), Value::Number(f64::from(after[i]))));
                }
            }
        } else {
            ops.extend(local_ops(id, inv * next))
        }
    }
    ops
}
// 正面から見て重なる軸は、斜めの取っ手で奥行きを動かす。
fn axis_dirs(m: Mat4, r: Rect, c: Vec3) -> [Vec2; 3] {
    let o = project(m, r, c);
    let mut dirs = Vec3::AXES.map(|a| project(m, r, c + a * 0.01) - o);
    let shortest = (0..3)
        .min_by(|&a, &b| dirs[a].length_sq().total_cmp(&dirs[b].length_sq()))
        .unwrap();
    dirs = dirs.map(|v| v.normalized());
    let a = dirs[(shortest + 1) % 3];
    let b = dirs[(shortest + 2) % 3];
    if dirs[shortest] == Vec2::ZERO || [a, b].iter().any(|v| v.dot(dirs[shortest]).abs() > 0.97) {
        dirs[shortest] = -(a + b).normalized();
    }
    dirs
}
fn constrained(m: Mat4, r: Rect, c: Vec3, start: Pos2, q: Pos2, mask: usize) -> Vec3 {
    let z = m.project_point3(c).z;
    if mask == 7 {
        return point(m, r, q, z) - point(m, r, start, z);
    }
    let units = point(m, r, start + Vec2::X, z).distance(point(m, r, start, z));
    let dirs = axis_dirs(m, r, c);
    let delta = q - start;
    let mut axes = (0..3).filter(|i| mask & (1 << i) != 0);
    let i = axes.next().unwrap();
    let a = dirs[i];
    if let Some(j) = axes.next() {
        let b = dirs[j];
        let det = a.x * b.y - a.y * b.x;
        if det.abs() > 0.01 {
            return (Vec3::AXES[i] * (delta.x * b.y - delta.y * b.x)
                + Vec3::AXES[j] * (a.x * delta.y - a.y * delta.x))
                * (units / det);
        }
    }
    Vec3::AXES[i] * delta.dot(a) * units
}
const AXES: [Color32; 3] = [
    Color32::from_rgb(173, 119, 22),
    Color32::from_rgb(37, 133, 89),
    Color32::from_rgb(47, 112, 187),
];
pub(super) fn axis(key: &str) -> Option<(&'static str, Color32)> {
    let i = [POS, ROT, SCALE].iter().flatten().position(|&k| k == key)? % 3;
    Some((["X", "Y", "Z"][i], AXES[i]))
}
fn handles(ui: &Ui, r: Rect, m: Mat4, c: Vec3, mode: usize, q: Pos2) -> usize {
    let p = ui.painter().with_clip_rect(r);
    let o = project(m, r, c);
    let mut mask = 0;
    let colors = AXES;
    let dirs = axis_dirs(m, r, c);
    for i in 0..3 {
        let color = colors[i];
        let dir = dirs[i];
        let end = o + dir * 65.;
        if mode == 1 {
            let radius = 32. + 11. * i as f32;
            p.circle_stroke(o, radius, (1.5, color));
            if (o.distance(q) - radius).abs() < 5. {
                mask = 1 << i
            }
        } else {
            if mode == 0 {
                let b = dirs[(i + 1) % 3];
                let mid = o + (dir + b) * 20.;
                p.add(Shape::convex_polygon(
                    vec![
                        mid - dir * 6. - b * 6.,
                        mid + dir * 6. - b * 6.,
                        mid + dir * 6. + b * 6.,
                        mid - dir * 6. + b * 6.,
                    ],
                    colors[(i + 2) % 3].gamma_multiply(0.75),
                    Stroke::NONE,
                ));
                if q.distance(mid) < 8. {
                    mask = (1 << i) | (1 << ((i + 1) % 3))
                }
                p.arrow(o + dir * 14., dir * 51., (1.5, color));
            } else {
                p.line_segment([o + dir * 14., end], (1.5, color));
                p.rect_filled(Rect::from_center_size(end, Vec2::splat(7.)), 1., color);
            }
            if (q - o).dot(dir) > 32. && q.distance(o + dir * (q - o).dot(dir).min(65.)) < 7. {
                mask = 1 << i
            }
        }
        p.text(
            end + dir * 9.,
            Align2::CENTER_CENTER,
            ["X", "Y", "Z"][i],
            FontId::proportional(13.),
            color,
        );
    }
    p.circle_stroke(o, 6., (1., Color32::WHITE));
    if o.distance(q) < 7. { 7 } else { mask }
}

fn draw(d: &mut Doc, ui: &mut Ui) {
    if let Some(rx) = &d.state.scene.file {
        if let Ok(path) = rx.try_recv() {
            d.state.scene.file = None;
            if let Some((ids, key)) = d.state.scene.image.take() {
                if let Some(path) = path {
                    import_map(d, path, ids.iter().map(|id| id.at(key)).collect());
                }
            } else if let Some(path) = path {
                if let Some(old) = d.state.scene.replacing.take() {
                    d.import_file(
                        path,
                        "glb",
                        move |d, input, _| place_asset(d, input, Some(old)),
                        Pos2::ZERO,
                    )
                } else {
                    imported(d, incoming::Input::File(path), Pos2::ZERO)
                }
            } else {
                d.state.scene.replacing = None
            }
        } else {
            ui.ctx().request_repaint_after(Duration::from_millis(100))
        }
    }
    let keys = std::mem::take(&mut d.state.scene.focus_selection);
    draw_image(d, ui, keys);
}
pub(super) fn view_switch(d: &mut Doc, ui: &mut Ui) {
    let mut side = d.state.scene.side;
    ui.choose(&mut side, false, "完成画面");
    ui.choose(&mut side, true, "シーン");
    set_view(d, side);
}
pub(super) fn set_view(d: &mut Doc, side: bool) {
    if side != d.state.scene.side {
        d.state.scene.side = side;
        d.state.scene.last = None;
    }
}
type Run = fn(&mut Doc);
const VIEW: [(&str, Run); 2] = [
    ("視点を戻す", reset_view),
    ("カメラをこの視点に合わせる", frame_view),
];
fn frame_view(d: &mut Doc) {
    let p = d.displayed();
    let stage = p.selected_stage();
    let (Some(view), Some(cam)) = (
        d.state.scene.orbit,
        p.item(stage).ok().and_then(|s| s.link("camera")),
    ) else {
        return;
    };
    let mut cache = Default::default();
    let Ok(f) = theo_core::evaluate(p, stage, p.workspace.time.into(), &mut cache) else {
        return;
    };
    let up = parent(p, cam).map_or(Mat4::IDENTITY, |id| world(f, id).inverse());
    let Some(ops) = super::motion::transform(d, local_ops(cam, up * view)) else {
        return;
    };
    let revision = d.editor.project().revision;
    d.apply_ops(ops);
    if d.editor.project().revision != revision {
        d.state.scene.orbit = None;
        d.state.scene.last = None;
    }
}
fn reset_view(d: &mut Doc) {
    d.state.scene.orbit = None;
    d.state.scene.last = None;
    d.state.scene.focus = None;
}
pub(super) fn toolbar(d: &mut Doc, ui: &mut Ui) {
    if (d.state.scene.has_motion() || d.state.compare.view.mode().active())
        && !d.state.motion.open
        && ui
            .button(if d.state.playing { "停止" } else { "再生" })
            .clicked()
    {
        super::motion::play(d);
    }

    if d.state.scene.side && d.state.scene.orbit.is_some() {
        for (label, run) in VIEW {
            let button = ui.button(label);
            #[cfg(feature = "replay")]
            super::replay::mark(label, &button);
            if button.clicked() {
                run(d);
            }
        }
    }
    if !d.state.groups.is_empty() && ui.button("グループの外へ").clicked() {
        escape(d)
    }
}
fn draw_image(d: &mut Doc, ui: &mut Ui, keys: bool) {
    let (area, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    ui.painter().rect_filled(area, 0., SURROUND);
    let p = d.displayed().clone();
    let (w, h) = p.size();
    let size = vec2(w as f32, h as f32);
    let scale = ui.pixels_per_point();
    let fit = ((area.width() - 16.) / size.x)
        .min((area.height() - 16.) / size.y)
        .max(0.01);
    if !d.state.compare.view.mode().active() && !d.state.compare.ask.open {
        d.keep_whole(area.size(), size / scale);
    }
    if d.fit {
        let ws = d.editor.workspace();
        ws.zoom = fit * scale;
        ws.pan = [0.; 2];
        d.fit = false;
    }
    let ws = &d.editor.project().workspace;
    let r = if d.state.scene.side {
        Rect::from_center_size(area.center(), size * fit)
    } else {
        let extent = size * ws.zoom / scale;
        Rect::from_min_size(
            ((area.center() + Vec2::from(ws.pan) - extent * 0.5) * scale).round() / scale,
            extent,
        )
    };
    if r.width() < 2. || r.height() < 2. {
        return;
    }
    let mut cache = Default::default();
    let Ok(f) = theo_core::evaluate(
        &p,
        p.selected_stage(),
        Time::from(p.workspace.time),
        &mut cache,
    ) else {
        return;
    };
    let side = d.state.scene.side;
    let thumb = size * (area.width() * 0.24 / size.x).min(area.height() * 0.25 / size.y);
    let small = Rect::from_min_size(area.max - thumb - Vec2::splat(9.), thumb);
    let show_small = side
        || (d.state.scene.orbit.is_some()
            && (d.state.scene.panel == 3
                || (d.state.scene.panel == 0
                    && selected(d).iter().any(|id| id.0 == Kind::Camera))));
    if let Err(e) = d.state.scene.refresh(
        &p,
        f,
        ui,
        if side {
            r.width().clamp(100., 1600.) as u32
        } else if show_small {
            thumb.x.clamp(2., 1600.) as u32
        } else {
            1
        },
    ) {
        d.error = e;
        return;
    }
    let Some(mut pic) = d.state.scene.picture.take() else {
        ui.painter().text(
            area.center(),
            Align2::CENTER_CENTER,
            "「追加」",
            FontId::proportional(16.),
            WHITE,
        );
        return;
    };
    for (rect, work) in [(r, side)]
        .into_iter()
        .chain(show_small.then_some((small, !side)))
    {
        if work && (side || d.state.scene.orbit.is_some() || d.state.scene.drag.is_none()) {
            if let Some(tex) = &pic.tex {
                paint_image(ui, tex, rect);
            }
        } else if let Some(t) = d.texture {
            ui.painter().image(
                t,
                rect,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
    }
    // 構図の線は完成画面に重ねる。シーンを回して見ている間は、小さい完成画面に出す。
    if !side || show_small {
        let rect = if side { small } else { r };
        d.state.compare.view.guides.paint(
            &ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())),
            rect,
            (w, h),
            false,
        );
    }
    let resp = ui.interact(r, ui.scope_id().with("picture"), Sense::click_and_drag());
    if show_small {
        ui.painter()
            .rect_stroke(small, 2., (1., WHITE), StrokeKind::Outside);
        let caption = ui.painter().layout_no_wrap(
            if side { "完成画面" } else { "シーン" }.into(),
            FontId::proportional(13.),
            WHITE,
        );
        let pos = small.left_top() + vec2(4., -caption.size().y - 3.);
        ui.painter().rect_filled(
            Rect::from_min_size(pos, caption.size()).expand2(vec2(4., 2.)),
            2.,
            DARK,
        );
        ui.painter().galley(pos, caption, WHITE);
    }
    if show_small
        && ui
            .interact(small, ui.scope_id().with("swap"), Sense::click())
            .clicked()
    {
        d.state.scene.side = !side;
        d.state.scene.last = None
    } else {
        interact(d, ui, &mut pic, f, resp, keys)
    }
    d.state.scene.picture = Some(pic);
}

// 三角形が覆う区間を走査線ごとに集める。穴のある形も外周と同じように縁取る。
fn outline(clip: Rect, scene: &Scene, id: Obj, r: Rect) -> Vec<Pos2> {
    let mut edge = Vec::new();
    if !clip.is_positive() {
        return edge;
    }
    let w = clip.width().ceil() as usize + 2;
    let h = clip.height().ceil() as usize + 2;
    let mut mask = vec![false; w * h];
    for tri in scene.projected_triangles(id) {
        let mut v = tri.map(|p| r.center() - clip.min + vec2(p.x, -p.y) * r.size() * 0.5);
        v.sort_by(|a, b| a.y.total_cmp(&b.y));
        let [a, b, c] = v;
        for y in (a.y.ceil() as usize)..(c.y.ceil() as usize).min(h - 2) {
            let x = |a: Vec2, b: Vec2| {
                (a.x + (b.x - a.x) * (y as f32 - a.y) / (b.y - a.y)).ceil() as usize
            };
            let l = x(a, c);
            let u = if (y as f32) < b.y { x(a, b) } else { x(b, c) };
            let row = (y + 1) * w + 1;
            mask[row + l.min(u).min(w - 2)..row + l.max(u).min(w - 2)].fill(true);
        }
    }
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            if mask[i] && !(mask[i - 1] && mask[i + 1] && mask[i - w] && mask[i + w]) {
                edge.push(clip.min + vec2(x as f32 - 0.5, y as f32 - 0.5));
            }
        }
    }
    edge
}
fn interact(
    d: &mut Doc,
    ui: &Ui,
    pic: &mut Picture,
    f: &theo_core::Frame,
    resp: Response,
    keys: bool,
) {
    let r = resp.rect;
    d.rect = r;
    let side = d.state.scene.side;
    let (scene, cam) = if side {
        (&pic.side, pic.work)
    } else {
        (&pic.scene, pic.cam)
    };
    if d.state.scene.panel == 5
        && let Some(id) = d.state.nodes.faces
        && shape_object(d) == Some(id)
    {
        if pic.stamp.0 == f.render_stamp() && pic.stamp.1 == d.displayed().workspace.time {
            nodes::face_input(d, ui, &resp, scene, f, id);
        }
        return;
    }
    let m = scene.view_projection();
    let q = ui.input(|i| i.pointer.interact_pos()).unwrap_or(r.min);
    if resp.contains_pointer() && d.state.calculations.dragging() {
        let uv = (q - r.min) / r.size();
        if let Some(id) = scene.pick(uv.x, uv.y) {
            calculations::drop_on(d, ui, &resp, id);
        }
    }
    resp.context_menu(|ui| {
        if let Some(node) = calculations::source(d, &d.state.selection) {
            calculations::menu(d, ui, node);
        }
        effect_menu(d, ui);
    });
    let start = ui.input(|i| i.pointer.press_origin()).unwrap_or(q);
    let mods = ui.input(|i| i.modifiers);
    let ids = roots(d);
    let c = center(f, &ids);
    if let Some(id) = d.state.calculations.invalid.filter(|id| ids.contains(id)) {
        ui.painter().text(
            project(m, r, center(f, &[id])),
            Align2::CENTER_CENTER,
            "×",
            FontId::proportional(24.),
            RED,
        );
    }
    let mode = pivot::mode(d.displayed(), &ids);
    let placed = if mode == "placed" {
        pivot::placed(d.displayed(), f, &ids).unwrap_or(c)
    } else {
        c
    };
    let handle = if d.state.scene.mode == 0 { c } else { placed };
    let eye = cam.w_axis.truncate();
    let focus = d
        .state
        .scene
        .focus
        .unwrap_or_else(|| cam.transform_point3(Vec3::NEG_Z * 6.));
    let wheel = if resp.hovered() {
        ui.input(|i| {
            i.events
                .iter()
                .filter_map(|e| {
                    if let Event::MouseWheel { delta, .. } = e {
                        Some(delta.y)
                    } else {
                        None
                    }
                })
                .sum::<f32>()
        })
    } else {
        0.
    };
    let mut work = cam;
    if side {
        let delta = resp.drag_delta();
        let mut target = focus;
        if keys && !ids.is_empty() {
            target = c;
            work.w_axis = (c + cam.z_axis.truncate() * 4.).extend(1.)
        } else if resp.dragged_by(PointerButton::Middle) {
            let shift = cam.transform_vector3(Vec3::new(-delta.x, delta.y, 0.))
                * eye.distance(focus)
                / r.height();
            target += shift;
            work.w_axis += shift.extend(0.)
        } else if (mods.alt && resp.dragged()) || resp.dragged_by(PointerButton::Secondary) {
            let rot = Mat4::from_rotation_y(-delta.x * 0.01)
                * Mat4::from_axis_angle(cam.x_axis.truncate(), -delta.y * 0.01);
            work = Mat4::from_translation(focus) * rot * Mat4::from_translation(-focus) * cam;
        } else if wheel != 0. {
            let dist = (eye.distance(focus) * (-wheel * 0.003).exp()).clamp(0.4, 115.);
            work.w_axis = (focus + (eye - focus).normalize_or_zero() * dist).extend(1.);
        }
        if work != cam {
            d.state.scene.focus = Some(target);
            d.state.scene.orbit = Some(work);
            d.state.scene.last = None;
            ui.ctx().request_repaint()
        }
    } else if wheel != 0. && mods.alt {
        let mut ops = vec![];
        for &id in &ids {
            let at = world(f, id).w_axis.truncate();
            let ray = at - eye;
            let depth = -cam.inverse().transform_point3(at).z;
            if depth > 0.1 {
                let shift =
                    wheel.signum() * (if mods.shift { 0.05 } else { 0.5f32 }).min(depth - 0.1);
                let next = at - ray * (shift / depth);
                let inv =
                    parent(d.displayed(), id).map_or(Mat4::IDENTITY, |x| world(f, x).inverse());
                ops.extend(vector(id, POS, inv.transform_point3(next)))
            }
        }
        d.apply_ops(ops)
    }
    // 撮っているカメラの取っ手は、そのカメラの目の前に重なるので出さない。
    let filming = d
        .displayed()
        .item(f.stage)
        .ok()
        .and_then(|s| s.link("camera"));
    let through = ids.len() == 1
        && ids.first().copied() == filming
        && (!side || d.state.scene.orbit.is_none());
    let show_handles =
        !through && (side || d.state.scene.panel != 4 || resp.hovered() || resp.dragged());
    let ask = &d.state.compare.ask;
    if ask.open && ask.whole {
        compare::ask_frame(ui.painter(), r);
    }
    if (show_handles || ask.open) && !(ask.open && ask.whole) {
        let clip = ui.clip_rect().intersect(r);
        if pic.region != Some((clip, r)) {
            pic.region = Some((clip, r));
            pic.outlines.clear();
        }
        let highlight = &d.state.scene.highlight;
        pic.outlines
            .retain(|id, _| ids.contains(id) || highlight.contains(id));
        let paint = ui.painter_at(clip);
        for id in highlight.iter().filter(|id| !ids.contains(id)) {
            let edge = pic
                .outlines
                .entry(*id)
                .or_insert_with(|| outline(clip, scene, *id, r));
            for &point in edge.iter() {
                paint.circle_filled(point, 1.5, Color32::from_rgb(51, 155, 204));
            }
        }
        for id in &ids {
            let edge = pic
                .outlines
                .entry(*id)
                .or_insert_with(|| outline(clip, scene, *id, r));
            for &point in edge.iter() {
                paint.circle_filled(point, 1.2, RED);
            }
            let o = project(m, r, world(f, *id).w_axis.truncate());
            if r.contains(o) {
                ui.painter().circle_stroke(o, 8., (1.5, Color32::WHITE));
            }
        }
    }
    let traced = if let [id] = ids[..]
        && id.0 == Kind::Object
        && d.state.scene.drag.is_none()
    {
        let lens = super::motion::space::Lens {
            view: m,
            parent: parent(d.displayed(), id).map_or(Mat4::IDENTITY, |a| world(f, a)),
            rect: r,
        };
        let edge = pic.outlines.get(&id).map_or(&[][..], |v| v);
        super::motion::space::edit(d, ui, &resp, id, lens, edge)
    } else {
        false
    };
    if traced {
        return;
    }
    let mask = if show_handles
        && !ids.is_empty()
        && m.project_point3(handle).is_finite()
        && r.contains(project(m, r, handle))
    {
        handles(ui, r, m, handle, d.state.scene.mode, start)
    } else {
        0
    };
    let placing = mask == 7 && d.state.scene.mode != 0 && ids.iter().all(|id| id.0 == Kind::Object);
    if show_handles && !ids.is_empty() && d.state.scene.mode != 0 {
        pivot::mark(&ui.painter_at(r), project(m, r, handle));
    }
    if (resp.clicked() || resp.drag_started_by(PointerButton::Primary))
        && !mods.alt
        && !(placing && resp.clicked())
    {
        let uv = (start - r.min) / r.size();
        let mut skip = vec![];
        if resp.clicked()
            && !(resp.double_clicked()
                && ids.iter().any(|id| {
                    d.displayed()
                        .items(Kind::Object)
                        .any(|i| i.link("parent") == Some(*id))
                }))
            && let Some((last, prev)) = &d.state.scene.last
            && last.distance(start) <= 5.
        {
            skip.clone_from(prev)
        }
        let mut hit = scene.pick_except(uv.x, uv.y, &skip);
        if hit.is_none() && !skip.is_empty() {
            skip.clear();
            hit = scene.pick(uv.x, uv.y)
        }
        // 広い床は、選んでから動かす。手前の物をつかみ損ねても一緒に動かない。
        if resp.drag_started() && mask == 0 {
            hit = hit.filter(|&id| {
                ids.contains(&resolve(d, id))
                    || d.displayed().item(id).is_ok_and(|i| {
                        i.values.get("shape") != Some(&Value::Choice("plane".into()))
                    })
            });
        }
        if let Some(id) = hit {
            let root = resolve(d, id);
            skip.extend(
                f.transforms
                    .keys()
                    .copied()
                    .filter(|&x| resolve(d, x) == root),
            );
            d.state.scene.last = Some((start, skip));
            if resp.clicked() || (mask == 0 && !ids.contains(&root)) {
                choose(d, id, mods.shift, resp.double_clicked())
            }
        } else if resp.clicked() && mask == 0 && !mods.shift {
            d.select([])
        }
        if resp.drag_started() {
            let ids = if hit.is_none() && mask == 0 {
                vec![]
            } else {
                roots(d)
            };
            let base = ids
                .iter()
                .map(|&id| {
                    (
                        id,
                        world(f, id),
                        parent(d.displayed(), id).map_or(Mat4::IDENTITY, |a| world(f, a).inverse()),
                    )
                })
                .collect();
            d.state.scene.drag = Some(Drag {
                start,
                mask: if mask == 0 { 7 } else { mask },
                base,
                pivot: if mask == 0 { center(f, &ids) } else { handle },
                mode: if placing {
                    3
                } else if mask == 0 {
                    0
                } else {
                    d.state.scene.mode
                },
            });
            d.state.scene.last = None;
        }
    }
    if let Some(drag) = &d.state.scene.drag {
        if drag.base.is_empty() {
            let box_rect = Rect::from_two_pos(drag.start, q);
            ui.painter()
                .rect_stroke(box_rect, 0., (1., WHITE), StrokeKind::Inside);
            if resp.drag_stopped() {
                let mut picked = if mods.shift { ids } else { vec![] };
                for &id in f.transforms.keys() {
                    if let Some((a, b)) = scene.bounds(id)
                        && box_rect.contains(project(m, r, (a + b) * 0.5))
                    {
                        picked.push(resolve(d, id))
                    }
                }
                d.select(picked)
            }
        } else if drag.mode == 3 {
            let uv = (q - r.min) / r.size();
            let v = scene
                .pivot_at(uv.x, uv.y, glam::Vec2::new(r.width(), r.height()))
                .unwrap_or_else(|| point(m, r, q, m.project_point3(drag.pivot).z));
            let mut ops = vec![];
            for &(id, base, _) in &drag.base {
                let local = base.inverse().transform_point3(v);
                if !local.is_finite() {
                    return;
                }
                ops.extend(vector(id, ["pivot.x", "pivot.y", "pivot.z"], local));
                ops.push(pivot::set_mode(id, "placed"));
            }
            d.preview_ops(ops);
        } else if resp.dragged() || resp.drag_stopped() {
            let v = constrained(m, r, drag.pivot, drag.start, q, drag.mask);
            let ops = movement(drag, q - drag.start, v, mods.ctrl, mode == "each");
            if ops.is_empty() {
                d.cancel_preview()
            } else if let Some(ops) = super::motion::transform(d, ops) {
                d.preview_ops(ops)
            }
        }
        if resp.drag_stopped() {
            d.state.scene.drag = None;
            d.commit_preview()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };
    // Windows では別の試験の描画中に DX12 の装置を作成・解放しない。
    // 装置より先に取得し、装置を破棄してから次の試験に渡す。
    fn scene_gpu_guard() -> Option<std::sync::MutexGuard<'static, ()>> {
        static GPU: std::sync::Mutex<()> = std::sync::Mutex::new(());
        cfg!(windows).then(|| GPU.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn doc(p: Project) -> Doc {
        use std::sync::atomic::{AtomicUsize, Ordering};
        // 並列の試験では作品 ID に使う時刻が重なることがある。
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/scene-tests")
            .join(format!("{}-{n}", p.project_id));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        Doc::new(path, p, false)
    }

    #[test]
    fn numeric_rotation_of_two_objects_uses_the_displayed_pivot() {
        let mut d = doc(Project::new("両翼".into(), 64, 64).unwrap());
        let mut ids = vec![];
        for x in [-1., 1.] {
            primitive(&mut d, "球", "sphere", None);
            let id = selected(&d)[0];
            ids.push(id);
            d.apply_ops(vec![
                Op::Set(id.at("position.x"), Value::Number(x)),
                Op::Set(id.at("position.y"), Value::Number(0.)),
                pivot::set_mode(id, "placed"),
                Op::Set(id.at("pivot.x"), Value::Number(0.)),
                Op::Set(id.at("pivot.y"), Value::Number(0.)),
                Op::Set(id.at("pivot.z"), Value::Number(0.)),
            ]);
        }
        d.select(ids.iter().copied());
        let ops: Vec<_> = ids
            .iter()
            .map(|id| Op::Set(id.at("rotation.z"), Value::Number(90.)))
            .collect();
        let change = pivot::numeric(&d, &ids, &ops).unwrap();
        d.apply_ops(change);
        let p = d.displayed();
        let mut cache = Default::default();
        let f = theo_core::evaluate(p, p.selected_stage(), 0.0.into(), &mut cache).unwrap();
        for (id, y) in ids.into_iter().zip([-1., 1.]) {
            let pos = world(f, id).w_axis;
            assert!(pos.x.abs() < 0.001 && (pos.y - y).abs() < 0.001);
        }
    }

    #[test]
    fn sphere_rim_and_shading_on_light_and_dark_backgrounds() {
        let _guard = scene_gpu_guard();
        let mut d = doc(Project::new("球の明暗".into(), 128, 128).unwrap());
        primitive(&mut d, "球", "sphere", None);
        let p = d.displayed();
        let sky = p.item(p.selected_stage()).unwrap().link("sky").unwrap();
        let first = selected(&d)[0];
        let r = render::Renderer::new().unwrap();
        let white = r.frame(p, 0.).unwrap();
        primitive(&mut d, "球", "sphere", None);
        assert_ne!(selected(&d)[0], first);
        look::set(&mut d, &[first], "visible", Value::Bool(false));
        // 続けて置いた球は横に並ぶ。同じ所へ戻して見比べる。
        let next = selected(&d)[0];
        assert_eq!(
            d.displayed().read_value(&next.at("position.x")),
            Ok(Value::Number(1.3))
        );
        d.apply_ops(vec![Op::Set(next.at("position.x"), Value::Number(0.))]);
        assert_eq!(r.frame(d.displayed(), 0.).unwrap(), white);

        for (bg, range) in [
            ([1., 1., 1., 1.], 230..=255),
            ([0., 0., 0., 1.], 0..=2),
            ([0.006, 0.012, 0.04, 1.], 3..=48),
        ] {
            d.apply_ops(vec![
                Op::Set(sky.at("top"), Value::Color(bg)),
                Op::Set(sky.at("horizon"), Value::Color(bg)),
            ]);
            let frame = r.frame(d.displayed(), 0.).unwrap();
            let luma = |x: usize, y: usize| {
                let i = (y * 128 + x) * 4;
                (54 * i32::from(frame[i])
                    + 183 * i32::from(frame[i + 1])
                    + 19 * i32::from(frame[i + 2]))
                    / 256
            };
            let paper = luma(0, 0);
            assert!(range.contains(&paper), "{bg:?}: {paper}");
            // 中心を通る横一列から半径を測り、上下左右の縁の少し内側を調べる。
            let radius = (1..64)
                .rev()
                .find(|&x| (luma(64 + x, 64) - paper).abs() > 8)
                .unwrap();
            assert!((8..62).contains(&radius));
            let edge = radius - 1;
            for value in [
                luma(64 - edge, 64),
                luma(64 + edge, 64),
                luma(64, 64 - edge),
                luma(64, 64 + edge),
            ] {
                assert!((value - paper).abs() >= 20, "{bg:?}: {value} / {paper}");
            }
            let offset = radius / 2;
            let lit = luma(64 - offset, 64 - offset);
            let shaded = luma(64 + offset, 64 + offset);
            assert!(lit - shaded >= 50, "{bg:?}: {lit} / {shaded}");
        }
    }

    #[test]
    fn reopening_unlit_work_and_adding_a_hidden_shape_preserves_pixels() {
        let _guard = scene_gpu_guard();
        let mut d = doc(Project::new("以前の球".into(), 96, 96).unwrap());
        let p = d.displayed();
        let ball = Item::new(p.next_id(Kind::Object), Some(p.selected_stage()))
            .with("shape", Value::Choice("sphere".into()));
        // 以前の追加操作と同じく、材質も光も持たない球を保存する。
        insert(&mut d, ball, None);
        let r = render::Renderer::new().unwrap();
        let before = r.frame(d.displayed(), 0.).unwrap();
        assert!(
            before
                .as_chunks::<4>()
                .0
                .iter()
                .any(|px| px != &before[..4])
        );
        storage::Writer::new(d.path.clone())
            .submit(d.editor.project(), Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        let mut reopened = doc(storage::open(&d.path).unwrap());
        assert_eq!(r.frame(reopened.displayed(), 0.).unwrap(), before);
        primitive(&mut reopened, "箱", "box", None);
        let added = selected(&reopened);
        assert_eq!(reopened.displayed().items(Kind::Object).count(), 2);
        look::set(&mut reopened, &added, "visible", Value::Bool(false));
        assert_eq!(r.frame(reopened.displayed(), 0.).unwrap(), before);
    }

    #[test]
    fn effects_save_order_and_zero() {
        let _guard = scene_gpu_guard();
        let mut paper = Project::new("色を比べる".into(), 64, 40).unwrap();
        paper.white = true;
        let mut d = doc(paper);
        let s = d.displayed().selected_stage();
        let r = render::Renderer::new().unwrap();
        let original = r.frame(d.displayed(), 0.).unwrap();
        d.apply_ops(effects::add(d.displayed(), &[s], 19));
        let id = render::effects::stack(d.displayed(), s)[0].id;
        assert_ne!(r.frame(d.displayed(), 0.).unwrap(), original);
        look::set(&mut d, &[id], "strength", Value::Number(0.));
        assert_eq!(r.frame(d.displayed(), 0.).unwrap(), original);
        look::set(&mut d, &[id], "strength", Value::Number(1.));
        d.apply_ops(effects::add(d.displayed(), &[s], 15));
        let a = r.frame(d.displayed(), 0.).unwrap();
        d.apply_ops(effects::reorder(d.displayed(), &[s], 15, -1));
        let b = r.frame(d.displayed(), 0.).unwrap();
        assert_ne!(a, b);
        d.write(Mode::Create);
        let ctx = Context::default();
        while d.waiting() {
            d.poll(&ctx);
            std::thread::sleep(Duration::from_millis(10))
        }
        assert!(d.error.is_empty(), "{}", d.error);
        let p = storage::open(&d.path).unwrap();
        let stack = render::effects::stack(&p, s);
        assert_eq!(stack.len(), 2);
        assert_eq!(stack[1].id, id);
        assert_eq!(b, r.frame(&p, 0.).unwrap());
    }
    #[test]
    fn history_applies_following_effect_only_once() {
        let _guard = scene_gpu_guard();
        let mut paper = Project::new("残像の色".into(), 65, 40).unwrap();
        paper.white = true;
        let mut d = doc(paper);
        let stage = d.displayed().selected_stage();
        let r = render::Renderer::new().unwrap();
        for k in [8, 19] {
            d.apply_ops(effects::add(d.displayed(), &[stage], k));
        }
        assert_eq!(render::effects::stack(d.displayed(), stage).len(), 2);
        let black = r.frame(d.displayed(), 0.).unwrap();
        assert_eq!(&black[..4], &[0, 0, 0, 255]);
        assert_eq!(r.frame(d.displayed(), 1.).unwrap(), black);
    }

    #[test]
    fn trace_effect_scopes() {
        let _guard = scene_gpu_guard();
        let mut d = doc(Project::new("球の縁".into(), 128, 72).unwrap());
        let stage = d.displayed().selected_stage();
        let ball = d.displayed().next_id(Kind::Object);
        insert(
            &mut d,
            Item::new(ball, Some(stage)).with("shape", Value::Choice("sphere".into())),
            None,
        );
        d.apply_ops(look::assign(d.displayed(), &[ball], None));
        let layer = d
            .displayed()
            .layers_in(stage)
            .find(|l| l.content == Content::Scene3D)
            .unwrap()
            .uid();
        for (owner, k) in [(ball, 13), (layer, 4), (stage, 21)] {
            d.apply_ops(effects::add(d.displayed(), &[owner], k));
        }
        let p = d.displayed();
        let mut cache = Default::default();
        let f = theo_core::evaluate(p, stage, 0.0.into(), &mut cache).unwrap();
        let scene = Scene::from_frame(f, 128, 72, &HashMap::new()).unwrap();
        let at = scene.view_projection().project_point3(Vec3::ZERO);
        let trace = scene.trace(p, f, 0.5 + at.x * 0.5, 0.5 - at.y * 0.5);
        let outside = scene.trace(p, f, -0.1, 0.5);
        assert!(outside.effects.is_empty() && outside.lights.is_empty());
        assert_eq!(trace.object, Some(ball));
        assert_eq!(trace.materials.len(), 1);
        assert_eq!(
            trace.effects,
            [ball, layer, stage].map(|o| render::effects::stack(p, o)[0].id)
        );
        let r = render::Renderer::new().unwrap();
        let before = r.frame(p, 0.).unwrap();
        look::set(&mut d, &trace.effects, "enabled", Value::Bool(false));
        assert!(before != r.frame(d.displayed(), 0.).unwrap());
    }

    #[test]
    fn shared_surface_and_layers() {
        let _guard = scene_gpu_guard();
        let mut p = Project::new("重なり".into(), 192, 108).unwrap();
        p.white = false;
        let mut d = doc(p);
        let stage = d.displayed().selected_stage();
        for x in [-1., 1.] {
            let id = d.displayed().next_id(Kind::Object);
            insert(
                &mut d,
                Item::new(id, Some(stage)).with("shape", Value::Choice("sphere".into())),
                None,
            );
            look::set(&mut d, &[id], "position.x", Value::Number(x));
        }
        let ids: Vec<_> = d.displayed().items(Kind::Object).map(|i| i.id).collect();
        assert_eq!(ids.len(), 2);
        d.apply_ops(look::assign(d.displayed(), &ids, None));
        let bs: Vec<_> = d.displayed().items(Kind::Binding).map(|i| i.id).collect();
        assert_eq!(bs.len(), 2, "{}", d.error);
        let m = d.displayed().item(bs[0]).unwrap().link("material").unwrap();
        look::set(&mut d, &bs[1..], "color", Value::Color([0., 0., 1., 1.]));
        look::set(&mut d, &[m], "roughness", Value::Number(0.7));
        let rows = d.rows_for(bs.clone());
        assert!(rows.iter().any(|r| r.field.name == "color" && r.mixed));
        assert!(
            rows.iter()
                .any(|r| r.field.name == "roughness" && !r.mixed && r.value == Value::Number(0.7))
        );
        d.apply_ops(vec![
            Op::Clear(bs[1].at("color")),
            Op::Set(m.at("emission"), Value::Number(5.)),
            Op::Set(stage.at("clearSky"), Value::Bool(true)),
        ]);
        let p = d.displayed();
        let layer = Layer::screen(
            p.next_id(Kind::Layer).1,
            stage,
            "手前".into(),
            Content::Raster,
        );
        let scene = p
            .layers()
            .iter()
            .find(|l| l.content == Content::Scene3D)
            .unwrap()
            .uid();
        d.apply_ops(vec![
            Op::Layer(Box::new(layer), 1),
            Op::Move(scene, None, 1),
        ]);
        assert_eq!(d.displayed().layers()[1].uid(), scene);
        let r = render::Renderer::new().unwrap();
        let px = r.frame(d.displayed(), 0.).unwrap();
        let edges: Vec<_> = px
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|c| c[3] > 0 && c[3] < 255)
            .collect();
        assert!(!edges.is_empty());
        assert!(
            edges.iter().all(|c| c[..3].iter().all(|&v| v >= 245)),
            "{:?}",
            edges[0]
        );
        let center = px
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .find(|(i, c)| i / 192 == 54 && c[3] == 255)
            .unwrap()
            .0
            + 3;
        let x = center % 192;
        for (index, color, y) in [(0, [0, 0, 255], 54.), (2, [255, 0, 0], 58.5)] {
            d.editor.workspace().selected = d.displayed().layers()[index].id;
            d.editor.workspace().brush.color = color;
            d.editor.workspace().brush.diameter = if index == 0 { 12. } else { 3. };
            d.editor.begin([1., y]).unwrap();
            d.editor.line([190., y]).unwrap();
            d.editor.finish(false);
        }
        let px = r.frame(d.displayed(), 0.).unwrap();
        let pixels = px.as_chunks::<4>().0;
        assert_eq!(pixels[54 * 192 + 8], [0, 0, 255, 255]);
        assert_eq!(pixels[center], [255; 4]);
        assert_eq!(pixels[58 * 192 + x], [255, 0, 0, 255]);
        d.write(Mode::Create);
        let ctx = Context::default();
        while d.waiting() {
            d.poll(&ctx);
            std::thread::sleep(Duration::from_millis(10))
        }
        let p = storage::open(&d.path).unwrap();
        assert_eq!(p.layers()[1].uid(), scene);
        assert_eq!(px, r.frame(&p, 0.).unwrap());
        assert!(!p.item(bs[1]).unwrap().values.contains_key("color"));
    }
    #[test]
    fn front_axes_and_planes() {
        let m = Mat4::perspective_rh(0.8, 1., 0.1, 100.) * Mat4::from_translation(Vec3::NEG_Z * 6.);
        let r = Rect::from_min_size(Pos2::ZERO, Vec2::splat(480.));
        let dirs = axis_dirs(m, r, Vec3::ZERO);
        for mask in 1usize..7 {
            let mut delta = Vec2::ZERO;
            for (i, dir) in dirs.iter().enumerate() {
                if mask & (1 << i) != 0 {
                    delta += *dir * 30.;
                }
            }
            let v = constrained(m, r, Vec3::ZERO, r.center(), r.center() + delta, mask);
            for i in 0..3 {
                if mask & (1 << i) != 0 {
                    assert!(v[i] > 0.1, "{mask}: {v}");
                } else {
                    assert_eq!(v[i], 0.);
                }
            }
        }
    }
    #[test]
    fn catalog_and_nested_groups() {
        let mut d = doc(Project::new("配置".into(), 640, 360).unwrap());
        let stage = d.displayed().selected_stage();
        assert_eq!(coast::catalog().len(), 33);
        for entry in coast::catalog() {
            let id = d.displayed().next_id(Kind::Object);
            insert(&mut d, entry.object(id, stage), None);
            assert_eq!(selected(&d), [id], "{}", d.error);
        }
        let child = selected(&d)[0];
        group(&mut d, false);
        let inner = selected(&d)[0];
        group(&mut d, false);
        let outer = selected(&d)[0];
        choose(&mut d, child, false, false);
        assert_eq!(selected(&d), [outer]);
        choose(&mut d, child, false, true);
        assert_eq!(selected(&d), [inner]);
        choose(&mut d, child, false, true);
        assert_eq!(selected(&d), [child]);
        let added = d.displayed().next_id(Kind::Object);
        insert(&mut d, coast::catalog()[0].object(added, stage), None);
        assert_eq!(parent(d.displayed(), added), Some(inner));
        escape(&mut d);
        assert_eq!(selected(&d), [inner]);
        escape(&mut d);
        assert_eq!(selected(&d), [outer]);
    }
    #[test]
    fn stairs_and_surface_in_both_projects() {
        for p in [
            Project::new("階段".into(), 640, 360).unwrap(),
            coast::coast("海岸".into()).unwrap(),
        ] {
            let mut d = doc(p);
            let stage = d.displayed().selected_stage();
            if d.displayed().items(Kind::Object).next().is_none() {
                let id = d.displayed().next_id(Kind::Object);
                insert(&mut d, coast::catalog()[4].object(id, stage), None);
            }
            let find = |label: &str| {
                d.displayed()
                    .items(Kind::Object)
                    .find(|i| name(i) == label)
                    .unwrap()
                    .id
            };
            let stairs = find("空へ続く階段");
            let rail = find("階段の手すり");
            let group_id = parent(d.displayed(), stairs).unwrap();
            assert_eq!(parent(d.displayed(), rail), Some(group_id));
            let before = d.displayed().item(stairs).unwrap().clone();
            choose(&mut d, rail, false, false);
            assert_eq!(selected(&d), [group_id]);
            choose(&mut d, rail, false, true);
            assert_eq!(selected(&d), [rail]);
            look::set(&mut d, &[rail], "position.y", Value::Number(0.25));
            escape(&mut d);
            assert_eq!(selected(&d), [group_id]);
            assert_eq!(d.displayed().item(stairs).unwrap(), &before);
            let mut ids = vec![];
            for (label, shape) in SHAPES {
                let id = d.displayed().next_id(Kind::Object);
                insert(
                    &mut d,
                    Item::new(id, Some(stage))
                        .with("name", Value::Text(label.into()))
                        .with("shape", Value::Choice(shape.into())),
                    None,
                );
                ids.push(id);
            }
            let sphere = ids[0];
            let key = theo_core::Key::new(1, sphere.at(ROT[1]), 0.0.into(), Value::Number(30.));
            d.apply_ops(vec![
                Op::PutKey(key.clone()),
                Op::Set(sphere.at(SCALE[0]), Value::Number(1.5)),
            ]);
            let tree = coast::catalog()
                .iter()
                .find(|p| p.name == "黄葉の木・左")
                .unwrap();
            let next = d.displayed().next_id(Kind::Object);
            insert(&mut d, tree.object(next, stage), Some(sphere));
            assert_eq!(d.displayed().keys(&sphere.at(ROT[1])), &[key]);
            assert_eq!(
                d.displayed().item(sphere).unwrap().values[SCALE[0]],
                Value::Number(1.5)
            );
            let pair = &ids[..2];
            d.apply_ops(look::assign(d.displayed(), pair, None));
            let bindings: Vec<_> = d
                .displayed()
                .items(Kind::Binding)
                .filter(|b| b.link("object").is_some_and(|o| pair.contains(&o)))
                .map(|b| b.id)
                .collect();
            assert_eq!(bindings.len(), 2);
            let mat = d
                .displayed()
                .item(bindings[0])
                .unwrap()
                .link("material")
                .unwrap();
            look::set(
                &mut d,
                &bindings[..1],
                "color",
                Value::Color([1., 0., 0., 1.]),
            );
            look::set(&mut d, &[mat], "roughness", Value::Number(0.6));
            let rows = d.rows_for(bindings);
            assert!(rows.iter().any(|r| r.field.name == "color" && r.mixed));
            assert!(
                rows.iter().any(|r| r.field.name == "roughness"
                    && !r.mixed
                    && r.value == Value::Number(0.6))
            );
            for k in [19, 15] {
                d.apply_ops(effects::add(d.displayed(), pair, k));
            }
            d.apply_ops(effects::reorder(d.displayed(), pair, 15, -1));
            for &id in pair {
                let list = render::effects::stack(d.displayed(), id);
                assert_eq!(list.len(), 2);
                assert_eq!(render::effects::kind(d.displayed(), list[0]), Some(15));
                let remove = list[0].id;
                d.apply_ops(vec![Op::Remove(remove)]);
                assert_eq!(render::effects::stack(d.displayed(), id).len(), 1);
            }
            assert!(d.error.is_empty(), "{}", d.error);
        }
    }
    #[test]
    fn arrange() {
        let mut d = doc(Project::new("試す".into(), 640, 360).unwrap());
        let s = d.displayed().selected_stage();
        for (label, k) in SHAPES {
            let id = d.displayed().next_id(Kind::Object);
            insert(
                &mut d,
                Item::new(id, Some(s))
                    .with("name", Value::Text(label.into()))
                    .with("shape", Value::Choice(k.into())),
                None,
            );
            assert_eq!(selected(&d), vec![id], "{}", d.error);
        }
        let a = Obj(Kind::Object, 1);
        let b = Obj(Kind::Object, 2);
        d.select([a, b]);
        group(&mut d, false);
        let g = selected(&d)[0];
        assert_eq!(parent(d.displayed(), a), Some(g), "{}", d.error);
        group(&mut d, true);
        assert_eq!(parent(d.displayed(), a), None, "{}", d.error);
        d.apply_ops(vector(a, POS, Vec3::X));
        let key = theo_core::Key::new(1, a.at(ROT[1]), 0.0.into(), Value::Number(23.));
        d.apply_ops(vec![Op::PutKey(key.clone())]);
        assert_eq!(
            d.displayed().keys(&a.at(ROT[1])),
            std::slice::from_ref(&key)
        );
        let new = d.displayed().next_id(Kind::Object);
        insert(&mut d, coast::catalog()[3].object(new, s), Some(a));
        assert_eq!(d.displayed().keys(&a.at(ROT[1])), &[key]);
        let item = d.displayed().item(a).unwrap();
        assert_eq!(item.values[POS[0]], Value::Number(1.));
        assert_eq!(item.values["shape"], Value::Choice("coast".into()));
        copies(&mut d, false);
        let copy = selected(&d)[0];
        assert_ne!(copy, a, "{}", d.error);
        assert_eq!(d.displayed().keys(&copy.at(ROT[1])).len(), 1);
        copies(&mut d, true);
        assert!(d.displayed().item(copy).is_err(), "{}", d.error);
        d.history(true);
        assert_eq!(d.displayed().keys(&copy.at(ROT[1])).len(), 1);
        let drag = Drag {
            start: Pos2::ZERO,
            mask: 3,
            base: vec![(a, Mat4::IDENTITY, Mat4::IDENTITY)],
            pivot: Vec3::ZERO,
            mode: 0,
        };
        let horizontal = movement(&drag, Vec2::ZERO, Vec3::X, false, false);
        assert!(matches!(horizontal.as_slice(), [Op::Set(addr, _)] if *addr == a.at(POS[0])));
        assert!(movement(&drag, Vec2::ZERO, Vec3::ZERO, false, false).is_empty());
        d.preview_ops(movement(&drag, Vec2::ZERO, Vec3::splat(0.32), true, false));
        assert_eq!(
            d.displayed().item(a).unwrap().values[POS[2]],
            Value::Number(0.)
        );
        d.cancel();
        assert_eq!(
            d.displayed().item(a).unwrap().values[POS[0]],
            Value::Number(1.)
        );
        d.write(Mode::Create);
        let ctx = Context::default();
        while d.waiting() {
            d.poll(&ctx);
            std::thread::sleep(Duration::from_millis(10))
        }
        assert_eq!(
            storage::open(&d.path).unwrap().item(a).unwrap().values["shape"],
            Value::Choice("coast".into())
        );
    }
    #[test]
    fn hdr_sunset_lights_metal_and_matte_after_reopen_and_copy() {
        let _guard = scene_gpu_guard();
        let mut d = doc(Project::new("夕方の箱".into(), 128, 72).unwrap());
        let stage = d.displayed().selected_stage();
        let ctx = Context::default();
        let wait = |d: &mut Doc| {
            let start = std::time::Instant::now();
            while d.waiting() || d.keeping() || !d.jobs.is_empty() {
                d.poll(&ctx);
                d.poll_jobs(&ctx);
                assert!(start.elapsed() < Duration::from_secs(20), "{}", d.error);
                std::thread::yield_now();
            }
        };
        d.write(Mode::Create);
        wait(&mut d);
        let path = d.path.with_extension("HDR");
        // 同じ赤い帯を、明るさ1と8で書く。暗い部分は同じ。
        let sunset = |exponent: u8| {
            let mut data = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 4 +X 8\n".to_vec();
            for y in 0..4 {
                for _ in 0..8 {
                    data.extend(if y == 1 || y == 2 {
                        [128, 0, 0, exponent]
                    } else {
                        [0, 0, 64, 127]
                    });
                }
            }
            data
        };
        fs::write(&path, sunset(129)).unwrap();
        assert!(REG.route(
            &mut d,
            &incoming::Target::Screen("canvas"),
            incoming::Input::File(path.clone()),
            Pos2::ZERO
        ));
        wait(&mut d);
        assert!(d.error.is_empty(), "{}", d.error);
        let sky = d.displayed().item(stage).unwrap().link("sky").unwrap();
        for (x, metal) in [(-0.9, 1.), (0.9, 0.)] {
            let mat = d.displayed().next_id(Kind::Material);
            primitive(&mut d, "箱", "box", None);
            let id = selected(&d)[0];
            d.apply_ops(vec![
                Op::Set(id.at("position.x"), Value::Number(x)),
                Op::Set(mat.at("metallic"), Value::Number(metal)),
                Op::Set(mat.at("roughness"), Value::Number(0.55)),
                Op::Set(mat.at("color"), Value::Color([0.2, 0.2, 0.2, 1.])),
            ]);
        }
        look::set(&mut d, &[stage], "clearSky", Value::Bool(true));
        let renderer = render::Renderer::new().unwrap();
        let clipped = renderer.frame(d.displayed(), 0.).unwrap();
        let replace = |d: &mut Doc, bytes: Vec<u8>| {
            fs::write(&path, bytes).unwrap();
            import_map(d, path.clone(), vec![sky.at("image")]);
            wait(d);
        };
        replace(&mut d, sunset(132));
        assert!(d.error.is_empty(), "{}", d.error);
        let bright = renderer.frame(d.displayed(), 0.).unwrap();
        for half in 0..2 {
            assert!(
                bright
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(clipped.as_chunks::<4>().0)
                    .enumerate()
                    .any(|(i, (a, b))| i % 128 / 64 == half
                        && a[3] == 255
                        && a[0] > b[0].saturating_add(24)),
                "箱の赤い光が弱い {half}"
            );
        }
        let rev = d.displayed().revision;
        let mut short = sunset(132);
        short.pop();
        for bad in [
            short,
            b"broken".to_vec(),
            b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 2 +X 8193\n".to_vec(),
        ] {
            replace(&mut d, bad);
            assert!(!d.error.is_empty());
            d.error.clear();
            assert_eq!(d.displayed().revision, rev);
        }
        d.history(true);
        assert_eq!(renderer.frame(d.displayed(), 0.).unwrap(), clipped);
        d.history(false);
        look::set(&mut d, &[stage], "clearSky", Value::Bool(false));
        look::set(&mut d, &[sky], "brightness", Value::Number(0.1));
        let expected = renderer.frame(d.displayed(), 0.).unwrap();
        assert!(expected[0] > 180 && expected[1] < 30);
        fs::remove_file(&path).unwrap();
        d.write(Mode::Save);
        wait(&mut d);
        assert!(d.error.is_empty(), "{}", d.error);
        let root = d.path.clone();
        drop(d);
        drop(renderer);
        let (copy, _) = storage::duplicate(&root, "夕方の箱").unwrap();
        for folder in [root, copy] {
            let p = storage::open(&folder).unwrap();
            let png = render::png(&p, 0.).unwrap();
            assert_eq!(
                image::load_from_memory(&png)
                    .unwrap()
                    .into_rgba8()
                    .into_raw(),
                expected
            );
        }
    }

    #[test]
    fn surface_maps_reopen() {
        let _guard = scene_gpu_guard();
        let mut d = doc(Project::new("布".into(), 128, 72).unwrap());
        let stage = d.displayed().selected_stage();
        let id = d.displayed().next_id(Kind::Object);
        insert(
            &mut d,
            Item::new(id, Some(stage)).with("shape", Value::Choice("box".into())),
            None,
        );
        d.apply_ops(look::assign(d.displayed(), &[id], None));
        let mat = d.displayed().items(Kind::Material).next().unwrap().id;
        let ctx = Context::default();
        let wait = |d: &mut Doc| {
            for _ in 0..1000 {
                d.poll(&ctx);
                d.poll_jobs(&ctx);
                if !d.waiting() && d.jobs.is_empty() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10))
            }
            panic!("{}", d.error)
        };
        d.write(Mode::Create);
        wait(&mut d);
        assert!(d.error.is_empty(), "{}", d.error);
        let path = d.path.with_extension("png");
        let keys = [
            "image",
            "normalImage",
            "metallicRoughnessImage",
            "emissiveImage",
            "occlusionImage",
        ];
        let renderer = render::Renderer::new().unwrap();
        let before = renderer.frame(d.displayed(), 0.).unwrap();
        fs::write(&path, b"broken").unwrap();
        let rev = d.displayed().revision;
        import_map(&mut d, path.clone(), vec![mat.at("image")]);
        wait(&mut d);
        assert_eq!(d.displayed().revision, rev);
        assert!(d.error.contains("画像"));
        d.error.clear();
        {
            let mut encoder = png::Encoder::new(fs::File::create(&path).unwrap(), 2, 1);
            encoder.set_color(png::ColorType::Rgba);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&[128, 128, 255, 255, 30, 0, 20, 128])
                .unwrap();
        }
        import_map(&mut d, path.clone(), keys.map(|key| mat.at(key)).to_vec());
        wait(&mut d);
        let asset = d.displayed().item(mat).unwrap().link("image").unwrap();
        d.history(true);
        assert!(d.displayed().item(asset).is_err());
        assert!(
            keys.iter()
                .all(|key| d.displayed().item(mat).unwrap().link(key).is_none())
        );
        d.history(false);
        assert!(d.displayed().item(asset).is_ok());
        assert!(
            keys.iter()
                .all(|key| d.displayed().item(mat).unwrap().link(key) == Some(asset))
        );
        fs::remove_file(path).unwrap();
        look::set(&mut d, &[mat], "repeat.x", Value::Number(3.));
        let after = renderer.frame(d.displayed(), 0.).unwrap();
        assert!(before != after);
        d.write(Mode::Save);
        wait(&mut d);
        assert!(d.error.is_empty(), "{}", d.error);
        let p = storage::open(&d.path).unwrap();
        assert!(
            keys.iter()
                .all(|key| p.item(mat).unwrap().link(key).is_some()),
            "{}",
            d.error
        );
        renderer.release_images();
        assert_eq!(p.item(mat).unwrap(), d.displayed().item(mat).unwrap());
        let fresh = renderer.frame(d.displayed(), 0.).unwrap();
        renderer.release_images();
        let reopened = renderer.frame(&p, 0.).unwrap();
        let mut ca = theo_core::Cache::default();
        let mut cb = theo_core::Cache::default();
        let a = theo_core::evaluate(d.displayed(), stage, 0.0.into(), &mut ca).unwrap();
        let b = theo_core::evaluate(&p, stage, 0.0.into(), &mut cb).unwrap();
        for (addr, value) in &a.values {
            assert_eq!(Some(value), b.values.get(addr), "{addr:?}")
        }
        assert_eq!(a.transforms, b.transforms);
        renderer.release_images();
        let again = renderer.frame(&p, 0.).unwrap();
        assert!(again == reopened, "再描画で画像の繰り返しが変わった");
        assert!(fresh == reopened, "保存した絵と再描画が違う");
        assert!(after == reopened, "編集直後と再読込が違う");
    }
    #[test]
    fn walk_crossfade_and_wave_export() {
        use super::super::tests::drain;
        use theo_core::motion_mix::read;
        let _guard = scene_gpu_guard();
        let mut h = sphere_at(vec2(1280., 800.));
        let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/motion-mix");
        fs::create_dir_all(&out).unwrap();
        let file = root().join("人形.glb");
        fs::write(&file, super::super::samples::rig_glb(false, true)).unwrap();
        let d = h.state_mut().doc.as_mut().unwrap();
        d.state.scene.panel = 0;
        d.apply_ops(vec![Op::Set(
            Obj(Kind::Object, 1).at("position.x"),
            Value::Number(-5.),
        )]);
        imported(d, incoming::Input::File(file), Pos2::ZERO);
        wait(&mut h, |s| s.doc.as_ref().unwrap().jobs.is_empty());
        show(&mut h, "歩く", 1280.);
        h.get_by_label("歩く").click();
        h.step();
        let d = h.state_mut().doc.as_mut().unwrap();
        d.state.playing = false;
        let id = selected(d)[0];
        let project_path = d.path.clone();
        crate::ui::motion::seek(d, 2.);
        show(&mut h, "手を振る", 1280.);
        h.state_mut().doc.as_mut().unwrap().state.motion.open = true;
        h.step();
        show(&mut h, "手を振る", 1280.);
        let band =
            |h: &Screen, title: &str| h.get_by_label(format!("動きの帯　{title}").as_str()).rect();
        let drag = |h: &mut Screen, a: Pos2, b: Pos2| {
            h.hover_at(a);
            h.step();
            h.drag_at(a);
            h.step();
            h.hover_at(a + (b - a) * 0.5);
            h.step();
            h.hover_at(b);
            h.step();
            h.drop_at(b);
            h.step();
        };
        let walk = band(&h, "歩く");
        let hand = h.get_by_label("手を振る").rect().center();
        drag(&mut h, hand, walk.center());
        let mix = |s: &Studio| {
            read(s.doc.as_ref().unwrap().editor.project().item(id).unwrap())
                .unwrap()
                .unwrap()
        };
        wait(&mut h, |s| {
            read(s.doc.as_ref().unwrap().editor.project().item(id).unwrap())
                .unwrap()
                .is_some()
        });
        let joined = mix(h.state());
        assert!(joined.0[1].blend && (joined.0[1].start - 2.).abs() < 0.05);
        crate::ui::motion::seek(h.state_mut().doc.as_mut().unwrap(), 3.);
        h.step();
        let transition = output(h.state());
        let hand = band(&h, "手を振る").center();
        drag(&mut h, hand, hand - vec2(0., 24.));
        wait(&mut h, |s| mix(s).0[1].overlay.is_some());
        assert_eq!(mix(h.state()).0[1].overlay.unwrap().1, 1.);
        let full = output(h.state());
        assert!(transition != full);
        let r = band(&h, "手を振る");
        let line = pos2(r.center().x, r.top() + 3.);
        drag(&mut h, line, line + vec2(0., 8.));
        wait(&mut h, |s| mix(s).0[1].overlay.unwrap().1 < 1.);
        assert!((mix(h.state()).0[1].overlay.unwrap().1 - 0.5).abs() < 0.01);
        let half = output(h.state());
        assert!(half != full);
        h.state_mut().doc.as_mut().unwrap().history(true);
        assert_eq!(mix(h.state()).0[1].overlay.unwrap().1, 1.);
        h.state_mut().doc.as_mut().unwrap().history(false);
        assert!(output(h.state()) == half);
        // 同じ時刻のつなぎと上段を一枚に収める。
        show(&mut h, "歩く", 1280.);
        let from = h.get_by_label("歩く").rect().center();
        drag(&mut h, from, walk.center());
        wait(&mut h, |s| mix(s).0.len() == 3);
        h.hover_at(Pos2::ZERO);
        h.step();
        let expected = output(h.state());
        for size in [vec2(1280., 800.), vec2(860., 600.)] {
            h.set_size(size);
            h.step();
            let label = "動きの帯　手を振る";
            settle(&mut h, label, Rect::from_min_size(Pos2::ZERO, size), |h| {
                h.get_by_label(label).rect()
            });
            assert!(!h.get_by_label(label).accesskit_node().is_disabled());
            drain(&h);
            h.render()
                .unwrap()
                .save(out.join(format!("bands-{}.png", size.x)))
                .unwrap();
        }
        h.set_size(vec2(1280., 800.));
        h.step();
        h.get_by_label("書き出す").click();
        h.step();
        wait(&mut h, |s| s.doc.as_ref().unwrap().export.picture_ready());
        h.get_by_label("一枚").click();
        h.step();
        wait(&mut h, |s| s.doc.as_ref().unwrap().export.picture_ready());
        h.get_by_label("書き出す").click();
        h.step();
        wait(&mut h, |s| {
            s.doc.as_ref().unwrap().export.label() == "書き出し完了"
        });
        let image = image::open(crate::ui::tests::exported_still(&project_path))
            .unwrap()
            .into_rgba8();
        assert!(image.into_raw() == expected);
        super::super::tests::check_motion_variant(&mut h, 3.);
    }
    fn moving_glb(with_extension: bool) -> Vec<u8> {
        super::super::samples::rig_glb(with_extension, false)
    }
    #[test]
    fn ball_behind_clipped_ink_keeps_the_group_and_brush_target() {
        let mut d = doc(Project::new("組".into(), 32, 24).unwrap());
        let stage = d.displayed().selected_stage();
        d.editor.begin([10., 10.]).unwrap();
        d.editor.line([22., 10.]).unwrap();
        d.editor.finish(false);
        let folder = Layer::screen(2, stage, "組".into(), Content::Folder);
        let mut ink = Layer::screen(3, stage, "線".into(), Content::Raster);
        ink.parent = Some(folder.uid());
        ink.clip = true;
        let base = d.displayed().layers()[0].uid();
        d.apply_ops(vec![
            Op::Set(base.at("parent"), Value::Ref(Some(folder.uid()))),
            Op::Layer(Box::new(folder), 1),
            Op::Layer(Box::new(ink), 1),
        ]);
        d.editor.begin([12., 10.]).unwrap();
        d.editor.line([20., 10.]).unwrap();
        d.editor.finish(false);
        let ball = d.displayed().next_id(Kind::Object);
        insert(
            &mut d,
            Item::new(ball, Some(stage)).with("shape", Value::Choice("sphere".into())),
            None,
        );
        let layers = d.displayed().layers();
        assert_eq!(layers[0].content, Content::Scene3D);
        assert_eq!(layers[0].parent, Some(layers[3].uid()));
        assert_eq!(layers[1].uid(), base);
        assert!(layers[2].clip);
        assert_eq!(d.selection(), [ball]);
        d.activate(REG.tools.iter().find(|tool| tool.key == Key::B).unwrap());
        assert_eq!(d.selection(), [Obj(Kind::Layer, 3)]);
        d.history(true);
        assert_eq!(d.selection(), [Obj(Kind::Layer, 3)]);
        assert_eq!(d.displayed().layers()[0].uid(), base);
        d.history(false);
        let scene = d.displayed().layers()[0].uid();
        d.select([scene]);
        d.visit("scene");
        d.activate(REG.tools.iter().find(|tool| tool.key == Key::B).unwrap());
        assert_eq!(d.selection(), [Obj(Kind::Layer, 3)]);
    }

    #[test]
    fn ball_stays_in_front_of_solid_paint() {
        let mut d = doc(Project::new("紙".into(), 16, 12).unwrap());
        d.editor.workspace().brush.diameter = 64.;
        d.editor.begin([8., 6.]).unwrap();
        d.editor.finish(false);
        assert!((0..12).all(|y| (0..16).all(|x| d.displayed().layers()[0].pixel(x, y)[3] == 255)));
        let ball = d.displayed().next_id(Kind::Object);
        let stage = d.displayed().selected_stage();
        insert(
            &mut d,
            Item::new(ball, Some(stage)).with("shape", Value::Choice("sphere".into())),
            None,
        );
        assert_eq!(d.displayed().layers()[1].content, Content::Scene3D);
        assert_eq!(
            d.displayed().read_value(&stage.at("clearSky")),
            Ok(Value::Bool(true))
        );
    }

    #[test]
    fn glb_drop_and_reopen() {
        let mut d = doc(Project::new("持ち込み".into(), 640, 360).unwrap());
        let ctx = Context::default();
        let wait = |d: &mut Doc, stage: &str| {
            let start = std::time::Instant::now();
            loop {
                d.poll(&ctx);
                d.poll_jobs(&ctx);
                if !d.waiting() && d.jobs.is_empty() {
                    return;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(60),
                    "{stage}で時間切れ（保存待ち={}、残りの処理={}）{}",
                    d.waiting(),
                    d.jobs.len(),
                    d.error
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        d.write(Mode::Create);
        wait(&mut d, "作品の作成");
        let path = d.path.with_extension("glb");
        let drop_file = |d: &mut Doc, stage: &str| {
            assert!(REG.route(
                d,
                &incoming::Target::Screen("scene"),
                incoming::Input::File(path.clone()),
                Pos2::ZERO
            ));
            wait(d, stage);
        };
        fs::write(&path, moving_glb(false)).unwrap();
        drop_file(&mut d, "GLBの読み込み");
        assert_eq!(selected(&d).len(), 1, "{}", d.error);
        let id = selected(&d)[0];
        let asset = d.displayed().item(id).unwrap().link("model").unwrap();
        d.history(true);
        assert!(d.displayed().item(id).is_err());
        assert!(d.displayed().item(asset).is_err());
        assert_eq!(d.displayed().layers().len(), 1);
        d.history(false);
        d.apply_ops(vec![
            Op::Set(id.at("motionClip"), Value::Number(1.)),
            Op::Set(id.at("motionHold"), Value::Number(0.5)),
        ]);
        d.history(true);
        assert_eq!(
            d.displayed().read_value(&id.at("motionHold")).unwrap(),
            Value::Number(-1.)
        );
        d.history(false);
        let revision = d.displayed().revision;
        fs::write(&path, b"broken").unwrap();
        drop_file(&mut d, "壊れたGLBの読み込み");
        assert_eq!(revision, d.displayed().revision);
        assert!(d.error.contains("GLB"), "{}", d.error);
        fs::remove_file(&path).unwrap();
        d.write(Mode::Save);
        wait(&mut d, "再読込前の保存");
        let reopened = storage::open(&d.path).unwrap();
        assert_eq!(reopened.item(id).unwrap().link("model"), Some(asset));
        assert_eq!(
            reopened.item(id).unwrap().values["motionHold"],
            Value::Number(0.5)
        );
        assert_eq!(
            reopened.item(id).unwrap().values["motionClip"],
            Value::Number(1.)
        );
        validate_glb(reopened.asset_file(asset).unwrap()).unwrap();
    }
    use super::super::tests::{buoy, reveal, root, settle, wait};
    type Screen = Harness<'static, Studio>;

    fn pull<T: 'static>(h: &mut Harness<'static, T>, start: Pos2, end: Pos2) {
        h.hover_at(start);
        h.step();
        h.drag_at(start);
        h.step();
        h.hover_at(end);
        h.step();
        h.drop_at(end);
        h.step();
    }

    #[test]
    fn keyed_door_turns_ninety_degrees_about_the_dragged_corner_and_undo_restores_it() {
        let _guard = scene_gpu_guard();
        let mut e = buoy();
        let id = Obj(Kind::Object, 1);
        e.manual(vec![
            Op::Set(id.at("shape"), Value::Choice("box".into())),
            Op::Set(id.at("size"), Value::Vec3([1., 1.6, 0.1])),
            Op::PutKey(theo_core::Key::new(
                0,
                id.at("rotation.z"),
                0.0.into(),
                Value::Number(0.),
            )),
            Op::PutKey(theo_core::Key::new(
                0,
                id.at("scale.x"),
                0.0.into(),
                Value::Number(1.),
            )),
        ])
        .unwrap();
        let (mut h, _gpu) = screen(vec2(1000., 660.));
        let path = root().join("扉");
        storage::Writer::new(path.clone())
            .submit(e.project(), Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        h.state_mut().open(path);
        let d = h.state_mut().doc.as_mut().unwrap();
        d.select([id]);
        activate(d, 1);
        wait(&mut h, |s| {
            s.doc.as_ref().unwrap().state.scene.picture.is_some()
        });
        let d = h.state().doc.as_ref().unwrap();
        let scene = &d.state.scene.picture.as_ref().unwrap().scene;
        let (lo, hi) = scene.bounds(id).unwrap();
        let hinge = Vec3::new(lo.x, hi.y, hi.z);
        let r = d.rect;
        let edge = project(scene.view_projection(), r, hinge);
        pull(&mut h, r.center(), edge);
        let d = h.state().doc.as_ref().unwrap();
        assert_eq!(pivot::mode(d.displayed(), &[id]), "placed", "{}", d.error);
        for k in ["rotation.z", "scale.x"] {
            assert_eq!(d.displayed().keys(&id.at(k)), e.project().keys(&id.at(k)));
        }
        let ring = edge + vec2(54., 0.);
        pull(&mut h, ring, ring + vec2(90., 0.));
        let d = h.state_mut().doc.as_mut().unwrap();
        let matrix = |p: &Project| {
            let mut cache = Default::default();
            world(
                theo_core::evaluate(p, p.selected_stage(), 0.0.into(), &mut cache).unwrap(),
                id,
            )
        };
        let m = matrix(d.displayed());
        assert!(m.transform_point3(hinge).distance(hinge) < 0.001);
        assert!(m.transform_vector3(Vec3::X).distance(Vec3::Y) < 0.001);
        let saved = root().join("扉の回転");
        storage::Writer::new(saved.clone())
            .submit(d.displayed(), Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        let mut again = doc(storage::open(&saved).unwrap());
        assert_eq!(
            again.displayed().read_value(&id.at("pivot.mode")),
            Ok(Value::Choice("placed".into()))
        );
        copies(&mut again, false);
        let copy = selected(&again)[0];
        assert_ne!(copy, id);
        again.select([id, copy]);
        group(&mut again, false);
        assert!(parent(again.displayed(), copy).is_some());
        assert!(
            matrix(again.displayed())
                .transform_point3(hinge)
                .distance(hinge)
                < 0.001
        );
        for k in ["pivot.x", "pivot.y", "pivot.z", "pivot.mode"] {
            assert_eq!(
                again.displayed().read_value(&copy.at(k)).unwrap(),
                d.displayed().read_value(&id.at(k)).unwrap()
            );
        }
        d.history(true);
        assert!(matrix(d.displayed()).transform_point3(Vec3::ZERO).length() < 0.001);
        assert_eq!(pivot::mode(d.displayed(), &[id]), "placed");
        d.history(true);
        assert_eq!(pivot::mode(d.displayed(), &[id]), "center");
    }

    #[test]
    fn painted_door_keeps_its_hinge_when_rotated_and_scaled() {
        let mut d = doc(Project::new("扉".into(), 160, 160).unwrap());
        let id = d.editor.project().layers()[0].uid();
        d.editor.begin([60., 80.]).unwrap();
        for point in [
            [60., 50.],
            [100., 50.],
            [100., 110.],
            [60., 110.],
            [60., 80.],
        ] {
            d.editor.line(point).unwrap();
        }
        d.editor.finish(false);
        d.apply_ops(vec![
            Op::Set(id.at("pivot.rotation"), Value::Number(12.)),
            Op::PutKey(theo_core::Key::new(
                0,
                id.at("rotation"),
                0.0.into(),
                Value::Number(12.),
            )),
            Op::PutKey(theo_core::Key::new(
                0,
                id.at("scale.x"),
                0.0.into(),
                Value::Number(1.),
            )),
        ]);
        d.state.scene.layer_mode = Some(1);
        let mut h = Harness::builder()
            .with_size(vec2(360., 320.))
            .build_ui_state(
                |ui, d: &mut Doc| {
                    let (rect, response) =
                        ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
                    let image = Rect::from_center_size(rect.center(), Vec2::splat(320.));
                    d.rect = image;
                    pivot::canvas(d, ui, &response, image);
                },
                d,
            );
        let center = h.state().rect.center();
        let edge = center - vec2(40., 0.);
        pull(&mut h, center, edge);
        assert_eq!(
            h.state().displayed().keys(&id.at("rotation"))[0].value,
            Value::Number(12.)
        );
        pull(&mut h, edge + vec2(54., 0.), edge + vec2(144., 0.));
        let pose = |p: &Project| {
            let mut cache = Default::default();
            let f = theo_core::evaluate(p, p.selected_stage(), 0.0.into(), &mut cache).unwrap();
            theo_core::drawing::pose(p, p.layer(id).unwrap(), Some(f))
        };
        let turn = pose(h.state().displayed());
        assert!(
            theo_core::drawing::len(theo_core::drawing::sub(turn.screen([60., 80.]), [60., 80.]))
                < 0.001
        );
        assert!((turn.screen([100., 80.])[1] - 120.).abs() < 0.001);
        h.state_mut().state.scene.layer_mode = Some(2);
        h.step();
        pull(&mut h, edge + vec2(54., 0.), edge + vec2(104., 0.));
        let enlarged = pose(h.state().displayed());
        assert!((enlarged.screen([100., 80.])[1] - 140.).abs() < 0.001);
        assert!((enlarged.screen([60., 80.])[1] - 80.).abs() < 0.001);
        let d = h.state_mut();
        d.history(true);
        d.history(true);
        assert_eq!(pose(d.displayed()).screen([100., 80.]), [100., 80.]);
        assert_eq!(pivot::mode(d.displayed(), &[id]), "placed");
        d.history(true);
        assert_eq!(pivot::mode(d.displayed(), &[id]), "center");
    }

    #[test]
    fn a_turning_beam_stays_on_its_lamp_between_keys() {
        let mut d = Doc::new(
            root().join("灯り"),
            Project::new("灯り".into(), 160, 120).unwrap(),
            false,
        );
        let mut beam = Layer::screen(2, theo_core::FIRST, "光".into(), Content::Shape);
        for (k, v) in [
            ("gradient_start", Value::Vec2([20., 60.])),
            ("gradient_end", Value::Vec2([120., 60.])),
            ("gradient_on0", Value::Bool(true)),
            ("gradient_color0", Value::Color([1.; 4])),
            ("gradient_pos0", Value::Number(0.)),
            ("gradient_on1", Value::Bool(true)),
            ("gradient_color1", Value::Color([0.; 4])),
            ("gradient_pos1", Value::Number(100.)),
        ] {
            beam.values.insert(k.into(), v);
        }
        let id = beam.uid();
        d.apply_ops(vec![Op::Layer(Box::new(beam), 1)]);
        assert!(d.error.is_empty(), "{}", d.error);
        d.select(vec![id]);
        // 灯台の先は、作品の中央から左へ60。
        d.apply_ops(vec![
            pivot::set_mode(id, "placed"),
            Op::Set(id.at("pivot.x"), Value::Number(-60.)),
            Op::Set(id.at("pivot.y"), Value::Number(0.)),
            Op::Set(id.at("pivot.rotation"), Value::Number(0.)),
        ]);
        for (time, angle) in [(0., -40.), (1., 40.), (2., 220.)] {
            d.editor.workspace().time = time;
            let ops = pivot::numeric(
                &d,
                &[id],
                &[Op::Set(id.at("rotation"), Value::Number(angle))],
            )
            .unwrap();
            let ops = super::super::motion::edit_values(&mut d, ops, true).unwrap();
            d.apply_ops(ops);
        }
        let p = d.displayed();
        for time in [0., 0.4, 1., 1.5, 2.] {
            let mut cache = Default::default();
            let f = theo_core::evaluate(p, theo_core::FIRST, time.into(), &mut cache).unwrap();
            let pose = theo_core::drawing::pose(p, p.layer(id).unwrap(), Some(f));
            let [x, y] = pose.screen([20., 60.]);
            assert!((x - 20.).abs() < 0.001 && (y - 60.).abs() < 0.001, "{time}");
            let pixels = theo_core::gradient::Gradient::pixels(p.layer(id).unwrap(), f, p.size());
            // 光の向きに沿って、根元は明るく、先は消える。
            let [u, v] = pose.screen([110., 60.]);
            assert!(pixels[60 * 160 + 21][3] > 200);
            if (0. ..160.).contains(&u) && (0. ..120.).contains(&v) {
                assert!(pixels[v as usize * 160 + u as usize][3] < 40);
            }
        }
        // 自分で決めるまでは、描いた物の中央で回る。
        let mut plain = p.layer(id).unwrap().clone();
        plain.values.retain(|k, _| !k.starts_with("pivot."));
        let middle = arrange::middle(p, &plain).unwrap();
        assert!(middle.distance(pos2(80., 60.)) < 0.001);
    }

    fn screen(size: Vec2) -> (Screen, egui_wgpu::RenderState) {
        let root = root();
        let state = egui_kittest::wgpu::create_render_state(
            setup(),
            egui_wgpu::RendererOptions::PREDICTABLE,
        );

        let app = Studio::new(
            root.join("config"),
            root.join("projects"),
            Some(state.clone()),
        );
        let h = Harness::builder()
            .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                state.clone(),
            ))
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_size(size)
            .build_ui_state(|ui, a: &mut Studio| a.show(ui), app);

        (h, state)
    }

    fn sphere(width: f32) -> Screen {
        sphere_at(vec2(width, 720.))
    }

    fn sphere_at(size: Vec2) -> Screen {
        let (mut h, _) = screen(size);
        let folder = root().join("浮標");
        storage::Writer::new(folder.clone())
            .submit(buoy().project(), Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        h.state_mut().open(folder);
        h.state_mut()
            .doc
            .as_mut()
            .unwrap()
            .select([Obj(Kind::Object, 1)]);
        wait(&mut h, |s| {
            s.doc.as_ref().unwrap().state.scene.picture.is_some()
        });
        h
    }

    fn output(app: &Studio) -> Vec<u8> {
        let p = app.doc.as_ref().unwrap().displayed();
        app.gpu
            .as_ref()
            .unwrap()
            .renderer
            .frame(p, p.workspace.time)
            .unwrap()
    }
    fn coast_drag(size: Vec2) -> (Screen, egui_wgpu::RenderState) {
        let (mut h, state) = screen(size);
        h.step();
        h.get_by_label("見本").click();
        h.step();
        reveal(&mut h, "天窓海岸", Rect::from_min_size(Pos2::ZERO, size));
        h.get_by_label("天窓海岸").click();
        super::super::tests::wait(&mut h, |s| {
            s.doc
                .as_ref()
                .is_some_and(|d| d.state.scene.picture.is_some() && d.rect.is_positive())
        });

        (h, state)
    }

    #[test]
    fn scene_screen() {
        let _guard = scene_gpu_guard();
        let (mut h, _) = coast_drag(vec2(1280., 720.));
        let d = h.state().doc.as_ref().unwrap();
        let ball = d
            .displayed()
            .items(Kind::Object)
            .find(|i| name(i) == "朱色の太陽")
            .unwrap()
            .id;
        let original = d.displayed().item(ball).unwrap().clone();

        let before = output(h.state());
        let at = d.state.scene.coast_ball(d.rect);
        h.hover_at(at);
        h.step();
        h.drag_at(at);
        h.step();

        let to = at + vec2(-24., 4.);
        h.hover_at(to);
        h.step();
        h.event(Event::PointerButton {
            pos: to,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        });
        h.step();
        wait(&mut h, |s| {
            s.doc
                .as_ref()
                .unwrap()
                .state
                .scene
                .picture
                .as_ref()
                .is_some_and(|pic| !pic.stamp.4)
        });
        let d = h.state().doc.as_ref().unwrap();
        assert_eq!(selected(d), vec![ball]);
        assert!(!d.state.scene.picture.as_ref().unwrap().stamp.4);
        assert_ne!(
            d.displayed().item(ball).unwrap().values[POS[0]],
            original.values[POS[0]]
        );
        assert!(before != output(h.state()));
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.step();
        assert_eq!(
            h.state()
                .doc
                .as_ref()
                .unwrap()
                .displayed()
                .item(ball)
                .unwrap(),
            &original
        );
        h.get_by_label("シーン").click();
        h.step();
        assert!(h.state().doc.as_ref().unwrap().state.scene.side);
        h.key_press(Key::F);
        h.step();
        wait(&mut h, |s| {
            s.doc
                .as_ref()
                .unwrap()
                .state
                .scene
                .picture
                .as_ref()
                .is_some_and(|pic| pic.work != pic.cam)
        });
        let pic = h
            .state()
            .doc
            .as_ref()
            .unwrap()
            .state
            .scene
            .picture
            .as_ref()
            .unwrap();
        assert_ne!(pic.work, pic.cam);
        assert!(
            before == output(h.state()),
            "作業視点または移動の取り消しで出力が変わった"
        );
        // 右ドラッグで回り込み、決めた構図をそのまま撮影用のカメラへ写す。
        let turned = |h: &Harness<Studio>| {
            let d = h.state().doc.as_ref().unwrap();
            d.state.scene.orbit
        };
        let near = turned(&h);
        let at = h.state().doc.as_ref().unwrap().rect.center() - vec2(180., 90.);
        for (to, pressed) in [
            (at, true),
            (at + vec2(70., 30.), true),
            (at + vec2(70., 30.), false),
        ] {
            h.hover_at(to);
            h.event(Event::PointerButton {
                pos: to,
                button: PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            h.step();
        }
        let view = turned(&h).unwrap();
        assert_ne!(Some(view), near);
        let revision = h.state().doc.as_ref().unwrap().displayed().revision;
        h.get_by_label("カメラをこの視点に合わせる").click();
        h.step();
        assert_eq!(turned(&h), None);
        wait(&mut h, |s| {
            let d = s.doc.as_ref().unwrap();
            d.displayed().revision != revision
                && d.state
                    .scene
                    .picture
                    .as_ref()
                    .is_some_and(|pic| pic.cam.abs_diff_eq(view, 1e-3) && pic.work == pic.cam)
        });
        assert!(h.query_by_label("視点を戻す").is_none());
        // 自動記録中に決めた構図は、撮影用のカメラの動きになる。
        let d = h.state_mut().doc.as_mut().unwrap();
        d.editor.workspace().time = 1.;
        d.state.motion.auto = true;
        d.state.scene.orbit = Some(Mat4::from_translation(Vec3::X) * view);
        frame_view(d);
        let p = d.displayed();
        let cam = p.item(p.selected_stage()).unwrap().link("camera").unwrap();
        assert_eq!(p.keys(&cam.at("position.x")).len(), 2);
        d.state.motion.auto = false;
        h.get_by_label("完成画面").click();
        h.step();
        wait(&mut h, |s| !s.doc.as_ref().unwrap().state.scene.side);
        let scene = &h.state().doc.as_ref().unwrap().state.scene;
        assert!(!scene.side);
        super::super::tests::drain(&h);
    }

    #[test]
    fn measure_coast_drag() {
        let _guard = scene_gpu_guard();
        if std::env::var_os("LOOK_SPEED").is_none() {
            return;
        }
        let (mut h, state) = coast_drag(vec2(1920., 1080.));
        let d = h.state().doc.as_ref().unwrap();
        let at = d.state.scene.coast_ball(d.rect);
        h.hover_at(at);
        h.step();
        h.drag_at(at);
        h.step();

        assert_eq!(
            h.state().doc.as_ref().unwrap().displayed().size(),
            (1920, 1080)
        );
        let mut times = vec![];
        for i in 0..55 {
            let start = std::time::Instant::now();
            h.hover_at(at + vec2(-10. - i as f32, 4.));
            h.step();
            state
                .device
                .poll(egui_wgpu::wgpu::PollType::wait_indefinitely())
                .unwrap();
            let _image = h.render().unwrap();
            if i >= 5 {
                times.push(start.elapsed().as_secs_f64() * 1000.)
            }
        }
        assert!(h.state().doc.as_ref().unwrap().previewing());
        times.sort_by(f64::total_cmp);
        println!("coast egui 1920x1080 ms {times:?}");
        super::super::tests::drain(&h);
    }

    #[test]
    fn placement_axes_fit_with_and_without_time() {
        let _guard = scene_gpu_guard();
        let out = root();
        let mut h = sphere_at(vec2(1280., 800.));
        h.get_by_label("配置").click();
        h.step();
        for open in [false, true] {
            if open {
                h.get_by_label("タイムライン").click();
                h.step();
            }
            for size in [vec2(1280., 800.), vec2(860., 600.)] {
                h.set_size(size);
                h.hover_at(Pos2::ZERO);
                h.step();
                let bounds = Rect::from_min_size(Pos2::ZERO, size);
                super::super::tests::settle(&mut h, "高さ", bounds, |h| {
                    h.get_by_label("高さ").rect()
                });
                let d = h.state_mut().doc.as_mut().unwrap();
                assert_eq!(d.state.motion.open, open);
                d.saved_at = "2026/01/01 09:00".into();
                h.step();
                let clip = h
                    .state()
                    .doc
                    .as_ref()
                    .unwrap()
                    .height_record_clip
                    .intersect(bounds);
                let mut bottom = clip.top();
                for labels in [
                    ["左右", "高さ", "奥行き"],
                    ["回転 X", "回転 Y", "回転 Z"],
                    ["倍率 X", "倍率 Y", "倍率 Z"],
                ] {
                    let [x, y, z] = labels.map(|label| h.get_by_label(label).rect());
                    let row = x.union(y).union(z);
                    // 低い画面では縦にめくる。横は三軸とも切れない。
                    assert!(
                        clip.x_range().contains(row.left())
                            && clip.x_range().contains(row.right())
                            && (size.x < 1000. || clip.contains_rect(row))
                            && bottom <= row.top(),
                        "{labels:?} {row:?} {clip:?}"
                    );
                    assert!(x.right() <= y.left() && y.right() <= z.left());
                    assert!(
                        x.y_range().contains(y.center().y) && z.y_range().contains(y.center().y)
                    );
                    bottom = row.bottom();
                }
                super::super::tests::drain(&h);
                h.render()
                    .unwrap()
                    .save(out.join(format!("axes-{}-{open}.png", size.x)))
                    .unwrap();
            }
        }
    }

    #[test]
    fn scene_inspect_panels() {
        let _guard = scene_gpu_guard();
        let out =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/scene-panels");
        fs::create_dir_all(&out).unwrap();
        for width in [1280., 820.] {
            let mut h = sphere_at(vec2(width, 800.));
            for (tab, item, file) in [
                ("配置", "物の名前", "place"),
                ("材質", "この物だけ色を分ける", "material"),
                ("光と空", "夕方", "light"),
                ("効果", "輪郭光", "effects"),
            ] {
                h.get_by_label(tab).click();
                h.step();
                show(&mut h, item, width);
                h.hover_at(Pos2::ZERO);
                h.step();
                wait(&mut h, |s| !s.doc.as_ref().unwrap().previewing());
                assert!(!h.get_by_label(item).accesskit_node().is_disabled());
                super::super::tests::drain(&h);
                h.render()
                    .unwrap()
                    .save(out.join(format!("{file}-{width}.png")))
                    .unwrap();
            }
            h.get_by_label("配置").click();
            h.step();
            show(&mut h, "高さ", width);
            h.get_by_label("高さ").click_secondary();
            h.run_steps(3);
            h.get_by_label("計算で動かす").click();
            wait(&mut h, |s| {
                s.doc
                    .as_ref()
                    .unwrap()
                    .dock
                    .find_tab(&crate::ui::nodes::tab())
                    .is_some()
            });
            h.hover_at(Pos2::ZERO);
            h.step();
            super::super::tests::drain(&h);
            h.render()
                .unwrap()
                .save(out.join(format!("nodes-{width}.png")))
                .unwrap();
        }
    }

    #[test]
    fn scene_evening_light() {
        let _guard = scene_gpu_guard();
        let mut h = sphere(1280.);
        let before = output(h.state());
        h.get_by_label("光と空").click();
        h.step();
        show(&mut h, "夕方", 1280.);
        h.get_by_label("夕方").hover();
        wait(&mut h, |s| s.doc.as_ref().unwrap().previewing());
        assert!(before != output(h.state()));
        h.hover_at(Pos2::ZERO);
        wait(&mut h, |s| !s.doc.as_ref().unwrap().previewing());
        assert!(before == output(h.state()));
        h.get_by_label("夕方").click();
        h.step();
        h.hover_at(Pos2::ZERO);
        h.step();
        assert!(!h.state().doc.as_ref().unwrap().previewing());
        assert!(before != output(h.state()));
        super::super::tests::drain(&h);
    }

    fn show(h: &mut Screen, label: &str, width: f32) {
        reveal(h, label, Rect::from_min_size(Pos2::ZERO, vec2(width, 720.)));
    }

    #[test]
    fn a_see_through_color_from_an_older_work_keeps_its_look_and_reads_as_percent() {
        let _guard = scene_gpu_guard();
        let mut h = sphere(1280.);
        let ball = Obj(Kind::Object, 1);
        let color = |s: &Studio| {
            let p = s.doc.as_ref().unwrap().editor.project();
            let material = p
                .items(Kind::Binding)
                .find(|b| b.link("object") == Some(ball))
                .and_then(|b| b.link("material"))
                .unwrap();
            match p.read_value(&material.at("color")) {
                Ok(Value::Color(c)) => (material, c),
                v => panic!("{v:?}"),
            }
        };
        let (material, solid) = color(h.state());
        let old = [solid[0], solid[1], solid[2], 0.255];
        h.state_mut()
            .doc
            .as_mut()
            .unwrap()
            .apply_ops(vec![Op::Set(material.at("color"), Value::Color(old))]);
        let before = output(h.state());
        h.step();
        h.get_by_label("配置").click();
        h.step();
        show(&mut h, "共通の中心", 1280.);
        assert_eq!(color(h.state()).1, old);
        assert!(before == output(h.state()));
        // 名前と位置が先に並び、回す中心の選び方は後に来る。
        assert!(
            h.get_by_label("物の名前").rect().bottom() < h.get_by_label("共通の中心").rect().top()
        );
        let field = h.get_by_role_and_label(accesskit::Role::SpinButton, "色の不透明度");
        assert_eq!(field.value().as_deref(), Some("26%"));
        field.click();
        h.step();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.step();
        h.event(Event::Text("50".into()));
        h.step();
        h.key_press(Key::Enter);
        h.step();
        assert_eq!(color(h.state()).1, [solid[0], solid[1], solid[2], 0.5]);
        assert!(before != output(h.state()));
        super::super::tests::drain(&h);
    }

    #[test]
    fn scene_shared_color() {
        let _guard = scene_gpu_guard();
        let mut h = sphere(1280.);
        let ball = Obj(Kind::Object, 1);
        h.get_by_label("材質").click();
        h.step();
        show(&mut h, "この物だけ色を分ける", 1280.);
        h.get_by_label("この物だけ色を分ける").click();
        h.step();
        assert!(
            h.state()
                .doc
                .as_ref()
                .unwrap()
                .displayed()
                .items(Kind::Binding)
                .any(|b| b.link("object") == Some(ball) && b.values.contains_key("color"))
        );
        show(&mut h, "共有の色に戻す", 1280.);
        h.get_by_label("共有の色に戻す").click();
        h.step();
        show(&mut h, "この物だけ色を分ける", 1280.);
        let d = h.state().doc.as_ref().unwrap();
        assert!(
            d.displayed()
                .items(Kind::Binding)
                .any(|b| b.link("object") == Some(ball) && !b.values.contains_key("color"))
        );
        super::super::tests::drain(&h);
    }

    #[test]
    fn scene_effects() {
        let _guard = scene_gpu_guard();
        let mut h = sphere(1280.);
        h.get_by_label("効果").click();
        h.step();
        wait(&mut h, |s| {
            s.doc
                .as_ref()
                .unwrap()
                .state
                .scene
                .picture
                .as_ref()
                .is_some_and(|pic| pic.tex.is_none())
        });
        let scene = &h.state().doc.as_ref().unwrap().state.scene;
        assert!(scene.picture.as_ref().unwrap().tex.is_none());
        let clean = output(h.state());
        let effect_order = |app: &Studio| {
            let p = app.doc.as_ref().unwrap().editor.project();
            render::effects::stack(p, p.selected_stage())
                .into_iter()
                .map(|i| render::effects::NAMES[render::effects::kind(p, i).unwrap()])
                .collect::<Vec<_>>()
        };

        let try_effect = |h: &mut Screen, label: &str| {
            show(h, label, 1280.);
            // スクロール中は位置を取り直し、狙った効果を試せるまでカーソルを合わせる。
            let ready = (0..120).any(|_| {
                let button = h.get_by_label(label);
                let rect = button.rect();
                button.hover();
                h.step();
                let scene = &h.state().doc.as_ref().unwrap().state.scene;
                matches!(scene.audition, Some(Audition::Effect(k)) if render::effects::NAMES[k] == label)
                    && h.get_by_label(label).rect() == rect
            });
            assert!(ready, "{label} にカーソルを合わせて試せません");
        };
        try_effect(&mut h, "輪郭光");
        assert!(h.state().doc.as_ref().unwrap().previewing());
        assert!(effect_order(h.state()).is_empty());
        assert!(
            clean != output(h.state()),
            "輪郭光を試しても絵が変わりません"
        );
        h.hover_at(Pos2::ZERO);
        wait(&mut h, |s| !s.doc.as_ref().unwrap().previewing());
        assert!(clean == output(h.state()));
        for label in ["輪郭光", "モノクロ"] {
            try_effect(&mut h, label);
            h.get_by_label(label).click();
            h.step();
            // 追加でポインターの下に移った別の効果を試したままにしない。
            h.hover_at(Pos2::ZERO);
            h.step();
            wait(&mut h, |s| !s.doc.as_ref().unwrap().previewing());
        }
        assert_eq!(effect_order(h.state()), ["輪郭光", "モノクロ"]);
        super::super::tests::aligned_rects(h.query_all_by_label("強さ").map(|n| n.rect()));
        fn monochrome_eye(h: &Screen) -> egui_kittest::Node<'_> {
            h.query_all_by_label("モノクロ")
                .find(|n| {
                    n.parent()
                        .is_some_and(|row| row.query_by_label("外す").is_some())
                })
                .expect("重ねたモノクロの表示を切り替える")
        }
        fn show_eye(h: &mut Screen) {
            monochrome_eye(h).scroll_to_me();
            h.step();
            settle(
                h,
                "モノクロ",
                Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.)),
                |h| monochrome_eye(h).rect(),
            );
        }
        show_eye(&mut h);
        let layered = output(h.state());
        assert!(layered != clean);
        // 押す矢印そのものを見える所へ送り、止まってから押す。
        fn earlier(h: &Screen) -> egui_kittest::Node<'_> {
            h.query_all_by_label("↑")
                .find(|node| !node.accesskit_node().is_disabled())
                .expect("モノクロを先にかけられる")
        }
        earlier(&h).scroll_to_me();
        h.step();
        settle(
            &mut h,
            "↑",
            Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.)),
            |h| earlier(h).rect(),
        );
        earlier(&h).click();
        h.step();
        wait(&mut h, |s| effect_order(s) == ["モノクロ", "輪郭光"]);
        assert_eq!(effect_order(h.state()), ["モノクロ", "輪郭光"]);
        let reordered = output(h.state());
        assert!(layered != reordered);
        show_eye(&mut h);
        monochrome_eye(&h).click();
        h.step();
        let paused = output(h.state());
        assert!(paused != clean && paused != layered && paused != reordered);
        for remaining in [1, 0] {
            show(&mut h, "外す", 1280.);
            h.query_all_by_label("外す")
                .next()
                .expect("効果の解除ボタン")
                .click();
            h.step();
            wait(&mut h, |s| effect_order(s).len() == remaining);
            assert_eq!(effect_order(h.state()).len(), remaining);
        }
        h.hover_at(Pos2::ZERO);
        h.step();
        wait(&mut h, |s| !s.doc.as_ref().unwrap().previewing());
        assert!(effect_order(h.state()).is_empty());
        assert!(clean == output(h.state()));
        super::super::tests::drain(&h);
    }
    #[test]
    fn scene_projection() {
        let _guard = scene_gpu_guard();
        let mut h = sphere(1280.);
        h.get_by_label("撮影").click();
        h.step();
        show(&mut h, "平行投影", 1280.);
        h.get_by_label("平行投影").click();
        h.step();
        let p = h.state().doc.as_ref().unwrap().displayed();
        let cam = p.item(p.selected_stage()).unwrap().link("camera").unwrap();
        assert_eq!(
            p.item(cam).unwrap().values["projection"],
            Value::Choice("orthographic".into())
        );
        h.get_by_label("透視").click();
        h.step();

        assert_eq!(
            h.state()
                .doc
                .as_ref()
                .unwrap()
                .displayed()
                .item(cam)
                .unwrap()
                .values["projection"],
            Value::Choice("perspective".into())
        );
        super::super::tests::drain(&h);
    }
    #[test]
    fn scene_layer_order() {
        let _guard = scene_gpu_guard();
        let mut h = sphere(1280.);
        h.get_by_label("追加するレイヤーを選ぶ").click();
        h.step();
        show(&mut h, "レイヤーを追加", 1280.);
        h.get_by_label("レイヤーを追加").click();
        h.step();
        let p = h.state().doc.as_ref().unwrap().displayed();
        assert!(p.layers().len() >= 3);
        assert_eq!(p.layers()[1].content, Content::Scene3D);
        h.get_by_label("追加").click();
        h.step();
        show(&mut h, "箱", 1280.);
        h.get_by_label("箱").click();
        h.step();
        let d = h.state().doc.as_ref().unwrap();
        assert_eq!(
            name(d.displayed().item(selected(d)[0]).unwrap()),
            "箱",
            "{}",
            d.error
        );
        super::super::tests::drain(&h);
    }
    #[test]
    fn light_and_sky_numbers_share_a_column() {
        let mut d = doc(buoy().project().clone());
        let stage = d.displayed().selected_stage();
        let sky = d.displayed().item(stage).unwrap().link("sky").unwrap();
        let light = d.displayed().next_id(Kind::Light);
        d.editor
            .manual(vec![Op::Create(Item::new(light, Some(stage)))])
            .unwrap();
        let h = Harness::builder()
            .with_size(vec2(236., 460.))
            .with_context_setup(style)
            .build_ui(|ui| {
                look::fields(&mut d, ui, &[sky], &["brightness", "fog"]);
                look::fields(&mut d, ui, &[light], &["intensity", "softness"]);
            });
        super::super::tests::aligned_numbers(&h, &["明るさ", "霧の濃さ", "強さ", "影の柔らかさ"]);
    }

    #[test]
    fn settings_keep_three_axes_in_view_with_or_without_time() {
        let _guard = scene_gpu_guard();
        let mut h = sphere_at(vec2(1280., 800.));
        for size in [vec2(1280., 800.), vec2(860., 600.)] {
            h.set_size(size);
            for open in [false, true] {
                h.state_mut().doc.as_mut().unwrap().state.motion.open = open;
                h.step();
                let _ = h.run_ok();
                let clip = h.state().doc.as_ref().unwrap().height_record_clip;
                let mut columns = [Vec::new(), Vec::new(), Vec::new()];
                for names in [
                    ["左右", "高さ", "奥行き"],
                    ["回転 X", "回転 Y", "回転 Z"],
                    ["倍率 X", "倍率 Y", "倍率 Z"],
                ] {
                    let row = names.map(|name| {
                        let button = h.get_by_label(&format!("{name}のキーを足す")).rect();
                        assert!(
                            button.left() >= clip.left() && button.right() <= clip.right(),
                            "{name} {button:?} {clip:?}"
                        );
                        h.query_all_by_label(name)
                            .find(|n| n.accesskit_node().role() == accesskit::Role::SpinButton)
                            .expect(name)
                            .rect()
                    });
                    for (col, r) in columns.iter_mut().zip(row) {
                        assert!(
                            r.left() >= clip.left() && r.right() <= clip.right(),
                            "{size:?} {r:?} {clip:?}"
                        );
                        assert!((r.center().y - row[0].center().y).abs() < 1.);
                        col.push(r);
                    }
                }
                for col in columns {
                    super::super::tests::aligned_rects(col);
                }
            }
        }
        super::super::tests::drain(&h);
    }
    #[test]
    fn scene_narrow_controls() {
        let _guard = scene_gpu_guard();
        let mut h = sphere(820.);
        for (tab, button) in [
            ("光と空", "夕方"),
            ("材質", "この物だけ色を分ける"),
            ("撮影", "平行投影"),
            ("効果", "光"),
        ] {
            show(&mut h, tab, 820.);
            h.get_by_label(tab).click();
            h.step();
            show(&mut h, button, 820.);
            assert!(!h.get_by_label(button).accesskit_node().is_disabled());
            if button == "夕方" {
                let before = output(h.state());
                h.get_by_label(button).click();
                h.step();
                assert!(before != output(h.state()));
            }
        }
        // 低い欄では、種類を開いてから効果を選ぶ。
        h.get_by_label("光").click();
        h.step();
        h.step();
        h.get_by_label("輪郭光").click();
        h.step();
        show(&mut h, "外す", 820.);
        super::super::tests::drain(&h);
    }
    #[test]
    fn scene_glb_pose() {
        let _guard = scene_gpu_guard();
        let mut h = sphere(1280.);
        let root = root();
        wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
        let path = root.join("動き.glb");
        fs::write(&path, moving_glb(true)).unwrap();
        let d = h.state_mut().doc.as_mut().unwrap();
        d.state.scene.panel = 0;
        assert!(REG.route(
            d,
            &incoming::Target::Screen("scene"),
            incoming::Input::File(path),
            Pos2::ZERO
        ));

        wait(&mut h, |s| s.doc.as_ref().unwrap().jobs.is_empty());
        show(&mut h, "読み込めなかった部分", 1280.);
        h.get_by_label("読み込めなかった部分").click();
        h.step();
        show(&mut h, "光の影響を受けない材質", 1280.);
        show(&mut h, "読み込めなかった部分", 1280.);
        h.get_by_label("読み込めなかった部分").click();
        h.step();
        show(&mut h, "上へ", 1280.);
        h.get_by_label("上へ").click();
        h.step();
        wait(&mut h, |s| {
            let d = s.doc.as_ref().unwrap();
            let p = d.displayed();
            let item = p.item(selected(d)[0]).unwrap();
            item.values
                .get("motionStart")
                .and_then(|v| v.number().ok())
                .is_some_and(|start| p.workspace.time > start)
        });
        // 描画が遅い機械では、欄を送る間に再生が終わることがある。
        let stopped = |h: &Screen| {
            let d = h.state().doc.as_ref().unwrap();
            d.displayed()
                .item(selected(d)[0])
                .unwrap()
                .values
                .get("motionHold")
                .and_then(|v| v.number().ok())
                .is_some_and(|held| held > 0.)
        };
        for _ in 0..20 {
            let name = ["このポーズで止める", "最初から動かす"]
                .into_iter()
                .find(|name| h.query_by_label(name).is_some())
                .unwrap();
            h.get_by_label(name).scroll_to_me();
            h.run_steps(3);
            if let Some(button) = h.query_by_label(name) {
                button.click();
            }
            h.run_steps(2);
            if stopped(&h) {
                break;
            }
        }
        wait(&mut h, |s| {
            let d = s.doc.as_ref().unwrap();
            let p = d.displayed();
            p.item(selected(d)[0])
                .unwrap()
                .values
                .get("motionHold")
                .and_then(|v| v.number().ok())
                .is_some_and(|held| held > 0. && p.workspace.time > held)
        });
        let d = h.state().doc.as_ref().unwrap();
        let id = selected(d)[0];
        let item = d.displayed().item(id).unwrap();
        assert_eq!(item.values["motionClip"], Value::Number(1.));
        let held = item.values["motionHold"].number().unwrap();
        assert!(held > 0. && held < 4., "{held}");
        assert!(d.displayed().workspace.time > held);
        let bounds = |d: &Doc| {
            d.state
                .scene
                .picture
                .as_ref()
                .unwrap()
                .scene
                .bounds(id)
                .unwrap()
        };
        let pose = bounds(d);
        h.get_by_label("停止").click();
        h.step();
        wait(&mut h, |s| !s.doc.as_ref().unwrap().state.playing);
        assert_eq!(bounds(h.state().doc.as_ref().unwrap()), pose);
        let stopped = h.state().doc.as_ref().unwrap().displayed().workspace.time;
        h.get_by_label("ここから動かす").click();
        // GPUがない時は、ほかの描画が空くまで前の絵が残る。
        wait(&mut h, |s| {
            let d = s.doc.as_ref().unwrap();
            d.displayed().workspace.time > stopped && bounds(d).0.y > pose.0.y
        });
        let p = h.state().doc.as_ref().unwrap().displayed();
        let start = p.item(id).unwrap().values["motionStart"].number().unwrap();
        assert!((stopped - start - held).abs() < 1e-6);
        h.get_by_label("停止").click();
        h.step();
        assert_eq!(
            h.state()
                .doc
                .as_ref()
                .unwrap()
                .displayed()
                .item(id)
                .unwrap()
                .values["motionHold"],
            Value::Number(-1.)
        );
        super::super::tests::drain(&h);
    }
}
