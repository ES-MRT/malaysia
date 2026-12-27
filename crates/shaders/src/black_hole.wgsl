struct Frame {
    size: vec2<f32>,
    place: vec2<f32>,
    light: vec3<f32>,
    brightness: f32,
    radius: f32,
    tilt: f32,
    edge: f32,
    bend: f32,
    turn: f32,
    beamed: f32,
    behind: f32,
    sky: f32,
}

struct Seen {
    @location(0) light: vec4<f32>,
    @location(1) behind: vec4<f32>,
}

const PI = 3.14159265;
const STARS = 1.0;
const VORTEX = 2.0;
const DISTANCE = 37.0;
const ROLL = vec2<f32>(0.98768834, 0.15643447);
const INNER = 3.0;
const SHADOW = 2.598;
const STEPS = 16;
const SQUEEZED = vec2<f32>(2.3, 3.4);
const RAYS = 8;
const STREAKS_LAST = 14.0;
const STREAK_TURNS = 64.0;
const VORTEX_TURNS = 7.0;
const NEAR_GLOW = 0.2;
const FAR_GLOW = 1.8;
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

fn streaks(radius: f32, angle: f32, width: vec2<f32>) -> f32 {
    let speed = 0.55 * pow(INNER / radius, 1.5);
    var sum = 0.0;
    var power = 0.0;
    for (var layer = 0; layer < 2; layer++) {
        let turn = frame.turn * STREAK_TURNS + 0.5 * f32(layer);
        let phase = fract(turn);
        let age = (phase + 0.3) * STREAKS_LAST;
        let around = angle - speed * age;
        let weight = 1.0 - abs(2.0 * phase - 1.0);
        let seed = floor(turn) % STREAK_TURNS + 40.0 * f32(layer);
        var at = vec3<f32>(cos(around) * 1.1, sin(around) * 1.1, log(radius) * 5.0) + 17.3 * seed;
        var blur = max(width.x * 5.0, (width.y + 1.5 * speed * age * width.x) * 1.1);
        var share = 0.5;
        var value = 0.0;
        for (var octave = 0; octave < 6; octave++) {
            value += share * (noise(at) - 0.5) * (1.0 - smoothstep(0.3, 0.9, blur));
            at = at * vec3<f32>(1.7, 1.7, 2.2) + 9.1;
            blur *= 2.2;
            share *= 0.74;
        }
        sum += weight * value;
        power += weight * weight;
    }
    return sum / sqrt(power);
}

fn world(at: vec3<f32>) -> vec3<f32> {
    let lean = vec2<f32>(cos(frame.tilt), sin(frame.tilt));
    let turn = vec2<f32>(cos(frame.turn * 2.0 * PI), -sin(frame.turn * 2.0 * PI));
    let level = vec3<f32>(at.x, lean.x * at.y + lean.y * at.z, lean.x * at.z - lean.y * at.y);
    return vec3<f32>(turn.x * level.x - turn.y * level.z, level.y, turn.x * level.z + turn.y * level.x);
}

fn star_field(way: vec2<f32>, aside: f32, width: vec2<f32>) -> vec3<f32> {
    let far = world(vec3<f32>(sin(aside) * way, -cos(aside)));
    let along = world(vec3<f32>(cos(aside) * way, sin(aside)));
    let around = world(vec3<f32>(-way.y, way.x, 0.0));
    let axis = world(vec3<f32>(0.0, 0.0, -1.0));
    let reach = abs(far);
    let x = select(select(2, 1, reach.y > reach.z), 0, reach.x > reach.y && reach.x > reach.z);
    let y = (x + 1) % 3;
    let z = (x + 2) % 3;
    var sum = vec3<f32>(0.0);
    for (var layer = 0; layer < 2; layer++) {
        let small = layer == 0;
        let count = select(22.0, 80.0, small);
        let square = floor(vec2<f32>(far[y], far[z]) / reach[x] * count);
        let side = 7.0 * f32(x) + 3.0 * sign(far[x]) + 40.0 * f32(layer) + 30.0;
        let key = vec3<f32>(square + 200.0, side);
        let dice = vec3<f32>(hash(key), hash(key + 51.7), hash(key + 93.1));
        var star = vec3<f32>(0.0);
        star[x] = sign(far[x]);
        star[y] = (square.x + 0.2 + 0.6 * dice.x) / count;
        star[z] = (square.y + 0.2 + 0.6 * dice.y) / count;
        star = normalize(star);
        let gap = star - far;
        let size = select(0.00055, 0.00032, small) * (0.7 + dice.z);
        let spread = sqrt(size * size + width * width * 0.2);
        let off = vec2<f32>(dot(gap, along), dot(gap, around)) / spread;
        let shine = select(9.0 * smoothstep(0.55, 1.0, dice.z), 5.0 * pow(dice.z, 4.0), small);
        let dimmed = size * size / (spread.x * spread.y) * smoothstep(0.004, 0.014, length(star - axis));
        let tint = mix(vec3<f32>(1.0, 0.86, 0.74), vec3<f32>(0.8, 0.9, 1.0), fract(dice.z * 31.0));
        sum += exp(-0.5 * dot(off, off)) * dimmed * shine * tint;
    }
    return sum;
}

