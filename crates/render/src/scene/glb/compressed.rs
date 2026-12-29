use gltf::{Document, Gltf, binary::Glb};
use meshopt::ffi::*;
use serde_json::Value;

const EXT: &str = "EXT_meshopt_compression";

pub(super) fn open(bytes: &[u8], warnings: &mut Vec<String>) -> Option<Gltf> {
    let raw = Glb::from_slice(bytes).ok()?;
    if !raw.json.windows(EXT.len()).any(|w| w == EXT.as_bytes()) {
        return Gltf::from_slice_without_validation(bytes).ok();
    }
    let mut root: Value = serde_json::from_slice(&raw.json).ok()?;
    let mut bin = raw.bin?.into_owned();
    let initial = bin.len();
    for (i, v) in root["bufferViews"].as_array_mut()?.iter_mut().enumerate() {
        let Some(ext) = v["extensions"].get(EXT) else {
            continue;
        };
        let len = usize::try_from(v["byteLength"].as_u64()?).ok()?;
        let available = (512usize << 20).saturating_sub(bin.len() - initial);
        if let Some(data) = decode(ext, &bin[..initial], len, available) {
            let offset = bin.len().next_multiple_of(4);
            bin.resize(offset, 0);
            bin.extend(data);
            v["buffer"] = 0.into();
            v["byteOffset"] = offset.into();
        } else {
            warnings.push(format!("圧縮した部分 {}（meshopt）", i + 1));
        }
    }
    root["buffers"][0]["byteLength"] = bin.len().into();
    Some(Gltf {
        document: Document::from_json_without_validation(serde_json::from_value(root).ok()?),
        blob: Some(bin),
    })
}

fn decode(ext: &Value, bin: &[u8], len: usize, available: usize) -> Option<Vec<u8>> {
    let number = |k: &str| usize::try_from(ext[k].as_u64()?).ok();
    let count = number("count")?;
    let stride = number("byteStride")?;
    let start = if ext.get("byteOffset").is_some() {
        number("byteOffset")?
    } else {
        0
    };
    let src = bin.get(start..start.checked_add(number("byteLength")?)?)?;
    if number("buffer")? != 0
        || count == 0
        || count > 4_000_000
        || src.is_empty()
        || len > available
        || count.checked_mul(stride)? != len
    {
        return None;
    }
    let mode = ext["mode"].as_str()?;
    let decoder = match mode {
        "ATTRIBUTES" if (4..=256).contains(&stride) && stride.is_multiple_of(4) => {
            meshopt_decodeVertexBuffer
        }
        "TRIANGLES" if count.is_multiple_of(3) && matches!(stride, 2 | 4) => {
            meshopt_decodeIndexBuffer
        }
        "INDICES" if matches!(stride, 2 | 4) => meshopt_decodeIndexSequence,
        _ => return None,
    };
    let mut words = vec![0u32; len.div_ceil(4)];
    let dst = words.as_mut_ptr().cast();
    // SAFETY: 4-byte aligned output holds count * stride bytes. Each codec's
    // size constraints are checked above. Input is a separate bounded slice.
    unsafe {
        if decoder(dst, count, stride, src.as_ptr(), src.len()) != 0 {
            return None;
        }
    }
    // meshopt 0.4.1 はフィルターの宣言だけを含み、実装をリンクしない。
    match ext["filter"].as_str().unwrap_or("NONE") {
        "NONE" => {}
        "OCTAHEDRAL" if stride == 4 => {
            for v in bytemuck::cast_slice_mut::<_, [i8; 4]>(&mut words) {
                let xyz = oct(v[0].into(), v[1].into(), v[2].into(), 127.)?;
                v[..3].copy_from_slice(&xyz.map(|x| x as i8));
            }
        }
        "OCTAHEDRAL" if stride == 8 => {
            for v in bytemuck::cast_slice_mut::<_, [i16; 4]>(&mut words) {
                let xyz = oct(v[0].into(), v[1].into(), v[2].into(), 32767.)?;
                v[..3].copy_from_slice(&xyz.map(|x| x as i16));
            }
        }
        "QUATERNION" if stride == 8 => {
            for v in bytemuck::cast_slice_mut::<_, [i16; 4]>(&mut words) {
                // 下位2ビットが省略した成分の位置。残りはその次から巡回する。
                let index = (v[3] & 3) as usize;
                let scale = std::f32::consts::FRAC_1_SQRT_2 / f32::from(v[3] | 3);
                let xyz = glam::Vec3::new(v[0].into(), v[1].into(), v[2].into()) * scale;
                let w = (1. - xyz.length_squared()).max(0.).sqrt();
                *v = xyz
                    .extend(w)
                    .to_array()
                    .map(|x| (x * 32767.).round() as i16);
                v.rotate_right(index + 1);
            }
        }
        "EXPONENTIAL" if stride.is_multiple_of(4) => {
            for word in &mut words {
                let exponent = (*word as i32) >> 24;
                let mantissa = ((*word << 8) as i32) >> 8;
                *word = (mantissa as f32 * 2_f32.powi(exponent)).to_bits();
            }
        }
        _ => return None,
    }
    Some(bytemuck::cast_slice::<u32, u8>(&words)[..len].to_vec())
}

