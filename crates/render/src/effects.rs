use crate::*;
use theo_core::{Frame, Item, Kind, Value};

pub const NAMES: [&str; 26] = [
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
];
pub fn kind(p: &Project, i: &Item) -> Option<usize> {
    let def = p.item(i.link("effect")?).ok()?;
    let Value::Text(t) = def.values.get("type")? else {
        return None;
    };
    NAMES.iter().position(|n| *n == t).filter(|n| *n > 0)
}
pub fn stack(p: &Project, owner: Id) -> Vec<&Item> {
    let mut v = p
        .items(Kind::EffectUse)
        .filter(|i| i.link("object").or(i.link("layer")).or(i.stage) == Some(owner))
        .collect::<Vec<_>>();
    v.sort_by_key(|i| (i.order, i.id));
    v
}
fn settings(p: &Project, f: &Frame, owner: Id) -> Vec<(Id, usize, f32)> {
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
            Some((i.id, kind(p, i)?, a as f32))
        })
        .collect()
}
pub(crate) fn active(p: &Project, f: &Frame, owner: Id) -> bool {
    !settings(p, f, owner).is_empty()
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
    mut src: Buffer,
    stride: u32,
    id: Id,
    mask: Option<&Buffer>,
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
    for (current, k, a) in settings(i.project, i.frame, id) {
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
        let passes = if k == 8 { history.len() } else { 1 };
        for n in 0..passes {
            let (aux, amount) = history
                .get(n)
                .map_or((mask.unwrap_or(&src), a), |(b, v)| (b, *v));
            let dst = scratch(g, src.size());
            let data = [
                w,
                h,
                stride,
                k as u32,
                amount.to_bits(),
                (i.frame.time.seconds() as f32).to_bits(),
                mask.is_some() as u32,
                0,
            ];
            let params = g.device.create_buffer_init(&util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(&data),
                usage: BufferUsages::UNIFORM,
            });
            let entries = [&params, &src, &dst, aux];
            let group = g.device.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &pipe.get_bind_group_layout(0),
                entries: &std::array::from_fn::<_, 4, _>(|n| BindGroupEntry {
                    binding: n as u32,
                    resource: entries[n].as_entire_binding(),
                }),
            });
            {
                let mut pass = g.encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&pipe);
                pass.set_bind_group(0, &group, &[]);
                pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
            }
            src = dst;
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