fn linear(color: vec3<f32>) -> vec3<f32> {
    return select(pow((color + 0.055) / 1.055, vec3<f32>(2.4)), color / 12.92, color <= vec3<f32>(0.04045));
}

fn wallpaper(way: vec2<f32>, goal: f32, cover: vec2<f32>) -> vec3<f32> {
    let unit = vec2<f32>(1.0, -1.0) / frame.size;
    let at = frame.place + way * goal * frame.radius * DISTANCE * unit;
    let outward = way * cover.x * unit;
    let around = vec2<f32>(-way.y, way.x) * cover.y * unit;
    return linear(textureSampleGrad(first, filtering, at, outward, around).rgb);
}

fn whirl(way: vec2<f32>, aside: f32, gap: f32) -> vec3<f32> {
    let around = atan2(way.y, way.x) + 7.0 / (gap + 1.0) - frame.turn * VORTEX_TURNS * 2.0 * PI;
    let ring = vec2<f32>(cos(around), sin(around));
    let far = world(vec3<f32>(sin(aside) * ring, -cos(aside)));
    var at = far * 5.0 + 20.0;
    var cloud = 0.0;
    var share = 0.55;
    for (var octave = 0; octave < 4; octave++) {
        cloud += share * noise(at);
        at = at * 2.1 + 3.7;
        share *= 0.5;
    }
    let deep = noise(far * 4.0 + 50.0);
    let warm = noise(far * 4.0 + 70.0) - 0.5;
    let depth = log(gap + 0.25);
    let wisp = 0.6 * noise(vec3<f32>(ring * 1.6, depth * 7.0) + 30.0)
        + 0.4 * noise(vec3<f32>(ring * 3.0, depth * 19.0) + 60.0);
    var color = 0.85 * pow(max(frame.light, vec3<f32>(0.02)), vec3<f32>(0.7 + 1.1 * deep));
    color *= 1.0 + warm * vec3<f32>(0.9, 0.0, -0.9);
    color *= 1.1 * pow(cloud, 3.4) + 1.1 * pow(wisp, 3.5) / (1.0 + 0.1 * gap);
    let yard = floor(far * 45.0);
    let dice = vec3<f32>(hash(yard + 100.0), hash(yard + 200.0), hash(yard + 300.0)) - 0.5;
    let off = length(far * 45.0 - yard - 0.5 - dice * 0.7);
    color += smoothstep(0.86, 1.0, hash(yard + 400.0)) * 3.0 * (1.0 - smoothstep(0.04, 0.16, off));
    return color + (frame.light + 0.45) * 5.0 / pow(1.0 + 4.0 * gap, 2.0);
}

fn pull(u: vec2<f32>) -> vec2<f32> {
    return u * vec2<f32>(1.5 * u.x - 1.0, 3.0 * u.x - 1.0);
}

fn beaming(radius: f32, turning: f32, slow: f32) -> vec3<f32> {
    let shift = sqrt(1.0 - 1.5 / radius) / (slow * (1.0 - sqrt(0.5 / (radius * radius * radius)) * turning));
    let heat = vec3<f32>(5.24, 5.82, 6.89);
    return 0.4 * (exp(heat) - 1.0) / (exp(heat / shift) - 1.0);
}

