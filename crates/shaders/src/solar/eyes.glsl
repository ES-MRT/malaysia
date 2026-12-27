const float SPIRAL = 0.0;
const float RING = 1.0;
const float NEBULA = 2.0;
const float ELLIPTICAL = 3.0;
const float CLUSTER = 4.0;

float gaze_through(vec2 at, float kind, float open, vec2 toward, float highlight, out vec3 bright, out vec3 dark, out float dark_part) {
    float seed = gaze_kind.z;
    float mist = layered(vec3(at * 4.5, 7.0 + seed));
    float grain = layered(vec3(at * 11.0, 3.0 + seed));
    vec2 from_pupil = at - toward;
    float around = atan(from_pupil.y, from_pupil.x);
    float iris = length(from_pupil * vec2(1.0, 1.0 / mix(0.16, 0.92, open))) / 0.21;
    float fibers = noise(vec3(cos(around) * 7.0, sin(around) * 7.0, iris * 2.0 - seconds * 0.1));
    float pupil = smoothstep(0.55, 1.25, length(from_pupil / vec2(0.062, 0.150)));
    float glow;
    float iris_glow;
    if (kind == SPIRAL) {
        float lid = mix(0.045, 0.60, open) * (1.0 - 0.42 * min(at.x * at.x, 1.0));
        vec2 disc = vec2(at.x - toward.x * 0.5, (at.y - toward.y * 0.5) / lid);
        float away = length(disc);
        float arms = 0.5 + 0.5 * cos(2.0 * atan(disc.y, disc.x) + 6.2 * log(away + 0.09) - seconds * 0.16 + 1.6 * (mist - 0.5));
        glow = (0.10 + 1.25 * pow(arms, 1.7) * (0.35 + 1.1 * grain)) * exp(-away * 1.55) * (1.0 - smoothstep(0.55, 1.12, away + 0.35 * (mist - 0.5)));
        glow *= 1.0 - 0.75 * smoothstep(0.50, 0.66, mist) * smoothstep(0.25, 0.6, away);
        glow += 0.10 * exp(-away * away * 1.1) * mist;
        bright = mix(vec3(0.62, 0.80, 1.0), vec3(0.70, 0.56, 1.0), part(away * 1.1));
        dark = vec3(1.0, 0.50, 0.74);
        dark_part = smoothstep(0.45, 0.7, grain) * 0.7;
        iris_glow = bell((iris - 0.72) / 0.42) * (0.55 + 0.75 * fibers);
    } else if (kind == RING) {
        vec2 disc = vec2(at.x - toward.x * 0.35, (at.y - toward.y * 0.35) / mix(0.05, 0.88, open));
        float away = length(disc);
        glow = bell((away - 0.76) / 0.115) * (0.30 + 1.25 * grain) * (0.65 + 0.35 * sin(atan(disc.y, disc.x) * 5.0 + seconds * 0.2 + mist * 6.0));
        glow += 0.35 * bell((away - 0.47) / 0.025) * grain;
        bright = vec3(0.45, 0.86, 1.0);
        dark = vec3(0.92, 0.70, 1.0);
        dark_part = smoothstep(0.45, 0.65, grain);
        pupil = smoothstep(0.70, 1.15, length(from_pupil * vec2(1.0, 1.0 / mix(0.2, 1.0, open))) / 0.085);
        iris_glow = exp(-iris * iris * 0.95) * (0.75 + 0.5 * fibers);
    } else if (kind == NEBULA) {
        float lid = mix(0.05, 0.80, open) * (1.0 - 0.18 * min(at.x * at.x, 1.0));
        vec2 disc = vec2(at.x - toward.x * 0.7, (at.y - toward.y * 0.7) / lid);
        float away = length(disc);
        float angle = atan(disc.y, disc.x);
        float coarse = noise(vec3(cos(angle) * 13.0, sin(angle) * 13.0, away * 1.4 - seconds * 0.05));
        float fine = noise(vec3(cos(angle) * 30.0, sin(angle) * 30.0, away * 3.0));
        glow = smoothstep(0.20, 0.42, away) * (1.0 - smoothstep(0.72, 1.10, away + 0.34 * (coarse - 0.5))) * (0.16 + 0.95 * coarse * coarse + 0.45 * fine * fine);
        glow += 0.10 * (1.0 - smoothstep(0.2, 0.45, away));
        bright = away < 0.52
            ? mix(vec3(0.28, 0.62, 1.0), vec3(0.35, 1.0, 0.82), part((away - 0.25) * 4.0))
            : mix(vec3(1.0, 0.86, 0.42), vec3(1.0, 0.30, 0.22), part((away - 0.55) * 2.8));
        dark = bright.gbr * vec3(1.0, 0.7, 1.0);
        dark_part = 0.25 * fine;
        iris_glow = 1.5 * exp(-dot(from_pupil, from_pupil) / 0.0009) + 0.55 * bell((away - 0.36) / 0.05) * coarse;
        pupil = 1.0;
        fibers = 1.0;
    } else {
        vec2 disc = vec2(at.x - toward.x * 0.3, (at.y - toward.y * 0.3) / mix(0.05, 0.62, open));
        float away = length(disc);
        glow = (exp(-away * away * 2.9) * (0.55 + 0.6 * grain) + 0.24 * exp(-away * 1.9) * mist) * 1.05;
        float lane = bell((away - 0.40 - 0.05 * mist) / 0.15) * smoothstep(-0.35, 0.35, disc.y + 0.3 * (mist - 0.5)) * (0.75 + 0.6 * mist);
        glow *= 1.0 - part(lane);
        bright = mix(vec3(1.0, 0.86, 0.66), vec3(1.0, 0.52, 0.34), part(lane * 2.0 + away * 0.4));
        dark = vec3(0.86, 0.30, 0.30);
        dark_part = part(lane) * 0.8 + 0.2 * grain;
        pupil = smoothstep(0.55, 1.2, length(from_pupil / vec2(0.150, 0.050)));
        iris_glow = 0.95 * exp(-iris * iris * 1.6) * (0.6 + 0.6 * fibers);
    }
    glow = max(glow, iris_glow) * mix(1.0, pupil, open);
    if (kind != NEBULA) {
        vec2 spark = from_pupil - vec2(-0.085, 0.095);
        glow = max(glow, 1.4 * exp(-dot(spark, spark) / max(0.00035, highlight)) * open);
        bool elliptical = kind == ELLIPTICAL;
        vec3 near = elliptical ? vec3(1.0, 0.36, 0.26) : vec3(1.0, 0.93, 0.70);
        vec3 far = elliptical ? vec3(0.80, 0.14, 0.22) : vec3(1.0, 0.60, 0.26);
        float iris_part = part(iris_glow * 1.5);
        bright = mix(bright, mix(near, far, smoothstep(0.5, 1.35, iris)), iris_part);
        dark = mix(dark, vec3(1.0, 0.45, 0.24), iris_part);
        dark_part = mix(dark_part, (1.0 - fibers) * 0.5, iris_part);
    }
    return glow;
}

