struct CameraUniform {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    key_dir_int: vec4<f32>,
    rim_dir_int: vec4<f32>,
    key_color: vec4<f32>,
    rim_color: vec4<f32>,
    hemi_sky: vec4<f32>,
    hemi_ground: vec4<f32>,
};

struct ObjectUniform {
    model: mat4x4<f32>,
    base_color: vec4<f32>,      // rgb linear, w = roughness
    flags: vec4<f32>,           // x = metalness, y = is_tyre, z = is_shadow, w = pattern (0/1/2)
    heat_mix: vec4<f32>,        // rgb linear heat, w = uHeatMix
    compound_mix: vec4<f32>,    // rgb linear compound, w = uCompoundMix
    select_pad: vec4<f32>,      // x = uSelected
};

@group(0) @binding(0)
var<uniform> cam: CameraUniform;

@group(1) @binding(0)
var<uniform> obj: ObjectUniform;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) extra: vec4<f32>, // tyre: (aAxial, aTread, aSide, 0); shadow: (u, v, 0, 0)
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) extra: vec4<f32>,
};

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    let wp = obj.model * vec4<f32>(in.position, 1.0);
    out.clip_pos = cam.view_proj * wp;
    out.world_pos = wp.xyz;
    let n_mat = mat3x3<f32>(
        obj.model[0].xyz,
        obj.model[1].xyz,
        obj.model[2].xyz,
    );
    out.world_normal = normalize(n_mat * in.normal);
    out.extra = in.extra;
    return out;
}

fn pattern_weight(a: f32, pat: f32) -> f32 {
    let x = abs(a);
    if (pat < 0.5) {
        return 1.0 - 0.7 * smoothstep(0.25, 0.95, x);
    }
    if (pat < 1.5) {
        return 0.3 + 0.7 * smoothstep(0.15, 0.85, x);
    }
    return 1.0;
}

fn distribution_ggx(ndh: f32, rough: f32) -> f32 {
    let a = rough * rough;
    let a2 = a * a;
    let denom = ndh * ndh * (a2 - 1.0) + 1.0;
    return a2 / max(3.14159265 * denom * denom, 0.0001);
}

fn geometry_schlick(ndv: f32, rough: f32) -> f32 {
    let r = rough + 1.0;
    let k = (r * r) / 8.0;
    return ndv / max(ndv * (1.0 - k) + k, 0.0001);
}

fn fresnel_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

fn eval_dir_light(
    n: vec3<f32>,
    v: vec3<f32>,
    l: vec3<f32>,
    radiance: vec3<f32>,
    albedo: vec3<f32>,
    rough: f32,
    metal: f32,
    f0: vec3<f32>,
) -> vec3<f32> {
    let ndl = max(dot(n, l), 0.0);
    if (ndl <= 0.0) {
        return vec3<f32>(0.0);
    }
    let h = normalize(v + l);
    let ndv = max(dot(n, v), 0.001);
    let ndh = max(dot(n, h), 0.0);
    let hdv = max(dot(h, v), 0.0);

    let d = distribution_ggx(ndh, rough);
    let g = geometry_schlick(ndv, rough) * geometry_schlick(ndl, rough);
    let f = fresnel_schlick(hdv, f0);

    let spec = (d * g * f) / max(4.0 * ndv * ndl, 0.001);
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metal);
    let diff = kd * albedo / 3.14159265;
    return (diff + spec) * radiance * ndl;
}

// Khronos PBR Neutral tone mapping (matches Three.js NeutralToneMapping).
fn pbr_neutral_tonemap(color_in: vec3<f32>) -> vec3<f32> {
    let start_compression = 0.8 - 0.04;
    let desaturation = 0.15;
    let x = min(color_in.r, min(color_in.g, color_in.b));
    var offset = 0.04;
    if (x < 0.08) {
        offset = x - 6.25 * x * x;
    }
    var color = color_in - vec3<f32>(offset);
    let peak = max(color.r, max(color.g, color.b));
    if (peak < start_compression) {
        return color;
    }
    let d = 1.0 - start_compression;
    let new_peak = 1.0 - d * d / (peak + d - start_compression);
    color = color * (new_peak / peak);
    let g = 1.0 - 1.0 / (desaturation * (peak - new_peak) + 1.0);
    return mix(color, vec3<f32>(new_peak), g);
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let clamped = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    return pow(clamped, vec3<f32>(1.0 / 2.2));
}

