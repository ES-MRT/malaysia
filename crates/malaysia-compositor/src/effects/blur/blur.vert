#version 100

attribute vec2 vert;
varying vec2 v_coords;

uniform vec2 texel;
uniform vec2 valid;

void main() {
    v_coords = vert * valid * texel;
    gl_Position = vec4(2.0 * vert - 1.0, 0.0, 1.0);
}
