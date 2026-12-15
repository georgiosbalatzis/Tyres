use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2, Vec3};
use tyres_core::domain::derived_metrics::Corner;
use tyres_core::domain::schema::TrackShape;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub extra: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

#[derive(Debug, Clone, Copy)]
pub struct MaterialProps {
    pub color: [f32; 3], // linear RGB
    pub roughness: f32,
    pub metalness: f32,
}

pub fn srgb_to_linear(c: [f32; 3]) -> [f32; 3] {
    [
        c[0].clamp(0.0, 1.0).powf(2.2),
        c[1].clamp(0.0, 1.0).powf(2.2),
        c[2].clamp(0.0, 1.0).powf(2.2),
    ]
}

pub fn hex_linear(hex: &str) -> [f32; 3] {
    srgb_to_linear(tyres_core::domain::derived_metrics::parse_hex_rgb(hex))
}

#[derive(Debug, Clone, Copy)]
pub struct CarMaterials {
    pub paint: MaterialProps,
    pub paint_dark: MaterialProps,
    pub carbon: MaterialProps,
    pub titanium: MaterialProps,
    pub rim: MaterialProps,
    pub hub: MaterialProps,
    pub rubber: MaterialProps,
}

pub fn car_materials() -> CarMaterials {
    CarMaterials {
        paint: MaterialProps {
            color: hex_linear("#737b85"),
            roughness: 0.4,
            metalness: 0.2,
        },
        paint_dark: MaterialProps {
            color: hex_linear("#343a41"),
            roughness: 0.45,
            metalness: 0.25,
        },
        carbon: MaterialProps {
            color: hex_linear("#141619"),
            roughness: 0.5,
            metalness: 0.15,
        },
        titanium: MaterialProps {
            color: hex_linear("#8d949c"),
            roughness: 0.32,
            metalness: 0.85,
        },
        rim: MaterialProps {
            color: hex_linear("#2a2d31"),
            roughness: 0.35,
            metalness: 0.9,
        },
        hub: MaterialProps {
            color: hex_linear("#1c1e21"),
            roughness: 0.55,
            metalness: 0.6,
        },
        rubber: MaterialProps {
            color: hex_linear("#16171a"),
            roughness: 0.9,
            metalness: 0.0,
        },
    }
}

pub fn compute_vertex_normals(vertices: &mut [Vertex], indices: &[u32]) {
    let mut accum = vec![Vec3::ZERO; vertices.len()];
    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= vertices.len() || i1 >= vertices.len() || i2 >= vertices.len() {
            continue;
        }
        let p0 = Vec3::from_array(vertices[i0].position);
        let p1 = Vec3::from_array(vertices[i1].position);
        let p2 = Vec3::from_array(vertices[i2].position);
        let n = (p1 - p0).cross(p2 - p0);
        accum[i0] += n;
        accum[i1] += n;
        accum[i2] += n;
    }
    for (v, n) in vertices.iter_mut().zip(accum.into_iter()) {
        let unit = if n.length_squared() > 1e-12 {
            n.normalize()
        } else {
            Vec3::Y
        };
        v.normal = unit.to_array();
    }
}

pub fn transform_mesh(mesh: &mut MeshData, mat: Mat4) {
    let n_mat = glam::Mat3::from_mat4(mat).inverse().transpose();
    for v in &mut mesh.vertices {
        let p = mat.transform_point3(Vec3::from_array(v.position));
        let n = (n_mat * Vec3::from_array(v.normal)).normalize_or_zero();
        v.position = p.to_array();
        v.normal = if n.length_squared() > 0.0 {
            n.to_array()
        } else {
            [0.0, 1.0, 0.0]
        };
    }
}

pub fn merge_meshes(parts: Vec<MeshData>) -> MeshData {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for part in parts {
        let base = vertices.len() as u32;
        vertices.extend(part.vertices);
        indices.extend(part.indices.into_iter().map(|i| i + base));
    }
    MeshData { vertices, indices }
}

/* ------------------------------------------------------------------ tyre lathe */

#[derive(Debug, Clone, Copy)]
pub struct TyreSpec {
    pub radius: f32,
    pub width: f32,
    pub rim_radius: f32,
}

