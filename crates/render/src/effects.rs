use crate::*;
use theo_core::{Frame, Item, Kind, Value};

pub const ADJUST: usize = 30;
pub const ADJUST_FIELDS: [&str; 5] = ["brightness", "contrast", "hue", "saturation", "temperature"];
pub const NAMES: [&str; 31] = [
    "",
    "トゥーン",
    "フレネル",
    "陰影なし",
    "モノクロ",
    "縞模様",
    "グリッチ",
    "モーフ変形",
    "残像",
    "水面反射",
    "環境遮蔽",
    "鏡面反射",
    "球のレイ反射",
    "輪郭光",
    "階調化",
    "二色刷り",
    "走査線",
    "虹色",
    "明滅",
    "色反転",
    "モザイク",
    "光のにじみ",
    "夕映え",
    "青写真",
    "ぼかし",
    "フィルム粒子",
    "後ろをぼかす",
    "後ろをゆがめる",
    "後ろを二色にする",
    "薄くする",
    "色を調整",
];
pub const PAINT: usize = NAMES.len();
/// 広がりを選べる効果。
pub fn spreads(k: usize) -> bool {
    matches!(k, 21 | 24)
}
fn spread(f: &Frame, i: &Item, k: usize) -> f32 {
    // 広がりを持たない古い作品は、作った時の見た目のまま描く。
    if !i.values.contains_key("spread") {
        return if k == 21 { 12. } else { 3. };
    }
    f.values
        .get(&i.id.at("spread"))
        .map(|v| &v.value)
        .or_else(|| i.values.get("spread"))
        .and_then(|v| v.number().ok())
        .unwrap_or(12.)
        .clamp(1., 128.) as f32
}
pub fn supports(owner: Id, k: usize) -> bool {
    match k {
        ADJUST.. => true,
        26..=28 => owner.0 == Kind::Layer,
        29 => owner.0 != Kind::Object,
        _ => (1..=25).contains(&k),
    }
}
pub fn kind(p: &Project, i: &Item) -> Option<usize> {
    let def = p.item(i.link("effect")?).ok()?;
    let Value::Text(t) = def.values.get("type")? else {
        return None;
    };
    if t == "paint" {
        return PAINT.checked_add(usize::try_from(i.id.1).ok()?);
    }
    if t == "fade" {
        return Some(29);
    }
    if t == NAMES[ADJUST] {
        return Some(ADJUST);
    }
    NAMES[..29].iter().position(|n| *n == t).filter(|n| *n > 0)
}
pub fn stack(p: &Project, owner: Id) -> Vec<&Item> {
    let mut v = p
        .items(Kind::EffectUse)
        .filter(|i| i.link("object").or(i.link("layer")).or(i.stage) == Some(owner))
        .collect::<Vec<_>>();
    v.sort_by_key(|i| (i.order, i.id));
    v
}
fn adjustments(f: &Frame, i: &Item) -> [f32; 5] {
    ADJUST_FIELDS.map(|name| {
        f.values
            .get(&i.id.at(name))
            .map(|v| &v.value)
            .or_else(|| i.values.get(name))
            .and_then(|v| v.number().ok())
            .unwrap_or(0.) as f32
    })
}

pub(super) fn settings(p: &Project, f: &Frame, owner: Id) -> Vec<(Id, usize, f32)> {
    stack(p, owner)
        .into_iter()
        .filter_map(|i| {
            let get = |k: &str| {
                f.values
                    .get(&i.id.at(k))
                    .map(|v| &v.value)
                    .or_else(|| i.values.get(k))
            };
            let a = get("strength")
                .and_then(|v| v.number().ok())
                .unwrap_or(1.)
                .clamp(0., 1.);
            if a == 0. || get("enabled") == Some(&Value::Bool(false)) {
                return None;
            }
            let k = kind(p, i)?;
            if k == ADJUST && adjustments(f, i) == [0.; 5] {
                return None;
            }
            // 薄くする処理は従来どおり層の不透明度と最後の合成で一度だけ行う。
            (k != 29 && supports(owner, k)).then_some((i.id, k, a as f32))
        })
        .collect()
}
pub(crate) fn active(p: &Project, f: &Frame, owner: Id) -> bool {
    settings(p, f, owner)
        .iter()
        .any(|s| owner.0 != Kind::Object || s.1 < PAINT)
}
pub(super) fn window(p: &Project, f: &Frame, owner: Id) -> bool {
    settings(p, f, owner)
        .iter()
        .any(|s| (26..=28).contains(&s.1))
}

