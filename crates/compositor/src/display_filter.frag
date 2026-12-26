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

uniform vec3 red;
uniform vec3 green;
uniform vec3 blue;
uniform float inverted;
uniform float contrast;
uniform float profiled;
uniform vec3 profile_red;
uniform vec3 profile_green;
uniform vec3 profile_blue;
uniform sampler2D ramp;
uniform float ramp_steps;

vec3 to_linear(vec3 encoded) {
    return mix(encoded / 12.92, pow((encoded + 0.055) / 1.055, vec3(2.4)), step(0.04045, encoded));
}

vec3 to_encoded(vec3 linear) {
    return mix(linear * 12.92, 1.055 * pow(linear, vec3(1.0 / 2.4)) - 0.055, step(0.0031308, linear));
}

float ramped(float value) {
    return (value * (ramp_steps - 1.0) + 0.5) / ramp_steps;
}

vec3 to_display(vec3 rgb) {
    vec3 linear = to_linear(rgb);
    linear = vec3(dot(profile_red, linear), dot(profile_green, linear), dot(profile_blue, linear));
    vec3 encoded = to_encoded(clamp(linear, 0.0, 1.0));
    return vec3(
        texture2D(ramp, vec2(ramped(encoded.r), 0.5)).r,
        texture2D(ramp, vec2(ramped(encoded.g), 0.5)).g,
        texture2D(ramp, vec2(ramped(encoded.b), 0.5)).b);
}

void main() {
    vec4 color = texture2D(tex, v_coords);
    vec3 rgb = to_linear(color.a > 0.0 ? color.rgb / color.a : vec3(0.0));
    rgb = to_encoded(clamp(vec3(dot(red, rgb), dot(green, rgb), dot(blue, rgb)), 0.0, 1.0));
    rgb = mix(rgb, vec3(1.0) - rgb, inverted);
    rgb = clamp((rgb - 0.5) * contrast + 0.5, 0.0, 1.0);
    if (profiled > 0.5) {
        rgb = to_display(rgb);
    }
    gl_FragColor = vec4(rgb * color.a, color.a) * alpha;
}
