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

uniform float tallest;
uniform vec3 white;
uniform vec3 shade;

void main() {
    vec2 cell = texture2D(tex, vec2(v_coords.x, 0.5)).rg;
    float below = tallest * (cell.r * 255.0 / 256.0 - 1.0 + v_coords.y);
    float lit = mix(0.45, 1.0, smoothstep(0.0, 2.0, below)) * (1.0 - 0.35 * smoothstep(3.0, 26.0, below));
    float solid = clamp(below + 0.5, 0.0, 1.0) * cell.g * alpha;
    gl_FragColor = vec4(mix(shade, white, lit) * solid, solid);
}
