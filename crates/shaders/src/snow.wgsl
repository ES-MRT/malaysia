struct Scene {
    size: vec2<f32>,
    cell: f32,
    white: vec4<f32>,
    shade: vec4<f32>,
}

struct Mark {
    @location(0) place: vec4<f32>,
    @location(1) look: vec4<f32>,
}

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) look: vec4<f32>,
    @location(2) @interpolate(flat) radius: f32,
}

@group(0) @binding(0) var<uniform> scene: Scene;

const FLAKE: f32 = 0.0;
const CRYSTAL: f32 = 1.0;
const DRIFT: f32 = 2.0;
const HALO: f32 = 1.7;
const SECTOR: f32 = 1.0471976;

@vertex
fn vertex(@builtin(vertex_index) index: u32, mark: Mark) -> Varyings {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let kind = mark.look.z;
    var varyings: Varyings;
    varyings.look = mark.look;
    varyings.radius = mark.place.z;
    var at = corner * scene.size;
    if kind < DRIFT {
        varyings.local = (corner * 2.0 - 1.0) * HALO;
        let turn = vec2<f32>(cos(mark.look.x), sin(mark.look.x));
        let turned = vec2<f32>(
            varyings.local.x * turn.x - varyings.local.y * turn.y,
            varyings.local.x * turn.y + varyings.local.y * turn.x,
        );
        at = mark.place.xy + turned * mark.place.z;
    } else if kind == DRIFT {
        let height = mix(mark.place.z, mark.place.w, corner.x);
        let depth = height + mark.look.x;
        varyings.local = vec2<f32>(depth * corner.y, mix(mark.look.y, mark.look.w, corner.x));
        at = vec2<f32>(
            mark.place.x + corner.x * scene.cell,
            mark.place.y - height + depth * corner.y,
        );
    }
    let place = at / scene.size;
    varyings.position = vec4<f32>(place.x * 2.0 - 1.0, 1.0 - place.y * 2.0, 0.0, 1.0);
    return varyings;
}

fn crystal(local: vec2<f32>, soft: f32) -> f32 {
    let angle = atan2(local.y, local.x);
    let folded = abs(angle - round(angle / SECTOR) * SECTOR);
    let arm = length(local) * vec2<f32>(cos(folded), sin(folded));
    let spine = max(arm.y - 0.09, arm.x - 1.0);
    let barb = max(abs(arm.x - 0.62 - arm.y * 0.6) - 0.08, arm.y - 0.3);
    return 1.0 - smoothstep(-soft, soft, min(spine, barb));
}

@fragment
fn fragment(varyings: Varyings) -> @location(0) vec4<f32> {
    let kind = varyings.look.z;
    let white = scene.white.rgb;
    let shade = scene.shade.rgb;
    if kind < DRIFT {
        let distance = length(varyings.local);
        var solid = 1.0 - smoothstep(0.45, 1.0, distance);
        if kind == CRYSTAL {
            solid = max(solid * 0.35, crystal(varyings.local, 0.5 / varyings.radius));
        }
        let halo = (1.0 - smoothstep(0.5, HALO, distance)) * 0.55;
        let alpha = solid + halo * (1.0 - solid);
        return vec4<f32>(mix(shade, white, solid / max(alpha, 0.001)), alpha * varyings.look.y);
    }
    if kind == DRIFT {
        let below = varyings.local.x;
        let thick = saturate(varyings.local.y / 1.5);
        let edge = saturate(below + 0.5);
        let lit = mix(0.45, 1.0, smoothstep(0.0, 2.0, below)) * (1.0 - 0.35 * smoothstep(3.0, 26.0, below));
        return vec4<f32>(mix(shade, white, lit), edge * thick);
    }
    return vec4<f32>(white, varyings.look.y);
}
