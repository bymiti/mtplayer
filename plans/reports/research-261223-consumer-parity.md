# Consumer parity: what "as good as MuMu / BlueStacks" means

Date: 2026-12-23. Evidence tags: **[src]** I read source; **[doc]** I read a vendor or project page;
**[claim]** marketing or secondary source; **[?]** not verified. No emulator was run and no latency or FPS was
measured for this report. Engine source is `platform/external/qemu`, branch `emu-master-dev`, commit `ae9d18d`
(2025-03-27), which is older than the pinned 37.2.13, so re-check behaviour on the pinned build.

## 1. Conclusions

1. **Parity is mostly game compatibility, not features.** BlueStacks' December 2026 notes are almost entirely
   per-game fixes [doc: [5.22 notes][bs522]]. Keymapping, macros and multi-instance are weeks of work; the fix
   treadmill never ends. Set parity against a fixed app list, not "all games".
2. **The stock engine has the input and refresh-rate hooks we need.** It exposes an ordered input stream,
   10 touch points, a guest refresh-rate setting and shared-memory frames [src]. No engine fork is needed to
   *start*. Whether they are fast enough is unmeasured.
3. **An open project already built most of this shell.** [AndroidBox][abx] (MIT, 240 stars, created 2026-09-29)
   puts keymaps, mouse look, gamepads, macros, input sync and a CLI over Google's emulator, with Google Play and
   ARM apps. I read its code, but did not run it. It is the best reference and the most direct competitor.
4. **Its visible weak spots are where MTPlayer can win:** frames are read back and painted by Qt's QPainter,
   and mouse look warps the cursor instead of using Raw Input [src].
5. **Our edge is Hyper-V coexistence, no ads and openness.** The first is shrinking: BlueStacks 5.20+ and
   LDPlayer (since 2026-03-05) now support Hyper-V [doc]. MuMu's help page still says to disable it [doc].
6. **Do not chase the 240/480 FPS label.** MuMu says its high-FPS mode uses frame interpolation
   [doc: [MuMu home][mumu]]. Target real frames: a locked 60 first, then 120.
7. **Targets are absolute, not relative to MuMu,** because session 5 closed the MuMu benchmark. The numbers in
   section 6 are my proposals.

## 2. Feature matrix

| Feature | MuMu (6.8.24, 2026-12-16) | BlueStacks 5 (5.22.297, 2026-12-08) | LDPlayer 9 (14 where noted) | Stock emulator + MTPlayer |
|---|---|---|---|---|
| Android | 12 and 15 [doc] | Pie, 13 (beta); 11 and Nougat 64 closed to new instances [doc] | 9; LD14 is 14 [claim] | 16 |
| FPS cap | 480, partly interpolated [doc] | 240, set per game [doc] | 60 default, 120, 240 in NIKKE [doc, 2022] | `hw.lcd.vsync`, default 60 [src]; above 60 [?] |
| Resolution, DPI | 4K [claim] | DPI 160/240/320 [doc] | [?] | Free AVD values |
| Keymap | Yes, conditional "smart" maps, sharing [doc] | Yes, import/export [doc] | Yes [doc] | Must build |
| Mouse look | Gyro mapping noted [doc]; mouse look [?] | Yes, sensitivity settings [doc] | [?] | Must build |
| Gamepad | Yes [doc] | [?] | [?] | Must build |
| Macros | Operation Recorder, sharing [doc] | Record, schedule, merge [doc] | Operation Recorder [doc] | Must build |
| Multi-instance | "Unlimited" [claim] | Manager and Eco mode [doc] | LDMultiPlayer [doc] | 4 proven on miti-b550 |
| Input sync | Yes [doc] | [?] | Synchronizer [doc] | Fan-out over gRPC |
| Root | Official guide is for Mac; Windows [?] | [?] | Toggle, off by default [claim] | `adb root` only |
| Device model | Copied with the instance [doc] | Phone profiles (OnePlus 8T, ROG 5) [doc] | [?] | `resetprop`, proven |
| ARM apps | Implied by 2.3M titles [claim] | Selectable ABI [doc] | Intel Bridge Technology [claim] | None in the `default` image |
| Hyper-V on | "Inefficiently or not at all" [doc, 2025-07] | Yes, 5.20+ [doc] | Yes; vendor advises off for heavy use [doc] | Yes, WHPX |
| Play Store | [?] | Yes [doc] | Yes [claim] | Not in the `default` image |
| Start time | "3 seconds" [claim] | 9 s [claim: [vendor test][bsvs]] | [?] | Quick Boot 3.4–6.6 s, cold 23.8 s (measured) |
| RAM | 4 GB+ host [doc] | 4 GB min, 8 GB advised [doc] | 2 GB min, 16 GB advised [claim] | About 3.4 GB working set per 2 GB guest (measured) |
| Ads | Reviewers report launch ads [doc] | On by default; can be disabled in Preferences [doc] | Ad-funded [claim] | None |

