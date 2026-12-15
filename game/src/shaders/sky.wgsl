// Шейдер неба skyDome из js/graphics/postfx.js: градиент uHor/uTop, свечение солнца uGlow,
// облака на fbm, звёзды по сетке floor(d * 120) и полоса Млечного пути.
// Uniform-ы задаёт skyFx(e, k, dusk, ang); здесь они упакованы в vec4 для выравнивания.
// TODO: цвета в three.js r128 выводятся без управления цветом, здесь они идут как есть.

struct SkyUniform {
    top: vec4<f32>,     // xyz = uTop
    hor: vec4<f32>,     // xyz = uHor
    sun: vec4<f32>,     // xyz = uSun
    glow: vec4<f32>,    // xyz = uGlow
    cam: vec4<f32>,     // xyz = позиция камеры (центр сферы)
    params: vec4<f32>,  // x = uK, y = uT, z = uDusk, w = uNight
};

// Bevy 0.20 не подставляет #{...} в WGSL-источниках (только в WESL); индекс группы материала = MATERIAL_BIND_GROUP_INDEX = 3.
@group(3) @binding(0) var<uniform> sky: SkyUniform;

// Подмножество VertexOutput из bevy_pbr forward_io: только мировая позиция.
struct FragIn {
    @location(0) world_position: vec4<f32>,
};

fn hs(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn nz(p: vec2<f32>) -> f32 {
    let i = floor(p);
    var f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hs(i), hs(i + vec2<f32>(1.0, 0.0)), f.x),
        mix(hs(i + vec2<f32>(0.0, 1.0)), hs(i + vec2<f32>(1.0, 1.0)), f.x),
        f.y,
    );
}

fn fbm(p0: vec2<f32>) -> f32 {
    var p = p0;
    var a = 0.5;
    var s = 0.0;
    for (var i = 0; i < 4; i = i + 1) {
        s = s + a * nz(p);
        p = p * 2.03;
        a = a * 0.5;
    }
    return s;
}

@fragment
fn fragment(in: FragIn) -> @location(0) vec4<f32> {
    let u_k = sky.params.x;
    let u_t = sky.params.y;
    let u_dusk = sky.params.z;
    let u_night = sky.params.w;

    let d = normalize(in.world_position.xyz - sky.cam.xyz);
    let h = max(d.y, 0.0);
    var c = mix(sky.hor.xyz, sky.top.xyz, pow(h, 0.5));
    let sd = max(dot(d, normalize(sky.sun.xyz)), 0.0);
    c = c + sky.glow.xyz * (pow(sd, 6.0) * 0.28 + pow(sd, 64.0) * 0.5);

    if (d.y > 0.02) {
        let uv = d.xz / (d.y + 0.12) * 0.9 + vec2<f32>(u_t * 0.01, u_t * 0.004);
        let n = fbm(uv * 1.4);
        let cl = smoothstep(0.5, 0.78, n) * smoothstep(0.02, 0.25, d.y);

        // Звёзды: сетка floor(d * 120) с хешем, мерцание sin(uT * 3 + hh * 90).
        let q = d * 120.0;
        let id = floor(q);
        let hh = fract(sin(dot(id, vec3<f32>(12.9898, 78.233, 45.164))) * 43758.5453);
        let stv = step(0.975, hh)
            * (1.0 - smoothstep(0.0, 0.36, length(fract(q) - 0.5)))
            * (0.45 + 0.55 * sin(u_t * 3.0 + hh * 90.0))
            * (0.4 + 0.6 * (hh - 0.975) * 40.0);
        c = c + vec3<f32>(0.85, 0.92, 1.0) * stv * u_night * smoothstep(0.02, 0.2, d.y) * (1.0 - cl);

        // Млечный путь.
        let bd = exp(-pow(dot(d, normalize(vec3<f32>(0.35, 0.75, 0.55))), 2.0) * 16.0);
        c = c + vec3<f32>(0.05, 0.06, 0.1) * bd * fbm(d.xz * 7.0 + 3.0) * u_night * (1.0 - cl);

        // Облака.
        var cc = mix(vec3<f32>(0.1, 0.11, 0.2), vec3<f32>(1.0), u_k);
        cc = mix(cc, vec3<f32>(1.0, 0.55, 0.4), u_dusk * 0.6);
        cc = cc * (1.0 - 0.25 * fbm(uv * 3.0 + 7.0));
        c = mix(c, cc, cl * 0.85);
    }

    return vec4<f32>(c, 1.0);
}
