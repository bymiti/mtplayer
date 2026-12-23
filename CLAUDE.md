# MTPlayer

Goal: an ad-free Windows Android player as good as MuMuPlayer and BlueStacks.
`plans/261223-1809-mtplayer-player-parity/plan.md` owns the goal, the phases and
the decisions.

It runs on Google's stock emulator and Google Play image, by the user's decision.
Built so far: `mtp-sdk` (download and license gate), `mtp-engine` (instances and app
files), `mtp-adb` (ADB client) and `mtp-control` (key maps, mirroring, recordings). `README.md`
owns the user-facing behaviour. The superseded `plans/261101-1256-mtplayer-engine/plan.md` keeps the evidence and
the decisions that the new plan lists as kept.

## Hard rules

- No Google or Magisk binary in the repo, and never modify Google's files.
  Use stable `channel-0` packages only.
- A genuine limit of the stock stack is recorded as a FAIL with evidence (in
  the README and the plan), not worked around by bending the rules above.
  Criterion changes go to the user at go/no-go.
- Do not suggest `USERPROFILE`/`HOME` overrides, junctions, emptying the
  console token file, or patching the emulator binary to isolate instances.
- Do not re-propose a MuMu benchmark, a Hyper-V-off reboot, or the
  license-hash interop question; the validation log closed them.
- Other emulators may run on the dev host (MuMu on `127.0.0.1:5555`). Never
  touch them: use console ports from 5600 up.
- Back claims with sources (`file:line`, fetched code, logs). Evidence from
  live runs lives in the gitignored `.tmp/evidence/`; reuse it instead of
  re-running a 1.3 GB download.
- The host has PowerShell 7 and Git Bash; write spike tooling in PowerShell.

## Emulator traps (emulator 37.2.13, android-36 image)

- Control instances over per-instance gRPC (`-grpc-use-token`):
  `setVmState(SHUTDOWN)` and `SaveSnapshot`/`LoadSnapshot` from the shipped
  `<sdk>/emulator/lib/*.proto`. The console auth token is per Windows user
  (`%USERPROFILE%\.emulator_console_auth_token`) and cannot be moved.
- The product drops `adb.exe`: stock adb always writes
  `%USERPROFILE%\.android\adbkey`, and the adb server scans
  `127.0.0.1:5555-5585` unless `ADB_EMU=0`. The emulator does not need
  platform-tools at runtime, but refuses an SDK root without an (empty)
  `platform-tools/` folder.
- Spawn the emulator with explicit stdio handles: children inherit the
  launcher's handles and keep a pipe open until the emulator exits.
- Never save a Quick Boot snapshot right after boot or a framework restart;
  wait about 90–100 s first, or the next start hangs. Restart the emulator
  process instead of a guest `adb reboot` (it freezes). `-android-serialno`
  hangs; set the serial with `-qemu -append androidboot.serialno=X`.
- `-prop` does nothing useful on this image. Identity changes go through
  Magisk `resetprop` plus `stop; start`; they survive a Quick Boot snapshot
  but not a cold boot.
- IMEI (`867400022047199`) and the eth0 MAC (`52:54:00:12:34:56`) are
  compile-time constants: documented FAILs. netsimd is one shared daemon for
  all instances (`127.0.0.1:6402`).
- Booting with `-gpu host` updates NVIDIA's own caches; those are the
  driver's files, not uninstall items.
- The Google Play image is a `user` build: no `adb root`, no `resetprop`. adbd wants
  the key in `ANDROID_EMULATOR_HOME/adbkey`, which `mtp-adb` creates per instance.
- Android boots with one core on purpose. With more, the vCPUs' TSCs differ, the guest
  kernel falls back to HPET, and over 90% of its CPU time goes to clock reads (6.4 s
  against 0.12 s for 20,000). `clocksource=acpi_pm` was no better. A real fix needs a
  patched engine.
- The simulated motion sensors keep part of a core busy, so they are off.
- The game's picture is the child window of class `subWin` in the window titled
  `Android Emulator - <name>:<console port>`. gRPC touches arrive over `streamInputEvent`.
- Never send test input to the desktop while the user is at the PC. Check
  `GetLastInputInfo` and the foreground window first.
- Clear the inherit flag on every handle before spawning the emulator. A caller's
  pipe can arrive as a stray copy too, not only as standard output.

## Build and test

- GitHub Actions is off for this repo. Run `cargo fmt --check`, `cargo clippy` and the
  tests locally before every push.
- On miti-b550 Rust is not installed system-wide. A toolchain lives in the ignored
  `.tmp/tools` (`. .tmp/tools/env.sh` in Git Bash): `x86_64-pc-windows-gnu` plus
  w64devkit, which needs an empty `libgcc_eh.a` next to its `libgcc.a`.
- ureq 3 routes every request through one proxy taken from
  `ALL_PROXY`/`HTTPS_PROXY`/`HTTP_PROXY`, so `cargo test` fails on the
  loopback fixture when any is set. Clear them before testing.
- Keep the SDK root path short for Google's binaries; do not rely on the
  long-paths registry setting.
- Downloads: allow `github.com`, `release-assets.githubusercontent.com` and
  `objects.githubusercontent.com` (release assets redirect there).
  `dl.google.com` supports `Range` and `ETag`; repository `<url>` values are
  relative to the XML's directory.
