#version 100

//_DEFINES_

#if defined(EXTERNAL)
#extension GL_OES_EGL_image_external : require
#endif

precision highp float;
#if defined(EXTERNAL)
uniform samplerExternalOES tex;
#else
uniform sampler2D tex;
#endif

uniform float alpha;
varying vec2 v_coords;

uniform vec2 area;
uniform vec2 centre;
uniform vec2 half_size;
uniform vec2 turn;
uniform float distance;
uniform vec4 frame;
uniform vec2 texels;
uniform float radius;
uniform vec4 base;
uniform vec4 shade;
uniform vec3 shadow;

const float MOST_TAPS = 4.0;

float outside(vec2 point, float corner) {
    vec2 past = abs(point) - half_size + corner;
    return length(max(past, 0.0)) + min(max(past.x, past.y), 0.0) - corner;
}

float erf(float x) {
    float a = abs(x);
    float v = 1.0 + (0.278393 + (0.230389 + 0.078108 * (a * a)) * a) * a;
    v *= v;
    return sign(x) * (1.0 - 1.0 / (v * v));
}

vec4 sampled(vec2 point, float nearness) {
    vec2 step_uv = frame.zw / (2.0 * half_size * nearness);
    vec2 covered = step_uv * texels;
    float taps = clamp(ceil(max(covered.x, covered.y) / 1.5), 1.0, MOST_TAPS);
    vec2 uv = frame.xy + (point / (2.0 * half_size) + 0.5) * frame.zw;
    vec4 sum = vec4(0.0);
    for (float row = 0.0; row < MOST_TAPS; row += 1.0) {
        for (float column = 0.0; column < MOST_TAPS; column += 1.0) {
            if (row < taps && column < taps) {
                vec2 offset = (vec2(column, row) + 0.5) / taps - 0.5;
                sum += texture2D(tex, clamp(uv + offset * step_uv, 0.0, 1.0));
            }
        }
    }
    return sum / (taps * taps);
}

void main() {
    vec2 seen = v_coords * area - centre;
    vec2 point = vec2(seen.x * distance / (distance * turn.x - seen.x * turn.y), 0.0);
    float nearness = distance / (distance + point.x * turn.y);
    point.y = seen.y / nearness;

    float inside = clamp(0.5 - outside(point, radius) * nearness, 0.0, 1.0);
    vec4 drawn = sampled(point, nearness);
    drawn += base * (1.0 - drawn.a);
    float far = clamp(0.5 + 0.5 * sign(turn.y) * point.x / half_size.x, 0.0, 1.0);
    drawn.rgb = mix(drawn.rgb, shade.rgb * drawn.a, shade.a * far);
    drawn *= inside;

    float below = outside(point - vec2(0.0, shadow.y), radius);
    float darkness = shadow.z * (0.5 - 0.5 * erf(below * sqrt(0.5) / shadow.x));
    gl_FragColor = (drawn + vec4(0.0, 0.0, 0.0, darkness * (1.0 - inside))) * alpha;
}
