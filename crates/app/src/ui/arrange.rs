use super::*;
use theo_core::{Content, Layer, Op, Project, Value, drawing as geo};

#[derive(Default, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Guides {
    thirds: bool,
    middle: bool,
    margin: bool,
    grid: bool,
    /// 初めて升目を出す時に、作品の大きさから決める。
    step: u32,
}

impl Guides {
    pub(super) fn lines(self, extent: f32) -> impl Iterator<Item = f32> {
        let step = self.step.max(1) as f32;
        let end = if self.grid {
            (extent / step).ceil() as u32
        } else {
            0
        };
        self.rules(extent)
            .chain((1..end).map(move |i| i as f32 * step))
    }
    fn rules(self, extent: f32) -> impl Iterator<Item = f32> {
        [
            (self.thirds, 1. / 3.),
            (self.thirds, 2. / 3.),
            (self.middle, 0.5),
            (self.margin, 0.05),
            (self.margin, 0.95),
        ]
        .into_iter()
        .filter_map(move |(on, t)| on.then_some(extent * t))
    }

    pub(super) fn paint(self, painter: &Painter, image: Rect, size: (u32, u32), mirror: bool) {
        let zoom = image.width() / size.0 as f32;
        for (axis, n) in [size.0, size.1].into_iter().enumerate() {
            let n = n as f32;
            let at = |t: f32| if mirror && axis == 0 { n - t } else { t } * zoom;
            // 升目は数が多いので、下の絵が見える薄さにする。
            if self.grid {
                for i in 1..(n / self.step.max(1) as f32).ceil() as u32 {
                    let t = at((i * self.step.max(1)) as f32);
                    let mut ends = [image.min, image.max];
                    ends[0][axis] += t;
                    ends[1][axis] = ends[0][axis];
                    painter.line_segment(ends, (2., Color32::from_white_alpha(45)));
                    painter.line_segment(ends, (1., Color32::from_black_alpha(70)));
                }
            }
            for t in self.rules(n) {
                rule(painter, image, axis, at(t), false);
            }
        }
    }
    pub(super) fn menu(&mut self, ui: &mut Ui, size: (u32, u32)) {
        ui.separator();
        for (label, on) in [
            ("三分割", &mut self.thirds),
            ("中央", &mut self.middle),
            ("画面の端の余白", &mut self.margin),
            ("升目", &mut self.grid),
        ] {
            widgets::switch(ui, on, label);
        }
        if self.grid {
            if self.step == 0 {
                self.step = (size.0.min(size.1) / 18).max(16);
            }
            widgets::setting(ui, "升目の大きさ", |ui, _| {
                ui.add(widgets::number(
                    "升目の大きさ",
                    DragValue::new(&mut self.step)
                        .range(1..=u32::MAX)
                        .suffix(" px"),
                ));
            });
        }
    }
}

fn rule(p: &Painter, image: Rect, axis: usize, t: f32, active: bool) {
    let mut ends = [image.min, image.max];
    ends[0][axis] += t;
    ends[1][axis] = ends[0][axis];
    if !p
        .clip_rect()
        .intersects(Rect::from_two_pos(ends[0], ends[1]).expand(1.))
    {
        return;
    }
    p.line_segment(ends, (2., Color32::from_black_alpha(125)));
    p.line_segment(
        ends,
        (
            1.,
            if active {
                RED
            } else {
                Color32::from_white_alpha(175)
            },
        ),
    );
}
fn canvas(p: &Project) -> Rect {
    let (w, h) = p.size();
    Rect::from_min_size(Pos2::ZERO, vec2(w as f32, h as f32))
}
fn marks(r: Rect, axis: usize) -> [f32; 3] {
    [r.min[axis], r.center()[axis], r.max[axis]]
}

pub(super) fn shape(line: &theo_core::Line, pose: geo::Pose) -> Rect {
    let mut r = Rect::NOTHING;
    for pt in geo::flatten(line) {
        let [x, y] = pt.xy;
        let half = pt.width * 0.5;
        let center = pose.screen([x, y]);
        let a = pose.screen([x + half, y]);
        let b = pose.screen([x, y + half]);
        for i in 0..2 {
            let radius = (a[i] - center[i]).hypot(b[i] - center[i]);
            r.min[i] = r.min[i].min((center[i] - radius) as f32);
            r.max[i] = r.max[i].max((center[i] + radius) as f32);
        }
    }
    r
}

