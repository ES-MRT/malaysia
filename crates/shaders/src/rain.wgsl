struct Frame {
    size: vec2<f32>,
    scale: f32,
    texels: f32,
    time: f32,
    amount: f32,
    wind: f32,
    drop: f32,
    fog: f32,
    layers: f32,
    taps: f32,
    presence: f32,
}

struct Mark {
    @location(0) place: vec4<f32>,
    @location(1) look: vec4<f32>,
    @location(2) past: vec4<f32>,
}

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) at: vec2<f32>,
    @location(1) @interpolate(flat) place: vec4<f32>,
    @location(2) @interpolate(flat) look: vec4<f32>,
    @location(3) @interpolate(flat) past: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var filtering: sampler;
@group(0) @binding(2) var first: texture_2d<f32>;
@group(0) @binding(3) var water: texture_2d<f32>;
@group(0) @binding(4) var wiped: texture_2d<f32>;

const DROP: f32 = 0.0;
const POOL: f32 = 1.0;
const EDGE: f32 = 0.4277;
const REACH: f32 = 1.7;
const WIPE_REACH: f32 = 1.5;
const GOLDEN_ANGLE: f32 = 2.39996;
const LUMA = vec3<f32>(0.3, 0.59, 0.11);

@vertex
fn corners(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

fn placed(index: u32, low: vec2<f32>, high: vec2<f32>, mark: Mark) -> Varyings {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    var varyings: Varyings;
    varyings.at = mix(low, high, corner);
    varyings.place = mark.place;
    varyings.look = mark.look;
    varyings.past = mark.past;
    let part = varyings.at / frame.size;
    varyings.position = vec4<f32>(part.x * 2.0 - 1.0, 1.0 - part.y * 2.0, 0.0, 1.0);
    return varyings;
}

@vertex
fn water_corners(@builtin(vertex_index) index: u32, mark: Mark) -> Varyings {
    let at = mark.place.xy;
    let reach = mark.place.z * REACH * max(1.0, mark.place.w);
    if mark.look.x == DROP {
        return placed(index, at - reach, at + reach, mark);
    }
    if mark.look.x == POOL {
        let top = at.y - max(mark.place.z, mark.place.w) - 8.0;
        let low = vec2<f32>(at.x, top);
        return placed(index, low, vec2<f32>(at.x + mark.look.z, at.y + mark.look.y), mark);
    }
    return placed(index, at, at, mark);
}

@vertex
fn wipe_corners(@builtin(vertex_index) index: u32, mark: Mark) -> Varyings {
    let at = mark.place.xy;
    if mark.look.x == POOL {
        let top = at.y - max(mark.place.z, mark.place.w) * f32(mark.look.y == 0.0);
        return placed(index, vec2<f32>(at.x, top), vec2<f32>(at.x + mark.look.z, at.y), mark);
    }
    let reach = mark.place.z * WIPE_REACH;
    let low = min(at, mark.past.xy) - reach;
    return placed(index, low, max(at, mark.past.xy) + reach, mark);
}

fn drop_water(at: vec2<f32>, place: vec4<f32>, look: vec4<f32>) -> vec4<f32> {
    let turn = vec2<f32>(cos(look.w), sin(look.w));
    let straight = (at - place.xy) / place.z;
    var local = vec2<f32>(
        straight.x * turn.x - straight.y * turn.y,
        straight.x * turn.y + straight.y * turn.x,
    );
    let stretch = place.w;
    local.x *= 1.0 + max(0.0, stretch - 1.0) * 0.75 * clamp(-local.y, 0.0, 1.5);
    local.y /= select(mix(1.0, stretch, 0.15), stretch, local.y < 0.0);
    let angle = atan2(local.y, local.x);
    let uneven = 0.5 * sin(2.0 * angle + look.y)
        + 0.35 * sin(3.0 * angle + look.y * 2.3)
        + 0.2 * sin(5.0 * angle + look.y * 4.1);
    local *= 1.0 + look.z * uneven;
    let inside = max(0.0, 1.0 - dot(local, local) / (REACH * REACH));
    let weight = inside * inside;
    return vec4<f32>(local * weight, weight, place.z * weight);
}

fn pool_water(at: vec2<f32>, place: vec4<f32>, look: vec4<f32>, past: vec4<f32>) -> vec4<f32> {
    let along = (at.x - place.x) / look.z;
    let deep = at.y - (place.y - mix(place.z, place.w, along));
    let outside = max(0.0, 1.0 + deep / 7.0);
    let inside = EDGE + (1.0 - EDGE) * min(1.0, deep / 4.0);
    let solid = smoothstep(0.1, 0.9, mix(past.x, past.y, along));
    let weight = solid * select(inside, EDGE * outside * outside, deep < 0.0);
    let shallow = 1.0 - saturate(deep / 9.0);
    let slope = clamp(mix(past.z, past.w, along) * 0.8, -0.7, 0.7);
    let local = vec2<f32>(slope, -1.0) * shallow;
    return vec4<f32>(local * weight, weight, 7.0 * weight);
}

@fragment
fn draw_water(varyings: Varyings) -> @location(0) vec4<f32> {
    if varyings.look.x == DROP {
        return drop_water(varyings.at, varyings.place, varyings.look);
    }
    return pool_water(varyings.at, varyings.place, varyings.look, varyings.past);
}

@fragment
fn fade() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}

