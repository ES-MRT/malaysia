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

uniform vec4 frame_from_texture;
uniform vec2 frame_size;
uniform float radius;

uniform vec3 decoding;

vec3 to_linear(vec3 encoded);
vec3 to_encoded(vec3 linear);
vec3 pq_to_linear(vec3 encoded);
vec3 bt2020_to_srgb(vec3 linear);

float coverage(vec2 edge, float corner_radius);

void main() {
    vec4 color = texture2D(tex, v_coords);

    if (decoding.z > 0.0 && color.a > 0.0) {
        vec3 linear = color.rgb / color.a;
        linear = decoding.x > 0.0 ? pq_to_linear(linear) : to_linear(linear);
        linear = decoding.y > 0.0 ? bt2020_to_srgb(linear) : linear;
        color.rgb = to_encoded(linear * decoding.z) * color.a;
    }

#if defined(NO_ALPHA)
    color = vec4(color.rgb, 1.0) * alpha;
#else
    color = color * alpha;
#endif

    vec2 position = floor(v_coords * frame_from_texture.xy + frame_from_texture.zw) + 0.5;
    gl_FragColor = color * coverage(min(position, frame_size - position), radius);
}
