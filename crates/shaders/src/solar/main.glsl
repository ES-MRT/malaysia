void draw_capsule_trail() {
    if (trail_from.w <= 0.0 || reach <= craft_turns[0].w * 0.985 || dot(ray, trail_from.xyz) <= -0.3) {
        return;
    }
    vec3 along = ray - trail_from.xyz;
    vec3 whole = trail_to.xyz - trail_from.xyz;
    float place = dot(along, whole) / (dot(whole, whole) + 1e-9);
    float height = part(place);
    float away = place > 0.0 && place < 1.0
        ? abs(dot(ray, normalize(cross(trail_from.xyz, trail_to.xyz) + 1e-7)))
        : length(ray - (place > 0.5 ? trail_to.xyz : trail_from.xyz));
    float width = trail_from.w * (1.0 - 0.7 * height) + 0.0008;
    float fire = fract(trail_to.w);
    bool crystal = floor(trail_to.w) < 0.5;
    float glow = max(1.3 * bell(away / width) + 0.30 * exp(-away / (width * 2.0)) - 0.05, 0.0);
    glow *= pow(1.0 - height, 1.4) * (0.65 + 0.7 * noise(vec3(height * 20.0 + seconds * 7.0, away / width, 2.0)));
    if (glow <= 0.03) {
        return;
    }
    if (covers(vec2(7.0, 29.0), glow, light * 0.5)) {
        vec3 bright = crystal ? vec3(0.55, 0.82, 1.0) : vec3(1.0, 0.90, 0.96);
        vec3 dark = crystal ? vec3(1.0, 0.30, 0.26) : vec3(0.86, 0.34, 1.0);
        paint(mix(bright, vec3(1.0, 0.90, 0.62), fire), mix(dark, vec3(1.0, 0.42, 0.14), fire), part(1.1 - glow));
        cell = screen_cell();
    }
    light = max(light, part(glow));
    open_sky = false;
}

void draw_landing() {
    if (landing.w <= 0.0 || dot(ray, landing.xyz) <= 0.0) {
        return;
    }
    vec2 at = on_plane(landing.xyz, above);
    float earth = bodies[EARTH].w / length(eye - bodies[EARTH].xyz);
    float away = length(at) + 1e-5;
    float width = 0.10 * earth + 0.0035;
    float glow = 1.7 * bell(away / width) + 0.45 * max(exp(-away / (width * 1.7)) - 0.08, 0.0);
    glow += 1.1 * exp(-abs(at.y) / 0.0022) * exp(-abs(at.x) / (width * 4.0));
    glow += 0.8 * exp(-abs(away - (1.0 - landing.w) * earth * 0.55) / (0.02 * earth + 0.0016));
    glow *= landing.w;
    if (glow > 0.04) {
        shine(vec2(7.0, 29.0), glow, 0.5, vec3(1.0, 0.97, 0.88), vec3(1.0, 0.62, 0.28), 1.0 - part(glow));
        open_sky = false;
    }
}

void draw_clash() {
    if (clash.w <= 0.0) {
        return;
    }
    float away = length(ray - clash.xyz);
    float churn = layered(ray * 16.0 + seconds * 0.5);
    float cracks = veins(noise(ray * 13.0 + vec3(seconds * 0.6, 0.0, 0.0) + churn), 7.0);
    float glow = clash.w * 1.5 * (exp(-away * away / 0.012) + cracks * exp(-away * away / 0.09));
    if (glow > 0.04) {
        shine(vec2(7.0, 29.0), glow, 0.5, vec3(1.0, 0.93, 0.86), vec3(1.0, 0.42, 0.28), 1.0 - part(glow));
        open_sky = false;
    }
}

vec2 around_focus(vec2 screen) {
    if (glow_width <= 1.0) {
        return screen - vec2(0.0, 0.15);
    }
    vec3 aside = normalize(cross(focus, focus_up));
    vec2 way = vec2(dot(ray, aside), dot(ray, cross(aside, focus)));
    float away = 1.7 * acos(clamp(dot(ray, focus), -1.0, 1.0));
    return away * way / max(length(way), 1e-4) - vec2(0.0, 0.15);
}

