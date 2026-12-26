struct Frame {
    size: vec2<f32>,
    horizon: f32,
    clarity: f32,
    water: vec3<f32>,
    metres: vec2<f32>,
    texels: vec2<f32>,
    waves: array<vec4<f32>, 96>,
}

const TAU = 6.28318531;
const WAVES = 48u;
const EYE = 3.2;
const FOCAL = 1.05;
const FARTHEST = 4000.0;
const HAZE = 2600.0;
const FOCUS = 0.9;
const GATHERED_LEVEL = 3.5;
const BRIGHTEST_BEAM = 0.14;
const SHALLOW = 1.7;
const SLOPING = 0.055;
const INTO_WATER = 0.75;
const LEAST_ROUGH = 0.00002;
const SAND = vec3<f32>(0.66, 0.55, 0.38);

fn leaning(place: vec2<f32>, start: u32) -> vec4<f32> {
    var slope = vec2<f32>(0.0);
    for (var i = start; i < start + WAVES; i++) {
        let wave = frame.waves[i];
        slope += normalize(wave.xy) * wave.z * cos(TAU * (dot(wave.xy, place) + wave.w));
    }
    return vec4<f32>(slope, dot(slope, slope), 1.0);
}

@fragment
fn ripples(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return leaning(position.xy / frame.texels.x, 0u);
}

@fragment
fn swell(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return leaning(position.xy / frame.texels.y, WAVES);
}

fn slope_at(place: vec2<f32>) -> vec2<f32> {
    return textureSampleLevel(first, filtering, place, GATHERED_LEVEL).xy;
}

@fragment
fn gather(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let texel = 1.0 / frame.texels.x;
    let lands = position.xy * texel;
    var enters = lands;
    for (var i = 0; i < 4; i++) {
        enters = lands - slope_at(enters) * FOCUS / frame.metres.x;
    }
    let step = vec2<f32>(texel * 4.0, 0.0);
    let per_metre = FOCUS / (2.0 * step.x * frame.metres.x);
    let across = vec2<f32>(1.0, 0.0) + (slope_at(enters + step) - slope_at(enters - step)) * per_metre;
    let down = vec2<f32>(0.0, 1.0) + (slope_at(enters + step.yx) - slope_at(enters - step.yx)) * per_metre;
    let area = abs(across.x * down.y - across.y * down.x);
    return vec4<f32>(1.0 / max(area, BRIGHTEST_BEAM));
}

fn skylight() -> vec3<f32> {
    let level = f32(textureNumLevels(first)) - 3.0;
    var sum = vec3<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        let at = vec2<f32>((f32(i) + 0.5) / 4.0, frame.horizon * 0.5);
        sum += linear(textureSampleLevel(first, filtering, at, level).rgb);
    }
    return sum / 4.0;
}

fn mirrored(way: vec3<f32>, spread: vec2<f32>, sky: vec3<f32>) -> vec3<f32> {
    let ahead = max(way.z, 0.08);
    let aspect = frame.size.x / frame.size.y;
    let half = min(spread * 0.5, vec2<f32>(0.5, frame.horizon * 0.5));
    let across = 1.0 - abs(1.0 - fract((0.5 + way.x / ahead * FOCAL / aspect) * 0.5) * 2.0);
    let up = abs(frame.horizon - way.y / ahead * FOCAL);
    let at = clamp(vec2<f32>(across, up), half, vec2<f32>(1.0 - half.x, frame.horizon - half.y));
    let seen = linear(textureSampleGrad(first, filtering, at, vec2<f32>(half.x * 2.0, 0.0), vec2<f32>(0.0, half.y * 2.0)).rgb);
    let strongest = max(seen.r, max(seen.g, seen.b));
    let dark = smoothstep(0.55, 0.25, dot(sky, LUMINANCE));
    return seen * (1.0 + 3.5 * smoothstep(0.6, 1.0, strongest) * dark);
}

fn sand(at: vec2<f32>, seen: f32) -> vec3<f32> {
    let wide = noise(vec3<f32>(at * 0.7, 1.0));
    let near = noise(vec3<f32>(at * 3.1, 2.0));
    let ridges = sin(dot(at, vec2<f32>(1.9, 6.2)) * 2.2 + 9.0 * wide + 3.0 * near);
    return SAND * (0.72 + 0.35 * wide + 0.15 * near) * (1.0 + 0.09 * ridges * smoothstep(0.35, 0.1, seen));
}

@fragment
fn sea(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = position.xy / frame.size;
    if uv.y < frame.horizon {
        return vec4<f32>(textureSampleLevel(first, filtering, uv, 0.0).rgb, 1.0);
    }
    let aspect = frame.size.x / frame.size.y;
    let way = normalize(vec3<f32>((uv.x - 0.5) * aspect / FOCAL, (frame.horizon - uv.y) / FOCAL, 1.0));
    let metres = min(EYE / max(-way.y, 0.0001), FARTHEST);
    let at = way.xz * metres;
    let wide = metres / (FOCAL * frame.size.y);
    let long = min(wide / max(-way.y, 0.0001), FARTHEST);
    let across = vec2<f32>(wide, 0.0);
    let along = vec2<f32>(0.0, long);

    let near = frame.metres.x;
    let far = frame.metres.y;
    let small = textureSampleGrad(second, filtering, at / near, across / near, along / near);
    let large = textureSampleGrad(third, filtering, at / far, across / far, along / far);
    let slope = small.xy + large.xy;
    let varied = small.z - dot(small.xy, small.xy) + large.z - dot(large.xy, large.xy);
    let rough = sqrt(max(varied * 0.5, LEAST_ROUGH));

    let glance = length(way.xz) / max(-way.y, 0.001);
    let back = -normalize(way.xz) * min(rough * rough * glance, rough);
    let normal = normalize(vec3<f32>(-slope.x + back.x, 1.0, -slope.y + back.y));
    let facing = max(-dot(way, normal), 0.02);
    let mirrors = 0.02 + 0.98 * pow(1.0 - facing, 5.0 * exp(-2.69 * rough)) / (1.0 + 22.7 * pow(rough, 1.5));

    let sky = skylight();
    var bounced = reflect(way, normal);
    bounced.y = abs(bounced.y);
    let pixel = 1.0 / frame.size;
    let spread = pixel + 2.0 * rough * FOCAL * vec2<f32>(max(-way.y, 0.05) / aspect, 1.0);
    let mirror = mirrored(bounced, spread, sky);

    let lost = (1.04 - frame.water) * mix(1.1, 0.2, sqrt(frame.clarity)) * 0.42;
    let depth = SHALLOW + SLOPING * pow(metres, 1.15);
    var under = refract(way, normal, INTO_WATER);
    under.y = min(under.y, -0.2);
    let path = depth / -under.y;
    let floor = at + under.xz * path;
    let focused = textureSampleGrad(fourth, filtering, floor / near, across / near, along / near).r
        / textureSampleLevel(fourth, filtering, vec2<f32>(0.5), 9.0).r;
    let beams = mix(1.0, focused, smoothstep(60.0, 5.0, metres));
    let left = exp(-lost * (path + depth));
    let veil = frame.water * sky * 0.8;
    let body = mix(veil, sand(floor, long) * sky * 1.7 * beams, left);

    var light = mix(body, mirror, mirrors);
    let edge = linear(textureSampleLevel(first, filtering, vec2<f32>(uv.x, frame.horizon - 0.03), 4.0).rgb);
    light = mix(edge, light, exp(-metres / HAZE));
    light = select(light, 1.0 - 0.3 * exp((0.7 - light) / 0.3), light > vec3<f32>(0.7));
    return shown(light, position.xy);
}
