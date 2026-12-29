//! 試験と操作の台本で使う、自作の素材。

// 自作の夕景。描き直しでは手前の山を残し、雲を月の下に足す。
pub(super) fn evening(changed: bool) -> Vec<u8> {
    fn block(out: &mut Vec<u8>, bytes: &[u8]) {
        out.extend((bytes.len() as u32).to_be_bytes());
        out.extend(bytes);
    }
    let mut file = b"8BPS\0\x01\0\0\0\0\0\0\0\x03".to_vec();
    file.extend(100u32.to_be_bytes());
    file.extend(160u32.to_be_bytes());
    file.extend([0, 8, 0, 3]);
    file.extend([0; 8]);
    let mut info = vec![0, 3];
    let mut pixels = vec![];
    for (id, name) in [
        (1u32, "夕空"),
        if changed { (4, "雲") } else { (2, "山") },
        (3, "月"),
    ] {
        for n in [0u32, 0, 100, 160] {
            info.extend(n.to_be_bytes());
        }
        info.extend(4u16.to_be_bytes());
        for channel in [0i16, 1, 2, -1] {
            info.extend(channel.to_be_bytes());
            info.extend(16002u32.to_be_bytes());
            pixels.extend([0, 0]);
            for y in 0i32..100 {
                for x in 0i32..160 {
                    let color: [u8; 4] = match id {
                        1 => [65 + (y * 18 / 10) as u8, 66 + y as u8, 135, 255],
                        2 => [
                            32,
                            40,
                            71,
                            if y > 55 + (x - 40).abs() / 3 || y > 63 + (x - 128).abs() / 2 {
                                255
                            } else {
                                0
                            },
                        ],
                        3 => [
                            255,
                            if changed { 244 } else { 175 },
                            if changed { 189 } else { 88 },
                            if (x - 80).pow(2) + (y - 50).pow(2) < 17 * 17 {
                                255
                            } else {
                                0
                            },
                        ],
                        _ => [
                            255,
                            204,
                            181,
                            if (x - 44).pow(2) + 35 * (y - 37).pow(2) < 800 {
                                150
                            } else {
                                0
                            },
                        ],
                    };
                    pixels.push(color[channel.rem_euclid(4) as usize]);
                }
            }
        }
        info.extend(b"8BIMnorm");
        info.extend([255, 0, 0, 0]);
        let mut extra = vec![0; 12];
        extra.extend(b"8BIMlyid");
        block(&mut extra, &id.to_be_bytes());
        extra.extend(b"8BIMluni");
        let mut text = (name.encode_utf16().count() as u32).to_be_bytes().to_vec();
        for c in name.encode_utf16() {
            text.extend(c.to_be_bytes());
        }
        block(&mut extra, &text);
        block(&mut info, &extra);
    }
    info.extend(pixels);
    let mut section = vec![];
    block(&mut section, &info);
    section.extend([0; 4]);
    block(&mut file, &section);
    file
}

