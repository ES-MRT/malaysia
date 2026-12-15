#version 100

precision highp float;
uniform sampler2D tex;
varying vec2 v_coords;

uniform vec2 texel;
uniform float alpha;
uniform vec2 valid;
uniform vec2 frame_origin;
uniform vec2 frame_across;
uniform vec2 frame_down;
uniform vec2 frame_size;
uniform float radius;
uniform float points;
uniform vec2 level;
uniform vec4 rim_layout;
uniform vec4 lens;
uniform vec4 face;
uniform vec4 fill;
uniform vec4 rim_angle_1_0;
uniform vec4 rim_angle_1_1;
uniform vec4 rim_angle_1_2;
uniform vec4 rim_angle_2_0;
uniform vec4 rim_angle_2_1;
uniform vec4 rim_angle_2_2;
uniform vec4 rim_distance_1_0;
uniform vec4 rim_distance_1_1;
uniform vec4 rim_distance_1_2;
uniform vec4 rim_distance_1_3;
uniform vec4 rim_distance_1_4;
uniform vec4 rim_distance_2_0;
uniform vec4 rim_distance_2_1;
uniform vec4 rim_distance_2_2;
uniform vec4 rim_distance_2_3;
uniform vec4 rim_distance_2_4;
uniform vec4 blur;
uniform vec4 outline;
uniform vec4 tone_0;
uniform vec4 tone_1;
uniform vec4 tone_2;

float signed_distance(vec2 edge, float corner_radius);

float inside(vec2 position) {
    return signed_distance(min(position, frame_size - position), radius);
}

vec2 coords_at(vec2 position, vec2 target) {
    vec2 offset = target - position;
    return v_coords + vec2(
        dot(offset, frame_across) / dot(frame_across, frame_across),
        dot(offset, frame_down) / dot(frame_down, frame_down)
    );
}

vec3 box(vec2 position, vec2 corner) {
    return texture2D(tex, clamp(coords_at(position, corner), texel, (valid - 1.0) * texel)).rgb;
}

const float PUSH = 0.171;
const float PUSH_RISE = 0.36;
const float PUSH_HOLD = 0.56;
const float PULL = 0.8;
const float PULL_WIDTH = 0.055;
const float PULL_SOFT = 0.011;
const float SHADE_DEPTH = 0.45;
const float SHADE_SIDE = 0.09;
const float RING_WIDTH = 0.022;
const float RING_DARK = 0.5;
const float RING_DARK_LUMA = 0.25;
const float RIM_LIGHT = 0.1;
const float RIM_LIGHT_DEPTH = 0.075;
const float RIM_LIGHT_FLOOR = 0.35;
const float GLOW = 0.05;
const float TINT_LIFT = 0.16;

float lens_push(float inward) {
    float outer = smoothstep(0.0, PUSH_RISE, inward) * (1.0 - smoothstep(PUSH_HOLD, 1.0, inward));
    float pull = 1.0 - smoothstep(PULL_WIDTH - PULL_SOFT, PULL_WIDTH + PULL_SOFT, inward);
    return PUSH * outer - PULL * pull;
}

float line_at(float inside_distance, float centre, float thickness) {
    float width = max(RING_WIDTH * thickness, points);
    return 1.0 - smoothstep(0.5 * width, 0.5 * width + 0.5, abs(inside_distance - centre));
}

void main() {
    vec2 position = floor(frame_origin + v_coords.x * frame_across + v_coords.y * frame_down) + 0.5;
    float edge_distance = inside(position);
    vec2 across = vec2(0.25, 0.0);
    vec2 down = vec2(0.0, 0.25);
    vec2 gradient = vec2(
        inside(position + across) - inside(position - across),
        inside(position + down) - inside(position - down)
    );
    vec2 normal = -gradient * inversesqrt(max(dot(gradient, gradient), 1e-12));
    float thickness = min(frame_size.x, frame_size.y);
    float inward = clamp(edge_distance / (lens.x * thickness), 0.0, 1.0);
    vec2 target = position + normal * lens_push(inward) * lens.y * thickness;
    vec3 behind = box(position, target);
    vec4 tint = vec4(fill.rgb * fill.a, fill.a);
    vec3 body = behind * (1.0 - tint.a) + tint.rgb;
    float ramp = clamp(1.0 - edge_distance / (SHADE_DEPTH * thickness), 0.0, 1.0);
    float bright = smoothstep(0.2, 0.35, (behind.r + behind.g + behind.b) / 3.0);
    body *= 1.0 - bright * ramp * SHADE_SIDE * abs(normal.x);
    body += (GLOW * ramp * ramp + TINT_LIFT * tint.a) * (1.0 - bright);
    float light = RIM_LIGHT * (RIM_LIGHT_FLOOR + (1.0 - RIM_LIGHT_FLOOR) * normal.y * normal.y);
    body = mix(body, vec3(1.0), light * line_at(edge_distance, RIM_LIGHT_DEPTH * thickness, thickness));
    vec3 here = texture2D(tex, clamp(v_coords, 0.5 * texel, (valid - 0.5) * texel)).rgb;
    float ground = (here.r + here.g + here.b) / 3.0;
    vec3 ring = here * (1.0 - RING_DARK + RING_DARK_LUMA * ground);
    body = mix(body, ring, line_at(edge_distance, 0.5, thickness));
    vec3 shown = mix(here, body, clamp(edge_distance + 0.5, 0.0, 1.0));
    gl_FragColor = vec4(clamp(shown, 0.0, 1.0), 1.0) * alpha;
}
