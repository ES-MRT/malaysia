const NATURAL = 1.0;
const STARS = 2.0;
const DISC = 0.021;
const DAYLIT = vec3<f32>(1.0, 0.93, 0.78);
const SETTING = vec3<f32>(1.0, 0.45, 0.14);

fn cloudy(at: vec2<f32>, octaves: i32) -> f32 {
    var place = at;
    var sum = 0.0;
    var share = 0.5;
    for (var octave = 0; octave < octaves; octave++) {
        sum += share * noise(vec3<f32>(place, frame.seconds * 0.02 + 5.0 * f32(octave)));
        place = mat2x2<f32>(1.6, 1.2, -1.2, 1.6) * place + 7.3;
        share *= 0.5;
    }
    return sum;
}

fn starlight(at: vec2<f32>) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    for (var layer = 0; layer < 2; layer++) {
        let count = select(26.0, 70.0, layer == 1);
        let place = at * count;
        let square = floor(place);
        let dice = vec3<f32>(hash(vec3<f32>(square, 3.0 + f32(layer))), hash(vec3<f32>(square, 13.0)), hash(vec3<f32>(square, 23.0)));
        if dice.x > 0.16 {
            continue;
        }
        let off = (place - square - 0.15 - 0.7 * dice.yz) / count * frame.size.y;
        let bright = pow(hash(vec3<f32>(square, 41.0)), 7.0);
        let twinkle = 0.85 + 0.15 * sin(frame.seconds * (1.0 + 3.0 * dice.y) + TAU * dice.z);
        let tint = mix(vec3<f32>(1.0, 0.8, 0.62), vec3<f32>(0.75, 0.86, 1.0), hash(vec3<f32>(square, 71.0)));
        sum += tint * twinkle * (0.07 + 2.0 * bright) * exp(-dot(off, off) / (0.5 + 1.8 * bright));
    }
    let band = at.y - 0.12 - 0.35 * at.x;
    let dust = 0.4 * noise(vec3<f32>(at * 4.0, 8.0)) + 0.3 * noise(vec3<f32>(at * 11.0, 9.0))
        + 0.2 * noise(vec3<f32>(at * 29.0, 10.0)) + 0.1 * noise(vec3<f32>(at * 71.0, 11.0));
    return sum + vec3<f32>(0.028, 0.032, 0.05) * exp(-band * band * 30.0) * smoothstep(0.15, 0.85, dust);
}

fn bolt_across(down: f32) -> f32 {
    let wander = noise(vec3<f32>(down * 7.0, frame.bolt.z, 1.0)) - 0.5
        + 0.4 * (noise(vec3<f32>(down * 27.0, frame.bolt.z, 2.0)) - 0.5)
        + 0.16 * (noise(vec3<f32>(down * 90.0, frame.bolt.z, 3.0)) - 0.5);
    return (frame.bolt.x + 0.1 * wander) * frame.size.x;
}

fn lightning(at: vec2<f32>) -> f32 {
    let down = at.y / frame.horizon;
    let across = bolt_across(at.y);
    let lean = bolt_across(at.y + 1.0 / frame.size.y) - across;
    let aside = abs(at.x * frame.size.x - across) / sqrt(1.0 + lean * lean);
    let core = 0.0011 * frame.size.y;
    return smoothstep(0.12, 0.3, down) * (6.0 * exp(-aside * aside / (core * core)) + 0.1 * exp(-aside / (core * 26.0)));
}

