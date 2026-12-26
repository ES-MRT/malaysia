const LUMINANCE = vec3<f32>(0.2126, 0.7152, 0.0722);

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var filtering: sampler;
@group(0) @binding(2) var first: texture_2d<f32>;
@group(0) @binding(3) var second: texture_2d<f32>;
@group(0) @binding(4) var third: texture_2d<f32>;
@group(0) @binding(5) var fourth: texture_2d<f32>;

@vertex
fn corners(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

fn hash(at: vec3<f32>) -> f32 {
    var mixed = fract(at * vec3<f32>(0.1031, 0.1030, 0.0973));
    mixed += dot(mixed, mixed.yxz + 33.33);
    return fract((mixed.x + mixed.y) * mixed.z);
}

fn noise(at: vec3<f32>) -> f32 {
    let cell = floor(at);
    let inside = at - cell;
    let blend = inside * inside * (3.0 - 2.0 * inside);
    let o = vec2<f32>(0.0, 1.0);
    let low = vec4<f32>(hash(cell), hash(cell + o.yxx), hash(cell + o.xyx), hash(cell + o.yyx));
    let high = vec4<f32>(hash(cell + o.xxy), hash(cell + o.yxy), hash(cell + o.xyy), hash(cell + o.yyy));
    let z = mix(low, high, blend.z);
    let y = mix(z.xy, z.zw, blend.y);
    return mix(y.x, y.y, blend.x);
}

fn linear(color: vec3<f32>) -> vec3<f32> {
    return select(pow((color + 0.055) / 1.055, vec3<f32>(2.4)), color / 12.92, color <= vec3<f32>(0.04045));
}

fn shown(light: vec3<f32>, at: vec2<f32>) -> vec4<f32> {
    let color = select(1.055 * pow(light, vec3<f32>(1.0 / 2.4)) - 0.055, light * 12.92, light <= vec3<f32>(0.0031308));
    return vec4<f32>(color + (hash(vec3<f32>(at, 1.0)) - 0.5) / 255.0, 1.0);
}

@fragment
fn halve(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = position.xy * 2.0 / vec2<f32>(textureDimensions(first));
    return textureSampleLevel(first, filtering, uv, 0.0);
}
