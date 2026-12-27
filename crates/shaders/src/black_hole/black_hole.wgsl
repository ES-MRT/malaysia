struct Hole {
    place: vec2<f32>,
    radius: f32,
    distance: f32,
    light: vec3<f32>,
    brightness: f32,
    tilt: f32,
    edge: f32,
    bend: f32,
    gas: f32,
    beamed: f32,
    living: f32,
    unstable: f32,
    shine: f32,
    grain: f32,
    seed: f32,
    confined: f32,
    reach: f32,
    wave: vec2<f32>,
    corner: vec2<f32>,
    star: vec4<f32>,
    burst: vec4<f32>,
}

struct Frame {
    size: vec2<f32>,
    turn: f32,
    behind: f32,
    sky: f32,
    glow: f32,
    aura: vec2<f32>,
    holes: array<Hole, 99>,
}

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) hole: u32,
}

struct Seen {
    @location(0) light: vec4<f32>,
    @location(1) behind: vec4<f32>,
}

const PI = 3.14159265;
const PERIOD = 896.0;
const STARS = 1.0;
const VORTEX = 2.0;
const BLACK = 3.0;
const FULL_SKY = 4.0;
const ROLL = vec2<f32>(0.98768834, 0.15643447);
const INNER = 3.0;
const SHADOW = 2.598;
const STEPS = 16;
const SQUEEZED = vec2<f32>(2.3, 3.4);
const RAYS = 8;
const FEW_RAYS = 3;
const LARGE = 0.05;
const STREAKS_LAST = 14.0;
const LIVELY_STREAKS_LAST = 5.0;
const CHUNK_TURNS = 149.0;
const KNOTS = 7;
const PROMINENCES = 6;
const SUNLIGHT_KELVIN = 6400.0;
const VORTEX_TURNS = 7.0;
const NEAR_GLOW = vec2<f32>(0.2, 1.0);
const FAR_GLOW = vec2<f32>(1.8, 1.6);
const LUMINANCE = vec3<f32>(0.2126, 0.7152, 0.0722);

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var filtering: sampler;
@group(0) @binding(2) var first: texture_2d<f32>;
@group(0) @binding(3) var second: texture_2d<f32>;
@group(0) @binding(4) var third: texture_2d<f32>;
@group(0) @binding(5) var fourth: texture_2d<f32>;

var<private> hole: Hole;

@vertex
fn corners(@builtin(vertex_index) index: u32, @builtin(instance_index) hole: u32) -> Corner {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return Corner(vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0), hole);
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

fn clock() -> f32 {
    return abs(frame.turn - 0.5) * PERIOD;
}

fn around(angle: f32) -> f32 {
    return angle - 2.0 * PI * floor(angle / (2.0 * PI));
}

fn orbiting(radius: f32) -> f32 {
    return 0.55 * (1.0 + 1.2 * hole.living) * pow(INNER / radius, 1.5);
}

