use super::*;
use gltf::{
    Gltf,
    animation::{Interpolation, util::ReadOutputs},
    material::AlphaMode,
    mesh::Mode,
};
use std::panic::{AssertUnwindSafe, catch_unwind};
#[derive(Default)]
pub struct Model {
    pub(super) parts: Vec<Part>,
    pub warnings: Vec<String>,
}
pub(super) fn decode(bytes: &[u8]) -> Option<Arc<image::RgbaImage>> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 << 20);
    reader.limits(limits);
    Some(Arc::new(reader.decode().ok()?.into_rgba8()))
}
impl Model {
    pub fn len(&self) -> usize {
        self.parts.len()
    }
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }
    /// clip は0から始まる。時刻は秒で、範囲外は端の姿勢を保つ。
    pub fn read(bytes: &[u8], clip: usize, time: f32) -> Self {
        let mut out = Self::default();
        if !matches!(
            catch_unwind(AssertUnwindSafe(|| out.load(bytes, clip, time))),
            Ok(Some(()))
        ) {
            out.warnings.push("GLB を読み取れませんでした".into())
        }
        out
    }
    fn load(&mut self, bytes: &[u8], clip: usize, time: f32) -> Option<()> {
        if !bytes.starts_with(b"glTF") {
            return None;
        }
        let file = Gltf::from_slice_without_validation(bytes).ok()?;
        self.warnings
            .extend(file.extensions_used().map(str::to_owned));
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
                    self.warnings
                        .push(format!("画像 {} {}", img.index(), img.name().unwrap_or("")))
                }
                loaded
            })
            .collect();
        let mut local: Vec<_> = file
            .nodes()
            .map(|n| Mat4::from_cols_array_2d(&n.transform().matrix()))
            .collect();
        if let Some(animation) = file.animations().nth(clip) {
            for ch in animation.channels() {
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
                        _ => return None,
                    }
                    *m = Mat4::from_scale_rotation_translation(scale, rotation, pos);
                    Some(())
                }));
                if !matches!(result, Ok(Some(()))) {
                    self.warnings.push(format!(
                        "動き {} / {}",
                        animation.name().unwrap_or(""),
                        ch.index()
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
                    let indices: Vec<_> = reader.read_indices().map_or_else(
                        || (0..pos.len() as u32).collect(),
                        |i| i.into_u32().collect(),
                    );
                    if !indices.len().is_multiple_of(3)
                        || indices.is_empty()
                        || pos.iter().any(|p| !p.is_finite())
                    {
                        return None;
                    }
                    let mut vertices = Vec::with_capacity(indices.len());
                    for face in indices.as_chunks::<3>().0 {
                        let [a, b, c] = [face[0], face[1], face[2]].map(|j| j as usize);
                        let flat = (*pos.get(b)? - *pos.get(a)?)
                            .cross(*pos.get(c)? - pos[a])
                            .normalize_or_zero();
                        for i in [a, b, c] {
                            vertices.push(shape::vertex(
                                pos[i],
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
                        "部品 {} / {}",
                        mesh.name().or(node.name()).unwrap_or(""),
                        prim.index()
                    )),
                }
            }
        }
        Some(())
    }
}
