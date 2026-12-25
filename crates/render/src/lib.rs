use std::io::{Error, Result};
use std::{cell::RefCell, collections::HashMap, sync::Arc};
use theo_core::Project;
use theo_core::{SIDE, Tiles};
use wgpu::{util::DeviceExt, *};
#[cfg(windows)]
pub const BACKENDS: Backends = Backends::DX12;
#[cfg(target_os = "linux")]
pub const BACKENDS: Backends = Backends::VULKAN;
#[cfg(target_os = "macos")]
pub const BACKENDS: Backends = Backends::METAL;
pub fn device_descriptor() -> DeviceDescriptor<'static> {
    DeviceDescriptor {
        #[cfg(windows)]
        required_features: Features::PASSTHROUGH_SHADERS,
        // Windows だけが固定の DXIL を直接使用する。
        #[cfg(windows)]
        experimental_features: unsafe { ExperimentalFeatures::enabled() },
        ..Default::default()
    }
}
pub fn warp_only() -> bool {
    cfg!(windows) && std::env::var_os("THEORENDERER_WARP").is_some_and(|v| v == "1")
}
pub fn is_warp(adapter: &Adapter) -> bool {
    let info = adapter.get_info();
    info.backend == Backend::Dx12
        && info.device_type == DeviceType::Cpu
        && info.name == "Microsoft Basic Render Driver"
}
struct Cached {
    texture: Texture,
    tiles: Tiles,
}
pub struct Renderer {
    scratch: RefCell<Option<Buffer>>,
    cache: RefCell<HashMap<u64, Cached>>,
    device: Device,
    queue: Queue,
    layout: BindGroupLayout,
    pipeline: ComputePipeline,
}
impl Renderer {
    pub fn new() -> Result<Self> {
        let instance = Instance::new(InstanceDescriptor {
            backends: BACKENDS,
            ..InstanceDescriptor::new_without_display_handle()
        });
        let adapters = pollster::block_on(instance.enumerate_adapters(BACKENDS));
        let forced = warp_only();
        let mut last = if forced {
            "Microsoft Basic Render Driver が見つかりません。".to_owned()
        } else {
            String::new()
        };
        for cpu in [false, true] {
            for adapter in &adapters {
                if (adapter.get_info().device_type == DeviceType::Cpu) != cpu
                    || (forced && !is_warp(adapter))
                {
                    continue;
                }
                let request = adapter.request_device(&device_descriptor());
                match pollster::block_on(request) {
                    Ok((d, q)) => return Ok(Self::init(d, q)),
                    Err(e) => last = e.to_string(),
                }
            }
        }
        let api = if cfg!(windows) {
            "Direct3D 12"
        } else if cfg!(target_os = "macos") {
            "Metal"
        } else {
            "Vulkan"
        };
        Err(Error::other(format!(
            "描画を始められません。{api} 対応のドライバーを確認してください。{last}"
        )))
    }
    pub fn init(d: Device, q: Queue) -> Self {
        // wgpu の検証外なので、ビルドした固定のシェーダーと下記の配置だけを使う。
        #[cfg(windows)]
        let module = unsafe {
            d.create_shader_module_passthrough(ShaderModuleDescriptorPassthrough {
                dxil: Some(include_bytes!("../shaders/blend.dxil").as_slice().into()),
                entry_points: vec![PassthroughShaderEntryPoint {
                    name: "blend".into(),
                    workgroup_size: (8, 8, 1),
                }]
                .into(),
                ..Default::default()
            })
        };
        #[cfg(not(windows))]
        let module = d.create_shader_module(ShaderModuleDescriptor {
            label: Some("blend"),
            source: util::make_spirv(include_bytes!("../shaders/blend.spv")),
        });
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
            scratch: Default::default(),
            cache: Default::default(),
            device: d,
            queue: q,
            layout,
            pipeline,
        }
    }
    pub fn release_images(&self) {
        self.cache.borrow_mut().clear();
        self.scratch.take();
    }
    pub fn name(&self) -> String {
        self.device.adapter_info().name
    }
    /// 画面と PNG で共有する、乗算前の sRGB RGBA。
    pub fn frame(&self, project: &Project, time: f64) -> Result<Vec<u8>> {
        let result = self.compose(project, time, false, None)?;
        let size = result.size();
        let read = self.device.create_buffer(&BufferDescriptor {
            label: None,
            size,
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(&result, 0, &read, 0, size);
        self.queue.submit([enc.finish()]);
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
        self.compose(project, time, true, None)
    }
    pub fn screen(&self, project: &Project, time: f64) -> Result<Texture> {
        let result = self.compose(project, time, true, self.scratch.take())?;
        let (width, height) = project.size();
        let tex = self.device.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING
                | TextureUsages::COPY_DST
                | TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_texture(
            TexelCopyBufferInfo {
                buffer: &result,
                layout: TexelCopyBufferLayout {
                    bytes_per_row: Some(width.next_multiple_of(64) * 4),
                    ..Default::default()
                },
            },
            tex.as_image_copy(),
            tex.size(),
        );
        self.queue.submit([enc.finish()]);
        // 同じキューでコピーが先に実行される。返したテクスチャは再利用しない。
        self.scratch.replace(Some(result));
        Ok(tex)
    }
    fn compose(
        &self,
        project: &Project,
        time: f64,
        screen: bool,
        scratch: Option<Buffer>,
    ) -> Result<Buffer> {
        if !time.is_finite() {
            return Err(Error::other("時刻を秒数で指定してください。"));
        }
        let (width, height) = project.size();
        let d = &self.device;
        let q = &self.queue;
        let stride = if screen {
            width
                .checked_next_multiple_of(64)
                .ok_or_else(|| Error::other("作品の幅を小さくしてください。"))?
        } else {
            width
        };
        let size = u64::from(stride) * u64::from(height) * 4;
        let limits = d.limits();
        if width.max(height) > limits.max_texture_dimension_2d
            || size > limits.max_storage_buffer_binding_size
        {
            return Err(Error::other(
                "作品が大きすぎます。幅か高さを小さくしてください。",
            ));
        }
        let buffer = |usage| {
            d.create_buffer(&BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let result = scratch.filter(|b| b.size() == size).unwrap_or_else(|| {
            buffer(BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST)
        });

        let mut enc = d.create_command_encoder(&Default::default());
        enc.clear_buffer(&result, 0, None);
        let mut cache = self.cache.borrow_mut();
        cache.retain(|id, c| {
            c.texture.width() == width
                && c.texture.height() == height
                && project.layers().iter().any(|l| l.id == *id)
        });
        let create = || Cached {
            tiles: Tiles::new(),
            texture: d.create_texture(&TextureDescriptor {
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
            }),
        };
        let mut dispatch = |source: &Texture, opacity: u8, mode: u8| {
            let view = source.create_view(&Default::default());
            let mut params = [0; 16];
            params[0] = opacity;
            params[4] = mode;
            params[8..12].copy_from_slice(&stride.to_le_bytes());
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
        };
        let first = project.layers()[0].id;
        if project.white {
            dispatch(&cache.entry(first).or_insert_with(create).texture, 0, 1);
        }
        for l in project.layers().iter().filter(|l| l.visible) {
            let opacity = project.opacity(l, time);
            if opacity == 0 {
                continue;
            }
            let c = cache.entry(l.id).or_insert_with(create);
            let upload = |k: u64, bytes: &[u8]| {
                let x = (k as u32) * SIDE;
                let y = ((k >> 32) as u32) * SIDE;
                let mut dest = c.texture.as_image_copy();
                dest.origin = Origin3d { x, y, z: 0 };
                q.write_texture(
                    dest,
                    bytes,
                    TexelCopyBufferLayout {
                        bytes_per_row: Some(SIDE * 4),
                        ..Default::default()
                    },
                    Extent3d {
                        width: SIDE.min(width - x),
                        height: SIDE.min(height - y),
                        depth_or_array_layers: 1,
                    },
                );
            };
            c.tiles.retain(|k, _| {
                if l.tiles().contains_key(k) {
                    true
                } else {
                    upload(*k, &[0; 16384]);
                    false
                }
            });
            for (&k, t) in l.tiles() {
                if !c.tiles.get(&k).is_some_and(|old| Arc::ptr_eq(old, t)) {
                    upload(k, t.as_flattened());
                    c.tiles.insert(k, t.clone());
                }
            }
            dispatch(&c.texture, opacity, 0);
        }
        if screen {
            dispatch(&cache.entry(first).or_insert_with(create).texture, 0, 2);
        }
        q.submit([enc.finish()]);
        Ok(result)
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

#[cfg(test)]
mod tests {
    use super::*;
    use theo_core::{Edit, Editor};
    #[test]
    fn incremental_equals_full() {
        let r = Renderer::new().unwrap();
        let mut e = Editor::new(Project::new("検査".into(), 131, 89).unwrap());
        for i in 0..6 {
            match i {
                0 | 1 => {
                    e.begin([3. + 120. * i as f32, 3.]).unwrap();
                    e.line([130., 88.]).unwrap();
                    e.finish(false);
                }
                2 => e.undo(),
                3 => e.redo(),
                4 => {
                    e.edit(Edit::Add("上".into())).unwrap();
                    e.workspace().brush.color = [255, 0, 0];
                    e.begin([55., 39.]).unwrap();
                    e.finish(false);
                }
                _ => e.edit(Edit::Delete).unwrap(),
            }
            let p = e.project();
            let cached = r.frame(p, 0.).unwrap();
            r.cache.borrow_mut().clear();
            let full = r.frame(p, 0.).unwrap();
            assert_eq!(cached, full);
            for (n, px) in cached.as_chunks::<4>().0.iter().enumerate() {
                let expected = (px[3] > 0).then_some([px[0], px[1], px[2]]);
                assert_eq!(p.sample(n as u32 % 131, n as u32 / 131), expected);
            }
            for l in p.layers() {
                let cache = r.cache.borrow();
                let c = &cache[&l.id];
                r.queue.write_texture(
                    c.texture.as_image_copy(),
                    &l.rgba(131, 89),
                    TexelCopyBufferLayout {
                        bytes_per_row: Some(524),
                        ..Default::default()
                    },
                    c.texture.size(),
                );
            }
            assert_eq!(r.frame(p, 0.).unwrap(), cached);
        }
    }
    #[test]
    fn screen_and_png_background() {
        let r = Renderer::new().unwrap();
        for white in [true, false] {
            let mut p = Project::new("背景".into(), 3, 1).unwrap();
            p.white = white;
            let tex = r.screen(&p, 0.).unwrap();
            let buf = r.device.create_buffer(&BufferDescriptor {
                label: None,
                size: 12,
                usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut enc = r.device.create_command_encoder(&Default::default());
            enc.copy_texture_to_buffer(
                tex.as_image_copy(),
                TexelCopyBufferInfo {
                    buffer: &buf,
                    layout: Default::default(),
                },
                tex.size(),
            );
            r.queue.submit([enc.finish()]);
            buf.slice(..).map_async(MapMode::Read, |s| s.unwrap());
            r.device.poll(PollType::wait_indefinitely()).unwrap();
            let mut out = [0; 12];
            png::Decoder::new(std::io::Cursor::new(png(&p, 0.).unwrap()))
                .read_info()
                .unwrap()
                .next_frame(&mut out)
                .unwrap();
            assert_eq!(out, [if white { 255 } else { 0 }; 12]);
            assert_eq!(out, buf.slice(..).get_mapped_range().unwrap()[..]);
        }
    }
}