@fragment
fn fs_main(in: VertexOut, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    // Soft radial contact shadow decal under car and tyre bench.
    if (obj.flags.z > 0.5) {
        let d = length(in.extra.xy * 2.0 - vec2<f32>(1.0));
        var alpha = 0.0;
        if (d < 0.55) {
            alpha = mix(0.75, 0.35, clamp((d - 0.06) / 0.49, 0.0, 1.0));
        } else {
            alpha = mix(0.35, 0.0, clamp((d - 0.55) / 0.45, 0.0, 1.0));
        }
        return vec4<f32>(0.0, 0.0, 0.0, alpha);
    }

    var n = normalize(in.world_normal);
    if (!front_facing) {
        n = -n;
    }
    let v = normalize(cam.camera_pos.xyz - in.world_pos);
    var albedo = obj.base_color.rgb;
    let rough = clamp(obj.base_color.w, 0.08, 1.0);
    let metal = clamp(obj.flags.x, 0.0, 1.0);
    var emissive = vec3<f32>(0.0);

    // Demand shader on procedural tyres (mirrors src/three/tyre.ts).
    if (obj.flags.y > 0.5) {
        let v_axial = in.extra.x;
        let v_tread = in.extra.y;
        let v_side = in.extra.z;
        let heat_w = obj.heat_mix.w * v_tread * pattern_weight(v_axial, obj.flags.w);
        albedo = mix(albedo, obj.heat_mix.rgb, heat_w * 0.92);
        albedo = mix(albedo, obj.compound_mix.rgb, v_side * obj.compound_mix.w);
        emissive = emissive + obj.heat_mix.rgb * heat_w * 0.18 + obj.compound_mix.rgb * v_side * obj.compound_mix.w * 0.12;
        let fres = pow(1.0 - abs(dot(v, n)), 2.5);
        emissive = emissive + vec3<f32>(0.61, 0.80, 0.86) * fres * obj.select_pad.x * 0.9;
    }

    let f0 = mix(vec3<f32>(0.04), albedo, metal);

    var color = eval_dir_light(
        n,
        v,
        normalize(cam.key_dir_int.xyz),
        cam.key_color.rgb * cam.key_dir_int.w,
        albedo,
        rough,
        metal,
        f0,
    );
    color = color + eval_dir_light(
        n,
        v,
        normalize(cam.rim_dir_int.xyz),
        cam.rim_color.rgb * cam.rim_dir_int.w,
        albedo,
        rough,
        metal,
        f0,
    );

    // Hemisphere ambient fill + soft studio environment reflection.
    let hemi_w = 0.5 * n.y + 0.5;
    let hemi = mix(cam.hemi_ground.rgb, cam.hemi_sky.rgb, hemi_w) * cam.hemi_sky.w;
    let env_spec = mix(vec3<f32>(0.10, 0.12, 0.14), vec3<f32>(0.55, 0.60, 0.68), clamp(reflect(-v, n).y * 0.5 + 0.5, 0.0, 1.0));
    let f_env = fresnel_schlick(max(dot(n, v), 0.0), f0);
    let ambient = hemi * albedo * (1.0 - metal * 0.5) + env_spec * f_env * (1.0 - rough * 0.7) * 0.35;

    let final_lin = (color + ambient + emissive) * 1.05;
    let mapped = linear_to_srgb(pbr_neutral_tonemap(final_lin));
    return vec4<f32>(mapped, 1.0);
}
