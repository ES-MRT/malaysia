struct Finish {
    enlarged: f32,
    dimmed: f32,
}

@group(0) @binding(0) var<uniform> finish: Finish;
@group(0) @binding(1) var dots: texture_2d<f32>;

@vertex
fn corner(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let at = vec2<f32>(f32((index << 1) & 2), f32(index & 2));
    return vec4(at * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn enlarge(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let dot = textureLoad(dots, vec2<u32>(at.xy / finish.enlarged), 0).rgb;
    return vec4(mix(dot, vec3(0.012, 0.012, 0.024), finish.dimmed), 1.0);
}
