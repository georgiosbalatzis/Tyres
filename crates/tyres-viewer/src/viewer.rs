use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};
use js_sys::{Array, Function};
use serde::Deserialize;
use tyres_core::domain::derived_metrics::{Corner, derive_view, heat_colour_rgb_srgb};
use tyres_core::domain::schema::{RaceRecord, TrackShape};
use tyres_core::ui::strings::{
    PAGE_VIEWER_CONTEXT_LOST, STRINGS_EL, page_viewer_aria_car, page_viewer_aria_circuit,
    page_viewer_aria_tyres,
};
use tyres_core::ui::templates::{Mode, ViewState, sorted_compounds};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{
    Document, Event, HtmlCanvasElement, HtmlElement, IntersectionObserver,
    IntersectionObserverEntry, KeyboardEvent, PointerEvent, ResizeObserver, TouchEvent, WheelEvent,
    Window,
};
use wgpu::util::DeviceExt;

use crate::geometry::{
    BuiltCar, MaterialProps, MeshData, REAR_TYRE, Vertex, car_materials, contact_shadow_quad,
    hex_linear, ribbon_geometry, srgb_to_linear, tyre_geometry, wheel_rim_and_hub,
};
use crate::model::load_car_model;

const FOV_Y_RAD: f32 = 32.0_f32.to_radians();
const NEAR: f32 = 0.1;
const FAR: f32 = 100.0;
const MIN_POLAR: f32 = 0.18;
const MAX_POLAR: f32 = 1.45;
const MAX_OBJECTS: usize = 256;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ViewerConfig {
    base: String,
    record: RaceRecord,
    track: Option<TrackShape>,
    view: ViewState,
    reduced_motion: bool,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    key_dir_int: [f32; 4],
    rim_dir_int: [f32; 4],
    key_color: [f32; 4],
    rim_color: [f32; 4],
    hemi_sky: [f32; 4],
    hemi_ground: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct ObjectUniform {
    model: [[f32; 4]; 4],
    base_color: [f32; 4],
    flags: [f32; 4],
    heat_mix: [f32; 4],
    compound_mix: [f32; 4],
    select_pad: [f32; 4],
}

struct GpuMesh {
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
    index_count: u32,
}

impl GpuMesh {
    fn from_data(device: &wgpu::Device, data: &MeshData) -> Self {
        let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh-vb"),
            contents: bytemuck::cast_slice(&data.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh-ib"),
            contents: bytemuck::cast_slice(&data.indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        Self {
            vb,
            ib,
            index_count: data.indices.len() as u32,
        }
    }
}

struct GpuCarPart {
    mesh: GpuMesh,
    mat: MaterialProps,
}

#[derive(Clone)]
struct TyreVisual {
    heat: Vec3,
    heat_mix: f32,
    pattern: f32,
    compound_color: Vec3,
    compound_mix: f32,
    selected: f32,
}

impl Default for TyreVisual {
    fn default() -> Self {
        Self {
            heat: Vec3::from_array(hex_linear("#4a5058")),
            heat_mix: 0.0,
            pattern: 2.0,
            compound_color: Vec3::from_array(hex_linear("#f5c518")),
            compound_mix: 0.0,
            selected: 0.0,
        }
    }
}

struct GpuCarTyre {
    corner: Corner,
    pos: Vec3,
    rot_y: f32,
    radius: f32,
    tyre_mesh: GpuMesh,
    rim_mesh: GpuMesh,
    hub_mesh: GpuMesh,
    visual: TyreVisual,
}

struct GpuCar {
    body: Vec<GpuCarPart>,
    tyres: Vec<GpuCarTyre>,
    bbox_min: Vec3,
    bbox_max: Vec3,
}

struct BenchTyre {
    pos: Vec3,
    rot_y: f32,
    visible: bool,
    compound: Option<String>,
    visual: TyreVisual,
}

struct GpuCircuit {
    casing: GpuMesh,
    surface: GpuMesh,
    bbox_min: Vec3,
    bbox_max: Vec3,
    progress: f32,
}

struct Framing {
    pos: Vec3,
    target: Vec3,
    min: f32,
    max: f32,
}

fn framing_for(mode: Mode) -> Framing {
    match mode {
        Mode::Circuit => Framing {
            pos: Vec3::new(0.0, 5.3, 3.5),
            target: Vec3::new(0.0, 0.0, 0.1),
            min: 3.0,
            max: 12.0,
        },
        Mode::Tyres => Framing {
            pos: Vec3::new(0.5, 1.15, 3.9),
            target: Vec3::new(0.0, 0.34, 0.0),
            min: 2.2,
            max: 6.5,
        },
        _ => Framing {
            pos: Vec3::new(3.7, 2.5, 7.4),
            target: Vec3::new(0.0, 0.4, 0.0),
            min: 4.2,
            max: 13.0,
        },
    }
}

fn compound_hex(label: &str) -> &'static str {
    match label {
        "hard" => "#f2f1ec",
        "medium" => "#f5c518",
        "soft" => "#e5322d",
        _ => "#959ca5",
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

fn vec_to_spherical(v: Vec3) -> (f32, f32, f32) {
    let r = v.length().max(1e-4);
    let phi = (v.y / r).clamp(-1.0, 1.0).acos();
    let theta = v.x.atan2(v.z);
    (theta, phi, r)
}

fn spherical_to_vec(theta: f32, phi: f32, r: f32) -> Vec3 {
    let sin_phi = phi.sin();
    Vec3::new(
        r * sin_phi * theta.sin(),
        r * phi.cos(),
        r * sin_phi * theta.cos(),
    )
}

#[derive(Clone)]
struct CameraTween {
    t0: f64,
    dur: f64,
    from_pos: Vec3,
    to_pos: Vec3,
    from_target: Vec3,
    to_target: Vec3,
    orbit_nudge: Option<(f32, f32, f32, f32)>, // (theta0, phi0, r0, dtheta)
}

#[derive(Clone)]
struct TyreTween {
    t0: f64,
    dur: f64,
    from_heat: Vec3,
    to_heat: Vec3,
    from_mix: f32,
    from_sel: f32,
    to_sel: f32,
}

#[derive(Clone)]
struct BenchTween {
    t0: f64,
    dur: f64,
    from_col: Vec3,
    to_col: Vec3,
    from_z: f32,
    to_z: f32,
    from_sel: f32,
    to_sel: f32,
}

#[derive(Clone)]
struct ScalarTween {
    t0: f64,
    dur: f64,
}

struct ViewerState {
    host: HtmlElement,
    canvas: HtmlCanvasElement,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    depth_view: wgpu::TextureView,
    opaque_pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    cam_buf: wgpu::Buffer,
    cam_bg: wgpu::BindGroup,
    obj_buf: wgpu::Buffer,
    obj_bg: wgpu::BindGroup,
    obj_stride: usize,
    pixel_ratio: f32,
    width: u32,
    height: u32,
    aspect: f32,

    // Content
    record: RaceRecord,
    track: Option<TrackShape>,
    view: ViewState,
    reduced_motion: bool,
    car: GpuCar,
    car_shadow: GpuMesh,
    bench_tyre_mesh: GpuMesh,
    bench_rim_mesh: GpuMesh,
    bench_hub_mesh: GpuMesh,
    bench_shadow: GpuMesh,
    bench: [BenchTyre; 3],
    circuit: Option<GpuCircuit>,
    circuit_drawn_for: Option<String>,
    rim_intensity: f32,

    // Camera & orbit controls
    cam_pos: Vec3,
    cam_target: Vec3,
    min_dist: f32,
    max_dist: f32,
    vel_theta: f32,
    vel_phi: f32,
    vel_zoom: f32,
    auto_rotate_wanted: bool,
    auto_rotate_active: bool,
    resume_timer: Option<i32>,

    // Tweens
    cam_tween: Option<CameraTween>,
    car_tyre_tweens: HashMap<Corner, TyreTween>,
    bench_tweens: [Option<BenchTween>; 3],
    circuit_tween: Option<ScalarTween>,
    rim_tween: Option<ScalarTween>,

    // Pointer / touch drag state
    dragging: bool,
    down_xy: Option<(f32, f32)>,
    last_xy: (f32, f32),
    last_pinch: Option<f32>,

    // Lifecycle
    raf_id: Option<i32>,
    last_frame_ms: f64,
    on_screen: bool,
    page_visible: bool,
    failed: bool,
    on_pick: Function,
    on_failure: Function,
    ro: Option<ResizeObserver>,
    io: Option<IntersectionObserver>,
}

fn win() -> Window {
    web_sys::window().expect("window")
}

fn doc() -> Document {
    win().document().expect("document")
}

fn perf_now() -> f64 {
    win().performance().map(|p| p.now()).unwrap_or(0.0)
}

fn make_depth_view(device: &wgpu::Device, w: u32, h: u32) -> wgpu::TextureView {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth"),
        size: wgpu::Extent3d {
            width: w.max(1),
            height: h.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth24Plus,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}

fn bbox_of_mesh(m: &MeshData) -> (Vec3, Vec3) {
    let mut mn = Vec3::splat(f32::INFINITY);
    let mut mx = Vec3::splat(f32::NEG_INFINITY);
    for v in &m.vertices {
        let p = Vec3::from_array(v.position);
        mn = mn.min(p);
        mx = mx.max(p);
    }
    (mn, mx)
}

impl ViewerState {
    fn is_3d_mode(&self) -> bool {
        matches!(self.view.mode, Mode::Car | Mode::Circuit | Mode::Tyres)
    }

    fn aria_label(&self) -> String {
        match self.view.mode {
            Mode::Car => {
                page_viewer_aria_car(&STRINGS_EL.demand_view(self.view.car_view).to_lowercase())
            }
            Mode::Circuit => page_viewer_aria_circuit(self.record.circuit.name.as_deref()),
            _ => {
                let list = sorted_compounds(&self.record)
                    .into_iter()
                    .map(|c| format!("{} {}", c.compound, STRINGS_EL.compound(&c.race_label)))
                    .collect::<Vec<_>>()
                    .join(", ");
                page_viewer_aria_tyres(&list)
            }
        }
    }

    fn subject_bbox(&self, mode: Mode) -> Option<(Vec3, Vec3)> {
        match mode {
            Mode::Car => Some((self.car.bbox_min, self.car.bbox_max)),
            Mode::Circuit => self.circuit.as_ref().map(|c| (c.bbox_min, c.bbox_max)),
            Mode::Tyres => Some((Vec3::new(-1.55, 0.0, -0.45), Vec3::new(1.55, 0.72, 0.85))),
            _ => None,
        }
    }

    fn fit_scale(&self, mode: Mode, target: Vec3, dir: Vec3) -> f32 {
        let Some((bmin, bmax)) = self.subject_bbox(mode) else {
            return (1.45 / self.aspect.max(0.2)).clamp(1.0, 1.9);
        };
        let proj = Mat4::perspective_rh(FOV_Y_RAD, self.aspect.max(0.1), NEAR, FAR);
        let fits = |k: f32| -> bool {
            let pos = target + dir * k;
            let vp = proj * Mat4::look_at_rh(pos, target, Vec3::Y);
            for i in 0..8 {
                let c = Vec3::new(
                    if i & 1 != 0 { bmax.x } else { bmin.x },
                    if i & 2 != 0 { bmax.y } else { bmin.y },
                    if i & 4 != 0 { bmax.z } else { bmin.z },
                );
                let clip = vp * Vec4::new(c.x, c.y, c.z, 1.0);
                if clip.w <= 0.0 {
                    return false;
                }
                let ndc = clip.truncate() / clip.w;
                if ndc.x.abs() > 0.9 || ndc.y > 0.74 || ndc.y < -0.86 || ndc.z > 1.0 {
                    return false;
                }
            }
            true
        };
        let mut lo = 0.3_f32;
        let mut hi = 4.0_f32;
        for _ in 0..14 {
            let mid = (lo + hi) * 0.5;
            if fits(mid) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        hi
    }

    fn frame_mode(&mut self, mode: Mode, dur_ms: f64) {
        if !matches!(mode, Mode::Car | Mode::Circuit | Mode::Tyres) {
            return;
        }
        let f = framing_for(mode);
        let dir = f.pos - f.target;
        let s = self.fit_scale(mode, f.target, dir);
        let pos = f.target + dir * s;
        self.min_dist = f.min * s * 0.85;
        self.max_dist = f.max * s;
        self.vel_theta = 0.0;
        self.vel_phi = 0.0;
        self.vel_zoom = 0.0;
        if self.reduced_motion || dur_ms <= 0.0 {
            self.cam_pos = pos;
            self.cam_target = f.target;
            self.cam_tween = None;
        } else {
            self.cam_tween = Some(CameraTween {
                t0: perf_now(),
                dur: dur_ms,
                from_pos: self.cam_pos,
                to_pos: pos,
                from_target: self.cam_target,
                to_target: f.target,
                orbit_nudge: None,
            });
        }
    }

    fn orbit_by(&mut self, d_theta: f32, d_phi: f32, zoom: f32) {
        let (mut theta, mut phi, mut r) = vec_to_spherical(self.cam_pos - self.cam_target);
        theta += d_theta;
        phi = (phi + d_phi).clamp(MIN_POLAR, MAX_POLAR);
        r = (r * zoom).clamp(self.min_dist, self.max_dist);
        self.cam_pos = self.cam_target + spherical_to_vec(theta, phi, r);
    }

    fn apply_car_view(&mut self, dur_ms: f64) {
        let derived = derive_view(&self.record, self.view.car_view);
        let pat = derived.pattern.id();
        let now = perf_now();
        for tyre in &mut self.car.tyres {
            tyre.visual.pattern = pat;
            let to_heat = Vec3::from_array(srgb_to_linear(heat_colour_rgb_srgb(
                derived.corners.get(tyre.corner).intensity,
            )));
            let to_sel = if self.view.corner == Some(tyre.corner) {
                1.0
            } else {
                0.0
            };
            if self.reduced_motion || dur_ms <= 0.0 {
                tyre.visual.heat = to_heat;
                tyre.visual.heat_mix = 1.0;
                tyre.visual.selected = to_sel;
                self.car_tyre_tweens.remove(&tyre.corner);
            } else {
                self.car_tyre_tweens.insert(
                    tyre.corner,
                    TyreTween {
                        t0: now,
                        dur: dur_ms,
                        from_heat: tyre.visual.heat,
                        to_heat,
                        from_mix: tyre.visual.heat_mix,
                        from_sel: tyre.visual.selected,
                        to_sel,
                    },
                );
            }
        }
    }

    fn apply_compounds(&mut self, dur_ms: f64) {
        let list = sorted_compounds(&self.record);
        let selected = self
            .view
            .compound
            .clone()
            .or_else(|| list.get(1).map(|c| c.compound.clone()))
            .or_else(|| list.first().map(|c| c.compound.clone()));
        let now = perf_now();
        for (i, b) in self.bench.iter_mut().enumerate() {
            if let Some(c) = list.get(i) {
                b.visible = true;
                b.compound = Some(c.compound.clone());
                b.visual.heat_mix = 0.0;
                let to_col = Vec3::from_array(hex_linear(compound_hex(&c.race_label)));
                let is_sel = selected.as_deref() == Some(c.compound.as_str());
                let to_z = if is_sel { 0.45 } else { 0.0 };
                let to_sel = if is_sel { 0.6 } else { 0.0 };
                if self.reduced_motion || dur_ms <= 0.0 {
                    b.visual.compound_color = to_col;
                    b.visual.compound_mix = 1.0;
                    b.pos.z = to_z;
                    b.visual.selected = to_sel;
                    self.bench_tweens[i] = None;
                } else {
                    self.bench_tweens[i] = Some(BenchTween {
                        t0: now,
                        dur: dur_ms,
                        from_col: b.visual.compound_color,
                        to_col,
                        from_z: b.pos.z,
                        to_z,
                        from_sel: b.visual.selected,
                        to_sel,
                    });
                }
            } else {
                b.visible = false;
                b.compound = None;
                self.bench_tweens[i] = None;
            }
        }
    }

    fn rebuild_circuit(&mut self) {
        self.circuit = self.track.as_ref().map(|tr| {
            let casing_data = ribbon_geometry(tr, 0.12, 0.014);
            let surface_data = ribbon_geometry(tr, 0.048, 0.055);
            let (cmin, cmax) = bbox_of_mesh(&casing_data);
            let (smin, smax) = bbox_of_mesh(&surface_data);
            GpuCircuit {
                casing: GpuMesh::from_data(&self.device, &casing_data),
                surface: GpuMesh::from_data(&self.device, &surface_data),
                bbox_min: cmin.min(smin),
                bbox_max: cmax.max(smax),
                progress: 1.0,
            }
        });
        self.circuit_drawn_for = None;
    }

    fn draw_circuit_if_needed(&mut self) {
        if self.view.mode != Mode::Circuit
            || self.circuit.is_none()
            || self.circuit_drawn_for.as_deref() == Some(self.record.id.as_str())
        {
            return;
        }
        self.circuit_drawn_for = Some(self.record.id.clone());
        if self.reduced_motion {
            if let Some(c) = self.circuit.as_mut() {
                c.progress = 1.0;
            }
            self.circuit_tween = None;
        } else {
            if let Some(c) = self.circuit.as_mut() {
                c.progress = 0.0;
            }
            self.circuit_tween = Some(ScalarTween {
                t0: perf_now(),
                dur: 600.0,
            });
        }
    }

    fn sync_mode_attrs(&mut self) {
        self.auto_rotate_active = self.auto_rotate_wanted && self.view.mode != Mode::Circuit;
        let _ = self.canvas.set_attribute("aria-label", &self.aria_label());
    }

    fn resize(&mut self, css_w: u32, css_h: u32) {
        if css_w == 0 || css_h == 0 {
            return;
        }
        let pw = ((css_w as f32 * self.pixel_ratio).round() as u32).max(1);
        let ph = ((css_h as f32 * self.pixel_ratio).round() as u32).max(1);
        self.canvas.set_width(pw);
        self.canvas.set_height(ph);
        self.width = pw;
        self.height = ph;
        self.config.width = pw;
        self.config.height = ph;
        self.surface.configure(&self.device, &self.config);
        self.depth_view = make_depth_view(&self.device, pw, ph);
        let before = self.aspect;
        self.aspect = css_w as f32 / css_h as f32;
        if before > 0.0 && ((self.aspect - before).abs() / before) > 0.1 {
            self.frame_mode(self.view.mode, 0.0);
        }
    }

    fn has_active_animation(&self) -> bool {
        self.cam_tween.is_some()
            || !self.car_tyre_tweens.is_empty()
            || self.bench_tweens.iter().any(Option::is_some)
            || self.circuit_tween.is_some()
            || self.rim_tween.is_some()
            || self.auto_rotate_active
            || self.vel_theta.abs() > 1e-4
            || self.vel_phi.abs() > 1e-4
            || self.vel_zoom.abs() > 1e-4
    }

    fn step_animations(&mut self, now: f64) {
        let dt = ((now - self.last_frame_ms) / 1000.0).clamp(0.0, 0.05) as f32;
        self.last_frame_ms = now;

        // Camera tween
        if let Some(tw) = self.cam_tween.clone() {
            let k = ((now - tw.t0) / tw.dur).clamp(0.0, 1.0) as f32;
            let e = ease_out_cubic(k);
            if let Some((t0, p0, r0, dt_angle)) = tw.orbit_nudge {
                self.cam_pos = self.cam_target + spherical_to_vec(t0 + dt_angle * e, p0, r0);
            } else {
                self.cam_pos = tw.from_pos.lerp(tw.to_pos, e);
                self.cam_target = tw.from_target.lerp(tw.to_target, e);
            }
            if k >= 1.0 {
                self.cam_tween = None;
            }
        } else {
            // Damped orbit + auto-rotate
            let mut d_theta = self.vel_theta;
            if self.auto_rotate_active && !self.dragging {
                d_theta += 0.9 * 0.25 * dt;
            }
            if d_theta.abs() > 1e-5 || self.vel_phi.abs() > 1e-5 || self.vel_zoom.abs() > 1e-5 {
                let zoom = (1.0 + self.vel_zoom).clamp(0.8, 1.25);
                self.orbit_by(d_theta, self.vel_phi, zoom);
                let damp = 0.88_f32;
                self.vel_theta *= damp;
                self.vel_phi *= damp;
                self.vel_zoom *= damp;
                if self.vel_theta.abs() < 1e-4 {
                    self.vel_theta = 0.0;
                }
                if self.vel_phi.abs() < 1e-4 {
                    self.vel_phi = 0.0;
                }
                if self.vel_zoom.abs() < 1e-4 {
                    self.vel_zoom = 0.0;
                }
            }
        }

        // Car tyre tweens
        let mut done_corners = Vec::new();
        for tyre in &mut self.car.tyres {
            if let Some(tw) = self.car_tyre_tweens.get(&tyre.corner) {
                let k = ((now - tw.t0) / tw.dur).clamp(0.0, 1.0) as f32;
                let e = ease_out_cubic(k);
                tyre.visual.heat = tw.from_heat.lerp(tw.to_heat, e);
                tyre.visual.heat_mix = tw.from_mix + (1.0 - tw.from_mix) * e;
                tyre.visual.selected = tw.from_sel + (tw.to_sel - tw.from_sel) * e;
                if k >= 1.0 {
                    done_corners.push(tyre.corner);
                }
            }
        }
        for c in done_corners {
            self.car_tyre_tweens.remove(&c);
        }

        // Bench tyre tweens
        for i in 0..3 {
            if let Some(tw) = self.bench_tweens[i].clone() {
                let k = ((now - tw.t0) / tw.dur).clamp(0.0, 1.0) as f32;
                let e = ease_out_cubic(k);
                self.bench[i].visual.compound_color = tw.from_col.lerp(tw.to_col, e);
                self.bench[i].visual.compound_mix = 1.0;
                self.bench[i].pos.z = tw.from_z + (tw.to_z - tw.from_z) * e;
                self.bench[i].visual.selected = tw.from_sel + (tw.to_sel - tw.from_sel) * e;
                if k >= 1.0 {
                    self.bench_tweens[i] = None;
                }
            }
        }

        // Circuit draw-on tween
        if let Some(tw) = self.circuit_tween.clone() {
            let k = ((now - tw.t0) / tw.dur).clamp(0.0, 1.0) as f32;
            if let Some(c) = self.circuit.as_mut() {
                c.progress = ease_out_cubic(k);
            }
            if k >= 1.0 {
                self.circuit_tween = None;
            }
        }

        // Rim-light race-switch pulse
        if let Some(tw) = self.rim_tween.clone() {
            let k = ((now - tw.t0) / tw.dur).clamp(0.0, 1.0) as f32;
            self.rim_intensity = 2.6 + (ease_out_cubic(k) * std::f32::consts::PI).sin() * 1.4;
            if k >= 1.0 {
                self.rim_intensity = 2.6;
                self.rim_tween = None;
            }
        }
    }

    fn pick_at(&self, client_x: f32, client_y: f32) -> Option<String> {
        let rect = self.canvas.get_bounding_client_rect();
        if rect.width() <= 0.0 || rect.height() <= 0.0 {
            return None;
        }
        let ndc_x = ((client_x - rect.left() as f32) / rect.width() as f32) * 2.0 - 1.0;
        let ndc_y = -(((client_y - rect.top() as f32) / rect.height() as f32) * 2.0 - 1.0);
        let proj = Mat4::perspective_rh(FOV_Y_RAD, self.aspect.max(0.1), NEAR, FAR);
        let view = Mat4::look_at_rh(self.cam_pos, self.cam_target, Vec3::Y);
        let inv_vp = (proj * view).inverse();
        let p_near = inv_vp * Vec4::new(ndc_x, ndc_y, 0.0, 1.0);
        let p_far = inv_vp * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);
        let ro = p_near.truncate() / p_near.w;
        let rd = (p_far.truncate() / p_far.w - ro).normalize();

        let hit_sphere = |center: Vec3, radius: f32| -> Option<f32> {
            let oc = ro - center;
            let b = oc.dot(rd);
            let c = oc.dot(oc) - radius * radius;
            let disc = b * b - c;
            if disc < 0.0 {
                return None;
            }
            let t = -b - disc.sqrt();
            if t > 0.0 { Some(t) } else { None }
        };

        if self.view.mode == Mode::Car {
            let mut best: Option<(f32, Corner)> = None;
            for t in &self.car.tyres {
                if let Some(dist) = hit_sphere(t.pos, t.radius * 1.15)
                    && best.map(|b| dist < b.0).unwrap_or(true)
                {
                    best = Some((dist, t.corner));
                }
            }
            return best.map(|(_, c)| format!(r#"{{"corner":"{}"}}"#, c.as_str()));
        }
        if self.view.mode == Mode::Tyres {
            let mut best: Option<(f32, &str)> = None;
            for b in &self.bench {
                if !b.visible {
                    continue;
                }
                if let Some(comp) = b.compound.as_deref()
                    && let Some(dist) = hit_sphere(b.pos, REAR_TYRE.radius * 1.15)
                    && best.map(|x| dist < x.0).unwrap_or(true)
                {
                    best = Some((dist, comp));
                }
            }
            return best.map(|(_, c)| {
                format!(
                    r#"{{"compound":{}}}"#,
                    serde_json::to_string(c).unwrap_or_else(|_| "\"\"".into())
                )
            });
        }
        None
    }

    fn render(&mut self) {
        if self.failed || self.width == 0 || self.height == 0 {
            return;
        }
        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(_) => {
                self.surface.configure(&self.device, &self.config);
                match self.surface.get_current_texture() {
                    Ok(f) => f,
                    Err(_) => return,
                }
            }
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let proj = Mat4::perspective_rh(FOV_Y_RAD, self.aspect.max(0.1), NEAR, FAR);
        let view_mat = Mat4::look_at_rh(self.cam_pos, self.cam_target, Vec3::Y);
        let cam_u = CameraUniform {
            view_proj: (proj * view_mat).to_cols_array_2d(),
            camera_pos: [self.cam_pos.x, self.cam_pos.y, self.cam_pos.z, 1.0],
            key_dir_int: [3.0, 5.0, 3.0, 2.4],
            rim_dir_int: [-4.5, 3.0, -3.5, self.rim_intensity],
            key_color: [1.0, 0.94, 0.86, 1.0],
            rim_color: [0.81, 0.89, 1.0, 1.0],
            hemi_sky: [0.73, 0.81, 0.86, 0.55],
            hemi_ground: [0.08, 0.09, 0.10, 1.0],
        };
        self.queue
            .write_buffer(&self.cam_buf, 0, bytemuck::bytes_of(&cam_u));

        // Build draw list and pack ObjectUniform slots
        let mats = car_materials();
        enum DrawTarget {
            CarBody(usize),
            CarTyre(usize),
            CarRim(usize),
            CarHub(usize),
            CarShadow,
            BenchTyre,
            BenchRim,
            BenchHub,
            BenchShadow,
            CircuitCasing,
            CircuitSurface,
        }
        let mut draws: Vec<(DrawTarget, bool, ObjectUniform, u32)> = Vec::new();

        let make_std = |model: Mat4, m: MaterialProps| ObjectUniform {
            model: model.to_cols_array_2d(),
            base_color: [m.color[0], m.color[1], m.color[2], m.roughness],
            flags: [m.metalness, 0.0, 0.0, 0.0],
            heat_mix: [0.0; 4],
            compound_mix: [0.0; 4],
            select_pad: [0.0; 4],
        };
        let make_tyre = |model: Mat4, v: &TyreVisual| ObjectUniform {
            model: model.to_cols_array_2d(),
            base_color: [
                mats.rubber.color[0],
                mats.rubber.color[1],
                mats.rubber.color[2],
                mats.rubber.roughness,
            ],
            flags: [0.0, 1.0, 0.0, v.pattern],
            heat_mix: [v.heat.x, v.heat.y, v.heat.z, v.heat_mix],
            compound_mix: [
                v.compound_color.x,
                v.compound_color.y,
                v.compound_color.z,
                v.compound_mix,
            ],
            select_pad: [v.selected, 0.0, 0.0, 0.0],
        };
        let make_shadow = || ObjectUniform {
            model: Mat4::IDENTITY.to_cols_array_2d(),
            base_color: [0.0; 4],
            flags: [0.0, 0.0, 1.0, 0.0],
            heat_mix: [0.0; 4],
            compound_mix: [0.0; 4],
            select_pad: [0.0; 4],
        };

        match self.view.mode {
            Mode::Car => {
                draws.push((
                    DrawTarget::CarShadow,
                    true,
                    make_shadow(),
                    self.car_shadow.index_count,
                ));
                for (i, part) in self.car.body.iter().enumerate() {
                    draws.push((
                        DrawTarget::CarBody(i),
                        false,
                        make_std(Mat4::IDENTITY, part.mat),
                        part.mesh.index_count,
                    ));
                }
                for (i, t) in self.car.tyres.iter().enumerate() {
                    let model = Mat4::from_translation(t.pos) * Mat4::from_rotation_y(t.rot_y);
                    draws.push((
                        DrawTarget::CarTyre(i),
                        false,
                        make_tyre(model, &t.visual),
                        t.tyre_mesh.index_count,
                    ));
                    draws.push((
                        DrawTarget::CarRim(i),
                        false,
                        make_std(model, mats.rim),
                        t.rim_mesh.index_count,
                    ));
                    draws.push((
                        DrawTarget::CarHub(i),
                        false,
                        make_std(model, mats.hub),
                        t.hub_mesh.index_count,
                    ));
                }
            }
            Mode::Tyres => {
                draws.push((
                    DrawTarget::BenchShadow,
                    true,
                    make_shadow(),
                    self.bench_shadow.index_count,
                ));
                for b in &self.bench {
                    if !b.visible {
                        continue;
                    }
                    let model = Mat4::from_translation(b.pos) * Mat4::from_rotation_y(b.rot_y);
                    draws.push((
                        DrawTarget::BenchTyre,
                        false,
                        make_tyre(model, &b.visual),
                        self.bench_tyre_mesh.index_count,
                    ));
                    draws.push((
                        DrawTarget::BenchRim,
                        false,
                        make_std(model, mats.rim),
                        self.bench_rim_mesh.index_count,
                    ));
                    draws.push((
                        DrawTarget::BenchHub,
                        false,
                        make_std(model, mats.hub),
                        self.bench_hub_mesh.index_count,
                    ));
                }
            }
            Mode::Circuit => {
                if let Some(c) = &self.circuit {
                    let k = c.progress.clamp(0.0, 1.0);
                    let snap = |count: u32| -> u32 {
                        if k >= 1.0 {
                            count
                        } else {
                            ((count as f32 * k / 18.0).floor() as u32) * 18
                        }
                    };
                    let casing_mat = MaterialProps {
                        color: hex_linear("#3a4047"),
                        roughness: 0.8,
                        metalness: 0.1,
                    };
                    let surface_mat = MaterialProps {
                        color: hex_linear("#ebe7df"),
                        roughness: 0.62,
                        metalness: 0.0,
                    };
                    let cc = snap(c.casing.index_count);
                    let sc = snap(c.surface.index_count);
                    if cc > 0 {
                        draws.push((
                            DrawTarget::CircuitCasing,
                            false,
                            make_std(Mat4::IDENTITY, casing_mat),
                            cc,
                        ));
                    }
                    if sc > 0 {
                        draws.push((
                            DrawTarget::CircuitSurface,
                            false,
                            make_std(Mat4::IDENTITY, surface_mat),
                            sc,
                        ));
                    }
                }
            }
            _ => {}
        }

        let draw_count = draws.len().min(MAX_OBJECTS);
        if draw_count > 0 {
            let mut staging = vec![0u8; draw_count * self.obj_stride];
            for (slot, (_, _, u, _)) in draws.iter().take(draw_count).enumerate() {
                let bytes = bytemuck::bytes_of(u);
                let off = slot * self.obj_stride;
                staging[off..off + bytes.len()].copy_from_slice(bytes);
            }
            self.queue.write_buffer(&self.obj_buf, 0, &staging);
        }

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("render-enc"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_bind_group(0, &self.cam_bg, &[]);

            // Draw shadows first (renderOrder -1), then opaque geometry.
            for pass_shadow in [true, false] {
                pass.set_pipeline(if pass_shadow {
                    &self.shadow_pipeline
                } else {
                    &self.opaque_pipeline
                });
                for (slot, (target, is_shadow, _, count)) in
                    draws.iter().take(draw_count).enumerate()
                {
                    if *is_shadow != pass_shadow || *count == 0 {
                        continue;
                    }
                    let mesh: &GpuMesh = match target {
                        DrawTarget::CarBody(i) => &self.car.body[*i].mesh,
                        DrawTarget::CarTyre(i) => &self.car.tyres[*i].tyre_mesh,
                        DrawTarget::CarRim(i) => &self.car.tyres[*i].rim_mesh,
                        DrawTarget::CarHub(i) => &self.car.tyres[*i].hub_mesh,
                        DrawTarget::CarShadow => &self.car_shadow,
                        DrawTarget::BenchTyre => &self.bench_tyre_mesh,
                        DrawTarget::BenchRim => &self.bench_rim_mesh,
                        DrawTarget::BenchHub => &self.bench_hub_mesh,
                        DrawTarget::BenchShadow => &self.bench_shadow,
                        DrawTarget::CircuitCasing => &self.circuit.as_ref().unwrap().casing,
                        DrawTarget::CircuitSurface => &self.circuit.as_ref().unwrap().surface,
                    };
                    let offset = (slot * self.obj_stride) as u32;
                    pass.set_bind_group(1, &self.obj_bg, &[offset]);
                    pass.set_vertex_buffer(0, mesh.vb.slice(..));
                    pass.set_index_buffer(mesh.ib.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..*count, 0, 0..1);
                }
            }
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
    }
}

fn schedule(st: &Rc<RefCell<ViewerState>>) {
    let should = {
        let s = st.borrow();
        s.raf_id.is_none() && !s.failed && s.on_screen && s.page_visible && s.is_3d_mode()
    };
    if !should {
        return;
    }
    let st_c = st.clone();
    let cb = Closure::once(move |now: f64| {
        let more = {
            let mut s = st_c.borrow_mut();
            s.raf_id = None;
            if s.failed {
                return;
            }
            s.step_animations(now);
            s.render();
            s.has_active_animation()
        };
        if more {
            schedule(&st_c);
        }
    });
    if let Ok(id) = win().request_animation_frame(cb.as_ref().unchecked_ref()) {
        st.borrow_mut().raf_id = Some(id);
    }
    cb.forget();
}

fn pause_auto_rotate(st: &Rc<RefCell<ViewerState>>) {
    {
        let mut s = st.borrow_mut();
        if let Some(tid) = s.resume_timer.take() {
            win().clear_timeout_with_handle(tid);
        }
        s.auto_rotate_active = false;
    }
    let st_c = st.clone();
    let cb = Closure::once(move || {
        {
            let mut s = st_c.borrow_mut();
            s.resume_timer = None;
            s.auto_rotate_active = s.auto_rotate_wanted && s.view.mode != Mode::Circuit;
        }
        schedule(&st_c);
    });
    if let Ok(tid) = win()
        .set_timeout_with_callback_and_timeout_and_arguments_0(cb.as_ref().unchecked_ref(), 3000)
    {
        st.borrow_mut().resume_timer = Some(tid);
    }
    cb.forget();
}

fn upload_car(device: &wgpu::Device, built: BuiltCar) -> GpuCar {
    let body = built
        .body_parts
        .into_iter()
        .map(|p| GpuCarPart {
            mesh: GpuMesh::from_data(device, &p.mesh),
            mat: p.mat,
        })
        .collect();
    let tyres = built
        .tyres
        .into_iter()
        .map(|t| GpuCarTyre {
            corner: t.corner,
            pos: t.pos,
            rot_y: t.rot_y,
            radius: t.spec.radius,
            tyre_mesh: GpuMesh::from_data(device, &t.tyre_mesh),
            rim_mesh: GpuMesh::from_data(device, &t.rim_mesh),
            hub_mesh: GpuMesh::from_data(device, &t.hub_mesh),
            visual: TyreVisual::default(),
        })
        .collect();
    GpuCar {
        body,
        tyres,
        bbox_min: built.bbox_min,
        bbox_max: built.bbox_max,
    }
}

#[wasm_bindgen]
pub struct ViewerHandle {
    state: Rc<RefCell<ViewerState>>,
}

#[wasm_bindgen]
impl ViewerHandle {
    pub fn set_race(&self, record_json: String, track_json: String, view_json: String) {
        let Ok(next_rec) = serde_json::from_str::<RaceRecord>(&record_json) else {
            return;
        };
        let next_track: Option<TrackShape> = serde_json::from_str(&track_json).ok().flatten();
        let Ok(next_view) = serde_json::from_str::<ViewState>(&view_json) else {
            return;
        };
        {
            let mut s = self.state.borrow_mut();
            if s.failed {
                return;
            }
            let track_changed = next_track.as_ref().map(|t| t.id.as_str())
                != s.track.as_ref().map(|t| t.id.as_str());
            s.record = next_rec;
            s.track = next_track;
            s.view = next_view;
            if track_changed {
                s.rebuild_circuit();
            } else {
                s.circuit_drawn_for = None;
            }
            s.sync_mode_attrs();
            if track_changed && s.view.mode == Mode::Circuit {
                s.frame_mode(Mode::Circuit, 450.0);
            }
            s.apply_car_view(700.0);
            s.apply_compounds(700.0);
            s.draw_circuit_if_needed();
            if !s.reduced_motion {
                s.rim_tween = Some(ScalarTween {
                    t0: perf_now(),
                    dur: 700.0,
                });
                if s.view.mode == Mode::Car && !s.auto_rotate_active {
                    let (t0, p0, r0) = vec_to_spherical(s.cam_pos - s.cam_target);
                    s.cam_tween = Some(CameraTween {
                        t0: perf_now(),
                        dur: 700.0,
                        from_pos: s.cam_pos,
                        to_pos: s.cam_pos,
                        from_target: s.cam_target,
                        to_target: s.cam_target,
                        orbit_nudge: Some((t0, p0, r0, 0.12)),
                    });
                }
            }
        }
        schedule(&self.state);
    }

    pub fn set_state(&self, view_json: String) {
        let Ok(next) = serde_json::from_str::<ViewState>(&view_json) else {
            return;
        };
        {
            let mut s = self.state.borrow_mut();
            if s.failed {
                return;
            }
            let mode_changed = next.mode != s.view.mode;
            s.view = next;
            s.sync_mode_attrs();
            if mode_changed {
                let m = s.view.mode;
                s.frame_mode(m, 450.0);
            }
            let dur = if mode_changed { 0.0 } else { 320.0 };
            s.apply_car_view(dur);
            s.apply_compounds(dur);
            s.draw_circuit_if_needed();
        }
        schedule(&self.state);
    }

    pub fn reset_camera(&self) {
        {
            let mut s = self.state.borrow_mut();
            if s.failed {
                return;
            }
            let mode = s.view.mode;
            s.frame_mode(mode, 450.0);
        }
        schedule(&self.state);
    }

    pub fn set_auto_rotate(&self, on: bool) {
        {
            let mut s = self.state.borrow_mut();
            if s.failed {
                return;
            }
            s.auto_rotate_wanted = on;
            s.auto_rotate_active = on && s.view.mode != Mode::Circuit;
        }
        schedule(&self.state);
    }

    pub fn dispose(&self) {
        let mut s = self.state.borrow_mut();
        if s.failed {
            return;
        }
        s.failed = true;
        if let Some(id) = s.raf_id.take() {
            let _ = win().cancel_animation_frame(id);
        }
        if let Some(tid) = s.resume_timer.take() {
            win().clear_timeout_with_handle(tid);
        }
        if let Some(ro) = s.ro.take() {
            ro.disconnect();
        }
        if let Some(io) = s.io.take() {
            io.disconnect();
        }
        s.canvas.remove();
    }
}

pub async fn create(
    host: HtmlElement,
    config_json: String,
    on_pick: Function,
    on_ready: Function,
    on_failure: Function,
) -> Result<ViewerHandle, JsValue> {
    let cfg: ViewerConfig = serde_json::from_str(&config_json)
        .map_err(|e| JsValue::from_str(&format!("invalid viewer config: {e}")))?;

    let coarse = win()
        .match_media("(pointer: coarse)")
        .ok()
        .flatten()
        .map(|m| m.matches())
        .unwrap_or(false);
    let dpr = (win().device_pixel_ratio() as f32).min(if coarse { 1.5 } else { 1.75 });

    let canvas: HtmlCanvasElement = doc().create_element("canvas")?.dyn_into()?;

    canvas.set_tab_index(0);
    let _ = canvas.set_attribute("role", "application");
    let _ = canvas.set_attribute("aria-roledescription", "3D viewer");
    let _ = canvas.set_attribute("aria-describedby", "r-readout");
    let _ = canvas.set_attribute(
        "aria-keyshortcuts",
        "ArrowLeft ArrowRight ArrowUp ArrowDown + - Home",
    );

    let css_w = (host.client_width().max(1) as u32).max(1);
    let css_h = (host.client_height().max(1) as u32).max(1);
    let init_w = ((css_w as f32 * dpr).round() as u32).max(1);
    let init_h = ((css_h as f32 * dpr).round() as u32).max(1);
    canvas.set_width(init_w);
    canvas.set_height(init_h);
    host.append_child(&canvas)?;

    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::GL,
        ..Default::default()
    });
    let surface = instance
        .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
        .map_err(|e| {
            canvas.remove();
            JsValue::from_str(&format!("WebGL surface failed: {e}"))
        })?;

    let adapter = match instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        })
        .await
    {
        Some(a) => a,
        None => instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::None,
                compatible_surface: Some(&surface),
                force_fallback_adapter: true,
            })
            .await
            .ok_or_else(|| {
                canvas.remove();
                JsValue::from_str("WebGL adapter unavailable")
            })?,
    };

    let (device, queue) = adapter
        .request_device(
            &wgpu::DeviceDescriptor {
                label: Some("tyres-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                    .using_resolution(adapter.limits()),
                memory_hints: Default::default(),
            },
            None,
        )
        .await
        .map_err(|e| {
            canvas.remove();
            JsValue::from_str(&format!("WebGL device failed: {e}"))
        })?;

    let caps = surface.get_capabilities(&adapter);
    let format = caps
        .formats
        .iter()
        .copied()
        .find(|f| !f.is_srgb())
        .or_else(|| caps.formats.first().copied())
        .unwrap_or(wgpu::TextureFormat::Rgba8Unorm);
    let alpha_mode = caps
        .alpha_modes
        .iter()
        .copied()
        .find(|m| {
            matches!(
                m,
                wgpu::CompositeAlphaMode::PreMultiplied | wgpu::CompositeAlphaMode::PostMultiplied
            )
        })
        .unwrap_or(caps.alpha_modes[0]);
    let surface_config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: init_w,
        height: init_h,
        present_mode: wgpu::PresentMode::Fifo,
        alpha_mode,
        view_formats: vec![],
        desired_maximum_frame_latency: 2,
    };
    surface.configure(&device, &surface_config);
    let depth_view = make_depth_view(&device, init_w, init_h);

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("tyres-wgsl"),
        source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
    });

    let cam_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("cam-bgl"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let obj_bgl =
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("obj-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(
                        std::mem::size_of::<ObjectUniform>() as u64
                    ),
                },
                count: None,
            }],
        });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("tyres-pl"),
        bind_group_layouts: &[&cam_bgl, &obj_bgl],
        push_constant_ranges: &[],
    });

    let vertex_layout = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &[
            wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x3,
            },
            wgpu::VertexAttribute {
                offset: 12,
                shader_location: 1,
                format: wgpu::VertexFormat::Float32x3,
            },
            wgpu::VertexAttribute {
                offset: 24,
                shader_location: 2,
                format: wgpu::VertexFormat::Float32x4,
            },
        ],
    };

    let make_pipeline = |blend: wgpu::BlendState, depth_write: bool, label: &str| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: std::slice::from_ref(&vertex_layout),
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth24Plus,
                depth_write_enabled: depth_write,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        })
    };

    let opaque_pipeline = make_pipeline(wgpu::BlendState::REPLACE, true, "opaque");
    let shadow_pipeline = make_pipeline(wgpu::BlendState::ALPHA_BLENDING, false, "shadow");

    let cam_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("cam-buf"),
        size: std::mem::size_of::<CameraUniform>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let cam_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("cam-bg"),
        layout: &cam_bgl,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: cam_buf.as_entire_binding(),
        }],
    });

    let align = device.limits().min_uniform_buffer_offset_alignment as usize;
    let obj_size = std::mem::size_of::<ObjectUniform>();
    let obj_stride = obj_size.div_ceil(align) * align;
    let obj_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("obj-buf"),
        size: (obj_stride * MAX_OBJECTS) as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let obj_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("obj-bg"),
        layout: &obj_bgl,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &obj_buf,
                offset: 0,
                size: wgpu::BufferSize::new(obj_size as u64),
            }),
        }],
    });

    // Load GLB car model (or procedural fallback on failure)
    let built_car = load_car_model(&cfg.base).await;
    let car = upload_car(&device, built_car);
    let car_shadow = GpuMesh::from_data(&device, &contact_shadow_quad(6.4, 2.6));
    let bench_tyre_mesh = GpuMesh::from_data(&device, &tyre_geometry(REAR_TYRE, 72));
    let (b_rim, b_hub) = wheel_rim_and_hub(REAR_TYRE);
    let bench_rim_mesh = GpuMesh::from_data(&device, &b_rim);
    let bench_hub_mesh = GpuMesh::from_data(&device, &b_hub);
    let bench_shadow = GpuMesh::from_data(&device, &contact_shadow_quad(3.6, 1.4));

    let bench = [0, 1, 2].map(|i| BenchTyre {
        pos: Vec3::new((i as f32 - 1.0) * 1.05, REAR_TYRE.radius, 0.0),
        rot_y: -0.38,
        visible: false,
        compound: None,
        visual: TyreVisual::default(),
    });

    let f_car = framing_for(Mode::Car);
    let state = Rc::new(RefCell::new(ViewerState {
        host: host.clone(),
        canvas: canvas.clone(),
        device,
        queue,
        surface,
        config: surface_config,
        depth_view,
        opaque_pipeline,
        shadow_pipeline,
        cam_buf,
        cam_bg,
        obj_buf,
        obj_bg,
        obj_stride,
        pixel_ratio: dpr,
        width: init_w,
        height: init_h,
        aspect: css_w as f32 / css_h as f32,
        record: cfg.record,
        track: cfg.track,
        view: cfg.view,
        reduced_motion: cfg.reduced_motion,
        car,
        car_shadow,
        bench_tyre_mesh,
        bench_rim_mesh,
        bench_hub_mesh,
        bench_shadow,
        bench,
        circuit: None,
        circuit_drawn_for: None,
        rim_intensity: 2.6,
        cam_pos: f_car.pos,
        cam_target: f_car.target,
        min_dist: f_car.min,
        max_dist: f_car.max,
        vel_theta: 0.0,
        vel_phi: 0.0,
        vel_zoom: 0.0,
        auto_rotate_wanted: false,
        auto_rotate_active: false,
        resume_timer: None,
        cam_tween: None,
        car_tyre_tweens: HashMap::new(),
        bench_tweens: [None, None, None],
        circuit_tween: None,
        rim_tween: None,
        dragging: false,
        down_xy: None,
        last_xy: (0.0, 0.0),
        last_pinch: None,
        raf_id: None,
        last_frame_ms: perf_now(),
        on_screen: true,
        page_visible: !doc().hidden(),
        failed: false,
        on_pick,
        on_failure,
        ro: None,
        io: None,
    }));

    // Initial layout & opening settle animation
    {
        let mut s = state.borrow_mut();
        s.rebuild_circuit();
        s.sync_mode_attrs();
        let m = s.view.mode;
        s.frame_mode(m, 0.0);
        s.apply_car_view(0.0);
        s.apply_compounds(0.0);
        if m == Mode::Car && !s.reduced_motion {
            let (t0, p0, r0) = vec_to_spherical(s.cam_pos - s.cam_target);
            s.cam_pos = s.cam_target + spherical_to_vec(t0 - 0.55, p0, r0 * 1.12);
            s.frame_mode(Mode::Car, 900.0);
        }
        s.render();
    }

    // Bind pointer, wheel, touch, keyboard, resize, intersection, visibility & context-lost listeners
    bind_viewer_events(&state);

    let _ = on_ready.call0(&JsValue::NULL);
    schedule(&state);

    Ok(ViewerHandle { state })
}

