// scene.hlsl の Input と同じ順。法線の各列の w に元の位置を残す。
struct CopyData {
    axes: array<vec4f, 3>,
    position: vec4f,
    normals: array<vec4f, 3>,
    material: array<vec4f, 4>,
}
@group(0) @binding(0) var<storage, read_write> copies: array<CopyData>;
@group(0) @binding(1) var<uniform> shift: vec4f;

@compute @workgroup_size(64)
fn translate(@builtin(global_invocation_id) id: vec3u) {
    let j = id.x;
    if j >= arrayLength(&copies) { return; }
    let n = copies[j].normals;
    copies[j].position = vec4f(vec3f(n[0].w, n[1].w, n[2].w) + shift.xyz, 1.);
}
