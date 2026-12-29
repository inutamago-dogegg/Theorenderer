use super::*;
use gltf::{
    animation::{Interpolation, util::ReadOutputs},
    material::AlphaMode,
    mesh::Mode,
};
use std::panic::{AssertUnwindSafe, catch_unwind};
mod compressed;
pub mod mix;
mod morph;
#[derive(Clone, Default)]
pub struct ModelInfo {
    pub clips: Vec<(String, f32)>,
    pub warnings: Vec<String>,
}
#[derive(Clone, Default)]
pub struct Model {
    pub clips: Vec<(String, f32)>,
    pub(super) parts: Vec<Part>,
    pub warnings: Vec<String>,
}
pub(super) fn decode(bytes: &[u8]) -> Option<Arc<image::RgbaImage>> {
    Some(Arc::new(read_image(bytes).ok()?.into_rgba8()))
}
pub(super) fn read_image(bytes: &[u8]) -> std::io::Result<image::DynamicImage> {
    use std::io::Error;
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 << 20);
    reader.limits(limits);
    if reader.format() == Some(image::ImageFormat::Hdr) {
        use image::ImageDecoder;
        let decoder = image::codecs::hdr::HdrDecoder::new(reader.into_inner()).map_err(|_| {
            Error::other("HDR画像の先頭を読み取れません。別の画像を選んでください。")
        })?;
        let (w, h) = decoder.dimensions();
        if w == 0
            || h == 0
            || w > 8192
            || h > 8192
            || u64::from(w) * u64::from(h) > (128 << 20) / 16
        {
            return Err(Error::other(
                "環境画像が大きすぎます。各辺8192 px以内、8388608画素以内の画像を選んでください。",
            ));
        }
        return catch_unwind(AssertUnwindSafe(|| {
            image::DynamicImage::from_decoder(decoder)
        }))
        .ok()
        .and_then(|v| v.ok())
        .ok_or_else(|| Error::other("環境画像のデータが壊れているか、途中で切れています。"));
    }
    reader
        .decode()
        .map_err(|_| Error::other("画像を読み込めません。別の画像を選んでください。"))
}
struct Source {
    file: gltf::Gltf,
    images: Vec<Option<Arc<image::RgbaImage>>>,
    info: ModelInfo,
}

