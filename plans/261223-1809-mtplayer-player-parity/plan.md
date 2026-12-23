---
title: "MTPlayer: an Android player as good as MuMuPlayer and BlueStacks"
description: "Turn MTPlayer into an ad-free Windows Android player for real games, on Google's emulator and its Google Play image."
status: in progress
priority: P1
branch: main
tags: [android, emulator, windows, whpx, rust, gaming]
blockedBy: []
blocks: []
created: 2026-12-23
---

# MTPlayer: an Android player as good as MuMuPlayer and BlueStacks

This plan replaces the goal of the
[engine plan](../261101-1256-mtplayer-engine/plan.md), which was an app-testing
manager on Google's stock emulator. That plan's evidence, spike results and
`mtp sdk` code stay valid.

## Goal

> MTPlayer is a free, ad-free Android player for Windows that replaces
> MuMuPlayer and BlueStacks. It has the Google Play Store and Google sign-in, and
> it also installs APK, XAPK, APKS and APKM files. It runs ARM64 and x86_64 apps
> with Hyper-V, WSL2 and Docker on, and has key mapping, mouse look, gamepad,
> macros, multi-instance and input sync. The goal is met
> when every acceptance criterion in this plan passes with recorded evidence.
> Stop and ask the user when a phase gate fails.