pub const FRONT_TYRE: TyreSpec = TyreSpec {
    radius: 0.36,
    width: 0.30,
    rim_radius: 0.235,
};
pub const REAR_TYRE: TyreSpec = TyreSpec {
    radius: 0.36,
    width: 0.38,
    rim_radius: 0.235,
};

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn tyre_geometry(spec: TyreSpec, radial: usize) -> MeshData {
    let r = spec.radius;
    let w = spec.width;
    let r0 = spec.rim_radius;
    let h = w / 2.0;
    let shoulder = 0.055_f32;
    let mut pts: Vec<Vec2> = Vec::new();
    let mut push = |rad: f32, axial: f32| pts.push(Vec2::new(rad, axial));

    for i in 0..=8 {
        let t = i as f32 / 8.0;
        let rad = r0 + (r - shoulder - r0) * t;
        let bulge = (t * std::f32::consts::PI).sin() * 0.018;
        push(rad, -(h - 0.012 + bulge));
    }
    for i in 1..=8 {
        let a = (i as f32 / 8.0) * std::f32::consts::FRAC_PI_2;
        push(
            r - shoulder + a.sin() * shoulder,
            -(h - shoulder) - a.cos() * (shoulder - 0.006),
        );
    }
    for i in 1..10 {
        push(
            r,
            -(h - shoulder) + (2.0 * (h - shoulder) / 10.0) * i as f32,
        );
    }
    for i in 0..=8 {
        let a = (i as f32 / 8.0) * std::f32::consts::FRAC_PI_2;
        push(
            r - shoulder + a.cos() * shoulder,
            h - shoulder + a.sin() * (shoulder - 0.006),
        );
    }
    for i in (0..8).rev() {
        let t = i as f32 / 8.0;
        let rad = r0 + (r - shoulder - r0) * t;
        let bulge = (t * std::f32::consts::PI).sin() * 0.018;
        push(rad, h - 0.012 + bulge);
    }

    let n_pts = pts.len();
    let mut vertices = Vec::with_capacity((radial + 1) * n_pts);
    let mut indices = Vec::with_capacity(radial * (n_pts - 1) * 6);

    for seg in 0..=radial {
        let phi = (seg as f32 / radial as f32) * std::f32::consts::TAU;
        let sin_p = phi.sin();
        let cos_p = phi.cos();
        for p in &pts {
            // Lathe around Y then rotateX(+PI/2) → axis is Z (car width direction).
            let x = p.x * sin_p;
            let y_lathe = p.y;
            let z_lathe = p.x * cos_p;
            let y = -z_lathe;
            let z = y_lathe;
            let rad = x.hypot(y);
            let axial = (z / h).clamp(-1.0, 1.0);
            let tread = smoothstep(r - shoulder * 0.9, r - 0.004, rad)
                * (1.0 - smoothstep(h - 0.01, h + 0.01, z.abs()));
            let band = (rad - r0) / (r - r0);
            let side_band =
                (1.0 - tread) * smoothstep(0.55, 0.62, band) * (1.0 - smoothstep(0.74, 0.80, band));
            vertices.push(Vertex {
                position: [x, y, z],
                normal: [0.0, 1.0, 0.0],
                extra: [axial, tread, side_band, 0.0],
            });
        }
    }

    for seg in 0..radial {
        for j in 0..(n_pts - 1) {
            let a = (seg * n_pts + j) as u32;
            let b = ((seg + 1) * n_pts + j) as u32;
            let c = ((seg + 1) * n_pts + j + 1) as u32;
            let d = (seg * n_pts + j + 1) as u32;
            indices.extend_from_slice(&[a, b, d, b, c, d]);
        }
    }

    compute_vertex_normals(&mut vertices, &indices);
    MeshData { vertices, indices }
}