pub(super) struct Window<'a> {
    pub mask: &'a Buffer,
    pub previous: Option<&'a Buffer>,
    pub bounds: [u32; 4],
    pub last: Id,
}
pub(super) fn backdrop(
    i: &Input,
    g: &mut Gpu,
    src: &Buffer,
    id: Id,
    window: Window<'_>,
) -> Result<Buffer> {
    process_region(
        i,
        g,
        src.clone(),
        g.stride,
        id,
        Some(window.mask),
        Some(window),
    )
}
#[derive(Debug, Default)]
pub struct Trace {
    pub object: Option<Id>,
    pub materials: Vec<Id>,
    pub lights: Vec<Id>,
    pub effects: Vec<Id>,
}
impl scene::Scene {
    /// 完成カメラ上の正規化座標。光は舞台で有効な候補。
    pub fn trace(&self, p: &Project, f: &Frame, x: f32, y: f32) -> Trace {
        if !(0.0..=1.).contains(&x) || !(0.0..=1.).contains(&y) {
            return Trace::default();
        }
        let visible = p
            .layers_in(f.stage)
            .any(|l| l.content == Content::Scene3D && p.layer_opacity(f, l).unwrap_or(0) > 0);
        let object = if visible { self.pick(x, y) } else { None };
        let mut t = Trace {
            object,
            ..Default::default()
        };
        let mut add = |o| t.effects.extend(settings(p, f, o).into_iter().map(|s| s.0));
        if let Some(id) = object {
            for b in p.items(Kind::Binding).filter(|b| {
                b.link("object") == Some(id) && b.values.get("detached") != Some(&Value::Bool(true))
            }) {
                if let Some(m) = b.link("material") {
                    t.materials.push(m)
                }
            }
            for o in std::iter::successors(Some(id), |i| p.item(*i).ok()?.link("parent")) {
                add(o)
            }
        }
        for l in p
            .layers_in(f.stage)
            .filter(|l| l.content == Content::Scene3D && p.layer_opacity(f, l).unwrap_or(0) > 0)
        {
            add(l.uid())
        }
        add(f.stage);
        t.lights = p
            .items(Kind::Light)
            .filter(|i| {
                visible
                    && i.stage == Some(f.stage)
                    && f.values
                        .get(&i.id.at("visible"))
                        .is_none_or(|v| v.value != Value::Bool(false))
            })
            .map(|i| i.id)
            .collect();
        t
    }
}
pub(super) fn feature(i: &Input, steps: &mut Vec<Step>) -> Result<()> {
    if i.layer.is_none() && active(i.project, i.frame, i.frame.stage) {
        steps.push(Step {
            name: "finish",
            key: [
                i.frame.render_stamp().to_le_bytes(),
                i.frame.time.seconds().to_le_bytes(),
            ]
            .concat(),
            pass: Pass::Effect(|i, g, src, dst| {
                let out = process(i, g, src.clone(), g.stride, i.frame.stage, None)?;
                g.encoder.copy_buffer_to_buffer(&out, 0, dst, 0, dst.size());
                Ok(())
            }),
        })
    }
    Ok(())
}
fn scratch(g: &Gpu, size: u64) -> Buffer {
    g.device.create_buffer(&BufferDescriptor {
        label: None,
        size,
        usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}
fn copy(b: &Buffer, stride: u32) -> TexelCopyBufferInfo<'_> {
    TexelCopyBufferInfo {
        buffer: b,
        layout: TexelCopyBufferLayout {
            bytes_per_row: Some(stride * 4),
            ..Default::default()
        },
    }
}
fn read(g: &mut Gpu, t: &Texture, stride: u32) -> Buffer {
    let b = scratch(g, u64::from(stride) * 4 * u64::from(t.height()));
    g.encoder
        .copy_texture_to_buffer(t.as_image_copy(), copy(&b, stride), t.size());
    b
}
pub(super) fn layer(i: &Input, g: &mut Gpu, src: &Texture, dst: &Texture, id: Id) -> Result<()> {
    let stride = src.width().next_multiple_of(64);
    let b = read(g, src, stride);
    let out = process(i, g, b, stride, id, None)?;
    g.encoder
        .copy_buffer_to_texture(copy(&out, stride), dst.as_image_copy(), dst.size());
    Ok(())
}
pub(super) fn objects(
    i: &Input,
    g: &mut Gpu,
    src: &Texture,
    dst: &Texture,
    masks: Vec<(Id, Texture)>,
) -> Result<()> {
    let stride = src.width().next_multiple_of(64);
    let mut b = read(g, src, stride);
    for (id, t) in masks {
        let mask = read(g, &t, stride);
        b = process(i, g, b, stride, id, Some(&mask))?
    }
    g.encoder
        .copy_buffer_to_texture(copy(&b, stride), dst.as_image_copy(), dst.size());
    Ok(())
}
fn process(
    i: &Input,
    g: &mut Gpu,
    src: Buffer,
    stride: u32,
    id: Id,
    mask: Option<&Buffer>,
) -> Result<Buffer> {
    process_region(i, g, src, stride, id, mask, None)
}
fn process_region(
    i: &Input,
    g: &mut Gpu,
    mut src: Buffer,
    stride: u32,
    id: Id,
    mask: Option<&Buffer>,
    window: Option<Window<'_>>,
) -> Result<Buffer> {
    struct Pipeline(ComputePipeline);
    let pipe = g
        .store(|g| {
            Pipeline(
                g.device
                    .create_compute_pipeline(&ComputePipelineDescriptor {
                        label: Some("画面効果"),
                        layout: None,
                        module: &g.device.create_shader_module(include_wgsl!("effects.wgsl")),
                        entry_point: Some("main"),
                        compilation_options: Default::default(),
                        cache: None,
                    }),
            )
        })
        .0
        .clone();
    let (w, h) = i.project.size();
    let list = settings(i.project, i.frame, id);
    let local = list.iter().all(|s| (26..=28).contains(&s.1));
    let mut halo = list.len() as u32 * 9;
    for (current, k, a) in list {
        halo -= 9;
        if k >= PAINT {
            if id.0 != Kind::Object {
                let dst = scratch(g, src.size());
                crate::hand::apply(i, g, current, a, &src, &dst, stride)?;
                src = dst;
            }
            continue;
        }
        if window.is_none() && (26..=28).contains(&k) {
            continue;
        }
        let item = i.project.item(current).map_err(Error::other)?;
        let grade = if k == ADJUST {
            adjustments(i.frame, item)
        } else {
            [0.; 5]
        };
        let mut history = Vec::new();
        if k == 8 {
            let draft = i.draft;
            let fps = i.project.fps.map_or(30., Time::seconds);
            let mut project = i.project.clone();
            let mut ops = Vec::new();
            // 過去の絵も残像の直前まで。後段の色変換は合成後に一度だけかける。
            let later = stack(&project, id)
                .into_iter()
                .skip_while(|e| e.id != current)
                .map(|e| e.id)
                .collect::<std::collections::BTreeSet<_>>();
            for e in project.items(Kind::EffectUse).filter(|e| {
                let owner = e.link("object").or(e.link("layer")).or(e.stage);
                e.stage == Some(i.frame.stage)
                    && (kind(&project, e) == Some(8)
                        || later.contains(&e.id)
                        || (id.0 != Kind::Stage && owner == Some(i.frame.stage))
                        || (id.0 == Kind::Object && owner.is_some_and(|o| o.0 == Kind::Layer)))
            }) {
                ops.push(theo_core::Op::Set(e.id.at("enabled"), Value::Bool(false)));
            }
            if id.0 != Kind::Stage {
                project.white = false;
                for l in project
                    .layers_in(i.frame.stage)
                    .filter(|l| Some(l.uid()) != i.layer.map(|l| l.uid()))
                {
                    ops.push(theo_core::Op::Set(
                        l.uid().at("visible"),
                        Value::Bool(false),
                    ));
                }
            }
            if id.0 == Kind::Object {
                ops.push(theo_core::Op::Set(
                    i.frame.stage.at("clearSky"),
                    Value::Bool(true),
                ));
                for o in project
                    .items(Kind::Object)
                    .filter(|o| o.stage == Some(i.frame.stage))
                {
                    let contains = |a, b| {
                        std::iter::successors(Some(a), |x| project.item(*x).ok()?.link("parent"))
                            .any(|x| x == b)
                    };
                    if !contains(o.id, id) && !contains(id, o.id) {
                        ops.push(theo_core::Op::Set(o.id.at("visible"), Value::Bool(false)))
                    }
                }
            }
            let mut e = theo_core::Editor::new(project);
            e.manual(ops).map_err(Error::other)?;
            struct History(Renderer);
            let r = g.store(|g| History(Renderer::init(g.device.clone(), g.queue.clone())));
            for n in [16., 12., 8., 4.] {
                let time = i.frame.time.seconds() - n / fps;
                if time >= 0. {
                    let old =
                        r.0.compose(e.project(), i.frame.stage, time.into(), false, draft, None)?;
                    history.push((old, a * 0.35 * (1. - n as f32 / 21.)));
                }
            }
        }
        let wide = spread(i.frame, item, k);
        // 広がる効果は、集めた色を横、縦の順にぼかしてから、最後に一度だけ重ねる。
        let mut runs: Vec<(u32, f32)> = match k {
            8 => history.iter().map(|h| (8, h.1)).collect(),
            _ => vec![(k as u32, a)],
        };
        if spreads(k) {
            runs.splice(0..0, [(if k == 21 { 40 } else { 41 }, a), (42, a)]);
        }
        let mut gathered: Option<Buffer> = None;
        for (n, (kind, amount)) in runs.into_iter().enumerate() {
            let input = gathered.as_ref().filter(|_| kind == 42).unwrap_or(&src);
            let shape = mask.unwrap_or(&src);
            let aux = match (&gathered, history.get(n)) {
                (Some(done), _) if mask.is_none() || window.is_some() => done,
                (_, Some((old, _))) => old,
                _ => shape,
            };
            let aperture = match (&window, &gathered) {
                (Some(region), _) => region.mask,
                (None, Some(done)) => done,
                _ => &src,
            };
            let dst = scratch(g, src.size());
            let mut bounds = [0, 0, w, h];
            if let Some(region) = &window
                && local
                && let Some(old) = region.previous
            {
                // 中間の絵は次の効果が読む縁まで作り、最後の絵だけ前回の外側を保つ。
                if current == region.last {
                    g.encoder.copy_buffer_to_buffer(old, 0, &dst, 0, dst.size());
                    bounds = region.bounds;
                } else {
                    let [x, y, r, b] = region.bounds;
                    bounds = [
                        x.saturating_sub(halo),
                        y.saturating_sub(halo),
                        (r + halo).min(w),
                        (b + halo).min(h),
                    ];
                }
            }
            let data = [
                w,
                h,
                stride,
                kind,
                amount.to_bits(),
                (i.frame.time.seconds() as f32).to_bits(),
                if window.is_some() {
                    2
                } else {
                    mask.is_some() as u32
                },
                wide.to_bits(),
                bounds[0],
                bounds[1],
                bounds[2],
                bounds[3],
                grade[0].to_bits(),
                grade[1].to_bits(),
                grade[2].to_bits(),
                grade[3].to_bits(),
                grade[4].to_bits(),
                0,
                0,
                0,
            ];
            let params = g.device.create_buffer_init(&util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(&data),
                usage: BufferUsages::UNIFORM,
            });
            let entries = [&params, input, &dst, aux, aperture];
            let group = g.device.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &pipe.get_bind_group_layout(0),
                entries: &std::array::from_fn::<_, 5, _>(|n| BindGroupEntry {
                    binding: n as u32,
                    resource: entries[n].as_entire_binding(),
                }),
            });
            {
                let mut pass = g.encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&pipe);
                pass.set_bind_group(0, &group, &[]);
                pass.dispatch_workgroups(
                    (bounds[2] - bounds[0]).div_ceil(8),
                    (bounds[3] - bounds[1]).div_ceil(8),
                    1,
                );
            }
            if kind >= 40 {
                gathered = Some(dst);
            } else {
                src = dst;
            }
        }
    }
    Ok(src)
}

