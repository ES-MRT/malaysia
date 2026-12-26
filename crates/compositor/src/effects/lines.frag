precision highp float;

varying vec2 v_coords;
uniform vec2 size;
uniform float width;
uniform float radius;
uniform vec4 outline;
uniform vec4 inner_line;
uniform vec4 side_outline;
uniform vec4 rim;
uniform float rim_last;
uniform float alpha;

float coverage(vec2 edge, float corner_radius);
float shape_distance(vec2 position, vec2 size, float corner_radius);
bool turned();
vec2 unturned_size(vec2 size);
vec2 unturned(vec2 position, vec2 centre);
bool arrowed();

float rim_share(float depth) {
    float row = floor(depth / width);
    return dot(rim, vec4(equal(vec4(row), vec4(0.0, 1.0, 2.0, 3.0)))) + rim_last * float(row == 4.0);
}

void main() {
    vec2 frame = unturned_size(size);
    vec2 position = !turned() ? floor(v_coords * size) + 0.5 : unturned(v_coords * size, 0.5 * size);
    vec2 edge = min(position, frame - position);
    float outer_shape;
    float frame_shape;
    float inner_shape;
    float depth;
    if (arrowed()) {
        float frame_distance = shape_distance(position - width, frame - 2.0 * width, radius);
        outer_shape = clamp(frame_distance + width + 0.5, 0.0, 1.0);
        frame_shape = clamp(frame_distance + 0.5, 0.0, 1.0);
        inner_shape = clamp(frame_distance - width + 0.5, 0.0, 1.0);
        depth = frame_distance;
    } else {
        outer_shape = coverage(edge, radius + width);
        frame_shape = coverage(edge - width, radius);
        inner_shape = coverage(edge - 2.0 * width, radius - width);
        depth = edge.y - width;
    }
    vec4 ring = edge.x < edge.y ? side_outline : outline;
    gl_FragColor = (ring * (outer_shape - frame_shape) + inner_line * (frame_shape - inner_shape)
        + vec4(vec3(rim_share(depth) * frame_shape), 0.0)) * alpha;
}
