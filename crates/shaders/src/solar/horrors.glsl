const float TENTACLES = 0.0;
const float BUBBLES = 1.0;
const float CHAOS = 2.0;
const float FUNGUS = 3.0;

float tentacle(vec2 at, float along, float middle, float lean, float width, float length_of) {
    return max(abs(at.y - middle) / sqrt(1.0 + lean * lean) - width * max(1.0 - along / length_of, 0.0), along - length_of);
}

float squid_shape(vec2 at) {
    float shape = (length((at - vec2(0.44, 0.03)) / vec2(0.40, 0.25 + 0.03 * sin(at.x * 11.0 + seconds * 0.7))) - 1.0) * 0.25;
    shape = min(shape, (length((at - vec2(0.10, 0.02)) / vec2(0.30, 0.19)) - 1.0) * 0.19);
    float along = 0.30 - at.x;
    for (int index = 0; index < 9 && along > 0.0; index++) {
        float number = float(index) - 4.0;
        float wave = along * 4.2 - seconds * 1.5 + number * 1.9;
        float middle = number * 0.034 * (1.0 + along * 2.6) + 0.15 * along * sin(wave) + 0.06 * along * along * sin(seconds * 0.4 + number);
        float lean = 0.15 * sin(wave) + 0.63 * along * cos(wave);
        shape = min(shape, tentacle(at, along, middle, lean, 0.055, 1.35 + 0.35 * sin(number * 2.3)));
    }
    along = at.x - 0.66;
    for (int index = 0; index < 5 && along > 0.0; index++) {
        float number = float(index) - 2.0;
        float wave = along * 8.0 - seconds * 2.0 + number * 2.1;
        float middle = number * 0.055 * (1.0 + along) + 0.13 * along * sin(wave);
        shape = min(shape, tentacle(at, along, middle, 0.13 * sin(wave) + 1.04 * along * cos(wave), 0.034, 0.62));
    }
    return shape;
}

float draw_bubbles(vec2 at, bool here) {
    float shape = 9.0;
    float hue = 0.0;
    float glow = 0.0;
    for (int index = 0; index < 15; index++) {
        float number = float(index);
        float turn = number * 2.4 + seconds * (0.10 + 0.03 * mod(number, 3.0)) * (mod(number, 2.0) * 2.0 - 1.0);
        float orbit = 0.14 * sqrt(number) * (1.0 + 0.10 * sin(seconds * 0.6 + number));
        float radius = 0.13 + 0.15 * random(vec3(number, 3.0, 8.0));
        vec2 from = at - vec2(1.25 * cos(turn), 0.85 * sin(turn)) * orbit;
        float away = length(from) / radius;
        shape = min(shape, (away - 1.0) * radius);
        if (away < 1.0) {
            vec2 spark = from / radius - vec2(-0.35, 0.4);
            glow = 0.05 + 0.80 * pow(away, 4.0) + 0.30 * pow(0.5 + 0.5 * cos(away * 9.0 - seconds * 1.3 + number), 6.0) + exp(-dot(spark, spark) * 26.0);
            hue = number * 0.9 + away * 2.6 + seconds * 0.35;
        }
    }
    if (shape < 0.0 && here) {
        light = glow * 0.95;
        paint(0.62 + 0.38 * cos(hue + vec3(0.0, 2.1, 4.2)), 0.62 + 0.38 * cos(hue + 1.3 + vec3(0.0, 2.1, 4.2)), 0.4);
    }
    return max(shape, 0.05);
}