#[test]
fn blur_spreads_alpha_without_darkening_white() {
    use theo_core::{Editor, FIRST, Op};

    fn stripe(input: &Input, steps: &mut Vec<Step>) -> Result<()> {
        if input.layer.is_some() {
            steps.push(Step {
                name: "stripe",
                key: vec![],
                pass: Pass::Draw(|_, g, target| {
                    let mut pixels = [0u8; 36];
                    pixels[16..20].fill(255);
                    g.queue.write_texture(
                        target.as_image_copy(),
                        &pixels,
                        TexelCopyBufferLayout::default(),
                        target.size(),
                    );
                    Ok(())
                }),
            });
        }
        Ok(())
    }

    let mut p = Project::new("白い線".into(), 9, 1).unwrap();
    p.white = false;
    let def = p.next_id(Kind::Effect);
    let usage = p.next_id(Kind::EffectUse);
    let mut editor = Editor::new(p);
    editor
        .manual(vec![
            Op::Create(Item::new(def, None).with("type", Value::Text("ぼかし".into()))),
            Op::Create(Item::new(usage, Some(FIRST)).with("effect", Value::Ref(Some(def)))),
        ])
        .unwrap();
    let mut renderer = Renderer::new().unwrap();
    renderer.register(stripe);
    let pixels = renderer.frame(editor.project(), 0.).unwrap();
    for x in 2..=6 {
        assert_eq!(&pixels[x * 4..x * 4 + 3], &[255; 3]);
        assert!((1..255).contains(&pixels[x * 4 + 3]));
    }
}

