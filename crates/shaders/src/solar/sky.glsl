const vec3 GALAXY_POLE = vec3(-0.86796, 0.49697, 0.0);
const vec3 GALAXY_HEART = vec3(-0.0556, -0.0959, 0.99384);

vec3 right;
vec3 up;
vec3 seen;
float sky_cells;
float inside_lens = 0.0;
float lens_rim = 0.0;
float star_chance = 0.0;
vec2 torn = vec2(0.0);
float passing = 1.0;

vec3 way_through(vec2 screen) {
    return forward * (focal - arc.x * dot(screen, screen) / (4.0 * focal)) + right * screen.x + up * screen.y;
}

vec3 star_tone(float chance, float warm, float cold) {
    if (chance < warm) {
        return vec3(1.0, 0.78, 0.60);
    }
    return chance < cold ? vec3(0.66, 0.78, 1.0) : vec3(1.0);
}

float veins(float value, float sharp) {
    return pow(1.0 - abs(2.0 * value - 1.0), sharp);
}

void bend_through_lens() {
    seen = ray;
    if (lens.w <= 0.0) {
        return;
    }
    float angle = acos(clamp(dot(ray, lens.xyz), -1.0, 1.0));
    vec3 outward = normalize(ray - lens.xyz * dot(ray, lens.xyz) + 1e-6);
    if (angle < lens.w) {
        float depth = angle / lens.w;
        float bent = 1.15 * depth / pow(1.03 - depth, 0.4);
        inside_lens = 1.0;
        seen = normalize(lens.zxy * cos(bent) + outward.zxy * sin(bent));
    } else {
        float bent = angle - 0.55 * lens.w * exp(-(angle - lens.w) / (lens.w * 0.30));
        seen = lens.xyz * cos(bent) + outward * sin(bent);
    }
    lens_rim = bell((angle / lens.w - 1.0) / 0.035);
}

void draw_milky_way() {
    cell = cube_cell(seen, sky_cells);
    float height = dot(seen, GALAXY_POLE);
    float mist = layered(seen * 4.0 + 3.0 + reset.w);
    float lanes = layered(seen * 9.0 + 20.0);
    float heart = part(dot(seen, GALAXY_HEART));
    float band = exp(-height * height * (26.0 - 14.0 * heart)) * (0.20 + 0.62 * heart * heart) * (0.35 + 1.3 * mist);
    band *= 1.0 - 0.85 * (1.0 - smoothstep(0.0, 0.10, abs(height + 0.05 * (mist - 0.5)))) * smoothstep(0.40, 0.62, lanes);
    light = band * 0.62;
    paint(mix(vec3(0.62, 0.70, 1.0), vec3(1.0, 0.80, 0.60), heart * heart), vec3(0.80, 0.52, 0.86), smoothstep(0.45, 0.70, lanes) * 0.7);
    if (inside_lens > 0.0) {
        float gas = layered(seen * 2.6 + 40.0);
        light = pow(part(gas * 2.1 - 0.62), 1.2);
        paint(vec3(0.45, 0.92, 0.95), vec3(1.0, 0.56, 0.30), smoothstep(0.40, 0.58, layered(seen * 6.0 + 60.0)));
        band = 1.2;
        cell = cube_cell(ray, sky_cells);
    }
    if (newborn_light > 0.0) {
        light = max(light * (1.0 - 0.5 * newborn_light), newborn_light * (0.05 + 0.26 * mist * mist));
        tone = mix(tone, vec3(0.30, 0.52, 1.0), newborn_light);
        shade = mix(shade, vec3(0.55, 0.45, 1.0), newborn_light);
    }
    star_chance = random(vec3(inside_lens > 0.0 ? cube_cell(seen, sky_cells * 0.5) : cell, 3.0 + reset.w));
    if (star_chance > 0.9965 - 0.004 * band) {
        light = 1.0;
        shaded = 0.0;
        tone = star_tone(random(vec3(cell, 8.0)), 0.25, 0.5);
    }
}

