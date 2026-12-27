const int EARTH = 3;
const int JUPITER = 5;
const int SATURN = 6;
const int MOON = 9;
const int OTHER_EARTH = 10;

float other_side = 0.0;
float redness = 0.0;
float own_light = 0.0;

void draw_other_universe() {
    vec3 beyond = ray.zxy;
    float gas = layered(beyond * 3.1 + 70.0);
    float grain = layered(beyond * 7.0 + 31.0);
    float chance = random(vec3(cube_cell(beyond, cells_for(pixels)), 12.0));
    light = 0.05 + 0.62 * smoothstep(0.42, 0.78, gas) * (0.45 + 0.9 * grain);
    paint(vec3(0.24, 0.92, 0.84), vec3(1.0, 0.74, 0.30), smoothstep(0.46, 0.66, grain) * 0.85);
    if (chance > 0.994) {
        light = 1.0;
        paint(chance > 0.997 ? vec3(1.0, 0.90, 0.62) : vec3(0.70, 1.0, 0.96), shade, 0.0);
    }
    if (dot(ray, other_sun.xyz) <= 0.0) {
        return;
    }
    vec2 flat_at = on_plane(other_sun.xyz, above);
    vec2 at = vec2(flat_at.x * 0.90 + flat_at.y * 0.44, (flat_at.y * 0.90 - flat_at.x * 0.44) / 0.34);
    float nearest = 1e9;
    for (int index = 1; index < 4; index++) {
        nearest = min(nearest, abs(length(at) - other_sun.w * (0.36 * float(index) - 0.08)));
    }
    if (nearest * pixels < 1.5 && threshold(screen_cell() + vec2(3.0, 37.0)) < 0.62) {
        light = 0.75;
        paint(vec3(0.45, 1.0, 0.86), vec3(0.45, 1.0, 0.86), 0.0);
        cell = screen_cell();
    }
    float away = acos(clamp(dot(ray, other_sun.xyz), -1.0, 1.0));
    float glow = 1.3 * (1.0 - smoothstep(0.0105, 0.0125, away)) + 0.75 * exp(-max(away - 0.011, 0.0) / 0.014);
    if (glow > 0.03) {
        shine(vec2(9.0, 21.0), glow, 0.6, vec3(0.80, 1.0, 0.97), vec3(0.36, 0.90, 1.0), 0.5 * (1.0 - part(glow)));
    }
}

void draw_crack() {
    redness = omen.x;
    if (crack.w > 0.0) {
        float ragged = min(0.30 * crack.w, 0.055) * (2.0 * layered(ray * 11.0 + 3.0) - 1.0 + 0.7 * (2.0 * noise(ray * 34.0) - 1.0));
        float away = acos(clamp(dot(ray, crack.xyz), -1.0, 1.0)) - crack.w - ragged;
        if (away < 0.0) {
            other_side = 1.0;
            redness = 0.0;
            draw_other_universe();
        }
        float edge = abs(away);
        float glow = 1.5 * exp(-edge / 0.0035) + (away > 0.0 ? 0.85 : 0.35) * exp(-edge / 0.022);
        if (away > 0.0) {
            glow += 1.4 * veins(noise(ray * 19.0 + 4.0), 9.0) * exp(-away / 0.05);
        }
        glow *= part(crack.w * 14.0);
        if (glow > 0.04) {
            shine(vec2(7.0, 29.0), glow, 0.4, vec3(1.0, 0.95, 0.86), vec3(1.0, 0.46, 0.26), 1.0 - part(glow * 0.9));
            redness = glow > 0.35 ? 0.0 : redness;
        }
    }
    if (redness > 0.0) {
        float gas = layered(ray * 3.0 + vec3(0.0, seconds * 0.12, 0.0));
        float glow = omen.x * (0.16 + 0.95 * smoothstep(0.38, 0.72, gas));
        light = 1.0 - (1.0 - light * (1.0 - 0.3 * omen.x)) * (1.0 - part(glow) * 0.85);
        paint(mix(tone, vec3(1.0, 0.24, 0.16), omen.x), mix(shade, vec3(0.80, 0.06, 0.12), omen.x), mix(shaded, 0.55, omen.x));
    }
}

vec3 body_axis(int index) {
    return turned_z(vec3(0.0, 1.0, 0.0), body_turns[index].x);
}

vec3 on_body(int index, vec3 way) {
    return turned_y(turned_z(way, -body_turns[index].x), -body_turns[index].y);
}

