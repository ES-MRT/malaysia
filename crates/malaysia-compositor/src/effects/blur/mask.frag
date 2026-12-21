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

varying vec2 v_coords;

uniform float gain;

void main() {
    gl_FragColor = vec4(vec3(min(texture2D(tex, v_coords).a * gain, 1.0)), 1.0);
}
