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

uniform vec2 texel;
uniform float smoothed;
uniform float sharpness;

vec4 between_texels(vec2 at) {
    vec2 position = at / texel;
    vec2 centre = floor(position - 0.5) + 0.5;
    vec2 f = position - centre;
    vec2 before = f * (-0.5 + f * (1.0 - 0.5 * f));
    vec2 first = 1.0 + f * f * (-2.5 + 1.5 * f);
    vec2 second = f * (0.5 + f * (2.0 - 1.5 * f));
    vec2 after = f * f * (-0.5 + 0.5 * f);
    vec2 middle = first + second;
    vec2 inner = (centre + second / middle) * texel;
    vec2 low = (centre - 1.0) * texel;
    vec2 high = (centre + 2.0) * texel;
    vec4 sum = texture2D(tex, inner) * middle.x * middle.y
        + texture2D(tex, vec2(low.x, inner.y)) * before.x * middle.y
        + texture2D(tex, vec2(high.x, inner.y)) * after.x * middle.y
        + texture2D(tex, vec2(inner.x, low.y)) * middle.x * before.y
        + texture2D(tex, vec2(inner.x, high.y)) * middle.x * after.y;
    float weight = middle.x * middle.y
        + (before.x + after.x) * middle.y
        + (before.y + after.y) * middle.x;
    return sum / weight;
}

void main() {
    vec4 color = smoothed > 0.5 ? between_texels(v_coords) : texture2D(tex, v_coords);
    vec3 up = texture2D(tex, v_coords - vec2(0.0, texel.y)).rgb;
    vec3 down = texture2D(tex, v_coords + vec2(0.0, texel.y)).rgb;
    vec3 left = texture2D(tex, v_coords - vec2(texel.x, 0.0)).rgb;
    vec3 right = texture2D(tex, v_coords + vec2(texel.x, 0.0)).rgb;
    vec3 darkest = min(color.rgb, min(min(up, down), min(left, right)));
    vec3 lightest = max(color.rgb, max(max(up, down), max(left, right)));
    vec3 room = min(darkest, 1.0 - lightest) / max(lightest, 0.001);
    vec3 pull = sqrt(clamp(room, 0.0, 1.0)) * sharpness;
    color.rgb = clamp(
        (color.rgb - pull * (up + down + left + right)) / (1.0 - 4.0 * pull),
        darkest,
        lightest
    );

#if defined(NO_ALPHA)
    color.a = 1.0;
#endif
    gl_FragColor = color * alpha;
}