fn natural(at: vec2<f32>) -> vec3<f32> {
    let aspect = frame.size.x / frame.size.y;
    let up = max(frame.horizon - at.y, 0.0);
    let day = smoothstep(-0.1, 0.28, frame.sun.z);
    let dusk = exp(-pow((frame.sun.z - 0.04) / 0.17, 2.0));
    let low = mix(vec3<f32>(0.01, 0.015, 0.035), vec3<f32>(0.34, 0.62, 0.98), day);
    let high = mix(vec3<f32>(0.003, 0.005, 0.016), vec3<f32>(0.025, 0.13, 0.5), day);
    var color = mix(low, high, pow(clamp(up * 1.3, 0.0, 1.0), 0.6));
    let glow = dusk * exp(-up * 3.2) * (0.45 + 0.55 * exp(-abs(at.x - frame.sun.x) * 2.2));
    color = mix(color, mix(vec3<f32>(0.75, 0.2, 0.2), vec3<f32>(1.25, 0.46, 0.1), exp(-up * 5.0)), glow);
    let night = smoothstep(0.0, -0.3, frame.sun.z);
    if night > 0.0 {
        color += starlight(at * vec2<f32>(aspect, 1.0)) * night;
    }
    let sunward = length((at - frame.sun.xy) * vec2<f32>(aspect, 1.0));
    let sunny = mix(SETTING, DAYLIT, smoothstep(0.0, 0.5, frame.sun.z));
    color += frame.sun.w * sunny * (0.22 * exp(-sunward * 7.0) + 0.7 * exp(-sunward * 26.0));
    color = mix(color, sunny * mix(3.0, 7.0, smoothstep(0.1, 0.5, frame.sun.z)), frame.sun.w * smoothstep(DISC + 0.0015, DISC - 0.0015, sunward));
    let off = (at - frame.moon.xy) * vec2<f32>(aspect, 1.0);
    let moonward = length(off);
    let moonlit = frame.moon.w * (1.0 - day);
    color += moonlit * vec3<f32>(0.5, 0.62, 0.9) * (0.05 * exp(-moonward * 8.0) + 0.12 * exp(-moonward * 30.0));
    if moonward < DISC + 0.002 {
        let seas = 0.5 + 0.45 * noise(vec3<f32>(off * 95.0 + 20.0, 4.0)) + 0.35 * noise(vec3<f32>(off * 260.0 + 60.0, 5.0));
        color = mix(color, vec3<f32>(0.95, 0.93, 0.86) * seas, moonlit * smoothstep(DISC + 0.001, DISC - 0.001, moonward));
    }
    if frame.cover > 0.0 {
        let stormy = min(frame.rain, 1.0);
        let place = vec2<f32>((at.x - 0.5) * aspect, 1.0) / (up + 0.13) + frame.seconds * vec2<f32>(0.012, 0.004) + 40.0;
        let sunside = normalize(vec2<f32>(frame.sun.x - at.x, 0.2)) * 0.14;
        let thick = cloudy(place * 0.9, 6);
        let veiled = max(smoothstep(0.62 - frame.cover * 0.52, 0.8 - frame.cover * 0.3, thick), stormy * 0.96) * smoothstep(-0.01, 0.05, up);
        let lit = clamp(0.55 + (thick - cloudy(place * 0.9 + sunside, 4)) * 2.6, 0.0, 1.0);
        var cloud = mix(vec3<f32>(0.3, 0.34, 0.42), vec3<f32>(1.0), lit) * mix(vec3<f32>(0.04, 0.048, 0.075), vec3<f32>(0.78), day);
        cloud += dusk * vec3<f32>(0.95, 0.36, 0.16) * lit * 0.7;
        cloud = mix(cloud, vec3<f32>(dot(cloud, vec3<f32>(0.333))) * mix(0.52, 0.3, frame.rain - 1.0) * (0.45 + lit), stormy);
        cloud += frame.bolt.y * vec3<f32>(0.55, 0.62, 0.85) * (0.25 + lit) * exp(-abs(at.x - frame.bolt.x) * 3.0);
        color = mix(color, cloud, 1.0 - (1.0 - veiled) * (1.0 - veiled));
        color = mix(color, cloud * 1.15, stormy * (0.75 * exp(-up * 4.0) + 0.1));
        if frame.bolt.y > 0.0 {
            color += frame.bolt.y * vec3<f32>(0.8, 0.86, 1.0) * lightning(at);
        }
    }
    return 1.0 - exp(-color * 1.25);
}

@fragment
fn sky(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let at = position.xy / frame.size;
    var light = vec3<f32>(0.0);
    if frame.sky == NATURAL {
        light = natural(at);
    } else if frame.sky == STARS {
        light = starlight(at * vec2<f32>(frame.size.x / frame.size.y, 1.0));
    }
    return shown(light, position.xy);
}
