#version 100

precision highp float;
uniform sampler2D tex;
varying vec2 v_coords;

uniform vec2 texel;
uniform vec2 valid;
uniform float saturation;
uniform vec4 veil;
uniform float cap;
uniform float floor_level;
uniform vec2 frame_origin;
uniform vec2 frame_across;
uniform vec2 frame_down;
uniform vec2 frame_size;
uniform float radius;
uniform vec4 edge;
uniform vec4 fade;
uniform vec2 fade_span;
uniform vec4 channel_mix;
uniform vec3 rim;
uniform vec2 rim_rows;
uniform vec4 outline;
uniform vec4 mark;
uniform float mark_lift;
uniform float feather;
uniform float alpha;
uniform float luma_cap;

float shape_distance(vec2 position, vec2 size, float corner_radius);
bool turned();
vec2 unturned_size(vec2 size);
vec2 unturned(vec2 position, vec2 centre);

float through(float distance) {
    return edge.x * exp(-distance / edge.y) + edge.z * exp(-distance / edge.w);
}

void main() {
    vec2 inside = clamp(v_coords, 0.5 * texel, (valid - 0.5) * texel);
    vec3 color = texture2D(tex, inside).rgb;
    vec2 position = floor(frame_origin + v_coords.x * frame_across + v_coords.y * frame_down) + 0.5;
    position = !turned() ? position : unturned(position, 0.5 * frame_size);
    vec3 weights = vec3(0.2126, 0.7152, 0.0722);
    float ramp = max(fade.x, fade.y);
    float from_foot = fade.y > 0.0 ? fade_span.y - position.y : position.y - fade_span.x;
    float hidden = ramp > 0.0 ? fade.w * clamp((from_foot - fade.z) / ramp, 0.0, 1.0) : 0.0;
    if (hidden > 0.0) {
        vec2 unit = vec2(valid.x * texel.x / frame_size.x, valid.y * texel.y / frame_size.y);
        vec3 darkest = color;
        vec3 lightest = color;
        float mean = 0.0;
        for (int i = 0; i < 14; i++) {
            float angle = float(i) * 0.5236;
            vec2 at = i < 12
                ? inside + 12.0 * rim_rows.x * vec2(cos(angle), sin(angle)) * unit
                : vec2(i == 12 ? 0.0 : valid.x, 0.5 * valid.y) * texel;
            vec3 near = texture2D(tex, clamp(at, 0.5 * texel, (valid - 0.5) * texel)).rgb;
            float level = dot(near, weights);
            darkest = level < dot(darkest, weights) ? near : darkest;
            lightest = level > dot(lightest, weights) ? near : lightest;
            mean += i < 12 ? 0.0 : level;
        }
        vec3 ground = mean / 2.0 < 0.5 ? darkest : lightest;
        color = mix(color, ground, hidden);
    }
    vec3 ground = pow(color, vec3(channel_mix.w));
    color = clamp(channel_mix.x * ground + channel_mix.y * dot(ground, weights) + channel_mix.z, 0.0, 1.0);
    float luma = dot(color, weights);
    color = luma + saturation * (color - luma);
    color = luma_cap < 0.0 ? clamp(color, 0.0, 1.0) : color;
    vec2 far_side = frame_size - position;
    float point = rim_rows.x;
    float distance = shape_distance(position, frame_size, radius);
    float up = 0.0;
    float down = 0.0;
    if (outline.a > 0.0 || any(notEqual(rim, vec3(0.0)))) {
        vec2 across = vec2(0.25, 0.0);
        vec2 below = vec2(0.0, 0.25);
        vec2 gradient = vec2(
            shape_distance(position + across, frame_size, radius) - shape_distance(position - across, frame_size, radius),
            shape_distance(position + below, frame_size, radius) - shape_distance(position - below, frame_size, radius)
        );
        float facing = gradient.y * inversesqrt(max(dot(gradient, gradient), 1e-12));
        up = max(facing, 0.0);
        down = max(-facing, 0.0);
    }
    float edge_row = clamp(point - distance + 0.5, 0.0, 1.0);
    float past_one = clamp(distance - point + 0.5, 0.0, 1.0);
    float past_two = clamp(distance - 2.0 * point + 0.5, 0.0, 1.0);
    float top_lift = rim.x * (past_one - past_two)
        + rim.z * past_two * clamp(1.0 - (distance - 2.0 * point) / rim_rows.y, 0.0, 1.0);
    float bottom_lift = rim.y * edge_row
        + rim.z * past_one * clamp(1.0 - (distance - point) / rim_rows.y, 0.0, 1.0);
    float lift = up * top_lift + down * bottom_lift;
    bool marked = all(greaterThanEqual(position, mark.xy)) && all(lessThan(position, mark.zw));
    color += lift + (marked ? mark_lift : 0.0);
    color = luma_cap < 0.0 ? clamp(color, 0.0, 1.0) : color;
    float coverage = feather > 0.0 ? clamp(distance / feather, 0.0, 1.0) : clamp(distance + 0.5, 0.0, 1.0);
    float outlined = outline.a > 0.0 ? edge_row * (1.0 - down) : 0.0;
    float thinned = through(position.x) + through(position.y) + through(far_side.x) + through(far_side.y);
    float opacity = clamp(veil.a - thinned, 0.0, veil.a);
    color = veil.rgb * (opacity / max(veil.a, 0.0001)) + color * (1.0 - opacity);
    float shown = dot(color, weights);
    color *= luma_cap >= 0.0 && shown > luma_cap ? luma_cap / shown : 1.0;
    color = max(min(color, cap), floor_level);
    float faded = ramp > 0.0 ? clamp(from_foot / ramp, 0.0, 1.0) : 1.0;
    gl_FragColor = mix(vec4(color, 1.0) * faded, outline, outlined) * coverage * alpha;
}