float draw_chaos(vec2 at, bool here) {
    float away = length(at * vec2(0.85, 1.0));
    float angle = atan(at.y, at.x);
    vec3 around = vec3(cos(angle), sin(angle), 0.0);
    float drift = seconds * 0.35;
    float edge = 0.42 + 0.20 * noise(around * 2.2 + vec3(0.0, 0.0, drift));
    edge += 0.62 * pow(noise(around * 6.5 + vec3(3.0, 1.0, drift * 1.3)), 2.6) + 0.05 * sin(angle * 9.0 + seconds);
    float shape = (away - edge) * 0.55;
    if (shape < 0.0 && here) {
        float flesh = layered(vec3(at * 3.2, drift));
        float rings = pow(0.5 + 0.5 * cos(away * 24.0 - seconds * 2.0 + angle * 3.0 + 9.0 * flesh), 3.0);
        light = (0.06 + 0.75 * rings * (0.4 + flesh)) * smoothstep(0.13, 0.24, away) * (1.0 - smoothstep(-0.12, 0.0, shape));
        paint(mix(vec3(1.0, 0.35, 0.25), vec3(0.75, 0.25, 1.0), part(away * 1.8)), vec3(0.45, 0.95, 0.40), smoothstep(0.5, 0.7, flesh) * 0.8);
        float teeth = abs(fract(angle * 2.546) - 0.5) * 2.0;
        float mouth = 0.17 + 0.05 * sin(seconds * 0.8);
        if (away < mouth && away > mouth - 0.085 * teeth) {
            light = 0.95;
            paint(vec3(1.0, 0.92, 0.75), shade, 0.0);
        }
    }
    return abs(shape);
}

float fungus_shape(vec2 at, out float veins_of) {
    float flap = 0.55 + 0.42 * sin(seconds * 5.0);
    vec2 head = vec2(0.62, 0.10);
    float shape = min(oval(at, vec2(0.36, 0.02), vec2(0.18, 0.15)), oval(at, vec2(0.12, 0.0), vec2(0.18, 0.16)));
    shape = min(shape, min(oval(at, vec2(-0.12, -0.04), vec2(0.16, 0.13)), oval(at, vec2(-0.33, -0.10), vec2(0.14, 0.095))));
    shape = min(shape, min(oval(at, vec2(-0.52, -0.18), vec2(0.12, 0.06)), oval(at, head, vec2(0.15, 0.14))));
    veins_of = 9.0;
    for (int index = 0; index < 8; index++) {
        float number = float(index);
        float angle = -0.7 + number * 0.36 + 0.12 * sin(seconds * 2.0 + number * 1.7);
        vec2 way = vec2(cos(angle), sin(angle));
        shape = min(shape, line(at, head + way * 0.12, head + way * (0.25 + 0.05 * sin(number * 2.0)), 0.010));
    }
    for (int index = 0; index < 5; index++) {
        float number = float(index);
        float root = 0.42 - 0.20 * number;
        float swing = 0.05 * sin(seconds * 2.2 + number * 1.4);
        vec2 knee = vec2(root + 0.12, -0.32 + swing);
        vec2 foot = vec2(root - 0.02 + swing * 2.0, -0.58);
        shape = min(shape, min(line(at, vec2(root, -0.08), knee, 0.026), line(at, knee, foot, 0.017)));
        shape = min(shape, min(line(at, foot, foot + vec2(0.07, -0.08), 0.012), line(at, foot, foot + vec2(-0.04, -0.09), 0.012)));
    }
    for (int index = 0; index < 2; index++) {
        float number = float(index);
        float angle = 0.35 + number * 0.45 + flap * 0.75;
        vec2 way = vec2(-sin(angle), cos(angle));
        vec2 from = at - vec2(0.24 - 0.14 * number, 0.10);
        vec2 wing = vec2(dot(from, vec2(way.y, -way.x)), dot(from, way));
        shape = min(shape, oval(wing, vec2(0.0, 0.46), vec2(0.20, 0.46)));
        for (int vein = 0; vein < 4; vein++) {
            float aside = float(vein) - 1.5;
            veins_of = min(veins_of, line(wing, vec2(0.0), vec2(aside * 0.13, 0.82 - 0.09 * abs(aside)), 0.001));
        }
    }
    return shape;
}

void draw_red_eyes(vec2 at, float kind) {
    if (kind != TENTACLES && kind != CHAOS) {
        return;
    }
    for (int index = 0; index < 5; index++) {
        float number = float(index);
        vec2 center = kind == CHAOS
            ? vec2(cos(number * 2.4), sin(number * 2.4)) * (0.27 + 0.04 * number)
            : vec2(0.50 + 0.075 * number, 0.07 + 0.045 * sin(number * 2.4));
        vec2 away = at - center;
        float glow = exp(-dot(away, away) / 0.00045) * 1.5 * step(0.14, fract(seconds * 0.17 + number * 0.37)) * horror_mist.x;
        if (glow > light) {
            light = glow;
            paint(vec3(1.0, 0.42, 0.20), shade, 0.0);
        }
    }
}

