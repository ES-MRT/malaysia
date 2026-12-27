const float BODY = 1.0;
const float PANEL = 2.0;
const float FOIL = 3.0;
const float WHITE = 4.0;
const float ANT_BODY = 5.0;
const float ANT_LEG = 6.0;
const float CRYSTAL = 7.0;
const float WINDOW = 8.0;
const float RIM = 9.0;

float material;
float model;
vec4 dance;

float drum(vec3 at, float radius, float half_height) {
    vec2 away = vec2(length(at.xz) - radius, abs(at.y) - half_height);
    return min(max(away.x, away.y), 0.0) + length(max(away, vec2(0.0)));
}

float box(vec3 at, vec3 half_size) {
    vec3 away = abs(at) - half_size;
    return length(max(away, vec3(0.0))) + min(max(away.x, max(away.y, away.z)), 0.0);
}

float rod(vec3 at, vec3 from, vec3 to, float radius) {
    vec3 along = at - from;
    vec3 whole = to - from;
    return length(along - whole * part(dot(along, whole) / dot(whole, whole))) - radius;
}

float dish(vec3 at) {
    return max(abs(length(at - vec3(0.0, 0.8, 0.0)) - 1.0) - 0.035, at.y);
}

float ellipsoid(vec3 at, vec3 radii) {
    float scale = length(at / radii);
    return scale * (scale - 1.0) / max(length(at / (radii * radii)), 1e-3);
}

float oval(vec2 at, vec2 center, vec2 radii) {
    return (length((at - center) / radii) - 1.0) * min(radii.x, radii.y);
}

float line(vec2 at, vec2 from, vec2 to, float radius) {
    vec2 along = at - from;
    vec2 whole = to - from;
    return length(along - whole * part(dot(along, whole) / dot(whole, whole))) - radius;
}

void join(inout float shape, float other, float made_of) {
    if (other < shape) {
        shape = other;
        material = made_of;
    }
}

float ant(vec3 at) {
    float shape = 9.0;
    vec3 half_at = vec3(at.xy, abs(at.z));
    join(shape, ellipsoid(at - vec3(-0.64, 0.07, 0.0), vec3(0.46, 0.33, 0.32)), ANT_BODY);
    join(shape, length(at - vec3(-0.12, 0.0, 0.0)) - 0.10, ANT_BODY);
    join(shape, ellipsoid(at - vec3(0.18, 0.04, 0.0), vec3(0.29, 0.17, 0.16)), ANT_BODY);
    join(shape, ellipsoid(at - vec3(0.66, 0.12, 0.0), vec3(0.26, 0.22, 0.23)), ANT_BODY);
    float walk = 0.07 * sin(seconds * 7.0);
    vec3 back = vec3(-0.30 + walk, 0.30, 0.52);
    vec3 middle = vec3(0.20 - walk, 0.33, 0.58);
    vec3 front = vec3(0.62 + walk, 0.30, 0.50);
    join(shape, rod(half_at, vec3(0.05, 0.0, 0.10), back, 0.035), ANT_LEG);
    join(shape, rod(half_at, back, vec3(-0.62 + walk, -0.42, 0.90), 0.026), ANT_LEG);
    join(shape, rod(half_at, vec3(0.18, 0.0, 0.10), middle, 0.035), ANT_LEG);
    join(shape, rod(half_at, middle, vec3(0.16 - walk, -0.42, 1.0), 0.026), ANT_LEG);
    join(shape, rod(half_at, vec3(0.32, 0.0, 0.10), front, 0.035), ANT_LEG);
    join(shape, rod(half_at, front, vec3(0.98 + walk, -0.40, 0.82), 0.026), ANT_LEG);
    join(shape, rod(half_at, vec3(0.80, 0.26, 0.08), vec3(1.0, 0.62 + walk, 0.22), 0.026), ANT_LEG);
    join(shape, rod(half_at, vec3(1.0, 0.62 + walk, 0.22), vec3(1.36, 0.48, 0.34), 0.022), ANT_LEG);
    join(shape, rod(half_at, vec3(0.86, 0.02, 0.08), vec3(1.02, -0.04, 0.02), 0.035), ANT_LEG);
    return shape;
}

