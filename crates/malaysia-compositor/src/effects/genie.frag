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
uniform vec4 window;
uniform vec4 slot;
uniform float pinch;
uniform float slide;
uniform float funnel;

void main() {
    vec2 position = v_coords * area;
    float drop = max(slot.y - window.y, 1.0);
    float curve = smoothstep(0.0, 1.0, clamp((position.y - window.y) / drop, 0.0, 1.0));
    float bend = mix(curve, 1.0, funnel) * pinch;
    float left = mix(window.x, slot.x, bend);
    float width = mix(window.z, slot.z, bend);
    float top = mix(window.y, slot.y, slide);
    float bottom = mix(window.y + window.w, slot.y + slot.w, pinch);
    vec2 uv = vec2((position.x - left) / width, (position.y - top) / (bottom - top));
    float inside = step(0.0, uv.x) * step(uv.x, 1.0) * step(0.0, uv.y) * step(uv.y, 1.0);
    gl_FragColor = texture2D(tex, clamp(uv, 0.0, 1.0)) * alpha * inside;
}