Sources: [MuMu updates][mumuup], [MuMu Hyper-V][mumuhv], [BlueStacks FPS][bsfps], [BlueStacks Hyper-V][bshv],
[Android 13][bs13], [ads][bsads], [LDPlayer FPS][ldfps], [LDPlayer Hyper-V][ldhv], [LDPlayer 14][ld14].
Our numbers come from [the Phase 1 spike](spike-261101-1700-stock-emulator-gates.md).

**Correction for the plan.** `plan.md` says MuMu 12 "cannot" run with Hyper-V on. MuMu's own wording is
"inefficiently or not run at all", and our spike saw a live MuMu guest over adb with the hypervisor present
(`.tmp/evidence/`: `adb-scan-incident.txt`, `host-state-*.txt`). The fair claim is "MuMu advises turning it off".

## 3. What users need, ranked

The evidence is thin and skewed to complaints: two Trustpilot pages read through a summarising fetch, plus
AndroidBox's issue titles. I found no Reddit threads and no independent latency test.

- [BlueStacks][tpbs]: 1.6/5 from 660 reviews. About half of the recent critical ones name lag, crashes or
  failed launches; ads, unwanted software and RAM use follow.
- [MuMu][tpmumu]: 3.2/5 from 56. Complaints: billing (largely the Mac Pro version), forced ads, and "stuck at
  98%". Praise: smooth and light.
- [AndroidBox issues][abxi]: games not working, "device is not certified", failed boot, blank screen, wrong
  keyboard layout, a Defender false positive. I saw no request for more than 60 FPS.

| Rank | Need | MTPlayer status |
|---|---|---|
| 1 | The app installs and launches (ARM, Play sign-in, no crash) | **Blocked by v1 decisions** |
| 2 | Smooth and stable: no lag, hangs or stuck boot | Engine good, unbenchmarked |
| 3 | No ads, bundles or billing tricks | Won by design |
| 4 | Easy install, signed, no BIOS or Hyper-V fight | Downloader done |
| 5 | Keymap and mouse look (decisive for shooters and MOBAs) | Not started |
| 6 | Low RAM, several instances | Four proven |
| 7 | Text input in the user's language | Not started |
| 8 | Macros and input sync (idle and farming games) | Sync planned |
| 9 | Gamepad | Not started |
| 10 | 120+ FPS, 4K | Hook exists |
| 11 | Root, device presets | Mostly proven |

Ranks 1–4 follow the evidence. Ranks 5–11 are my judgement from what vendors ship.

## 4. How to build each owned feature

### Input path

| Path | Finding | Verdict |
|---|---|---|
| gRPC `streamInputEvent` | Ordered client stream carrying key, touch, mouse, wheel and raw evdev events ([proto][proto] lines 100–104). Touch becomes multitouch protocol B events passed to `sendGenericEvents` ([TouchEventSender][touch]) and, with VirtioInput on, to virtio-input ([agent][agent]) [src] | **Use this** |
| gRPC `sendTouch` | Same path, one call per event | Fallback only |
| virtio-input directly | It is the backend of the row above. Direct access needs our own QEMU | Only with an engine fork |
| scrcpy-style server | Injects through the Android framework or UHID and needs a guest process. Its quoted 35–70 ms is for screen mirroring from a phone [claim: [README][scrcpy]] | For UHID keyboard and real phones only |