float outline(vec2 at) {
    float index = model - 40.0;
    vec2 place = vec2(mod(index, 10.0), floor(index / 10.0 + 0.001)) + 0.5 + vec2(at.x, -at.y) / 2.4;
    return textureLod(sampler2D(species, filtering), place / vec2(10.0, 9.0), 0.0).r;
}

float creature(vec3 at) {
    float beat = seconds + dance.y;
    if (dance.x < 0.5) {
        at.z += 0.10 * sin(at.x * 3.0 - beat * 3.0);
    } else if (dance.x < 1.5) {
        at.z -= abs(at.x) * (0.25 + 0.75 * sin(beat * 3.4));
    } else if (dance.x < 2.5) {
        at.x += 0.075 * sin(beat * 5.0 + at.x * 6.0) * (1.0 - smoothstep(-0.8, -0.05, at.y));
    } else if (dance.x < 3.5) {
        at.x += 0.10 * sin(at.y * 5.0 + beat * 2.4) * (1.0 - smoothstep(-0.9, 0.3, at.y));
        at.z += 0.12 * sin(at.y * 4.0 + beat * 2.0);
    } else if (dance.x < 4.5) {
        at.x += 0.06 * sin(beat * 1.6 + at.y * 1.5) * (at.y + 1.0);
    } else if (dance.x < 5.5) {
        at.y += 0.05 * sin(at.x * 5.0 + beat * 4.0);
        at.z += 0.08 * sin(at.x * 4.0 - beat * 4.0);
    } else {
        at.z += 0.11 * sin(at.y * 3.0 + beat * 3.0) * (0.6 - 0.5 * at.y);
    }
    vec2 within = clamp(at.xy, vec2(-1.18), vec2(1.18));
    float depth = outline(within);
    if (depth > 0.5) {
        return (abs(at.z) - (depth - 0.5) * 0.60) * 0.6;
    }
    return length(vec2((0.5 - depth) * 0.554 + length(at.xy - within), at.z)) * 0.85;
}

vec3 coat(vec3 at, vec3 fur) {
    const vec3 DARK = vec3(0.13, 0.11, 0.15);
    float pattern = dance.z;
    if (pattern < 0.5) {
        return fur;
    }
    if (pattern < 1.5) {
        return sin(at.x * 21.0 + at.y * 5.0 + noise(at * 4.0) * 5.0) > 0.35 ? DARK : fur;
    }
    if (pattern < 2.5) {
        return noise(at * 8.0 + 3.0) > 0.52 ? fur * 0.45 : fur;
    }
    if (pattern < 3.5) {
        vec3 band = fur.r + fur.b > 1.5 ? DARK : vec3(1.0);
        return sin(at.x * 6.5 + dance.y) > 0.45 ? band : fur;
    }
    if (pattern < 4.5) {
        vec2 dot_at = fract(at.xy * 7.5 + vec2(0.0, 0.5 * mod(floor(at.x * 7.5), 2.0))) - 0.5;
        return length(dot_at) < 0.24 ? mix(fur, vec3(1.0, 0.96, 0.86), 0.7) : fur;
    }
    if (pattern < 5.5) {
        float depth = outline(clamp(at.xy, vec2(-1.18), vec2(1.18)));
        return depth < 0.70 || noise(at * 9.0) > 0.66 ? DARK : fur;
    }
    if (pattern < 6.5) {
        return length(at.xy) < 0.42 ? vec3(0.45, 0.26, 0.12) : fur;
    }
    if (pattern < 7.5) {
        vec3 heart = length(at.xy - vec2(0.0, 0.52)) < 0.13 ? vec3(1.0, 0.85, 0.3) : fur;
        return at.y < 0.18 ? vec3(0.30, 0.62, 0.26) : heart;
    }
    return at.y < -0.35 && abs(at.x) < 0.9 ? vec3(0.52, 0.34, 0.20) : fur;
}