void draw_horror() {
    if (horror.w <= 0.0 || dot(ray, horror.xyz) <= cos(min(horror.w * 1.9, 1.5))) {
        return;
    }
    vec2 at = on_plane(horror.xyz, vec3(0.0, 1.0, 0.0)) * vec2(horror_mist.y, 1.0) / horror.w;
    at.y += 0.05 * sin(seconds * 0.5 + at.x * 2.0);
    float light_before = light;
    float shaded_before = shaded;
    vec3 tone_before = tone;
    vec3 shade_before = shade;
    float shown = horror_mist.x;
    float gas = layered(ray * 7.0 + 50.0);
    vec2 stretched = at * vec2(0.8, 1.5);
    float cloud = exp(-dot(stretched, stretched)) * (0.22 + 0.75 * gas) * shown * (1.0 - smoothstep(1.15, 1.85, length(at)));
    if (cloud > 0.02) {
        if (covers(vec2(17.0, 3.0), cloud, light)) {
            paint(vec3(0.36, 0.86, 0.80), vec3(0.62, 0.36, 0.95), smoothstep(0.35, 0.65, layered(ray * 5.0 + 9.0)));
        }
        light = 1.0 - (1.0 - light) * (1.0 - cloud * 0.8);
    }
    bool here = noise(vec3(at * 7.0, 3.0)) * 0.94 + 0.03 < shown;
    float kind = horror_mist.z;
    float veins_of = 9.0;
    float shape;
    vec3 edge_tone = vec3(0.55, 1.0, 0.90);
    if (kind == TENTACLES) {
        shape = squid_shape(at);
    } else if (kind == BUBBLES) {
        shape = draw_bubbles(at, here);
    } else if (kind == CHAOS) {
        edge_tone = vec3(1.0, 0.45, 0.55);
        shape = draw_chaos(at, here);
    } else {
        edge_tone = vec3(1.0, 0.62, 0.72);
        shape = fungus_shape(at, veins_of);
    }
    float glow = here ? exp(-abs(shape + 0.006) / 0.014) * (0.25 + 0.6 * gas) : 0.0;
    if (shape < 0.0 && here) {
        light = 0.10 * smoothstep(-0.10, 0.0, shape);
        paint(vec3(0.30, 0.62, 0.66), shade, 0.0);
        glow = max(glow, exp(-abs(veins_of) / 0.010) * 0.62);
    }
    if (glow > light) {
        light = glow;
        paint(edge_tone, shade, 0.0);
    }
    draw_red_eyes(at, kind);
    float veil = 0.13 + 0.30 * smoothstep(0.42, 0.72, noise(vec3(at * 2.4, seconds * 0.22)));
    veil *= horror_mist.w < 0.0 ? passing * (1.0 + horror_mist.w) : max(passing, horror_mist.w);
    veil = torn.x > 0.5 ? 0.85 : veil;
    light = mix(light_before, light, veil);
    if (threshold(cell + vec2(53.0, 19.0)) > veil * 1.5) {
        paint(tone_before, shade_before, shaded_before);
    }
}