void draw_star_trails() {
    if (reset.x <= 0.0) {
        return;
    }
    float row = floor(acos(clamp(ray.y, -1.0, 1.0)) * 150.0);
    float chance = random(vec3(row, 2.0, reset.w));
    float around = fract(atan(ray.z, ray.x) / TURN * (1.0 + floor(chance * 3.0)) + chance * 7.0 + (seconds * 0.05 + swirl) * (chance + 0.4));
    float lit = step(around, reset.x * (0.35 + 0.6 * chance)) * step(random(vec3(row, 6.0, 1.0)), 0.62);
    light = max(light * (1.0 - 0.75 * reset.x), lit * reset.x * (0.30 + 0.70 * random(vec3(row, 9.0, 3.0))));
    if (lit > 0.0) {
        tone = star_tone(chance, 0.3, 0.6);
        shaded = 0.0;
    }
}

void draw_constellation() {
    if (figure_light.x <= 0.0) {
        return;
    }
    for (int index = 0; index < 14; index++) {
        float drawn_part = part(drawn_strokes - float(index));
        vec3 from = stroke_from[index].xyz;
        vec3 to = stroke_to[index].xyz;
        if (drawn_part <= 0.0 || dot(ray, from) <= 0.6) {
            continue;
        }
        vec3 along = ray - from;
        vec3 whole = to - from;
        float height = clamp(dot(along, whole) / dot(whole, whole), 0.0, drawn_part);
        float beside = length(along - whole * height) * pixels;
        float star = min(length(along), drawn_part >= 1.0 ? length(ray - to) : 9.0) * pixels;
        float glow = max(step(beside, 1.0) * 0.55, exp(-star * star / 14.0) * 1.5) * figure_light.x;
        if (glow > light) {
            light = glow;
            paint(star < 5.0 ? vec3(1.0) : vec3(0.60, 0.78, 1.0), shade, 0.0);
            cell = screen_cell();
        }
    }
}

void draw_newborn_galaxies() {
    if (newborn_light <= 0.0) {
        return;
    }
    for (int index = 0; index < 4; index++) {
        vec4 galaxy = newborn[index];
        if (galaxy.w <= 0.0 || dot(ray, galaxy.xyz) <= cos(galaxy.w)) {
            continue;
        }
        float number = float(index) + reset.w;
        float turn = random(vec3(number, 1.0, 4.0)) * 3.14;
        vec2 at = on_plane(galaxy.xyz, vec3(0.2, 1.0, 0.1)) / galaxy.w;
        at = vec2(cos(turn) * at.x - sin(turn) * at.y, sin(turn) * at.x + cos(turn) * at.y);
        at.y /= 0.32 + 0.5 * random(vec3(number, 2.0, 4.0));
        float away = length(at);
        if (away >= 1.0) {
            continue;
        }
        float arms = 0.5 + 0.5 * cos(2.0 * atan(at.y, at.x) + 7.0 * log(away + 0.06) - seconds * 0.35);
        float glow = (pow(arms, 2.2) * 1.25 + 0.10) * exp(-away * 2.1) * (1.0 - away * away) * (0.65 + 0.8 * noise(vec3(at * 7.0, number)));
        glow = (glow + 1.4 * exp(-away * away * 70.0)) * newborn_light;
        if (glow > light) {
            light = glow;
            paint(mix(vec3(0.45, 0.78, 1.0), vec3(1.0), part(1.4 - away * 4.0)), shade, 0.0);
        }
    }
}

