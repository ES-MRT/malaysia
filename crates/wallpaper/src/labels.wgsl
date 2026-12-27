struct Seen {
    @builtin(position) position: vec4f,
    @location(0) at: vec2f,
    @location(1) ink: vec3f,
}

@group(0) @binding(0) var word: texture_2d<f32>;
@group(0) @binding(1) var smooth_sampler: sampler;

@vertex
fn place(
    @builtin(vertex_index) corner: u32,
    @location(0) area: vec4f,
    @location(1) ink: vec4f,
) -> Seen {
    let at = vec2f(f32(corner & 1u), f32(corner >> 1u));
    return Seen(vec4f(area.xy + at * area.zw, 0.0, 1.0), at, ink.rgb);
}

@fragment
fn label(seen: Seen) -> @location(0) vec4f {
    let covered = textureSample(word, smooth_sampler, seen.at).rg;
    return vec4f(seen.ink * covered.r, covered.r + (1.0 - covered.r) * covered.g);
}