float mug(vec3 at) {
    float handle = length(vec2(length((at.xy - vec2(0.66, 0.02)) * vec2(1.0, 0.85)) - 0.33, at.z)) - 0.075;
    float cup = max(min(drum(at, 0.56, 0.62) - 0.03, handle), -drum(at - vec3(0.0, 0.14, 0.0), 0.50, 0.62));
    float drop = length(at - vec3(0.10, 0.98 + 0.05 * sin(seconds * 0.9), 0.05)) - 0.13;
    float droplet = length(at - vec3(-0.24, 1.25 + 0.06 * sin(seconds * 0.7 + 2.0), -0.12)) - 0.08;
    return min(cup, min(drop, droplet));
}

float crystal_ship(vec3 at) {
    float shape = 9.0;
    vec3 hull = abs(at - vec3(0.15, 0.0, 0.0)) / vec3(1.35, 0.27, 0.27);
    join(shape, (hull.x + hull.y + hull.z - 1.0) * 0.19, CRYSTAL);
    float angle = atan(at.z, at.y);
    float spike_angle = angle - floor(angle / 1.2566 + 0.5) * 1.2566;
    vec2 spoke = vec2(cos(spike_angle), sin(spike_angle)) * length(at.yz);
    vec2 root = vec2(0.42, 0.04);
    vec2 spike = vec2(-1.30, 0.92) - root;
    vec2 along = vec2(at.x, spoke.x) - root;
    float height = part(dot(along, spike) / dot(spike, spike));
    float beside = abs(along.x * spike.y - along.y * spike.x) / length(spike);
    float width = 0.17 * min(height * 4.0, (1.0 - height) * 1.25);
    join(shape, (max(beside, length(along - spike * height) * 0.75) + abs(spoke.y) * 0.8 - width) * 0.62, CRYSTAL);
    return shape;
}

const vec3 HATCH = vec3(0.349, 0.120, 0.929);

float round_pod(vec3 at) {
    float shape = 9.0;
    vec3 half_at = vec3(at.xy, abs(at.z));
    vec3 from_hatch = half_at - HATCH * 0.80;
    float height = dot(from_hatch, HATCH);
    join(shape, length(at) - 0.95, BODY);
    join(shape, length(half_at - HATCH * 0.50) - 0.52, WINDOW);
    join(shape, length(vec2(length(from_hatch - HATCH * height) - 0.50, height)) - 0.065, RIM);
    join(shape, drum(at.yxz + vec3(0.0, 0.93, 0.0), 0.30, 0.07), RIM);
    return shape;
}