"As good as" means these absolute targets. It does not mean that every game on
Google Play works. See [the ceiling](#the-ceiling).

## Direction

MTPlayer is the player around Google's stock emulator and its Android 16 image
with Google Play. Google's image already contains the Play Store and an ARM64
translator, so MTPlayer builds neither an engine nor an image.

```text
 player window: key overlay, mouse look, gamepad     manager GUI     mtp CLI
        └─────────────────────┬──────────────────────────┴──────────────┘
          mtp-engine (instance, install, open) + mtp-adb (no adb.exe)
        ─ ─ ─ ─ process boundary: ADB and gRPC on 127.0.0.1 ─ ─ ─ ─
              Google's stock emulator (WHPX, host GPU), unmodified
       Android 16 google_apis_playstore x86_64 image (runs arm64-v8a too)
```

- The user downloads Google's files through `mtp sdk install` after accepting
  the license. MTPlayer ships none of them and never changes them.
- `mtp play --sdk <folder>` uses an Android SDK that is already on the PC, and
  only reads it.
- Key-mapping code may be ported from
  [AndroidBox](https://github.com/Wolklaw/AndroidBox) (MIT), with its notice.

## Decisions

Set by the user on 2026-12-23:

- The outcome is a player as good as MuMuPlayer or BlueStacks, no longer only an
  app-testing tool. This reverses "keymapping and macros are not required" and
  "v1 runs x86_64 apps only".
- **Google Play and Google sign-in are required, so MTPlayer uses Google's
  images** instead of building its own. This reverses "no Google Play or GMS",
  the `default` image choice and "no proprietary ARM translator", because
  Google's image contains one. It also drops the proposal to build on Kemu.
- APK files must install too, not only Play Store apps.
- Use is for development and experiments with games. The next goal is to bring MuMu's game
  features into MTPlayer, starting with key mapping and mirrored actions.
- Commits may be pushed. GitHub Actions is off for the repo, and the tests run
  locally before each push.

Consequence to keep in view: the
[Android SDK License](https://developer.android.com/studio/terms) allows use
"solely to develop applications for compatible implementations of Android"
(section 3.1). Playing games doesn't clearly fit that. The user chose Google's
images after reading this. Settle it before promoting a public release. This is
our reading, not legal advice.

Kept from the engine plan: Android 16, WHPX only, no source builds, no Google file
in the repo or a release, Google's files never modified, Apache-2.0 for MTPlayer's
own code, and no MuMu benchmark or Hyper-V-off reboot.

Not possible with this image: `adb root` and the identity changes that need it,
because a Google Play image is a `user` build. The old plan's root and spoofing
features therefore don't carry over.

## Acceptance criteria

The numbers are proposals until the user confirms them.

1. **Games:** from a list of 10 games the user picks, 3 of them played daily, the
   3 daily games and at least 8 of the 10 install, log in and run for 30 minutes
   on miti-b550 without a crash. They come from the Play Store or from an APK,
   XAPK, APKS or APKM file. Every failure is recorded with its cause.
2. **Frame rate:** at 1600x900 or higher on miti-b550, each daily game has a
   median within 5% of its cap, up to 60 FPS. The 1% low is at least 45 FPS for
   60 FPS games, and no stall exceeds 250 ms after the first 10 minutes. On
   tiennm5-pc the median is at least 30 FPS.
3. **Input:** input to visible change is at most 50 ms at the median and 75 ms at
   p95, at 60 Hz. Ten touches held for 5 minutes are not dropped.
4. **Controls:** tap, WASD stick, mouse look, skill aim, macros and a gamepad
   work, with one editable profile per game.
5. **Start:** on miti-b550, cold boot takes at most 30 s. On tiennm5-pc it takes
   at most 60 s. Game data and logins survive restarts and updates.
6. **Instances:** two instances of a daily game run at 30 FPS or more each on
   miti-b550, with input sync. Phase 5 sets the higher target from measured memory.
7. **Vietnamese text** typed with a Windows input method arrives correctly in
   5 apps.
8. **Coexistence:** everything passes with Hyper-V, WSL2 and Docker on. MTPlayer
   binds only to `127.0.0.1`, uses ports from 5600 up, and never touches another
   emulator.
9. **Daily use:** the user plays through MTPlayer on 10 of 14 days in a row
   without needing another emulator for the listed games.
10. **Clean product:** no ads or telemetry of MTPlayer's own. No Google file ships
    in the repo or a release. `LICENSES.md` covers every component.

## Phases

| # | Phase | Exit gate | Status |
| --- | --- | --- | --- |
| 1 | [Google Play image and first command](phase-01-play-image-and-first-command.md): `mtp play` and `mtp stop` | an ARM64 game installs and opens with one command, and stopping leaves no process behind | built; the pinned download still needs the user's license acceptance |
| 2 | [Game controls and several instances](phase-02-game-controls-and-instances.md): key maps, mouse look, aimed skills, recordings, clones, mirrored input | each works in a running game, in two instances at once | built; needs the user's play test |
| 3 | Real games: the user's list, heavy games on more than one core, and Quick Boot | criteria 1, 2 and 5 pass | needs the list |
| 4 | Player window: a clean full-screen window, a key-map editor with the mouse, gamepad, FPS display | criteria 3 and 4 pass | pending |
| 5 | Daily use: manager GUI, Vietnamese text, clipboard, file drop, crash recovery, updates | criteria 6, 7 and 9 pass | pending |
| 6 | Installer, clean uninstall, license check, public release | every criterion passes | pending |

## Key risks

- **Games refuse to run.** Emulator checks and strict Play Integrity verdicts can't
  be fixed here, and MTPlayer will not bypass them.
- **One core.** The stock emulator gives several cores mismatched clocks, so Android runs
  best with one. A light 3D game holds 60 FPS that way, and a heavy one may not. A patched
  engine would fix it, which the "no source builds" decision rules out.
- **License.** See the consequence under [Decisions](#decisions).
- **Google can change or withdraw packages.** The November emulator pin was gone
  from the stable channel by December. Installed copies keep working.
- **32-bit ARM games** don't run on this image.
- **Hardware.** Only NVIDIA GPUs can be tested here.
- **Duplicate work.** [AndroidBox](https://github.com/Wolklaw/AndroidBox) (MIT)
  already puts key mapping, macros and input sync on the same Google Play images.
  Contributing to it may beat competing with it.

## The ceiling

This can become a good replacement for many games, not for all of them. MuMu and
BlueStacks fix individual games continuously, and third-party logs show both using
Intel's commercial Houdini translator.

## Research

A checker tried to refute 40 claims: 35 were confirmed, 3 refuted and 2 left
unverified. These corrections override the reports:

- crosvm with gfxstream on NVIDIA under Windows **does** have one record, on an
  RTX 5060, by a project that reports its own results.
- The next-generation Android emulator is **not** limited to API 37 for host GPU.
  Its source has a path for API 36, and we found no measurement of it.
- Venus Vulkan on a Windows host **has** a partial Android result, with failures.
- An own image does **not** always need a full AOSP build. DSA repacks public
  Cuttlefish CI output, but no explicit terms were found for those files.
- ModAVD's good game results belong to its classic engine, which it removed on
  2026-12-22.
- openWSA's repo license is GPL-3.0, so its code cannot be copied here.

Reports:
[open-source survey](../reports/research-261223-oss-survey.md),
[ARM translation](../reports/research-261223-arm-translation.md),
[engine, image and license](../reports/research-261223-engine-image-license.md),
[consumer parity](../reports/research-261223-consumer-parity.md),
[codebase gap](../reports/research-261223-codebase-gap.md).