/// 動きを掛ける前の、描いた物の中央。
pub(super) fn middle(p: &Project, l: &Layer) -> Option<Pos2> {
    let mut l = l.clone();
    for k in [
        "position.x",
        "position.y",
        "scale.x",
        "scale.y",
        "pivot.rotation",
    ] {
        l.values.remove(k);
    }
    bounds(p, &l).map(|r| r.center())
}
pub(super) fn bounds(p: &Project, l: &Layer) -> Option<Rect> {
    let mut r = Rect::NOTHING;
    match &l.content {
        _ if l.is_gradient() => {
            let (w, h) = p.size();
            let [a, b] = match &l.gradient_area {
                Some(area) => area.bounds()?,
                None => [[0.; 2], [w as f64, h as f64]],
            };
            let pose = geo::pose(p, l, None);
            for at in [a, [b[0], a[1]], b, [a[0], b[1]]] {
                r.extend_with(Pos2::from(pose.screen(at).map(|n| n as f32)));
            }
        }
        Content::Shape => {
            let mut cache = Default::default();
            let f = theo_core::evaluate(p, l.stage, p.workspace.time.into(), &mut cache).ok()?;
            let n = |k| theo_core::placement::number(f, l.uid(), k) as f32;
            let center = pos2(n("position.x"), n("position.y"));
            let (s, c) = n("rotation").to_radians().sin_cos();
            let w = n("width") * n("scale.x");
            let h = n("height") * n("scale.y");
            r = Rect::from_center_size(
                center,
                vec2((c * w).abs() + (s * h).abs(), (s * w).abs() + (c * h).abs()),
            );
        }
        Content::Text | Content::Image => {
            let pixels = render::lettering::frame_pixels(l, p, p.workspace.time)?;
            let [x, y, u, v] = render::lettering::ink_bounds(&pixels)?;
            r = Rect::from_min_max(pos2(x as f32, y as f32), pos2(u as f32, v as f32));
        }
        Content::Vector(lines) => {
            let pose = geo::pose(p, l, None);
            let frame = geo::frame_number(p, p.workspace.time);
            for line in lines
                .iter()
                .filter(|l| l.style.frame.is_none_or(|f| f == frame) && !l.style.cut)
            {
                r = r.union(shape(line, pose));
            }
        }
        Content::Raster => {
            let pose = geo::pose(p, l, None);
            let (w, h) = p.size();
            let (sw, sh) = l.dot_size((w, h)).unwrap_or((w, h));
            let pixel = [w as f64 / sw as f64, h as f64 / sh as f64];
            for (&key, tile) in l.tiles() {
                let x = key as u32 * theo_core::SIDE;
                let y = (key >> 32) as u32 * theo_core::SIDE;
                for (j, row) in tile.as_chunks::<64>().0.iter().enumerate() {
                    let Some(left) = row.iter().position(|c| c[3] > 0) else {
                        continue;
                    };
                    let right = row.iter().rposition(|c| c[3] > 0).unwrap() + 1;
                    for u in [left, right] {
                        for v in [j, j + 1] {
                            let pt = pose.screen([
                                (x as usize + u) as f64 * pixel[0],
                                (y as usize + v) as f64 * pixel[1],
                            ]);
                            r.extend_with(Pos2::from(pt.map(|n| n as f32)));
                        }
                    }
                }
            }
        }
        _ => return None,
    }
    r.is_positive().then_some(r)
}

