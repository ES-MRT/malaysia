# Graphics

See what your graphics card is doing, whether its driver and libraries are
complete, and save its logs when something fails. Settings › Graphics works with
AMD, Intel and NVIDIA cards, and with any other that the kernel lists.

## Use it

### See what the card is doing

Open Settings › Graphics. It is read once a second while the pane is on screen,
and not at all when it is closed or hidden.

- **Card Usage** has the last 60 seconds.
- **Temperature, Power, Fan, Memory and Frequency** show only when the card gives
  them. An integrated card has no fan and no memory of its own.
- **Programs That Use It Most** lists up to five of your programs, from 1 %.

With two or more cards, click one in the list to see its data. A card **At rest**
is turned off to save energy, or no program of yours holds it. Its data are not
read, because reading would keep it awake.

### Check the driver and the libraries

Driver and Libraries says which driver runs the card and what is installed for
it: Vulkan, OpenGL, hardware video (VA-API), 32-bit libraries and OpenCL.

On NixOS, How to Add What Is Missing gives the line for your configuration.
Click Copy, paste it and rebuild. Malaysia installs nothing on its own.

### Show it in the menu bar

Turn on Show in Menu Bar, here or in Settings › Menu Bar. The
[menu bar](menu-bar.md#read-the-status-items) shows how much the card that draws
the desktop is used.

### Lower the card's power

Drag Power Limit and give an administrator's password. Less power gives less heat
and noise, and less speed in games. The limit lasts until the computer restarts.

The row shows only when the card accepts a limit: many AMD cards, and NVIDIA
cards with NVIDIA's driver.

### Export the logs

1. Click Export Logs….
2. Choose the period, the folder and what to include.
3. Click Export. The folder opens with the new file,
   `malaysia-graphics-<date>-<time>.txt`.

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

A screen without a graphics card, such as DisplayLink, is left out when there is
another card.

### Where each figure comes from

| Card | Source |
|---|---|
| AMD (`amdgpu`) | `gpu_busy_percent`, `mem_info_*` and hwmon in sysfs |
| Intel (`i915`, `xe`) | Frequency from sysfs and, in discrete cards, hwmon; usage and memory from each program's `fdinfo` |
| NVIDIA | NVML, which its driver brings, opened only while it is read |
| `nouveau` and the others | What hwmon and `fdinfo` give |

- Programs come from the `drm-engine-*` counters of `/proc/<pid>/fdinfo`, counting
  each `drm-client-id` once. NVIDIA's come from NVML. Only your own programs can
  be read, so on Intel the usage is theirs.
- A program takes the name and icon of the app whose systemd unit it runs in.
- A card in runtime suspend is known by `power/runtime_status`, which does not
  wake it. A second card that may sleep and that no program holds is left alone
  too.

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

### What the logs hold

| Part | Source |
|---|---|
| Kernel messages | The system journal, only the lines of the graphics drivers |
| Compositor | `session.log` and `session.log.old`, which hold this session and the previous one |
| Shell, wallpaper and services | The user's journal, `malaysia-*` and `haibarad` |
| Crash dump | `devcoredump`, or `error` on `i915`, when the kernel kept one |
