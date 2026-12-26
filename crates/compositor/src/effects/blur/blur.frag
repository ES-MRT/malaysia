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
    float along = dot(position, direction);
    float limit = dot(valid, direction);
    float reach = ceil(3.0 * sigma);
    float spread = -0.5 / (sigma * sigma);
    vec3 sum = texture2D(tex, position * texel).rgb;
    float total = 1.0;
    for (int pair = 0; pair < 16; pair++) {
        float near = float(2 * pair + 1);
        if (near > reach) {
            break;
        }
        float far = near + 1.0;
        float near_weight = exp(near * near * spread);
        float far_weight = far <= reach ? exp(far * far * spread) : 0.0;
        float weight = near_weight + far_weight;
        vec2 step = (near + far_weight / weight) * direction;
        if (along + far < limit) {
            sum += weight * texture2D(tex, (position + step) * texel).rgb;
            total += weight;
        } else if (along + near < limit) {
            sum += near_weight * texture2D(tex, (position + near * direction) * texel).rgb;
            total += near_weight;
        }
        if (along - far > 0.0) {
            sum += weight * texture2D(tex, (position - step) * texel).rgb;
            total += weight;
        } else if (along - near > 0.0) {
            sum += near_weight * texture2D(tex, (position - near * direction) * texel).rgb;
            total += near_weight;
        }
    }
    gl_FragColor = vec4(sum / total, 1.0);
}