void draw_tear(int index) {
    vec4 from = tear_from[index];
    vec4 to = tear_to[index];
    if (from.w <= 0.0) {
        return;
    }
    vec3 along = ray - from.xyz;
    vec3 whole = to.xyz - from.xyz;
    float height = dot(along, whole) / (dot(whole, whole) + 1e-6);
    float inner = part(height);
    float belly = 4.0 * inner * (1.0 - inner);
    if (index == 0) {
        passing = smoothstep(0.55, 0.80, height);
    }
    float away = height > 0.0 && height < 1.0
        ? abs(dot(ray, normalize(cross(from.xyz, to.xyz))))
        : length(ray - (height > 0.5 ? to.xyz : from.xyz));
    if (dot(ray, from.xyz + to.xyz) <= 0.0 || away >= from.w * 1.5 + 0.16) {
        return;
    }
    float ragged = 2.0 * layered(ray * 13.0 + to.w * 9.0) - 1.0 + 0.7 * (2.0 * noise(ray * 37.0) - 1.0);
    away -= from.w * belly + min(0.34 * from.w, 0.075) * belly * ragged;
    vec3 hue = 0.5 + 0.5 * cos(6.2832 * (to.w + vec3(0.0, 0.33, 0.67)));
    if (away < 0.0) {
        if (index == 0) {
            torn.x = 1.0;
        } else {
            torn.y = 1.0;
        }
        vec3 beyond = ray.yzx + float(index) * 3.0;
        float gas = layered(beyond * 3.4 + to.w * 50.0 + vec3(0.0, seconds * 0.03, 0.0));
        light = (0.02 + 0.50 * smoothstep(0.44, 0.80, gas)) * (1.0 - smoothstep(-0.035, 0.0, away));
        paint(mix(hue, vec3(1.0), 0.08), hue.gbr, smoothstep(0.55, 0.72, layered(beyond * 8.0)));
        if (random(vec3(cube_cell(beyond, cells_for(pixels)), 12.0)) > 0.9955) {
            light = 0.9;
            paint(mix(hue, vec3(1.0), 0.6), shade, 0.0);
        }
    }
    float edge = abs(away);
    float wide = min(1.0, from.w * 22.0);
    float glow = 1.4 * exp(-edge / 0.0030) + (away > 0.0 ? 0.75 : 0.30) * exp(-edge / 0.017) * wide;
    if (away > 0.0) {
        glow += 1.3 * veins(noise(ray * 23.0 + 4.0), 9.0) * exp(-away / 0.040) * wide;
    }
    glow *= smoothstep(0.0, 0.03, height) * (1.0 - smoothstep(0.97, 1.0, height)) * part(from.w * 300.0);
    if (glow > 0.04) {
        shine(vec2(7.0, 29.0), glow, 0.4, mix(hue, vec3(1.0, 0.98, 0.94), 0.80), mix(hue, vec3(1.0), 0.12), 1.0 - part(glow * 0.9));
    }
}

void draw_bethlehem() {
    if (bethlehem.w <= 0.0 || dot(ray, bethlehem.xyz) <= 0.3) {
        return;
    }
    vec2 at = on_plane(bethlehem.xyz, vec3(0.0, 1.0, 0.0));
    vec2 side = abs(at);
    vec2 slanted = abs(vec2(at.x + at.y, at.x - at.y)) * 0.7071;
    float away = length(at) + 0.001;
    float upright = exp(-side.x / (0.0045 * exp(-side.y * 3.0) + 0.0012)) * exp(-side.y / (at.y < 0.0 ? 0.26 : 0.12));
    float level = exp(-side.y / (0.0045 * exp(-side.x * 4.0) + 0.0012)) * exp(-side.x / 0.105);
    float corners = exp(-slanted.x / 0.0028) * exp(-slanted.y / 0.045) + exp(-slanted.y / 0.0028) * exp(-slanted.x / 0.045);
    float glow = 0.011 / away + 1.5 * upright + 1.3 * level + 0.8 * corners + 0.42 * exp(-away * 7.5);
    if (at.y < 0.0) {
        float width = 0.012 + 0.30 * side.y;
        glow += 0.42 * bell(at.x / width) * exp(-side.y * 2.6) * (0.55 + 0.9 * noise(vec3(at.x / width * 2.5, 3.0, seconds * 0.15)));
    }
    glow = max(glow - 0.04, 0.0) * bethlehem.w * (0.90 + 0.10 * sin(seconds * 2.3) + 0.05 * sin(seconds * 7.1));
    if (glow > 0.001) {
        shine(vec2(9.0, 21.0), glow, 0.5, mix(vec3(1.0, 0.80, 0.42), vec3(1.0, 0.98, 0.90), part(glow * 0.9)), vec3(1.0, 0.66, 0.30), 0.4 * (1.0 - part(glow)));
        if (glow > 0.6) {
            cell = screen_cell();
        }
    }
}

void draw_magi() {
    for (int index = 0; index < 3; index++) {
        vec4 star = magi[index];
        if (star.w <= 0.0 || dot(ray, star.xyz) <= 0.8) {
            continue;
        }
        vec2 at = abs(on_plane(star.xyz, vec3(0.0, 1.0, 0.0)));
        float upright = exp(-at.x / (0.0026 * exp(-at.y * 14.0) + 0.0009)) * exp(-at.y / 0.055);
        float level = exp(-at.y / (0.0022 * exp(-at.x * 20.0) + 0.0009)) * exp(-at.x / 0.016);
        float glow = max(0.0085 / (length(at) + 0.0005) - 0.035, 0.0) + 1.5 * upright + 1.2 * level;
        glow *= star.w * (0.88 + 0.12 * sin(seconds * 3.1 + float(index) * 2.1));
        if (glow > 0.002) {
            shine(vec2(9.0, 21.0), glow, 0.4, mix(vec3(0.42, 0.66, 1.0), vec3(0.95, 0.98, 1.0), part(glow * 0.9)), vec3(0.55, 0.62, 1.0), 0.3 * (1.0 - part(glow)));
            if (glow > 0.35) {
                cell = screen_cell();
            }
        }
    }
}

