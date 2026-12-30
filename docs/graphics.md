# Graphics

See what your graphics card is doing, whether its driver and libraries are
complete, choose how much power it may use, and save the logs when something
fails. Settings › Graphics works with
AMD, Intel and NVIDIA cards, and with any other that the kernel lists.

![Settings, Graphics](images/settings-graphics.webp)

## Use it

### See what the card is doing

Open Settings › Graphics. It is read once a second while the pane is on screen,
and not at all when it is closed or hidden.

- **The chart** has the last 60 seconds and moves one step each second.
- **Usage, Temperature, Power, Fan, Memory and Frequency** are below it. Click one
  and the chart changes to it. Only those that the card gives show: an integrated
  card has no fan and no memory of its own.
- **More Data** has the hottest point, the memory's temperature, how much the card
  works on video, and its connection to the computer. A card that saves energy may
  slow its connection down until it has work.
- **Programs That Use It Most** lists up to five of your programs, from 1 %.
- **Acceleration** shows only when something is wrong: without a driver that works,
  the processor draws in place of the card, and everything is slower.

A driver that gives nothing says «This driver gives no live data.»

![Settings, Graphics, with several cards](images/settings-graphics-cards.webp)

With two cards, click one in the list to see its data below. With three or more,
the list also shows the use and temperature of each, the programs are those of all
of them, and a click opens the card's own page. A card **At rest** is turned off to
save energy, or no program of yours holds it. Its data are not read, because
reading would keep it awake.

Equal cards are numbered, (1) and (2), in the order of the computer's slots. An
external card appears in the list when you connect it and goes away when you
remove it.

### Choose the card for games

With two or more cards, **Which Card Is Used** has a **Games** menu. It counts
from the next time you open a game.

- **Automatic** leaves the games on the desktop's card when it is discrete or
  external. When it is integrated, it takes a discrete card first and an external
  one next.
- Any other choice is that card. While it is not connected, Automatic decides, and
  your choice comes back with it.

It counts for the apps that say they are games and for those that Game Mode has
seen, when you open them from Malaysia. The games of Steam, Lutris or Heroic take
the card that you gave to the launcher itself; close it and open it again after a
change.

### Check the driver and the libraries

Driver and Libraries says at a glance whether a library is missing. Click it to
see the card's state, its driver, version and kernel module, and what is installed:

![Settings, Driver and Libraries](images/settings-graphics-driver.webp)

| Library | What it is for |
|---|---|
| Vulkan | Malaysia and games. It is essential. |
| OpenGL | Older apps and games. |
| Hardware Video (VA-API) | Videos use less of the processor. |
| 32-bit Libraries | Steam and many Windows games. It shows on a PC with an Intel or AMD processor. |
| OpenCL | Editing and computing. It is fine without it. |

Each one says its version or Installed, Missing, or «in software» when the
processor does the work in place of the card.

On NixOS, How to Add What Is Missing gives the line for your configuration.
Click Copy, paste it and rebuild. Malaysia installs nothing on its own.

### Show it in the menu bar

