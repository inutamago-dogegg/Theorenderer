use super::*;
use std::io::Error;
use wgpu::{util::DeviceExt, *};
const COLOR: TextureFormat = TextureFormat::Rgba8UnormSrgb;
const DEPTH: TextureFormat = TextureFormat::Depth32Float;
const MAP: u32 = 2048;
macro_rules! shader {
    ($d:expr,$name:literal) => {{
        #[cfg(windows)]
        // 検証済みの固定バイナリだけを、下記の入出力配置で使う。
        let module = unsafe {
            $d.create_shader_module_passthrough(ShaderModuleDescriptorPassthrough {
                dxil: Some(include_bytes!(concat!($name, ".dxil")).as_slice().into()),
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
            source: util::make_spirv(include_bytes!(concat!($name, ".spv"))),
        });
        module
    }};
}
pub struct Painter {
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
    pub fn new(renderer: &crate::Renderer) -> Self {
        let d = &renderer.device;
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
            entry(1, tex(TextureSampleType::Depth)),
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
                array_stride: 144,
                step_mode: VertexStepMode::Instance,
                attributes: &vertex_attr_array![3=>Float32x4,4=>Float32x4,5=>Float32x4,6=>Float32x4,7=>Float32x4,8=>Float32x4,9=>Float32x4,10=>Float32x4,11=>Float32x4],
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
            d: d.clone(),
            q: renderer.queue.clone(),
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
        let ms = view(self.texture(w, h, COLOR, 4, rt));
        let depth = view(self.texture(w, h, DEPTH, 4, rt));
        let map = view(self.texture(MAP, MAP, DEPTH, 1, rt | sampled));
        let light = *s.light.get_or_init(|| {
            let up = if s.sun.y.abs() > 0.99 {
                Vec3::Z
            } else {
                Vec3::Y
            };
            let align = Mat4::look_to_rh(Vec3::ZERO, -s.sun, up);
            let (lo, hi) = s
                .parts
                .iter()
                .flat_map(|(_, p)| p.points())
                .map(|v| align.transform_point3(v))
                .fold((Vec3::splat(-0.1), Vec3::splat(0.1)), |(a, b), v| {
                    (a.min(v), b.max(v))
                });
            Mat4::orthographic_rh(lo.x, hi.x, lo.y, hi.y, -hi.z - 0.1, -lo.z + 0.1) * align
        });
        let vp = s.projection * s.view;
        let mut data = vec![];
        for m in [vp, light, vp.inverse()] {
            data.extend(m.to_cols_array())
        }
        for v in [
            s.view.inverse().w_axis,
            s.sun.extend(s.shadow as u8 as f32),
            s.power.extend(0.),
            s.ambient.extend(s.fog),
            s.horizon.extend(1.),
            s.top.extend(1.),
        ] {
            data.extend(v.to_array())
        }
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
        let mut order: Vec<_> = s.parts.iter().map(|(_, p)| p).collect();
        let key = |p: &Part| (Arc::as_ptr(&p.mesh), p.image.as_ref().map(Arc::as_ptr));
        let z = |p: &Part| s.view.transform_point3(p.world.w_axis.truncate()).z;
        order.sort_by(|a, b| {
            a.transparent().cmp(&b.transparent()).then_with(|| {
                if a.transparent() {
                    z(a).total_cmp(&z(b))
                } else {
                    key(a).cmp(&key(b))
                }
            })
        });
        let mut batches = vec![];
        for group in order.chunk_by(|a, b| key(a) == key(b) && a.transparent() == b.transparent()) {
            let p = group[0];
            let mut instances = Vec::new();
            for part in group {
                instances.extend(part.world.to_cols_array());
                instances.extend(&part.world.inverse().transpose().to_cols_array()[..12]);
                instances.extend(part.color.to_array());
                instances.extend(part.surface.to_array());
            }
            let (tw, th, bytes) = p.image.as_ref().map_or((1, 1, &[255u8; 4][..]), |im| {
                (im.width(), im.height(), im.as_raw().as_slice())
            });
            if tw.max(th) > max {
                return Err(Error::other("材質の画像が大きすぎます"));
            }
            let texture = self.texture(tw, th, COLOR, 1, sampled | TextureUsages::COPY_DST);
            q.write_texture(
                texture.as_image_copy(),
                bytes,
                TexelCopyBufferLayout {
                    bytes_per_row: Some(tw * 4),
                    ..Default::default()
                },
                texture.size(),
            );
            let group_bind = d.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &self.full,
                entries: &[
                    first.clone(),
                    BindGroupEntry {
                        binding: 1,
                        resource: BindingResource::TextureView(&map),
                    },
                    BindGroupEntry {
                        binding: 2,
                        resource: BindingResource::TextureView(&view(texture)),
                    },
                ],
            });
            batches.push((
                buffer(
                    bytemuck::cast_slice(p.mesh.as_slice()),
                    BufferUsages::VERTEX,
                ),
                buffer(bytemuck::cast_slice(&instances), BufferUsages::VERTEX),
                group_bind,
                p.mesh.len() as u32,
                group.len() as u32,
                p.transparent(),
            ));
        }
        let mut enc = d.create_command_encoder(&Default::default());
        let colors = [Some(RenderPassColorAttachment {
            view: &ms,
            depth_slice: None,
            resolve_target: Some(&resolve),
            ops: Operations {
                load: LoadOp::Clear(Color::BLACK),
                store: StoreOp::Discard,
            },
        })];
        for shadow in [true, false] {
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                color_attachments: if shadow { &[] } else { &colors },
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: if shadow { &map } else { &depth },
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(1.),
                        store: StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, &base, &[]);
            if shadow {
                if !s.shadow {
                    continue;
                }
                pass.set_pipeline(&self.shadow)
            } else {
                pass.set_pipeline(&self.sky);
                pass.draw(0..3, 0..1)
            }
            for (verts, instances, bind, count, n, alpha) in &batches {
                if shadow && *alpha {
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
        q.submit([enc.finish()]);
        Ok(output)
    }
    pub fn rgba(&self, s: &Scene, w: u32, h: u32) -> Result<Vec<u8>> {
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
        Ok(pixels)
    }
}