void draw_sun_glow(float sun_angle, float sun_radius) {
    float glow = devoured.w * exp(-max(sun_angle - sun_radius, 0.0) / (sun_radius * 0.34 + 0.004));
    if (glow <= 0.03 || star_chance > 0.9965) {
        return;
    }
    float strength = (glow - 0.03) * 0.876;
    if (covers(vec2(11.0, 51.0), strength, light)) {
        paint(vec3(1.0, 0.62, 0.22), vec3(0.90, 0.28, 0.10), 1.0 - glow);
    }
    light = 1.0 - (1.0 - light) * (1.0 - strength);
}

void draw_lens_rim() {
    if (lens_rim <= 0.05) {
        return;
    }
    light = max(light, lens_rim * 0.8);
    if (lens_rim > 0.4) {
        paint(vec3(0.80, 0.90, 1.0), shade, 0.0);
    }
}

void draw_comet(vec3 sunward) {
    if (comet.w <= 0.0 || inside_lens >= 1.0 || dot(ray, comet.xyz) <= 0.5) {
        return;
    }
    vec3 tailward = normalize(comet.xyz * dot(sunward, comet.xyz) - sunward);
    float along = dot(ray, tailward);
    float beside = dot(ray, cross(comet.xyz, tailward));
    float away = along * along + beside * beside;
    float tail = max(along, 0.0);
    float behind = step(0.0, along);
    float head = exp(-away / 0.00006) * 1.6 + exp(-away / 0.0006) * 0.6;
    float gas = behind * exp(-abs(beside) / (0.0022 + 0.018 * tail)) * exp(-tail * 6.0) * 0.75;
    float dust = behind * bell((beside - 1.1 * tail * tail) / (0.006 + 0.13 * tail)) * exp(-tail * 7.0) * 0.85;
    float glow = (head + gas + dust) * comet.w;
    if (glow <= 0.02) {
        return;
    }
    if (covers(vec2(7.0, 29.0), glow, light)) {
        paint(gas > dust ? vec3(0.55, 0.78, 1.0) : vec3(1.0, 0.93, 0.78), shade, 0.0);
    }
    light = 1.0 - (1.0 - light) * (1.0 - part(glow));
}

void draw_nova() {
    if (nova.w <= 0.0) {
        return;
    }
    float away = length(ray - nova.xyz);
    float glow = exp(-away * away / (0.00001 + 0.00022 * nova.w)) * 1.8 * part(nova.w * 2.0) + exp(-away * away / 0.0035) * 0.35 * nova.w;
    if (glow > 0.03 && glow > light) {
        light = part(glow);
        tone = mix(vec3(1.0, 0.55, 0.35), vec3(0.86, 0.93, 1.0), part(nova.w * 1.4 - 0.2));
        shade = tone;
    }
}

void draw_flare() {
    if (flare.z <= 0.0) {
        return;
    }
    vec3 beside = eye - ray * dot(eye, ray);
    float height = length(beside) / bodies[0].w;
    float angle = atan(dot(beside, up), dot(beside, right)) - flare.x;
    angle = atan(sin(angle), cos(angle));
    vec2 at = vec2(angle * height / 0.75, height - 0.99);
    float away = length(at) / flare.y;
    float glow = bell((away - 1.0) / 0.17) * (0.75 + 1.1 * noise(vec3(at * 16.0, seconds * 0.7)));
    glow += 0.35 * bell((away - 0.72) / 0.08) * noise(vec3(at * 30.0, seconds));
    glow *= flare.z * step(0.99, height);
    if (glow > 0.04) {
        shine(vec2(7.0, 29.0), glow, 0.25, vec3(1.0, 0.56, 0.30), vec3(1.0, 0.26, 0.14), 0.6);
    }
}
