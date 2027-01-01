#version 100

precision highp float;
uniform sampler2D tex;
varying vec2 v_coords;

uniform vec2 texel;
uniform vec2 valid;
uniform vec2 direction;
uniform float sigma;

void main() {
    vec2 position = floor(v_coords / texel) + 0.5;
    float reach = ceil(3.0 * sigma);
    float spread = -0.5 / (sigma * sigma);
    vec4 sum = vec4(0.0);
    float total = 0.0;
    for (int offset = -32; offset <= 32; offset++) {
        float away = float(offset);
        vec2 at = position + away * direction;
        if (abs(away) > reach || any(lessThan(at, vec2(0.0))) || any(greaterThan(at, valid))) {
            continue;
        }
        vec4 captured = texture2D(tex, at * texel);
        float weight = exp(away * away * spread);
        sum += weight * captured.a * vec4(captured.rgb, 1.0);
        total += weight;
    }
    gl_FragColor = vec4(sum.rgb / max(sum.a, 0.0001), sum.a / total);
}
