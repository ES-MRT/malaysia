struct Frame {
    size: vec2<f32>,
    horizon: f32,
    clarity: f32,
    water: vec3<f32>,
    seconds: f32,
    metres: vec2<f32>,
    texels: vec2<f32>,
    sun: vec4<f32>,
    moon: vec4<f32>,
    bolt: vec3<f32>,
    haze: f32,
    cover: f32,
    rain: f32,
    sky: f32,
    camera: f32,
    wall: vec4<f32>,
    swells: array<vec4<f32>, 6>,
    waves: array<vec4<f32>, 96>,
}

const TAU = 6.28318531;
const WAVES = 48u;
const FOCAL = 1.05;
const FARTHEST = 4000.0;
const GLINT = 0.014;
const ASIDE = vec2<f32>(5000.0, 0.0);
const SWELLS = 6u;
const FARTHEST_WAVE = 1600.0;
const LOOKS = 96;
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
    let there = vec2<f32>(0.5 + way.x / ahead * FOCAL / aspect, frame.horizon - way.y / ahead * FOCAL);
    let across = 1.0 - abs(1.0 - fract(there.x * 0.5) * 2.0);
    let deep = 0.4 * frame.horizon;
    let up = select(there.y, deep * (1.0 - exp(there.y / deep)), there.y < 0.0);
    let at = clamp(vec2<f32>(across, up), half, vec2<f32>(1.0 - half.x, frame.horizon - half.y));
    let seen = linear(textureSampleGrad(first, filtering, at, vec2<f32>(half.x * 2.0, 0.0), vec2<f32>(0.0, half.y * 2.0)).rgb);
    let strongest = max(seen.r, max(seen.g, seen.b));
    let dark = smoothstep(0.55, 0.25, dot(sky, LUMINANCE));
    let bright = seen * (1.0 + 3.5 * smoothstep(0.6, 1.0, strongest) * dark);
    return mix(bright, sky, smoothstep(0.6, 0.25, way.z)) + glints(there, spread);
}

fn sand(at: vec2<f32>, seen: f32) -> vec3<f32> {
    let wide = noise(vec3<f32>(at * 0.7, 1.0));
    let near = noise(vec3<f32>(at * 3.1, 2.0));
    let ridges = sin(dot(at, vec2<f32>(1.9, 6.2)) * 2.2 + 9.0 * wide + 3.0 * near);
    return SAND * (0.72 + 0.35 * wide + 0.15 * near) * (1.0 + 0.09 * ridges * smoothstep(0.35, 0.1, seen));
}

fn glints(at: vec2<f32>, spread: vec2<f32>) -> vec3<f32> {
    let aspect = vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let wide = GLINT * GLINT + spread * spread * aspect * aspect * 0.06;
    let faded = GLINT * GLINT / sqrt(wide.x * wide.y);
    let sunward = (at - frame.sun.xy) * aspect;
    let moonward = (at - frame.moon.xy) * aspect;
    let warm = mix(vec3<f32>(1.0, 0.42, 0.14), vec3<f32>(1.0, 0.9, 0.72), smoothstep(0.0, 0.5, frame.sun.z));
    return (1.0 - 0.95 * frame.cover) * faded
        * (frame.sun.w * warm * 16.0 * exp(-0.5 * dot(sunward * sunward, 1.0 / wide))
            + frame.moon.w * smoothstep(0.1, -0.1, frame.sun.z) * vec3<f32>(0.8, 0.86, 1.0) * 1.6 * exp(-0.5 * dot(moonward * moonward, 1.0 / wide)));
}

fn rings(at: vec2<f32>, wide: f32) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    for (var layer = 0; layer < 3; layer++) {
        let size = 0.55 + 0.35 * f32(layer);
        let place = at / size + 3.7 * f32(layer);
        let square = floor(place);
        let age = frame.seconds * (1.5 - 0.2 * f32(layer)) + hash(vec3<f32>(square, 19.0 * f32(layer)));
        let grown = fract(age);
        let drop = floor(age) % 512.0;
        let middle = vec2<f32>(hash(vec3<f32>(square, drop)), hash(vec3<f32>(square + 31.0, drop)));
        let off = (place - square - 0.3 - 0.4 * middle) * size;
        let away = length(off);
        let front = (away - 0.02 - 0.24 * grown) / 0.018;
        let ripple = off / max(away, 0.01) * sin(front * 1.6) * exp(-front * front * 0.5) * (1.0 - grown) * 0.45;
        sum += vec3<f32>(ripple, exp(-away * away / 0.0006) * smoothstep(0.14, 0.0, grown));
    }
    return sum * smoothstep(0.05, 0.01, wide);
}

