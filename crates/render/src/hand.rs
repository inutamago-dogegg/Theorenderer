use super::*;
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
pub const BLUR: &str = include_str!("blur.hlsl");
pub const GLASS: &str = include_str!("glass.hlsl");
pub const MATERIAL: &str = "float4 paint(float2 uv) {\n uv += 0.5 - paintPoint;\n float v=sin(18*uv.x+6*sin(8*uv.y+seconds)+x);\n return paintColor * float4(0.4+0.3*v,0.3,0.6-0.3*v,1);\n}";
pub struct Picture<'a> {
    pub size: (u32, u32),
    pub image: &'a [u8],
    pub background: &'a [u8],
    pub depth: &'a [f32],
    pub input: f32,
    pub seconds: f32,
}
fn shader_source(source: &str) -> Result<String> {
    if source.len() > 65536 {
        return Err(Error::other("関数を64 KiB以内にしてください。"));
    }
    // DXC にループ展開を要求し、展開不能の診断もエラーにする。
    for (i, line) in source.lines().enumerate() {
        if line.contains(['#', '\\', '"', ':'])
            || line
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .any(|t| {
                    matches!(
                        t,
                        "pixels"
                            | "inputs"
                            | "register"
                            | "asm"
                            | "while"
                            | "do"
                            | "cbuffer"
                            | "tbuffer"
                            | "groupshared"
                    ) || t.starts_with("RW")
                        || t.contains("Texture")
                        || t.contains("Buffer")
                })
        {
            return Err(Error::other(format!(
                "{}行目。画像は imageAt、反復は回数を決めた for を使ってください。",
                i + 1
            )));
        }
    }
    let mut expanded = String::new();
    let mut token = String::new();
    for c in source.chars().chain(std::iter::once(' ')) {
        if c.is_ascii_alphanumeric() || c == '_' {
            token.push(c);
        } else {
            if token == "for" {
                expanded.push_str("[unroll] ");
            }
            expanded.push_str(&token);
            token.clear();
            expanded.push(c);
        }
    }
    Ok(format!(
        "{}\n{expanded}",
        include_str!("hand.hlsl").trim_end()
    ))
}
fn compile(dir: &Path, dxc: &Path, source: &str) -> Result<Vec<u8>> {
    fs::write(dir.join("input.hlsl"), shader_source(source)?)?;
    let mut cmd = Command::new(dxc);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    #[cfg(not(windows))]
    cmd.args(["-spirv", "-fvk-t-shift", "1", "0", "-fvk-u-shift", "2", "0"]);
    let mut child = cmd
        .current_dir(dir)
        .env("TMP", dir)
        .env("TEMP", dir)
        .env("TMPDIR", dir)
        .args([
            "-E",
            "hand",
            "-T",
            "cs_6_0",
            "-WX",
            "input.hlsl",
            "-Fo",
            "result",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(fs::File::create(dir.join("errors"))?)
        .spawn()
        .map_err(|e| {
            Error::other(format!(
                "DXCを起動できません。dxcの場所を確認してください。{e}"
            ))
        })?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            if status.success() {
                return fs::read(dir.join("result"));
            }
            let log = fs::read_to_string(dir.join("errors"))?;
            return Err(Error::other(format!(
                "paint.hlsl の行番号と型、括弧を確認してください。\n{log}"
            )));
        }
        if start.elapsed() > Duration::from_secs(8) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::other(
                "変換が終わりません。繰り返しを減らしてください。",
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
fn build(dxc: &Path, root: &Path, source: &str) -> Result<Vec<u8>> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let dir = root.join(format!(
        "hand-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    fs::create_dir(&dir)?;
    let result = compile(&dir, dxc, source);
    let _ = fs::remove_dir_all(dir);
    result
}
pub fn preview(source: &str, pic: Picture<'_>) -> Result<Vec<u8>> {
    Renderer::new()?.hand(&compiled(source)?, pic)
}
pub fn check(source: &str) -> Result<()> {
    compiled(source).map(drop)
}
/// アプリの隣に置く、式の変換の道具。
const DXC: &str = if cfg!(windows) {
    "dxc/bin/x64/dxc.exe"
} else {
    "dxc/bin/dxc"
};
fn compiled(source: &str) -> Result<Vec<u8>> {
    let exe = std::env::current_exe()?;
    let folder = exe
        .parent()
        .ok_or_else(|| Error::other("アプリの場所が分かりません。"))?;
    let path = DXC;
    let dxc = folder.join(path);
    #[cfg(debug_assertions)]
    let dxc = if dxc.exists() {
        dxc
    } else {
        folder.join("..").join(path)
    };
    #[cfg(debug_assertions)]
    let dxc = if dxc.exists() {
        dxc
    } else {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(path)
    };
    let root = std::env::var_os("THEORENDERER_CONFIG")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    build(&dxc, &root, source)
}
impl Renderer {
    fn hand(&self, bytes: &[u8], pic: Picture<'_>) -> Result<Vec<u8>> {
        let _turn = crate::order::background(self.cpu);
        let pipe = pipeline(&self.device, &self.layout, bytes);
        self.paint_image(&pipe, pic, &Controls::default(), 0)
    }
    fn paint_image(
        &self,
        pipe: &ComputePipeline,
        pic: Picture<'_>,
        controls: &Controls,
        mode: u32,
    ) -> Result<Vec<u8>> {
        let (w, h) = pic.size;
        let d = &self.device;
        let q = &self.queue;
        let limit = d.limits().max_texture_dimension_2d;
        if w == 0 || h == 0 || w > limit || h > limit / 3 {
            return Err(Error::other(
                "試し描きの幅か高さが装置の上限を超えています。",
            ));
        }
        let n = w as usize * h as usize;
        if pic.image.len() != 4 * n || pic.background.len() != 4 * n || pic.depth.len() != n {
            return Err(Error::other("画像と深度の大きさを揃えてください。"));
        }

        let size = Extent3d {
            width: w,
            height: h * 3,
            depth_or_array_layers: 1,
        };
        let tex = d.create_texture(&TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Uint,
            usage: TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        for (i, data) in [pic.image, pic.background, bytemuck::cast_slice(pic.depth)]
            .into_iter()
            .enumerate()
        {
            let mut dst = tex.as_image_copy();
            dst.origin.y = h * i as u32;
            q.write_texture(
                dst,
                data,
                TexelCopyBufferLayout {
                    bytes_per_row: Some(4 * w),
                    ..Default::default()
                },
                Extent3d { height: h, ..size },
            );
        }
        let result = d.create_buffer(&BufferDescriptor {
            label: None,
            size: (4 * n) as u64,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let mut enc = d.create_command_encoder(&Default::default());
        dispatch(
            d,
            &mut enc,
            &self.layout,
            pipe,
            &tex,
            &result,
            &controls.params(w, h, w, pic.input, pic.seconds, mode),
        );
        q.submit([enc.finish()]);
        self.read_pixels(&result)
    }
}

fn pipeline(d: &Device, layout: &BindGroupLayout, bytes: &[u8]) -> ComputePipeline {
    // このプロセスで固定の入口と配置から変換した結果だけを使う。
    #[cfg(windows)]
    let module = unsafe {
        d.create_shader_module_passthrough(ShaderModuleDescriptorPassthrough {
            dxil: Some(bytes.into()),
            entry_points: vec![PassthroughShaderEntryPoint {
                name: "hand".into(),
                workgroup_size: (8, 8, 1),
            }]
            .into(),
            ..Default::default()
        })
    };
    #[cfg(not(windows))]
    let module = d.create_shader_module(ShaderModuleDescriptor {
        label: None,
        source: util::make_spirv(bytes),
    });
    d.create_compute_pipeline(&ComputePipelineDescriptor {
        label: None,
        layout: Some(&d.create_pipeline_layout(&PipelineLayoutDescriptor {
            bind_group_layouts: &[Some(layout)],
            ..Default::default()
        })),
        module: &module,
        entry_point: Some("hand"),
        compilation_options: Default::default(),
        cache: None,
    })
}
fn dispatch(
    d: &Device,
    enc: &mut CommandEncoder,
    layout: &BindGroupLayout,
    pipeline: &ComputePipeline,
    tex: &Texture,
    result: &Buffer,
    params: &[u32; 16],
) {
    let [w, h, ..] = *params;
    let view = tex.create_view(&Default::default());
    let uniform = d.create_buffer_init(&util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(params),
        usage: BufferUsages::UNIFORM,
    });
    let group = d.create_bind_group(&BindGroupDescriptor {
        label: None,
        layout,
        entries: &[
            BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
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
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[0]);
        pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
    }
}
struct Controls {
    tint: [f32; 4],
    point: [f32; 2],
    strength: f32,
}
impl Default for Controls {
    fn default() -> Self {
        Self {
            tint: [1.; 4],
            point: [0.5; 2],
            strength: 1.,
        }
    }
}
impl Controls {
    fn params(&self, w: u32, h: u32, stride: u32, x: f32, time: f32, mode: u32) -> [u32; 16] {
        let mut values = [0; 16];
        values[..4].copy_from_slice(&[w, h, x.to_bits(), time.to_bits()]);
        values[4..8].copy_from_slice(&self.tint.map(f32::to_bits));
        values[8..10].copy_from_slice(&self.point.map(f32::to_bits));
        values[10..13].copy_from_slice(&[stride, self.strength.to_bits(), mode]);
        values
    }
}

struct PaintCache {
    renderer: Renderer,
    programs: HashMap<String, ComputePipeline>,
}
fn program<'a>(
    i: &Input,
    g: &'a mut Gpu,
    id: Id,
    strength: f32,
) -> Result<(&'a Renderer, ComputePipeline, Controls, f32)> {
    use theo_core::Value;
    let usage = i.project.item(id).map_err(Error::other)?;
    let def = usage.link("effect").and_then(|d| i.project.item(d).ok());
    let Some(Value::Text(source)) = def.and_then(|d| d.values.get("source")) else {
        return Err(Error::other("式が見つかりません。"));
    };
    let get = |k: &str| {
        i.frame
            .values
            .get(&id.at(k))
            .map(|v| &v.value)
            .or_else(|| usage.values.get(k))
    };
    let number = |k: &str, default: f32| {
        get(k)
            .and_then(|v| v.number().ok())
            .map_or(default, |x| x as f32)
    };
    let controls = Controls {
        tint: match get("color") {
            Some(Value::Color(c)) => c.map(|x| x as f32),
            _ => [1.; 4],
        },
        point: [number("paintU", 0.5), number("paintV", 0.5)],
        strength,
    };
    let cache = g.store(|g| PaintCache {
        renderer: Renderer::init(g.device.clone(), g.queue.clone()),
        programs: HashMap::new(),
    });
    let renderer = &cache.renderer;
    if !cache.programs.contains_key(source) {
        let bytes = compiled(source)?;
        if cache.programs.len() >= 32 {
            cache.programs.clear();
        }
        cache.programs.insert(
            source.clone(),
            pipeline(&renderer.device, &renderer.layout, &bytes),
        );
    }
    Ok((
        renderer,
        cache.programs[source].clone(),
        controls,
        number("paintX", 0.),
    ))
}
pub(super) fn apply(
    i: &Input,
    g: &mut Gpu,
    id: Id,
    strength: f32,
    src: &Buffer,
    dst: &Buffer,
    stride: u32,
) -> Result<()> {
    let (renderer, pipe, controls, x) = program(i, g, id, strength)?;
    let layout = renderer.layout.clone();
    let (w, h) = i.project.size();
    if h > g.device.limits().max_texture_dimension_2d / 2 {
        return Err(Error::other(
            "式を掛ける画像の高さが装置の上限を超えています。",
        ));
    }
    let size = Extent3d {
        width: w,
        height: h,
        depth_or_array_layers: 1,
    };
    let tex = g.device.create_texture(&TextureDescriptor {
        label: None,
        size: Extent3d {
            height: h * 2,
            ..size
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Uint,
        usage: TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    for y in [0, h] {
        let mut dest = tex.as_image_copy();
        dest.origin.y = y;
        g.encoder.copy_buffer_to_texture(
            TexelCopyBufferInfo {
                buffer: src,
                layout: TexelCopyBufferLayout {
                    bytes_per_row: Some(4 * stride),
                    ..Default::default()
                },
            },
            dest,
            size,
        );
    }
    let params = controls.params(
        w,
        h,
        stride,
        x,
        i.frame.time.seconds() as f32,
        if i.project
            .item(id)
            .is_ok_and(|item| item.link("layer").is_some())
        {
            3
        } else {
            1
        },
    );
    dispatch(g.device, g.encoder, &layout, &pipe, &tex, dst, &params);
    Ok(())
}
pub(super) fn material(
    i: &Input,
    g: &mut Gpu,
    id: Id,
    strength: f32,
    base: Option<&image::RgbaImage>,
) -> Result<image::RgbaImage> {
    let (renderer, pipe, controls, x) = program(i, g, id, strength)?;
    let (w, h) = i.project.size();
    let blank;
    let resized;
    let image = if let Some(tex) = base {
        resized = image::imageops::resize(tex, w, h, image::imageops::FilterType::Triangle);
        resized.as_raw()
    } else {
        blank = vec![255; w as usize * h as usize * 4];
        &blank
    };
    let out = renderer.paint_image(
        &pipe,
        Picture {
            size: (w, h),
            image,
            background: image,
            depth: &vec![0.5; image.len() / 4],
            input: x,
            seconds: i.frame.time.seconds() as f32,
        },
        &controls,
        1,
    )?;
    image::RgbaImage::from_raw(w, h, out).ok_or_else(|| Error::other("材質を描けません。"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diagnostics_start_at_the_first_user_line() {
        let code = shader_source("float4 paint(float2 uv){\nreturn missing;\n}").unwrap();
        let (_, body) = code.split_once("#line 1 \"paint.hlsl\"\n").unwrap();
        assert_eq!(body.lines().nth(1), Some("return missing;"));
        assert_eq!(shader_source(BLUR).unwrap().matches("[unroll]").count(), 2);
        assert!(
            shader_source("\nwhile(true) {}")
                .unwrap_err()
                .to_string()
                .contains("2行目")
        );
    }
    #[test]
    #[cfg_attr(
        not(has_dxc),
        ignore = "SKIP: node tests/dxc.mjs で DXC を取得してください"
    )]
    fn hand_images() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .canonicalize()
            .unwrap();
        let dxc = root.join(DXC);
        let r = Renderer::new().unwrap();
        let mut mask = vec![0u8; 256 * 128 * 4];
        for y in 24..104 {
            for x in 40..216 {
                if x < 54
                    || (94..108).contains(&x)
                    || (x < 108 && (57..71).contains(&y))
                    || (146..160).contains(&x)
                    || (x >= 125 && !(38..90).contains(&y))
                {
                    mask[(y * 256 + x) * 4 + 3] = 255;
                }
            }
        }
        let depth = vec![0.5; 256 * 128];
        let draw = |name: &str, src: &str, img: &[u8], bg: &[u8]| {
            let code = build(&dxc, &root, src).unwrap();
            let out = r
                .hand(
                    &code,
                    Picture {
                        size: (256, 128),
                        image: img,
                        background: bg,
                        depth: &depth,
                        input: 5.,
                        seconds: 0.,
                    },
                )
                .unwrap();
            image::save_buffer(
                root.join(format!("hand-{name}.png")),
                &out,
                256,
                128,
                image::ColorType::Rgba8,
            )
            .unwrap();
            out
        };
        let bg = draw("material", MATERIAL, &mask, &mask);
        assert_ne!(bg[..4], bg[64..68]);
        let blur = draw("blur", BLUR, &bg, &bg);
        assert_ne!(blur, bg);
        // 作例は x=5 の間隔で縦横5点ずつ読む。端の画素も含めて照合する。
        for (x, y) in [(0i32, 0i32), (64, 72), (255, 127)] {
            let mut sum = [0u32; 4];
            for j in -2..=2 {
                for i in -2..=2 {
                    let px = (x + i * 5).clamp(0, 255);
                    let py = (y + j * 5).clamp(0, 127);
                    let start = ((py * 256 + px) * 4) as usize;
                    for (channel, total) in sum.iter_mut().enumerate() {
                        *total += u32::from(bg[start + channel]);
                    }
                }
            }
            let start = ((y * 256 + x) * 4) as usize;
            assert_eq!(blur[start..start + 4], sum.map(|v| ((v + 12) / 25) as u8));
        }
        let glass = draw("glass", GLASS, &mask, &bg);
        assert_eq!(glass[..4], bg[..4]);
        assert_ne!(glass, bg);
        for (i, alpha) in mask.iter().skip(3).step_by(4).enumerate() {
            let pixel = 4 * i..4 * i + 4;
            if *alpha == 0 {
                assert_eq!(glass[pixel.clone()], bg[pixel]);
            } else {
                // 作例の緑は背景の一定値から水色側へ寄る。
                assert!(glass[4 * i + 1] > bg[4 * i + 1]);
            }
        }
        let err = build(&dxc, &root, "float4 paint(float2 uv){\nreturn missing;\n}").unwrap_err();
        assert!(err.to_string().contains("paint.hlsl:2"));
    }
}