pub(super) struct Snap {
    pub(super) rect: Rect,
    targets: [Vec<f32>; 2],
}
impl Snap {
    pub(super) fn new(p: &Project, l: &Layer, guides: Guides, part: Option<Rect>) -> Option<Self> {
        let rect = part.or_else(|| bounds(p, l))?;
        let page = canvas(p);
        let mut targets = std::array::from_fn(|i| {
            let mut v = marks(page, i).to_vec();
            v.extend(guides.lines(page.max[i]));
            v
        });
        let mut cache = Default::default();
        let frame = theo_core::evaluate(p, l.stage, p.workspace.time.into(), &mut cache).ok()?;
        let others: Vec<_> = p
            .layers_in(l.stage)
            .filter(|o| o.id != l.id && p.layer_opacity(frame, o).is_ok_and(|alpha| alpha > 0))
            .collect();
        // 写真を重ねた作品でも、動かし始めで止まらないように分けて調べる。
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get());
        let found = std::thread::scope(|s| {
            others
                .chunks(others.len().div_ceil(workers).max(1))
                .map(|part| {
                    s.spawn(|| part.iter().filter_map(|o| bounds(p, o)).collect::<Vec<_>>())
                })
                .collect::<Vec<_>>()
                .into_iter()
                .flat_map(|h| h.join().unwrap_or_default())
                .collect::<Vec<_>>()
        });
        for r in found {
            for (i, v) in targets.iter_mut().enumerate() {
                v.extend(marks(r, i))
            }
        }
        Some(Self { rect, targets })
    }
    pub(super) fn offset(&self, p: &Painter, image: Rect, zoom: f32, mut delta: Vec2) -> Vec2 {
        if delta == Vec2::ZERO || p.ctx().input(|i| i.modifiers.ctrl) {
            return delta;
        }
        let scale = zoom * p.ctx().pixels_per_point();
        let moved = self.rect.translate(delta);
        for (axis, targets) in self.targets.iter().enumerate() {
            if let Some((shift, t)) = nearest(marks(moved, axis), targets, scale) {
                delta[axis] += shift;
                rule(p, image, axis, t * zoom, true);
            }
        }
        delta
    }
}

fn nearest(edges: [f32; 3], targets: &[f32], scale: f32) -> Option<(f32, f32)> {
    edges
        .into_iter()
        .flat_map(|x| targets.iter().map(move |&t| (t - x, t)))
        .filter(|(d, _)| d.abs() * scale <= 6.)
        .min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
}

const NAMES: [&str; 10] = [
    "左にそろえる",
    "左右の中央にそろえる",
    "右にそろえる",
    "上にそろえる",
    "上下の中央にそろえる",
    "下にそろえる",
    "左右に等間隔",
    "上下に等間隔",
    "左右を反転",
    "上下を反転",
];

fn eligible(l: &Layer) -> bool {
    l.visible
        && !l.fixed
        && matches!(
            l.content,
            Content::Raster | Content::Vector(_) | Content::Text | Content::Image | Content::Shape
        )
        && !l.values.contains_key("mechanism")
        && !l.values.contains_key("part_layer")
}

pub(super) fn choices(d: &Doc, out: &mut commands::Choices) {
    let ids = d.selection();
    let p = d.editor.project();
    if ids.is_empty()
        || !ids.iter().all(|&id| {
            p.layer(id)
                .is_ok_and(|l| l.stage == p.selected_stage() && eligible(l))
        })
    {
        return;
    }
    for (action, name) in NAMES.into_iter().enumerate() {
        if (6..8).contains(&action) && ids.len() < 3 {
            continue;
        }
        if action >= 8
            && d.editor.selection.is_some()
            && p.layers()[d.selected_index()].content != Content::Raster
        {
            continue;
        }
        let words = match action {
            0..=5 => "整列 配置",
            6..=7 => "間隔",
            _ => "反転",
        };
        out.selected(name, words, move |d| arrange(d, action));
    }
}

fn arrange(d: &mut Doc, action: usize) {
    let p = d.editor.project();
    let ids = d.selection();
    if action >= 8 && d.editor.selection.is_some() {
        d.reflect_region(action - 8);
        return;
    }
    let mut items = Vec::new();
    for id in ids {
        let Ok(l) = p.layer(id) else { return };
        let Some(r) = bounds(p, l) else {
            d.error = "絵のあるレイヤーを選んでください。".into();
            return;
        };
        items.push((l, r));
    }
    let axis = if action < 6 { action / 3 } else { action % 2 };
    let frame = if items.len() == 1 {
        canvas(p)
    } else {
        items.iter().fold(Rect::NOTHING, |r, (_, b)| r.union(*b))
    };
    let mut next = frame.min[axis];
    let mut gap = 0.;
    if (6..8).contains(&action) {
        if items.len() < 3 {
            return;
        }
        items.sort_by(|a, b| a.1.min[axis].total_cmp(&b.1.min[axis]));
        gap = (frame.size()[axis] - items.iter().map(|(_, b)| b.size()[axis]).sum::<f32>())
            / (items.len() - 1) as f32;
    }
    let mut ops = vec![];
    for (l, r) in items {
        let shift = if action < 6 {
            marks(frame, axis)[action % 3] - marks(r, axis)[action % 3]
        } else if action < 8 {
            let amount = next - r.min[axis];
            next += r.size()[axis] + gap;
            amount
        } else {
            0.
        };
        let mut delta = Vec2::ZERO;
        delta[axis] = shift;
        ops.extend(changes(
            p,
            l,
            delta,
            (action >= 8).then_some((axis, r.center())),
        ));
    }
    apply(d, ops);
}