fn follow(seen: vec2<f32>, pixel: vec2<f32>) -> Seen {
    let nothing = vec4<f32>(0.0);
    let place = vec2<f32>(ROLL.x * seen.x + ROLL.y * seen.y, ROLL.x * seen.y - ROLL.y * seen.x);
    let tilt = frame.tilt + 1e-4;
    let camera = vec3<f32>(0.0, sin(tilt), cos(tilt));
    let up = vec3<f32>(0.0, cos(tilt), -sin(tilt));
    let ray = normalize(vec3<f32>(place.x, 0.0, 0.0) + up * place.y - camera);
    let along = -dot(ray, camera);
    let aslant = ray + camera * along;
    let across = length(aslant);
    if across < 1e-6 {
        return Seen(nothing, nothing);
    }
    let side = aslant / across;
    let axis = cross(camera, side);
    let angle = atan2(abs(camera.y), -side.y * sign(camera.y));
    let outward = cos(angle) * camera + sin(angle) * side;
    let onward = cos(angle) * side - sin(angle) * camera;
    let orbit = cross(vec3<f32>(0.0, 1.0, 0.0), outward);
    let swing = pixel.y / across;
    let slide = -axis.y * sin(angle) * swing / onward.y;
    let sweep = abs(slide * dot(onward, orbit) + sin(angle) * swing * dot(axis, orbit));
    let slow = sqrt(1.0 - 1.0 / DISTANCE);
    var u = vec2<f32>(1.0 / DISTANCE, 0.0);
    var v = vec2<f32>(along / across, -1.0 / (across * across)) * slow / DISTANCE;
    var light = vec3<f32>(0.0);
    var clear = 1.0;
    var way = 0.0;
    for (var crossing = 0; crossing < 3; crossing++) {
        let h = select(PI, angle, crossing == 0) / f32(STEPS);
        for (var i = 0; i < STEPS && u.x > 0.0 && u.x < 1.0; i++) {
            let a = pull(u);
            let b = pull(u + h / 2.0 * v + h * h / 8.0 * a);
            let c = pull(u + h * v + h * h / 2.0 * b);
            u += h * v + h * h / 6.0 * (a + 2.0 * b);
            v += h / 6.0 * (a + 4.0 * b + c);
            way += h;
        }
        if u.x <= 0.0 {
            let back = -atan(u.x / v.x);
            let away = length(place);
            let aside = PI - way - back;
            let change = (u.y * cos(back) + v.y * sin(back)) / (v.x * cos(back) - u.x * sin(back));
            let goal = away - frame.bend * (atan(away) - aside);
            let cover = vec2<f32>(mix(1.0, change, frame.bend), goal / away);
            var behind = nothing;
            if frame.sky < 1.0 {
                behind = vec4<f32>(clear * (1.0 - frame.sky) * wallpaper(seen / away, goal, cover), 1.0);
            }
            if frame.behind == STARS {
                light += clear * frame.sky * star_field(place / away, goal, cover * pixel);
            } else if frame.behind == VORTEX {
                let gap = max(across * DISTANCE / slow - SHADOW, 0.0);
                light += clear * frame.sky * frame.brightness * whirl(place / away, aside, gap);
            }
            return Seen(vec4<f32>(light, 1.0), behind);
        }
        if u.x >= 1.0 {
            break;
        }
        let reach = max((abs(u.y) * pixel.x + abs(v.x * slide)) / 2.0, 1e-6);
        let low = max(u.x - reach, 1.0 / frame.edge);
        let high = min(u.x + reach, 1.0 / INNER);
        if low < high {
            let cover = (high - low) / (2.0 * reach);
            let radius = 2.0 / (low + high);
            let at = select(outward, -outward, crossing == 1);
            let width = vec2<f32>((abs(u.y) * pixel.y + abs(v.x * slide)) * radius, sweep);
            let streak = streaks(radius, atan2(-at.z, at.x), width);
            let depth = saturate((radius - INNER) / (frame.edge - INNER));
            let gas = smoothstep(0.0, 0.07, depth) * pow(1.0 - depth, 1.3) * exp(streak * 6.5);
            let slant = abs(onward.y) / sqrt(1.0 + v.x * v.x * radius * radius / (1.0 - u.x));
            let left = 1.0 - cover * (1.0 - exp(-gas * 0.34 / max(slant, 0.04)));
            let deep = 0.6 + 2.6 * depth + 1.3 * exp(-gas);
            var color = pow(max(frame.light, vec3<f32>(0.001)), vec3<f32>(deep));
            color *= frame.brightness * 34.0 * pow(INNER / radius, 1.7);
            if frame.beamed > 0.0 {
                color *= beaming(radius, -axis.y * across * DISTANCE / slow, slow);
            }
            light += clear * (1.0 - left) * color;
            clear *= left;
        }
    }
    return Seen(vec4<f32>(light, 1.0), nothing);
}