Turn on Show in Menu Bar, here or in Settings › Menu Bar. The
[menu bar](menu-bar.md#read-the-status-items) shows how much the card is used.
With two or more cards, choose here which one: **The busiest one**, one of them, or
Don't show.

### Choose how much power the card may use

Choose a Card Mode and give an administrator's password. It lasts until the
computer restarts, and then the card is Balanced again.

| Mode | What it does |
|---|---|
| Quiet | 70 % of the card's own limit, or the least it accepts. Less heat and noise, and games a little slower |
| Balanced | The card's own limit |
| Maximum | The most the card accepts. More heat and noise, and games a little faster |
| Custom | You drag Power Limit, which shows below |

A mode that would change nothing does not show. The menu shows only when the card
accepts a limit: many AMD cards, and NVIDIA cards with NVIDIA's driver. If the
limit could not be changed, the page says so and the mode stays as it was.

**What Holds It Back Now** says whether the card runs slower because of its power
limit, of heat or of another limit of its own. It is normal in games.

Malaysia does not change the fan's speed, and no menu for it shows: nothing could
promise that the fan goes back to automatic if Malaysia stops or the computer
hangs, and a card without its fan can be damaged.
[Its rows exist only in a simulation](#the-fan-is-only-simulated).

### Empty the shader cache

Games keep in it the shaders that they already prepared, to load faster. If a game
looks wrong after a driver update, click Empty… in Shader Cache. Games create it
again and may stutter the first time. Steam's own cache is not touched.

### Keep Malaysia's logs

Malaysia keeps no logs until you turn on Keep Logs. When something fails, turn it
on, repeat what you were doing and export. On Since says when you turned it on.
The setting is one for the whole desktop, not for each card, and takes effect at
once.

Turning it off empties the log of the session. What the shell and the services
already wrote is in the system journal, which deletes it with time as it does with
everything else; the export leaves it out while Keep Logs is off. After an update
from a version that always kept logs, Keep Logs is off too.

A desktop that fails to start is the exception: what the compositor says until it
is running is always written, so that
[a failed start](install-nixos.md#if-it-does-not-start) can be looked at.

### Export the logs

1. Click Export…. With Keep Logs off, the file has the state of the card and the
   system's messages, without Malaysia's logs.
2. Choose the options below.
3. Click Export. The folder opens with the new file,
   `malaysia-graphics-<date>-<time>.txt`.

![Settings, Export Logs](images/settings-graphics-export.webp)

| Option | What it does |
|---|---|
| Period | Since the last start, the last hour or the last 24 hours. |
| Save in | Downloads, Desktop or another folder. |
| Card, Driver and Libraries | Always in the file: the same you see in Graphics. |
| Kernel Messages | Only those of the graphics card. |
| Malaysia's Logs | What the compositor, the shell, the wallpaper and the services wrote, with Keep Logs on. |
| Card Crash Dump | What the driver kept when the card stopped. It asks for an administrator, starts off, and shows only when there is one. |

The file loses your name, the computer's, your home folder, serial numbers, and
network and machine addresses. It is sent to nobody. Read it before you attach it
to a report, because a program can write anything in its log.

If Kernel Messages is not available, your user cannot read the system journal. An
administrator can add it to the `systemd-journal` group.

## How it is built

`crates/services/src/gpu` reads and `crates/settings/src/graphics*.rs` draws. No
program is added to the system, and no reading needs an administrator.

### Which card it is

| Fact | Where it comes from |
|---|---|
| Cards | `/sys/class/drm`, one per device |
| Brand | The PCI vendor: `0x1002` AMD, `0x8086` Intel, `0x10de` NVIDIA |
| Name | OpenGL's renderer, NVIDIA's `/proc/driver/nvidia`, udev's database or `pci.ids`; without them, a plain name |
| Kind | External when the kernel marks it `removable`; integrated on Intel's own bus, on an AMD processor and off PCI; else discrete |
| Draws the desktop | The one that `malaysia-compositor` has open |
| Number | Equal PCI vendor and model, counted in the order of their PCI addresses |
| Slot | `/sys/bus/pci/slots`, when the computer names them; only for discrete cards |

The list of `/sys/class/drm` is looked at every two seconds while the pane or the
menu bar shows a card, and the cards are read again only when it changes.

A screen without a graphics card, such as DisplayLink, is left out when there is
another card.

### Where each figure comes from

| Card | Source |
|---|---|
| AMD (`amdgpu`) | `gpu_busy_percent`, `mem_info_*` and hwmon in sysfs |
| Intel (`i915`, `xe`) | Frequency from sysfs and, in discrete cards, hwmon; usage and memory from each program's `fdinfo` |
| NVIDIA | NVML, which its driver brings, opened only while it is read |
| `nouveau` and the others | What hwmon and `fdinfo` give |

| Detail | AMD | Intel | NVIDIA |
|---|---|---|---|
| Hottest point, memory's temperature | hwmon's sensors labelled `junction` and `mem` | `vram`, with `xe` | Not given |
| Hardware video | `fdinfo`'s video engines | The same | NVML's encoder or decoder, the busier one |
| Connection | `current_link_speed` and `current_link_width` in sysfs | The same | The same |
| What holds it back | `indep_throttle_status` of `gpu_metrics`, versions 1.3 and 2.2 to 2.4 | The throttle reasons of `i915` or `xe` | NVML's clock event reasons |

- Many cards carry PCIe ports of their own, and the link inside the card says
  nothing of the slot. Where there are two of the card's maker right above it, the
  outer one is read.
- Heat is told before power when both hold the card back. NVIDIA's general
  slowdown without its cause shows nothing, because it is not always heat.

- Programs come from the `drm-engine-*` counters of `/proc/<pid>/fdinfo`, counting
  each `drm-client-id` once. NVIDIA's come from NVML. Only your own programs can
  be read, so on Intel the usage is theirs.
- A program takes the name and icon of the app whose systemd unit it runs in.
- A card in runtime suspend is known by `power/runtime_status`, which does not
  wake it. A second card that may sleep and that no program holds is left alone
  too.

### How a game gets its card

The shell starts the game with the variables that Mesa and NVIDIA's driver read,
as GNOME and KDE do through switcheroo-control. It sets none with one card, nor
when Automatic stays on the desktop's.

| Card | Variables |
|---|---|
| Mesa's | `DRI_PRIME=pci-<address>`; on AMD and Intel, `VK_LOADER_DRIVERS_SELECT`; next to an NVIDIA card, `__GLX_VENDOR_LIBRARY_NAME=mesa` |
| NVIDIA's driver | `__NV_PRIME_RENDER_OFFLOAD=1`, `__GLX_VENDOR_LIBRARY_NAME=nvidia`, `__VK_LAYER_NV_optimus=NVIDIA_only`, `VK_LOADER_DRIVERS_SELECT=*nvidia*` and `DRI_PRIME=pci-<address>!` for Mesa's Vulkan layer |

- Between two NVIDIA cards, only Vulkan games follow the choice, and only with
  Mesa's Vulkan layer installed. OpenGL games use the first one: NVIDIA documents
  no variable that chooses by address.
- A game that chooses its own card in its settings keeps it.

### How a library is found

Vulkan's version is in the driver's manifest. OpenGL's is asked to the driver
itself, in a separate process of `malaysia-settings`, so a driver that fails does
not take Settings with it. VA-API, 32-bit libraries and OpenCL are looked for in
the folders of NixOS and of the other distributions.

### What an administrator does

| Action | How |
|---|---|
| Power limit, AMD | `pkexec malaysia-settings --power-limit <card> <watts>` writes `power1_cap`. That side takes only a PCI address of an `amdgpu` card and a number inside the card's own range. |
| Power limit, NVIDIA | `pkexec nvidia-smi`, which checks the range itself |
| Crash dump | `pkexec cat` of the kernel's dump |

AMD's row shows only when `malaysia-settings` belongs to root and nobody else can
write it, as in an installed system.

### Where the shader cache is

Only the content of these folders is deleted, never what a link points to, and a
folder that is a link is left alone:

- Mesa's `mesa_shader_cache`, `mesa_shader_cache_db` and `mesa_shader_cache_sf`, in
  `$MESA_SHADER_CACHE_DIR` or else `~/.cache`.
- NVIDIA's `~/.cache/nvidia/GLCache` and the older `~/.nv/GLCache`.

### How the logs are turned off

With `keep` of the [`logs` domain](configuration.md#logs) off, each program of
Malaysia sends its output to `/dev/null`, and takes it back when `keep` turns on.
It does so only where the output is the journal or `session.log`: in a terminal,
or with [`RUST_LOG`](configuration.md#environment-variables) set, it always
writes. The compositor starts to follow the setting when it is running.

### What the logs hold

| Part | Source |
|---|---|
| Kernel messages | The system journal, only the lines of the graphics drivers |
| Compositor | `session.log` and `session.log.old`, which hold this session and the previous one |
| Shell, wallpaper and services | The user's journal, `malaysia-*` and `haibarad` |
| Crash dump | `devcoredump`, or `error` on `i915`, when the kernel kept one |

### What shows on each computer

Nothing is asked and nothing is set up: each part looks for its own source, and
shows only when the card answers.

| Part | Shows when |
|---|---|
| Each figure and each row of More Data | Its source gives a value |
| Card Mode | AMD: `power1_cap_min` and `power1_cap_max` leave a range, and `malaysia-settings` belongs to root. NVIDIA: NVML gives the range, and `nvidia-smi` is installed |
| Quiet, Balanced, Maximum | The mode gives other watts than the rest |
| What Holds It Back Now | The driver tells its reasons |
| Fan menu | Never in a normal build |

### The fan is only simulated

The rows of the fan are drawn and can be tried, but they are not in what is
installed. They need the Cargo feature `simulated-fan`, which is off, and which
neither the flake nor any other build turns on. Without it the card's fan mode is
read as none, so the menu cannot show, and a change answers that it is not
supported.

With it, the mode is a word in `$XDG_RUNTIME_DIR/malaysia/simulated-fan`:
`automatic`, `quiet`, `cool`, or `refuses`, which makes every change fail. Without
the file there is no menu either. No path of a card is written in any case.

```sh
cargo run -p settings --features simulated-fan
```

For the menu to reach a real card, something that runs as root and outlives
Settings has to give the fan back to the card: after a crash or a kill, when it
stops answering, before a suspend and after it. Malaysia only asks an
administrator for one write at a time.

### Seen only in a simulation

The page was drawn with made-up cards: an AMD, an NVIDIA and an Intel one, a card
at rest, one without data and two cards together. A private mount namespace puts
another `/sys/class/drm` and `/proc` in front of the program, a stand-in
`libnvidia-ml.so.1` answers for NVIDIA and a stand-in `pkexec` for the
administrator, so nothing reaches a real card.

These wait for real computers:

- That each driver gives the figures, reasons and connection as its documentation
  says, mostly `gpu_metrics` on AMD and the throttle reasons of `xe`.
- That a power limit is accepted, and that the card goes back to its own after a
  restart.
- That a card at rest stays asleep while the page is open.
