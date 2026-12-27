// Void fissure tear surface (TAKOAI-154, proto_flight only).
//
// Each tear sheet is a twisted ribbon: uv.x runs across the sheet (0..1, both
// edges are the torn lips), uv.y along it. The shader cuts a crawling ragged
// edge, paints the pearly rim and the narrow coloured seam, and fills the
// inside with a second "void" cubemap looked up by view direction, so the
// inside always shows somewhere else, from any angle.

#import bevy_pbr::forward_io::VertexOutput
#import bevy_pbr::mesh_view_bindings::{view, globals}

struct FissureUniform {
    core: vec4<f32>,    // rgb linear, a = core brightness
    rim: vec4<f32>,     // rgb linear, a = rim brightness
    accent: vec4<f32>,  // rgb linear, a = seam brightness
    // x rim width, y edge jag, z flow speed, w void sky brightness
    shape: vec4<f32>,
    // x far boost, y far start (m), z far full (m), w iridescence
    far: vec4<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> u: FissureUniform;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var void_sky: texture_cube<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var void_sampler: sampler;

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(123.34, 456.21));
    let r = q + dot(q, q + 45.32);
    return fract(r.x * r.y);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    let a = hash(i);
    let b = hash(i + vec2<f32>(1.0, 0.0));
    let c = hash(i + vec2<f32>(0.0, 1.0));
    let d = hash(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, w.x), mix(c, d, w.x), w.y);
}

fn fbm(p: vec2<f32>) -> f32 {
    var s = 0.0;
    var a = 0.5;
    var q = p;
    for (var i = 0; i < 4; i++) {
        s += a * vnoise(q);
        q = q * 2.03 + vec2<f32>(17.1, 9.2);
        a *= 0.5;
    }
    return s;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let t = globals.time * u.shape.z;
    let uv = in.uv;
    // 0 at the middle of the sheet, 1 at either lip.
    let d = abs(uv.x * 2.0 - 1.0);
    let side = select(0.0, 7.0, uv.x > 0.5);

    let to_frag = in.world_position.xyz - view.world_position;
    let dist = length(to_frag);
    let dir = to_frag / max(dist, 1e-3);
    // Far away the lips widen and brighten so the silhouette survives 2 km.
    let far = smoothstep(u.far.y, u.far.z, dist);
    let rim_w = u.shape.x * (1.0 + 1.5 * far);

    // Ragged, crawling edge: noise flows along the tear.
    let n_edge = fbm(vec2<f32>(uv.y * 38.0 - t * 0.9, side + t * 0.25));
    let cut = 1.0 - u.shape.y * n_edge;
    if (d > cut) {
        discard;
    }
    let to_lip = cut - d; // 0 at the lip, grows inward

    // Pearly rim: layered, flickering bands at the lip.
    let n_rim = fbm(vec2<f32>(uv.y * 60.0 + t * 1.7, d * 9.0 + side - t * 0.6));
    let rim_k = 1.0 - smoothstep(0.0, rim_w * (0.55 + 0.9 * n_rim), to_lip);
    let flick = 0.75 + 0.5 * vnoise(vec2<f32>(uv.y * 14.0, t * 3.1 + side));
    let n = normalize(select(-in.world_normal, in.world_normal, front));
    let ndv = abs(dot(n, dir));
    // Iridescent shift by viewing angle (shell nacre), kept subtle.
    let nacre = 0.5 + 0.5 * cos(6.2831 * (ndv * 1.3 + uv.y * 0.7 + vec3<f32>(0.0, 0.33, 0.67)));
    let rim_col = mix(u.rim.rgb, u.rim.rgb * (0.6 + 0.8 * nacre), u.far.w);
    var col = rim_col * u.rim.a * rim_k * flick;

    // Narrow coloured inner seam just inside the rim.
    let seam_at = rim_w * 1.25;
    let seam_w = rim_w * 0.35;
    let s = (to_lip - seam_at) / seam_w;
    let seam = exp(-s * s) * (0.6 + 0.8 * n_rim);
    col += u.accent.rgb * u.accent.a * seam;

    // Inside: a different sky, slowly turning, plus the dark core tint.
    let ang = t * 0.05;
    let ca = cos(ang);
    let sa = sin(ang);
    let vd = vec3<f32>(ca * dir.x + sa * dir.z, dir.y, -sa * dir.x + ca * dir.z);
    let void_c = textureSample(void_sky, void_sampler, vd).rgb * u.shape.w;
    let inner = 1.0 - rim_k;
    col += (u.core.rgb * u.core.a + void_c) * inner;

    col *= 1.0 + u.far.x * far;
    return vec4<f32>(col, 1.0);
}
