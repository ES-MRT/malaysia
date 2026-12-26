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
uniform float mouth;
uniform float turn;
uniform float flip;

float depth() {
    return mix(area.y, area.x, turn);
}

vec2 to_lane(vec2 point) {
    vec2 turned = mix(point, point.yx, turn);
    return vec2(turned.x, mix(turned.y, depth() - turned.y, flip));
}

vec4 to_lane(vec4 rect) {
    vec4 turned = mix(rect, rect.yxwz, turn);
    return vec4(turned.x, mix(turned.y, depth() - turned.y - turned.w, flip), turned.zw);
}

vec2 to_upright(vec2 uv) {
    vec2 unflipped = vec2(uv.x, mix(uv.y, 1.0 - uv.y, flip));
    return mix(unflipped, unflipped.yx, turn);
}

void main() {
    vec2 position = to_lane(v_coords * area);
    vec4 from = to_lane(window);
    vec4 to = to_lane(slot);
    float drop = max(to.y - from.y, 1.0);
    float curve = smoothstep(0.0, 1.0, clamp((position.y - from.y) / drop, 0.0, 1.0));
    float bend = mix(curve, 1.0, funnel) * pinch;
    float neck = mix(mouth, 1.0, step(to.y, position.y));
    float left = mix(from.x, to.x + to.z * (1.0 - neck) * 0.5, bend);
    float width = mix(from.z, to.z * neck, bend);
    float top = mix(from.y, to.y, slide);
    float bottom = mix(from.y + from.w, to.y + to.w, pinch);
    vec2 uv = vec2((position.x - left) / width, (position.y - top) / (bottom - top));
    float inside = step(0.0, uv.x) * step(uv.x, 1.0) * step(0.0, uv.y) * step(uv.y, 1.0);
    gl_FragColor = texture2D(tex, to_upright(clamp(uv, 0.0, 1.0))) * alpha * inside;
}