float probe(vec3 at) {
    float shape = 9.0;
    vec3 half_at = vec3(abs(at.x), at.yz);
    vec3 corner = abs(at);
    vec3 quarter = vec3(corner.x, at.y, corner.z);
    if (model < 3.5) {
        join(shape, length(at) - 0.42, BODY);
        join(shape, rod(quarter, vec3(0.2, 0.25, 0.2), vec3(0.5, 1.4, 0.5), 0.028), BODY);
    } else if (model < 4.5) {
        join(shape, drum(at - vec3(0.0, 0.35, 0.0), 0.26, 0.55), BODY);
        join(shape, drum(at + vec3(0.0, 0.5, 0.0), 0.34, 0.38), BODY);
        join(shape, box(half_at - vec3(0.88, 0.0, 0.0), vec3(0.27, 0.72, 0.02)), PANEL);
        join(shape, rod(half_at, vec3(0.0), vec3(0.7, 0.0, 0.0), 0.035), BODY);
    } else if (model < 5.5) {
        join(shape, dish(at * 0.9 - vec3(0.0, 0.2, 0.0)) / 0.9, WHITE);
        join(shape, drum(at + vec3(0.0, 0.18, 0.0), 0.27, 0.12), FOIL);
        join(shape, rod(at, vec3(0.2, -0.2, 0.0), vec3(1.45, -0.45, 0.0), 0.03), BODY);
        join(shape, rod(at, vec3(-0.2, -0.2, 0.0), vec3(-1.0, -0.4, 0.0), 0.03), BODY);
        join(shape, box(at - vec3(-1.05, -0.42, 0.0), vec3(0.14, 0.12, 0.12)), BODY);
        join(shape, rod(at, vec3(0.0, -0.2, 0.2), vec3(0.0, -0.7, 0.8), 0.05), FOIL);
    } else if (model < 6.5) {
        float third = 2.0943951;
        vec3 wing = turned_y(at, floor(atan(at.z, at.x) / third + 0.5) * third);
        join(shape, drum(at, 0.27, 0.17), FOIL);
        join(shape, length(at - vec3(0.0, 0.2, 0.0)) - 0.2, WHITE);
        join(shape, box(wing - vec3(0.92, 0.0, 0.0), vec3(0.60, 0.02, 0.19)), PANEL);
    } else if (model < 7.5) {
        join(shape, dish(at - vec3(0.0, 0.75, 0.0)), WHITE);
        join(shape, drum(at - vec3(0.0, 0.05, 0.0), 0.24, 0.5), FOIL);
        join(shape, drum(at.yxz - vec3(-0.05, 0.34, 0.0), 0.26, 0.07), FOIL);
        join(shape, rod(at, vec3(0.0, 0.2, 0.0), vec3(-1.4, 0.1, 0.0), 0.03), BODY);
        join(shape, rod(at, vec3(0.0, -0.4, 0.0), vec3(0.12, -0.75, 0.0), 0.07), BODY);
    } else if (model < 8.5) {
        join(shape, box(at, vec3(1.4, 0.045, 0.045)), BODY);
        join(shape, box(vec3(abs(corner.x - 1.02) - 0.2, at.y, corner.z - 0.55), vec3(0.14, 0.016, 0.42)), PANEL);
        join(shape, drum(at.xzy - vec3(0.0, 0.0, -0.1), 0.12, 0.5), WHITE);
        join(shape, drum(at.yxz - vec3(-0.1, 0.0, -0.35), 0.10, 0.32), WHITE);
        join(shape, box(half_at - vec3(0.42, 0.0, 0.28), vec3(0.10, 0.012, 0.26)), WHITE);
    } else if (model < 9.5) {
        join(shape, drum(at - vec3(0.0, 0.72, 0.0), 0.62, 0.05), WHITE);
        join(shape, rod(at, vec3(0.0, 0.55, 0.0), vec3(0.0, -0.45, 0.0), 0.2), FOIL);
        join(shape, rod(quarter, vec3(0.05, 0.1, 0.05), vec3(0.36, 0.65, 0.36), 0.025), BODY);
        join(shape, box(half_at - vec3(0.42, -0.1, 0.0), vec3(0.22, 0.02, 0.12)), PANEL);
        join(shape, rod(at, vec3(0.0, -0.5, 0.0), vec3(0.0, -1.3, 0.0), 0.025), BODY);
    } else if (model < 10.5) {
        join(shape, box(at, vec3(0.24, 0.32, 0.24)), FOIL);
        join(shape, box(half_at - vec3(0.92, 0.0, 0.0), vec3(0.55, 0.24, 0.018)), PANEL);
        join(shape, rod(half_at, vec3(0.0), vec3(0.5, 0.0, 0.0), 0.03), BODY);
        join(shape, dish(at * 1.5 - vec3(0.0, 0.75, 0.0)) / 1.5, WHITE);
    } else {
        float shield = corner.x / 1.35 + corner.z / 0.85 - 1.0;
        join(shape, max(shield * 0.7, abs(at.y + 0.38) - 0.05), WHITE);
        join(shape, max(shield * 0.7 + 0.06, abs(at.y + 0.24) - 0.03), BODY);
        vec3 mirror = at - vec3(0.0, 0.36, 0.05);
        float hexagon = max(abs(mirror.x) * 0.866 + abs(mirror.y) * 0.5, abs(mirror.y)) - 0.52;
        join(shape, max(hexagon, abs(mirror.z) - 0.05), FOIL);
        join(shape, rod(at, vec3(0.0, -0.3, -0.1), vec3(0.0, 0.3, -0.05), 0.07), BODY);
        join(shape, rod(at, vec3(0.0, 0.36, 0.6), vec3(0.0, -0.1, 0.1), 0.022), BODY);
        join(shape, rod(at, vec3(0.0, 0.36, 0.6), vec3(0.0, 0.85, 0.1), 0.022), BODY);
    }
    return shape;
}