Traps found in source:

- Slots expire about 120 s after a finger's last event, checked when any later touch arrives. A joystick held
  still could be released. Send `NEVER_EXPIRE` and always send the release. AndroidBox does not set it.
- There are 10 slots (`MTS_POINTERS_NUM`); extra touches are dropped. Key events carry only printable ASCII.

### Keymapper

Write a pure Rust state machine (input event in, touches out), testable without an emulator. Capture with Raw Input (`WM_INPUT`) for unaccelerated mouse deltas and clip the cursor. Coalesce
mouse deltas to a fixed 250–500 Hz tick so a 1000 Hz mouse does not flood the stream.

| Project | License | Use |
|---|---|---|
| [AndroidBox][abx] `keymap.py` | MIT | Best model: joystick, aim, look, skill, turbo, swipe, toggle, tilt, macro, genre templates. Already targets this gRPC API |
| [scrcpy-mask][mask] | Apache-2.0 | Rust, lists RawInput, FPS and cast-spell controls. Built on Bevy and scrcpy. No gamepad |
| [QtScrcpy][qts] | Apache-2.0 | Widely used JSON keymap format; importing it gives users existing maps |
| [XtMapper][xt], [KeyMapper][km] | GPL-3.0 | Ideas only; do not copy into an Apache-2.0 repo |

Keep the MIT and Apache notices for anything ported.

### Display window and overlay

| Option | For | Against |
|---|---|---|
| A. Keep the emulator's native window; put our transparent, click-capturing overlay on top | No frame copies; matches Phase 6 | Must track move, resize, DPI, focus and z-order; the Qt toolbar remains |
| B. Reparent that window into ours | Looks integrated | Cross-process focus and DPI risk; unsupported use [?] |
| C. `-no-window` plus `streamScreenshot` over MMAP into our own D3D11 window | Full control, one clean window; AndroidBox proves the transport is usable | Each frame is a screenshot copied to CPU memory, then uploaded again. 1080p RGBA at 120 FPS is about 1 GB/s per copy. The proto warns that MMAP can tear |
| D. Shared GPU texture from the engine | Best result | Needs an engine fork |

**Recommendation:** spike A and C side by side, then choose on measured numbers. C gives
the better product if it holds 60 FPS with at most 10 ms added; otherwise ship A. Only if both fail does D
justify an engine fork. C waits on frame events rather than polling, so its cost is mainly the readback
[src: [EmulatorService][es]].

### Frame pacing above 60 FPS

`hw.lcd.vsync` or `-vsync-rate` becomes the boot property `androidboot.qemu.vsync` [src: [boot properties][ub]].
Google added it for system images that support it, so android-36 needs a test. Two further limits:

- Android 15+ defaults games to 60 Hz unless they ask for more [claim: excerpt of [Google's guide][arr]].
- AndroidBox also sets `peak_refresh_rate` and `min_refresh_rate` in the guest [src].

Offer 60, 90 and 120 first, and show rendered FPS, not the cap.

### Audio

Leave audio in the emulator's own host output. gRPC `streamAudio` uses 30 ms packets [src], which adds delay
before our own buffer.

### Files and clipboard

- **Clipboard:** `setClipboard` and `streamClipboard` already cover text both ways.
- **Files:** start with drag-and-drop through the planned `mtp-adb` client. The emulator's option list has no
  host-folder-sharing flag [src]; a live shared folder needs a helper app with a `DocumentsProvider`, later.

### Text input and Vietnamese

ASCII-only key injection cannot type "tiếng Việt". Two modes are needed:

1. **Game mode:** raw keycodes, no IME.
2. **Text mode:** our window accepts composed text from Windows (Unikey, or Microsoft's Vietnamese keyboard)
   and a small helper keyboard app in the guest commits it.

AndroidBox does this with an invisible `InputMethodService` calling `commitText`, reached by an adb broadcast
per chunk [src]. For live typing, use a persistent socket instead. Also support delete-before-cursor and
composing text, because Telex tools rewrite letters already typed (`tieengs` → `tiếng`) by sending backspaces;
that behaviour needs a test with Unikey [?]. Clipboard paste is the fallback. Installing our own app changes
no Google file, so it respects the image rule.

### Gamepad, macros, sync

- **Gamepad:** read with XInput or SDL and map to touches. Native controller support inside games needs a
  virtual gamepad device in the guest [?].
- **Macros:** record timestamped, normalised `InputEvent`s, plus a "wait until this region matches" step.
- **Sync:** send the same stream to the followers, as Phase 6 plans.

## 5. Recorded decisions this would reverse

| Suggestion | Decision reversed |
|---|---|
| Keymapping, mouse look, gamepad, macros | 2026-11-01 "Keymapping and macros are not required" and the first non-goal |
| Display option B or C | Phase 6: "The manager does not embed or stream the screen" |
| Meeting need 1 with Google's Play image | "No Google Play or GMS", the `default` image choice, and "v1 runs x86_64 apps only" |
| Presenting the product for games | License rule 4, "app testing only" (SDK License §3.1) |
| Engine fork for option D | "No source builds" (session 4) |

The license row is the serious one. AndroidBox running Google's image for games shows it is technically
possible, not that it is permitted.

## 6. Proposed acceptance targets

Hosts: **A** = 5800X / RTX 3060, **B** = i5-9600K / GTX 1660. All with Hyper-V on, 1080p, 5-minute runs, three
repeats. Tune the numbers once after the first baseline, then freeze them.

| # | Metric | Target | How to measure |
|---|---|---|---|
| 1 | Host input to guest event | p50 ≤ 3 ms, p95 ≤ 8 ms | Host timestamp at Raw Input against the event time in a test app; estimate clock offset from repeated round trips |
| 2 | Input to visible change | p50 ≤ 50 ms, p95 ≤ 75 ms at 60 Hz; ≤ 10 ms worse than the stock window | Test app flips a square on touch; a host probe injects input and captures the screen. Validate once with a 240 FPS phone camera |
| 3 | 60 FPS pacing | ≥ 99% of frames within 20 ms; none over 100 ms | PresentMon on the host plus guest SurfaceFlinger timestamps |
| 4 | 120 FPS pacing (A only) | Average ≥ 118, 1% low ≥ 90 | As above, 120 Hz monitor, native 120 FPS test scene |
| 5 | Mouse look | No lost motion: a 10,000-count sweep returns within 1% | Replay a recorded Raw Input trace into a test app |
| 6 | Touch hold | 10 touches held for 5 minutes, none dropped | Test app logs pointer IDs |
| 7 | Audio output delay | p50 ≤ 100 ms, no dropouts in 10 minutes | App flashes and clicks together; record both, subtract video delay |
| 8 | Start | Quick Boot ≤ 7 s, cold ≤ 30 s on A; ≤ 10 s and ≤ 60 s on B | Existing `spike/` scripts |
| 9 | RAM | ≤ 3.5 GB working set for a 2 GB guest; our own processes ≤ 200 MB | Performance counters, 100 s after boot |
| 10 | Multi-instance | 4 on A at ≥ 30 FPS each; 2 on B | Same scene in each instance |
| 11 | Vietnamese text | 200 mixed Telex/VNI sentences, 0 wrong characters in 5 apps | Compare field text with the expected text |
| 12 | Install to first app | ≤ 10 minutes on 100 Mbit/s, at most one reboot | Clean Windows VM or PC, stopwatch |
| 13 | App compatibility | ≥ 90% of a user-chosen list of 30 apps launch and run for 15 minutes | Scripted launch, crash log, manual check |
| 14 | Ads, telemetry | None; only listed download hosts contacted by our code | Network capture |

Target 13 decides whether the goal is met. With the current image, any ARM-only title scores zero.

## 7. Suggested order

First decide whether to build this or contribute to AndroidBox. Building needs a clear reason, such as better
latency, identity tools or root. Then:

1. **Spike:** targets 1–4 on options A and C, plus vsync at 120. This settles the window design.
2. Keymapper, overlay editor, mouse look.
3. Helper keyboard, clipboard, file drop.
4. Macros, sync, gamepad.

## 8. Open questions

1. Which 20–30 apps define parity for the user? How many are ARM-only or need Play?
2. Is the product now for playing games, given license rule 4?
3. Should BlueStacks or LDPlayer 14 serve as a measured reference? Both support Hyper-V, so no reboot is needed.
4. Does android-36 honour 90 or 120 Hz on the pinned build? Unverified.
5. Does the MMAP path hold 60 FPS at 1080p on the GTX 1660? Unverified.
6. Do games accept injected touches and `resetprop` identities without account bans? Not researched.

[abx]: https://github.com/Wolklaw/AndroidBox
[abxi]: https://github.com/Wolklaw/AndroidBox/issues?q=is%3Aissue
[bs522]: https://support.bluestacks.com/hc/en-us/articles/34359017537549-BlueStacks-5-22-Release-Notes
[bsfps]: https://support.bluestacks.com/hc/en-us/articles/38637938620685-How-to-enable-high-FPS-on-BlueStacks-5
[bshv]: https://support.bluestacks.com/hc/en-us/articles/4415238471053
[bs13]: https://support.bluestacks.com/hc/en-us/articles/34110431525261
[bsads]: https://support.bluestacks.com/hc/en-us/articles/10721739047309
[bsvs]: https://www.bluestacks.com/bluestacks-vs-ldplayer-vs-memu-vs-nox.html
[mumu]: https://www.mumuplayer.com/
[mumuup]: https://www.mumuplayer.com/update/
[mumuhv]: https://www.mumuplayer.com/help/win/disable-hyper-v-core-isolation.html
[ldfps]: https://www.ldplayer.net/support/use-fps-settings-offered-by-ldplayer.html
[ldhv]: https://www.ldplayer.net/support/ldplayer-hyper-v-compatible-version.html
[ld14]: https://codersera.com/blog/ldplayer-14-android-14-emulator-2026/
[tpbs]: https://www.trustpilot.com/review/bluestacks.com
[tpmumu]: https://ie.trustpilot.com/review/mumuplayer.com
[proto]: https://android.googlesource.com/platform/external/qemu/+/refs/heads/emu-master-dev/android/android-grpc/services/emulator-controller/proto/emulator_controller.proto
[touch]: https://android.googlesource.com/platform/external/qemu/+/refs/heads/emu-master-dev/android/android-grpc/services/emulator-controller/server/src/android/emulation/control/keyboard/TouchEventSender.cpp
[es]: https://android.googlesource.com/platform/external/qemu/+/refs/heads/emu-master-dev/android/android-grpc/services/emulator-controller/server/src/android/emulation/control/EmulatorService.cpp
[agent]: https://android.googlesource.com/platform/external/qemu/+/refs/heads/emu-master-dev/android-qemu2-glue/qemu-user-event-agent-impl.c
[ub]: https://android.googlesource.com/platform/external/qemu/+/refs/heads/emu-master-dev/android/android-emu/android/userspace-boot-properties.cpp
[arr]: https://developer.android.com/games/optimize/display-refresh-rate-change
[scrcpy]: https://github.com/Genymobile/scrcpy
[mask]: https://github.com/AkiChase/scrcpy-mask
[qts]: https://github.com/barry-ran/QtScrcpy
[xt]: https://github.com/Xtr126/XtMapper
[km]: https://github.com/keymapperorg/KeyMapper
