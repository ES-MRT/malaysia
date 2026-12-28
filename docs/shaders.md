# Write a shader

A shader is a short program that draws with the graphics card. Yours is drawn
over any wallpaper, on every display, and knows where the windows, the Dock and
the pointer are. You need a text editor and nothing else.

1. [Write it](#write-your-first-one): one `.frag` file with a `mainImage`.
2. [Add it](#add-a-shader) in Settings › Wallpaper.
3. [Give it a menu](#make-its-options-menu), so whoever uses it changes it
   without opening the file.

## Use it

### Add a shader

1. Open Settings › Wallpaper and press Effects….
2. Click Add Shader… and choose a `.frag` file. It is copied into
   `~/.local/share/malaysia/shaders`.
3. Click its tile. None takes it away, and a right-click offers Move to Trash.

A file you leave in that folder shows there too, under its file name. Add
only shaders from people you trust.

### Write your first one

1. Make a new text file called `glow.frag`.
2. Copy the program below into it and save it.
3. Add it with Add Shader… and click its tile. The windows glow.

```glsl
void mainImage(out vec4 color, in vec2 at) {
    float glow = 0.0;
    for (int i = 0; i < int(iWindowCount); i++) {
        vec4 window = iWindows[i];
        vec2 middle = window.xy + window.zw / 2.0;
        vec2 outside = max(abs(at - middle) - window.zw / 2.0, 0.0);
        glow = max(glow, exp(-length(outside) / (24.0 * iScale)));
    }
    color = vec4(0.45, 0.7, 1.0, glow * (0.6 + 0.4 * sin(iTime)));
}
```

The graphics card runs `mainImage` once for each pixel of the display, on every
frame. Each run answers one question: what color goes here?

| Part | What it means |
|---|---|
| `in vec2 at` | The pixel being drawn, counted from the bottom left corner. Every position below counts the same way. |
| `out vec4 color` | Your answer: red, green, blue and alpha, each from 0 to 1. Alpha is how much it covers. At 0 the wallpaper stays as it is. Malaysia lowers it while the shader [comes and goes](wallpaper.md#add-an-effect). |
| `float`, `vec2`, `vec4` | One number, two numbers, four numbers. `window.xy` is the first two of `window`. |
| The `for` loop | Looks at each window. `outside` is how far the pixel is from it. |
| `exp(-length(outside) / …)` | 1 at the window's edge, and less the farther you go. |
| `sin(iTime)` | Goes up and down with time, so the glow breathes. |

### Change it

1. Edit the copy in `~/.local/share/malaysia/shaders`, not your first file.
2. Try another color in the last line, or a larger number than `24.0`.
3. In Settings, choose None and then the shader again. A file you edit is not
   read again by itself.

If the tile stays grey and nothing is drawn, the program has an error. The log
of `malaysia-wallpaper` says why.

### Use what is on the screen

| Input | What it holds |
| --- | --- |
| `vec3 iResolution` | The display's width and height in pixels, then 1. |
| `float iTime`, `float iTimeDelta` | Seconds since the shader was chosen and since the last frame, at most 0.05. Both stop while the wallpaper is paused. |
| `float iFrame` | Frames drawn, from 0. |
| `float iScale` | Pixels in one point: multiply sizes by it so they look the same on every display. |
| `vec4 iMouse` | Where the pointer is, then its speed in pixels a second. |
| `float iWindowCount` | How many windows the Desktop shows, at most 32; 0 in Mission Control and while locked. While Desktops slide, those of the one arriving. |
| `vec4 iWindows[32]` | Each window's left, bottom, width and height, the front one first. |
| `vec4 iWindowSpeeds[32]` | How fast the same window moves, across and up, in `xy`. |
| `vec4 iDate` | Year, month from 0, day, and seconds since midnight. |
| `vec4 iDock` | The Dock's left, bottom, width and height; a width of 0 when it is not there. |
| `vec4 wallpaper(vec2 at)` | The wallpaper's color at a place, to bend it as water or glass does. |
| `vec4 memory(vec2 at)` | What `mainMemory` left there in the last frame. |

### Remember the last frame

Things that pile up, spread, bounce or leave a trail need to remember. A shader
that also has `mainMemory` gets four numbers for each pixel, kept between
frames. They are 0 at first and may go past 0 and 1. It runs before `mainImage`,
which reads its result with `memory`.

This one makes rain that splashes on the windows and the Dock, and wets what it
hits:

```glsl
float chance(float seed) {
    return fract(sin(seed * 91.3458) * 47453.5453);
}

float above(vec4 area, vec2 at) {
    vec2 place = at - vec2(area.x, area.y + area.w);
    bool over = place.x > 0.0 && place.x < area.z && place.y > 0.0;
    return over ? place.y / iScale : 1e6;
}

void mainMemory(out vec4 kept, in vec2 at) {
    float nearest = above(iDock, at);
    for (int i = 0; i < int(iWindowCount); i++) {
        nearest = min(nearest, above(iWindows[i], at));
    }
    float hit = chance(floor(at.x / iScale / 3.0) + floor(iTime * 15.0) * 57.0);
    float splash = step(0.93, hit) * smoothstep(9.0, 0.0, nearest);
    float wet = memory(at + vec2(0.0, 1.0)).x * exp(-6.0 * iTimeDelta);
    kept = vec4(max(splash, wet), 0.0, 0.0, 0.0);
}

void mainImage(out vec4 color, in vec2 at) {
    vec2 point = at / iScale;
    float column = floor(point.x / 5.0);
    float speed = 1.4 + chance(column);
    float fall = fract(point.y / 420.0 + iTime * speed + chance(column + 7.0));
    float streak = smoothstep(0.08, 0.0, fall) * step(0.6, chance(column + 3.0));
    color = vec4(0.82, 0.9, 1.0, max(streak * 0.35, memory(at).x * 0.8));
}
```

Here `mainMemory` keeps how wet each pixel is. A new drop sets it, the water
moves down by one pixel each frame, and `exp(-6.0 * iTimeDelta)` dries it at the
same speed on a fast and on a slow display.

### Make its options menu

Snow, rain and the black hole have a sheet of options, and yours can too. You write no
window: you mark constants of the program, and Settings draws a control for each
one.

1. Put each value you want to offer in a constant at the top of the file.
2. End its line with `// option:` and the title to show.
3. Add the file, or choose None and then its tile if it was there already.
4. Press Effects… again and click Options…. It is dimmed for a shader that has
   none.

This is `glow.frag` again, now with a menu:

```glsl
// options: Light
const vec3 TINT = vec3(0.45, 0.7, 1.0); // option: Color
const float REACH = 24.0;               // option: Reach | 4 to 120
const bool FRONT = false;               // option: Only the front window
// options: Motion
const int MOTION = 1;                   // option: Motion | Still | Breathe | Flicker
const float PACE = 1.0;                 // option: Speed | 0.2 to 4 | if MOTION = 1 2

void mainImage(out vec4 color, in vec2 at) {
    float glow = 0.0;
    int count = FRONT ? min(int(iWindowCount), 1) : int(iWindowCount);
    for (int i = 0; i < count; i++) {
        vec4 window = iWindows[i];
        vec2 middle = window.xy + window.zw / 2.0;
        vec2 outside = max(abs(at - middle) - window.zw / 2.0, 0.0);
        glow = max(glow, exp(-length(outside) / (REACH * iScale)));
    }
    float light = 1.0;
    if (MOTION == 1) {
        light = 0.6 + 0.4 * sin(iTime * PACE);
    }
    if (MOTION == 2) {
        light = 0.7 + 0.3 * fract(sin(floor(iTime * PACE * 8.0)) * 43758.5);
    }
    color = vec4(TINT, glow * light);
}
```

The type of the constant chooses the control:

| Line | Control |
|---|---|
| `const bool NAME = true; // option: Title` | A switch. |
| `const float NAME = 0.5; // option: Title` | A slider from 0 to 1. |
| `const float NAME = 24.0; // option: Title \| 4 to 120` | A slider over that range. |
| `const int NAME = 0; // option: Title \| First \| Second` | A menu. The value is the place of the name chosen, and the first is 0. |
| `const vec3 NAME = vec3(1.0, 0.5, 0.0); // option: Title` | A color: red, green and blue, each from 0 to 1. |

The value you write is the default. Two more marks put the menu in order:

- `// options: Title` on a line of its own starts a group with that title.
- `| if NAME` at the end shows an option only while that switch is on, and
  `| if NAME = 1 2` only while that menu is on one of those places. Write
  several to need them all. It can name only options above it, and one that is
  not shown counts as off. What is hidden keeps its value and your program still
  reads it.

What to know while you write it:

- A slider or a color is seen at once. A switch or a menu builds the shader
  again, without the parts it does not use, and it goes on where it was.
- The number of a slider and a color can change while the shader runs, so
  another `const` or the size of an array cannot be made from them.
- A line Settings cannot read stays a plain constant and gets no control. Check
  the `;`, the type, and that the default is written as a plain number.
- 32 options are read at most, and the titles show as you wrote them, in one
  language.
- The desktop itself is the preview. The tile keeps showing the defaults.

What the person chooses is kept by file name in
[`shader-options`](configuration.md), so your file does not change, and a copy
with another name has its own.

### Add the sun

[`Sun.frag`](shaders/Sun.frag) is a finished shader to add and to read. A sun
crosses the desktop by day and a moon by night, in the phase of the date. The
windows and the Dock cast shadows away from them and rays pass between the
windows. The light is lilac, pink and gold at sunrise, and orange, red and
purple at sunset. At night the wallpaper darkens and the windows glow like
lamps.

| Group of its menu | What it changes |
|---|---|
| Sun | Whether the sun shows, a realistic or a plain look, the color of its light, its size, edge and glow. |
| Moon | Whether it rises, its look, phase, size and edge. |
| Path | The clock's time, a quick day or a fixed hour; when and on which side the sun rises and sets; how high and how wide it goes. |
| Light and shadow | How strong the light, the shadows, the rays, the night and the lamps are. |

It follows the clock, so the desktop is darker at night. With Darkness of the
night at 0 the wallpaper stays as it is.

### Bring one from Shadertoy

[Shadertoy](https://www.shadertoy.com/) uses the same `mainImage`, `iTime` and
`iResolution`, so a small one often works as it is. One that reads `iChannel`
textures or sound does not. A shader that sets alpha to 1 hides the wallpaper.
Check its license before you share it.

### A shader as the wallpaper

A `.frag` file added with Add Photo… instead is drawn alone, as the wallpaper
itself. It gets only `iResolution` and `iTime`.

## How it is built

```mermaid
flowchart LR
  file["Your .frag file"] --> custom["shaders crate"] --> naga["wgpu checks it"] --> gpu["Vulkan"] --> surface["Background surface"]
  comp["malaysia-compositor"] -->|"limitless_backdrop_v1:<br/>windows, Dock, pointer"| wall["malaysia-wallpaper"] --> custom
  picture["The wallpaper"] --> gpu
  gpu -->|"memory of the last frame"| gpu
  surface --> comp
```

### From your file to the screen

`crates/shaders/src/custom.rs` puts `custom.glsl` before your program and a
small `main` after it. That first part is Vulkan GLSL 4.50 and declares every
input of the table. This way a file holds only your idea, and Shadertoy's shape
stays the same.

wgpu compiles and checks the result before it runs. A program with an error is
left out and the wallpaper goes on without it.

### Memory

`mainMemory` draws into a texture of four 16-bit numbers for each pixel. There
are two: one holds the last frame while the other is written, and then they
change places. A shader cannot read and write the same texture at once.

### Windows and pointer

The compositor sends them to `malaysia-wallpaper` alone; see
[Sharing windows, Dock and pointer](wallpaper.md#sharing-windows-dock-and-pointer).
A shader runs inside that program and can only draw, so it has no way to send
them anywhere. How often it is drawn is in
[Frame rate and memory](wallpaper.md#frame-rate-and-memory).

### The crate

| File in `crates/shaders/src` | What it holds |
|---|---|
| `overlay.rs` | Which effect is over the wallpaper, and the windows, the Dock and the pointer it reads. |
| `custom.rs`, `custom.glsl` | Your shaders. A test compiles the programs of this page and `Sun.frag`. |
| `options.rs` | The options a shader declares, and the values chosen for them. |
| `glsl.rs` | A `.frag` file as the wallpaper. |
| `ink.rs`, `ink.wgsl` | Fluid Ink. |
| `solar/` | The Solar System: its planets, camera, events and displays, and the shader that draws them. |
| `snow.rs`, `weather.rs`, `piles.rs`, `painter.rs`, `snow.wgsl` | Snow: the flakes, the spells, the piles and how they are drawn. |
| `rain.rs`, `glass.rs`, `rain.wgsl` | Rain: the drops and the water that gathers, and how the glass is drawn. |
| `black_hole/` | The black hole: its birth, paths and displays, and the shader that draws it. |
| `draw.rs` | What they share to talk to the graphics card. |

It is a crate of its own because Settings uses it too, for the live previews of
the snow, the rain, the black hole and the Solar System.

## Limits

- The windows are drawn over the shader, so what falls on one is seen on the
  wallpaper just above its edge.
- A shader runs for every pixel of every frame. Keep loops short, since a heavy
  one slows the whole desktop.
- Textures other than the wallpaper, sound and Shadertoy's `iChannel` inputs are
  not there.
- The cost on a real GPU is not measured; see the
  [roadmap](../ROADMAP.md#layer-shell-wallpaper-and-private-globals).