pub(super) fn rig_glb(with_extension: bool, walk: bool) -> Vec<u8> {
    let mut data: Vec<u8> = [0., 0., 0., 1., 0., 0., 0., 1., 0.]
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect();
    data.extend([0; 12]);
    for _ in 0..3 {
        data.extend([1., 0., 0., 0.].into_iter().flat_map(f32::to_le_bytes));
    }
    data.extend(
        [0., 4., 0., 0., 0., 1., 0., 0., 0., 0., 0., 0., 1., 0.]
            .into_iter()
            .flat_map(f32::to_le_bytes),
    );
    let mut json = serde_json::json!({
    "asset":{"version":"2.0"},"scenes":[{"nodes":[0,1]}],"nodes":[{"mesh":0,"skin":0},{}],
    "skins":[{"joints":[1]}],"meshes":[{"primitives":[{"attributes":{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2}}]}],
    "buffers":[{"byteLength":data.len()}],"bufferViews":[],"accessors":[],"animations":[]
    });
    for (i, (offset, len, kind, count)) in [
        (0, 36, "VEC3", 3),
        (36, 12, "VEC4", 3),
        (48, 48, "VEC4", 3),
        (96, 8, "SCALAR", 2),
        (104, 24, "VEC3", 2),
        (128, 24, "VEC3", 2),
    ]
    .into_iter()
    .enumerate()
    {
        json["bufferViews"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"buffer":0,"byteOffset":offset,"byteLength":len}));
        json["accessors"].as_array_mut().unwrap().push(serde_json::json!({"bufferView":i,"componentType":if i==1{5121}else{5126},"count":count,"type":kind}));
    }
    if with_extension {
        json["extensionsUsed"] = serde_json::json!(["KHR_materials_unlit"]);
        json["materials"] = serde_json::json!([{"extensions":{"KHR_materials_unlit":{}}}]);
        json["meshes"][0]["primitives"][0]["material"] = serde_json::json!(0);
    }
    let titles = if walk {
        ["歩く", "手を振る"]
    } else {
        ["横へ", "上へ"]
    };
    for (i, title) in titles.into_iter().enumerate() {
        json["animations"].as_array_mut().unwrap().push(serde_json::json!({"name":title,"samplers":[{"input":3,"output":4+i}],"channels":[{"sampler":0,"target":{"node":1,"path":"translation"}}]}));
    }
    if walk {
        json["nodes"][1] = serde_json::json!({"name":"腰","children":[2]});
        json["nodes"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"name":"手"}));
        json["skins"][0]["joints"] = serde_json::json!([1, 2]);
        data[44] = 1;
        json["animations"][1]["channels"][0]["target"]["node"] = serde_json::json!(2);
    }
    let mut json = serde_json::to_vec(&json).unwrap();
    json.resize(json.len().next_multiple_of(4), 32);
    let mut out: Vec<_> = [
        0x46546c67,
        2,
        (28 + json.len() + data.len()) as u32,
        json.len() as u32,
        0x4e4f534a,
    ]
    .into_iter()
    .flat_map(u32::to_le_bytes)
    .collect();
    out.extend(json);
    out.extend(
        [data.len() as u32, 0x004e4942]
            .into_iter()
            .flat_map(u32::to_le_bytes),
    );
    out.extend(data);
    out
}

/// 四つのコマを縦横に並べた絵。
#[cfg(feature = "replay")]
pub(super) fn sheet() -> Vec<u8> {
    let (w, h) = (640u32, 480u32);
    let mut pixels = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let frame = x / 320 + 2 * (y / 240);
            let (dx, dy) = ((x % 320) as i32 - 160, (y % 240) as i32 - 120);
            let radius = 30 + 22 * frame as i32;
            pixels.extend(if dx * dx + dy * dy < radius * radius {
                [246, 178 - 24 * frame as u8, 90, 255]
            } else {
                [0; 4]
            });
        }
    }
    let mut out = vec![];
    let mut encoder = png::Encoder::new(&mut out, w, h);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    out
}
/// 二秒の低い音。後半だけ強くなる。
#[cfg(feature = "replay")]
pub(super) fn tone() -> Vec<u8> {
    let count = 16000u32;
    let mut data = b"RIFF".to_vec();
    data.extend((36 + count).to_le_bytes());
    data.extend(b"WAVEfmt ");
    data.extend(16u32.to_le_bytes());
    data.extend([1, 0, 1, 0]);
    data.extend(8000u32.to_le_bytes());
    data.extend(8000u32.to_le_bytes());
    data.extend([1, 0, 8, 0]);
    data.extend(b"data");
    data.extend(count.to_le_bytes());
    data.extend((0..count).map(|i| {
        let level = if i < 8000 { 6. } else { 50. };
        (128. + (i as f32 * 0.17).sin() * level) as u8
    }));
    data
}