float maw_shape(vec2 at) {
    float jaw = devourer.y;
    float along = 0.62 - at.x;
    float teeth = abs(fract(along * 4.6) - 0.5) * 2.0;
    float half_gap = along * tan(jaw) - (0.02 + 0.13 * teeth) * smoothstep(0.10, 0.5, along) * part(jaw * 3.0 + 0.25);
    float gap = (half_gap - abs(at.y + 0.06 * sin(along * 2.0))) * cos(jaw);
    float shape = max(oval(at, vec2(0.24, 0.0), vec2(0.98, 0.60 + 0.02 * sin(at.x * 17.0))), along > 0.0 ? gap : -1.0);
    shape = min(shape, oval(at, vec2(1.05, 0.05), vec2(0.70, 0.40)));
    float behind = at.x - 0.75;
    for (int index = 0; index < 9 && behind > 0.0; index++) {
        float number = float(index) - 4.0;
        float wave = behind * 3.0 - seconds * 1.6 + number * 1.9;
        float middle = number * 0.062 * (1.0 + behind * 1.3) + 0.13 * behind * sin(wave);
        shape = min(shape, tentacle(at, behind, middle, 0.13 * sin(wave) + 0.39 * behind * cos(wave), 0.10, 2.3 + 0.5 * sin(number * 2.3)));
    }
    float below = -at.y - 0.36;
    for (int index = 0; index < 6 && below > 0.0 && below < 0.62; index++) {
        float number = float(index);
        float wave = below * 8.0 - seconds * 2.1 + number * 1.7;
        float lean = 0.12 * sin(wave) + 0.96 * below * cos(wave);
        shape = min(shape, abs(at.x + 0.35 - number * 0.17 - 0.12 * below * sin(wave)) / sqrt(1.0 + lean * lean) - 0.034 * (1.0 - below / 0.62));
    }
    return shape;
}

void draw_devourer(vec3 sunward, float sun_distance, float sun_radius) {
    if (devourer.z <= 0.0 && devoured.z <= 0.0) {
        return;
    }
    if (dot(ray, sunward) <= 0.1 || reach <= sun_distance - bodies[0].w * 1.05) {
        return;
    }
    vec2 from_sun = on_plane(sunward, above) / max(2.5 * sun_radius, min(5.5 * sun_radius, 0.24));
    vec2 at = from_sun - vec2(devourer.x, 0.03 * sin(seconds * 1.3));
    float shape = devourer.z > 0.0 ? maw_shape(at) : 9.0;
    bool here = noise(vec3(at * 6.0, 5.0)) * 0.94 + 0.03 < devourer.z && (torn.x > 0.5 || from_sun.x < mix(2.3, 9.0, devourer.w));
    float glow = exp(-abs(shape + 0.008) / 0.020) * (0.35 + 0.65 * noise(vec3(at * 5.0, seconds * 0.2)));
    if (shape < 0.0) {
        glow = max(glow, 0.35 * exp(-(abs(at.y - 0.30 - 0.05 * sin(at.x * 5.0)) + step(0.55, abs(at.x - 0.35))) / 0.012));
    }
    if (here && shape < 0.0) {
        light = 0.04;
        open_sky = false;
        reach = sun_distance;
        cell = screen_cell();
    }
    if (here && glow > light) {
        light = glow;
        paint(vec3(0.78, 0.52, 1.0), vec3(0.45, 0.75, 1.0), 0.35);
    }
    if (here && shape < 0.0) {
        vec2 belly = at - vec2(devoured.x, 0.0);
        float sparks = noise(vec3(at * 9.0, seconds));
        float swallowed = devoured.y * exp(-dot(belly, belly) / 0.10) * (0.55 + 0.9 * sparks * sparks);
        if (swallowed > light) {
            light = swallowed;
            paint(vec3(1.0, 0.80, 0.36), vec3(1.0, 0.38, 0.12), 0.5);
        }
        for (int index = 0; index < 4; index++) {
            float number = float(index);
            vec2 away = at - vec2(0.10 + 0.15 * number, 0.33 + 0.05 * sin(number * 2.0));
            float spot = 1.5 * exp(-dot(away, away) / 0.0011);
            if (spot > light) {
                light = spot;
                paint(vec3(1.0, 0.30, 0.16), shade, 0.0);
            }
        }
    }
    if (devoured.z > 0.0) {
        float away = length(from_sun) + 0.01;
        vec2 around = from_sun / max(length(from_sun), 1e-5) * 9.0;
        float rays = noise(vec3(around, seconds));
        float burst = devoured.z * (exp(-away * away * 0.7) * 1.6 + 1.1 * rays * rays * exp(-away * 0.5));
        if (burst > 0.04) {
            light = max(light, part(burst));
            tone = mix(tone, vec3(1.0, 0.95, 0.80), part(burst * 1.6));
            shade = mix(shade, vec3(1.0, 0.66, 0.28), part(burst * 2.0));
        }
    }
}