#[test]
fn bloom_keeps_the_color_of_the_light() {
    use theo_core::{Editor, FIRST, Op};
    let mut e = Editor::new(Project::new("月".into(), 64, 64).unwrap());
    e.workspace().brush.color = [255, 241, 200];
    e.workspace().brush.diameter = 40.;
    e.begin([32., 32.]).unwrap();
    e.finish(false);
    let def = e.project().next_id(Kind::Effect);
    let usage = e.project().next_id(Kind::EffectUse);
    e.manual(vec![
        Op::Create(Item::new(def, None).with("type", Value::Text(NAMES[21].into()))),
        Op::Create(Item::new(usage, Some(FIRST)).with("effect", Value::Ref(Some(def)))),
    ])
    .unwrap();
    let renderer = Renderer::new().unwrap();
    let mut far = vec![];
    for spread in [4., 30.] {
        e.manual(vec![Op::Set(usage.at("spread"), Value::Number(spread))])
            .unwrap();
        let pixels = renderer.frame(e.project(), 0.).unwrap();
        let at = |x: usize| &pixels[(32 * 64 + x) * 4..][..4];
        assert_eq!(at(32)[..3], [255, 241, 200]);
        far.push(at(60)[3]);
    }
    // 広げると、離れた所まで光が届く。
    assert_eq!(far[0], 0);
    assert!(far[1] > 20);
}

