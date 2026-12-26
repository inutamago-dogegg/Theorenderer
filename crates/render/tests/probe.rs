#[cfg(windows)]
use std::{fs, path::Path, process::Command};
use wgpu::{util::DeviceExt, *};

const SOURCE: &str = include_str!("probe.hlsl");

#[cfg(windows)]
fn compile(stage: &str, source: &str) -> Result<Vec<u8>, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .canonicalize()
        .unwrap();
    let tmp = root.join(format!(
        "tmp/{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    fs::create_dir_all(&tmp).unwrap();
    let out = tmp.join(format!("{stage}.dxil"));
    fs::write(tmp.join("input.hlsl"), source).unwrap();
    // SDK の探索パスを引き継がず、配布物の隣の DLL だけでコンパイルする。
    let result = Command::new(root.join("dxc/bin/x64/dxc.exe"))
        .env_clear()
        .env("SystemRoot", std::env::var_os("SystemRoot").unwrap())
        .env("TEMP", &tmp)
        .env("TMP", &tmp)
        .current_dir(&tmp)
        .args([
            "-E",
            stage,
            "-T",
            &format!("{stage}_6_0"),
            "input.hlsl",
            "-Fo",
        ])
        .arg(format!("{stage}.dxil"))
        .output()
        .unwrap();
    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr).into_owned());
    }
    Ok(fs::read(out).unwrap())
}

#[cfg(not(windows))]
fn shader(d: &Device, stage: &str, source: &str) -> ShaderModule {
    assert_eq!(source, SOURCE);
    let bytes: &[u8] = match stage {
        "vs" => include_bytes!("../shaders/vs.spv"),
        "ps" => include_bytes!("../shaders/ps.spv"),
        "cs" => include_bytes!("../shaders/cs.spv"),
        _ => unreachable!(),
    };
    d.create_shader_module(ShaderModuleDescriptor {
        label: Some(stage),
        source: util::make_spirv(bytes),
    })
}
#[cfg(windows)]
fn shader(d: &Device, stage: &str, source: &str) -> ShaderModule {
    let code = compile(stage, source).unwrap();
    // wgpu が検証しないため、固定の試験用 HLSL と対応する配置だけを渡す。
    unsafe {
        d.create_shader_module_passthrough(ShaderModuleDescriptorPassthrough {
            dxil: Some(code.into()),
            entry_points: vec![PassthroughShaderEntryPoint {
                name: stage.into(),
                workgroup_size: (1, 1, 1),
            }]
            .into(),
            ..Default::default()
        })
    }
}

