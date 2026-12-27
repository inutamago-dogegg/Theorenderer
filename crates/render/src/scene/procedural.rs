use super::*;
use theo_core::placement::{number, value};

#[derive(Default)]
pub struct Geometry {
    pub points: Vec<Vec3>,
    pub faces: Vec<[usize; 3]>,
}
impl Geometry {
    pub fn normal(&self, i: usize) -> Vec3 {
        let [a, b, c] = self.faces[i].map(|j| self.points[j]);
        (b - a).cross(c - a).normalize_or_zero()
    }
    fn sweep(&mut self, sides: usize, path: &[(Vec3, f32)], closed: bool) {
        let base = self.points.len();
        for (i, &(center, r)) in path.iter().enumerate() {
            let tangent =
                (path[(i + 1).min(path.len() - 1)].0 - path[i.saturating_sub(1)].0).normalize();
            let x = tangent.cross(Vec3::Z).normalize();
            for j in 0..sides {
                let (s, c) = (std::f32::consts::TAU * j as f32 / sides as f32).sin_cos();
                self.points.push(center + (x * c + Vec3::Z * s) * r);
                if i > 0 {
                    let a = base + (i - 1) * sides + j;
                    let b = base + (i - 1) * sides + (j + 1) % sides;
                    self.faces
                        .extend([[a, a + sides, b], [b, a + sides, b + sides]]);
                }
            }
        }
        if closed {
            let last = base + (path.len() - 1) * sides;
            for i in 1..sides - 1 {
                self.faces.extend([
                    [base, base + i, base + i + 1],
                    [last, last + i + 1, last + i],
                ]);
            }
        }
    }
    pub(super) fn part(&self) -> Part {
        let mut mesh = Vec::with_capacity(self.faces.len() * 3);
        for (i, face) in self.faces.iter().enumerate() {
            let normal = self.normal(i);
            mesh.extend(face.map(|j| {
                let p = self.points[j];
                shape::vertex(p, normal, [p.x + p.z, p.y])
            }));
        }
        Part {
            mesh: Arc::new(mesh),
            ..Default::default()
        }
    }
}
pub fn geometry(f: &Frame, node: Id) -> Option<Geometry> {
    let Value::Choice(form) = value(f, node, "form")? else {
        return None;
    };
    let n = |k| number(f, node, k) as f32;
    let sides = n("sides").round().clamp(3., 64.) as usize;
    let r = n("thickness");
    let length = n("length");
    let y = Vec3::Y * length;
    let mut g = Geometry::default();
    match form.as_str() {
        "tube" => {
            let path = (0..=20)
                .map(|i| {
                    let t = i as f32 / 20.;
                    (y * t + Vec3::X * (length * t * t * 0.4), r)
                })
                .collect::<Vec<_>>();
            g.sweep(sides, &path, false);
        }
        "extrude" => g.sweep(sides, &[(Vec3::ZERO, r), (y, r)], true),
        "lathe" | "lamp" => {
            let profile: &[(f32, f32)] = if form == "lamp" {
                &[
                    (0., 1.),
                    (0.06, 1.),
                    (0.12, 0.35),
                    (0.76, 0.25),
                    (0.79, 1.1),
                    (0.93, 1.35),
                    (0.95, 1.6),
                    (1., 0.2),
                ]
            } else {
                &[(0., 0.7), (0.12, 1.), (0.4, 1.5), (0.8, 0.55), (1., 0.85)]
            };
            let path = profile
                .iter()
                .map(|&(h, w)| (y * h, r * w))
                .collect::<Vec<_>>();
            g.sweep(sides, &path, true)
        }
        "branch" => {
            g.sweep(sides, &[(Vec3::ZERO, r), (y, r * 0.65)], true);
            let count = n("branches").round().clamp(1., 32.) as usize;
            for i in 0..count {
                let t = (i + 1) as f32 / (count + 1) as f32;
                let p = y * t;
                let end = p + y * 0.22 + Vec3::X * length * if i % 2 == 0 { 0.32 } else { -0.32 };
                g.sweep(sides, &[(p, r * 0.6), (end, r * 0.38)], true);
            }
        }
        _ => return None,
    }
    Some(g)
}

pub(super) fn place(
    scene: &mut Scene,
    id: Id,
    world: Mat4,
    p: Part,
    emission: f32,
    poses: Option<&[theo_core::placement::CopyPose]>,
) {
    let Some(poses) = poses else {
        scene.parts.push((id, p));
        return;
    };
    for pose in poses {
        let mut part = p.clone();
        let [x, z, y] = pose.offset.map(|v| v as f32);
        part.local = Mat4::from_translation(Vec3::new(x, y, z))
            * Mat4::from_rotation_y(-pose.angle as f32)
            * p.local;
        part.world = world * part.local;
        if let Some(c) = pose.color {
            part.color = Vec4::from_array(c.map(|x| x as f32));
            part.glow = part.color.truncate() * emission;
        }
        scene.parts.push((id, part));
    }
}

#[cfg(test)]
mod tests;