#[test]
fn painted_window_changes_only_covered_background_and_undo_restores_ink() {
    use theo_core::{Edit, Editor, FIRST, Op};
    let mut p = Project::new("窓".into(), 192, 64).unwrap();
    p.white = true;
    let mut e = Editor::new(p);
    let renderer = Renderer::new().unwrap();
    let background = renderer.frame(e.project(), 0.).unwrap();
    e.edit(Edit::Add("窓".into())).unwrap();
    e.workspace().brush.color = [255, 0, 0];
    e.begin([64., 32.]).unwrap();
    e.line([90., 32.]).unwrap();
    e.finish(false);
    let ink = renderer.frame(e.project(), 0.).unwrap();
    let layer = e.project().layers()[1].uid();
    let def = e.project().next_id(Kind::Effect);
    let usage = e.project().next_id(Kind::EffectUse);
    e.manual(vec![
        Op::Create(Item::new(def, None).with("type", Value::Text(NAMES[28].into()))),
        Op::Create(
            Item::new(usage, Some(FIRST))
                .with("effect", Value::Ref(Some(def)))
                .with("layer", Value::Ref(Some(layer))),
        ),
    ])
    .unwrap();
    let window = renderer.frame(e.project(), 0.).unwrap();
    let center = (32 * 192 + 75) * 4;
    assert_ne!(window[center..center + 4], background[center..center + 4]);
    assert_ne!(window[center..center + 4], ink[center..center + 4]);
    for (n, px) in window.as_chunks::<4>().0.iter().enumerate() {
        if e.project().layers()[1].pixel(n as u32 % 192, n as u32 / 192)[3] == 0 {
            assert_eq!(px, &background[n * 4..n * 4 + 4]);
        }
    }
    e.begin([5., 5.]).unwrap();
    e.finish(false);
    let updated = renderer.frame(e.project(), 0.).unwrap();
    renderer.release_images();
    assert!(updated == renderer.frame(e.project(), 0.).unwrap());
    e.undo();
    e.undo();
    assert!(ink == renderer.frame(e.project(), 0.).unwrap());
}

