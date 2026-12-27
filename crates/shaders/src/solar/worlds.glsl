float ring_light(float radius) {
    if (radius < 1.24 || radius > 2.27) {
        return 0.0;
    }
    float grain = 0.75 + 0.55 * (noise(vec3(radius * 38.0, 0.0, 0.0)) - 0.5) + 0.45 * (noise(vec3(radius * 110.0, 4.0, 0.0)) - 0.5);
    float inner = 0.26 * smoothstep(1.24, 1.30, radius) * (1.0 - smoothstep(1.51, 1.54, radius));
    float middle = 1.12 * smoothstep(1.51, 1.56, radius) * (1.0 - smoothstep(1.94, 1.955, radius));
    float division = 0.07 * step(1.95, radius) * step(radius, 2.03);
    float outer = 0.86 * smoothstep(2.02, 2.035, radius) * (1.0 - smoothstep(2.262, 2.27, radius)) * smoothstep(0.004, 0.009, abs(radius - 2.214));
    return part((inner + middle + outer) * grain + division);
}

vec2 map_place(vec3 way) {
    return vec2(0.5 + atan(-way.z, way.x) / TURN, 0.5 - asin(clamp(way.y, -1.0, 1.0)) / 3.14159);
}

void skin(int world, vec3 way, out vec3 bright, out vec3 dark, out float dark_part, out float glow) {
    float drift = seconds * 0.02;
    glow = 1.0;
    dark_part = 0.0;
    if (world == 0) {
        float grain = layered(way * 7.0 + drift * 2.0);
        bright = vec3(1.0, 0.80, 0.30);
        dark = vec3(0.98, 0.42, 0.10);
        dark_part = smoothstep(0.40, 0.66, grain);
        glow = 1.1 - (0.35 + 0.4 * two_inks) * dark_part;
    } else if (world == 1) {
        float grain = layered(way * 4.0);
        bright = vec3(0.80, 0.74, 0.68);
        dark = vec3(0.52, 0.47, 0.44);
        dark_part = smoothstep(0.35, 0.62, grain);
        glow = 0.62 + 0.55 * grain + 0.25 * (noise(way * 13.0) - 0.5);
    } else if (world == 2) {
        float grain = layered(vec3(way.x * 1.6, way.y * 5.0 + 1.2 * noise(way * 2.0), way.z * 1.6) + drift);
        bright = vec3(0.98, 0.88, 0.62);
        dark = vec3(0.80, 0.55, 0.26);
        dark_part = smoothstep(0.36, 0.62, grain);
        glow = 1.05 - 0.25 * dark_part;
    } else if (world == 3) {
        vec3 ground = textureLod(sampler2D(earth_day, filtering), map_place(way), 0.0).rgb;
        float strongest = max(ground.r, max(ground.g, ground.b));
        if (strongest < 0.17 && ground.b > ground.r * 1.15) {
            bright = vec3(0.16, 0.42, 0.88);
            dark = vec3(0.09, 0.26, 0.66);
            dark_part = 0.55;
            glow = 0.50;
        } else {
            bright = pow(ground / max(strongest, 1e-3), vec3(1.35));
            dark = bright * 0.86;
            dark_part = 0.35;
            glow = 0.30 + 0.80 * pow(strongest, 0.8);
        }
    } else if (world == 4) {
        float grain = layered(way * 2.6 + 3.0);
        float ice = smoothstep(0.90, 0.94, abs(way.y) + 0.08 * (grain - 0.5));
        dark_part = smoothstep(0.44, 0.62, grain);
        bright = mix(vec3(0.92, 0.46, 0.24), vec3(1.0), ice);
        dark = mix(vec3(0.55, 0.22, 0.13), vec3(1.0), ice);
        glow = mix(1.0 - 0.35 * dark_part, 1.15, ice);
    } else if (world == 5) {
        float height = way.y + 0.035 * (layered(way * 5.0 + vec3(drift, 0.0, 0.0)) - 0.5) * 2.0;
        float bands = noise(vec3(height * 9.0, 2.0, 7.0)) * 0.65 + noise(vec3(height * 23.0, 5.0, 1.0)) * 0.35;
        bright = vec3(0.97, 0.87, 0.70);
        dark = vec3(0.74, 0.42, 0.24);
        dark_part = smoothstep(0.40, 0.60, bands);
        glow = 1.05 - 0.38 * dark_part;
        float spot = length(vec2((atan(way.x, way.z) - 0.35) * 0.62, (way.y + 0.36) * 1.5)) / 0.17;
        if (spot < 1.0) {
            bright = vec3(0.90, 0.32, 0.18);
            dark = vec3(0.72, 0.22, 0.14);
            dark_part = smoothstep(0.2, 1.0, spot);
            glow = 0.85;
        } else if (spot < 1.3) {
            bright = vec3(1.0, 0.95, 0.85);
            dark_part = 0.0;
            glow = 1.1;
        }
    } else if (world == 6) {
        float bands = noise(vec3(way.y * 8.0, 3.0, 1.0)) * 0.6 + noise(vec3(way.y * 21.0, 8.0, 2.0)) * 0.4;
        bright = vec3(0.97, 0.87, 0.62);
        dark = vec3(0.78, 0.62, 0.36);
        dark_part = smoothstep(0.36, 0.66, bands);
        glow = 1.03 - 0.24 * dark_part;
    } else if (world == 7) {
        bright = vec3(0.68, 0.94, 0.95);
        dark = vec3(0.42, 0.76, 0.82);
        dark_part = 0.5 - 0.5 * way.y;
        glow = 1.02 - 0.14 * dark_part + 0.06 * noise(vec3(way.y * 9.0, 1.0, 1.0));
    } else if (world == 9) {
        bright = moon_tone.xyz;
        dark = moon_tone.xyz * 0.62;
        dark_part = smoothstep(0.4, 0.6, layered(way * 3.0));
        glow = 1.05 - 0.3 * dark_part;
    } else {
        float bands = noise(vec3(way.x * 1.4, way.y * 8.0, way.z * 1.4) + drift);
        float wisps = smoothstep(0.70, 0.80, noise(vec3(way.x * 2.4, way.y * 17.0, way.z * 2.4) + 9.0));
        bright = mix(vec3(0.32, 0.50, 0.98), vec3(0.92, 0.96, 1.0), step(0.5, wisps));
        dark = vec3(0.17, 0.26, 0.74);
        dark_part = smoothstep(0.35, 0.65, bands);
        glow = 1.0 - 0.3 * dark_part + 0.25 * wisps;
        if (length(vec2((atan(way.x, way.z) - 0.2) * 0.7, (way.y + 0.3) * 1.6)) < 0.2) {
            bright = vec3(0.12, 0.18, 0.55);
            dark = bright;
            glow = 0.55;
        }
    }
}