fn bind_viewer_events(st: &Rc<RefCell<ViewerState>>) {
    let canvas = st.borrow().canvas.clone();
    let host = st.borrow().host.clone();

    // Pointer down (mouse drag + tap picking)
    {
        let st_c = st.clone();
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |e: PointerEvent| {
            if e.pointer_type() == "touch" {
                return; // Touch handled via 2-finger TouchEvent so 1-finger scrolls page
            }
            let mut s = st_c.borrow_mut();
            s.dragging = true;
            s.down_xy = Some((e.client_x() as f32, e.client_y() as f32));
            s.last_xy = (e.client_x() as f32, e.client_y() as f32);
            s.cam_tween = None;
            s.auto_rotate_active = false;
            if let Some(tid) = s.resume_timer.take() {
                win().clear_timeout_with_handle(tid);
            }
        });
        let _ = canvas.add_event_listener_with_callback("pointerdown", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // Pointer move
    {
        let st_c = st.clone();
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |e: PointerEvent| {
            let moved = {
                let mut s = st_c.borrow_mut();
                if !s.dragging || e.pointer_type() == "touch" {
                    false
                } else {
                    let x = e.client_x() as f32;
                    let y = e.client_y() as f32;
                    let dx = x - s.last_xy.0;
                    let dy = y - s.last_xy.1;
                    s.last_xy = (x, y);
                    s.vel_theta -= dx * 0.0045;
                    s.vel_phi -= dy * 0.0045;
                    true
                }
            };
            if moved {
                schedule(&st_c);
            }
        });
        let _ = win().add_event_listener_with_callback("pointermove", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // Pointer up (end drag + ray pick on short tap)
    {
        let st_c = st.clone();
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |e: PointerEvent| {
            let (was_drag, pick_res, on_pick_fn) = {
                let mut s = st_c.borrow_mut();
                let was = s.dragging;
                s.dragging = false;
                let mut picked = None;
                if let Some((dx0, dy0)) = s.down_xy.take()
                    && (e.client_x() as f32 - dx0).hypot(e.client_y() as f32 - dy0) <= 6.0
                {
                    picked = s.pick_at(e.client_x() as f32, e.client_y() as f32);
                }
                (was, picked, s.on_pick.clone())
            };
            if let Some(json) = pick_res {
                let _ = on_pick_fn.call1(&JsValue::NULL, &JsValue::from_str(&json));
            }
            if was_drag {
                pause_auto_rotate(&st_c);
            }
        });
        let _ = canvas.add_event_listener_with_callback("pointerup", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // Wheel zoom
    {
        let st_c = st.clone();
        let cb = Closure::<dyn FnMut(WheelEvent)>::new(move |e: WheelEvent| {
            e.prevent_default();
            {
                let mut s = st_c.borrow_mut();
                s.cam_tween = None;
                let delta = (e.delta_y() as f32).clamp(-120.0, 120.0);
                s.vel_zoom += delta * 0.0007;
            }
            pause_auto_rotate(&st_c);
            schedule(&st_c);
        });
        let _ = canvas.add_event_listener_with_callback("wheel", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // Two-finger touch rotate & pinch zoom (1-finger scrolls page)
    {
        let st_c = st.clone();
        let cb = Closure::<dyn FnMut(TouchEvent)>::new(move |e: TouchEvent| {
            let touches = e.touches();
            if touches.length() == 2
                && let (Some(t0), Some(t1)) = (touches.get(0), touches.get(1))
            {
                e.prevent_default();
                let mx = (t0.client_x() + t1.client_x()) as f32 * 0.5;
                let my = (t0.client_y() + t1.client_y()) as f32 * 0.5;
                let dist = ((t0.client_x() - t1.client_x()) as f32)
                    .hypot((t0.client_y() - t1.client_y()) as f32);
                let mut s = st_c.borrow_mut();
                s.cam_tween = None;
                if let Some(prev_d) = s.last_pinch {
                    let dx = mx - s.last_xy.0;
                    let dy = my - s.last_xy.1;
                    s.vel_theta -= dx * 0.004;
                    s.vel_phi -= dy * 0.004;
                    if dist > 1.0 && prev_d > 1.0 {
                        s.vel_zoom += (prev_d / dist - 1.0) * 0.5;
                    }
                }
                s.last_xy = (mx, my);
                s.last_pinch = Some(dist);
                drop(s);
                schedule(&st_c);
            } else {
                st_c.borrow_mut().last_pinch = None;
            }
        });
        let _ = canvas.add_event_listener_with_callback("touchmove", cb.as_ref().unchecked_ref());
        cb.forget();
    }
    {
        let st_c = st.clone();
        let cb = Closure::<dyn FnMut(TouchEvent)>::new(move |_: TouchEvent| {
            st_c.borrow_mut().last_pinch = None;
        });
        let _ = canvas.add_event_listener_with_callback("touchend", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // Keyboard controls
    {
        let st_c = st.clone();
        let cb = Closure::<dyn FnMut(KeyboardEvent)>::new(move |e: KeyboardEvent| {
            let step = 0.17_f32;
            let key = e.key();
            let handled = {
                let mut s = st_c.borrow_mut();
                match key.as_str() {
                    "ArrowLeft" => {
                        s.cam_tween = None;
                        s.orbit_by(-step, 0.0, 1.0);
                        true
                    }
                    "ArrowRight" => {
                        s.cam_tween = None;
                        s.orbit_by(step, 0.0, 1.0);
                        true
                    }
                    "ArrowUp" => {
                        s.cam_tween = None;
                        s.orbit_by(0.0, -step * 0.6, 1.0);
                        true
                    }
                    "ArrowDown" => {
                        s.cam_tween = None;
                        s.orbit_by(0.0, step * 0.6, 1.0);
                        true
                    }
                    "+" | "=" => {
                        s.cam_tween = None;
                        s.orbit_by(0.0, 0.0, 0.88);
                        true
                    }
                    "-" => {
                        s.cam_tween = None;
                        s.orbit_by(0.0, 0.0, 1.14);
                        true
                    }
                    "Home" => {
                        let m = s.view.mode;
                        s.frame_mode(m, 450.0);
                        true
                    }
                    _ => false,
                }
            };
            if handled {
                e.prevent_default();
                pause_auto_rotate(&st_c);
                schedule(&st_c);
            }
        });
        let _ = canvas.add_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // ResizeObserver
    {
        let st_c = st.clone();
        let cb = Closure::<dyn FnMut(Array)>::new(move |_: Array| {
            {
                let mut s = st_c.borrow_mut();
                let w = s.host.client_width().max(0) as u32;
                let h = s.host.client_height().max(0) as u32;
                if w > 0 && h > 0 {
                    s.resize(w, h);
                }
            }
            schedule(&st_c);
        });
        if let Ok(ro) = ResizeObserver::new(cb.as_ref().unchecked_ref()) {
            ro.observe(&host);
            st.borrow_mut().ro = Some(ro);
        }
        cb.forget();
    }

    // IntersectionObserver
    {
        let st_c = st.clone();
        let cb = Closure::<dyn FnMut(Array)>::new(move |entries: Array| {
            let mut visible = false;
            for i in 0..entries.length() {
                if let Ok(en) = entries.get(i).dyn_into::<IntersectionObserverEntry>()
                    && en.is_intersecting()
                {
                    visible = true;
                    break;
                }
            }
            st_c.borrow_mut().on_screen = visible;
            schedule(&st_c);
        });
        if let Ok(io) = IntersectionObserver::new(cb.as_ref().unchecked_ref()) {
            io.observe(&host);
            st.borrow_mut().io = Some(io);
        }
        cb.forget();
    }

    // visibilitychange
    {
        let st_c = st.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
            st_c.borrow_mut().page_visible = !doc().hidden();
            schedule(&st_c);
        });
        let _ =
            doc().add_event_listener_with_callback("visibilitychange", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // webglcontextlost
    {
        let st_c = st.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
            e.prevent_default();
            let on_fail = {
                let mut s = st_c.borrow_mut();
                if s.failed {
                    return;
                }
                s.failed = true;
                s.canvas.remove();
                s.on_failure.clone()
            };
            let _ = on_fail.call1(&JsValue::NULL, &JsValue::from_str(PAGE_VIEWER_CONTEXT_LOST));
        });
        let _ = canvas
            .add_event_listener_with_callback("webglcontextlost", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // pagehide: stop rendering and release WebGL2 context on navigation so repeated navigations don't exhaust browser context limits.
    {
        let st_c = st.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
            let canvas_el = {
                let mut s = st_c.borrow_mut();
                if s.failed {
                    return;
                }
                s.failed = true;
                if let Some(id) = s.raf_id.take() {
                    let _ = win().cancel_animation_frame(id);
                }
                s.canvas.clone()
            };
            if let Ok(Some(gl)) = canvas_el.get_context("webgl2")
                && let Ok(get_ext) = js_sys::Reflect::get(&gl, &JsValue::from_str("getExtension"))
                && let Ok(get_ext_fn) = get_ext.dyn_into::<Function>()
                && let Ok(ext) = get_ext_fn.call1(&gl, &JsValue::from_str("WEBGL_lose_context"))
                && !ext.is_null()
                && !ext.is_undefined()
                && let Ok(lose) = js_sys::Reflect::get(&ext, &JsValue::from_str("loseContext"))
                && let Ok(lose_fn) = lose.dyn_into::<Function>()
            {
                let _ = lose_fn.call0(&ext);
            }
        });
        let _ = win().add_event_listener_with_callback("pagehide", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}