void draw_birth(vec2 at) {
    if (birth_star > 0.0) {
        float away = length(at) + 0.002;
        float angle = atan(at.y, at.x);
        float rays = pow(noise(vec3(cos(angle) * 11.0, sin(angle) * 11.0, seconds * 0.5)), 2.4) * 3.2 + pow(abs(cos(angle * 2.0)), 70.0) * 2.2;
        float glow = 0.05 / away + rays * 0.62 * exp(-away * 2.6 / birth_star) * smoothstep(0.0, 0.05, away) + 0.9 * exp(-away * away * 90.0 / birth_star);
        glow *= birth_star;
        if (glow > 0.04) {
            light = max(light, part(glow));
            tone = mix(tone, mix(vec3(0.25, 0.80, 1.0), vec3(1.0), part(glow * 1.1 - 0.35)), part(glow * 2.5));
            shade = mix(shade, tone, part(glow * 3.0));
            open_sky = open_sky && glow <= 0.35;
        }
    }
    if (reset.y > 0.0) {
        float away = length(at) / (reset.y * max(glow_width, 1.0));
        float glow = part(1.6 - 1.5 * away) + 0.5 * exp(-away * away * 0.5) * step(0.001, reset.z + 0.3);
        if (glow > 0.03) {
            light = max(light, part(glow));
            tone = mix(tone, vec3(1.0, 0.98, 0.95), part(glow * 1.5));
            paint(tone, tone, 0.0);
            if (glow > 0.5) {
                open_sky = false;
                reach = 1e9;
            }
            cell = screen_cell();
        }
    }
}

void draw_whiteout() {
    if (omen.y <= 0.0) {
        return;
    }
    light = max(light, omen.y);
    tone = mix(tone, vec3(1.0, 0.97, 0.94), omen.y);
    shade = mix(shade, tone, omen.y);
    open_sky = open_sky && omen.y <= 0.5;
}

void draw_cross() {
    if (cross_light.w <= 0.0 || dot(ray, cross_light.xyz) <= 0.0) {
        return;
    }
    vec3 from = ray - cross_light.xyz;
    float across = dot(from, right) * pixels;
    float upward = dot(from, up) * pixels;
    float arm = cross_light.w * size.y * 0.17;
    float glow = exp(-abs(across) / 1.6) * (1.0 - smoothstep(0.0, upward > 0.0 ? arm * 0.75 : arm * 1.5, abs(upward)));
    glow += exp(-abs(upward) / 1.6) * (1.0 - smoothstep(0.0, arm * 0.62, abs(across)));
    glow = glow * 2.2 + exp(-(across * across + upward * upward) / (arm * arm * 0.05 + 2.0)) * 1.4;
    glow *= min(cross_light.w * 1.5, 1.0);
    if (glow > 0.04) {
        tone = mix(tone, vec3(1.0, 0.97, 0.86), part(glow * 2.0));
        shade = tone;
        light = max(light, part(glow));
        open_sky = false;
        cell = screen_cell();
    }
}

vec3 dotted() {
    bool lit = light > threshold(cell);
    if (two_inks > 0.0) {
        bool negative = open_sky && paper_sky > 0.0;
        return lit != negative ? paper : ink;
    }
    vec3 hue = shaded > threshold(cell + vec2(23.0, 37.0)) ? shade : tone;
    float doubled = part(light) * 2.0;
    float level = floor(doubled) + (fract(doubled) > threshold(cell) ? 1.0 : 0.0);
    if (level > 1.5) {
        return hue;
    }
    if (level > 0.5) {
        return hue * 0.55;
    }
    vec3 night = mix(vec3(0.020, 0.022, 0.045), mix(vec3(0.11, 0.008, 0.018), vec3(0.008, 0.050, 0.058), other_side), max(omen.x, other_side));
    return open_sky ? night : hue * 0.06;
}

void main() {
    vec2 screen = vec2(gl_FragCoord.x - 0.5 * size.x, 0.5 * size.y - gl_FragCoord.y) / (0.5 * size.y) + shift;
    right = normalize(cross(forward, above));
    up = cross(right, forward);
    ray = normalize(forward * focal + right * screen.x + up * screen.y);
    pixels = 0.5 * size.y * focal;
    sky_cells = cells_for(pixels);
    bend_through_lens();
    draw_milky_way();
    draw_star_trails();
    draw_constellation();
    draw_newborn_galaxies();
    draw_tear(0);
    draw_tear(1);
    draw_horror();
    draw_bethlehem();
    draw_magi();
    draw_eye();
    float sun_distance = length(eye);
    vec3 sunward = -eye / sun_distance;
    float sun_radius = asin(part(bodies[0].w / sun_distance));
    draw_sun_glow(acos(clamp(dot(sunward, ray), -1.0, 1.0)), sun_radius);
    draw_lens_rim();
    draw_comet(sunward);
    draw_nova();
    draw_flare();
    draw_crack();
    draw_bodies();
    draw_belt();
    draw_orbits(screen);
    draw_capsule_trail();
    draw_landing();
    draw_clash();
    draw_lady();
    if (devoured.w < 1.0 && !open_sky) {
        light = max(light * (0.06 + 0.94 * devoured.w), own_light);
    }
    draw_devourer(sunward, sun_distance, sun_radius);
    if (reset.z > 0.0) {
        light *= 1.0 - reset.z;
        tone = mix(tone, vec3(1.0), reset.z);
    }
    draw_birth(around_focus(screen));
    for (int slot = 0; slot < 13; slot++) {
        draw_craft(slot);
    }
    draw_whiteout();
    draw_cross();
    drawn = vec4(dotted(), 1.0);
}
