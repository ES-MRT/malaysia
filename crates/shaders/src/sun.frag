// options: Sun
const bool SUN = true;                    // option: Show the sun
const int SUN_FACE = 0;                   // option: Look | Realistic | Plain
const vec3 COLOR = vec3(1.0, 0.93, 0.78); // option: Color of the light
const bool WARM = true;                   // option: Colors at sunrise and sunset
const float SIZE = 42.0;                  // option: Size | 10 to 160
const bool EDGE = false;                  // option: With an edge
const float HALO = 0.5;                   // option: Glow
// options: Moon
const bool MOON = true;                   // option: Rises at night
const int MOON_FACE = 0;                  // option: Look | Realistic | Plain | if MOON
const int PHASE = 0;                      // option: Phase | Today's | New | Waxing crescent | First quarter | Waxing gibbous | Full | Waning gibbous | Last quarter | Waning crescent | if MOON | if MOON_FACE = 0
const float MOON_SIZE = 38.0;             // option: Size | 10 to 160 | if MOON
const bool MOON_EDGE = false;             // option: With an edge | if MOON
// options: Path
const int CLOCK = 0;                      // option: Time | The clock's | A quick day | Fixed
const int PACE = 1;                       // option: A day lasts | Half a minute | 1 minute | 5 minutes | 30 minutes | if CLOCK = 1
const float HOUR = 17.0;                  // option: Fixed hour | 0 to 24 | if CLOCK = 2
const int DAWN = 1;                       // option: Rises at | 5:00 | 6:00 | 7:00 | 8:00
const int DUSK = 1;                       // option: Sets at | 17:00 | 18:00 | 19:00 | 20:00 | 21:00
const int SIDE = 0;                       // option: Rises on | The left | The right
const float HEIGHT = 0.84;                // option: Height | 0.2 to 0.95
const float WIDTH = 0.56;                 // option: Width | 0.2 to 0.7
// options: Light and shadow
const float LIGHT = 0.5;                  // option: Light
const float SHADE = 0.35;                 // option: Shadow
const float REACH = 450.0;                // option: Length of the shadows | 100 to 1500
const float RAYS = 0.35;                  // option: Rays between the windows
const float NIGHT = 0.4;                  // option: Darkness of the night
const float LAMPS = 0.5;                  // option: Windows at night

const float PI = 3.14159265;
const float CORNER = 16.8;
const int SUNLIGHT = 0;
const int MOONLIGHT = 1;

float quickDayHours() {
    float minutes = PACE == 0 ? 0.5 : PACE == 1 ? 1.0 : PACE == 2 ? 5.0 : 30.0;
    return 7.0 + iTime * 0.4 / minutes;
}

float hour() {
    if (CLOCK == 0) { return iDate.w / 3600.0; }
    return CLOCK == 1 ? mod(quickDayHours(), 24.0) : HOUR;
}

float turnSinceSunrise(int light) {
    float dawn = 5.0 + float(DAWN);
    float day = 12.0 + float(DUSK) - float(DAWN);
    float since = mod(hour() - dawn, 24.0);
    float part = since < day ? since / day : 1.0 + (since - day) / (24.0 - day);
    return (part + float(light)) * PI;
}

vec2 orbit(int light) {
    float turn = turnSinceSunrise(light);
    float side = SIDE == 0 ? -1.0 : 1.0;
    return iResolution.xy * (vec2(0.5, 0.04) + vec2(WIDTH, HEIGHT) * vec2(side * cos(turn), sin(turn)));
}

float phaseFromNewToNew() {
    if (PHASE > 0) { return float(PHASE - 1) / 8.0; }
    float early = iDate.y < 2.0 ? 1.0 : 0.0;
    float daysSinceNewMoonOf2000 = floor(365.25 * (iDate.x - 2000.0 - early)) + floor(30.6001 * (iDate.y + 2.0 + 12.0 * early)) + iDate.z + iDate.w / 86400.0 - 68.6;
    float quickNights = CLOCK == 1 ? floor((quickDayHours() - 12.0) / 24.0) : 0.0;
    return clamp(fract(daysSinceNewMoonOf2000 / 29.530588 + max(quickNights, 0.0) / 8.0), 0.06, 0.94);
}

