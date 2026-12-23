---
phase: 1
title: "Google Play image and first command"
status: in progress
priority: P1
dependencies: []
---

# Phase 1: Google Play image and first command

## Goal

One command starts Android with Google Play and opens a game, including ARM64 games.

## Built

- **`mtp play [app]`** starts the instance, installs an APK, XAPK, APKS or APKM file,
  and opens it. It also opens an installed app by package name, or only Android.
- **`mtp stop`** shuts Android down.
- **`mtp-adb`** connects straight to the instance's adbd with its own key.
- **`mtp-engine`** keeps every file of the instance under the MTPlayer home, and follows
  the emulator by process id and start time.
- **Pins:** emulator 37.3.10 and the Android 16 Google Play image, revision 7.

## Measured on miti-b550, 2026-12-23

These runs used an Android SDK already on the PC: emulator 37.2.12 and the **Android 17**
Google Play image. **The pinned Android 16 set has not been downloaded or booted yet.**
Each figure is from one run unless it says otherwise.

| Check | Result |
| --- | --- |
| Play Store present, `arm64-v8a` supported | yes |
| Two games installed with only their ARM64 code | both run, drawn by the RTX 3060 |
| SuperTuxKart tutorial, ARM64, 1600x900, 20 s, kart standing still | 51 FPS average, longest frame under 50 ms |
| Start until Android answers | 43 to 81 s over four starts |
| Install of a 184 MB APK on an idle Android | 12 s |
| The same install right after a cold start | about 2 minutes |
| XAPK with a 60 MB OBB file | installed, OBB hash matches |
| Emulator memory with a 4 GB Android | 5.3 GB working set, 6.5 GB private |
| Processes left after `mtp stop` | none |

The frame rate and start time miss their targets (criteria 2 and 5).

## Lessons

- adbd refuses every key for a moment early in the boot, so a refusal is retried.
- The shell `exec:` route carries about 6 MB/s, for Google's `adb` too. `abb_exec:` and
  the sync protocol avoid it.
- An emulator that inherits a stray copy of the caller's pipe blocks the caller until
  Android stops.

## Left

1. The user runs `mtp sdk install` in a terminal and accepts the license.
2. Start the pinned Android 16 set and repeat the table.
3. The user signs in to Google Play and installs one game from the store.
