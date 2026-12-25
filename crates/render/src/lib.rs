use std::io::{Error, Result};
use theo_core::Project;
use wgpu::{util::DeviceExt, *};
pub struct Renderer {
    device: Device,
    queue: Queue,
    layout: BindGroupLayout,
    pipeline: ComputePipeline,
}
impl Renderer {
    pub fn new() -> Result<Self> {
        let instance = Instance::new(InstanceDescriptor {
            backends: Backends::DX12,
            ..InstanceDescriptor::new_without_display_handle()
        });
        let adapters = pollster::block_on(instance.enumerate_adapters(Backends::DX12));
        let mut last = String::new();
        for cpu in [false, true] {
            for adapter in &adapters {
                if (adapter.get_info().device_type == DeviceType::Cpu) != cpu {
                    continue;
                }
                let request = adapter.request_device(&DeviceDescriptor {
                    required_features: Features::PASSTHROUGH_SHADERS,
                    // DXIL を直接渡すデバイスにのみ許可する。
                    experimental_features: unsafe { ExperimentalFeatures::enabled() },
                    ..Default::default()
                });
                match pollster::block_on(request) {
                    Ok((d, q)) => return Ok(Self::init(d, q)),
                    Err(e) => last = e.to_string(),
                }
            }
        }
        Err(Error::other(format!(
            "Direct3D 12 の装置を初期化できません。{last}"
        )))
    }
    fn init(d: Device, q: Queue) -> Self {
        // wgpu の検証外なので、ビルドした固定のシェーダーと下記の配置だけを使う。
        let module = unsafe {
            d.create_shader_module_passthrough(ShaderModuleDescriptorPassthrough {
                dxil: Some(
                    include_bytes!(concat!(env!("OUT_DIR"), "/blend.dxil"))
                        .as_slice()
                        .into(),
                ),
                entry_points: vec![PassthroughShaderEntryPoint {
                    name: "blend".into(),
                    workgroup_size: (8, 8, 1),
                }]
                .into(),
                ..Default::default()
            })
        };
        let buffer = |ty| BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let entry = |binding, ty| BindGroupLayoutEntry {
            binding,
            ty,
            visibility: ShaderStages::COMPUTE,
            count: None,
        };
        let layout = d.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                entry(0, buffer(BufferBindingType::Uniform)),
                entry(
                    1,
                    BindingType::Texture {
                        sample_type: TextureSampleType::Uint,
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(2, buffer(BufferBindingType::Storage { read_only: false })),
            ],
        });
        let pipeline = d.create_compute_pipeline(&ComputePipelineDescriptor {
            label: None,
            layout: Some(&d.create_pipeline_layout(&PipelineLayoutDescriptor {
                bind_group_layouts: &[Some(&layout)],
                ..Default::default()
            })),
            module: &module,
            entry_point: Some("blend"),
            compilation_options: Default::default(),
            cache: None,
        });
        Self {
            device: d,
            queue: q,
            layout,
            pipeline,
        }
    }
    pub fn name(&self) -> String {
        self.device.adapter_info().name
    }
    /// 画面と PNG で共有する、乗算前の sRGB RGBA。
    pub fn frame(&self, project: &Project, time: f64) -> Result<Vec<u8>> {
        let read = self.submit(project, time)?;
        let d = &self.device;
        let (send, recv) = std::sync::mpsc::channel();
        read.slice(..).map_async(MapMode::Read, move |r| {
            let _ = send.send(r);
        });
        d.poll(PollType::wait_indefinitely())
            .map_err(Error::other)?;
        recv.recv().map_err(Error::other)?.map_err(Error::other)?;
        Ok(read
            .slice(..)
            .get_mapped_range()
            .map_err(Error::other)?
            .to_vec())
    }
    pub fn submit(&self, project: &Project, time: f64) -> Result<Buffer> {
        if !time.is_finite() {
            return Err(Error::other("時刻が不正です"));
        }
        let (width, height) = project.size();
        let d = &self.device;
        let q = &self.queue;
        let size = u64::from(width) * u64::from(height) * 4;
        let limits = d.limits();
        if width.max(height) > limits.max_texture_dimension_2d
            || size > limits.max_storage_buffer_binding_size
        {
            return Err(Error::other("作品が描画装置の上限を超えています"));
        }
        let buffer = |usage| {
            d.create_buffer(&BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let result =
            buffer(BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST);
        let read = buffer(BufferUsages::MAP_READ | BufferUsages::COPY_DST);
        let mut enc = d.create_command_encoder(&Default::default());
        enc.clear_buffer(&result, 0, None);
        let source = d.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Uint,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = source.create_view(&Default::default());
        for layer in project.layers().iter().filter(|l| l.visible) {
            let opacity = project.opacity(layer, time);
            if opacity == 0 {
                continue;
            }
            q.write_texture(
                source.as_image_copy(),
                &layer.rgba(width, height),
                TexelCopyBufferLayout {
                    bytes_per_row: Some(width * 4),
                    ..Default::default()
                },
                source.size(),
            );
            let mut params = [0; 16];
            params[0] = opacity;
            let constants = d.create_buffer_init(&util::BufferInitDescriptor {
                label: None,
                contents: &params,
                usage: BufferUsages::UNIFORM,
            });
            let group = d.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &self.layout,
                entries: &[
                    BindGroupEntry {
                        binding: 0,
                        resource: constants.as_entire_binding(),
                    },
                    BindGroupEntry {
                        binding: 1,
                        resource: BindingResource::TextureView(&view),
                    },
                    BindGroupEntry {
                        binding: 2,
                        resource: result.as_entire_binding(),
                    },
                ],
            });
            {
                let mut pass = enc.begin_compute_pass(&Default::default());
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &group, &[]);
                pass.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
            }
            // 次の層で入力テクスチャを上書きする前に送る。
            q.submit([enc.finish()]);
            enc = d.create_command_encoder(&Default::default());
        }
        enc.copy_buffer_to_buffer(&result, 0, &read, 0, size);
        q.submit([enc.finish()]);
        Ok(read)
    }
}
pub fn png(
    project: &Project,
    time: f64,
) -> std::result::Result<Vec<u8>, Box<dyn std::error::Error>> {
    let bytes = Renderer::new()?.frame(project, time)?;
    let (w, h) = project.size();
    let mut output = vec![];
    let mut encoder = png::Encoder::new(&mut output, w, h);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&bytes)?;
    writer.finish()?;
    Ok(output)
}