void draw_lady() {
    float distance_of = lady_light.x;
    if (lady.w <= 0.0 || distance_of >= reach || dot(ray, lady.xyz) <= cos(min(lady.w * 1.6, 1.4))) {
        return;
    }
    vec3 across;
    vec3 upward;
    vec2 at = plane_of(lady.xyz, above, across, upward) * vec2(lady_light.w, 1.0) / lady.w;
    vec3 sun_way = normalize(-eye) - lady.xyz;
    vec2 sun_side = normalize(vec2(dot(sun_way, across) * lady_light.w, dot(sun_way, upward)) + 1e-4);
    float below = 0.45 - at.y;
    float sway = 0.03 * sin(seconds * 0.8 + at.y * 3.0) * max(below, 0.0);
    float width = mix(0.19, 0.125, smoothstep(0.0, 0.40, below)) + 0.34 * pow(max(below - 0.42, 0.0) / 1.03, 1.25) + 0.025 * sin(at.y * 7.0 + seconds * 0.9) * smoothstep(0.5, 1.2, below);
    float shape = max(abs(at.x - sway) - width, max(at.y - 0.46 + abs(at.x) * 0.42, -1.05 + 0.05 * sin(at.x * 16.0 + seconds) - at.y)) * 0.85;
    shape = min(shape, min(oval(at, vec2(0.0, 0.665), vec2(0.105, 0.14)), line(at, vec2(0.0, 0.56), vec2(0.0, 0.42), 0.042)));
    shape = min(shape, min(line(at, vec2(-0.18, 0.36), vec2(-0.27, 0.03), 0.038), line(at, vec2(-0.27, 0.03), vec2(-0.21, -0.27), 0.028)));
    vec2 hand = vec2(0.50, 0.40);
    shape = min(shape, min(line(at, vec2(0.18, 0.36), vec2(0.36, 0.16), 0.038), line(at, vec2(0.36, 0.16), hand, 0.027)));
    for (int index = 0; index < 4; index++) {
        shape = min(shape, line(at, hand, vec2(0.52 + 0.035 * float(index), 0.52 - 0.03 * float(index)), 0.010));
    }
    float hair = oval(at, vec2(-0.025, 0.715), vec2(0.145, 0.135));
    float along = 0.06 - at.x;
    for (int index = 0; index < 9 && along > 0.0 && along < 1.25; index++) {
        float number = float(index);
        float length_of = 0.75 + 0.45 * random(vec3(number, 2.0, 6.0));
        float wave = along * 5.0 - seconds * 0.9 + number * 1.3;
        float middle = 0.80 - number * 0.038 - (0.10 + 0.030 * number) * along * 1.6 + 0.10 * along * sin(wave);
        float lean = 0.10 * sin(wave) + 0.5 * along * cos(wave);
        hair = min(hair, max(abs(at.y - middle) / sqrt(1.0 + lean * lean) - 0.030 * (1.0 - along / length_of), along - length_of));
    }
    float shown = lady_light.y;
    float sunlit = 0.35 + 0.75 * part(dot(normalize(at - vec2(0.0, 0.1)), sun_side) + 0.25);
    float glow = max(exp(-abs(shape + 0.004) / 0.013), exp(-abs(hair) / 0.009) * 0.55) * sunlit * shown;
    if (noise(vec3(at * 8.0, 4.0)) * 0.94 + 0.03 < shown && min(shape, hair) < 0.0) {
        reach = distance_of;
        open_sky = false;
        cell = screen_cell();
        light = random(vec3(cell, 6.0)) > 0.992 && shape < 0.0 && at.y < 0.4 ? 0.7 : 0.015;
        paint(vec3(1.0, 0.82, 0.62), shade, 0.0);
    }
    if (glow > light) {
        light = glow;
        paint(vec3(1.0, 0.74, 0.38), vec3(1.0, 0.42, 0.18), hair < shape ? 0.7 : 0.2);
    }
    vec2 eye_at = vec2(abs(at.x - 0.012) - 0.040, at.y - 0.675) * vec2(1.0, 1.9);
    float stare = lady_light.z * 1.5 * exp(-dot(eye_at, eye_at) / 0.00022);
    if (stare > light) {
        light = stare;
        paint(vec3(1.0, 0.97, 0.82), shade, 0.0);
    }
}