fn drops(light: vec3<f32>, uv: vec2<f32>) -> vec3<f32> {
    let bright = linear(textureSampleLevel(first, filtering, vec2<f32>(0.5, frame.horizon * 0.4), 7.0).rgb) * 1.35 + 0.01;
    var color = light;
    for (var layer = 0; layer < 4; layer++) {
        let count = 60.0 + 70.0 * f32(layer);
        let across = (uv.x * frame.size.x / frame.size.y + uv.y * 0.03 * frame.rain) * count;
        let column = floor(across);
        let start = hash(vec3<f32>(column, 13.0 * f32(layer), 1.0));
        let along = uv.y * (1.6 + 0.8 * f32(layer)) - frame.seconds * (5.5 - 0.7 * f32(layer)) - 9.0 * start;
        let row = floor(along);
        if hash(vec3<f32>(column, row % 997.0, 2.0)) > 0.1 + 0.13 * frame.rain {
            continue;
        }
        let aside = (fract(across) - 0.5) / count * frame.size.y;
        let far = fract(along);
        let shape = exp(-aside * aside / select(0.7, 1.6, layer == 0)) * smoothstep(0.0, 0.05, far) * smoothstep(0.17, 0.08, far);
        color = mix(color, bright, shape * (0.42 - 0.06 * f32(layer)));
    }
    return color;
}

struct Hit {
    metres: f32,
    slope: vec2<f32>,
    crest: f32,
    big: bool,
}

fn lit(position: vec2<f32>, way: vec3<f32>, hit: Hit) -> vec3<f32> {
    let uv = position / frame.size;
    let aspect = frame.size.x / frame.size.y;
    let metres = hit.metres;
    let at = way.xz * metres + ASIDE;
    let steep = max(-way.y, select(0.0001, 0.03, hit.big));
    let wide = metres / (FOCAL * frame.size.y);
    let long = min(wide / steep, FARTHEST);
    let across = vec2<f32>(wide, 0.0);
    let along = vec2<f32>(0.0, long);

    let near = frame.metres.x;
    let far = frame.metres.y;
    let small = textureSampleGrad(second, filtering, at / near, across / near, along / near);
    let large = textureSampleGrad(third, filtering, at / far, across / far, along / far);
    var slope = small.xy + large.xy + hit.slope;
    let varied = small.z - dot(small.xy, small.xy) + large.z - dot(large.xy, large.xy);
    let rough = sqrt(max(varied * 0.5, LEAST_ROUGH));
    var splash = 0.0;
    if frame.rain > 0.0 {
        let ringed = rings(at, sqrt(wide * long));
        slope += ringed.xy;
        splash = ringed.z;
    }

    let glance = length(way.xz) / max(-way.y, 0.001);
    let back = -normalize(way.xz) * select(min(rough * rough * glance, rough), 0.0, hit.big);
    let normal = normalize(vec3<f32>(-slope.x + back.x, 1.0, -slope.y + back.y));
    let facing = max(-dot(way, normal), 0.02);
    let mirrors = 0.02 + 0.98 * pow(1.0 - facing, 5.0 * exp(-2.69 * rough)) / (1.0 + 22.7 * pow(rough, 1.5));

    let sky = skylight();
    var bounced = reflect(way, normal);
    let onto_water = select(0.0, smoothstep(0.12, -0.25, bounced.y), hit.big);
    bounced.y = abs(bounced.y);
    let pixel = 1.0 / frame.size;
    let spread = pixel + 2.0 * rough * FOCAL * vec2<f32>(max(-way.y, 0.05) / aspect, 1.0);
    let veil = frame.water * sky * (0.8 - 0.3 * min(frame.rain, 1.0));
    let mirror = mix(mirrored(bounced, spread, sky), mix(veil, sky, 0.5), onto_water);

    var body = veil;
    if hit.big {
        body = veil * (0.55 + 1.1 * smoothstep(0.1, 0.9, hit.crest));
    } else {
        let lost = (1.04 - frame.water) * mix(1.1, 0.2, sqrt(frame.clarity)) * 0.42;
        let depth = SHALLOW + SLOPING * pow(metres, 1.15);
        var under = refract(way, normal, INTO_WATER);
        under.y = min(under.y, -0.2);
        let path = depth / -under.y;
        let floor = at + under.xz * path;
        let focused = textureSampleGrad(fourth, filtering, floor / near, across / near, along / near).r
            / textureSampleLevel(fourth, filtering, vec2<f32>(0.5), 9.0).r;
        let beams = mix(1.0, focused, smoothstep(60.0, 5.0, metres) * (1.0 - frame.cover));
        let left = exp(-lost * (path + depth));
        body = mix(veil, sand(floor, long) * sky * 1.7 * beams, left);
    }

    var light = mix(body, mirror, mirrors) + splash * sky * 0.8;
    if hit.big {
        let torn = noise(vec3<f32>(at * vec2<f32>(0.32, 0.1), frame.seconds * 0.35));
        let streaked = noise(vec3<f32>(at * vec2<f32>(1.3, 0.35), frame.seconds * 0.5));
        let grain = noise(vec3<f32>(at * vec2<f32>(3.7, 1.3), 3.0));
        let bubbles = noise(vec3<f32>(at * vec2<f32>(9.7, 3.9), 6.0));
        let foam = smoothstep(0.3, 0.65, hit.crest + 0.45 * (torn - 0.5)) * smoothstep(0.3, 0.7, 0.4 * streaked + 0.35 * grain + 0.25 * bubbles);
        light = mix(light, vec3<f32>(dot(sky, vec3<f32>(0.3, 0.4, 0.3))) * 1.5, foam * 0.85 / (1.0 + metres * 0.003));
    }
    let edge = linear(textureSampleLevel(first, filtering, vec2<f32>(uv.x, frame.horizon - 0.03), 4.0).rgb);
    light = mix(edge, light, exp(-metres / frame.haze));
    light = select(light, 1.0 - 0.3 * exp((0.7 - light) / 0.3), light > vec3<f32>(0.7));
    return light;
}

