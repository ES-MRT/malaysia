#version 100

precision highp float;
uniform sampler2D tex;
varying vec2 v_coords;

uniform vec2 texel;
uniform vec2 valid;
uniform float saturation;
uniform vec4 veil;
uniform float cap;
uniform vec2 frame_origin;
uniform vec2 frame_across;
uniform vec2 frame_down;
uniform vec4 hollow;
uniform float radius;
uniform vec2 copies;
uniform vec2 along;
uniform float span;
uniform vec4 bump;
uniform float bump_radius;
uniform float joint;
uniform float alpha;

float shape_distance(vec2 position, vec2 size, float corner_radius);

float depth(vec2 position, vec4 area, float corner_radius) {
    return shape_distance(position - area.xy, area.zw, corner_radius);
}

void main() {
    vec2 position = floor(frame_origin + v_coords.x * frame_across + v_coords.y * frame_down) + 0.5;
    float beside_bump = bump.z > 0.0 ? -depth(position, bump, bump_radius) : 10000.0;
    float at = dot(position, along);
    float start = at < copies.y ? copies.x : copies.y;
    vec2 in_copy = position - start * along;
    bool between_copies = at < start || at > start + span;
    vec2 open = vec2(between_copies ? 10000.0 : depth(in_copy, hollow, radius), beside_bump);
    float joined = max(joint, min(open.x, open.y)) - length(max(joint - open, 0.0));
    float covered = clamp(0.5 - joined, 0.0, 1.0);
    vec3 color = texture2D(tex, clamp(v_coords, 0.5 * texel, (valid - 0.5) * texel)).rgb;
    float luma = dot(color, vec3(0.2126, 0.7152, 0.0722));
    color = clamp(luma + saturation * (color - luma), 0.0, 1.0);
    color = min(veil.rgb + color * (1.0 - veil.a), cap);
    gl_FragColor = vec4(color, 1.0) * covered * alpha;
}
