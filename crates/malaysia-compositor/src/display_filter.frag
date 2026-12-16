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

void main() {
    vec4 color = texture2D(tex, v_coords);
    vec3 rgb = color.a > 0.0 ? color.rgb / color.a : vec3(0.0);
    rgb = clamp(vec3(dot(red, rgb), dot(green, rgb), dot(blue, rgb)), 0.0, 1.0);
    rgb = mix(rgb, vec3(1.0) - rgb, inverted);
    rgb = clamp((rgb - 0.5) * contrast + 0.5, 0.0, 1.0);
    gl_FragColor = vec4(rgb * color.a, color.a) * alpha;
}