void draw_eye() {
    if (gaze_at.w <= 0.0 || dot(ray, gaze_at.xyz) <= cos(min(gaze_at.w * 1.5, 1.5))) {
        return;
    }
    vec2 plane = on_plane(gaze_at.xyz, vec3(0.0, 1.0, 0.0));
    float across = cos(gaze_kind.y);
    float along = sin(gaze_kind.y);
    vec2 at = vec2(across * plane.x + along * plane.y, across * plane.y - along * plane.x) / gaze_at.w;
    float kind = gaze_kind.x;
    float open = gaze.x;
    float width = 1.0;
    if (kind == CLUSTER) {
        float nearest = 9.0;
        float chosen = 0.0;
        vec2 center = vec2(0.0);
        for (int index = 0; index < 8; index++) {
            float number = float(index);
            float radius = 0.42;
            vec2 middle = vec2(0.0);
            if (index > 0) {
                float angle = number * 0.898 + gaze_kind.z;
                radius = 0.15 + 0.17 * random(vec3(number, gaze_kind.z, 2.0));
                middle = vec2(cos(angle), 0.80 * sin(angle)) * (0.70 + 0.16 * random(vec3(number, gaze_kind.z, 5.0)));
            }
            float away = length(at - middle) / radius;
            if (away < nearest) {
                nearest = away;
                center = middle;
                width = radius;
                chosen = number;
            }
        }
        at = (at - center) / width;
        open *= smoothstep(chosen * 0.09, chosen * 0.09 + 0.35, gaze.x);
        kind = mod(chosen, 4.0) < 1.5 ? RING : ELLIPTICAL;
        if (mod(chosen, 2.0) < 0.5) {
            kind = SPIRAL;
        }
    }
    vec3 bright;
    vec3 dark;
    float dark_part;
    float across_pixels = gaze_at.w * width * pixels;
    float glow = gaze_through(at, kind, open, gaze.yz * 0.55, 2.0 / (across_pixels * across_pixels), bright, dark, dark_part);
    if (random(vec3(cell, 5.0)) > 0.988 - 0.012 * exp(-dot(at, at) * 2.0)) {
        glow = max(glow, 0.9 * exp(-length(at) * 1.4) * open);
    }
    glow *= gaze.w;
    if (tear_from[1].w > 0.0) {
        glow *= torn.y;
    }
    if (threshold(cell + vec2(31.0, 7.0)) < glow / (glow + light * 0.6 + 1e-4)) {
        paint(bright, dark, dark_part);
    }
    light = max(light * (1.0 - 0.7 * gaze.w * exp(-dot(at, at) * 2.0)), glow);
}
