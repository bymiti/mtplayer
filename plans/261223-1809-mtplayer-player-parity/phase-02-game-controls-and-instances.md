---
phase: 2
title: "Game controls and several instances"
status: in progress
priority: P1
dependencies: [1]
---

# Phase 2: Game controls and several instances

## Goal

Bring MuMu's main game features to MTPlayer.

| MuMu feature | MTPlayer |
| --- | --- |
| Key mapping with marks on the screen, saved per game, shareable | built |
| Joystick, mouse look, aimed skills, rapid tap | built |
| Operation Recorder | built, for touches |
| Multi-instance manager, copy an instance | built, on the command line |
| Synchronized input | built |
| Gamepad | not yet |
| Key-map editor with dragging, ready-made maps per game | not yet |
| High frame rates (90 or more) | not yet |
| Screenshot, screen recording, shared folder | not yet |
| Portrait games in a rotated window | not yet; key maps assume landscape |

## Design

- `mtp-control` watches the keyboard and mouse with two Windows hooks while the emulator's
  window is in front, and sends touches over the emulator's own gRPC service. Google's
  files are not changed.
- All rules live in plain Rust without Windows or Android (`mapper.rs`, `session.rs`), so
  they are tested without either.
- Mirroring sends the same touches to every instance, scaled to its display.

## Measured on miti-b550, 2026-12-23

With the Android 17 Google Play image, one run each.

| Check | 4 cores | 1 core |
| --- | --- | --- |
| 20,000 clock reads in Android | 6.4 s | 0.12 s |
| Start until Android answers | 42 s | 30 s |
| SuperTuxKart tutorial, ARM64, 1600x900, 20 s | 51 FPS | 61 FPS |
| Two instances with a game open | froze | both ready after 86 s |

Live test in two instances: a replayed tap, a mapped key pressed through Windows, and a
mouse click each left both games on the same screen, pixel for pixel. The marks and the
editor's bar were drawn in the right places.

## Left

1. Play with it. Mouse look, the joystick, aimed skills, adding keys in the editor, and
   recording have passed only automated tests, not yet a real game.
2. Measure input delay (criterion 3).
3. Gamepad, then the rest of the table.