float risen(int light) {
    if (light == MOONLIGHT && !MOON) { return 0.0; }
    return smoothstep(-0.1, 0.3, sin(turnSinceSunrise(light)));
}

float power(int light) {
    if (light == SUNLIGHT) { return risen(SUNLIGHT); }
    float full = MOON_FACE == 0 ? 0.5 - 0.5 * cos(phaseFromNewToNew() * 2.0 * PI) : 1.0;
    return risen(MOONLIGHT) * mix(0.22, 0.45, full);
}

float dayPart() {
    float part = turnSinceSunrise(SUNLIGHT) / PI;
    return part > 1.5 ? part - 2.0 : part;
}

vec3 tint(int light) {
    if (light == MOONLIGHT) { return vec3(0.62, 0.74, 1.0); }
    if (!WARM) { return COLOR; }
    float part = dayPart();
    float high = min(part, 1.0 - part);
    bool dawn = part < 0.5;
    vec3 horizon = dawn ? vec3(0.76, 0.66, 1.0) : vec3(0.70, 0.42, 0.92);
    vec3 low = dawn ? vec3(1.0, 0.70, 0.72) : vec3(1.0, 0.38, 0.30);
    vec3 warm = dawn ? vec3(1.0, 0.84, 0.58) : vec3(1.0, 0.62, 0.28);
    vec3 tone = mix(mix(horizon, low, smoothstep(-0.02, 0.07, high)), warm, smoothstep(0.06, 0.17, high));
    return mix(tone * mix(vec3(1.0), COLOR, 0.5), COLOR, smoothstep(0.15, 0.34, high));
}

vec3 discTint(int light) {
    if (light == MOONLIGHT || !WARM) { return tint(light); }
    return mix(COLOR * vec3(1.0, 0.54, 0.26), COLOR, smoothstep(0.0, 0.65, sin(turnSinceSunrise(SUNLIGHT))));
}

vec4 dockThenWindows(int i) {
    return i == 0 ? iDock : iWindows[i - 1];
}

float outside(vec2 at, vec4 box) {
    float corner = CORNER * iScale;
    return length(max(abs(at - box.xy - box.zw * 0.5) - box.zw * 0.5 + corner, 0.0)) - corner;
}

float angleBetween(vec2 from, vec2 to) {
    return atan(from.x * to.y - from.y * to.x, dot(from, to));
}

float inView(vec4 box) {
    vec2 shown = max(min(box.xy + box.zw, iResolution.xy) - max(box.xy, 0.0), 0.0);
    return smoothstep(0.06, 0.4, shown.x * shown.y / (box.z * box.w));
}

float underneath(vec2 at, vec2 toSun, vec4 box) {
    vec2 edge = box.xy + step(0.0, toSun) * box.zw - at;
    vec2 parts = abs(edge) / max(abs(toSun), 0.001);
    return min(parts.x, parts.y) * length(toSun);
}

vec2 hiddenAndGrazed(vec2 at, vec2 sun, vec4 box) {
    float gap = outside(at, box);
    vec2 toSun = sun - at;
    if (box.z < 1.0 || gap > length(toSun)) { return vec2(0.0); }
    float felt = smoothstep(0.0, 140.0 * iScale, outside(sun, box)) * inView(box);
    if (gap <= 0.0) {
        return vec2(smoothstep(0.0, 140.0 * iScale, underneath(at, toSun, box)) * felt, 0.0);
    }
    box += vec4(0.3, 0.3, -0.6, -0.6) * CORNER * iScale;
    vec2 middle = box.xy + box.zw * 0.5 - at;
    float a = angleBetween(middle, box.xy - at);
    float b = angleBetween(middle, box.xy + vec2(box.z, 0.0) - at);
    float c = angleBetween(middle, box.xy + vec2(0.0, box.w) - at);
    float d = angleBetween(middle, box.xy + box.zw - at);
    float low = min(min(a, b), min(c, d));
    float high = max(max(a, b), max(c, d));
    float atSun = angleBetween(middle, toSun);
    float disc = 60.0 * iScale / length(toSun);
    float part = clamp((min(high, atSun + disc) - max(low, atSun - disc)) / (2.0 * disc), 0.0, 1.0);
    float miss = min(abs(atSun - low), abs(atSun - high)) * length(toSun);
    float graze = exp(-miss / (110.0 * iScale)) * exp(-gap / (REACH * 1.6 * iScale));
    return vec2(smoothstep(0.0, 1.0, part) * exp(-gap / (REACH * iScale)), graze) * felt;
}