pub(super) fn changes(
    p: &Project,
    l: &Layer,
    mut delta: Vec2,
    flip: Option<(usize, Pos2)>,
) -> Vec<Op> {
    let id = l.uid();
    let mut cache = Default::default();
    let Ok(f) = theo_core::evaluate(p, l.stage, p.workspace.time.into(), &mut cache) else {
        return vec![];
    };
    let n = |key: &str, default: f64| {
        f.values
            .get(&id.at(key))
            .map(|v| &v.value)
            .or_else(|| l.values.get(key))
            .and_then(|v| v.number().ok())
            .unwrap_or(default)
    };
    let set = |key: &str, v| Op::Set(id.at(key), Value::Number(v));
    let mut ops = vec![];
    let drawing = l.is_gradient() || matches!(l.content, Content::Raster | Content::Vector(_));
    let angle = n("rotation", 0.);
    let start = n("pivot.rotation", angle);
    if let Some((axis, center)) = flip {
        if matches!(l.content, Content::Image | Content::Text) {
            let addr = id.at(["mirror_x", "mirror_y"][axis]);
            let value = f
                .values
                .get(&addr)
                .map(|v| &v.value)
                .or_else(|| l.values.get(&addr.1));
            ops.push(Op::Set(
                addr,
                Value::Bool(!matches!(value, Some(Value::Bool(true)))),
            ));
            // 傾けた絵は、画面の軸で映るよう傾きも逆にする。
            if l.content == Content::Image && angle != 0. {
                ops.push(set("rotation", -angle));
            }
            return ops;
        }
        let key = ["scale.x", "scale.y"][axis];
        ops.push(set(key, -n(key, 1.)));
        if l.content == Content::Shape && !drawing && angle != 0. {
            ops.push(set("rotation", -angle))
        }
        if drawing {
            // 画面の軸で映すには、局所軸の倍率と回転の向きを両方変える。
            if angle != start {
                ops.push(set("rotation", 2. * start - angle))
            }
            let origin = canvas(p).center()[axis]
                + (n(["position.x", "position.y"][axis], 0.)
                    + geo::pivot(l).map_or(0., |v| v[axis])) as f32;
            delta[axis] = 2. * (center[axis] - origin);
        }
    }
    for (i, key) in ["position.x", "position.y"].into_iter().enumerate() {
        if delta[i] != 0. {
            ops.push(set(key, n(key, 0.) + delta[i] as f64))
        }
    }
    if drawing && !ops.is_empty() && !l.values.contains_key("pivot.rotation") {
        ops.push(set("pivot.rotation", start))
    }
    ops
}
/// 引いている間も絵そのものを動かし、離した所で一度に残す。
pub(super) fn drag(d: &mut Doc, layer: usize, delta: Vec2, down: bool) {
    let p = d.editor.project();
    let ops = changes(p, &p.layers()[layer], delta, None);
    if ops.is_empty() {
        d.cancel_preview();
    } else if let Some(ops) = motion::transform(d, ops) {
        d.preview_ops(ops);
    }
    if !down {
        d.commit_preview();
    }
}
pub(super) fn apply(d: &mut Doc, ops: Vec<Op>) {
    if !ops.is_empty()
        && let Some(ops) = motion::transform(d, ops)
    {
        d.apply_ops(ops)
    }
}

#[test]
fn the_six_pixel_reach_follows_zoom_and_visible_thirds() {
    let guides = Guides {
        thirds: true,
        ..Default::default()
    };
    let targets: Vec<_> = guides.lines(300.).collect();
    let edges = [97., 112., 127.];
    assert_eq!(nearest(edges, &targets, 2.), Some((3., 100.)));
    assert_eq!(nearest(edges, &targets, 2.01), None);
    assert_eq!(
        nearest(
            edges,
            &Guides::default().lines(300.).collect::<Vec<_>>(),
            1.
        ),
        None
    );
}