impl Model {
    pub(super) fn cached(bytes: &[u8], clip: usize, time: f32) -> Self {
        Self::cached_pose(bytes, clip, time, false)
    }
    fn cached_pose(bytes: &[u8], clip: usize, time: f32, morph: bool) -> Self {
        use sha2::{Digest, Sha256};
        type Entry = ([u8; 32], usize, u32, Model, Option<Arc<Source>>, bool);
        thread_local! {
         static LAST: std::cell::RefCell<Option<Entry>> = const { std::cell::RefCell::new(None) };
        }
        let key: [u8; 32] = Sha256::digest(bytes).into();
        LAST.with(|slot| {
            if let Some((hash, index, t, model, _, mixed)) = &*slot.borrow()
                && *hash == key
                && *index == clip
                && *mixed == morph
                && (*t == time.to_bits() || model.clips.is_empty())
            {
                return model.clone();
            }
            let mut source = slot
                .borrow()
                .as_ref()
                .filter(|e| e.0 == key)
                .and_then(|e| e.4.clone());
            let model = Self::sample(bytes, clip, time, &mut source, morph);
            slot.replace(Some((
                key,
                clip,
                time.to_bits(),
                model.clone(),
                source,
                morph,
            )));
            model
        })
    }
    pub fn len(&self) -> usize {
        self.parts.len()
    }
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }
    /// clip は0から始まる。時刻は秒で、範囲外は端の姿勢を保つ。
    pub fn read(bytes: &[u8], clip: usize, time: f32) -> Self {
        Self::sample(bytes, clip, time, &mut None, false)
    }
    pub(super) fn morphed(bytes: &[u8], clip: usize, time: f32) -> Self {
        Self::cached_pose(bytes, clip, time, true)
    }
    fn sample(
        bytes: &[u8],
        clip: usize,
        time: f32,
        source: &mut Option<Arc<Source>>,
        morph: bool,
    ) -> Self {
        let mut out = Self::default();
        if !matches!(
            catch_unwind(AssertUnwindSafe(
                || out.load(bytes, clip, time, source, morph, None)
            )),
            Ok(Some(()))
        ) {
            out.warnings.push("GLB を読み取れませんでした".into())
        }
        out
    }
    fn prepare(&mut self, bytes: &[u8]) -> Option<Source> {
        if !bytes.starts_with(b"glTF") {
            return None;
        }
        let file = compressed::open(bytes, &mut self.warnings)?;
        self.warnings.extend(
            file.extensions_used()
                .filter(|e| *e != "EXT_meshopt_compression")
                .map(str::to_owned),
        );
        let bin = file.blob.as_deref().unwrap_or_default();
        let data = |b: gltf::Buffer<'_>| {
            (b.index() == 0 && matches!(b.source(), gltf::buffer::Source::Bin)).then_some(bin)
        };
        for a in file.accessors() {
            if a.count() > 4_000_000 || a.count() == 0 || a.offset() > bin.len() {
                return None;
            }
        }
        let images: Vec<_> = file
            .images()
            .map(|img| {
                let loaded = catch_unwind(|| match img.source() {
                    gltf::image::Source::View { view, .. } => decode(
                        data(view.buffer())?
                            .get(view.offset()..view.offset().checked_add(view.length())?)?,
                    ),
                    _ => None,
                })
                .ok()
                .flatten();
                if loaded.is_none() {
                    self.warnings.push(format!(
                        "画像 {} {}",
                        img.index() + 1,
                        img.name().unwrap_or("")
                    ))
                }
                loaded
            })
            .collect();
        for animation in file.animations() {
            let title = animation
                .name()
                .filter(|n| !n.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("動き {}", animation.index() + 1));
            let end = catch_unwind(|| {
                animation
                    .channels()
                    .filter_map(|ch| ch.reader(data).read_inputs()?.last())
                    .filter(|v| v.is_finite())
                    .fold(0_f32, f32::max)
            })
            .unwrap_or_default();
            self.clips.push((title, end));
        }
        Some(Source {
            file,
            images,
            info: ModelInfo {
                clips: self.clips.clone(),
                warnings: self.warnings.clone(),
            },
        })
    }
    fn load(
        &mut self,
        bytes: &[u8],
        clip: usize,
        time: f32,
        source: &mut Option<Arc<Source>>,
        morph: bool,
        mix: Option<(&theo_core::motion_mix::Mix, &Frame)>,
    ) -> Option<()> {
        if source.is_none() {
            *source = Some(Arc::new(self.prepare(bytes)?))
        }
        let source = source.as_ref()?;
        let file = &source.file;
        let images = &source.images;
        self.clips.clone_from(&source.info.clips);
        self.warnings.clone_from(&source.info.warnings);
        let bin = file.blob.as_deref().unwrap_or_default();
        let data = |b: gltf::Buffer<'_>| {
            (b.index() == 0 && matches!(b.source(), gltf::buffer::Source::Bin)).then_some(bin)
        };
        let mut local: Vec<_> = file
            .nodes()
            .map(|n| Mat4::from_cols_array_2d(&n.transform().matrix()))
            .collect();
        if let Some((mix, frame)) = mix {
            mix::apply(source, mix, frame, &mut local, &mut self.warnings)?;
        }
        let mut mixes = HashMap::new();
        if let Some(animation) = file.animations().nth(clip) {
            for ch in animation.channels() {
                if mix.is_some()
                    && (!morph
                        || ch.target().property() != gltf::animation::Property::MorphTargetWeights)
                {
                    continue;
                }
                let result = catch_unwind(AssertUnwindSafe(|| {
                    let r = ch.reader(data);
                    let times: Vec<_> = r.read_inputs()?.collect();
                    let hi = times
                        .partition_point(|x| *x <= time)
                        .min(times.len().checked_sub(1)?);
                    let lo = hi.saturating_sub(1);
                    let t = match ch.sampler().interpolation() {
                        Interpolation::CubicSpline => return None,
                        Interpolation::Step => {
                            if time >= times[hi] {
                                1.
                            } else {
                                0.
                            }
                        }
                        _ if lo == hi => 0.,
                        _ => ((time - times[lo]) / (times[hi] - times[lo])).clamp(0., 1.),
                    };
                    let m = local.get_mut(ch.target().node().index())?;
                    let (mut scale, mut rotation, mut pos) = m.to_scale_rotation_translation();
                    let vector = |values: Vec<[f32; 3]>| {
                        Some(Vec3::from(*values.get(lo)?).lerp(Vec3::from(*values.get(hi)?), t))
                    };
                    match r.read_outputs()? {
                        ReadOutputs::Translations(v) => pos = vector(v.collect())?,
                        ReadOutputs::Scales(v) => scale = vector(v.collect())?,
                        ReadOutputs::Rotations(v) => {
                            let v: Vec<_> = v.into_f32().collect();
                            rotation = Quat::from_array(*v.get(lo)?)
                                .slerp(Quat::from_array(*v.get(hi)?), t)
                        }
                        ReadOutputs::MorphTargetWeights(v) if morph => {
                            let weights = morph::sample(v.into_f32(), times.len(), lo, hi, t)?;
                            mixes.insert(ch.target().node().index(), weights);
                            return Some(());
                        }
                        _ => return None,
                    }
                    *m = Mat4::from_scale_rotation_translation(scale, rotation, pos);
                    Some(())
                }));
                if !matches!(result, Ok(Some(()))) {
                    self.warnings.push(format!(
                        "「{}」の動き {}（位置・回転・倍率を直線補間で書き出してください）",
                        self.clips[clip].0,
                        ch.index() + 1
                    ))
                }
            }
        }
        let scene = file.default_scene().or_else(|| file.scenes().next())?;
        let mut stack: Vec<_> = scene.nodes().map(|n| (n, Mat4::IDENTITY)).collect();
        let mut world = vec![None; local.len()];
        while let Some((node, parent)) = stack.pop() {
            let i = node.index();
            if world[i].is_some() {
                self.warnings.push(format!("親子関係 {i}"));
                continue;
            }
            let m = parent * local[i];
            world[i] = Some(m);
            stack.extend(node.children().map(|child| (child, m)));
        }
        for node in file.nodes() {
            let Some(m) = world[node.index()] else {
                continue;
            };
            let Some(mesh) = node.mesh() else { continue };
            for prim in mesh.primitives() {
                let loaded = catch_unwind(AssertUnwindSafe(|| {
                    if prim.mode() != Mode::Triangles {
                        return None;
                    }
                    let reader = prim.reader(data);
                    let mut pos: Vec<Vec3> = reader.read_positions()?.map(Vec3::from).collect();
                    let mut normals: Vec<Vec3> = reader
                        .read_normals()
                        .into_iter()
                        .flatten()
                        .map(Vec3::from)
                        .collect();
                    let mut transform = m;
                    if morph {
                        let weights = mixes
                            .get(&node.index())
                            .map(Vec::as_slice)
                            .or_else(|| node.weights())
                            .or_else(|| mesh.weights())
                            .unwrap_or_default();
                        morph::apply(reader.read_morph_targets(), weights, &mut pos, &mut normals)?;
                    }
                    if let Some(skin) = node.skin() {
                        let bind: Vec<_> = skin
                            .reader(data)
                            .read_inverse_bind_matrices()
                            .into_iter()
                            .flatten()
                            .map(|x| Mat4::from_cols_array_2d(&x))
                            .collect();
                        let joints: Vec<_> = skin
                            .joints()
                            .enumerate()
                            .map(|(i, n)| {
                                Some(
                                    world[n.index()]?
                                        * bind.get(i).copied().unwrap_or(Mat4::IDENTITY),
                                )
                            })
                            .collect::<Option<_>>()?;
                        let mut indices = reader.read_joints(0)?.into_u16();
                        let mut weights = reader.read_weights(0)?.into_f32();
                        for (i, p) in pos.iter_mut().enumerate() {
                            let mut matrix = Mat4::ZERO;
                            for (index, w) in indices.next()?.into_iter().zip(weights.next()?) {
                                if w > 0. {
                                    matrix += *joints.get(index as usize)? * w
                                }
                            }
                            *p = matrix.transform_point3(*p);
                            if let Some(n) = normals.get_mut(i) {
                                *n = matrix
                                    .inverse()
                                    .transpose()
                                    .transform_vector3(*n)
                                    .normalize_or_zero()
                            }
                        }
                        transform = Mat4::IDENTITY;
                    }
                    let mat = prim.material();
                    let pbr = mat.pbr_metallic_roughness();
                    let tex = pbr.base_color_texture();
                    let uv: Vec<_> = reader
                        .read_tex_coords(tex.as_ref().map_or(0, |t| t.tex_coord()))
                        .map(|t| t.into_f32().collect())
                        .unwrap_or_default();
                    let image = tex
                        .and_then(|t| images.get(t.texture().source().index()).cloned().flatten());
                    let indices: Vec<_> = if prim.indices().is_some() {
                        reader.read_indices()?.into_u32().collect()
                    } else {
                        (0..pos.len() as u32).collect()
                    };
                    if !indices.len().is_multiple_of(3)
                        || indices.is_empty()
                        || pos.iter().any(|p| !p.is_finite())
                    {
                        return None;
                    }
                    let mut vertices = Vec::with_capacity(indices.len());
                    for face in indices.as_chunks::<3>().0 {
                        let [a, b, c] = [face[0], face[1], face[2]].map(|j| j as usize);
                        let flat = if normals.len() == pos.len() {
                            Vec3::ZERO
                        } else {
                            (*pos.get(b)? - *pos.get(a)?)
                                .cross(*pos.get(c)? - pos[a])
                                .normalize_or_zero()
                        };
                        for i in [a, b, c] {
                            vertices.push(shape::vertex(
                                *pos.get(i)?,
                                normals.get(i).copied().unwrap_or(flat),
                                uv.get(i).copied().unwrap_or_default(),
                            ))
                        }
                    }
                    let mut color = Vec4::from_array(pbr.base_color_factor());
                    if mat.alpha_mode() == AlphaMode::Opaque {
                        color.w = 1.
                    }
                    let cutoff = if mat.alpha_mode() == AlphaMode::Mask {
                        mat.alpha_cutoff().unwrap_or(0.5)
                    } else {
                        0.
                    };
                    let lookup =
                        |t: gltf::Texture<'_>| images.get(t.source().index()).cloned().flatten();
                    Some(Part {
                        maps: [
                            mat.normal_texture().and_then(|t| lookup(t.texture())),
                            pbr.metallic_roughness_texture()
                                .and_then(|t| lookup(t.texture())),
                            mat.emissive_texture().and_then(|t| lookup(t.texture())),
                            mat.occlusion_texture().and_then(|t| lookup(t.texture())),
                        ],
                        glow: Vec3::from(mat.emissive_factor()),
                        world: transform,
                        mesh: Arc::new(vertices),
                        color,
                        surface: Vec4::new(
                            pbr.roughness_factor(),
                            pbr.metallic_factor(),
                            Vec3::from(mat.emissive_factor()).max_element(),
                            cutoff,
                        ),
                        image,
                        blend: mat.alpha_mode() == AlphaMode::Blend,
                        ..Default::default()
                    })
                }));
                match loaded {
                    Ok(Some(part)) => self.parts.push(part),
                    _ => self.warnings.push(format!(
                        "立体 {} {}の部品 {}",
                        mesh.index() + 1,
                        mesh.name().or(node.name()).unwrap_or(""),
                        prim.index() + 1
                    )),
                }
            }
        }
        Some(())
    }
}
