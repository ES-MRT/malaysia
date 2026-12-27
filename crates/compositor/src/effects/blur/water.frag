#version 100

precision highp float;
uniform sampler2D tex;
uniform float alpha;
varying vec2 v_coords;

uniform vec2 texel;
uniform vec2 valid;
uniform vec2 frame_origin;
uniform vec2 frame_across;
uniform vec2 frame_down;
uniform vec2 centre;
uniform vec4 look;
uniform float points;

const float REACH = 1.7;
const float EDGE = 0.4277;
const float ROUGH = 0.09;

vec2 lens(vec2 position) {
    vec2 straight = (position - centre) / look.x;
    vec2 turn = vec2(cos(look.w), sin(look.w));
    vec2 local = vec2(
        straight.x * turn.x - straight.y * turn.y,
        straight.x * turn.y + straight.y * turn.x
    );
    local.x *= 1.0 + max(0.0, look.y - 1.0) * 0.75 * clamp(-local.y, 0.0, 1.5);
    local.y /= local.y < 0.0 ? look.y : mix(1.0, look.y, 0.15);
    float angle = local == vec2(0.0) ? 0.0 : atan(local.y, local.x);
    float uneven = 0.5 * sin(2.0 * angle + look.z) + 0.35 * sin(3.0 * angle + look.z * 2.3);
    return local * (1.0 + ROUGH * uneven);
}

float weight(vec2 local) {
    float inside = max(0.0, 1.0 - dot(local, local) / (REACH * REACH));
    return inside * inside;
}

void main() {
    vec2 position = frame_origin + v_coords.x * frame_across + v_coords.y * frame_down;
    vec2 local = lens(position);
    float soft = 0.65 / look.x;
    float solid = smoothstep(EDGE - soft, EDGE + soft, weight(local));
    float above = weight(lens(position - vec2(0.0, 1.6 * points)));
    float shade = 0.2 * smoothstep(EDGE * 0.7, EDGE * 1.25, above) * (1.0 - solid);
    float away = min(1.1, length(local));
    vec2 offset = -(position - centre) * (0.3 + 0.8 * away * away);
    vec2 through = v_coords + vec2(
        dot(offset, frame_across) / dot(frame_across, frame_across),
        dot(offset, frame_down) / dot(frame_down, frame_down)
    );
    vec3 color = texture2D(tex, clamp(through, texel, (valid - 1.0) * texel)).rgb;
    float bright = dot(color, vec3(0.3, 0.59, 0.11));
    float rim = smoothstep(0.5, 1.02, away);
    color *= 1.05 - 0.45 * rim * (1.0 - smoothstep(-0.7, 0.5, local.y));
    color *= 1.0 - 0.22 * rim * bright;
    color += 0.3 * (1.0 - bright) * rim * smoothstep(-0.1, 0.95, local.y);
    vec2 glint = (local - vec2(-0.34, -0.46)) * vec2(1.0, 1.35);
    color += 0.75 * (1.0 - smoothstep(0.05, 0.19, length(glint)));
    gl_FragColor = vec4(clamp(color, 0.0, 1.0) * solid, solid + shade) * alpha;
}
