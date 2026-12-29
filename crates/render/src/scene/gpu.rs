use super::*;
use std::io::Error;
use wgpu::{util::DeviceExt, *};
const COLOR: TextureFormat = TextureFormat::Rgba8UnormSrgb;
const DEPTH: TextureFormat = TextureFormat::Depth32Float;

use super::lighting::MAP;
type Picture = Option<Arc<image::RgbaImage>>;
type SkyTexture = (Option<Arc<image::Rgb32FImage>>, TextureView);
#[derive(Default)]
struct Cache {
    sky: Option<SkyTexture>,
    meshes: Vec<(Arc<Vec<Vertex>>, Buffer)>,
    images: Vec<(Picture, usize, TextureView)>,
    instances: Vec<(Vec<f32>, Buffer)>,
    targets: Option<((u32, u32, u32), [Texture; 3])>,
}
// Rgba32Float の読み出しだけを使い、補間はシェーダーで行う。
fn sky_texture(d: &Device, q: &Queue, sky: Option<&image::Rgb32FImage>) -> TextureView {
    let (width, height) = sky.map_or((1, 1), |p| p.dimensions());
    let levels = width.max(height).ilog2() + 1;
    let t = d.create_texture(&TextureDescriptor {
        label: None,
        size: Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba32Float,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let mut pixels: Vec<[f32; 4]> = sky.map_or_else(
        || vec![[0.; 4]],
        |p| p.pixels().map(|p| [p[0], p[1], p[2], 1.]).collect(),
    );
    let (mut w, mut h) = (width, height);
    for level in 0..levels {
        q.write_texture(
            TexelCopyTextureInfo {
                mip_level: level,
                ..t.as_image_copy()
            },
            bytemuck::cast_slice(&pixels),
            TexelCopyBufferLayout {
                bytes_per_row: Some(w * 16),
                ..Default::default()
            },
            Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        if level + 1 == levels {
            break;
        }
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        // 奇数幅でも右端と下端の光を残す。読み終えた所に次の段を書く。
        for y in 0..nh {
            for x in 0..nw {
                let mut sum = Vec4::ZERO;
                for j in y * h / nh..(y + 1) * h / nh {
                    for i in x * w / nw..(x + 1) * w / nw {
                        sum += Vec4::from_array(pixels[(j * w + i) as usize]);
                    }
                }
                pixels[(y * nw + x) as usize] = (sum / sum.w).to_array();
            }
        }
        pixels.truncate((nw * nh) as usize);
        (w, h) = (nw, nh);
    }
    t.create_view(&Default::default())
}
fn upload(d: &Device, q: &Queue, pic: &Picture, slot: usize) -> TextureView {
    let fallback = image::RgbaImage::from_pixel(
        1,
        1,
        image::Rgba(if slot == 1 {
            [128, 128, 255, 255]
        } else {
            [255; 4]
        }),
    );
    let im = pic.as_deref().unwrap_or(&fallback);
    let (width, height) = im.dimensions();
    let levels = width.max(height).ilog2() + 1;
    let srgb = matches!(slot, 0 | 3);
    let t = d.create_texture(&TextureDescriptor {
        label: None,
        size: Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: if srgb {
            COLOR
        } else {
            TextureFormat::Rgba8Unorm
        },
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let mut mip = im.clone();
    for level in 0..levels {
        let (w, h) = mip.dimensions();
        q.write_texture(
            TexelCopyTextureInfo {
                mip_level: level,
                ..t.as_image_copy()
            },
            mip.as_raw(),
            TexelCopyBufferLayout {
                bytes_per_row: Some(w * 4),
                ..Default::default()
            },
            Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        if level + 1 < levels {
            let mut src = image::DynamicImage::ImageRgba8(mip).into_rgba32f();
            if srgb {
                for p in src.pixels_mut() {
                    for c in &mut p.0[..3] {
                        *c = c.powf(2.2)
                    }
                }
            }
            let mut small = image::imageops::resize(
                &src,
                (w / 2).max(1),
                (h / 2).max(1),
                image::imageops::FilterType::Triangle,
            );
            if srgb {
                for p in small.pixels_mut() {
                    for c in &mut p.0[..3] {
                        *c = c.powf(1. / 2.2)
                    }
                }
            }
            mip = image::DynamicImage::ImageRgba32F(small).into_rgba8();
        }
    }
    t.create_view(&Default::default())
}

macro_rules! shader {
    ($d:expr,$name:literal) => {{
        #[cfg(windows)]
        // 検証済みの固定バイナリだけを、下記の入出力配置で使う。
        let module = unsafe {
            $d.create_shader_module_passthrough(ShaderModuleDescriptorPassthrough {
                dxil: Some(
                    include_bytes!(concat!("../../shaders/scene/", $name, ".dxil"))
                        .as_slice()
                        .into(),
                ),
                entry_points: vec![PassthroughShaderEntryPoint {
                    name: $name.into(),
                    workgroup_size: (1, 1, 1),
                }]
                .into(),
                ..Default::default()
            })
        };
        #[cfg(not(windows))]
        let module = $d.create_shader_module(ShaderModuleDescriptor {
            label: Some($name),
            source: util::make_spirv(include_bytes!(concat!(
                "../../shaders/scene/",
                $name,
                ".spv"
            ))),
        });
        module
    }};
}
pub struct Painter {
    cpu: bool,
    cache: std::sync::Mutex<Cache>,
    compare: Sampler,
    sampler: Sampler,
    d: Device,
    q: Queue,
    base: BindGroupLayout,
    full: BindGroupLayout,
    shadow: RenderPipeline,
    sky: RenderPipeline,
    solid: RenderPipeline,
    blend: RenderPipeline,
    paint: RenderPipeline,
}
impl Painter {
    pub fn new(renderer: &crate::Renderer) -> Self {
        Self::prepare(&renderer.device, &renderer.queue)
    }
    pub(super) fn prepare(d: &Device, q: &Queue) -> Self {
        let entry = |binding, ty| BindGroupLayoutEntry {
            binding,
            ty,
            visibility: if binding == 0 {
                ShaderStages::VERTEX_FRAGMENT
            } else {
                ShaderStages::FRAGMENT
            },
            count: None,
        };
        let tex = |sample_type| BindingType::Texture {
            sample_type,
            view_dimension: TextureViewDimension::D2,
            multisampled: false,
        };
        let entries = [
            entry(
                0,
                BindingType::Buffer {
                    ty: BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
            entry(1, tex(TextureSampleType::Float { filterable: false })),
            entry(
                2,
                BindingType::Texture {
                    sample_type: TextureSampleType::Depth,
                    view_dimension: TextureViewDimension::D2Array,
                    multisampled: false,
                },
            ),
            entry(4, tex(TextureSampleType::Float { filterable: true })),
            entry(5, tex(TextureSampleType::Float { filterable: true })),
            entry(6, tex(TextureSampleType::Float { filterable: true })),
            entry(7, tex(TextureSampleType::Float { filterable: true })),
            entry(8, BindingType::Sampler(SamplerBindingType::Filtering)),
            entry(9, BindingType::Sampler(SamplerBindingType::Comparison)),
            entry(3, tex(TextureSampleType::Float { filterable: true })),
        ];
        let layout = |entries: &[BindGroupLayoutEntry]| {
            d.create_bind_group_layout(&BindGroupLayoutDescriptor {
                label: None,
                entries,
            })
        };
        let base = layout(&entries[..2]);
        let full = layout(&entries);
        let buffers = [
            VertexBufferLayout {
                array_stride: 32,
                step_mode: VertexStepMode::Vertex,
                attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2],
            },
            VertexBufferLayout {
                array_stride: 176,
                step_mode: VertexStepMode::Instance,
                attributes: &vertex_attr_array![3=>Float32x4,4=>Float32x4,5=>Float32x4,6=>Float32x4,7=>Float32x4,8=>Float32x4,9=>Float32x4,10=>Float32x4,11=>Float32x4,12=>Float32x4,13=>Float32x4],
            },
        ];
        let buffers = buffers.map(Some);
        let vs = shader!(d, "vs");
        let ps = shader!(d, "ps");
        let pipeline = |vertex: &ShaderModule,
                        name: &str,
                        frag: Option<(&ShaderModule, &str)>,
                        alpha: bool| {
            let sky = name == "sky";
            let shadow = frag.is_none();
            let targets = [Some(ColorTargetState {
                format: COLOR,
                blend: alpha.then_some(BlendState::ALPHA_BLENDING),
                write_mask: ColorWrites::ALL,
            })];
            d.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(name),
                layout: Some(&d.create_pipeline_layout(&PipelineLayoutDescriptor {
                    bind_group_layouts: &[Some(if sky || shadow { &base } else { &full })],
                    ..Default::default()
                })),
                vertex: VertexState {
                    module: vertex,
                    entry_point: Some(name),
                    buffers: if sky { &[] } else { &buffers },
                    compilation_options: Default::default(),
                },
                fragment: frag.map(|(module, e)| FragmentState {
                    module,
                    entry_point: Some(e),
                    targets: &targets,
                    compilation_options: Default::default(),
                }),
                primitive: Default::default(),
                depth_stencil: Some(DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(!alpha && !sky),
                    depth_compare: Some(if sky {
                        CompareFunction::Always
                    } else {
                        CompareFunction::Less
                    }),
                    bias: if shadow {
                        DepthBiasState {
                            constant: 2,
                            slope_scale: 2.6,
                            clamp: 0.,
                        }
                    } else {
                        Default::default()
                    },
                    stencil: Default::default(),
                }),
                multisample: MultisampleState {
                    count: if shadow { 1 } else { 4 },
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            })
        };
        let module = d.create_shader_module(include_wgsl!("paint.wgsl"));
        let paint = d.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("paint"),
            layout: None,
            vertex: VertexState {
                module: &module,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(FragmentState {
                module: &module,
                entry_point: Some("fs"),
                targets: &[Some(COLOR.into())],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            paint,
            cache: Default::default(),
            sampler: d.create_sampler(&SamplerDescriptor {
                address_mode_u: AddressMode::Repeat,
                address_mode_v: AddressMode::Repeat,
                mag_filter: FilterMode::Linear,
                min_filter: FilterMode::Linear,
                mipmap_filter: MipmapFilterMode::Linear,
                anisotropy_clamp: 8,
                ..Default::default()
            }),
            compare: d.create_sampler(&SamplerDescriptor {
                compare: Some(CompareFunction::LessEqual),
                mag_filter: FilterMode::Linear,
                min_filter: FilterMode::Linear,
                ..Default::default()
            }),
            cpu: d.adapter_info().device_type == DeviceType::Cpu,
            d: d.clone(),
            q: q.clone(),
            shadow: pipeline(&shader!(d, "shadow"), "shadow", None, false),
            sky: pipeline(
                &shader!(d, "sky"),
                "sky",
                Some((&shader!(d, "background"), "background")),
                false,
            ),
            solid: pipeline(&vs, "vs", Some((&ps, "ps")), false),
            blend: pipeline(&vs, "vs", Some((&ps, "ps")), true),
            base,
            full,
        }
    }
    fn texture(
        &self,
        w: u32,
        h: u32,
        format: TextureFormat,
        sample_count: u32,
        usage: TextureUsages,
    ) -> Texture {
        self.d.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count,
            dimension: TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    }
    /// 画面の色に変換済みのテクスチャ。読み戻さずに利用できる。
    pub fn draw(&self, s: &Scene, w: u32, h: u32) -> Result<Texture> {
        self.draw_area(s, w, h, None)
    }
    /// 直前に描いた物と材質だけが違う絵を、範囲の中だけ描く。影は直前の物を使う。
    pub(super) fn redraw(&self, s: &Scene, w: u32, h: u32, area: [u32; 4]) -> Result<Texture> {
        self.draw_area(s, w, h, Some(area))
    }
    fn draw_area(&self, s: &Scene, w: u32, h: u32, area: Option<[u32; 4]>) -> Result<Texture> {
        let d = &self.d;
        let q = &self.q;
        let max = d.limits().max_texture_dimension_2d;
        if w == 0 || h == 0 || w.max(h) > max {
            return Err(Error::other("画像の寸法を確認してください"));
        }
        let view = |t: Texture| t.create_view(&Default::default());
        let rt = TextureUsages::RENDER_ATTACHMENT;
        let sampled = TextureUsages::TEXTURE_BINDING;
        let output = self.texture(
            w,
            h,
            COLOR,
            1,
            rt | sampled | TextureUsages::COPY_SRC | TextureUsages::COPY_DST,
        );
        let resolve = output.create_view(&Default::default());

        let (data, maps) = s.lighting()?;
        let layers = maps.len().max(1) as u32;
        let mut cache = self.cache.lock().unwrap();
        let sky = s.environment.as_ref().map(|env| env.pixels.clone());
        if sky
            .as_ref()
            .is_some_and(|p| p.width().max(p.height()) > max)
        {
            return Err(Error::other(
                "環境画像が大きすぎます。小さい画像を選んでください。",
            ));
        }
        if cache.sky.as_ref().is_none_or(|(old, _)| match (old, &sky) {
            (Some(a), Some(b)) => !Arc::ptr_eq(a, b),
            (None, None) => false,
            _ => true,
        }) {
            let view = sky_texture(d, q, sky.as_deref());
            cache.sky = Some((sky, view));
        }
        let sky_view = cache.sky.as_ref().unwrap().1.clone();
        let environment = BindGroupEntry {
            binding: 1,
            resource: BindingResource::TextureView(&sky_view),
        };
        let size = (w, h, layers);
        if cache.targets.as_ref().is_none_or(|t| t.0 != size) {
            let shadow = d.create_texture(&TextureDescriptor {
                label: None,
                size: Extent3d {
                    width: MAP,
                    height: MAP,
                    depth_or_array_layers: layers,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: DEPTH,
                usage: rt | sampled,
                view_formats: &[],
            });
            cache.targets = Some((
                size,
                [
                    self.texture(w, h, COLOR, 4, rt),
                    self.texture(w, h, DEPTH, 4, rt),
                    shadow,
                ],
            ));
        }
        let [ms, depth, shadow_tex] = cache.targets.as_ref().unwrap().1.clone();
        let ms = view(ms);
        let depth = view(depth);
        let map = shadow_tex.create_view(&TextureViewDescriptor {
            dimension: Some(TextureViewDimension::D2Array),
            ..Default::default()
        });

        let buffer = |contents: &[u8], usage| {
            d.create_buffer_init(&util::BufferInitDescriptor {
                label: None,
                contents,
                usage,
            })
        };
        let uniform = buffer(bytemuck::cast_slice(&data), BufferUsages::UNIFORM);
        let first = BindGroupEntry {
            binding: 0,
            resource: uniform.as_entire_binding(),
        };
        let base = d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &self.base,
            entries: &[first.clone(), environment.clone()],
        });
        // カメラと各光の可視性を別々に保持。画面外の物体も影を落とせる。
        let mut order: Vec<_> = s
            .parts
            .iter()
            .filter_map(|(_, p)| {
                let mut mask = 0u128;
                for (i, m) in maps.iter().enumerate() {
                    if (i == 0 || !p.transparent()) && p.visible(*m) {
                        mask |= 1 << i;
                    }
                }
                (mask != 0).then_some((p, mask))
            })
            .collect();
        let key = |(p, mask): &(&Part, u128)| {
            (
                Arc::as_ptr(&p.mesh),
                p.image.as_ref().map(Arc::as_ptr),
                p.maps.each_ref().map(|x| x.as_ref().map(Arc::as_ptr)),
                *mask,
            )
        };
        let z = |p: &Part| s.view.transform_point3(p.world.w_axis.truncate()).z;
        // 同じ深さの面は作品内での初出順を守る。アドレスは同じ形の判定だけに使う。
        let mut rank = HashMap::new();
        for (index, entry) in order.iter().enumerate() {
            rank.entry(key(entry)).or_insert(index);
        }
        order.sort_by(|a, b| {
            a.0.transparent().cmp(&b.0.transparent()).then_with(|| {
                if a.0.transparent() {
                    z(a.0).total_cmp(&z(b.0))
                } else {
                    rank[&key(a)].cmp(&rank[&key(b)])
                }
            })
        });
        let mut batches = vec![];
        let mut plain: Option<BindGroup> = None;
        for group in
            order.chunk_by(|a, b| key(a) == key(b) && a.0.transparent() == b.0.transparent())
        {
            let (p, mask) = group[0];
            let mut instances = Vec::new();
            for (part, _) in group {
                instances.extend(part.world.to_cols_array());
                instances.extend(&part.world.inverse().transpose().to_cols_array()[..12]);
                instances.extend(part.color.to_array());
                instances.extend(part.surface.to_array());
                instances.extend(part.uv.to_array());
                instances.extend(part.glow.extend(part.flat as u8 as f32).to_array());
            }

            let untextured = p.image.is_none() && p.maps.iter().all(Option::is_none);
            let bind = if let Some(b) = plain.as_ref().filter(|_| untextured) {
                b.clone()
            } else {
                let mut views = vec![];
                for (i, pic) in std::iter::once(&p.image).chain(&p.maps).enumerate() {
                    if pic
                        .as_ref()
                        .is_some_and(|im| im.width().max(im.height()) > max)
                    {
                        return Err(Error::other("材質の画像が大きすぎます"));
                    }
                    let slot = match i {
                        3 => 0,
                        4 => 2,
                        _ => i,
                    };
                    let v = if let Some((_, _, v)) =
                        cache.images.iter().find(|(a, k, _)| *k == slot && a == pic)
                    {
                        v.clone()
                    } else {
                        let v = upload(d, q, pic, slot);
                        cache.images.push((pic.clone(), slot, v.clone()));
                        v
                    };
                    views.push(v);
                }
                let mut entries = vec![
                    first.clone(),
                    environment.clone(),
                    BindGroupEntry {
                        binding: 2,
                        resource: BindingResource::TextureView(&map),
                    },
                    BindGroupEntry {
                        binding: 8,
                        resource: BindingResource::Sampler(&self.sampler),
                    },
                    BindGroupEntry {
                        binding: 9,
                        resource: BindingResource::Sampler(&self.compare),
                    },
                ];
                for (i, v) in views.iter().enumerate() {
                    entries.push(BindGroupEntry {
                        binding: 3 + i as u32,
                        resource: BindingResource::TextureView(v),
                    });
                }
                let bind = d.create_bind_group(&BindGroupDescriptor {
                    label: None,
                    layout: &self.full,
                    entries: &entries,
                });
                if untextured {
                    plain = Some(bind.clone());
                }
                bind
            };
            let verts = if let Some((_, v)) = cache
                .meshes
                .iter()
                .find(|(a, _)| Arc::ptr_eq(a, &p.mesh) || a == &p.mesh)
            {
                v.clone()
            } else {
                let v = buffer(
                    bytemuck::cast_slice(p.mesh.as_slice()),
                    BufferUsages::VERTEX,
                );
                cache.meshes.push((p.mesh.clone(), v.clone()));
                v
            };
            let idx = batches.len();
            if idx == cache.instances.len() || cache.instances[idx].0.len() != instances.len() {
                cache.instances.truncate(idx);
                let b = buffer(
                    bytemuck::cast_slice(&instances),
                    BufferUsages::VERTEX | BufferUsages::COPY_DST,
                );
                cache.instances.push((instances, b));
            } else {
                let (old, b) = &mut cache.instances[idx];
                // 1000個の複製が動くとき、一つずつ送ると命令が1000回になる。変わった範囲を一度に送る。
                let changed = |(a, c): (&[f32; 44], &[f32; 44])| a != c;
                let rows = instances.as_chunks::<44>().0;
                let before = old.as_chunks::<44>().0;
                if let Some(start) = before.iter().zip(rows).position(changed) {
                    let end = before.iter().zip(rows).rposition(changed).unwrap() + 1;
                    let slice = bytemuck::cast_slice(&rows[start..end]);
                    q.write_buffer(b, start as u64 * 176, slice);
                    *old = instances;
                }
            }
            batches.push((
                verts,
                cache.instances[idx].1.clone(),
                bind,
                p.mesh.len() as u32,
                group.len() as u32,
                p.transparent(),
                mask,
            ));
        }
        cache.instances.truncate(batches.len());
        cache
            .meshes
            .retain(|(_, b)| batches.iter().any(|batch| batch.0 == *b));
        cache.images.retain(|(pic, _, _)| {
            pic.is_none()
                || s.parts
                    .iter()
                    .any(|(_, p)| &p.image == pic || p.maps.contains(pic))
        });
        let mut enc = d.create_command_encoder(&Default::default());
        #[cfg(feature = "replay")]
        let stamp =
            crate::brush::scene_start().and_then(|_| crate::brush::Stamp::begin(d, &mut enc));
        let colors = [Some(RenderPassColorAttachment {
            view: &ms,
            depth_slice: None,
            resolve_target: Some(&resolve),
            ops: Operations {
                load: LoadOp::Clear(Color::TRANSPARENT),
                store: StoreOp::Discard,
            },
        })];
        let first_pass = if area.is_some() { maps.len() } else { 0 };
        for layer in first_pass..=maps.len() {
            let shadow = layer < maps.len();
            let target = if shadow {
                shadow_tex.create_view(&TextureViewDescriptor {
                    dimension: Some(TextureViewDimension::D2),
                    base_array_layer: layer as u32,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            } else {
                depth.clone()
            };
            let shadow_base = if shadow {
                let mut block = vec![0f32; data.len()];
                block[..16].copy_from_slice(&maps[layer].to_cols_array());
                let b = buffer(bytemuck::cast_slice(&block), BufferUsages::UNIFORM);
                Some(d.create_bind_group(&BindGroupDescriptor {
                    label: None,
                    layout: &self.base,
                    entries: &[
                        BindGroupEntry {
                            binding: 0,
                            resource: b.as_entire_binding(),
                        },
                        environment.clone(),
                    ],
                }))
            } else {
                None
            };
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                color_attachments: if shadow { &[] } else { &colors },
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &target,
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(1.),
                        store: StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, shadow_base.as_ref().unwrap_or(&base), &[]);
            if let Some([l, t, r, b]) = area {
                pass.set_scissor_rect(l, t, r - l, b - t);
            }
            if shadow {
                if !s.shadow || (layer == 0 && s.illustrated) {
                    continue;
                }
                pass.set_pipeline(&self.shadow)
            } else if !s.clear_sky {
                pass.set_pipeline(&self.sky);
                pass.draw(0..3, 0..1)
            }
            for (verts, instances, bind, count, n, alpha, visible) in &batches {
                if (shadow && *alpha) || *visible & (1u128 << if shadow { layer } else { 0 }) == 0 {
                    continue;
                }
                if !shadow {
                    pass.set_pipeline(if *alpha { &self.blend } else { &self.solid });
                    pass.set_bind_group(0, bind, &[]);
                }
                pass.set_vertex_buffer(0, verts.slice(..));
                pass.set_vertex_buffer(1, instances.slice(..));
                pass.draw(0..*count, 0..*n);
            }
        }
        #[cfg(feature = "replay")]
        if let Some(t) = &stamp {
            t.end(d, &mut enc);
        }
        q.submit([enc.finish()]);
        #[cfg(feature = "replay")]
        {
            if let Some(t) = &stamp {
                t.collect(q);
            }
            crate::brush::scene_draw(stamp);
        }
        Ok(output)
    }
    pub fn rgba(&self, s: &Scene, w: u32, h: u32) -> Result<Vec<u8>> {
        let _turn = crate::order::background(self.cpu);
        self.pixels(s, w, h)
    }
    pub fn try_rgba(&self, s: &Scene, w: u32, h: u32) -> Option<Result<Vec<u8>>> {
        let _turn = crate::order::screen(self.cpu)?;
        Some(self.pixels(s, w, h))
    }
    fn pixels(&self, s: &Scene, w: u32, h: u32) -> Result<Vec<u8>> {
        let t = self.draw(s, w, h)?;
        self.read(&t, s.clear_sky)
    }
    pub(super) fn read(&self, t: &Texture, clear_sky: bool) -> Result<Vec<u8>> {
        let mut pixels = self.read_area(t, [0, 0, t.size().width, t.size().height])?;
        if clear_sky {
            // 作業視点も完成画面と同じく、線形光の乗算済みの縁を戻す。
            for [red, green, blue, a] in pixels.as_chunks_mut::<4>().0 {
                if *a == 0 || *a == 255 {
                    continue;
                }
                for channel in [red, green, blue] {
                    let c = f32::from(*channel) / 255.;
                    let linear = if c <= 0.04045 {
                        c / 12.92
                    } else {
                        ((c + 0.055) / 1.055).powf(2.4)
                    };
                    let v = linear * 255. / f32::from(*a);
                    let srgb = if v <= 0.0031308 {
                        12.92 * v
                    } else {
                        1.055 * v.powf(1. / 2.4) - 0.055
                    };
                    *channel = (srgb * 255.).round() as u8;
                }
            }
        }
        Ok(pixels)
    }
    fn read_area(&self, t: &Texture, [l, top, r, b]: [u32; 4]) -> Result<Vec<u8>> {
        let (w, h) = (r - l, b - top);
        let row = (w * 4).next_multiple_of(256);
        let size = u64::from(row) * u64::from(h);
        if size > self.d.limits().max_buffer_size {
            return Err(Error::other("画像が大きすぎます"));
        }
        let read = self.d.create_buffer(&BufferDescriptor {
            label: None,
            size,
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = self.d.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            TexelCopyTextureInfo {
                origin: Origin3d { x: l, y: top, z: 0 },
                ..t.as_image_copy()
            },
            TexelCopyBufferInfo {
                buffer: &read,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    ..Default::default()
                },
            },
            Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.q.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        read.slice(..).map_async(MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.d
            .poll(PollType::wait_indefinitely())
            .map_err(Error::other)?;
        rx.recv().map_err(Error::other)?.map_err(Error::other)?;
        let bytes = read.slice(..).get_mapped_range().map_err(Error::other)?;
        Ok(bytes
            .chunks_exact(row as usize)
            .flat_map(|line| &line[..w as usize * 4])
            .copied()
            .collect())
    }
    /// 描いた範囲の色を、GPUの中で絵に重ねる。
    pub(super) fn paint(
        &self,
        output: &Texture,
        [l, t, r, b]: [u32; 4],
        ink: &[u8],
        lit: Option<&Texture>,
        settings: [f32; 8],
    ) {
        let d = &self.d;
        let (w, h) = (r - l, b - t);
        let extent = Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        let usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
        let before = self.texture(w, h, COLOR, 1, usage);
        let source = self.texture(w, h, TextureFormat::Rgba8Unorm, 1, usage);
        self.q.write_texture(
            source.as_image_copy(),
            ink,
            TexelCopyBufferLayout {
                bytes_per_row: Some(w * 4),
                ..Default::default()
            },
            extent,
        );
        let uniform = d.create_buffer_init(&util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&settings),
            usage: BufferUsages::UNIFORM,
        });
        let views =
            [&before, &source, lit.unwrap_or(&source)].map(|t| t.create_view(&Default::default()));
        let mut entries = vec![BindGroupEntry {
            binding: 0,
            resource: uniform.as_entire_binding(),
        }];
        entries.extend(views.iter().zip(1..).map(|(v, binding)| BindGroupEntry {
            binding,
            resource: BindingResource::TextureView(v),
        }));
        let bind = d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &self.paint.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut enc = d.create_command_encoder(&Default::default());
        enc.copy_texture_to_texture(
            TexelCopyTextureInfo {
                origin: Origin3d { x: l, y: t, z: 0 },
                ..output.as_image_copy()
            },
            before.as_image_copy(),
            extent,
        );
        {
            let view = output.create_view(&Default::default());
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Load,
                        store: StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.paint);
            pass.set_bind_group(0, &bind, &[]);
            pass.set_scissor_rect(l, t, w, h);
            pass.draw(0..3, 0..1);
        }
        self.q.submit([enc.finish()]);
    }
}
