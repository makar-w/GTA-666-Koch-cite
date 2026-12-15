struct IntroShape {
    params: vec4<f32>,
    fill: vec4<f32>,
    stroke: vec4<f32>,
    tri_ab: vec4<f32>,
    tri_c: vec4<f32>,
}

@group(1) @binding(0)
var<uniform> shape: IntroShape;

struct FragIn {
    @location(0) uv: vec2<f32>,
    @location(4) @interpolate(flat) size: vec2<f32>,
}

fn sd_circle(p: vec2<f32>, r: f32) -> f32 {
    return length(p) - r;
}

fn sd_triangle(p: vec2<f32>, p0: vec2<f32>, p1: vec2<f32>, p2: vec2<f32>) -> f32 {
    let e0 = p1 - p0;
    let e1 = p2 - p1;
    let e2 = p0 - p2;
    let v0 = p - p0;
    let v1 = p - p1;
    let v2 = p - p2;
    let pq0 = v0 - e0 * clamp(dot(v0, e0) / dot(e0, e0), 0.0, 1.0);
    let pq1 = v1 - e1 * clamp(dot(v1, e1) / dot(e1, e1), 0.0, 1.0);
    let pq2 = v2 - e2 * clamp(dot(v2, e2) / dot(e2, e2), 0.0, 1.0);
    let s = sign(e0.x * e2.y - e0.y * e2.x);
    let d = min(
        min(vec2<f32>(dot(pq0, pq0), s * (v0.x * e0.y - v0.y * e0.x)),
            vec2<f32>(dot(pq1, pq1), s * (v1.x * e1.y - v1.y * e1.x))),
        vec2<f32>(dot(pq2, pq2), s * (v2.x * e2.y - v2.y * e2.x)));
    return -sqrt(d.x) * sign(d.y);
}

@fragment
fn fragment(in: FragIn) -> @location(0) vec4<f32> {
    let p = in.uv * in.size;
    var d: f32;
    if (shape.params.x < 0.5) {
        d = sd_circle(p - in.size * 0.5, min(in.size.x, in.size.y) * 0.5);
    } else {
        d = sd_triangle(
            p,
            shape.tri_ab.xy * in.size,
            shape.tri_ab.zw * in.size,
            shape.tri_c.xy * in.size,
        );
    }
    var color = vec4<f32>(shape.fill.rgb, clamp(0.5 - d, 0.0, 1.0) * shape.fill.a);
    var half_stroke = shape.params.y * 0.5;
    if (shape.params.w > 0.0) {
        half_stroke *= in.size.x / shape.params.w;
    }
    if (half_stroke > 0.0) {
        let sa = clamp(0.5 - (abs(d) - half_stroke), 0.0, 1.0) * shape.stroke.a;
        let a = sa + color.a * (1.0 - sa);
        let rgb = select(vec3<f32>(0.0), (shape.stroke.rgb * sa + color.rgb * color.a * (1.0 - sa)) / a, a > 0.0);
        color = vec4<f32>(rgb, a);
    }
    return vec4<f32>(color.rgb, color.a * shape.params.z);
}