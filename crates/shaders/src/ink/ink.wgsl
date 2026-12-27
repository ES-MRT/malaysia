struct Frame {
    stage: vec2<f32>,
    near: f32,
    blend_width: f32,
    place: vec4<f32>,
    whole: vec4<f32>,
    crop: vec4<f32>,
    places: array<vec4<f32>, MOST_NEAR>,
    grounds: array<vec4<f32>, MOST_NEAR>,
    ground_edges: array<vec4<f32>, MOST_NEAR>,
    inks: array<vec4<f32>, MOST_NEAR_INKS>,
    size: vec2<f32>,
    travel: vec2<f32>,
    push: f32,
    kept_flow: f32,
    kept_ink: f32,
    splats: f32,
    strokes: array<vec4<f32>, MOST_SPLATS>,
    drags: array<vec4<f32>, MOST_SPLATS>,
    pigments: array<vec4<f32>, MOST_SPLATS>,
    more_pigments: array<vec4<f32>, MOST_SPLATS>,
}

struct Look {
    ground: vec3<f32>,
    ground_edge: vec3<f32>,
    inks: mat3x3<f32>,
    more_inks: mat3x3<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var filtering: sampler;
@group(0) @binding(2) var first: texture_2d<f32>;
@group(0) @binding(3) var second: texture_2d<f32>;
@group(0) @binding(4) var third: texture_2d<f32>;
@group(0) @binding(5) var more_first: texture_2d<f32>;
@group(0) @binding(6) var more_second: texture_2d<f32>;
@group(0) @binding(7) var more_third: texture_2d<f32>;
@group(1) @binding(0) var relaxed: texture_storage_2d<rgba16float, write>;

const ACROSS = vec2<f32>(1.0, 0.0);
const DOWN = vec2<f32>(0.0, 1.0);

@vertex
fn corners(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

fn size_of(field: texture_2d<f32>) -> vec2<f32> {
    return vec2<f32>(textureDimensions(field));
}

fn cell(field: texture_2d<f32>, at: vec2<f32>) -> vec4<f32> {
    let last = vec2<i32>(textureDimensions(field)) - 1;
    return textureLoad(field, clamp(vec2<i32>(floor(at)), vec2<i32>(0), last), 0);
}

fn blend(field: texture_2d<f32>, uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(field, filtering, uv, 0.0);
}

fn cells_per_height(field: texture_2d<f32>) -> f32 {
    return size_of(field).y / frame.size.y;
}

fn mark(here: vec2<f32>, index: i32) -> f32 {
    let stroke = frame.strokes[index];
    let along = stroke.zw - stroke.xy;
    let reach = saturate(dot(here - stroke.xy, along) / max(dot(along, along), 1e-9));
    let away = (here - stroke.xy - along * reach) / frame.drags[index].z;
    return exp(-dot(away, away));
}

@fragment
fn splat_flow(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let here = position.xy / size_of(first) * frame.size;
    var flow = cell(first, position.xy);
    for (var index = 0; index < i32(frame.splats); index++) {
        let drag = frame.drags[index];
        flow = vec4<f32>(mix(flow.xy, drag.xy, mark(here, index) * drag.w), flow.zw);
    }
    return flow;
}

@fragment
fn find_curl(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let at = position.xy;
    let turn = cell(first, at + ACROSS).y - cell(first, at - ACROSS).y
        - cell(first, at + DOWN).x + cell(first, at - DOWN).x;
    return vec4<f32>(turn * 0.5 * cells_per_height(first), 0.0, 0.0, 1.0);
}

@fragment
fn confine(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let at = position.xy;
    var uphill = vec2<f32>(
        abs(cell(second, at + ACROSS).x) - abs(cell(second, at - ACROSS).x),
        abs(cell(second, at + DOWN).x) - abs(cell(second, at - DOWN).x),
    );
    uphill /= length(uphill) + 1e-3;
    let force = vec2<f32>(uphill.y, -uphill.x) * cell(second, at).x * frame.push / cells_per_height(first);
    let pushed = clamp(cell(first, at).xy + force, vec2<f32>(-6.0), vec2<f32>(6.0));
    return vec4<f32>(pushed, 0.0, 1.0);
}

@fragment
fn find_divergence(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let at = position.xy;
    let size = size_of(first);
    let own = cell(first, at).xy;
    let left = select(cell(first, at - ACROSS).x, -own.x, at.x < 1.0);
    let right = select(cell(first, at + ACROSS).x, -own.x, at.x > size.x - 1.0);
    let up = select(cell(first, at - DOWN).y, -own.y, at.y < 1.0);
    let down = select(cell(first, at + DOWN).y, -own.y, at.y > size.y - 1.0);
    return vec4<f32>((right - left + down - up) * 0.5, 0.0, 0.0, 1.0);
}

@compute @workgroup_size(8, 8)
fn relax(@builtin(global_invocation_id) place: vec3<u32>) {
    let at = vec2<f32>(place.xy);
    let around = cell(first, at - ACROSS).x + cell(first, at + ACROSS).x
        + cell(first, at - DOWN).x + cell(first, at + DOWN).x;
    let eased = (around - cell(second, at).x) * 0.25;
    textureStore(relaxed, place.xy, vec4<f32>(eased, 0.0, 0.0, 1.0));
}

@fragment
fn project(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let at = position.xy;
    let slope = vec2<f32>(
        cell(second, at + ACROSS).x - cell(second, at - ACROSS).x,
        cell(second, at + DOWN).x - cell(second, at - DOWN).x,
    );
    return vec4<f32>(cell(first, at).xy - slope * 0.5, 0.0, 1.0);
}

fn origin(uv: vec2<f32>) -> vec2<f32> {
    let half_way = uv - blend(first, uv).xy * frame.travel * 0.5;
    return uv - blend(first, half_way).xy * frame.travel;
}

@fragment
fn advect_flow(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return blend(first, origin(position.xy / size_of(first))) * frame.kept_flow;
}

fn carried(uv: vec2<f32>, more: bool) -> vec4<f32> {
    let back = origin(uv);
    let here = back * frame.size;
    var ink = blend(second, back);
    for (var index = 0; index < i32(frame.splats); index++) {
        let pigment = select(frame.pigments[index], frame.more_pigments[index], more);
        if any(pigment > vec4<f32>(0.0)) {
            ink += pigment * mark(here, index);
        }
    }
    return ink * frame.kept_ink;
}

@fragment
fn advect_ink(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return carried(position.xy / size_of(second), false);
}

@fragment
fn advect_more(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return carried(position.xy / size_of(second), true);
}

@fragment
fn renew(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let old = frame.crop.xy + position.xy / size_of(second) * frame.crop.zw;
    return select(vec4<f32>(0.0), blend(first, old), all(old == saturate(old)));
}

@fragment
fn shrink(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return blend(first, position.xy * 5.0 / size_of(first));
}

fn spread(at: vec2<f32>, sigma: f32, way: vec2<i32>) -> vec4<f32> {
    let last = vec2<i32>(textureDimensions(first)) - 1;
    let reach = i32(ceil(sigma * 3.0));
    var gathered = vec4<f32>(0.0);
    var weights = 0.0;
    for (var offset = -reach; offset <= reach; offset++) {
        let weight = exp(-f32(offset * offset) / (2.0 * sigma * sigma));
        let place = vec2<i32>(floor(at)) + way * offset;
        let inside = f32(all(place >= vec2<i32>(0)) && all(place <= last));
        gathered += textureLoad(first, clamp(place, vec2<i32>(0), last), 0) * weight * inside;
        weights += weight;
    }
    return gathered / weights;
}

@fragment
fn tight_across(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return spread(position.xy, 3.0, vec2<i32>(1, 0));
}

@fragment
fn tight_down(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return spread(position.xy, 3.0, vec2<i32>(0, 1));
}

@fragment
fn wide_across(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return spread(position.xy, 2.7, vec2<i32>(1, 0));
}

@fragment
fn wide_down(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return spread(position.xy, 2.7, vec2<i32>(0, 1));
}

fn grain(at: vec2<f32>) -> f32 {
    return fract(sin(dot(at, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

fn film(at: vec2<f32>) -> f32 {
    return (grain(at) - 0.5) / 200.0;
}

fn edge(place: vec2<f32>) -> f32 {
    let centred = ((place - frame.whole.xy) / frame.whole.zw - 0.5) * 2.0;
    return dot(centred, centred);
}

fn look_at(place: vec2<f32>) -> Look {
    var look: Look;
    var weights = 0.0;
    for (var index = 0; index < i32(frame.near); index++) {
        var weight = 1.0;
        if index > 0 {
            let near = frame.places[index];
            let away = max(max(near.xy - place, place - near.xy - near.zw), vec2<f32>(0.0));
            weight -= smoothstep(0.0, frame.blend_width, length(away));
        }
        look.ground += frame.grounds[index].rgb * weight;
        look.ground_edge += frame.ground_edges[index].rgb * weight;
        for (var slot = 0; slot < 3; slot++) {
            look.inks[slot] += frame.inks[index * 6 + slot].rgb * weight;
            look.more_inks[slot] += frame.inks[index * 6 + slot + 3].rgb * weight;
        }
        weights += weight;
    }
    look.ground /= weights;
    look.ground_edge /= weights;
    look.inks *= 1.0 / weights;
    look.more_inks *= 1.0 / weights;
    return look;
}

fn stained(look: Look, slots: vec4<f32>, more_slots: vec4<f32>) -> vec3<f32> {
    return look.inks * slots.rgb + look.more_inks * more_slots.rgb;
}

fn find_slope(uv: vec2<f32>) -> vec2<f32> {
    let texel = 1.0 / size_of(first);
    return vec2<f32>(
        blend(first, uv + ACROSS * texel).a - blend(first, uv - ACROSS * texel).a,
        blend(first, uv + DOWN * texel).a - blend(first, uv - DOWN * texel).a,
    );
}

fn cloud(at: vec2<f32>) -> f32 {
    let corner = floor(at);
    let part = fract(at);
    let ease = part * part * (3.0 - 2.0 * part);
    return mix(
        mix(grain(corner), grain(corner + ACROSS), ease.x),
        mix(grain(corner + DOWN), grain(corner + ACROSS + DOWN), ease.x),
        ease.y,
    );
}

@fragment
fn paper(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = position.xy / frame.stage;
    let inked = frame.crop.xy + uv * frame.crop.zw;
    let place = frame.place.xy + uv * frame.place.zw;
    let look = look_at(place);
    let here = blend(first, inked);
    let ink = stained(look, here, blend(more_first, inked));
    let grained = place / frame.place.w;
    let fibre = cloud(grained * 210.0) * 0.6 + cloud(grained * vec2<f32>(60.0, 420.0)) * 0.4;
    let sheet = look.ground - 0.022 * edge(place) - 0.022 * fibre;
    let taken = max(here.a - ink, vec3<f32>(0.0));
    let rim = 1.0 + min(length(find_slope(inked)) * 3.0, 0.4);
    let color = sheet * exp(-taken * 1.15 * rim * (0.92 + 0.16 * fibre));
    return vec4<f32>(color + film(position.xy), 1.0);
}

@fragment
fn glow(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = position.xy / frame.stage;
    let inked = frame.crop.xy + uv * frame.crop.zw;
    let place = frame.place.xy + uv * frame.place.zw;
    let look = look_at(place);
    let here = blend(first, inked);
    let ink = stained(look, here, blend(more_first, inked));
    var dye = ink * ink / max(here.a, 1e-3) * (0.5 + min(here.a, 2.0));
    dye *= 1.0 + clamp(dot(find_slope(inked), vec2<f32>(-0.6, -1.0)), -0.25, 0.4);
    let spill = stained(look, blend(second, inked), blend(more_second, inked)) * 0.18
        + stained(look, blend(third, inked), blend(more_third, inked)) * 0.28;
    let base = mix(look.ground, look.ground_edge, saturate(edge(place) * 0.6));
    var light = base + dye * 1.15 + spill * spill * 2.2;
    let peak = max(light.r, max(light.g, light.b));
    light = mix(light, vec3<f32>(peak), smoothstep(1.5, 7.0, peak) * 0.6);
    let shown = pow(1.0 - exp(-light * EXPOSURE), vec3<f32>(1.0 / 2.2));
    return vec4<f32>(shown + film(position.xy), 1.0);
}
