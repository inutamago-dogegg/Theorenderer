use super::*;
use std::f32::consts::{PI, TAU};
pub(super) fn vertex(p: Vec3, n: Vec3, uv: [f32; 2]) -> Vertex {
    [p.x, p.y, p.z, n.x, n.y, n.z, uv[0], uv[1]]
}
pub(super) fn primitive(name: &str) -> Vec<Vertex> {
    mesh(name, 0.)
}
pub(super) fn rounded_box(radius: f32) -> Vec<Vertex> {
    mesh("box", radius.min(0.5))
}
fn mesh(name: &str, radius: f32) -> Vec<Vertex> {
    let mut out = vec![];
    let mut grid = |w: u32, h: u32, sample: &dyn Fn(f32, f32) -> (Vec3, Vec3)| {
        for j in 0..h {
            for i in 0..w {
                let points = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(x, y)| {
                    let u = (i + x) as f32 / w as f32;
                    let v = (j + y) as f32 / h as f32;
                    let (p, n) = sample(u, v);
                    vertex(p, n, [u, 1. - v])
                });
                for k in [0, 1, 2, 0, 2, 3] {
                    out.push(points[k]);
                }
            }
        }
    };
    if name == "box" || name == "plane" {
        for n in [
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::X,
            Vec3::NEG_X,
            Vec3::Z,
            Vec3::NEG_Z,
        ] {
            let x = if n.x == 0. { Vec3::X } else { Vec3::Z };
            // 各辺の両端だけを細分し、中央の平面は一度に選べるようにする。
            let steps = if radius > 0. { 11 } else { 1 };
            grid(steps, steps, &|u, v| {
                if radius > 0. {
                    let inner = 0.5 - radius;
                    let axis = |t: f32| {
                        let i = (t * 11.).round();
                        if i <= 5. {
                            -0.5 + radius * (i / 5.)
                        } else {
                            0.5 - radius * ((11. - i) / 5.)
                        }
                    };
                    let p = axis(u) * x + axis(v) * n.cross(x) + n * 0.5;
                    let center = p.clamp(Vec3::splat(-inner), Vec3::splat(inner));
                    let normal = (p - center).normalize_or(n);
                    return (center + radius * normal, normal);
                }
                (
                    (u - 0.5) * x
                        + (v - 0.5) * n.cross(x)
                        + if name == "plane" { Vec3::ZERO } else { n * 0.5 },
                    n,
                )
            });
            if name == "plane" {
                break;
            }
        }
    } else {
        let radial = |u: f32| {
            if u.abs() == 1. {
                Vec3::Z
            } else {
                Vec3::new((u * TAU).sin(), 0., (u * TAU).cos())
            }
        };
        match name {
            "sphere" => grid(48, 24, &|u, v| {
                if v == 0. || v == 1. {
                    let n = Vec3::Y * (2. * v - 1.);
                    return (n * 0.5, n);
                }
                let (y, r) = ((v - 0.5) * PI).sin_cos();
                let n = radial(u) * r + Vec3::Y * y;
                (n * 0.5, n)
            }),
            "torus" => grid(48, 16, &|u, v| {
                let (y, r) = if v == 1. {
                    (0., 1.)
                } else {
                    (v * TAU).sin_cos()
                };
                let n = radial(u) * r + Vec3::Y * y;
                (radial(u) * 0.375 + n * 0.125, n)
            }),
            "cylinder" | "cone" => {
                let slope = if name == "cone" { 0.5 } else { 0. };
                grid(48, 1, &|u, v| {
                    (
                        radial(u) * (0.5 - v * slope) + Vec3::Y * (v - 0.5),
                        (radial(u) + Vec3::Y * slope).normalize(),
                    )
                });
                for sign in [-1., 1.] {
                    if sign > 0. && slope > 0. {
                        break;
                    }
                    grid(48, 1, &|u, v| {
                        (
                            (radial(u * sign) * (1. - v) + Vec3::Y * sign) * 0.5,
                            Vec3::Y * sign,
                        )
                    });
                }
            }
            _ => {}
        }
    }
    out
}