float clouds(vec3 way) {
    vec3 carried = turned_y(way, world_seconds * 0.010);
    float storms = 0.0;
    for (int index = 0; index < 4; index++) {
        float storm = float(index);
        float side = mod(storm, 2.0) * 2.0 - 1.0;
        float latitude = side * (0.28 + 0.09 * storm + 0.05 * sin(world_seconds * 0.03 + storm));
        float longitude = storm * 1.9 + world_seconds * (0.012 + 0.004 * storm);
        vec3 center = vec3(cos(latitude) * cos(longitude), sin(latitude), cos(latitude) * sin(longitude));
        float away = length(carried - center);
        if (away < 0.42) {
            float spin = side * -3.6 * exp(-away * away / 0.015);
            carried = carried * cos(spin) + cross(center, carried) * sin(spin) + center * dot(center, carried) * (1.0 - cos(spin));
            storms += 0.17 * exp(-away * away / 0.012) - 0.55 * exp(-away * away / 0.00022);
        }
    }
    vec3 at = carried * vec3(3.0, 5.2, 3.0);
    float warp = noise(at * 0.8 + vec3(0.0, world_seconds * 0.016, 7.0));
    float cover = layered(at + 1.5 * warp + vec3(world_seconds * 0.014, 0.0, world_seconds * 0.009));
    float edges = noise(carried * 21.0 + vec3(world_seconds * 0.03, 2.0, 0.0));
    float height = abs(way.y);
    cover += 0.10 * bell((height - 0.08) / 0.10) + 0.09 * bell((height - 0.74) / 0.18) - 0.07 * bell((height - 0.40) / 0.13);
    return smoothstep(0.50, 0.70, cover + 0.16 * (edges - 0.5) + storms);
}

float city_lights(vec3 way, float width) {
    vec2 place = map_place(way);
    float sum = 0.0;
    for (int index = 0; index < 4; index++) {
        vec2 corner = vec2(mod(float(index), 2.0), floor(float(index) / 2.0)) - 0.5;
        vec3 lit = textureLod(sampler2D(earth_night, filtering), place + width * corner * vec2(0.16, 0.32), 0.0).rgb;
        sum += part(lit.r * 1.25 - lit.b * 0.75 - 0.09);
    }
    return sum * 0.25;
}

vec3 craters(vec3 way, float count) {
    vec3 at = way * count - 0.5;
    vec3 corner = floor(at);
    vec3 slope = vec3(0.0);
    for (int index = 0; index < 8; index++) {
        float number = float(index);
        vec3 place = corner + vec3(mod(number, 2.0), mod(floor(number / 2.0), 2.0), floor(number / 4.0));
        vec3 chance = vec3(random(place + count), random(place.yzx + count + 5.0), random(place.zxy + count + 9.0));
        vec3 away = at - place - (chance - 0.5) * 0.5;
        float edge = length(away) / (0.14 + 0.30 * chance.x * chance.y + 0.001);
        if (edge < 1.45) {
            slope += away / (length(away) + 1e-4) * (edge < 1.0 ? -0.75 * edge * edge : 0.9 * (1.45 - edge)) * smoothstep(1.45, 1.2, edge);
        }
    }
    return slope;
}