pub fn cylinder_geometry(
    r_top: f32,
    r_bot: f32,
    height: f32,
    segs: usize,
    open_ended: bool,
) -> MeshData {
    let half_h = height / 2.0;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let slope = (r_bot - r_top) / height;

    for i in 0..=segs {
        let theta = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let sin_t = theta.sin();
        let cos_t = theta.cos();
        let n = Vec3::new(sin_t, slope, cos_t).normalize().to_array();
        vertices.push(Vertex {
            position: [r_top * sin_t, half_h, r_top * cos_t],
            normal: n,
            extra: [0.0; 4],
        });
        vertices.push(Vertex {
            position: [r_bot * sin_t, -half_h, r_bot * cos_t],
            normal: n,
            extra: [0.0; 4],
        });
    }
    for i in 0..segs {
        let a = (i * 2) as u32;
        let b = a + 1;
        let c = a + 2;
        let d = a + 3;
        indices.extend_from_slice(&[a, b, c, b, d, c]);
    }
    if !open_ended {
        for (y, rad, up) in [(half_h, r_top, true), (-half_h, r_bot, false)] {
            let center = vertices.len() as u32;
            let n = if up {
                [0.0, 1.0, 0.0]
            } else {
                [0.0, -1.0, 0.0]
            };
            vertices.push(Vertex {
                position: [0.0, y, 0.0],
                normal: n,
                extra: [0.0; 4],
            });
            let ring_start = vertices.len() as u32;
            for i in 0..=segs {
                let theta = (i as f32 / segs as f32) * std::f32::consts::TAU;
                vertices.push(Vertex {
                    position: [rad * theta.sin(), y, rad * theta.cos()],
                    normal: n,
                    extra: [0.0; 4],
                });
            }
            for i in 0..segs as u32 {
                if up {
                    indices.extend_from_slice(&[center, ring_start + i + 1, ring_start + i]);
                } else {
                    indices.extend_from_slice(&[center, ring_start + i, ring_start + i + 1]);
                }
            }
        }
    }
    MeshData { vertices, indices }
}

pub fn wheel_rim_and_hub(spec: TyreSpec) -> (MeshData, MeshData) {
    let rot_x = Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
    let mut barrel = cylinder_geometry(
        spec.rim_radius + 0.004,
        spec.rim_radius + 0.004,
        spec.width * 0.86,
        36,
        true,
    );
    transform_mesh(&mut barrel, rot_x);
    let mut nut = cylinder_geometry(0.045, 0.05, 0.05, 6, false);
    transform_mesh(
        &mut nut,
        Mat4::from_translation(Vec3::new(0.0, 0.0, spec.width * 0.38)) * rot_x,
    );
    let rim = merge_meshes(vec![barrel, nut]);

    let mut face1 = cylinder_geometry(spec.rim_radius, spec.rim_radius * 0.9, 0.02, 36, false);
    transform_mesh(
        &mut face1,
        Mat4::from_translation(Vec3::new(0.0, 0.0, spec.width * 0.36)) * rot_x,
    );
    let mut face2 = cylinder_geometry(spec.rim_radius, spec.rim_radius * 0.9, 0.02, 36, false);
    transform_mesh(
        &mut face2,
        Mat4::from_translation(Vec3::new(0.0, 0.0, -spec.width * 0.36)) * rot_x,
    );
    let hub = merge_meshes(vec![face1, face2]);
    (rim, hub)
}

pub fn contact_shadow_quad(length: f32, width: f32) -> MeshData {
    let hx = length / 2.0;
    let hz = width / 2.0;
    let y = 0.002;
    let vertices = vec![
        Vertex {
            position: [-hx, y, -hz],
            normal: [0.0, 1.0, 0.0],
            extra: [0.0, 0.0, 0.0, 0.0],
        },
        Vertex {
            position: [hx, y, -hz],
            normal: [0.0, 1.0, 0.0],
            extra: [1.0, 0.0, 0.0, 0.0],
        },
        Vertex {
            position: [hx, y, hz],
            normal: [0.0, 1.0, 0.0],
            extra: [1.0, 1.0, 0.0, 0.0],
        },
        Vertex {
            position: [-hx, y, hz],
            normal: [0.0, 1.0, 0.0],
            extra: [0.0, 1.0, 0.0, 0.0],
        },
    ];
    let indices = vec![0, 2, 1, 0, 3, 2];
    MeshData { vertices, indices }
}

/* ------------------------------------------------------------------ circuit ribbon */

const EXTENT_X: f32 = 5.4;
const EXTENT_Z: f32 = 3.4;

