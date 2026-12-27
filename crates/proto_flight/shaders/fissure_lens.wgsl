// Space bending around the void fissure (TAKOAI-154, proto_flight only).
//
// Rendered in Bevy's transmissive pass, so it can read the already-drawn
// opaque scene + skybox (`view_transmission_texture`) and redraw it with a
// screen-space offset. Two shapes use it:
//   mode 0, the shell: a lumpy ellipsoid around the whole tear. The offset
//     follows the projected surface normal and is zero both face-on and at
//     the silhouette, so there is no visible seam, only a ring of bent space.
//   mode 1, the halo sheets: copies of each tear sheet, wider. The tear itself
//     covers the middle; around its lips the background is pulled toward the
//     lip, which bends stars and ships right at the edge.

#import bevy_pbr::forward_io::VertexOutput
#import bevy_pbr::mesh_view_bindings::{view, globals, view_transmission_texture, view_transmission_sampler}

struct LensUniform {
    // x strength (fraction of screen height), y mode, z halo width factor, w wobble speed
    p: vec4<f32>,
    // rgb tint multiplied into the bent image, a = tint mix
    tint: vec4<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> u: LensUniform;

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(123.34, 456.21));
    let r = q + dot(q, q + 45.32);
    return fract(r.x * r.y);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), w.x),
        mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), w.x),
        w.y,
    );
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let t = globals.time * u.p.w;
    let screen = in.position.xy / view.viewport.zw;
    let aspect = view.viewport.z / view.viewport.w;
    var off = vec2<f32>(0.0);
    var k = 0.0;
    let wob = 0.7 + 0.6 * vnoise(in.uv * vec2<f32>(6.0, 30.0) + vec2<f32>(t, -t * 0.7));

    if (u.p.y < 0.5) {
        let to_frag = normalize(in.world_position.xyz - view.world_position);
        let n = normalize(select(-in.world_normal, in.world_normal, front));
        let ndv = abs(dot(n, to_frag));
        let f = 1.0 - ndv;
        k = 4.0 * f * (1.0 - f);
        // Fade out before the (faceted) silhouette so no outline shows.
        k = k * k * smoothstep(0.04, 0.3, ndv);
        let nv = (view.view_from_world * vec4<f32>(n, 0.0)).xyz;
        let sd = vec2<f32>(nv.x, -nv.y);
        off = -normalize(sd + vec2<f32>(1e-5, 0.0)) * k;
    } else {
        let d = abs(in.uv.x * 2.0 - 1.0) * u.p.z; // in tear widths: lip at ~1
        if (d < 0.7) {
            discard;
        }
        let g = vec2<f32>(dpdx(d), dpdy(d));
        let dirv = g / max(length(g), 1e-6);
        k = smoothstep(0.7, 1.0, d) * (1.0 - smoothstep(1.0, u.p.z, d));
        off = -dirv * k;
    }
    off = off * u.p.x * wob * vec2<f32>(1.0 / aspect, 1.0);
    let c = textureSampleLevel(view_transmission_texture, view_transmission_sampler, screen + off, 0.0).rgb;
    let tinted = mix(c, c * u.tint.rgb, u.tint.a * k);
    return vec4<f32>(tinted, 1.0);
}