#[test]
fn unequal_cards_leave_equal_gaps_and_undo_together() {
    use theo_core::{FIRST, Id as Object, Kind};
    let path = crate::ui::tests::root();
    let mut d = Doc::new(
        path.join("札"),
        Project::new("札".into(), 160, 80).unwrap(),
        false,
    );
    for (i, (x, w)) in [(20., 20.), (45., 10.), (130., 40.)]
        .into_iter()
        .enumerate()
    {
        let mut layer = Layer::screen(i as u64 + 2, FIRST, format!("札{i}"), Content::Shape);
        for (key, n) in [
            ("position.x", x),
            ("position.y", 40.),
            ("width", w),
            ("height", 20.),
        ] {
            layer.values.insert(key.into(), Value::Number(n));
        }
        d.apply_ops(vec![Op::Layer(Box::new(layer), i + 1)]);
    }
    d.select([4, 2, 3].map(|i| Object(Kind::Layer, i)));
    arrange(&mut d, 6);
    let boxes = |d: &Doc| {
        [1, 2, 3].map(|i| bounds(d.editor.project(), &d.editor.project().layers()[i]).unwrap())
    };
    let [a, b, c] = boxes(&d);
    assert_eq!((a.left(), c.right()), (10., 150.));
    assert_eq!(b.left() - a.right(), c.left() - b.right());
    d.history(true);
    assert_eq!(boxes(&d)[1].center().x, 45.);
}

#[test]
fn reflection_at_a_rotation_key_keeps_the_visible_center() {
    let mut d = Doc::new(
        crate::ui::tests::root().join("向き"),
        Project::new("向き".into(), 128, 128).unwrap(),
        false,
    );
    d.editor.begin([40., 52.]).unwrap();
    d.editor.line([68., 52.]).unwrap();
    d.editor.line([68., 68.]).unwrap();
    d.editor.finish(false);
    let id = d.editor.project().layers()[0].uid();
    d.editor
        .manual(vec![Op::Set(id.at("pivot.rotation"), Value::Number(0.))])
        .unwrap();
    d.editor.workspace().time = 1.;
    d.editor
        .set_at(
            theo_core::FIRST,
            id.at("rotation"),
            1.0.into(),
            Value::Number(35.),
            true,
        )
        .unwrap();
    let points = |p: &Project| {
        let layer = &p.layers()[0];
        let pose = geo::pose(p, layer, None);
        (bounds(p, layer).unwrap().center(), pose.screen([40., 52.]))
    };
    let (center, before) = points(d.editor.project());
    arrange(&mut d, 8);
    let (after, tip) = points(d.editor.project());
    assert!(center.distance(after) < 0.001);
    assert!((before[0] + tip[0] - 2. * f64::from(center.x)).abs() < 0.001);
    assert!((before[1] - tip[1]).abs() < 0.001);
}

#[test]
fn flipping_the_enclosed_ink_leaves_the_outside_mark_and_undo_restores_the_outline() {
    use theo_core::region::Region;
    let mut d = Doc::new(
        crate::ui::tests::root().join("囲み"),
        Project::new("囲み".into(), 80, 48).unwrap(),
        false,
    );
    d.editor.workspace().brush.diameter = 4.;
    for x in [12., 64.] {
        d.editor.begin([x, 20.]).unwrap();
        d.editor.finish(false);
    }
    let area = Region::make((80, 48), |x, y| {
        if (8..40).contains(&x) && (8..32).contains(&y) && (x < 20 || y < 24) {
            255
        } else {
            0
        }
    });
    d.return_area(area);
    let pixel = |d: &Doc, x| d.editor.project().layers()[0].pixel(x, 20);
    let ink = pixel(&d, 12);
    assert_ne!(ink[3], 0);
    arrange(&mut d, 8);
    assert_eq!(pixel(&d, 35), ink);
    assert_eq!(pixel(&d, 12)[3], 0);
    assert_eq!(pixel(&d, 64), ink);
    d.history(true);
    assert_eq!(pixel(&d, 12), ink);
    assert_eq!(d.editor.selection.as_ref().unwrap().at(10, 29), 255);
}