pub fn ribbon_geometry(track: &TrackShape, half_width: f32, height: f32) -> MeshData {
    let pts = &track.points;
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for &[x, y] in pts {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    let cx = (min_x + max_x) / 2.0;
    let cy = (min_y + max_y) / 2.0;
    let scale = (EXTENT_X as f64 / (max_x - min_x).max(1.0))
        .min(EXTENT_Z as f64 / (max_y - min_y).max(1.0));
    let p_pts: Vec<[f32; 2]> = pts
        .iter()
        .map(|&[x, y]| [((x - cx) * scale) as f32, (-((y - cy) * scale)) as f32])
        .collect();
    let n = p_pts.len();

    let mut vertices = Vec::with_capacity((n + 1) * 4);
    let mut indices = Vec::with_capacity(n * 18);
    for i in 0..=n {
        let a = p_pts[(i + n - 1) % n];
        let b = p_pts[i % n];
        let c = p_pts[(i + 1) % n];
        let mut tx = c[0] - a[0];
        let mut tz = c[1] - a[1];
        let l = tx.hypot(tz).max(1e-6);
        tx /= l;
        tz /= l;
        let nx = -tz;
        let nz = tx;
        let lx = b[0] + nx * half_width;
        let lz = b[1] + nz * half_width;
        let rx = b[0] - nx * half_width;
        let rz = b[1] - nz * half_width;
        for pos in [
            [lx, height, lz],
            [rx, height, rz],
            [lx, 0.0, lz],
            [rx, 0.0, rz],
        ] {
            vertices.push(Vertex {
                position: pos,
                normal: [0.0, 1.0, 0.0],
                extra: [0.0; 4],
            });
        }
    }
    for i in 0..n {
        let a = (i * 4) as u32;
        let b = a + 4;
        indices.extend_from_slice(&[a, a + 1, b, a + 1, b + 1, b]); // top
        indices.extend_from_slice(&[a + 2, a, b + 2, a, b, b + 2]); // left wall
        indices.extend_from_slice(&[a + 1, a + 3, b + 1, a + 3, b + 3, b + 1]); // right wall
    }
    compute_vertex_normals(&mut vertices, &indices);
    MeshData { vertices, indices }
}

/* ------------------------------------------------------------------ procedural car fallback */

pub struct CarPart {
    pub mesh: MeshData,
    pub mat: MaterialProps,
}

pub struct CarTyreSlot {
    pub corner: Corner,
    pub pos: Vec3,
    pub rot_y: f32,
    pub spec: TyreSpec,
    pub tyre_mesh: MeshData,
    pub rim_mesh: MeshData,
    pub hub_mesh: MeshData,
}

pub struct BuiltCar {
    pub body_parts: Vec<CarPart>,
    pub tyres: Vec<CarTyreSlot>,
    pub bbox_min: Vec3,
    pub bbox_max: Vec3,
}

struct Station {
    x: f32,
    w: f32,
    h: f32,
    y: f32,
    z: f32,
    n: f32,
}

fn catmull(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * (2.0 * p1
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

fn loft(stations: &[Station], radial: usize, per_span: usize) -> MeshData {
    let mut rings = Vec::new();
    for i in 0..(stations.len() - 1) {
        let p0 = &stations[i.saturating_sub(1)];
        let p1 = &stations[i];
        let p2 = &stations[i + 1];
        let p3 = &stations[(i + 2).min(stations.len() - 1)];
        for j in 0..per_span {
            let t = j as f32 / per_span as f32;
            rings.push(Station {
                x: catmull(p0.x, p1.x, p2.x, p3.x, t),
                w: catmull(p0.w, p1.w, p2.w, p3.w, t),
                h: catmull(p0.h, p1.h, p2.h, p3.h, t),
                y: catmull(p0.y, p1.y, p2.y, p3.y, t),
                z: catmull(p0.z, p1.z, p2.z, p3.z, t),
                n: catmull(p0.n, p1.n, p2.n, p3.n, t).max(1.0),
            });
        }
    }
    let last = stations.last().unwrap();
    rings.push(Station { ..*last });

    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for r in &rings {
        for k in 0..radial {
            let a = (k as f32 / radial as f32) * std::f32::consts::TAU;
            let c = a.cos();
            let s = a.sin();
            let e = 2.0 / r.n;
            vertices.push(Vertex {
                position: [
                    r.x,
                    r.y + (r.h / 2.0) * s.signum() * s.abs().powf(e),
                    r.z + (r.w / 2.0) * c.signum() * c.abs().powf(e),
                ],
                normal: [0.0, 1.0, 0.0],
                extra: [0.0; 4],
            });
        }
    }
    for i in 0..(rings.len() - 1) {
        for k in 0..radial {
            let a = (i * radial + k) as u32;
            let b = (i * radial + (k + 1) % radial) as u32;
            let c = a + radial as u32;
            let d = b + radial as u32;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    for (ring, flip) in [(0usize, true), (rings.len() - 1, false)] {
        let r = &rings[ring];
        let centre = vertices.len() as u32;
        vertices.push(Vertex {
            position: [r.x, r.y, r.z],
            normal: [0.0, 1.0, 0.0],
            extra: [0.0; 4],
        });
        for k in 0..radial {
            let a = (ring * radial + k) as u32;
            let b = (ring * radial + (k + 1) % radial) as u32;
            if flip {
                indices.extend_from_slice(&[centre, a, b]);
            } else {
                indices.extend_from_slice(&[centre, b, a]);
            }
        }
    }
    compute_vertex_normals(&mut vertices, &indices);
    MeshData { vertices, indices }
}

fn box_mesh(cx: f32, cy: f32, cz: f32, lx: f32, ly: f32, lz: f32) -> MeshData {
    let (hx, hy, hz) = (lx / 2.0, ly / 2.0, lz / 2.0);
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        (
            [1.0, 0.0, 0.0],
            [[hx, -hy, -hz], [hx, hy, -hz], [hx, hy, hz], [hx, -hy, hz]],
        ),
        (
            [-1.0, 0.0, 0.0],
            [
                [-hx, -hy, hz],
                [-hx, hy, hz],
                [-hx, hy, -hz],
                [-hx, -hy, -hz],
            ],
        ),
        (
            [0.0, 1.0, 0.0],
            [[-hx, hy, -hz], [-hx, hy, hz], [hx, hy, hz], [hx, hy, -hz]],
        ),
        (
            [0.0, -1.0, 0.0],
            [
                [-hx, -hy, hz],
                [-hx, -hy, -hz],
                [hx, -hy, -hz],
                [hx, -hy, hz],
            ],
        ),
        (
            [0.0, 0.0, 1.0],
            [[-hx, -hy, hz], [hx, -hy, hz], [hx, hy, hz], [-hx, hy, hz]],
        ),
        (
            [0.0, 0.0, -1.0],
            [
                [hx, -hy, -hz],
                [-hx, -hy, -hz],
                [-hx, hy, -hz],
                [hx, hy, -hz],
            ],
        ),
    ];
    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    for (n, corners) in faces {
        let base = vertices.len() as u32;
        for p in corners {
            vertices.push(Vertex {
                position: [cx + p[0], cy + p[1], cz + p[2]],
                normal: n,
                extra: [0.0; 4],
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    MeshData { vertices, indices }
}

pub fn build_procedural_car() -> BuiltCar {
    let m = car_materials();
    let mut body_parts = Vec::new();
    let chassis = loft(
        &[
            Station {
                x: 2.74,
                w: 0.10,
                h: 0.07,
                y: 0.20,
                z: 0.0,
                n: 2.2,
            },
            Station {
                x: 2.45,
                w: 0.20,
                h: 0.14,
                y: 0.25,
                z: 0.0,
                n: 2.6,
            },
            Station {
                x: 1.95,
                w: 0.28,
                h: 0.24,
                y: 0.36,
                z: 0.0,
                n: 3.0,
            },
            Station {
                x: 1.35,
                w: 0.38,
                h: 0.36,
                y: 0.46,
                z: 0.0,
                n: 3.4,
            },
            Station {
                x: 0.80,
                w: 0.56,
                h: 0.46,
                y: 0.52,
                z: 0.0,
                n: 4.0,
            },
            Station {
                x: 0.30,
                w: 0.72,
                h: 0.50,
                y: 0.53,
                z: 0.0,
                n: 4.5,
            },
            Station {
                x: -0.15,
                w: 0.74,
                h: 0.56,
                y: 0.55,
                z: 0.0,
                n: 4.5,
            },
            Station {
                x: -0.55,
                w: 0.56,
                h: 0.78,
                y: 0.63,
                z: 0.0,
                n: 3.4,
            },
            Station {
                x: -1.05,
                w: 0.42,
                h: 0.60,
                y: 0.58,
                z: 0.0,
                n: 3.0,
            },
            Station {
                x: -1.60,
                w: 0.30,
                h: 0.40,
                y: 0.50,
                z: 0.0,
                n: 2.8,
            },
            Station {
                x: -2.10,
                w: 0.22,
                h: 0.28,
                y: 0.42,
                z: 0.0,
                n: 2.6,
            },
            Station {
                x: -2.38,
                w: 0.16,
                h: 0.18,
                y: 0.40,
                z: 0.0,
                n: 2.4,
            },
        ],
        32,
        6,
    );
    body_parts.push(CarPart {
        mesh: chassis,
        mat: m.paint,
    });
    for side in [1.0_f32, -1.0] {
        body_parts.push(CarPart {
            mesh: loft(
                &[
                    Station {
                        x: 0.64,
                        z: side * 0.44,
                        w: 0.20,
                        h: 0.30,
                        y: 0.50,
                        n: 5.0,
                    },
                    Station {
                        x: 0.40,
                        z: side * 0.50,
                        w: 0.30,
                        h: 0.36,
                        y: 0.50,
                        n: 5.0,
                    },
                    Station {
                        x: -0.20,
                        z: side * 0.48,
                        w: 0.30,
                        h: 0.30,
                        y: 0.49,
                        n: 4.5,
                    },
                    Station {
                        x: -0.90,
                        z: side * 0.36,
                        w: 0.24,
                        h: 0.20,
                        y: 0.44,
                        n: 3.5,
                    },
                    Station {
                        x: -1.60,
                        z: side * 0.22,
                        w: 0.14,
                        h: 0.10,
                        y: 0.38,
                        n: 2.6,
                    },
                ],
                24,
                5,
            ),
            mat: m.paint,
        });
    }
    // Floor, front wing, rear wing
    body_parts.push(CarPart {
        mesh: box_mesh(-0.4, 0.10, 0.0, 3.3, 0.03, 1.38),
        mat: m.carbon,
    });
    body_parts.push(CarPart {
        mesh: box_mesh(2.72, 0.14, 0.0, 0.44, 0.04, 1.72),
        mat: m.carbon,
    });
    body_parts.push(CarPart {
        mesh: box_mesh(-2.22, 0.88, 0.0, 0.40, 0.05, 1.00),
        mat: m.carbon,
    });
    for side in [1.0_f32, -1.0] {
        body_parts.push(CarPart {
            mesh: box_mesh(2.72, 0.18, side * 0.86, 0.46, 0.20, 0.015),
            mat: m.carbon,
        });
        body_parts.push(CarPart {
            mesh: box_mesh(-2.30, 0.78, side * 0.50, 0.52, 0.50, 0.015),
            mat: m.carbon,
        });
    }

    let wheel_pos = [
        (
            Corner::FL,
            Vec3::new(1.62, FRONT_TYRE.radius, -0.80),
            FRONT_TYRE,
        ),
        (
            Corner::FR,
            Vec3::new(1.62, FRONT_TYRE.radius, 0.80),
            FRONT_TYRE,
        ),
        (
            Corner::RL,
            Vec3::new(-1.78, REAR_TYRE.radius, -0.77),
            REAR_TYRE,
        ),
        (
            Corner::RR,
            Vec3::new(-1.78, REAR_TYRE.radius, 0.77),
            REAR_TYRE,
        ),
    ];
    let mut tyres = Vec::with_capacity(4);
    for (corner, pos, spec) in wheel_pos {
        let (rim_mesh, hub_mesh) = wheel_rim_and_hub(spec);
        tyres.push(CarTyreSlot {
            corner,
            pos,
            rot_y: if pos.z < 0.0 {
                std::f32::consts::PI
            } else {
                0.0
            },
            spec,
            tyre_mesh: tyre_geometry(spec, 72),
            rim_mesh,
            hub_mesh,
        });
    }

    BuiltCar {
        body_parts,
        tyres,
        bbox_min: Vec3::new(-2.6, 0.0, -1.0),
        bbox_max: Vec3::new(3.0, 1.05, 1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tyres_core::domain::schema::{SCHEMA_VERSION, TrackSource};

    #[test]
    fn procedural_tyre_and_car_geometry_are_valid() {
        let g = tyre_geometry(REAR_TYRE, 72);
        assert!(!g.vertices.is_empty());
        assert_eq!(g.indices.len() % 3, 0);
        assert!(
            g.vertices
                .iter()
                .all(|v| v.position.iter().all(|x| x.is_finite()))
        );

        let car = build_procedural_car();
        assert_eq!(car.tyres.len(), 4);
        assert!(!car.body_parts.is_empty());
    }

    #[test]
    fn circuit_ribbon_has_lap_order_index_multiples() {
        let pts: Vec<[f64; 2]> = (0..40)
            .map(|i| {
                let a = (i as f64 / 40.0) * std::f64::consts::TAU;
                [a.cos() * 500.0, a.sin() * 300.0]
            })
            .collect();
        let track = TrackShape {
            schema_version: SCHEMA_VERSION,
            id: "test".into(),
            name: "Test".into(),
            points: pts,
            length_m: 2500.0,
            sectors: None,
            source: TrackSource {
                name: "test".into(),
                url: "https://example.com".into(),
                license: "MIT".into(),
                upstream_id: "test".into(),
                note: None,
            },
        };
        let ribbon = ribbon_geometry(&track, 0.05, 0.05);
        assert_eq!(ribbon.indices.len(), 40 * 18);
    }
}