vec2 reachingAndGrazing(vec2 at, vec2 sun, int count) {
    vec2 light = vec2(1.0, 0.0);
    for (int i = 0; i < count; i++) {
        vec2 box = hiddenAndGrazed(at, sun, dockThenWindows(i));
        light = vec2(light.x * (1.0 - box.x), max(light.y, box.y));
    }
    return light;
}

float chance(vec3 cell) {
    return fract(sin(dot(cell, vec3(127.1, 311.7, 74.7))) * 43758.5453);
}

float noise(vec3 at) {
    vec3 cell = floor(at);
    vec3 part = at - cell;
    part = part * part * (3.0 - 2.0 * part);
    vec2 next = vec2(0.0, 1.0);
    vec4 near = vec4(chance(cell), chance(cell + next.yxx), chance(cell + next.xyx), chance(cell + next.yyx));
    vec4 far = vec4(chance(cell + next.xxy), chance(cell + next.yxy), chance(cell + next.xyy), chance(cell + next.yyy));
    vec4 deep = mix(near, far, part.z);
    vec2 row = mix(deep.xz, deep.yw, part.x);
    return mix(row.x, row.y, part.y);
}

float cloud(vec3 at) {
    float sum = 0.0;
    float weight = 0.533;
    for (int i = 0; i < 4; i++) {
        sum += weight * noise(at);
        at = at * 2.03 + 7.1;
        weight *= 0.5;
    }
    return sum;
}

vec3 boilingSun(vec2 place, vec3 tone) {
    float front = sqrt(max(1.0 - dot(place, place), 0.0));
    float spin = iTime * 0.02;
    vec3 ball = vec3(place.x * cos(spin) + front * sin(spin), place.y, front * cos(spin) - place.x * sin(spin));
    float bend = cloud(ball * 4.0 + iTime * 0.04);
    float threads = 1.0 - abs(2.0 * cloud(ball * 9.0 + 3.0 * bend) - 1.0) * 2.4;
    float heat = 0.12 + 1.05 * pow(front, 0.75) + (threads - 0.45) * (0.42 - 0.3 * front) + (bend - 0.5) * 0.5;
    vec3 face = mix(pow(tone, vec3(9.0)), pow(tone, vec3(3.5)), smoothstep(0.05, 0.65, heat));
    return mix(face, mix(tone, vec3(1.0), 0.8), smoothstep(0.55, 1.15, heat));
}

const vec3 SEAS_MIDDLE_AND_RADIUS[14] = vec3[14](
    vec3(-0.22, 0.52, 0.30), vec3(0.27, 0.46, 0.18), vec3(0.45, 0.14, 0.21), vec3(0.80, 0.29, 0.10),
    vec3(0.73, -0.10, 0.15), vec3(0.54, -0.27, 0.09), vec3(-0.72, 0.22, 0.27), vec3(-0.58, -0.04, 0.22),
    vec3(-0.24, -0.34, 0.19), vec3(-0.57, -0.41, 0.11), vec3(-0.02, 0.83, 0.08), vec3(0.05, 0.22, 0.09),
    vec3(-0.36, -0.14, 0.16), vec3(-0.45, 0.12, 0.17));
const vec3 TYCHO_COPERNICUS_KEPLER_ARISTARCHUS[4] = vec3[4](vec3(-0.14, -0.68, 0.42), vec3(-0.33, 0.17, 0.13), vec3(-0.61, 0.14, 0.09), vec3(-0.67, 0.40, 0.07));

