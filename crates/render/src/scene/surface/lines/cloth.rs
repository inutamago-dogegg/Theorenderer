fn cloth() -> Vec<u8> {
    let mut data = vec![];
    for x in [-1f32, -1., 0., 1., -1., 0., 0., 1., 0.] {
        data.extend(x.to_le_bytes())
    }
    data.extend([0u8, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]);
    for _ in 0..3 {
        for x in [1f32, 0., 0., 0.] {
            data.extend(x.to_le_bytes())
        }
    }
    for x in [
        0f32, 1., 0., 0., 0., 1., 0.5, 0., 0., 0.8660254, 0., 0., 0., 0., 0., 0., 0.5, 0., 0., 0.,
        1.,
    ] {
        data.extend(x.to_le_bytes())
    }
    assert_eq!(data.len(), 180);
    let mut json=br#"{
    "asset":{"version":"2.0"},"scenes":[{"nodes":[0,1]}],
    "nodes":[{"mesh":0,"skin":0},{"children":[2]},{}],"skins":[{"joints":[1,2]}],
    "animations":[{"samplers":[{"input":3,"output":4},{"input":3,"output":6}],
    "channels":[{"sampler":0,"target":{"node":2,"path":"rotation"}},{"sampler":1,"target":{"node":0,"path":"weights"}}]}],
    "meshes":[{"weights":[0],"primitives":[{"attributes":{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2},"targets":[{"POSITION":5}]}]}],
    "buffers":[{"byteLength":180}],
    "bufferViews":[{"buffer":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":12},
    {"buffer":0,"byteOffset":48,"byteLength":48},{"buffer":0,"byteOffset":96,"byteLength":8},
    {"buffer":0,"byteOffset":104,"byteLength":32},{"buffer":0,"byteOffset":136,"byteLength":36},{"buffer":0,"byteOffset":172,"byteLength":8}],
    "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[-1,-1,0],"max":[1,1,0]},
    {"bufferView":1,"componentType":5121,"count":3,"type":"VEC4"},
    {"bufferView":2,"componentType":5126,"count":3,"type":"VEC4"},
    {"bufferView":3,"componentType":5126,"count":2,"type":"SCALAR","min":[0],"max":[1]},
    {"bufferView":4,"componentType":5126,"count":2,"type":"VEC4"},
    {"bufferView":5,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[0.5,0,0]},
    {"bufferView":6,"componentType":5126,"count":2,"type":"SCALAR"}]}"#.to_vec();
    json.resize(json.len().next_multiple_of(4), 32);
    let mut bytes = vec![];
    for x in [
        0x46546c67u32,
        2,
        28 + (json.len() + data.len()) as u32,
        json.len() as u32,
        0x4e4f534a,
    ] {
        bytes.extend(x.to_le_bytes())
    }
    bytes.extend(json);
    bytes.extend(180u32.to_le_bytes());
    bytes.extend(0x004e4942u32.to_le_bytes());
    bytes.extend(data);
    bytes
}