float form(vec3 at) {
    material = 0.0;
    if (model > 39.0) {
        return creature(at);
    }
    if (model > 19.0) {
        return ant(at);
    }
    if (model > 12.5) {
        return round_pod(at);
    }
    if (model > 11.5) {
        return crystal_ship(at);
    }
    if (model < 1.5) {
        return drum(at, 0.97, 0.07) - 0.02;
    }
    if (model < 2.5) {
        return mug(at);
    }
    return probe(at);
}

vec3 slope_of(vec3 at) {
    vec2 aside = vec2(model > 39.0 ? 0.035 : 0.004, 0.0);
    return normalize(vec3(
        form(at + aside.xyy) - form(at - aside.xyy),
        form(at + aside.yxy) - form(at - aside.yxy),
        form(at + aside.yyx) - form(at - aside.yyx)));
}

void paint_manhole(vec3 at, vec3 slope, float lit) {
    float away = length(at.xz);
    vec2 stud = abs(fract(at.xz * 4.5) - 0.5);
    float relief = max(stud.x, stud.y) < 0.33 ? 1.0 : 0.42;
    if (away > 0.86) {
        relief = 1.0;
    } else if (away > 0.80) {
        relief = 0.35;
    } else if (away < 0.16) {
        relief = 0.4;
    }
    paint(vec3(0.80, 0.77, 0.74), vec3(0.66, 0.42, 0.28), smoothstep(0.45, 0.65, noise(at * 5.0)) * 0.7);
    light = lit * mix(0.75, relief, step(0.6, abs(slope.y)));
}

void paint_mug(vec3 at, vec3 slope, float lit) {
    bool drop = at.y > 0.80;
    bool coffee = length(at.xz) < 0.52 && at.y < 0.12 && slope.y > 0.5;
    bool stripe = !drop && !coffee && abs(at.y + 0.05) < 0.13 && length(at.xz) > 0.54 && length(at.xz) < 0.62;
    vec3 color = drop || coffee ? vec3(0.58, 0.34, 0.18) : vec3(0.97, 0.95, 0.90);
    color = stripe ? vec3(0.90, 0.28, 0.22) : color;
    paint(color, color, 0.0);
    light = lit * (drop ? 1.15 : 1.0);
}

void paint_probe(vec3 at, float lit) {
    form(at);
    bool panel = material == PANEL;
    vec3 color = vec3(1.0, 0.98, 0.94);
    if (material == BODY) {
        color = vec3(0.88, 0.91, 0.96);
    } else if (panel) {
        color = vec3(0.36, 0.50, 1.0);
    } else if (material == FOIL) {
        color = vec3(1.0, 0.76, 0.32);
    }
    vec2 cells = abs(fract(at.xy * 7.0 + at.z * 7.0) - 0.5);
    float shine_by = max(cells.x, cells.y) > 0.43 ? 1.1 : 0.75;
    paint(color, color, 0.0);
    light = lit * (panel ? shine_by : 1.05);
}

void paint_living(vec3 at, vec3 tones, float away, float lit) {
    form(at);
    vec3 color = material < 5.5 ? vec3(0.86, 0.34, 0.17) : vec3(0.48, 0.20, 0.14);
    if (model > 39.0) {
        color = coat(at, tones);
    }
    float haze = reset.y > 1.0 ? part((away - 6.0) / 16.0) * (1.0 - 0.5 * two_inks) : 0.0;
    color = mix(color, vec3(1.0, 0.98, 0.95), haze);
    paint(color, color, 0.0);
    light = mix(0.22 + 0.80 * lit, 1.0, haze);
}