@fragment
fn wipe(varyings: Varyings) -> @location(0) vec4<f32> {
    if varyings.look.x == POOL {
        return vec4<f32>(1.0, 0.0, 0.0, 1.0);
    }
    let way = varyings.past.xy - varyings.place.xy;
    let here = varyings.at - varyings.place.xy;
    let part = saturate(dot(here, way) / max(dot(way, way), 1e-4));
    let away = length(here - way * part) / varyings.place.z;
    let clear = 1.0 - smoothstep(0.75, 1.35, away);
    let film = varyings.past.z * (1.0 - smoothstep(0.55, 1.05, away));
    return vec4<f32>(clear, film, 0.0, 1.0);
}

@fragment
fn halve(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = position.xy * 2.0 / vec2<f32>(textureDimensions(first));
    return textureSampleLevel(first, filtering, uv, 0.0);
}

fn grain(at: vec2<f32>) -> vec2<f32> {
    var mixed = fract(at.xyx * vec3<f32>(0.1031, 0.1030, 0.0973));
    mixed += dot(mixed, mixed.yzx + 33.33);
    return fract((mixed.xx + mixed.yz) * mixed.zy);
}

fn cloud(at: vec2<f32>) -> f32 {
    let corner = floor(at);
    let part = fract(at);
    let ease = part * part * (3.0 - 2.0 * part);
    let top = mix(grain(corner).x, grain(corner + vec2<f32>(1.0, 0.0)).x, ease.x);
    let below = mix(grain(corner + vec2<f32>(0.0, 1.0)).x, grain(corner + 1.0).x, ease.x);
    return mix(top, below, ease.y);
}

fn blurred(at: vec2<f32>, blur: f32) -> vec3<f32> {
    let level = log2(max(1.0, blur * frame.texels));
    return textureSampleLevel(first, filtering, at / frame.size, level).rgb;
}

fn seen(at: vec2<f32>, blur: f32) -> vec3<f32> {
    var gathered = blurred(at, blur);
    if blur < 1.5 {
        return gathered;
    }
    for (var index = 0.0; index < frame.taps; index += 1.0) {
        let angle = index * GOLDEN_ANGLE + 0.6;
        let away = sqrt((index + 0.5) / frame.taps) * blur * 1.5;
        gathered += blurred(at + vec2<f32>(cos(angle), sin(angle)) * away, blur);
    }
    return gathered / (frame.taps + 1.0);
}

fn rained(at: vec2<f32>, behind: vec3<f32>, clear: f32) -> vec3<f32> {
    let sky = blurred(vec2<f32>(at.x, frame.size.y * 0.2), 128.0);
    let shine = sky * 0.6 + 0.45 * (0.4 + dot(sky, LUMA));
    var color = behind;
    for (var layer = 0.0; layer < frame.layers; layer += 1.0) {
        let far = layer / 2.0;
        let wide = mix(30.0, 9.0, far);
        let across = at.x - frame.wind * 0.42 * at.y + frame.size.x;
        let column = floor(across / wide);
        let own = grain(vec2<f32>(column, far * 7.0 + 1.0)).x;
        let speed = mix(1250.0, 620.0, far) * (0.8 + 0.4 * own);
        let fallen = (at.y - frame.time * speed) / mix(620.0, 300.0, far) + own * 53.0;
        let chance = grain(vec2<f32>(column * 1.7 + far * 31.0, floor(fallen)));
        let along = fract(fallen);
        let long = mix(0.26, 0.17, far) * (0.6 + 0.8 * chance.y);
        let middle = wide * (0.2 + 0.6 * fract(chance.y * 7.0));
        let away = abs(fract(across / wide) * wide - middle);
        let thin = 1.0 - smoothstep(0.2, mix(1.7, 1.0, far), away);
        let body = smoothstep(1.0 - long, 0.99, along) * (1.0 - smoothstep(0.985, 1.0, along));
        let falls = f32(chance.x < min(1.0, frame.amount * mix(0.7, 1.3, far)));
        color = mix(color, shine, falls * thin * body * mix(0.95, 0.55, far) * clear);
    }
    return color;
}

