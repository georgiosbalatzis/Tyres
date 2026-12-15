use glam::{Mat4, Quat, Vec3};
use gltf::Gltf;
use tyres_core::domain::derived_metrics::Corner;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Response, console};

use crate::geometry::{
    BuiltCar, CarMaterials, CarPart, CarTyreSlot, MaterialProps, MeshData, TyreSpec, Vertex,
    build_procedural_car, car_materials, compute_vertex_normals, tyre_geometry, wheel_rim_and_hub,
};

const WHEELBASE_UNITS: f32 = 7.314;
const WHEELBASE_M: f32 = 3.4;

fn tyre_corner(name: &str) -> Option<Corner> {
    match name {
        "FL_Tire" => Some(Corner::FL),
        "FR_Tire" => Some(Corner::FR),
        "RL_Tire" => Some(Corner::RL),
        "RR_Tire" => Some(Corner::RR),
        _ => None,
    }
}

fn recolour_material(name: &str, m: &CarMaterials) -> MaterialProps {
    match name {
        "BaseColor" => m.paint,
        "2ndColor" | "3rdColor" => m.paint_dark,
        "Mirror" => m.titanium,
        "Dark_Black" => m.carbon,
        _ => m.paint_dark,
    }
}

fn node_local_mat(node: &gltf::Node<'_>) -> Mat4 {
    match node.transform() {
        gltf::scene::Transform::Matrix { matrix } => Mat4::from_cols_array_2d(&matrix),
        gltf::scene::Transform::Decomposed {
            translation,
            rotation,
            scale,
        } => Mat4::from_scale_rotation_translation(
            Vec3::from_array(scale),
            Quat::from_xyzw(rotation[0], rotation[1], rotation[2], rotation[3]),
            Vec3::from_array(translation),
        ),
    }
}

struct CollectedMesh {
    mesh: MeshData,
    mat_name: String,
    tyre_corner: Option<Corner>,
    min: Vec3,
    max: Vec3,
}

fn read_vec3_accessor(accessor: &gltf::Accessor<'_>, blob: &[u8]) -> Option<Vec<[f32; 3]>> {
    let view = accessor.view()?;
    let count = accessor.count();
    let comp_type = accessor.data_type();
    let comp_size = comp_type.size();
    let stride = view.stride().unwrap_or(comp_size * 3);
    let base_off = view.offset() + accessor.offset();
    let norm = accessor.normalized();
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = base_off + i * stride;
        let mut v = [0.0f32; 3];
        for (c, slot) in v.iter_mut().enumerate() {
            let p = off + c * comp_size;
            *slot = match comp_type {
                gltf::accessor::DataType::F32 => {
                    f32::from_le_bytes(blob.get(p..p + 4)?.try_into().ok()?)
                }
                gltf::accessor::DataType::I16 => {
                    let x = i16::from_le_bytes(blob.get(p..p + 2)?.try_into().ok()?);
                    if norm {
                        (x as f32 / 32767.0).max(-1.0)
                    } else {
                        x as f32
                    }
                }
                gltf::accessor::DataType::U16 => {
                    let x = u16::from_le_bytes(blob.get(p..p + 2)?.try_into().ok()?);
                    if norm { x as f32 / 65535.0 } else { x as f32 }
                }
                gltf::accessor::DataType::I8 => {
                    let x = *blob.get(p)? as i8;
                    if norm {
                        (x as f32 / 127.0).max(-1.0)
                    } else {
                        x as f32
                    }
                }
                gltf::accessor::DataType::U8 => {
                    let x = *blob.get(p)?;
                    if norm { x as f32 / 255.0 } else { x as f32 }
                }
                gltf::accessor::DataType::U32 => {
                    u32::from_le_bytes(blob.get(p..p + 4)?.try_into().ok()?) as f32
                }
            };
        }
        out.push(v);
    }
    Some(out)
}

fn walk_node(
    node: gltf::Node<'_>,
    parent_mat: Mat4,
    inherited_tyre: Option<Corner>,
    blob: &[u8],
    out: &mut Vec<CollectedMesh>,
) {
    let world = parent_mat * node_local_mat(&node);
    let corner = inherited_tyre.or_else(|| node.name().and_then(tyre_corner));

    if let Some(mesh) = node.mesh() {
        let n_mat = glam::Mat3::from_mat4(world).inverse().transpose();
        for prim in mesh.primitives() {
            if prim.mode() != gltf::mesh::Mode::Triangles {
                continue;
            }
            let Some(pos_acc) = prim.get(&gltf::Semantic::Positions) else {
                continue;
            };
            let Some(positions) = read_vec3_accessor(&pos_acc, blob) else {
                continue;
            };
            let normals_opt = prim
                .get(&gltf::Semantic::Normals)
                .and_then(|acc| read_vec3_accessor(&acc, blob));
            let reader = prim.reader(|_| Some(blob));
            let indices: Vec<u32> = match reader.read_indices() {
                Some(idx) => idx.into_u32().collect(),
                None => (0..positions.len() as u32).collect(),
            };

            let mut min = Vec3::splat(f32::INFINITY);
            let mut max = Vec3::splat(f32::NEG_INFINITY);
            let mut vertices = Vec::with_capacity(positions.len());
            for (i, p) in positions.iter().enumerate() {
                let wp = world.transform_point3(Vec3::from_array(*p));
                min = min.min(wp);
                max = max.max(wp);
                let wn = normals_opt
                    .as_ref()
                    .and_then(|ns| ns.get(i))
                    .map(|n| (n_mat * Vec3::from_array(*n)).normalize_or_zero())
                    .unwrap_or(Vec3::Y);
                vertices.push(Vertex {
                    position: wp.to_array(),
                    normal: if wn.length_squared() > 0.0 {
                        wn.to_array()
                    } else {
                        [0.0, 1.0, 0.0]
                    },
                    extra: [0.0; 4],
                });
            }
            if normals_opt.is_none() {
                compute_vertex_normals(&mut vertices, &indices);
            }
            let mat_name = prim.material().name().unwrap_or("").to_string();
            out.push(CollectedMesh {
                mesh: MeshData { vertices, indices },
                mat_name,
                tyre_corner: corner,
                min,
                max,
            });
        }
    }

    for child in node.children() {
        walk_node(child, world, corner, blob, out);
    }
}

