precision highp float;

varying vec2 v_coords;
uniform vec2 size;
uniform float alpha;
uniform vec4 fill_0;
uniform vec4 fill_1;
uniform vec4 fill_2;
uniform vec4 fill_3;
uniform vec4 ring_0;
uniform vec4 ring_1;
uniform vec4 ring_2;
uniform vec4 glow_0;
uniform vec4 glow_1;
uniform vec3 glow_shape;
uniform vec4 halo;
uniform float halo_blur;
uniform float halo_drop;
uniform vec4 backdrop;
uniform vec3 metrics;
uniform vec2 press;
uniform vec4 glyph;
uniform vec4 glyph_darker;
uniform vec2 glyph_stroke;
uniform vec4 glyph_starts;
uniform vec4 glyph_middles;
uniform vec4 glyph_ends;

float erf(float x) {
    float a = abs(x);
    float v = 1.0 + (0.278393 + (0.230389 + 0.078108 * (a * a)) * a) * a;
    v *= v;
    return sign(x) - sign(x) / (v * v);
}

vec4 over(vec4 color, float share, vec4 below) {
    float opacity = color.a * share;
    return vec4(color.rgb * opacity, opacity) + below * (1.0 - opacity);
}

float side_distance(vec2 point, vec2 start, vec2 end) {
    vec2 side = end - start;
    vec2 offset = point - start;
    return length(offset - side * clamp(dot(offset, side) / max(dot(side, side), 0.0001), 0.0, 1.0));
}

float turn(vec2 point, vec2 start, vec2 end) {
    vec2 side = end - start;
    vec2 offset = point - start;
    return side.x * offset.y - side.y * offset.x;
}

float triangle_distance(vec2 point, vec2 a, vec2 b, vec2 c) {
    float outline = min(min(side_distance(point, a, b), side_distance(point, b, c)), side_distance(point, c, a));
    vec3 turns = vec3(turn(point, a, b), turn(point, b, c), turn(point, c, a));
    bool inside = all(greaterThan(turns, vec3(0.0))) || all(lessThan(turns, vec3(0.0)));
    return inside ? -outline : outline;
}

float bar_distance(vec2 point, vec2 start, vec2 end) {
    float reach = length(end - start);
    float along = dot(point - start, end - start) / reach;
    return max(abs(turn(point, start, end)) / reach, glyph_stroke.x + max(-along, along - reach));
}

vec4 premultiplied(vec4 color) {
    return vec4(color.rgb * color.a, color.a);
}

vec4 plus_darker(vec4 color, float share, vec4 below) {
    float opacity = color.a * share;
    float both = opacity * below.a;
    return vec4(max(color.rgb * opacity + below.rgb - both, vec3(0.0)), opacity + below.a - both);
}

vec4 resting(vec2 point, float point_size) {
    float diameter = metrics.x;
    float radius = diameter * 0.5;
    float depth = radius - length(point);
    float disc = clamp(depth * point_size + 0.5, 0.0, 1.0);
    float ring = 1.0 - clamp((depth - metrics.z) * point_size + 0.5, 0.0, 1.0);
    float height = clamp(point.y / diameter + 0.5, 0.0, 1.0);
    vec3 fill_steps = clamp(height * 3.0 - vec3(0.0, 1.0, 2.0), 0.0, 1.0);
    vec2 ring_steps = clamp(height * 2.0 - vec2(0.0, 1.0), 0.0, 1.0);
    vec4 fill = mix(mix(mix(fill_0, fill_1, fill_steps.x), fill_2, fill_steps.y), fill_3, fill_steps.z);
    vec4 ring_color = mix(mix(ring_0, ring_1, ring_steps.x), ring_2, ring_steps.y);
    float spread = length(point - vec2(0.0, glow_shape.x - radius)) / glow_shape.y;
    vec4 glow = mix(glow_0, glow_1, clamp(spread / glow_shape.z, 0.0, 1.0));
    glow.a *= 1.0 - clamp((spread - glow_shape.z) / (1.0 - glow_shape.z), 0.0, 1.0);

    vec2 glyph_point = point + radius;
    float glyph_distance = glyph_stroke.y > 0.0
        ? bar_distance(glyph_point, glyph_starts.xy, glyph_ends.xy)
        : min(
            triangle_distance(glyph_point, glyph_starts.xy, glyph_middles.xy, glyph_ends.xy),
            triangle_distance(glyph_point, glyph_starts.zw, glyph_middles.zw, glyph_ends.zw)
        );
    float inked = clamp((glyph_stroke.x - glyph_distance) * point_size + 0.5, 0.0, 1.0);

    vec4 body = min(premultiplied(fill) + premultiplied(glow), vec4(1.0));
    body = over(ring_color, ring, body);
    body = glyph_darker.a > 0.0 ? plus_darker(glyph_darker, inked, body) : over(glyph, inked, body);

    float lowered = radius - length(point - vec2(0.0, halo_drop)) - halo_blur * halo_blur / diameter;
    float shade = 0.5 + 0.5 * erf(lowered * sqrt(0.5) / halo_blur);
    return body * disc + over(halo, shade, vec4(0.0)) * (1.0 - disc);
}

void main() {
    float side = metrics.x + 2.0 * metrics.y;
    float point_size = size.x / side;
    vec2 pixel = floor(v_coords * size);
    vec2 point = ((pixel + 0.5) / size - 0.5) * side;
    vec4 light;
    if (press.x == 1.0 || point_size >= 2.0) {
        light = resting(point / press.x, point_size * press.x);
    } else {
        vec2 texel = (pixel + 0.5 - size * 0.5) / press.x + size * 0.5 - 0.5;
        vec2 first = (floor(texel) + 0.5 - size * 0.5) / point_size;
        vec2 share = fract(texel);
        float texel_size = 1.0 / point_size;
        light = mix(
            mix(resting(first, point_size), resting(first + vec2(texel_size, 0.0), point_size), share.x),
            mix(resting(first + vec2(0.0, texel_size), point_size), resting(first + vec2(texel_size), point_size), share.x),
            share.y
        );
    }
    float grown = press.y > 0.0 ? clamp((metrics.x * 0.5 * press.x - length(point)) * point_size + 0.5, 0.0, 1.0) : 0.0;
    vec4 dodged = light + premultiplied(backdrop) * (1.0 - light.a);
    dodged.rgb = min(dodged.rgb / (1.0 - press.y), vec3(dodged.a));
    gl_FragColor = mix(light, dodged, grown) * alpha;
}
