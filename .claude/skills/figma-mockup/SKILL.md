---
name: figma-mockup
description: Use before creating, updating or redesigning a Figma mockup of a Malaysia app or of the desktop. It points to BarrierKit's figma-mockup skill and says what is particular to Malaysia.
---

# Figma mockups of Malaysia

**Goal:** a Figma mockup of a Malaysia app that matches the code.
**Input:** a request. **Output:** the mockup and its report, as BarrierKit's
skill says.

## Read first

| For | Read |
|---|---|
| The method, the layout of the Figma file and the tools | BarrierKit's `figma-mockup` skill: `../barrierkit/.claude/skills/figma-mockup/SKILL.md` ([GitHub](https://github.com/ES-MRT/barrierkit/blob/main/.claude/skills/figma-mockup/SKILL.md)) |
| The panes of Settings and how to open one | [`docs/settings.md`](../../../docs/settings.md) |
| The menu bar, the Dock, Control Center and the windows | [`docs/menu-bar.md`](../../../docs/menu-bar.md), [`docs/dock.md`](../../../docs/dock.md), [`docs/control-center.md`](../../../docs/control-center.md), [`docs/windows.md`](../../../docs/windows.md) |

## What is particular to Malaysia

1. Settings is drawn pane by pane.
   `malaysia-settings x-malaysia-settings:<id>` opens one pane.
2. A pane that shows only while a device is connected, or that needs a
   service or an account, is drawn with stand-in data in every state its
   code has. The report lists those panes.
3. Run the capture nested or in the `vm.sh` box, away from the person's
   desktop: [`docs/development.md`](../../../docs/development.md).