vec2 leanOfCraters(vec2 place, float many) {
    vec2 at = place * many;
    vec2 lean = vec2(0.0);
    for (int y = -1; y <= 1; y++) {
        for (int x = -1; x <= 1; x++) {
            vec2 cell = floor(at) + vec2(float(x), float(y));
            float size = chance(vec3(cell, many));
            vec2 to = at - cell - 0.2 - 0.6 * vec2(chance(vec3(cell, many + 1.0)), chance(vec3(cell, many + 2.0)));
            float away = length(to) + 0.0001;
            float part = away / (0.1 + 0.32 * size * size);
            lean += to / away * (part < 1.0 ? -part * part : exp((1.0 - part) * 4.0) * 0.8);
        }
    }
    return lean;
}

vec4 moonFace(vec2 place) {
    float front = sqrt(max(1.0 - dot(place, place), 0.0));
    vec2 rough = vec2(cloud(vec3(place * 5.0, 1.0)), cloud(vec3(place * 5.0, 9.0))) - 0.5;
    float land = 1.0;
    for (int i = 0; i < 14; i++) {
        vec3 sea = SEAS_MIDDLE_AND_RADIUS[i];
        land *= smoothstep(0.5, 1.4, length(place + rough * 0.3 - sea.xy) / sea.z);
    }
    float bright = mix(0.5, 0.86, land) + 0.3 * (cloud(vec3(place * 14.0, 3.0)) - 0.5);
    for (int i = 0; i < 4; i++) {
        vec3 splash = TYCHO_COPERNICUS_KEPLER_ARISTARCHUS[i];
        vec2 to = place - splash.xy;
        float away = length(to) / splash.z;
        float streak = noise(vec3(normalize(to + 0.0001) * 8.0, float(i) * 3.0));
        bright += 0.2 * exp(-away * away * 14.0) + 0.2 * smoothstep(0.3, 0.9, streak) * exp(-away * 1.5);
    }
    vec2 rounded = place * (1.0 + 0.35 * dot(place, place));
    vec2 lean = (leanOfCraters(rounded, 5.0) * 0.8 + leanOfCraters(rounded, 11.0) * 0.7 + leanOfCraters(rounded, 23.0) * 0.5) * mix(0.35, 1.0, land);
    vec3 ground = normalize(vec3(place + lean * 0.22, front + 0.05));
    float turn = phaseFromNewToNew() * 2.0 * PI;
    float facing = max(dot(ground, vec3(sin(turn), 0.0, -cos(turn))), 0.0);
    float lit = min(2.0 * facing / (facing + max(front, 0.12)), 1.15);
    vec3 face = mix(vec3(0.07, 0.09, 0.15), vec3(1.0, 0.98, 0.94) * bright, min(lit, 1.0)) + vec3(0.12) * max(lit - 1.0, 0.0);
    return vec4(face, mix(0.3, 1.0, smoothstep(0.0, 0.3, lit)));
}