fn way_through(uv: vec2<f32>) -> vec3<f32> {
    let aspect = frame.size.x / frame.size.y;
    return normalize(vec3<f32>((uv.x - 0.5) * aspect / FOCAL, (frame.horizon - uv.y) / FOCAL, 1.0));
}

fn rained(light: vec3<f32>, position: vec2<f32>) -> vec4<f32> {
    if frame.rain > 0.0 {
        return shown(drops(light, position / frame.size), position);
    }
    return shown(light, position);
}

@fragment
fn sea(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = position.xy / frame.size;
    if uv.y < frame.horizon {
        let above = textureSampleLevel(first, filtering, uv, 0.0).rgb;
        if frame.rain > 0.0 {
            return rained(linear(above), position.xy);
        }
        return vec4<f32>(above, 1.0);
    }
    let way = way_through(uv);
    let metres = min(frame.camera / max(-way.y, 0.0001), FARTHEST);
    return rained(lit(position.xy, way, Hit(metres, vec2<f32>(0.0), 0.0, false)), position.xy);
}

fn wall(at: vec2<f32>) -> f32 {
    let bent = 14.0 * sin(at.x * 0.011 + frame.wall.z) + 6.0 * sin(at.x * 0.031);
    let past = at.y - frame.wall.x - bent;
    let crest = past / select(16.0, 60.0, past > 0.0);
    let drawn_back = (past + 60.0) / 34.0;
    return frame.wall.y * (exp(-crest * crest) - 0.2 * exp(-drawn_back * drawn_back));
}

fn rise(at: vec2<f32>) -> f32 {
    var sum = 0.0;
    for (var i = 0u; i < SWELLS; i++) {
        let swell = frame.swells[i];
        sum += swell.z * (pow(0.5 + 0.5 * sin(dot(swell.xy, at) + swell.w), 1.7) - 0.4);
    }
    if frame.wall.y > 0.0 {
        sum += wall(at);
    }
    return sum * smoothstep(FARTHEST_WAVE, 900.0, at.y);
}

fn reached(way: vec3<f32>) -> f32 {
    let tallest = frame.wall.w;
    var before = 0.0;
    var ahead = max((frame.camera - tallest) / max(-way.y, 0.0001), 0.5);
    for (var look = 0; look < LOOKS; look++) {
        let height = frame.camera + way.y * ahead;
        if ahead > FARTHEST_WAVE || (way.y > 0.0 && height > tallest) {
            break;
        }
        let gap = height - rise(way.xz * ahead);
        if gap < 0.0 {
            for (var halving = 0; halving < 7; halving++) {
                let middle = 0.5 * (before + ahead);
                if frame.camera + way.y * middle < rise(way.xz * middle) {
                    ahead = middle;
                } else {
                    before = middle;
                }
            }
            return ahead;
        }
        before = ahead;
        ahead += max(gap * 0.55, 0.35 + ahead * 0.013);
    }
    return select(-1.0, min(frame.camera / max(-way.y, 0.0001), FARTHEST), way.y < -0.0004);
}

@fragment
fn ocean(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = position.xy / frame.size;
    let way = way_through(uv);
    let metres = reached(way);
    if metres < 0.0 {
        let above = textureSampleLevel(first, filtering, vec2<f32>(uv.x, min(uv.y, frame.horizon - 0.003)), 0.0).rgb;
        return rained(linear(above), position.xy);
    }
    let at = way.xz * metres;
    let step = 0.6 + metres * 0.004;
    let here = rise(at);
    let slope = vec2<f32>(rise(at + vec2<f32>(step, 0.0)) - here, rise(at + vec2<f32>(0.0, step)) - here) / step;
    return rained(lit(position.xy, way, Hit(metres, slope, here / frame.wall.w, true)), position.xy);
}
