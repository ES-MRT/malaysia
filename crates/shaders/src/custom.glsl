#version 450
layout(set = 0, binding = 0) uniform Frame {
    vec3 iResolution;
    float iTime;
    vec4 iMouse;
    float iTimeDelta;
    float iScale;
    float iFrame;
    float iWindowCount;
    vec4 iDock;
    vec4 iDate;
    vec4 iWindows[32];
    vec4 iWindowSpeeds[32];
    vec4 malaysia_options[32];
    float malaysia_presence;
};
layout(set = 0, binding = 1) uniform sampler malaysia_sampler;
layout(set = 0, binding = 2) uniform texture2D malaysia_wallpaper;
layout(set = 0, binding = 3) uniform texture2D malaysia_memory;
layout(location = 0) out vec4 malaysia_color;
vec4 wallpaper(vec2 at) {
    vec2 uv = vec2(at.x, iResolution.y - at.y) / iResolution.xy;
    return textureLod(sampler2D(malaysia_wallpaper, malaysia_sampler), uv, 0.0);
}
vec4 memory(vec2 at) {
    vec2 uv = vec2(at.x, iResolution.y - at.y) / iResolution.xy;
    return textureLod(sampler2D(malaysia_memory, malaysia_sampler), uv, 0.0);
}