fn beaded(at: vec2<f32>, behind: vec3<f32>, mist: f32) -> vec3<f32> {
    var color = behind;
    for (var layer = 0; layer < 2; layer++) {
        let cell = select(4.1, 8.3, layer == 0) * mix(0.8, 1.2, frame.drop);
        let id = floor(at / cell);
        let place = grain(id + f32(layer) * 77.0);
        let make = grain(id * 1.37 + f32(layer) * 13.0 + 5.0);
        let part = (0.09 + 0.25 * make.x * make.x) * (0.4 + 0.6 * mist);
        let middle = (id + 0.5 + (place - 0.5) * (1.0 - 2.2 * part)) * cell;
        let local = (at - middle) / (cell * part);
        let away = dot(local, local);
        if away < 1.4 && make.y < 0.62 {
            let bent = blurred(at - local * 34.0, 8.0) * (1.0 + 0.55 * local.y * away);
            color = mix(color, bent, (1.0 - smoothstep(0.6, 1.25, away)) * mist * 0.62);
        }
    }
    return color;
}

fn lens(at: vec2<f32>, local: vec2<f32>, radius: f32) -> vec3<f32> {
    let away = min(1.2, length(local));
    let through = at - local * (26.0 + radius * 9.0) * (0.55 + 0.75 * away * away);
    var color = seen(through, 1.2 + 3.0 * smoothstep(0.5, 1.0, away));
    let rim = smoothstep(0.55, 1.02, away);
    let large = smoothstep(1.2, 4.0, radius);
    let bright = dot(blurred(vec2<f32>(at.x, frame.size.y * 0.15), 64.0), LUMA);
    color *= 1.12 - 0.62 * rim * (1.0 - smoothstep(-0.7, 0.5, local.y));
    color *= 1.0 - 0.3 * rim * bright * bright;
    color += (0.10 + 0.30 * bright) * (1.0 - bright * bright) * rim * smoothstep(-0.1, 0.95, local.y);
    let glint = (local - vec2<f32>(-0.34, -0.46)) * vec2<f32>(1.0, 1.35);
    color += large * 0.75 * (1.0 - smoothstep(0.05, 0.17, length(glint)));
    color += large * 0.12 * (1.0 - smoothstep(0.0, 0.5, length(local - vec2<f32>(0.25, 0.5))));
    return color;
}

@fragment
fn glass(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let at = position.xy / frame.scale;
    let uv = at / frame.size;
    let drop = textureSampleLevel(water, filtering, uv, 0.0);
    let soft = max(fwidth(drop.b), 0.03) * 0.6;
    let clean = textureSampleLevel(wiped, filtering, uv, 0.0).rg;
    let near = 1.5 / frame.size;
    let right = vec2<f32>(near.x, 0.0);
    let down = vec2<f32>(0.0, near.y);
    let slope = vec2<f32>(
        textureSampleLevel(wiped, filtering, uv + right, 0.0).g
            - textureSampleLevel(wiped, filtering, uv - right, 0.0).g,
        textureSampleLevel(wiped, filtering, uv + down, 0.0).g
            - textureSampleLevel(wiped, filtering, uv - down, 0.0).g,
    );
    let mist = 1.0 - smoothstep(0.04, 0.8, clean.r);
    let uneven = 0.72 + 0.55 * cloud(at / 130.0) + 0.25 * smoothstep(0.55, 1.0, uv.y);
    let fog = saturate(frame.fog * frame.presence * mist * uneven);
    let ripple = vec2<f32>(cloud(at / vec2<f32>(5.0, 13.0)), cloud(at / vec2<f32>(6.0, 15.0) + 9.0));
    let bend = slope * 7.0 + clean.g * (ripple - 0.5) * 5.0;
    var color = seen(at + bend, mix(1.6 * frame.presence, 30.0, fog * (2.0 - fog)));
    let light = dot(color, LUMA);
    let milky = mix(color, vec3<f32>(light), 0.25) * 0.82 + 0.13 + 0.05 * light;
    color = mix(color, milky, fog * 0.75);
    color = rained(at, color, 1.0 - fog * 0.55);
    color += clamp(-slope.x - slope.y, -0.4, 1.0) * 0.13 * (0.3 + light);
    let beads = mist * smoothstep(0.02, 0.5, frame.fog * frame.presence);
    if beads > 0.02 {
        color = beaded(at, color, beads);
    }
    let above = textureSampleLevel(water, filtering, uv - vec2<f32>(0.0, 2.2 / frame.size.y), 0.0).b;
    color *= 1.0 - 0.3 * smoothstep(EDGE * 0.55, EDGE * 1.2, above);
    let solid = smoothstep(EDGE - soft, EDGE + soft, drop.b);
    if solid > 0.0 {
        color = mix(color, lens(at, drop.rg / drop.b, drop.a / drop.b), solid);
    }
    color = mix(textureSampleLevel(first, filtering, uv, 0.0).rgb, color, smoothstep(0.0, 0.25, frame.presence));
    return vec4<f32>(saturate(color + (grain(position.xy).x - 0.5) / 255.0), 1.0);
}