void mainImage(out vec4 color, in vec2 at) {
    float day = smoothstep(-0.15, 0.35, sin(turnSinceSunrise(SUNLIGHT)));
    vec3 seen = wallpaper(at).rgb * mix(vec3(1.0) - NIGHT * vec3(1.0, 0.9, 0.65), vec3(1.0), day);
    if (WARM) {
        float high = min(dayPart(), 1.0 - dayPart());
        seen *= mix(vec3(1.0), tint(SUNLIGHT), LIGHT * 0.5 * (1.0 - smoothstep(0.04, 0.26, abs(high))));
    }
    for (int light = SUNLIGHT; light <= MOONLIGHT; light++) {
        float strength = power(light);
        if (strength <= 0.0) { continue; }
        vec2 sun = orbit(light);
        float away = length(at - sun);
        vec2 passed = reachingAndGrazing(at, sun, int(iWindowCount) + 1);
        float lit = passed.x;
        seen *= 1.0 - SHADE * 0.75 * min(strength * 1.4, 1.0) * (1.0 - lit);
        float glow = 0.12 + 0.6 * exp(-away / (0.38 * iResolution.x));
        vec3 added = tint(light) * LIGHT * strength * glow * lit;
        if (RAYS > 0.0) {
            vec2 way = (at - sun) / max(away, 1.0);
            float streak = smoothstep(0.25, 0.8, 0.7 * noise(vec3(way * 9.0, iTime * 0.05)) + 0.3 * noise(vec3(way * 21.0, iTime * 0.08)));
            float beam = RAYS * strength * lit * (0.2 + 1.1 * passed.y) * exp(-away / (0.8 * iResolution.x));
            seen *= 1.0 - 0.3 * beam * (1.0 - streak);
            added += tint(light) * beam * streak * 0.45;
        }
        seen *= mix(vec3(1.0), tint(light), min(LIGHT * strength * lit * (0.25 + glow), 1.0));
        seen = 1.0 - (1.0 - seen) * (1.0 - min(added, 1.0));
        float size = (light == SUNLIGHT ? SIZE : MOON_SIZE) * iScale;
        if ((light == SUNLIGHT ? SUN : MOON) && away < size * 9.0) {
            vec2 place = (at - sun) / size;
            bool realistic = (light == SUNLIGHT ? SUN_FACE : MOON_FACE) == 0;
            float onlyLight = (light == SUNLIGHT ? EDGE : MOON_EDGE) ? 0.0 : 1.0;
            float far = away / size;
            float fromBrightSide = far;
            float own = 1.0;
            float around = 1.0;
            if (light == MOONLIGHT && realistic) {
                float turn = phaseFromNewToNew() * 2.0 * PI;
                float facing = place.x * sin(turn) - sqrt(max(1.0 - far * far, 0.0)) * cos(turn);
                own = smoothstep(0.0, 0.6, facing) * smoothstep(1.3, 0.75, far);
                around = 0.55 - 0.45 * cos(turn);
                fromBrightSide = length(place - vec2(0.42 * (1.0 + cos(turn)) * sign(sin(turn)), 0.0) * onlyLight);
            }
            vec3 tone = discTint(light);
            vec3 deep = pow(tone, vec3(light == SUNLIGHT ? 2.5 : 0.8));
            float flames = light == MOONLIGHT || !realistic ? 0.5 : cloud(vec3(normalize(place + 0.0001) * 2.5, iTime * 0.06));
            float halo = min(strength * HALO * 1.4 * exp(-max(fromBrightSide - 1.0 + onlyLight, 0.0) / (0.5 + 1.8 * flames)), 1.0);
            seen = 1.0 - (1.0 - seen * mix(vec3(1.0), deep, halo)) * (1.0 - tone * halo * (light == SUNLIGHT ? 0.8 : 0.35));
            float inside = smoothstep(size + 0.7, size - 0.7, away);
            vec4 disc = vec4(mix(mix(tone, vec3(1.0), 0.6), deep, pow(min(away / size, 1.0), 3.0)), 1.0);
            if (realistic && inside > 0.0) {
                disc = light == SUNLIGHT ? vec4(boilingSun(place, tone), 1.0) : moonFace(place);
            }
            disc = vec4(disc.rgb * disc.a, disc.a) * inside;
            if (light == MOONLIGHT && realistic) {
                own *= mix(1.0, dot(disc.rgb, vec3(0.333)), smoothstep(0.95, 0.4, far));
            }
            float up = min(risen(light) * 3.0, 1.0);
            disc *= mix(1.0, smoothstep(0.95, 0.2, far), onlyLight) * up;
            float flare = onlyLight * up * (0.75 * own * exp(-fromBrightSide * fromBrightSide * 1.3) + 0.45 * around * exp(-fromBrightSide * 0.9));
            vec3 shine = mix(tone, vec3(1.0), exp(-fromBrightSide * fromBrightSide * 0.8)) * min(flare, 1.0);
            seen = disc.rgb + seen * (1.0 - disc.a);
            seen = 1.0 - (1.0 - seen) * (1.0 - shine);
        }
    }
    float lamps = 0.0;
    for (int i = 1; i <= int(iWindowCount); i++) {
        vec4 box = dockThenWindows(i);
        lamps += inView(box) * exp(-max(outside(at, box), 0.0) / (65.0 * iScale));
    }
    seen = 1.0 - (1.0 - seen) * (1.0 - vec3(1.0, 0.8, 0.55) * min(lamps, 1.3) * LAMPS * 0.75 * (1.0 - day));
    float grain = fract(sin(dot(at, vec2(12.9898, 78.233))) * 43758.5453) - 0.5;
    color = vec4(seen + grain / 255.0, 1.0);
}