fn streaks(radius: f32, angle: f32, width: vec2<f32>) -> f32 {
    let turns = round(PERIOD / mix(STREAKS_LAST, LIVELY_STREAKS_LAST, hole.living));
    let lasting = PERIOD / turns;
    let fine = mix(1.1, 2.3, hole.living);
    let speed = orbiting(radius);
    var sum = 0.0;
    var power = 0.0;
    for (var layer = 0; layer < 2; layer++) {
        let turn = frame.turn * turns + 0.5 * f32(layer);
        let phase = fract(turn);
        let age = (phase + 0.3) * lasting;
        let swept = angle - speed * age;
        let weight = 1.0 - abs(2.0 * phase - 1.0);
        let seed = 17.3 * (floor(turn) % turns + 40.0 * f32(layer)) + hole.seed;
        var at = vec3<f32>(cos(swept) * fine, sin(swept) * fine, log(radius) * 5.0) + seed;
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

fn chunks(radius: f32, angle: f32, width: vec2<f32>) -> f32 {
    let speed = orbiting(radius);
    var sum = 0.0;
    var power = 0.0;
    for (var layer = 0; layer < 2; layer++) {
        let turn = frame.turn * CHUNK_TURNS + 0.5 * f32(layer);
        let phase = fract(turn);
        let swept = angle - speed * (phase + 0.3) * PERIOD / CHUNK_TURNS;
        let weight = 1.0 - abs(2.0 * phase - 1.0);
        let seed = 31.7 * (floor(turn) % CHUNK_TURNS + 40.0 * f32(layer)) + hole.seed;
        var at = vec3<f32>(cos(swept) * 17.0, sin(swept) * 17.0, radius * 0.7) + seed;
        var blur = max(width.x * radius * 0.7, width.y * 17.0) * 0.7;
        var share = 0.5;
        var value = 0.0;
        for (var octave = 0; octave < 5; octave++) {
            value += share * (noise(at) - 0.5) * (1.0 - smoothstep(0.35, 1.1, blur));
            at = at * 2.07 + 9.1;
            blur *= 2.07;
            share *= 0.68;
        }
        sum += weight * value;
        power += weight * weight;
    }
    return sum / sqrt(power);
}

fn knots(radius: f32, angle: f32) -> f32 {
    var sum = 0.0;
    for (var index = 0; index < KNOTS; index++) {
        let knot = f32(index);
        let turns = round(PERIOD / (5.0 + 1.3 * knot));
        let turn = frame.turn * turns + 0.37 * knot;
        let age = fract(turn);
        let key = vec3<f32>(floor(turn) % turns + 3.0, knot * 7.0 + 3.0, hole.seed);
        let kind = hash(key);
        let home = 3.4 * pow(2.8, hash(key + 11.3));
        let chance = hash(key + 23.7);
        let strength = 0.5 + 0.9 * hash(key + 41.9);
        let off = log(radius / home);
        let head = 2.0 * PI * hash(key + 67.1) + orbiting(home) * age * PERIOD / turns;
        let behind = around(head - angle);
        var value = 0.0;
        if kind < 0.38 {
            value = exp(-off * off / 0.007 - behind / (0.25 + 1.3 * chance)) * smoothstep(0.0, 0.1, behind);
        } else if kind < 0.52 {
            value = 0.45 * exp(-off * off / 0.0025);
        } else if kind < 0.72 {
            let aside = around(head + (2.0 + 4.0 * chance) * off - angle + PI) - PI;
            value = 0.8 * exp(-aside * aside / 0.12 - off * off / 0.16);
        } else if kind < 0.88 {
            let beads = pow(0.5 + 0.5 * cos(floor(6.0 + 9.0 * chance) * behind), 5.0);
            value = 1.3 * exp(-off * off / 0.004 - behind / 2.2) * smoothstep(0.0, 0.15, behind) * beads;
        } else {
            value = -0.8 * exp(-off * off / 0.006);
        }
        sum += strength * value * smoothstep(0.0, 0.25, age) * (1.0 - smoothstep(0.7, 1.0, age));
    }
    return sum;
}

fn world(at: vec3<f32>) -> vec3<f32> {
    let lean = vec2<f32>(cos(hole.tilt), sin(hole.tilt));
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

fn star_tint(dice: f32) -> vec3<f32> {
    let warm = mix(vec3<f32>(1.0, 0.35, 0.14), vec3<f32>(1.0, 0.8, 0.5), smoothstep(0.0, 0.45, dice));
    return mix(warm, vec3<f32>(0.85, 0.95, 1.0), smoothstep(0.45, 0.9, dice));
}

fn bright_star_tint(dice: f32) -> vec3<f32> {
    if dice < 0.45 {
        return vec3<f32>(0.1, 0.38, 1.0);
    }
    return select(vec3<f32>(1.0, 0.42, 0.1), vec3<f32>(1.0, 0.1, 0.05), dice < 0.8);
}

fn full_sky(way: vec2<f32>, aside: f32, width: vec2<f32>) -> vec3<f32> {
    let far = world(vec3<f32>(sin(aside) * way, -cos(aside)));
    let along = world(vec3<f32>(cos(aside) * way, sin(aside)));
    let across = world(vec3<f32>(-way.y, way.x, 0.0));
    let axis = world(vec3<f32>(0.0, 0.0, -1.0));
    let reach = abs(far);
    let x = select(select(2, 1, reach.y > reach.z), 0, reach.x > reach.y && reach.x > reach.z);
    let y = (x + 1) % 3;
    let z = (x + 2) % 3;
    let widest = max(width.x, width.y);
    var counts = array<f32, 5>(170.0, 97.0, 57.0, 27.0, 9.0);
    var sizes = array<f32, 5>(0.00028, 0.0004, 0.0006, 0.0012, 0.0019);
    var sum = vec3<f32>(0.0);
    for (var layer = 0; layer < 5; layer++) {
        let count = counts[layer];
        let small = layer < 3;
        let square = floor(vec2<f32>(far[y], far[z]) / reach[x] * count);
        let side = 7.0 * f32(x) + 3.0 * sign(far[x]) + 40.0 * f32(layer) + 30.0;
        let key = vec3<f32>(square + 200.0, side);
        let luck = hash(key + 137.9);
        if luck < select(select(0.55, 0.7, layer == 3), 0.45, small) {
            continue;
        }
        let dice = vec3<f32>(hash(key), hash(key + 51.7), hash(key + 93.1));
        let inside = select(0.36 + 0.28 * dice.xy, 0.2 + 0.6 * dice.xy, small);
        var star = vec3<f32>(0.0);
        star[x] = sign(far[x]);
        star[y] = (square.x + inside.x) / count;
        star[z] = (square.y + inside.y) / count;
        star = normalize(star);
        let gap = star - far;
        let size = sizes[layer] * (0.5 + 0.9 * dice.z);
        let spread = sqrt(size * size + width * width * 0.2);
        let off = vec2<f32>(dot(gap, along), dot(gap, across)) / spread;
        let dimmed = size * size / (spread.x * spread.y) * smoothstep(0.0008, 0.003, length(star - axis));
        let point = exp(-0.5 * dot(off, off)) * dimmed;
        let seen = 1.0 - smoothstep(0.3, 1.1, widest * count);
        let kind = fract(dice.z * 31.0);
        if small {
            let tint = star_tint(kind);
            sum += seen * (0.25 + 5.0 * pow(luck, 9.0)) * point * tint * tint * 2.4;
        } else {
            let tint = bright_star_tint(kind);
            let halo = 0.05 * exp(-dot(gap, gap) / (size * size * 45.0));
            sum += seen * select(3.0, 1.6, layer == 3) * (point * (tint * 2.0 + 0.25) + tint * halo);
        }
    }
    return sum;
}

fn linear(color: vec3<f32>) -> vec3<f32> {
    return select(pow((color + 0.055) / 1.055, vec3<f32>(2.4)), color / 12.92, color <= vec3<f32>(0.04045));
}

fn wallpaper(way: vec2<f32>, goal: f32, cover: vec2<f32>) -> vec3<f32> {
    let unit = vec2<f32>(1.0, -1.0) / frame.size;
    let at = hole.place + way * goal * hole.radius * hole.distance * unit;
    let outward = way * cover.x * unit;
    let around = vec2<f32>(-way.y, way.x) * cover.y * unit;
    return linear(textureSampleGrad(first, filtering, at, outward, around).rgb);
}

fn whirl(way: vec2<f32>, aside: f32, gap: f32) -> vec3<f32> {
    let swept = atan2(way.y, way.x) + 7.0 / (gap + 1.0) - frame.turn * VORTEX_TURNS * 2.0 * PI;
    let ring = vec2<f32>(cos(swept), sin(swept));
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
    var color = 0.85 * pow(max(hole.light, vec3<f32>(0.02)), vec3<f32>(0.7 + 1.1 * deep));
    color *= 1.0 + warm * vec3<f32>(0.9, 0.0, -0.9);
    color *= 1.1 * pow(cloud, 3.4) + 1.1 * pow(wisp, 3.5) / (1.0 + 0.1 * gap);
    let yard = floor(far * 45.0);
    let dice = vec3<f32>(hash(yard + 100.0), hash(yard + 200.0), hash(yard + 300.0)) - 0.5;
    let off = length(far * 45.0 - yard - 0.5 - dice * 0.7);
    color += smoothstep(0.86, 1.0, hash(yard + 400.0)) * 3.0 * (1.0 - smoothstep(0.04, 0.16, off));
    return color + (hole.light + 0.45) * 5.0 / pow(1.0 + 4.0 * gap, 2.0);
}

fn pull(u: vec2<f32>) -> vec2<f32> {
    return u * vec2<f32>(1.5 * u.x - 1.0, 3.0 * u.x - 1.0);
}

fn beaming(radius: f32, turning: f32, slow: f32) -> vec3<f32> {
    let shift = sqrt(1.0 - 1.5 / radius) / (slow * (1.0 - sqrt(0.5 / (radius * radius * radius)) * turning));
    let heat = vec3<f32>(5.24, 5.82, 6.89);
    return 0.4 * (exp(heat) - 1.0) / (exp(heat / shift) - 1.0);
}

fn disc(radius: f32, at: vec3<f32>, nearness: f32, width: vec2<f32>, slant: f32) -> vec4<f32> {
    let angle = atan2(-at.z, at.x);
    let depth = saturate((radius - INNER) / (hole.edge - INNER));
    let rim = smoothstep(0.0, 0.07, depth);
    let broken = hole.grain * smoothstep(-0.55, 0.25, nearness) * smoothstep(3.2, 5.0, radius);
    var gas = 0.0;
    if broken < 0.98 {
        gas = rim * pow(1.0 - depth, 1.3) * exp(streaks(radius, angle, width) * 6.5);
    }
    var chunk = 0.0;
    if broken > 0.0 {
        chunk = chunks(radius, angle, width);
        let shore = saturate(depth - chunk * 0.5);
        let torn = rim * pow(1.0 - shore, 1.8) * 3.0 * pow(smoothstep(-0.16, 0.3, chunk), 2.2);
        gas = mix(gas, torn, broken);
    }
    var knot = 0.0;
    if hole.living > 0.0 {
        knot = hole.living * knots(radius, angle);
    }
    let lit = max(knot, 0.0);
    gas *= mix(1.0, 0.75, hole.living) * max(1.0 + min(knot, 0.0) * 1.4, 0.05);
    gas += lit * 2.5 * rim * (1.0 - depth);
    let crest = log(radius / hole.wave.x) / 0.16;
    let wave = hole.wave.y * exp(-crest * crest);
    gas *= (1.0 + 2.0 * wave) * hole.gas;
    let clear = 1.0 - exp(-gas * 0.34 / max(slant, 0.04));
    let thick = exp(-gas);
    let smooth_deep = 0.6 + 2.6 * depth + 1.3 * thick;
    let grain_deep = 0.1 + 3.4 * pow(depth, 0.75) + 0.8 * thick;
    var color = pow(max(hole.light, vec3<f32>(0.001)), vec3<f32>(mix(smooth_deep, grain_deep, hole.grain)));
    color *= hole.brightness * 34.0 * pow(INNER / radius, 1.7);
    if hole.grain > 0.0 {
        let bits = mix(1.0, 0.35 + 2.2 * smoothstep(-0.1, 0.35, chunk), broken);
        let tone = mix(vec3<f32>(1.0, 1.12, 1.4), vec3<f32>(1.1, 0.72, 0.45), smoothstep(0.08, 0.5, depth));
        color *= mix(vec3<f32>(1.0), 1.5 * pow(INNER / radius, 1.9) * bits * tone, hole.grain);
    }
    if hole.unstable > 0.0 {
        let cell = vec3<f32>(cos(angle) * 1.6, sin(angle) * 1.6 + log(radius) * 2.0, clock() * 2.2);
        color *= mix(1.0, 0.15 + 1.7 * smoothstep(0.3, 0.7, noise(cell + hole.seed)), hole.unstable);
    }
    let knot_light = 11.0 * lit * (1.0 - 0.65 * hole.grain);
    color *= hole.shine * mix(1.0, 0.22, hole.living) * (1.0 + knot_light + 6.0 * wave);
    return vec4<f32>(color, clear);
}

fn follow(seen: vec2<f32>, pixel: vec2<f32>) -> Seen {
    let nothing = vec4<f32>(0.0);
    let black = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    let place = vec2<f32>(ROLL.x * seen.x + ROLL.y * seen.y, ROLL.x * seen.y - ROLL.y * seen.x);
    let tilt = hole.tilt + 1e-4;
    let camera = vec3<f32>(0.0, sin(tilt), cos(tilt));
    let up = vec3<f32>(0.0, cos(tilt), -sin(tilt));
    let ray = normalize(vec3<f32>(place.x, 0.0, 0.0) + up * place.y - camera);
    let along = -dot(ray, camera);
    let aslant = ray + camera * along;
    let across = length(aslant);
    if across < 1e-6 {
        return Seen(black, nothing);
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
    let slow = sqrt(1.0 - 1.0 / hole.distance);
    var u = vec2<f32>(1.0 / hole.distance, 0.0);
    var v = vec2<f32>(along / across, -1.0 / (across * across)) * slow / hole.distance;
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
            let bend = hole.bend * (1.0 - hole.confined * smoothstep(9.0, 16.0, away * hole.distance));
            let goal = away - bend * (atan(away) - aside);
            let cover = vec2<f32>(mix(1.0, change, bend), goal / away);
            if hole.reach > 0.0 {
                let unit = vec2<f32>(1.0, -1.0) / frame.size;
                let at = hole.place + seen / away * goal * hole.radius * hole.distance * unit;
                let before = textureSampleLevel(second, filtering, at, 0.0);
                let beneath = textureSampleLevel(first, filtering, at, 0.0).rgb;
                return Seen(vec4<f32>(light + clear * before.rgb, clear * before.a), vec4<f32>(clear * beneath, 1.0));
            }
            var behind = nothing;
            if frame.sky < 1.0 {
                behind = vec4<f32>(clear * (1.0 - frame.sky) * wallpaper(seen / away, goal, cover), 1.0);
            }
            if clear > 0.02 && frame.sky > 0.0 {
                if frame.behind == STARS {
                    light += clear * frame.sky * star_field(place / away, goal, cover * pixel);
                } else if frame.behind == FULL_SKY {
                    light += clear * frame.sky * full_sky(place / away, goal, cover * pixel);
                } else if frame.behind == VORTEX {
                    let gap = max(across * hole.distance / slow - SHADOW, 0.0);
                    light += clear * frame.sky * hole.brightness * whirl(place / away, aside, gap);
                }
            }
            return Seen(vec4<f32>(light, 0.0), behind);
        }
        if u.x >= 1.0 {
            break;
        }
        let reach = max((abs(u.y) * pixel.x + abs(v.x * slide)) / 2.0, 1e-6);
        let low = max(u.x - reach, 1.0 / hole.edge);
        let high = min(u.x + reach, 1.0 / INNER);
        if low < high {
            let cover = (high - low) / (2.0 * reach);
            let radius = 2.0 / (low + high);
            let at = select(outward, -outward, crossing == 1);
            let width = vec2<f32>((abs(u.y) * pixel.y + abs(v.x * slide)) * radius, sweep);
            let slant = abs(onward.y) / sqrt(1.0 + v.x * v.x * radius * radius / (1.0 - u.x));
            let shown = disc(radius, at, dot(at, camera), width, slant);
            let left = 1.0 - cover * shown.a;
            var color = shown.rgb;
            if hole.beamed > 0.0 {
                color *= beaming(radius, -axis.y * across * hole.distance / slow, slow);
            }
            light += clear * (1.0 - left) * color;
            clear *= left;
        }
    }
    return Seen(vec4<f32>(light, select(0.0, 1.0, u.x > 2.0 / 3.0)), nothing);
}

fn glowing(warmth: f32) -> vec3<f32> {
    let heat = vec3<f32>(23587.0, 26160.0, 30942.0);
    let usual = exp(heat.r / hole.star.y) - 1.0;
    let white = (exp(heat / SUNLIGHT_KELVIN) - 1.0) / (exp(heat.r / SUNLIGHT_KELVIN) - 1.0);
    return white * usual / (exp(heat / (hole.star.y * warmth)) - 1.0);
}

fn grains(at: vec3<f32>, width: f32) -> f32 {
    return mix(smoothstep(0.02, 0.42, abs(2.0 * noise(at) - 1.0)), 0.72, smoothstep(0.35, 0.9, width));
}

fn sunface(px: vec2<f32>, size: f32) -> vec3<f32> {
    let flat_at = px / size;
    let up = sqrt(max(1.0 - dot(flat_at, flat_at), 0.0));
    let seconds = hole.star.w;
    let spin = 0.16 * seconds + hole.seed;
    let lean = vec2<f32>(0.9689, 0.2474);
    let level = vec3<f32>(flat_at.x, lean.x * flat_at.y - lean.y * up, lean.y * flat_at.y + lean.x * up);
    let at = vec3<f32>(cos(spin) * level.x + sin(spin) * level.z, level.y, cos(spin) * level.z - sin(spin) * level.x);
    let pixel = 1.0 / (size * max(up, 0.12));
    let flow = vec3<f32>(noise(at * 3.1 + 11.0), noise(at * 3.1 + 37.0), noise(at * 3.1 + 71.0)) - 0.5;
    let boil = vec3<f32>(0.0, 0.32 * seconds, 0.0);
    let drifted = at + 0.34 * flow;
    let churn = noise(drifted * 6.0 + boil) + 0.6 * noise(drifted * 13.0 - boil * 1.4);
    let cells = 0.55 * smoothstep(0.45, 1.15, churn)
        + 0.25 * grains(at * 27.0 + 1.6 * flow + boil * 1.7, pixel * 27.0)
        + 0.2 * grains(at * 61.0 + boil * 2.6, pixel * 61.0);
    let region = noise(drifted * vec3<f32>(2.3, 3.6, 2.3) + hole.seed + 5.0);
    let ragged = 0.45 * region + 0.55 * noise(drifted * 9.5 + hole.seed + 60.0)
        + 0.06 * (noise(at * 34.0 + 3.0) - 0.5);
    let belt = 1.0 - smoothstep(0.45, 0.75, abs(at.y));
    let penumbra = belt * smoothstep(0.7, 0.735, ragged);
    let umbra = belt * smoothstep(0.75, 0.78, ragged);
    let threads = 1.0 - abs(2.0 * noise(drifted * 6.5 + boil * 0.6 + 90.0) - 1.0);
    let busy = belt * smoothstep(0.5, 0.68, region) * pow(threads, 6.0);
    let mottled = noise(drifted * 1.7 + 0.08 * seconds + 21.0) - 0.5;
    let warmth = 0.88 + 0.17 * cells + 0.1 * mottled + 0.2 * busy * (1.0 - penumbra)
        - 0.12 * penumbra - 0.2 * umbra;
    let darkened = pow(vec3<f32>(max(up, 0.02)), vec3<f32>(0.55, 0.9, 1.5));
    return glowing(warmth) * darkened * hole.star.z;
}

fn prominences(way: vec2<f32>, height: f32) -> f32 {
    let angle = atan2(way.y, way.x);
    let seconds = hole.star.w;
    var sum = 0.0;
    for (var index = 0; index < PROMINENCES; index++) {
        let key = vec3<f32>(f32(index) * 5.0 + 2.0, hole.seed, 9.0);
        let tall = 0.07 + 0.2 * pow(hash(key + 3.1), 2.0);
        let wide = tall * (0.55 + 0.9 * hash(key + 7.7));
        let off = around(angle - 2.0 * PI * hash(key) - 0.04 * seconds + PI) - PI;
        let grown = 0.75 + 0.25 * sin(seconds * 0.9 + f32(index) * 2.1);
        let drift = noise(vec3<f32>(off * 14.0, height * 14.0 - 0.5 * seconds, f32(index) * 7.0)) - 0.5;
        let at = vec2<f32>(off / wide + 0.5 * drift, height / (tall * grown) + 0.35 * drift);
        let out = length(at);
        if out > 1.5 {
            continue;
        }
        let along = atan2(at.y, at.x);
        let threads = noise(vec3<f32>(along * 2.4, out * 11.0, f32(index) * 3.0 + 0.4 * seconds));
        let clots = noise(vec3<f32>(along * 6.0 - 0.9 * seconds, out * 4.0, f32(index) * 11.0));
        let body = smoothstep(0.35, 0.9, out) * (1.0 - smoothstep(0.95, 1.35, out));
        sum += body * (0.25 + 1.9 * threads * threads) * (0.3 + 1.2 * clots);
    }
    return sum;
}

fn corona(way: vec2<f32>, off: f32, seconds: f32) -> f32 {
    let outflow = off * 1.3 - 0.35 * seconds;
    let streamers = noise(vec3<f32>(way * 2.1, outflow * 0.35 + hole.seed));
    let rays = noise(vec3<f32>(way * 9.0, outflow * 0.6 + 40.0));
    let threads = noise(vec3<f32>(way * 31.0, outflow + 80.0));
    let shape = 0.25 + 1.5 * streamers * streamers + 0.5 * rays * streamers + 0.25 * threads * rays;
    return shape * pow(off, -mix(6.5, 3.4, streamers));
}

fn fading(away: f32) -> f32 {
    return select(1.0, 1.0 - smoothstep(0.55, 1.0, away / hole.reach), hole.reach > 0.0);
}

fn strands(way: vec3<f32>) -> f32 {
    var at = way * 3.2 + hole.seed;
    at += 1.4 * noise(at * 0.8);
    var sum = 0.0;
    var share = 0.6;
    for (var octave = 0; octave < 4; octave++) {
        let ridge = 1.0 - abs(2.0 * noise(at) - 1.0);
        sum += share * ridge * ridge * ridge;
        at = at * 2.13 + 5.3;
        share *= 0.6;
    }
    return sum;
}

fn explode(px: vec2<f32>, under: Seen) -> Seen {
    var seen = under;
    let away = length(px);
    if hole.burst.y > 0.001 {
        let way = px / max(away, 0.001);
        let size = hole.burst.x * (0.9 + 0.2 * noise(vec3<f32>(way * 2.2, hole.seed + 3.0)));
        let off = away / size;
        if off < 1.15 {
            let up = sqrt(max(1.0 - off * off, 0.0));
            let shell = (1.0 - smoothstep(0.94, 1.06, off)) / sqrt(up * up + 0.12);
            let thread = 0.5 * shell * (strands(vec3<f32>(px / size, up)) + strands(vec3<f32>(px / size, -up) + 40.0));
            let shine = hole.burst.y * thread * thread * 0.55;
            let hot = mix(vec3<f32>(0.18, 0.5, 1.0), vec3<f32>(0.9, 0.95, 1.1), smoothstep(1.3, 2.2, thread));
            let gas = pow(max(hole.light, vec3<f32>(0.02)), vec3<f32>(2.6));
            seen.light += vec4<f32>(shine * 1.6 * mix(gas, hot, smoothstep(0.7, 1.5, thread) * 0.8), 0.0);
            seen.behind *= vec4<f32>(vec3<f32>(exp(-shine * 1.1)), 1.0);
        }
    }
    if hole.burst.z > 0.0 {
        let off = away / hole.burst.w;
        let flash = hole.burst.z * vec3<f32>(1.0, 0.93, 0.84) * fading(away);
        let glare = exp(-2.5 * off * off) + 0.25 * exp(-1.6 * off);
        seen.light += vec4<f32>(flash * (glare + seen.behind.rgb * 1.8 / (1.0 + 2.0 * off * off)), 0.0);
    }
    return seen;
}

fn shine_on(px: vec2<f32>, under: Seen) -> Seen {
    let size = hole.star.x;
    let away = length(px);
    let way = px / max(away, 0.001);
    let off = max(away / size, 1.0);
    let height = off - 1.0;
    let tint = glowing(1.0) * hole.star.z;
    let fade = fading(away);
    let rim = exp(-height / (0.006 + 0.022 * noise(vec3<f32>(way * 38.0, 0.7 * hole.star.w))));
    let flames = select(0.0, prominences(way, height), height < 0.45);
    let fire = vec3<f32>(1.0, 0.2, 0.045) * hole.star.z * (0.5 * rim + 0.6 * flames);
    let lit = (under.behind.rgb + 0.004) * tint * 1.8 / (1.0 + 0.35 * height * height);
    let around = tint * 0.42 * corona(way, off, hole.star.w) + fire + lit;
    return Seen(under.light + vec4<f32>(around * fade, 0.0), under.behind);
}

fn gather(place: vec2<f32>, focal: f32) -> Seen {
    let away = length(place);
    let missed = away * hole.distance;
    if missed < SQUEEZED.x || missed > SQUEEZED.y {
        return follow(place, vec2<f32>(1.0 / focal));
    }
    var sum = Seen(vec4<f32>(0.0), vec4<f32>(0.0));
    let rays = select(RAYS, FEW_RAYS, hole.radius > LARGE * frame.size.x);
    let share = 1.0 / f32(rays);
    for (var i = 0; i < rays; i++) {
        let off = ((f32(i) + 0.5) * share - 0.5) / focal;
        let ray = follow(place * (1.0 + off / away), vec2<f32>(share, 1.0) / focal);
        sum.light += ray.light * share;
        sum.behind += ray.behind * share;
    }
    return sum;
}

@fragment
fn trace(corner: Corner) -> Seen {
    hole = frame.holes[corner.hole];
    let focal = hole.radius * hole.distance;
    let at = corner.position.xy + hole.corner;
    let px = (at - frame.size * hole.place) * vec2<f32>(1.0, -1.0);
    let away = length(px);
    if hole.reach > 0.0 && away > hole.reach {
        let texel = vec2<i32>(at);
        return Seen(textureLoad(second, texel, 0), textureLoad(first, texel, 0));
    }
    let size = hole.star.x;
    let covered = select(0.0, saturate(size - away + 0.5), size > 0.2);
    var seen = Seen(vec4<f32>(0.0), vec4<f32>(0.0));
    if covered < 1.0 {
        var place = px / focal;
        if hole.burst.y > 0.001 {
            let crest = (away - hole.burst.x) / (0.1 * hole.burst.x + 4.0);
            place *= 1.0 - 0.05 * min(hole.burst.y, 1.0) * exp(-crest * crest);
        }
        seen = explode(px, gather(place, focal));
        if size > 0.2 {
            seen = shine_on(px, seen);
        }
    }
    if covered > 0.0 {
        let face = vec4<f32>(sunface(px, size), 0.0);
        seen.light = mix(seen.light, face, covered);
        seen.behind *= vec4<f32>(vec3<f32>(1.0 - covered), 1.0);
    }
    return seen;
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

fn spread(at: vec2<f32>, glow: vec2<f32>, way: vec2<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(first));
    let sigma = max(glow.x * frame.glow * size.y / frame.size.y, glow.y);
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
    let traced = textureLoad(first, at, 0);
    let near = textureSampleLevel(second, filtering, uv, 0.0).rgb;
    let far = textureSampleLevel(third, filtering, uv, 0.0).rgb;
    var light = traced.rgb * 0.85 + near * 0.12 + far * 0.02;
    light += (near * frame.aura.x + far * frame.aura.y) * (1.0 - traced.a);
    light += dot(light, LUMINANCE) * 0.05;
    light = 1.0 - (1.0 - textureLoad(fourth, at, 0).rgb) * exp(-light);
    let color = select(1.055 * pow(light, vec3<f32>(1.0 / 2.4)) - 0.055, light * 12.92, light <= vec3<f32>(0.0031308));
    return vec4<f32>(color + (hash(vec3<f32>(position.xy, 1.0)) - 0.5) / 255.0, 1.0);
}
