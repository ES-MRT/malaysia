
vec3 to_linear(vec3 encoded) {
    vec3 size = abs(encoded);
    return sign(encoded) * mix(size / 12.92, pow((size + 0.055) / 1.055, vec3(2.4)), step(0.04045, size));
}

vec3 to_encoded(vec3 linear) {
    vec3 size = abs(linear);
    return sign(linear) * mix(size * 12.92, 1.055 * pow(size, vec3(1.0 / 2.4)) - 0.055, step(0.0031308, size));
}

vec3 pq_to_linear(vec3 encoded) {
    vec3 root = pow(clamp(encoded, 0.0, 1.0), vec3(32.0 / 2523.0));
    return pow(max(root - 0.8359375, 0.0) / (18.8515625 - 18.6875 * root), vec3(16384.0 / 2610.0));
}

vec3 linear_to_pq(vec3 linear) {
    vec3 root = pow(clamp(linear, 0.0, 1.0), vec3(2610.0 / 16384.0));
    return pow((0.8359375 + 18.8515625 * root) / (1.0 + 18.6875 * root), vec3(2523.0 / 32.0));
}

vec3 bt2020_to_srgb(vec3 linear) {
    return vec3(
        dot(vec3(1.660491, -0.587641, -0.072850), linear),
        dot(vec3(-0.124550, 1.132900, -0.008349), linear),
        dot(vec3(-0.018151, -0.100579, 1.118730), linear));
}

vec3 srgb_to_bt2020(vec3 linear) {
    return vec3(
        dot(vec3(0.627404, 0.329283, 0.043313), linear),
        dot(vec3(0.069097, 0.919540, 0.011362), linear),
        dot(vec3(0.016391, 0.088013, 0.895595), linear));
}