fn oct(mut x: f32, mut y: f32, one: f32, max: f32) -> Option<[f32; 3]> {
    let z = one - x.abs() - y.abs();
    if z < 0. {
        x -= (-z).copysign(x);
        y -= (-z).copysign(y);
    }
    let normal = glam::Vec3::new(x, y, z).try_normalize()?;
    Some((normal * max).round().to_array())
}

#[test]
fn compressed_attribute_filters() {
    fn check<T: bytemuck::Pod>(filter: &str, input: T, expected: T) {
        let src = meshopt::encode_vertex_buffer(&[input]).unwrap();
        let stride = std::mem::size_of::<T>();
        let ext = serde_json::json!({"buffer":0,"byteLength":src.len(),"byteStride":stride,
            "count":1,"mode":"ATTRIBUTES","filter":filter});
        assert_eq!(
            decode(&ext, &src, stride, stride).unwrap(),
            bytemuck::bytes_of(&expected)
        );
    }
    check("OCTAHEDRAL", [7_i8, 7, 7, -1], [0, 0, -127, -1]);
    check("OCTAHEDRAL", [-31_i16, 0, 31, 9], [-32767, 0, 0, 9]);
    check("QUATERNION", [127_i16, 0, 0, 125], [0, 23170, 23170, 0]);
    check(
        "EXPONENTIAL",
        [0xffff_fffd_u32, 0x0200_0003],
        [(-1.5_f32).to_bits(), 12_f32.to_bits()],
    );
}

#[test]
fn compressed_positions() {
    let points = [[0_f32, 0., 0.], [1., 0., 0.], [0., 1., 0.]];
    let src = meshopt::encode_vertex_buffer(&points).unwrap();
    let mut ext = serde_json::json!({"buffer":0,"byteLength":src.len(),"byteStride":12,"count":3,"mode":"ATTRIBUTES"});
    assert_eq!(
        decode(&ext, &src, 36, 36).unwrap(),
        bytemuck::cast_slice::<_, u8>(&points)
    );
    assert!(decode(&ext, &src, 36, 35).is_none());
    let mut root = serde_json::json!({"asset":{"version":"2.0"},"extensionsUsed":[EXT],"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],"buffers":[{"byteLength":src.len()},{"byteLength":36}],"bufferViews":[{"buffer":1,"byteLength":36}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}]});
    root["bufferViews"][0]["extensions"][EXT] = ext.clone();
    let model = super::Model::read(&fixture(&root, &src), 0, 0.);
    assert!(model.warnings.is_empty(), "{:?}", model.warnings);
    assert_eq!(model.parts[0].mesh[1][0], 1.);
    ext["byteOffset"] = 1.into();
    assert!(decode(&ext, &src, 36, 36).is_none());

    // An unreadable index stream must not turn into an unrelated triangle.
    root["bufferViews"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"buffer":1,"byteLength":6,
        "extensions":{"EXT_meshopt_compression":{"buffer":0,"byteOffset":src.len(),
        "byteLength":10,"byteStride":2,"count":3,"mode":"TRIANGLES"}}}));
    root["accessors"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}));
    root["meshes"][0]["primitives"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"attributes":{"POSITION":0},"indices":1}));
    let model = super::Model::read(&fixture(&root, &src), 0, 0.);
    assert_eq!(model.len(), 1);
    assert!(model.warnings.iter().any(|w| w.contains("部品 2")));
}

#[cfg(test)]
pub(super) fn fixture(root: &Value, src: &[u8]) -> Vec<u8> {
    let mut json = serde_json::to_vec(root).unwrap();
    json.resize(json.len().next_multiple_of(4), 32);
    let mut data = src.to_vec();
    data.resize(data.len().next_multiple_of(4), 0);
    let mut glb: Vec<_> = [
        0x46546c67,
        2,
        (28 + json.len() + data.len()) as u32,
        json.len() as u32,
        0x4e4f534a,
    ]
    .into_iter()
    .flat_map(u32::to_le_bytes)
    .collect();
    glb.extend(json);
    glb.extend(
        [data.len() as u32, 0x004e4942]
            .into_iter()
            .flat_map(u32::to_le_bytes),
    );
    glb.extend(data);
    glb
}