vec3 moon_slope(vec3 at, vec3 ground, float near_pixels) {
    vec3 slope = craters(ground, 7.0) + craters(ground, 19.0) * 0.8;
    if (near_pixels > 500.0) {
        slope += craters(ground, 61.0) * 0.7;
    }
    if (near_pixels > 1800.0) {
        slope += craters(ground, 190.0) * 0.6;
    }
    if (near_pixels > 5000.0) {
        slope += craters(ground, 560.0) * 0.5;
    }
    return normalize(at + turned_z(turned_y(slope * 1.25, body_turns[MOON].y), body_turns[MOON].x));
}

float sunlight(int index, vec3 at, vec3 slope, vec3 sunward, vec3 place) {
    if (index == 0) {
        return 0.72 + 0.36 * part(dot(at, -ray));
    }
    float lit = pow(part(dot(slope, sunward) * 1.15), 0.8);
    if (index == MOON) {
        lit *= smoothstep(-0.10, 0.04, dot(at, sunward));
        if (moon_tone.w == 3.0) {
            lit = max(lit, 0.17 * part(dot(slope, normalize(bodies[EARTH].xyz - bodies[MOON].xyz)) + 0.35));
        }
    }
    if (bethlehem.w > 0.0) {
        lit = max(lit, 0.34 * bethlehem.w * part(dot(slope, bethlehem.xyz)));
    }
    if (index == SATURN) {
        vec3 axis = body_axis(index);
        float along = -dot(at, axis) / dot(sunward, axis);
        if (along > 0.0) {
            lit *= 1.0 - 0.75 * ring_light(length(at + sunward * along));
        }
    }
    if (index != MOON && abs(float(index) - moon_tone.w) < 0.5) {
        vec3 to_moon = bodies[MOON].xyz - place;
        float along = dot(to_moon, sunward);
        if (along > 0.0) {
            float away = length(to_moon - sunward * along) / bodies[MOON].w;
            float usual = 0.35 + 0.65 * smoothstep(0.55, 1.15, away);
            lit *= index == EARTH ? mix(usual, 0.03 + 0.97 * smoothstep(0.55, 1.9, away), arc.y) : usual;
        }
    }
    return lit;
}

float earths_shadow(vec3 place, vec3 sunward) {
    vec3 to_earth = bodies[EARTH].xyz - place;
    float along = dot(to_earth, sunward);
    float away = length(to_earth - sunward * along) / bodies[EARTH].w;
    return along > 0.0 ? 1.0 - smoothstep(0.80, 1.12, away) : 0.0;
}

void draw_weather(int index, vec3 at, vec3 ground, vec3 sunward, float lit, float near_pixels) {
    float cover = clouds(ground);
    float cast = clouds(normalize(ground + 0.030 * on_body(index, sunward)));
    float night = max(1.0 - smoothstep(-0.10, 0.10, dot(at, sunward)), 1.0 - devoured.w);
    float cities = city_lights(ground, 2.0 / near_pixels) * night * (1.0 - 0.7 * cover);
    light *= 1.0 - 0.42 * cast * (1.0 - cover);
    if (threshold(cell + vec2(13.0, 47.0)) < cover) {
        vec3 dusk = mix(vec3(0.55, 0.68, 1.0), vec3(1.0, 0.68, 0.46), smoothstep(0.0, 0.12, lit));
        float red = index == OTHER_EARTH ? 0.0 : omen.x;
        tone = mix(dusk, vec3(1.0), smoothstep(0.12, 0.50, lit)) * (1.0 - red * vec3(0.0, 0.4, 0.45));
        shade = tone;
    }
    light = mix(light, lit * 1.12, cover) + 0.05 * cover * night;
    cities = min(pow(cities, 0.62) * 1.7, 1.0) * (0.88 + 0.12 * sin(seconds * 2.5 + random(vec3(cell, 4.0)) * TURN));
    if (cities > 0.03 && cities > light * (0.06 + 0.94 * devoured.w)) {
        own_light = cities;
        light = cities;
        paint(vec3(1.0, 0.80, 0.42), vec3(1.0, 0.58, 0.24), 0.45);
    }
}

void draw_aurora(int index, vec3 ground, float lit) {
    float around = atan(ground.x, ground.z);
    float height = (abs(ground.y) - 0.935 - 0.012 * sin(around * 3.0 + seconds * 0.5)) / 0.016;
    float glow = bell(height) * (0.25 + 1.2 * noise(vec3(around * 5.0, seconds * 0.5, float(index)))) * part(1.0 - lit * 2.2);
    if (glow > light && glow > 0.05) {
        light = glow;
        paint(index == EARTH ? vec3(0.35, 1.0, 0.55) : vec3(0.62, 0.55, 1.0), shade, 0.0);
    }
}

void draw_bolt(vec3 at) {
    float away = length(at - bolt.xyz);
    float glow = bolt.w * (exp(-away * away / 0.0022) * 1.7 + exp(-away * away / 0.02) * 1.1 * (0.3 + noise(at * 30.0)));
    if (glow > light) {
        light = glow;
        paint(vec3(0.86, 0.92, 1.0), shade, 0.0);
    }
}

