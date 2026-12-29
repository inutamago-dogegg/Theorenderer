#[cfg(feature = "replay")]
pub mod brush;
mod drawing;
pub mod effects;
#[cfg(test)]
mod export_test;
pub mod fonts;
pub mod hand;
pub mod lettering;
mod nodes;
mod order;
pub use drawing::brush_tip;
#[doc(hidden)]
pub use order::wait_in_tests;
mod passes;
mod placement;
pub mod scene;
mod sparks;
pub use sparks::spark_scene;
#[cfg(test)]
mod t16;
pub use passes::{Draw, Effect, Feature, Gpu, Input, Pass, Step};
use std::io::{Error, Result};
use std::{cell::RefCell, collections::HashMap, sync::Arc};
use theo_core::Project;
use theo_core::{Content, Id, Time};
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
#[derive(Clone, Copy)]
enum Target {
    Pixels,
    Buffer,
    Screen(Option<u64>),
}

struct DisplayImage {
    slot: Option<u64>,
    alpha: u8,
    pixels: Buffer,
    texture: Texture,
    copied: u64,
}

struct Cached {
    texture: Texture,
    tiles: Tiles,
}
pub struct Renderer {
    cpu: bool,
    features: Vec<Feature>,
    resources: RefCell<passes::Resources>,
    images: RefCell<passes::Images>,
    evaluation: RefCell<theo_core::Cache>,
    merged: RefCell<theo_core::region::Composite>,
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
            has_dynamic_offset: ty == BufferBindingType::Uniform,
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
            cpu: d.adapter_info().device_type == DeviceType::Cpu,
            features: passes::features(),
            resources: Default::default(),
            images: Default::default(),
            evaluation: Default::default(),
            merged: Default::default(),
            cache: Default::default(),
            device: d,
            queue: q,
            layout,
            pipeline,
        }
    }
    pub fn release_images(&self) {
        self.cache.borrow_mut().clear();
        self.images.take();
        self.resources.borrow_mut().clear();
        self.evaluation.take();
        self.merged.take();
    }
    pub fn name(&self) -> String {
        self.device.adapter_info().name
    }
    /// 画面と PNG で共有する、乗算前の sRGB RGBA。
    pub fn frame(&self, project: &Project, time: f64) -> Result<Vec<u8>> {
        self.frame_at(project, project.selected_stage(), time.into())
    }
    pub fn frame_at(&self, project: &Project, stage: Id, time: Time) -> Result<Vec<u8>> {
        let _turn = order::background(self.cpu);
        self.pixels(project, stage, time)
    }
    pub fn try_frame(&self, project: &Project, time: f64) -> Option<Result<Vec<u8>>> {
        let _turn = order::screen(self.cpu)?;
        Some(self.pixels(project, project.selected_stage(), time.into()))
    }
    fn pixels(&self, project: &Project, stage: Id, time: Time) -> Result<Vec<u8>> {
        let result = self.compose(project, stage, time, Target::Pixels, false, None)?;
        self.read_pixels(&result)
    }
    /// 選択用の描画結果を通常の画面のキャッシュに戻さない。
    pub fn selected_frame(
        self,
        mut p: Project,
        stage: Id,
        time: Time,
        ids: &[Id],
    ) -> Result<Vec<u8>> {
        use theo_core::{Kind, Value};
        let mixed = || Error::other("ほかの物と分けて描けません。作品全体で許すと絵を渡せます。");
        p.white = false;
        let mut cache = theo_core::Cache::default();
        theo_core::evaluate(&p, stage, time, &mut cache).map_err(Error::other)?;
        let mut frame = cache.into_frame().ok_or_else(mixed)?;
        let objects = ids.iter().any(|id| id.0 == Kind::Object);
        let mut layers = Vec::new();
        for l in p.layers_in(stage) {
            if !ids.contains(&l.uid()) && !(objects && l.content == Content::Scene3D) {
                continue;
            }
            if l.mask.is_some()
                || l.clip
                || theo_core::drawing::base(&p, l).id != l.id
                || p.items(Kind::Paint)
                    .any(|i| i.link("layer") == Some(l.uid()) && i.values.contains_key("view"))
                || matches!(l.content, Content::Folder)
                || (l.content == Content::Scene3D && ids.contains(&l.uid()))
            {
                return Err(mixed());
            }
            layers.push(l.uid());
        }
        if layers.is_empty()
            || ids
                .iter()
                .any(|id| !matches!(id.0, Kind::Object | Kind::Layer))
            || ids
                .iter()
                .chain(&layers)
                .any(|&id| effects::active(&p, &frame, id))
            || (objects
                && p.items(Kind::EffectUse)
                    .any(|i| i.stage == Some(stage) && i.link("object").is_some()))
        {
            return Err(mixed());
        }
        self.release_images();
        frame.transforms.retain(|id, _| ids.contains(id));
        if objects {
            frame
                .values
                .get_mut(&stage.at("clearSky"))
                .ok_or_else(mixed)?
                .value = Value::Bool(true);
        }
        let _turn = order::background(self.cpu);
        let result = self.compose(
            &p,
            stage,
            time,
            Target::Pixels,
            false,
            Some((&frame, &layers)),
        )?;
        self.read_pixels(&result)
    }
    fn read_pixels(&self, result: &Buffer) -> Result<Vec<u8>> {
        let size = result.size();
        #[cfg(feature = "replay")]
        let _read = brush::read_pixels(size);
        let read = self.device.create_buffer(&BufferDescriptor {
            label: None,
            size,
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(result, 0, &read, 0, size);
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
        let _turn = order::background(self.cpu);
        self.compose(
            project,
            project.selected_stage(),
            time.into(),
            Target::Buffer,
            false,
            None,
        )
    }
    pub fn screen(&self, project: &Project, time: f64) -> Result<Texture> {
        self.screen_at(project, project.selected_stage(), time.into())
    }
    pub fn screen_at(&self, project: &Project, stage: Id, time: Time) -> Result<Texture> {
        self.screen_quality(project, stage, time, false)
    }
    pub fn screen_quality(
        &self,
        project: &Project,
        stage: Id,
        time: Time,
        draft: bool,
    ) -> Result<Texture> {
        let _turn = order::background(self.cpu);
        self.texture(project, stage, time, draft, None)
    }
    pub fn try_screen(&self, project: &Project, draft: bool) -> Option<Result<Texture>> {
        let _turn = order::screen(self.cpu)?;
        Some(self.texture(
            project,
            project.selected_stage(),
            project.workspace.time.into(),
            draft,
            None,
        ))
    }
    /// 新しい表示先には専用の絵を作り、登録後に画面の番号を受け取る。
    pub fn bind_screen(&self, texture: &Texture, slot: u64) {
        if let Some(display) = &mut self.images.borrow_mut().display
            && display.slot.is_none()
            && &display.texture == texture
        {
            display.slot = Some(slot);
        }
    }

    /// 同じ番号の画面だけを更新する。初回は None で作り、bind_screen で登録する。
    pub fn try_screen_for(
        &self,
        project: &Project,
        draft: bool,
        slot: Option<u64>,
    ) -> Option<Result<Texture>> {
        let _turn = order::screen(self.cpu)?;
        if slot.is_none() {
            self.images.borrow_mut().display = None;
        }
        Some(self.texture(
            project,
            project.selected_stage(),
            project.workspace.time.into(),
            draft,
            slot,
        ))
    }
    fn texture(
        &self,
        project: &Project,
        stage: Id,
        time: Time,
        draft: bool,
        slot: Option<u64>,
    ) -> Result<Texture> {
        self.compose(project, stage, time, Target::Screen(slot), draft, None)?;
        Ok(self
            .images
            .borrow()
            .display
            .as_ref()
            .unwrap()
            .texture
            .clone())
    }
    fn compose(
        &self,
        project: &Project,
        stage: Id,
        time: Time,
        target: Target,
        draft: bool,
        selection: Option<(&theo_core::Frame, &[Id])>,
    ) -> Result<Buffer> {
        if !project
            .layers_in(stage)
            .any(|l| l.visible && l.stage_source().is_some())
        {
            return self.compose_flat(project, stage, time, target, draft, selection);
        }
        // 同じキャンバスでも、途中のキャンバスが止まった時刻ごとに別の絵になる。
        let mut pictures = std::collections::BTreeMap::new();
        let mut stack = vec![(stage, time, false)];
        let fps = project.fps.map_or(30., Time::seconds);
        while let Some((id, at, ready)) = stack.pop() {
            let key = (id, at.seconds().to_bits());
            if pictures.contains_key(&key) {
                continue;
            }
            let sources = project.layers_in(id).filter(|l| l.visible).filter_map(|l| {
                let source = l.stage_source()?;
                let end = project.stage_duration(source);
                let t = if at.seconds() >= end {
                    if !l.hold_last() {
                        return None;
                    }
                    Time::from(((end * fps).ceil() - 1.).max(0.) / fps)
                } else {
                    at
                };
                Some((l.id, source, t))
            });
            if !ready {
                stack.push((id, at, true));
                stack.extend(sources.map(|(_, source, t)| (source, t, false)));
                continue;
            }
            let mut p = project.for_stage(id).map_err(Error::other)?;
            for (layer, source, t) in sources {
                let image = pictures
                    .get(&(source, t.seconds().to_bits()))
                    .ok_or_else(|| Error::other("元のキャンバスを確認してください。"))?;
                p.set_stage_pixels(layer, std::sync::Arc::clone(image));
            }
            if id == stage {
                return self.compose_flat(&p, id, at, target, draft, selection);
            }
            let result = self.compose_flat(&p, id, at, Target::Pixels, draft, None)?;
            pictures.insert(key, std::sync::Arc::new(self.read_pixels(&result)?));
        }
        Err(Error::other("キャンバスを確認してください。"))
    }

    fn compose_flat(
        &self,
        project: &Project,
        stage: Id,
        time: Time,
        target: Target,
        draft: bool,
        selection: Option<(&theo_core::Frame, &[Id])>,
    ) -> Result<Buffer> {
        if !time.valid() {
            return Err(Error::other("時刻を秒数で指定してください。"));
        }
        let selected =
            if project.selected_stage() != stage && project.layers_in(stage).next().is_some() {
                Some(project.for_stage(stage).map_err(Error::other)?)
            } else {
                None
            };
        let project = selected.as_ref().unwrap_or(project);
        let (width, height) = project.stage_size(stage);
        let d = &self.device;
        let q = &self.queue;
        let screen = !matches!(target, Target::Pixels);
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

        let mut evaluation = self.evaluation.borrow_mut();
        let frame = match selection {
            Some((frame, _)) => frame,
            None => {
                theo_core::evaluate(project, stage, time, &mut evaluation).map_err(Error::other)?
            }
        };
        let resolved = project.with_pixels_at(frame.time.seconds());
        let project = resolved.as_ref().unwrap_or(project);
        let arranged = project.arranged_screen(frame).map_err(Error::other)?;
        let (project, frame) = arranged.as_ref().map_or((project, frame), |(p, f)| (p, f));
        let generated = sparks::prepare(project, stage, frame, draft)?;
        let project = generated.as_ref().unwrap_or(project);
        let mut images = self.images.take();
        let context = (
            frame.project.clone(),
            stage,
            width,
            height,
            stride,
            project.white,
        );
        if images.context.as_ref() != Some(&context) {
            images = passes::Images {
                context: Some(context),
                ..Default::default()
            };
        }
        let allocate =
            || buffer(BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST);
        let mut enc = d.create_command_encoder(&Default::default());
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
                usage: TextureUsages::RENDER_ATTACHMENT
                    | TextureUsages::TEXTURE_BINDING
                    | TextureUsages::COPY_DST
                    | TextureUsages::COPY_SRC,
                view_formats: &[],
            }),
        };
        #[cfg(feature = "replay")]
        let measuring = brush::start(screen);
        #[cfg(feature = "replay")]
        let dispatches = std::cell::Cell::new(0);
        let parameters = |opacity: u8, mode: u8, transform: &[u8]| {
            let mut params = [0; 32];
            if transform.len() == 16 {
                params[16..].copy_from_slice(transform)
            } else {
                params[24..28].copy_from_slice(&1f32.to_le_bytes());
                params[28..].copy_from_slice(&1f32.to_le_bytes());
            }
            params[0] = opacity;
            params[4] = mode;
            params[8..12].copy_from_slice(&stride.to_le_bytes());
            params
        };
        let bind = |bytes: &[u8], source: &Texture, result: &Buffer| {
            let view = source.create_view(&Default::default());
            let constants = d.create_buffer_init(&util::BufferInitDescriptor {
                label: None,
                contents: bytes,
                usage: BufferUsages::UNIFORM,
            });
            d.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &self.layout,
                entries: &[
                    BindGroupEntry {
                        binding: 0,
                        resource: BindingResource::Buffer(BufferBinding {
                            buffer: &constants,
                            offset: 0,
                            size: BufferSize::new(32),
                        }),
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
            })
        };
        let dispatch = |enc: &mut CommandEncoder,
                        result: &Buffer,
                        source: &Texture,
                        opacity: u8,
                        mode: u8,
                        transform: &[u8]| {
            let group = bind(&parameters(opacity, mode, transform), source, result);
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[0]);
            #[cfg(feature = "replay")]
            if measuring.is_some() {
                dispatches.set(dispatches.get() + 1);
            }
            pass.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
        };

        let first = project.layers()[0].id;
        let base = cache.entry(first).or_insert_with(create).texture.clone();
        let mut steps = Vec::new();
        let mut commands = vec![];
        let mut sources = HashMap::new();
        let mut changed = std::collections::BTreeSet::new();
        let mut reuse = images.steps.len();
        let mut filtered = false;
        let mut local_change = true;
        let mut windows = 0;
        let mut transforms = HashMap::new();
        #[cfg(feature = "replay")]
        let mut work = measuring.map(|_| {
            theo_core::region::trace_tiles(true);
            brush::Work {
                region_cpu: theo_core::priority::cpu_ms(),
                ..Default::default()
            }
        });
        #[cfg(feature = "replay")]
        let start = measuring.map(|_| std::time::Instant::now());
        // 選んだ物だけの絵は、作品全体の重ね置きに混ぜない。
        let merged = if selection.is_some() {
            Default::default()
        } else {
            self.merged
                .borrow_mut()
                .update_with(
                    project,
                    stage,
                    frame,
                    |l| {
                        if scene::surface::follow::owner(project, l).is_none() {
                            return Ok(None);
                        }
                        let input = Input {
                            draft,
                            project,
                            frame,
                            layer: Some(l),
                        };
                        let pixels =
                            drawing::compose(&input, l).map_err(|_| "絵を読み込めません。")?;
                        scene::surface::follow::warp(&input, &pixels)
                            .map_err(|_| "立体を読み込めません。")
                    },
                    |l| effects::window(project, frame, l.uid()),
                )
                .map_err(Error::other)?
        };
        #[cfg(feature = "replay")]
        let region = start.map(|t| t.elapsed());
        #[cfg(feature = "replay")]
        if let Some(metrics) = &mut work {
            metrics.region_cpu = metrics
                .region_cpu
                .zip(theo_core::priority::cpu_ms())
                .map(|(start, end)| end - start);
            metrics.rebuilt = theo_core::region::trace_tiles(false);
            metrics.send_cpu = theo_core::priority::cpu_ms();
            metrics.timestamp = brush::Stamp::begin(d, &mut enc);
        }
        // 効果のある組だけを透明な面にまとめる。子の不透明度には親の分も入っている。
        let folders: Vec<_> = project
            .layers_in(stage)
            .filter(|l| {
                l.content == Content::Folder
                    && selection.is_none_or(|(_, ids)| ids.contains(&l.uid()))
                    && effects::active(project, frame, l.uid())
            })
            .map(|l| l.uid())
            .collect();
        let under = |l: &theo_core::Layer, folder: Id| {
            std::iter::successors(l.parent, |id| project.layer(*id).ok()?.parent)
                .any(|id| id == folder)
        };
        for layer in project.layers_in(stage).map(Some).chain([None]) {
            if let Some((_, ids)) = selection
                && !layer.is_some_and(|l| ids.contains(&l.uid()))
            {
                continue;
            }
            if let Some(l) = layer {
                if folders.iter().any(|&folder| under(l, folder)) {
                    continue;
                }
                if folders.contains(&l.uid()) {
                    let mut ids: Vec<_> = project
                        .layers_in(stage)
                        .filter(|child| under(child, l.uid()))
                        .map(|child| child.uid())
                        .collect();
                    if ids.is_empty() {
                        continue;
                    }
                    ids.push(stage); // 組の内側では作品全体の薄さを掛けない。
                    let mut isolated = project.clone();
                    isolated.white = false;
                    let nested = Renderer::init(d.clone(), q.clone());
                    let pixels = nested.compose(
                        &isolated,
                        stage,
                        time,
                        Target::Pixels,
                        draft,
                        Some((frame, &ids)),
                    )?;
                    let tex = create().texture;
                    nodes::copy_frame(&mut enc, &pixels, &tex, width);
                    reuse = reuse.min(steps.len());
                    local_change = false;
                    steps.push(passes::Stamp {
                        layer: Some(l.id),
                        name: "folder",
                        key: vec![],
                        effect: false,
                        opacity: 255,
                    });
                    commands.push((Some(tex), None, layer));
                    continue;
                }
            }
            let replacement = layer.and_then(|l| merged.get(&l.id));
            let layer = match replacement {
                Some(Some(flat)) => Some(flat),
                Some(None) => continue,
                None => layer,
            };
            let opacity = match layer {
                Some(_) if replacement.is_some() => 255,
                Some(l) => project.layer_opacity(frame, l).map_err(Error::other)?,
                None => 255,
            };
            if opacity == 0 {
                continue;
            }
            let input = Input {
                draft,
                project,
                frame,
                layer,
            };
            if let Some(l) = layer
                && l.content == Content::Raster
                && !drawing::attached(project, l)
            {
                let mut dirty = !cache.contains_key(&l.id);
                let c = cache.entry(l.id).or_insert_with(create);
                let mut upload = |k: u64, bytes: &[u8]| {
                    changed.insert(k);
                    dirty = true;
                    let x = (k as u32) * SIDE;
                    let y = ((k >> 32) as u32) * SIDE;
                    let mut dest = c.texture.as_image_copy();
                    dest.origin = Origin3d { x, y, z: 0 };
                    #[cfg(feature = "replay")]
                    let writing = start.map(|_| std::time::Instant::now());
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
                    #[cfg(feature = "replay")]
                    if let (Some(metrics), Some(at)) = (&mut work, writing) {
                        metrics.write += at.elapsed();
                        metrics.uploads += 1;
                        metrics.upload_bytes += bytes.len();
                    }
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

                if dirty {
                    reuse = reuse.min(steps.len());
                }
                steps.push(passes::Stamp {
                    layer: Some(l.id),
                    name: "",
                    key: {
                        let trs =
                            ["position.x", "position.y", "scale.x", "scale.y"].map(|k| match frame
                                .values
                                .get(&l.uid().at(k))
                                .map(|v| &v.value)
                            {
                                Some(theo_core::Value::Number(v)) => *v as f32,
                                _ => 1.,
                            });
                        if trs == [0., 0., 1., 1.]
                            || (replacement.is_some()
                                && project.layer(l.uid()).is_ok_and(|original| {
                                    original.values.contains_key("pivot.rotation")
                                }))
                        {
                            vec![]
                        } else {
                            trs.into_iter().flat_map(f32::to_le_bytes).collect()
                        }
                    },
                    effect: false,
                    opacity,
                });
                commands.push((Some(c.texture.clone()), None, layer));
            }
            let mut extra = vec![];
            for feature in &self.features {
                feature(&input, &mut extra)?;
            }
            let mut names = std::collections::HashSet::new();
            for Step { name, key, pass } in extra {
                if name.is_empty() || !names.insert(name) {
                    return Err(Error::other("描画名が重複しているか空です。"));
                }
                let id = layer.map(|l| l.id);
                let command = match pass {
                    Pass::Draw(draw) => {
                        let texture = if let Some((_, texture)) = images
                            .sources
                            .remove(&(id, name))
                            .filter(|(old, _)| old == &key)
                        {
                            texture
                        } else {
                            let texture = create().texture;
                            draw(
                                &input,
                                &mut Gpu {
                                    resources: &mut self.resources.borrow_mut(),
                                    device: d,
                                    queue: q,
                                    encoder: &mut enc,
                                    stride,
                                },
                                &texture,
                            )?;
                            texture
                        };
                        sources.insert((id, name), (key.clone(), texture.clone()));
                        (Some(texture), None, layer)
                    }
                    Pass::Effect(effect) => (None, Some(effect), layer),
                };
                steps.push(passes::Stamp {
                    layer: id,
                    name,
                    key,
                    effect: command.1.is_some(),
                    opacity,
                });
                commands.push(command);
            }
        }
        for (index, (step, (tex, _, layer))) in steps.iter_mut().zip(&commands).enumerate() {
            if step.name.is_empty() && !step.key.is_empty() {
                local_change = false;
                transforms.insert(index, step.key.clone());
            }
            if tex.is_some()
                && let Some(l) = layer
                && effects::active(project, frame, l.uid())
            {
                filtered = true;
                if effects::window(project, frame, l.uid()) {
                    windows += 1;
                    step.key.extend(b"window");
                    for (id, k, a) in effects::settings(project, frame, l.uid()) {
                        if !(26..=28).contains(&k) {
                            step.key.extend(frame.render_stamp().to_le_bytes());
                            local_change = false;
                        }
                        step.key.extend(id.1.to_le_bytes());
                        step.key.extend(k.to_le_bytes());
                        step.key.extend(a.to_le_bytes());
                    }
                } else {
                    local_change = false;
                    step.key.extend(frame.render_stamp().to_le_bytes());
                }
                step.key.extend(frame.time.seconds().to_le_bytes());
            }
        }
        reuse = reuse.min(
            steps
                .iter()
                .zip(&images.steps)
                .take_while(|(a, b)| a == b)
                .count(),
        );
        #[cfg(feature = "replay")]
        if let Some(metrics) = &mut work {
            metrics.changed.extend(changed.iter().copied());
        }
        let branch;
        let result = if reuse == steps.len()
            && reuse == images.steps.len()
            && let Some(out) = images.output.take()
        {
            branch = "reuse";
            out
        } else if !filtered
            && local_change
            && !changed.is_empty()
            && steps.iter().all(|s| s.key.is_empty())
            && steps == images.steps
            && images.effects.is_empty()
            && let Some(out) = images.output.take()
        {
            // 層順・濃さ・追加描画が同じなら、消したタイルも含めてその範囲だけを重ね直す。
            branch = "tiles";
            // 各位置は独立。背景から層順に、同じ入力のまま位置だけを切り替える。
            let pitch = limits.min_uniform_buffer_offset_alignment.max(32) as usize;
            let mut bytes = vec![0; pitch * changed.len()];
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            let mut layer = |source: &Texture, opacity, mode| {
                let mut params = parameters(opacity, mode, &[]);
                for (slot, &k) in bytes.chunks_exact_mut(pitch).zip(&changed) {
                    let origin = (k as u32 * SIDE) | (((k >> 32) as u32 * SIDE) << 16);
                    params[12..16].copy_from_slice(&origin.to_le_bytes());
                    slot[..32].copy_from_slice(&params);
                }
                let group = bind(&bytes, source, &out);
                for i in 0..changed.len() {
                    pass.set_bind_group(0, &group, &[(i * pitch) as u32]);
                    pass.dispatch_workgroups(SIDE.div_ceil(8), SIDE.div_ceil(8), 1);
                }
                #[cfg(feature = "replay")]
                if measuring.is_some() {
                    dispatches.set(dispatches.get() + changed.len());
                }
            };
            layer(&base, 0, if project.white { 1 } else { 3 });
            for (step, (texture, _, _)) in steps.iter().zip(&commands) {
                if let Some(tex) = texture {
                    layer(tex, step.opacity, if step.name == "scene" { 4 } else { 0 });
                }
            }
            drop(pass);
            out
        } else {
            branch = "full";
            let result = allocate();
            let partial = local_change
                && windows > 0
                && !changed.is_empty()
                && steps == images.steps
                && !steps.iter().any(|s| s.effect);
            let previous = partial.then(|| images.effects.clone());
            images.effects.retain(|&i, _| i < reuse);
            let start = if let Some((&i, previous)) = images.effects.iter().max_by_key(|(i, _)| **i)
            {
                enc.copy_buffer_to_buffer(previous, 0, &result, 0, size);
                i + 1
            } else {
                enc.clear_buffer(&result, 0, None);
                if project.white {
                    dispatch(&mut enc, &result, &base, 0, 1, &[]);
                }
                0
            };
            let mut margin = 0;
            for (i, (texture, effect, layer)) in commands.into_iter().enumerate().skip(start) {
                if let Some(tex) = texture {
                    let transform = transforms.get(&i).map_or(&[][..], Vec::as_slice);
                    if let Some(l) = layer
                        && effects::window(project, frame, l.uid())
                    {
                        let mask = allocate();
                        enc.clear_buffer(&mask, 0, None);
                        dispatch(&mut enc, &mask, &tex, steps[i].opacity, 0, transform);
                        // ぼかしは半径3、波は最大9画素。タイルの境も一緒に描き直す。
                        let settings = effects::settings(project, frame, l.uid());
                        margin += settings.len() as u32 * 9;
                        let mut bounds = [width, height, 0, 0];
                        for &tile in &changed {
                            let x = tile as u32 * SIDE;
                            let y = (tile >> 32) as u32 * SIDE;
                            bounds[0] = bounds[0].min(x.saturating_sub(margin));
                            bounds[1] = bounds[1].min(y.saturating_sub(margin));
                            bounds[2] = bounds[2].max((x + SIDE + margin).min(width));
                            bounds[3] = bounds[3].max((y + SIDE + margin).min(height));
                        }
                        let out = effects::backdrop(
                            &Input {
                                draft,
                                project,
                                frame,
                                layer,
                            },
                            &mut Gpu {
                                resources: &mut self.resources.borrow_mut(),
                                device: d,
                                queue: q,
                                encoder: &mut enc,
                                stride,
                            },
                            &result,
                            l.uid(),
                            effects::Window {
                                mask: &mask,
                                last: settings.last().unwrap().0,
                                previous: previous.as_ref().and_then(|cache| cache.get(&i)),
                                bounds,
                            },
                        )?;
                        enc.copy_buffer_to_buffer(&out, 0, &result, 0, size);
                        images.effects.insert(i, out);
                        continue;
                    }
                    let tex = if let Some(l) = layer
                        && effects::active(project, frame, l.uid())
                    {
                        let out = create().texture;
                        effects::layer(
                            &Input {
                                draft,
                                project,
                                frame,
                                layer,
                            },
                            &mut Gpu {
                                resources: &mut self.resources.borrow_mut(),
                                device: d,
                                queue: q,
                                encoder: &mut enc,
                                stride,
                            },
                            &tex,
                            &out,
                            l.uid(),
                        )?;
                        out
                    } else {
                        tex
                    };
                    dispatch(
                        &mut enc,
                        &result,
                        &tex,
                        steps[i].opacity,
                        if steps[i].name == "scene" { 4 } else { 0 },
                        transform,
                    );
                }
                if let Some(effect) = effect {
                    let out = allocate();
                    effect(
                        &Input {
                            draft,
                            project,
                            frame,
                            layer,
                        },
                        &mut Gpu {
                            resources: &mut self.resources.borrow_mut(),
                            device: d,
                            queue: q,
                            encoder: &mut enc,
                            stride,
                        },
                        &result,
                        &out,
                    )?;
                    enc.copy_buffer_to_buffer(&out, 0, &result, 0, size);
                    images.effects.insert(i, out);
                }
            }
            result
        };
        images.steps = steps;
        images.sources = sources;
        images.output = Some(result.clone());

        // 合成した一枚にだけ掛ける。再利用する元の絵には書き込まない。
        let alpha = if selection.is_some_and(|(_, ids)| ids.contains(&stage)) {
            255
        } else {
            (project.fade_alpha(frame, None) * 255.).round() as u8
        };
        let previous = images.display.take().filter(|old| {
            matches!(target, Target::Screen(slot) if slot == old.slot) && old.alpha == alpha
        });
        let unchanged = branch == "reuse" && previous.is_some();
        let result = if alpha < 255 && !unchanged {
            let tex = create().texture;
            nodes::copy_frame(&mut enc, &result, &tex, stride);
            let faded = allocate();
            enc.clear_buffer(&faded, 0, None);
            dispatch(&mut enc, &faded, &tex, alpha, 0, &[]);
            faded
        } else {
            result
        };
        let result = match target {
            Target::Pixels => result,
            Target::Buffer => {
                // 呼び出し元が後から読むバッファは次のコマと共有しない。
                let out = allocate();
                enc.copy_buffer_to_buffer(&result, 0, &out, 0, size);
                dispatch(&mut enc, &out, &base, 0, 2, &[]);
                out
            }
            Target::Screen(slot) => {
                // 比較用の写しは固定する。同じ表示先の更新は同じキューで順に行う。
                let partial =
                    branch == "tiles" && slot.is_some() && previous.is_some() && alpha == 255;
                let mut display = previous
                    .filter(|_| unchanged || partial)
                    .unwrap_or_else(|| DisplayImage {
                        slot,
                        alpha,
                        pixels: allocate(),
                        texture: self.device.create_texture(&TextureDescriptor {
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
                        }),
                        copied: 0,
                    });
                display.copied = 0;
                let out = &display.pixels;
                let transfer = |enc: &mut CommandEncoder, x, y, w, h| {
                    let mut dst = display.texture.as_image_copy();
                    dst.origin = Origin3d { x, y, z: 0 };
                    enc.copy_buffer_to_texture(
                        TexelCopyBufferInfo {
                            buffer: out,
                            layout: TexelCopyBufferLayout {
                                offset: (u64::from(y) * u64::from(stride) + u64::from(x)) * 4,
                                bytes_per_row: Some(stride * 4),
                                ..Default::default()
                            },
                        },
                        dst,
                        Extent3d {
                            width: w,
                            height: h,
                            depth_or_array_layers: 1,
                        },
                    );
                    u64::from(w) * u64::from(h) * 4
                };
                if partial {
                    for &tile in &changed {
                        let x = tile as u32 * SIDE;
                        let y = (tile >> 32) as u32 * SIDE;
                        let w = SIDE.min(width - x);
                        let h = SIDE.min(height - y);
                        for row in y..y + h {
                            let offset = (u64::from(row) * u64::from(stride) + u64::from(x)) * 4;
                            let bytes = u64::from(w) * 4;
                            enc.copy_buffer_to_buffer(&result, offset, out, offset, bytes);
                            display.copied += bytes;
                        }
                        let mut params = parameters(0, 2, &[]);
                        params[12..16].copy_from_slice(&(x | (y << 16)).to_le_bytes());
                        let group = bind(&params, &base, out);
                        let mut pass = enc.begin_compute_pass(&Default::default());
                        pass.set_pipeline(&self.pipeline);
                        pass.set_bind_group(0, &group, &[0]);
                        pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
                        #[cfg(feature = "replay")]
                        if measuring.is_some() {
                            dispatches.set(dispatches.get() + 1);
                        }
                        drop(pass);
                        display.copied += transfer(&mut enc, x, y, w, h);
                    }
                } else if !unchanged {
                    enc.copy_buffer_to_buffer(&result, 0, out, 0, size);
                    dispatch(&mut enc, out, &base, 0, 2, &[]);
                    display.copied += transfer(&mut enc, 0, 0, width, height);
                    display.copied += size;
                }
                let pixels = display.pixels.clone();
                images.display = Some(display);
                pixels
            }
        };
        self.images.replace(images);
        #[cfg(feature = "replay")]
        if let Some(stamp) = work.as_ref().and_then(|w| w.timestamp.as_ref()) {
            stamp.end(d, &mut enc);
        }
        let commands = enc.finish();
        #[cfg(feature = "replay")]
        let submitted = start.map(|_| std::time::Instant::now());
        q.submit([commands]);
        #[cfg(feature = "replay")]
        if let (Some(start), Some(region), Some(submitted), Some(mut work)) =
            (start, region, submitted, work)
        {
            work.submit = submitted.elapsed();
            work.send_cpu = work
                .send_cpu
                .zip(theo_core::priority::cpu_ms())
                .map(|(a, b)| b - a);
            if let Some(stamp) = &work.timestamp {
                stamp.collect(q);
            }
            work.dispatches = dispatches.get();
            brush::record(
                q,
                submitted,
                region,
                submitted.duration_since(start) - region + work.submit,
                work,
                branch,
            );
        }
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
    fn motion_path_pixels() {
        use theo_core::{Op, Value};
        let r = Renderer::new().unwrap();
        let mut e = Editor::new(Project::new("道筋".into(), 96, 64).unwrap());
        e.begin([20., 32.]).unwrap();
        e.finish(false);
        let id = e.project().layers()[0].uid();
        let before = r.frame(e.project(), 0.).unwrap();
        e.manual(vec![Op::Set(id.at("motion.x"), Value::Number(42.))])
            .unwrap();
        let after = r.frame(e.project(), 0.).unwrap();
        let pixel = |x: usize| (32 * 96 + x) * 4..(32 * 96 + x + 1) * 4;
        assert_ne!(before[pixel(20)], before[pixel(62)]);
        assert_eq!(after[pixel(62)], before[pixel(20)]);
        assert_eq!(after[pixel(20)], before[pixel(62)]);
        r.release_images();
        assert_eq!(r.frame(e.project(), 0.).unwrap(), after);
        e.undo();
        assert_eq!(r.frame(e.project(), 0.).unwrap(), before);
    }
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
            r.release_images();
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
    fn blended_stroke_equals_full() {
        use theo_core::{Op, Value};
        let r = Renderer::new().unwrap();
        let mut e = Editor::new(Project::new("重ね".into(), 200, 150).unwrap());
        for (i, key) in ["", "blend", "clip"].into_iter().enumerate() {
            if i > 0 {
                e.edit(Edit::Add("上".into())).unwrap();
                let id = e.project().layers()[i].uid();
                let value = if key == "clip" {
                    Value::Bool(true)
                } else {
                    Value::Choice("Multiply".into())
                };
                e.manual(vec![Op::Set(id.at(key), value)]).unwrap();
            }
            e.workspace().brush.color = [80 * i as u8, 200, 90];
            e.begin([10., 40. * i as f32 + 10.]).unwrap();
            e.line([190., 140.]).unwrap();
            e.finish(false);
        }
        r.frame(e.project(), 0.).unwrap();
        for i in 0..4 {
            if i < 3 {
                e.workspace().selected = e.project().layers()[i].id;
                e.begin([30. + 50. * i as f32, 30.]).unwrap();
                e.finish(false);
            } else {
                e.undo();
            }
            let cached = r.frame(e.project(), 0.).unwrap();
            r.release_images();
            assert_eq!(cached, r.frame(e.project(), 0.).unwrap());
            for (n, px) in cached.as_chunks::<4>().0.iter().enumerate().step_by(97) {
                let expected = (px[3] > 0).then_some([px[0], px[1], px[2]]);
                assert_eq!(e.project().sample(n as u32 % 200, n as u32 / 200), expected);
            }
        }
    }
    fn read_texture(r: &Renderer, tex: &Texture) -> Vec<u8> {
        let pitch = tex.width().next_multiple_of(64) * 4;
        let buf = r.device.create_buffer(&BufferDescriptor {
            label: None,
            size: u64::from(pitch) * u64::from(tex.height()),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = r.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            tex.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buf,
                layout: TexelCopyBufferLayout {
                    bytes_per_row: Some(pitch),
                    ..Default::default()
                },
            },
            tex.size(),
        );
        r.queue.submit([enc.finish()]);
        buf.slice(..).map_async(MapMode::Read, |s| s.unwrap());
        r.device.poll(PollType::wait_indefinitely()).unwrap();
        let bytes = buf.slice(..).get_mapped_range().unwrap();
        bytes
            .chunks_exact(pitch as usize)
            .flat_map(|row| row[..tex.width() as usize * 4].iter().copied())
            .collect::<Vec<_>>()
    }

    #[test]
    fn live_strokes_copy_only_changed_tiles_and_keep_other_view_intact() {
        let r = Renderer::new().unwrap();
        let reference = Renderer::init(r.device.clone(), r.queue.clone());
        let mut e = Editor::new(Project::new("筆".into(), 173, 103).unwrap());
        e.workspace().brush.color = [215, 31, 99];
        e.workspace().brush.opacity = 113;
        let show = |p: &Project, slot| {
            r.texture(p, p.selected_stage(), 0.0.into(), false, Some(slot))
                .unwrap()
        };
        let copied = || r.images.borrow().display.as_ref().unwrap().copied;
        // 従来の全画面の変換結果から行末の余白を外す。
        let full = |p: &Project| {
            reference.release_images();
            let (w, _) = p.size();
            let buf = reference.submit(p, 0.).unwrap();
            reference
                .read_pixels(&buf)
                .unwrap()
                .chunks_exact(w.next_multiple_of(64) as usize * 4)
                .flat_map(|row| row[..w as usize * 4].iter().copied())
                .collect::<Vec<_>>()
        };
        let first = r.screen(e.project(), 0.).unwrap();
        r.bind_screen(&first, 1);
        let before = read_texture(&r, &first);
        assert_eq!(before, full(e.project()));
        show(e.project(), 1);
        assert_eq!(copied(), 0);
        e.begin([32., 32.]).unwrap();
        e.finish(false);
        let a = show(e.project(), 1);
        assert_eq!(copied(), 2 * 64 * 64 * 4);
        let painted = read_texture(&r, &a);
        assert_ne!(painted, before);
        assert_eq!(painted, full(e.project()));
        // もう一方を表示した後も、先の絵を読み戻せる。
        show(e.project(), 2);
        e.begin([151., 83.]).unwrap();
        e.finish(false);
        show(e.project(), 2);
        assert_eq!(copied(), 2 * (173 - 128) * (103 - 64) * 4);
        e.begin([94., 32.]).unwrap();
        e.finish(false);
        let b = show(e.project(), 2);
        assert_eq!(copied(), 2 * 64 * 64 * 4);
        let pixels = read_texture(&r, &b);
        let expected = full(e.project());
        assert_eq!(pixels, expected);
        assert_eq!(read_texture(&r, &a), painted);
        let small = |bytes| {
            let image = image::RgbaImage::from_raw(173, 103, bytes).unwrap();
            image::imageops::resize(&image, 67, 40, image::imageops::FilterType::Triangle)
        };
        assert_eq!(small(pixels), small(expected));
        e.undo();
        assert_eq!(read_texture(&r, &show(e.project(), 2)), full(e.project()));
        let raw = r.frame(e.project(), 0.).unwrap();
        let mut decoded = vec![0; raw.len()];
        png::Decoder::new(std::io::Cursor::new(png(e.project(), 0.).unwrap()))
            .read_info()
            .unwrap()
            .next_frame(&mut decoded)
            .unwrap();
        assert_eq!(decoded, raw);
    }

    #[test]
    fn replacing_layers_and_resizing_does_not_leave_old_screen_pixels() {
        let r = Renderer::new().unwrap();
        let mut e = Editor::new(Project::new("描き直し".into(), 101, 79).unwrap());
        let show = |p: &Project| {
            let tex = r
                .texture(p, p.selected_stage(), 0.0.into(), true, Some(1))
                .unwrap();
            read_texture(&r, &tex)
        };
        let blank = show(e.project());
        e.edit(Edit::Add("色".into())).unwrap();
        e.begin([35., 40.]).unwrap();
        e.finish(false);
        assert_ne!(show(e.project()), blank);
        e.edit(Edit::Delete).unwrap();
        assert_eq!(show(e.project()), blank);
        e.undo();
        let restored = show(e.project());
        assert_ne!(restored, blank);
        let smaller = Project::new("小".into(), 73, 41).unwrap();
        assert_eq!(show(&smaller), r.frame(&smaller, 0.).unwrap());
        assert_eq!(show(e.project()), restored);
        r.release_images();
        assert_eq!(show(e.project()), restored);
    }

    #[test]
    fn screen_stroke_and_undo_equal_full_at_edges() {
        let r = Renderer::new().unwrap();
        let mut e = Editor::new(Project::new("線".into(), 131, 99).unwrap());
        e.edit(Edit::Add("上".into())).unwrap();
        let read = |p: &Project, time: f64, draft| {
            let tex = r
                .screen_quality(p, p.selected_stage(), time.into(), draft)
                .unwrap();
            read_texture(&r, &tex)
        };
        let before = read(e.project(), 0., false);
        e.workspace().brush.color = [70, 130, 180];
        e.begin([2., 3.]).unwrap();
        e.line([130., 98.]).unwrap();
        e.finish(false);
        for (time, draft) in [(0., false), (1., true), (1., false)] {
            let stroke = read(e.project(), time, draft);
            assert_ne!(stroke, before);
            r.release_images();
            assert_eq!(stroke, read(e.project(), time, draft));
        }
        e.undo();
        assert_eq!(before, read(e.project(), 0., false));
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