@fragment
fn trace(@builtin(position) position: vec4<f32>) -> Seen {
    let focal = frame.radius * DISTANCE;
    let place = (position.xy - frame.size * frame.place) * vec2<f32>(1.0, -1.0) / focal;
    let away = length(place);
    let missed = away * DISTANCE;
    if missed < SQUEEZED.x || missed > SQUEEZED.y {
        return follow(place, vec2<f32>(1.0 / focal));
    }
    var sum = Seen(vec4<f32>(0.0), vec4<f32>(0.0));
    let share = 1.0 / f32(RAYS);
    for (var i = 0; i < RAYS; i++) {
        let off = ((f32(i) + 0.5) * share - 0.5) / focal;
        let ray = follow(place * (1.0 + off / away), vec2<f32>(share, 1.0) / focal);
        sum.light += ray.light * share;
        sum.behind += ray.behind * share;
    }
    return sum;
}

@fragment
fn halve(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = position.xy * 2.0 / vec2<f32>(textureDimensions(first));
    return textureSampleLevel(first, filtering, uv, 0.0);
}

@fragment
fn shrink(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(first));
    let uv = position.xy * 4.0 * texel;
    let aside = texel * vec2<f32>(1.0, -1.0);
    return (textureSampleLevel(first, filtering, uv + texel, 0.0)
        + textureSampleLevel(first, filtering, uv - texel, 0.0)
        + textureSampleLevel(first, filtering, uv + aside, 0.0)
        + textureSampleLevel(first, filtering, uv - aside, 0.0)) / 4.0;
}

fn spread(at: vec2<f32>, glow: f32, way: vec2<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(first));
    let sigma = max(glow * frame.radius * size.y / frame.size.y, 0.01);
    let most = i32(min(ceil(sigma * 2.6), 40.0));
    var sum = vec4<f32>(0.0);
    var weights = 0.0;
    for (var i = -most; i <= most; i++) {
        let off = f32(i);
        let weight = exp(-0.5 * off * off / (sigma * sigma));
        sum += weight * textureSampleLevel(first, filtering, (at + way * off) / size, 0.0);
        weights += weight;
    }
    return sum / weights;
}

@fragment
fn near_across(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return spread(position.xy, NEAR_GLOW, vec2<f32>(1.0, 0.0));
}

@fragment
fn near_down(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return spread(position.xy, NEAR_GLOW, vec2<f32>(0.0, 1.0));
}

@fragment
fn far_across(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return spread(position.xy, FAR_GLOW, vec2<f32>(1.0, 0.0));
}

@fragment
fn far_down(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return spread(position.xy, FAR_GLOW, vec2<f32>(0.0, 1.0));
}

@fragment
fn develop(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = position.xy / frame.size;
    let at = vec2<i32>(position.xy);
    var light = textureLoad(first, at, 0).rgb * 0.85
        + textureSampleLevel(second, filtering, uv, 0.0).rgb * 0.12
        + textureSampleLevel(third, filtering, uv, 0.0).rgb * 0.02;
    light += dot(light, LUMINANCE) * 0.05;
    light = 1.0 - (1.0 - textureLoad(fourth, at, 0).rgb) * exp(-light);
    let color = select(1.055 * pow(light, vec3<f32>(1.0 / 2.4)) - 0.055, light * 12.92, light <= vec3<f32>(0.0031308));
    return vec4<f32>(color + (hash(vec3<f32>(position.xy, 1.0)) - 0.5) / 255.0, 1.0);
}