void draw_outline(int index, float depth, float seen_radius) {
    if (seen_radius <= 12.0 || depth >= sqrt(3.2 / seen_radius)) {
        return;
    }
    if (two_inks > 0.0 && paper_sky > 0.0) {
        light = 0.0;
    } else if (index != 0 && light < 0.02) {
        light = two_inks > 0.0 ? 1.0 : 0.35;
    }
}

void draw_globe(int index) {
    vec3 from = eye - bodies[index].xyz;
    float radius = bodies[index].w;
    float toward = dot(from, ray);
    float inside = toward * toward - dot(from, from) + radius * radius;
    if (inside <= 0.0) {
        return;
    }
    float along = -toward - sqrt(inside);
    if (along <= 0.0 || along >= reach) {
        return;
    }
    float seen_radius = pixels * radius / length(from);
    float near_pixels = length(from) < 1.35 * radius ? pixels * radius / max(along, 0.001 * radius) : seen_radius;
    vec3 at = (from + ray * along) / radius;
    vec3 ground = on_body(index, at);
    vec3 bright;
    vec3 dark;
    float dark_part;
    float strength;
    skin(index == OTHER_EARTH ? EARTH : index, ground, bright, dark, dark_part, strength);
    if (index == OTHER_EARTH) {
        bright *= vec3(0.82, 1.06, 1.0);
        dark *= vec3(0.78, 1.08, 1.02);
    } else if (omen.x > 0.0) {
        bright = mix(bright, bright * vec3(1.2, 0.62, 0.55), omen.x);
        dark = mix(dark, dark * vec3(1.2, 0.55, 0.5), omen.x);
    }
    vec3 slope = index == MOON && seen_radius > 30.0 ? moon_slope(at, ground, near_pixels) : at;
    vec3 sunward = index == 0 ? ray : normalize(-bodies[index].xyz);
    float lit = sunlight(index, at, slope, sunward, from + ray * along + bodies[index].xyz);
    if (index == MOON && arc.y > 0.0) {
        float covered = arc.y * earths_shadow(from + ray * along + bodies[index].xyz, sunward);
        lit *= 1.0 - 0.42 * covered;
        bright = mix(bright, vec3(0.98, 0.34, 0.16), covered);
        dark = mix(dark, vec3(0.50, 0.10, 0.05), covered);
    }
    reach = along;
    open_sky = false;
    light = lit * strength;
    paint(bright, dark, dark_part);
    cell = cube_cell(ground, cells_for(near_pixels));
    if ((index == EARTH || index == OTHER_EARTH) && seen_radius > 5.0) {
        draw_weather(index, at, ground, sunward, lit, near_pixels);
    }
    if (index == EARTH || index == JUPITER || index == SATURN) {
        draw_aurora(index, ground, lit);
    }
    if (bolt.w > 0.0 && abs(float(index) - bolt_world) < 0.5) {
        draw_bolt(at);
    }
    draw_outline(index, sqrt(inside) / radius, seen_radius);
}

void draw_rings() {
    vec3 from = eye - bodies[SATURN].xyz;
    float radius = bodies[SATURN].w;
    vec3 axis = body_axis(SATURN);
    float along = -dot(from, axis) / dot(ray, axis);
    vec3 at = (from + ray * along) / radius;
    float away = length(at);
    float shown = ring_light(away);
    if (along <= 0.0 || along >= reach || shown <= 0.10) {
        return;
    }
    float behind = dot(at, normalize(-bodies[SATURN].xyz));
    float shadow = behind < 0.0 ? smoothstep(0.98, 1.03, sqrt(max(away * away - behind * behind, 0.0))) : 1.0;
    reach = along;
    open_sky = false;
    light = shown * 1.05 * shadow + 0.02;
    paint(vec3(0.97, 0.88, 0.68), vec3(0.72, 0.60, 0.44), 1.0 - shown);
    vec3 across = turned_z(vec3(1.0, 0.0, 0.0), body_turns[SATURN].x);
    float rows = cells_for(pixels * radius / length(from)) / 2.1;
    float row = floor(away * rows);
    float middle = (row + 0.5) / rows;
    float angle = atan(dot(at, cross(across, axis)), dot(at, across));
    float turned = fract((angle + 0.3533 * pow(middle, -1.5) * world_seconds) / TURN + 0.35 * random(vec3(floor(row / 3.0), 5.0, 1.0)));
    cell = vec2(floor(turned * floor(TURN * middle * rows)), row * 7.0);
    light *= 0.38 + 1.15 * noise(vec3(cos(turned * TURN) * 4.0, sin(turned * TURN) * 4.0, row * 0.55));
    float spoke_angle = angle + 0.14 * world_seconds;
    float spokes = noise(vec3(cos(spoke_angle) * 4.0, sin(spoke_angle) * 4.0, 3.0));
    float season = part(1.6 * noise(vec3(seconds * 0.07, 2.0, 9.0)) - 0.35);
    light *= 1.0 - 0.85 * season * smoothstep(0.62, 0.74, spokes) * smoothstep(1.56, 1.64, away) * (1.0 - smoothstep(1.86, 1.94, away));
}