#[test]
fn keyed_hue_and_calculated_brightness_preserve_transparency_and_clip_at_white_and_black() {
    use Value::{Address, Choice, Number, Ref, Text};
    use theo_core::{Editor, FIRST, Key, Op};
    let mut p = Project::new("赤い線".into(), 64, 32).unwrap();
    p.white = false;
    let mut e = Editor::new(p);
    e.workspace().brush.color = [255, 0, 0];
    e.begin([16., 16.]).unwrap();
    e.line([48., 16.]).unwrap();
    e.finish(false);
    let p = e.project();
    let effect = p.next_id(Kind::Effect);
    let usage = p.next_id(Kind::EffectUse);
    let node = p.next_id(Kind::Node);
    let wire = p.next_id(Kind::Wire);
    let renderer = Renderer::new().unwrap();
    let original = renderer.frame(p, 0.).unwrap();
    let index = original
        .as_chunks::<4>()
        .0
        .iter()
        .position(|c| c[3] > 128 && c[0] > 250)
        .unwrap()
        * 4;
    e.manual(vec![
        Op::Create(Item::new(effect, None).with("type", Text(NAMES[ADJUST].into()))),
        Op::Create(Item::new(usage, Some(FIRST)).with("effect", Ref(Some(effect)))),
        Op::PutKey(Key::new(0, usage.at("hue"), 0.0.into(), Number(0.))),
        Op::PutKey(Key::new(0, usage.at("hue"), 1.0.into(), Number(120.))),
        Op::Create(
            Item::new(node, Some(FIRST))
                .with("op", Choice("constant".into()))
                .with("input", Number(0.)),
        ),
        Op::Create(
            Item::new(wire, Some(FIRST))
                .with("from", Address(node.at("out")))
                .with("to", Address(usage.at("brightness"))),
        ),
    ])
    .unwrap();
    assert!(renderer.frame(e.project(), 0.).unwrap() == original);
    let green = renderer.frame(e.project(), 1.).unwrap();
    assert_eq!(&green[index..index + 3], &[0, 255, 0]);
    // コントラストを最低にして中間の灰色にそろえ、青みを足す。
    e.manual(vec![
        Op::Set(usage.at("contrast"), Number(-100.)),
        Op::Set(usage.at("temperature"), Number(-50.)),
    ])
    .unwrap();
    let cool = renderer.frame(e.project(), 1.).unwrap();
    assert!(cool[index] < 100 && (127..=128).contains(&cool[index + 1]) && cool[index + 2] > 155);
    e.undo();
    for (amount, edge) in [(100., 255), (-100., 0)] {
        e.manual(vec![Op::Set(node.at("input"), Number(amount))])
            .unwrap();
        let pixels = renderer.frame(e.project(), 1.).unwrap();
        assert_eq!(&pixels[index..index + 3], &[edge; 3]);
        for (a, b) in original
            .as_chunks::<4>()
            .0
            .iter()
            .zip(pixels.as_chunks::<4>().0)
        {
            assert_eq!(a[3], b[3]);
            if a[3] == 0 {
                assert_eq!(a, b);
            }
        }
    }
}
