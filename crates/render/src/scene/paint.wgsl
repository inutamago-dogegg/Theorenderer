// 立体に描いたつや、へこみ、光を、描いた範囲だけ元の絵に重ねる。
struct Settings {
    // 範囲の左上、種類、強さ。
    place: vec4f,
    light: vec4f,
}
@group(0) @binding(0) var<uniform> s: Settings;
@group(0) @binding(1) var before: texture_2d<f32>;
@group(0) @binding(2) var ink: texture_2d<f32>;
@group(0) @binding(3) var lit: texture_2d<f32>;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i & 1u) * 4. - 1., f32(i >> 1u) * 4. - 1., 0., 1.);
}
fn linear(c: vec3f) -> vec3f {
    return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}
fn height(at: vec2i) -> f32 {
    let p = textureLoad(ink, clamp(at, vec2i(0), vec2i(textureDimensions(ink)) - 1), 0);
    return (2. * p.r - 1.) * p.a;
}
@fragment fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let full = vec2i(pos.xy);
    let at = full - vec2i(s.place.xy);
    let dst = textureLoad(before, at, 0);
    let p = textureLoad(ink, at, 0);
    let amount = s.place.w;
    if p.a == 0. {
        return dst;
    }
    let alpha = amount * p.a;
    if s.place.z < 1.5 {
        // 0は光る面、1は光らない面へ寄せる。続けて重ねても、描いた濃さの割合になる。
        let other = textureLoad(lit, full, 0).rgb;
        var weight = alpha * p.r;
        if s.place.z < 0.5 {
            weight = select(0., alpha * (1. - p.r) / (1. - alpha * p.r), alpha * p.r < 1.);
        }
        return vec4f(mix(dst.rgb, other, weight), dst.a);
    }
    if s.place.z < 2.5 {
        return vec4f(dst.rgb + linear(p.rgb) * alpha * dst.a, dst.a);
    }
    // 高さの差で面の向きを傾ける。
    let dx = height(at + vec2i(1, 0)) - height(at - vec2i(1, 0));
    let dy = height(at + vec2i(0, 1)) - height(at - vec2i(0, 1));
    let normal = normalize(vec3f(-dx, dy, 0.55));
    let change = dot(normal - vec3f(0., 0., 1.), s.light.xyz) * amount;
    return vec4f(dst.rgb * max(1. + change, 0.) + max(change, 0.) * 0.15, dst.a);
}
