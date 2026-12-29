use super::*;
use std::io::Error;
use wgpu::{util::DeviceExt, *};
const COLOR: TextureFormat = TextureFormat::Rgba8UnormSrgb;
const DEPTH: TextureFormat = TextureFormat::Depth32Float;

use super::lighting::MAP;
type Picture = Option<Arc<image::RgbaImage>>;
#[derive(Default)]
struct Cache {
    meshes: Vec<(Arc<Vec<Vertex>>, Buffer)>,
    images: Vec<(Picture, usize, TextureView)>,
    instances: Vec<Instances>,
    #[cfg(test)]
    counts: (usize, usize),
    #[cfg(test)]
    separate: bool,
    targets: Option<((u32, u32, u32), [Texture; 3])>,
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
mod instances;
use instances::Instances;

pub struct Painter {
    translate: std::sync::OnceLock<ComputePipeline>,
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
}
impl Painter {
    #[cfg(test)]
    pub(super) fn separate_copies(&self) {
        self.cache.lock().unwrap().separate = true;
    }
    #[cfg(test)]
    pub(super) fn copy_counts(&self) -> (usize, usize) {
        self.cache.lock().unwrap().counts
    }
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
            entry(
                1,
                BindingType::Texture {
                    sample_type: TextureSampleType::Depth,
                    view_dimension: TextureViewDimension::D2Array,
                    multisampled: false,
                },
            ),
            entry(3, tex(TextureSampleType::Float { filterable: true })),
            entry(4, tex(TextureSampleType::Float { filterable: true })),
            entry(5, tex(TextureSampleType::Float { filterable: true })),
            entry(6, tex(TextureSampleType::Float { filterable: true })),
            entry(7, BindingType::Sampler(SamplerBindingType::Filtering)),
            entry(8, BindingType::Sampler(SamplerBindingType::Comparison)),
            entry(2, tex(TextureSampleType::Float { filterable: true })),
        ];
        let layout = |entries: &[BindGroupLayoutEntry]| {
            d.create_bind_group_layout(&BindGroupLayoutDescriptor {
                label: None,
                entries,
            })
        };
        let base = layout(&entries[..1]);
        let full = layout(&entries);
        let buffers = [
            VertexBufferLayout {
                array_stride: 32,
                step_mode: VertexStepMode::Vertex,
                attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2],
            },
            VertexBufferLayout {
                array_stride: instances::STRIDE,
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
        Self {
            translate: Default::default(),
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
        let d = &self.d;
        let q = &self.q;
        let max = d.limits().max_texture_dimension_2d;
        if w == 0 || h == 0 || w.max(h) > max {
            return Err(Error::other("画像の寸法を確認してください"));
        }
        let view = |t: Texture| t.create_view(&Default::default());
        let rt = TextureUsages::RENDER_ATTACHMENT;
        let sampled = TextureUsages::TEXTURE_BINDING;
        let output = self.texture(w, h, COLOR, 1, rt | sampled | TextureUsages::COPY_SRC);
        let resolve = output.create_view(&Default::default());

        let (data, maps) = s.lighting()?;
        let layers = maps.len().max(1) as u32;
        let mut cache = self.cache.lock().unwrap();
        #[cfg(test)]
        {
            cache.counts = (0, 0);
        }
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
            entries: std::slice::from_ref(&first),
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
        if !order.first().is_some_and(|first| {
            !first.0.transparent()
                && order
                    .iter()
                    .all(|entry| !entry.0.transparent() && key(entry) == key(first))
        }) {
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
        }
        let mut batches = vec![];
        let (limit, compute) = instances::limits(d);
        #[cfg(test)]
        let limit = if cache.separate { 1 } else { limit };
        // 直近の描画だけ。最大65536個、256組まで。
        let mut retained = 0;
        let mut enc = d.create_command_encoder(&Default::default());
        #[cfg(feature = "replay")]
        let stamp =
            crate::brush::scene_start().and_then(|_| crate::brush::Stamp::begin(d, &mut enc));
        let mut plain: Option<BindGroup> = None;
        for group in
            order.chunk_by(|a, b| key(a) == key(b) && a.0.transparent() == b.0.transparent())
        {
            let (p, mask) = group[0];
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
                    BindGroupEntry {
                        binding: 1,
                        resource: BindingResource::TextureView(&map),
                    },
                    BindGroupEntry {
                        binding: 7,
                        resource: BindingResource::Sampler(&self.sampler),
                    },
                    BindGroupEntry {
                        binding: 8,
                        resource: BindingResource::Sampler(&self.compare),
                    },
                ];
                for (i, v) in views.iter().enumerate() {
                    entries.push(BindGroupEntry {
                        binding: 2 + i as u32,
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
            for chunk in group.chunks(limit) {
                let idx = batches.len();
                let mut temporary;
                retained += chunk.len();
                let block = if retained <= 65536 && idx < 256 {
                    if idx == cache.instances.len() {
                        cache
                            .instances
                            .push(Instances::new(d, chunk.len(), compute));
                    }
                    let old = &mut cache.instances[idx];
                    if old.rows.len() != chunk.len() {
                        *old = Instances::new(d, chunk.len(), compute);
                    }
                    old
                } else {
                    cache.instances.truncate(idx);
                    temporary = Instances::new(d, chunk.len(), compute);
                    &mut temporary
                };
                let _written = block.update(self, &mut enc, chunk);

                batches.push((
                    verts.clone(),
                    block.buffer.clone(),
                    bind.clone(),
                    p.mesh.len() as u32,
                    chunk.len() as u32,
                    p.transparent(),
                    mask,
                ));
                #[cfg(test)]
                {
                    cache.counts.1 += _written;
                }
            }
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
        let colors = [Some(RenderPassColorAttachment {
            view: &ms,
            depth_slice: None,
            resolve_target: Some(&resolve),
            ops: Operations {
                load: LoadOp::Clear(Color::TRANSPARENT),
                store: StoreOp::Discard,
            },
        })];
        for layer in 0..=maps.len() {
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
                    entries: &[BindGroupEntry {
                        binding: 0,
                        resource: b.as_entire_binding(),
                    }],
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
                #[cfg(test)]
                {
                    cache.counts.0 += 1;
                }
            }
        }
        #[cfg(feature = "replay")]
        if let Some(t) = &stamp {
            t.end(d, &mut enc);
        }
        q.submit([enc.finish()]);
        for block in &mut cache.instances {
            block.pending = false;
        }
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
        let row = (w * 4).next_multiple_of(256);
        let size = row as u64 * h as u64;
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
            t.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &read,
                layout: TexelCopyBufferLayout {
                    bytes_per_row: Some(row),
                    ..Default::default()
                },
            },
            t.size(),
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
        let mut pixels = Vec::with_capacity(w as usize * h as usize * 4);
        for line in bytes.chunks_exact(row as usize) {
            pixels.extend_from_slice(&line[..w as usize * 4])
        }
        if s.clear_sky {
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
}