pub async fn load_car_model(base: &str) -> BuiltCar {
    match load_glb_car(base).await {
        Ok(car) => car,
        Err(err) => {
            console::warn_1(
                &format!("Car model failed to load; using the procedural car. ({err})").into(),
            );
            build_procedural_car()
        }
    }
}

async fn load_glb_car(base: &str) -> Result<BuiltCar, String> {
    let url = format!("{base}models/f1car.glb");
    let win = web_sys::window().ok_or("no window")?;
    let resp_val = JsFuture::from(win.fetch_with_str(&url))
        .await
        .map_err(|e| format!("{e:?}"))?;
    let resp: Response = resp_val.dyn_into().map_err(|e| format!("{e:?}"))?;
    if !resp.ok() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let ab = JsFuture::from(resp.array_buffer().map_err(|e| format!("{e:?}"))?)
        .await
        .map_err(|e| format!("{e:?}"))?;
    let bytes = js_sys::Uint8Array::new(&ab).to_vec();

    let gltf =
        Gltf::from_slice_without_validation(&bytes).map_err(|e| format!("GLB parse: {e}"))?;
    let blob = gltf
        .blob
        .as_deref()
        .ok_or_else(|| "GLB missing binary buffer".to_string())?;

    let scale = WHEELBASE_M / WHEELBASE_UNITS;
    let base_transform =
        Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2) * Mat4::from_scale(Vec3::splat(scale));

    let mut collected = Vec::new();
    for scene in gltf.scenes() {
        for node in scene.nodes() {
            walk_node(node, base_transform, None, blob, &mut collected);
        }
    }
    if collected.is_empty() {
        return Err("GLB contained no meshes".into());
    }

    // Overall bounding box to center X/Z and stand car on y = 0.
    let mut g_min = Vec3::splat(f32::INFINITY);
    let mut g_max = Vec3::splat(f32::NEG_INFINITY);
    for c in &collected {
        g_min = g_min.min(c.min);
        g_max = g_max.max(c.max);
    }
    let shift = Vec3::new(
        -(g_min.x + g_max.x) / 2.0,
        -g_min.y,
        -(g_min.z + g_max.z) / 2.0,
    );

    let mats = car_materials();
    let mut body_parts = Vec::new();
    let mut tyre_boxes: Vec<(Corner, Vec3, Vec3)> = Vec::new();

    for mut c in collected {
        c.min += shift;
        c.max += shift;
        if let Some(corner) = c.tyre_corner {
            if let Some(existing) = tyre_boxes.iter_mut().find(|(co, _, _)| *co == corner) {
                existing.1 = existing.1.min(c.min);
                existing.2 = existing.2.max(c.max);
            } else {
                tyre_boxes.push((corner, c.min, c.max));
            }
            continue; // Hide built-in tyres; replace with procedural demand-shader wheels
        }
        for v in &mut c.mesh.vertices {
            v.position[0] += shift.x;
            v.position[1] += shift.y;
            v.position[2] += shift.z;
        }
        body_parts.push(CarPart {
            mesh: c.mesh,
            mat: recolour_material(&c.mat_name, &mats),
        });
    }

    if tyre_boxes.len() != 4 {
        return Err(format!("expected 4 tyre nodes, found {}", tyre_boxes.len()));
    }

    let mut tyres = Vec::with_capacity(4);
    for (corner, bmin, bmax) in tyre_boxes {
        let size = bmax - bmin;
        let center = (bmin + bmax) * 0.5;
        let radius = size.y * 0.5;
        let spec = TyreSpec {
            radius,
            width: size.z * 0.92,
            rim_radius: radius * 0.62,
        };
        let (rim_mesh, hub_mesh) = wheel_rim_and_hub(spec);
        tyres.push(CarTyreSlot {
            corner,
            pos: center,
            rot_y: if center.z < 0.0 {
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

    Ok(BuiltCar {
        body_parts,
        tyres,
        bbox_min: g_min + shift,
        bbox_max: g_max + shift,
    })
}
