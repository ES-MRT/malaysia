const float TURN = 6.28318;
const float EIGHTH = 0.785398163;

vec3 ray;
float pixels;
float reach = 1e9;
float light = 0.0;
vec3 tone = vec3(1.0);
vec3 shade = vec3(0.7, 0.8, 1.0);
float shaded = 0.0;
vec2 cell;
bool open_sky = true;

float part(float value) {
    return clamp(value, 0.0, 1.0);
}

float bell(float value) {
    return exp(-value * value);
}

float random(vec3 at) {
    at = fract(at * vec3(0.1031, 0.1030, 0.0973));
    at += dot(at, at.yxz + 33.33);
    return fract((at.x + at.y) * at.z);
}

float noise(vec3 at) {
    vec3 corner = floor(at);
    vec3 inside = at - corner;
    vec3 eased = inside * inside * (3.0 - 2.0 * inside);
    vec2 step_by = vec2(0.0, 1.0);
    vec4 near = vec4(random(corner), random(corner + step_by.yxx), random(corner + step_by.xyx), random(corner + step_by.yyx));
    vec4 far = vec4(random(corner + step_by.xxy), random(corner + step_by.yxy), random(corner + step_by.xyy), random(corner + step_by.yyy));
    vec4 depth = mix(near, far, eased.z);
    vec2 rows = mix(depth.xy, depth.zw, eased.y);
    return mix(rows.x, rows.y, eased.x);
}

float layered(vec3 at) {
    float sum = 0.0;
    float weight = 0.5;
    for (int layer = 0; layer < 5; layer++) {
        sum += weight * noise(at);
        at = at * 2.03 + 7.1;
        weight *= 0.5;
    }
    return sum;
}

vec3 turned_y(vec3 at, float angle) {
    float across = cos(angle);
    float along = sin(angle);
    return vec3(across * at.x + along * at.z, at.y, across * at.z - along * at.x);
}

vec3 turned_z(vec3 at, float angle) {
    float across = cos(angle);
    float along = sin(angle);
    return vec3(across * at.x - along * at.y, along * at.x + across * at.y, at.z);
}

float threshold(vec2 at) {
    ivec2 place = ivec2(mod(floor(at), 64.0));
    return texelFetch(sampler2D(blue_noise, filtering), place, 0).r * 0.996 + 0.002;
}

vec2 cube_cell(vec3 way, float count) {
    vec3 size = abs(way);
    vec3 face = vec3(way.xy / way.z, way.z > 0.0 ? 4.0 : 5.0);
    if (size.x > size.y && size.x > size.z) {
        face = vec3(way.yz / way.x, way.x > 0.0 ? 0.0 : 1.0);
    } else if (size.y > size.z) {
        face = vec3(way.zx / way.y, way.y > 0.0 ? 2.0 : 3.0);
    }
    return floor((atan(face.xy) / EIGHTH * 0.5 + 0.5) * count) + face.z * vec2(24.0, 40.0);
}

float cells_for(float radius) {
    return 8.0 * exp2(max(floor(log2(max(radius * EIGHTH / 8.0, 1.0)) + 0.75), 0.0));
}

vec2 screen_cell() {
    return floor(gl_FragCoord.xy / 2.0);
}

bool covers(vec2 salt, float strength, float rest) {
    return threshold(cell + salt) < strength / (strength + rest + 1e-5);
}

void paint(vec3 bright, vec3 dark, float dark_part) {
    tone = bright;
    shade = dark;
    shaded = dark_part;
}

void shine(vec2 salt, float strength, float kept, vec3 bright, vec3 dark, float dark_part) {
    if (covers(salt, strength, light * kept)) {
        paint(bright, dark, dark_part);
    }
    light = max(light, part(strength));
}

vec2 plane_of(vec3 center, vec3 above, out vec3 right, out vec3 up) {
    right = normalize(cross(center, above));
    up = cross(right, center);
    return vec2(dot(ray, right), dot(ray, up));
}

vec2 on_plane(vec3 center, vec3 above) {
    vec3 right;
    vec3 up;
    return plane_of(center, above, right, up);
}