fn device(warp: bool) -> (Device, Queue) {
    let instance = Instance::new(InstanceDescriptor {
        backends: render::BACKENDS,
        ..InstanceDescriptor::new_without_display_handle()
    });
    let adapters = pollster::block_on(instance.enumerate_adapters(render::BACKENDS));
    #[cfg(windows)]
    let software = || adapters.iter().find(|a| render::is_warp(a));
    #[cfg(not(windows))]
    let software = || adapters.first();
    let adapter = if warp || render::warp_only() {
        software()
    } else {
        adapters
            .iter()
            .find(|a| {
                matches!(
                    a.get_info().device_type,
                    DeviceType::DiscreteGpu | DeviceType::IntegratedGpu
                )
            })
            .or_else(software)
    }
    .expect("指定した装置がありません");
    let (d, q) = pollster::block_on(adapter.request_device(&render::device_descriptor())).unwrap();
    let info = d.adapter_info();
    assert_eq!(info.name, adapter.get_info().name);
    assert_eq!(Backends::from(info.backend), render::BACKENDS);
    println!("使用装置 {} {:?}", info.name, info.device_type);
    (d, q)
}
fn draw(d: &Device, q: &Queue, width: u32, height: u32, source: &str) -> Texture {
    let format = TextureFormat::Rgba8Unorm;
    let image = d.create_texture(&TextureDescriptor {
        label: None,
        size: Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage: TextureUsages::RENDER_ATTACHMENT
            | TextureUsages::TEXTURE_BINDING
            | TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = image.create_view(&Default::default());
    let empty = d.create_pipeline_layout(&PipelineLayoutDescriptor::default());
    let render = d.create_render_pipeline(&RenderPipelineDescriptor {
        label: None,
        layout: Some(&empty),
        vertex: VertexState {
            module: &shader(d, "vs", SOURCE),
            entry_point: Some("vs"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(FragmentState {
            module: &shader(d, "ps", source),
            entry_point: Some("ps"),
            targets: &[Some(format.into())],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    let mut enc = d.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::TRANSPARENT),
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&render);
        pass.draw(0..3, 0..1);
    }
    q.submit([enc.finish()]);
    image
}
#[test]
#[cfg_attr(
    all(windows, not(has_dxc)),
    ignore = "SKIP: node tests/dxc.mjs で DXC を取得してください"
)]
fn dxil_roundtrip() {
    roundtrip(false);
}
fn roundtrip(warp: bool) {
    let (d, q) = device(warp);
    let image = draw(&d, &q, 2, 1, SOURCE);
    let view = image.create_view(&Default::default());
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
                    sample_type: TextureSampleType::Float { filterable: false },
                    view_dimension: TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(2, buffer(BufferBindingType::Storage { read_only: false })),
        ],
    });
    let compute = d.create_compute_pipeline(&ComputePipelineDescriptor {
        label: None,
        layout: Some(&d.create_pipeline_layout(&PipelineLayoutDescriptor {
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        })),
        module: &shader(&d, "cs", SOURCE),
        entry_point: Some("cs"),
        compilation_options: Default::default(),
        cache: None,
    });
    let init = |contents: &[u8], usage| {
        d.create_buffer_init(&util::BufferInitDescriptor {
            label: None,
            contents,
            usage,
        })
    };
    let params = init(&[0; 16], BufferUsages::UNIFORM | BufferUsages::COPY_DST);
    q.write_buffer(&params, 0, &5u32.to_le_bytes());
    let result = init(
        &[3, 0, 0, 0, 7, 0, 0, 0],
        BufferUsages::STORAGE | BufferUsages::COPY_SRC,
    );
    let read = d.create_buffer(&BufferDescriptor {
        label: None,
        size: 8,
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let group = d.create_bind_group(&BindGroupDescriptor {
        label: None,
        layout: &layout,
        entries: &[
            BindGroupEntry {
                binding: 0,
                resource: params.as_entire_binding(),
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
    let mut enc = d.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(&compute);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(2, 1, 1);
    }
    enc.copy_buffer_to_buffer(&result, 0, &read, 0, 8);
    q.submit([enc.finish()]);
    read.slice(..).map_async(MapMode::Read, |r| r.unwrap());
    d.poll(PollType::wait_indefinitely()).unwrap();
    let bytes = read.slice(..).get_mapped_range().unwrap();
    println!("{:?}", &bytes[..]);
    assert_eq!(&bytes[..], &[25, 0, 0, 0, 30, 0, 0, 0]);
}

fn pixels(d: &Device, q: &Queue, t: &Texture, x: u32) -> Vec<u8> {
    let width = t.width() - 2 * x;
    let row = width * 4;
    let pitch = row.next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
    let buf = d.create_buffer(&BufferDescriptor {
        label: None,
        size: u64::from(pitch) * u64::from(t.height()),
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = d.create_command_encoder(&Default::default());
    let mut src = t.as_image_copy();
    src.origin.x = x;
    enc.copy_texture_to_buffer(
        src,
        TexelCopyBufferInfo {
            buffer: &buf,
            layout: TexelCopyBufferLayout {
                bytes_per_row: Some(pitch),
                ..Default::default()
            },
        },
        Extent3d {
            width,
            height: t.height(),
            depth_or_array_layers: 1,
        },
    );
    q.submit([enc.finish()]);
    buf.slice(..).map_async(MapMode::Read, |r| r.unwrap());
    d.poll(PollType::wait_indefinitely()).unwrap();
    buf.slice(..)
        .get_mapped_range()
        .unwrap()
        .chunks_exact(pitch as usize)
        .flat_map(|line| &line[..row as usize])
        .copied()
        .collect()
}

#[test]
#[cfg_attr(
    all(windows, not(has_dxc)),
    ignore = "SKIP: node tests/dxc.mjs で DXC を取得してください"
)]
fn egui_png() {
    compare(false);
}
fn compare(warp: bool) {
    let (d, q) = device(warp);
    for (width, height) in [(2, 1), (67, 37)] {
        let bytes = pixels(&d, &q, &draw(&d, &q, width, height, SOURCE), 0);
        let mut png_data = vec![];
        {
            let mut encoder = png::Encoder::new(&mut png_data, width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&bytes)
                .unwrap();
        }
        let mut decoded = vec![0; bytes.len()];
        png::Decoder::new(std::io::Cursor::new(png_data))
            .read_info()
            .unwrap()
            .next_frame(&mut decoded)
            .unwrap();
        assert_eq!(&decoded[..8], &[17, 0, 0, 255, 18, 0, 0, 255]);
        for (i, pixel) in decoded.as_chunks::<4>().0.iter().enumerate() {
            let x = (i as u32 % width) as u8;
            let y = (i as u32 / width) as u8;
            let expected = match (y, x % 3) {
                (1.., 0) => [0; 4],
                (1.., 1) => [0, 0, 0, 128],
                _ => [x + 17, y, y * 3, 255],
            };
            assert_eq!(*pixel, expected, "PNG ({x},{y})");
        }
        let image = draw(&d, &q, width, height, SOURCE);
        let format = image.format();
        let mut renderer =
            egui_wgpu::Renderer::new(&d, format, egui_wgpu::RendererOptions::PREDICTABLE);
        let id = renderer.register_native_texture(
            &d,
            &image.create_view(&Default::default()),
            FilterMode::Nearest,
        );
        let ctx = egui::Context::default();
        let rect = egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2((width + 2) as f32, height as f32),
        );
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(rect),
                ..Default::default()
            },
            |ui| {
                ui.painter().image(
                    id,
                    rect.shrink2(egui::vec2(1., 0.)),
                    egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                    egui::Color32::WHITE,
                );
            },
        );
        for (id, delta) in output.textures_delta.set.drain() {
            for part in &delta {
                renderer.update_texture(&d, &q, id, part);
            }
        }
        let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [width + 2, height],
            pixels_per_point: 1.,
        };
        let target = d.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d {
                width: width + 2,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let mut enc = d.create_command_encoder(&Default::default());
        assert!(
            renderer
                .update_buffers(&d, &q, &mut enc, &jobs, &screen)
                .is_empty()
        );
        {
            let pass = enc.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &target.create_view(&Default::default()),
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::TRANSPARENT),
                        store: StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            renderer.render(&mut pass.forget_lifetime(), &jobs, &screen);
        }
        q.submit([enc.finish()]);
        for id in output.textures_delta.free.drain() {
            renderer.free_texture(&id);
        }
        renderer.free_texture(&id);
        let actual = pixels(&d, &q, &target, 1);
        let diff = actual.iter().zip(&decoded).filter(|(a, b)| a != b).count();
        println!(
            "warp={} {width}x{height} diff={diff}/{}",
            d.adapter_info().device_type == DeviceType::Cpu,
            decoded.len()
        );
        assert_eq!(actual.len(), decoded.len());
        assert_eq!(diff, 0);
    }
}

#[cfg(windows)]
#[test]
#[cfg_attr(
    all(windows, not(has_dxc)),
    ignore = "SKIP: node tests/dxc.mjs で DXC を取得してください"
)]
fn dxc_recompile() {
    let (d, q) = device(false);
    let render = |source| pixels(&d, &q, &draw(&d, &q, 2, 1, source), 0);
    let before = render(SOURCE);
    let after = render(&SOURCE.replace("x + 17", "x + 29"));
    println!("{before:?} -> {after:?}");
    assert_eq!(before, [17, 0, 0, 255, 18, 0, 0, 255]);
    assert_eq!(after, [29, 0, 0, 255, 30, 0, 0, 255]);
    let error = compile(
        "ps",
        "float4 ps() : SV_Target {\n    // test\n    return missing;\n}",
    )
    .unwrap_err();
    println!("{error}");
    assert!(error.contains("input.hlsl:3:") && error.contains("missing"));
}

#[cfg(windows)]
#[test]
#[cfg_attr(
    all(windows, not(has_dxc)),
    ignore = "SKIP: node tests/dxc.mjs で DXC を取得してください"
)]
fn warp_draw() {
    roundtrip(true);
    compare(true);
}

#[test]
fn shader_hashes() {
    assert!(
        std::process::Command::new("node")
            .arg("../../tests/shaders.mjs")
            .status()
            .unwrap()
            .success()
    );
}
#[test]
fn validate_spirv() {
    for name in ["blend", "vs", "ps", "cs"] {
        let bytes = std::fs::read(format!("shaders/{name}.spv")).unwrap();
        let module = naga::front::spv::parse_u8_slice(&bytes, &Default::default()).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap();
        assert_eq!(module.entry_points[0].name, name);
    }
}