void draw_bodies() {
    for (int index = 0; index < 11; index++) {
        if (index == OTHER_EARTH && other_side < 0.5 && crack.w < 0.5) {
            continue;
        }
        draw_globe(index);
        if (index == SATURN) {
            draw_rings();
        }
    }
}

void draw_belt() {
    for (int layer = 0; layer < 5; layer++) {
        float height = (float(layer) - 2.0) * 0.55;
        float along = (height - eye.y) / ray.y;
        vec2 at = eye.xz + ray.xz * along;
        float away = length(at);
        if (along <= 0.0 || along >= reach || away <= 46.0 || away >= 58.0) {
            continue;
        }
        float spacing = 0.6 * exp2(max(0.0, ceil(log2(along * 2.0 / (pixels * 0.6)))));
        float row = floor(away / spacing);
        float middle = (row + 0.5) * spacing;
        float around = floor(TURN * middle / spacing);
        float turned = belt_turn * mix(0.30, 0.17, part((middle - 46.0) / 12.0));
        float place = floor(fract((atan(at.y, at.x) + turned) / TURN) * around);
        vec3 rock = vec3(place, row, float(layer) * 3.0 + 1.0);
        if (random(rock) >= 0.34 * smoothstep(0.93, 1.0, belt_light) * bell((middle - 52.0) / 3.6)) {
            continue;
        }
        float angle = (place + 0.5) / around * TURN - turned;
        float chance = random(rock + 17.0);
        vec3 center = normalize(vec3(cos(angle) * middle, height, sin(angle) * middle) - eye);
        float wide = max(1.1, pixels / along * min(0.04 + 0.16 * chance * chance, 0.5 * spacing * abs(ray.y)));
        vec3 from = (ray - center) * pixels / wide;
        float edge = length(from) * (wide > 4.0 ? 0.85 + 0.9 * (noise(from * 1.7 + rock) - 0.35) : 1.0);
        if (edge >= 1.0) {
            continue;
        }
        reach = along;
        open_sky = wide < 4.0;
        light = 0.45 + 0.55 * chance;
        if (wide > 4.0) {
            vec3 rough = vec3(noise(from * 3.0 + rock), noise(from * 3.0 + rock + 9.0), noise(from * 3.0 + rock + 17.0)) - 0.5;
            vec3 slope = normalize(from - ray * sqrt(max(1.0 - edge * edge, 0.0)) + 0.7 * rough);
            light = 0.05 + 1.05 * part(dot(slope, normalize(-eye)));
        }
        paint(vec3(0.86, 0.77, 0.66), vec3(0.66, 0.50, 0.40), random(rock + 31.0));
        cell = screen_cell();
    }
}

float orbit_radius(vec3 way) {
    return length(eye.xz - way.xz * eye.y / way.y);
}

void draw_orbits(vec2 screen) {
    if (orbit_light <= 0.0 || abs(eye.y) <= 0.001) {
        return;
    }
    vec3 way = way_through(screen);
    float along = -eye.y / way.y;
    if (along <= 0.0 || along * length(way) >= reach) {
        return;
    }
    vec2 at = eye.xz + way.xz * along;
    float away = length(at);
    float pixel = 2.0 / size.y;
    float thick = length(vec2(orbit_radius(way_through(screen + vec2(pixel, 0.0))) - away, orbit_radius(way_through(screen + vec2(0.0, pixel))) - away));
    for (int index = 1; index < 9; index++) {
        float orbit = length(bodies[index].xz);
        bool on_line = thick < orbit * 0.12 && abs(away - orbit) < thick * (1.05 + 1.3 * orbit_crisp);
        if (!on_line || threshold(screen_cell() + vec2(3.0, 37.0)) >= mix(0.62, 1.0, orbit_crisp)) {
            continue;
        }
        float behind = fract((atan(at.y, at.x) - atan(bodies[index].z, bodies[index].x)) / TURN) * (1.0 - reset.x);
        light = (0.30 + 0.70 * exp(-behind * 5.0)) * orbit_light;
        paint(orbit_tones[index].xyz, orbit_tones[index].xyz, 0.0);
        open_sky = true;
        reach = along * length(way);
        cell = screen_cell();
    }
}