void paint_crystal(vec3 at, vec3 slope, float lit) {
    float core = exp(-dot(at.yz, at.yz) / 0.035) * smoothstep(-0.5, 0.2, at.x);
    float facet = 0.5 + 0.5 * dot(slope, normalize(vec3(0.3, 0.8, 0.5)));
    vec3 bright = mix(mix(vec3(0.30, 0.55, 1.0), vec3(0.90, 0.97, 1.0), facet), vec3(1.0, 0.42, 0.30), core);
    paint(bright, mix(vec3(0.55, 0.80, 1.0), vec3(1.0, 0.82, 0.40), core), 0.4);
    light = 0.25 + 0.95 * max(lit, 0.45) * (0.55 + 0.6 * facet) + 0.5 * core;
}

void paint_pod(vec3 at, float lit) {
    form(at);
    lit = max(lit, 0.45);
    vec3 half_at = vec3(at.xy, abs(at.z));
    vec3 across = normalize(cross(vec3(0.0, 1.0, 0.0), HATCH));
    vec2 pane = vec2(dot(half_at, across), dot(half_at, cross(HATCH, across))) / 0.47;
    if (material == RIM) {
        paint(vec3(0.62, 0.62, 0.70), vec3(0.62, 0.62, 0.70), 0.0);
        light = lit * 0.8;
    } else if (material == WINDOW) {
        float head = min(length(pane - vec2(-0.05, 0.16)) - 0.24, oval(pane, vec2(-0.02, -0.30), vec2(0.24, 0.30)));
        float tail = max(abs(pane.y + 0.34 - 0.16 * sin(pane.x * 9.0 + seconds * 2.0)) - 0.05, abs(pane.x - 0.38) - 0.26);
        paint(vec3(1.0, 0.26, 0.44), vec3(0.72, 0.20, 0.95), smoothstep(-0.6, 0.7, pane.y));
        light = min(head, tail) < 0.0 ? 0.10 : 0.50 + 0.55 * lit * (1.0 - smoothstep(0.1, 1.2, length(pane - vec2(-0.35, 0.45))));
    } else {
        bool seam = min(abs(at.y + 0.02), abs(length(at.xy + vec2(0.1, 0.0)) - 0.80)) < 0.022;
        paint(vec3(0.95, 0.95, 0.98), vec3(0.72, 0.74, 0.84), 0.35);
        light = lit * 1.05 * (seam ? 0.35 : 1.0);
    }
}

vec3 seen_from(vec3 way, vec4 turns) {
    return turned_z(turned_y(way, turns.x), turns.y);
}

void draw_craft(int slot) {
    vec4 place = craft[slot];
    vec4 turns = craft_turns[slot];
    if (place.w <= 0.0 || (turns.w > 0.0 && turns.w >= reach) || dot(ray, place.xyz) <= cos(1.7 * turns.z)) {
        return;
    }
    model = place.w;
    dance = craft_dances[slot];
    float touching = max(0.012, 0.55 / (turns.z * pixels));
    vec3 from = seen_from(-place.xyz / turns.z, turns);
    vec3 way = seen_from(ray, turns);
    float along = 1.0 / turns.z - 1.7;
    float away = 1.0;
    for (int tries = 0; tries < 60; tries++) {
        away = form(from + way * along);
        if (away < touching * 0.4 || along > 1.0 / turns.z + 1.8) {
            break;
        }
        along += away * 0.9;
    }
    if (away >= touching) {
        return;
    }
    if (turns.w > 0.0) {
        reach = turns.w;
    }
    vec3 at = from + way * along;
    vec3 slope = slope_of(at);
    vec3 sunward = seen_from(normalize(-eye), turns);
    float lit = 0.16 + 0.95 * part(dot(slope, normalize(sunward - way * 0.55)));
    open_sky = false;
    cell = screen_cell();
    if (model < 1.5) {
        paint_manhole(at, slope, lit);
    } else if (model < 2.5) {
        paint_mug(at, slope, lit);
    } else if (model < 11.5) {
        paint_probe(at, lit);
    } else if (model < 12.5) {
        paint_crystal(at, slope, lit);
    } else if (model < 14.0) {
        paint_pod(at, lit);
    } else {
        paint_living(at, craft_tones[slot].xyz, turns.w, lit);
    }
}
