# Codebase gap against the "as good as MuMu/BlueStacks" goal, 2026-12-23

"Read" means I read the source or file. Nothing was built, installed or booted for this report.

## Conclusions

1. **A fresh `mtp sdk install` should fail today.** The manifest pins emulator 37.2.13. Google's live XML now lists only 37.3.10 on channel-0 (and 37.4.5 on channel-2). The code refuses an unlisted pin before it shows any license. I read the code and the live XML, but did not run the install.
2. **Most of the Rust is reusable, but the policy around it is Google-specific.** Download, hashing, safe extraction, locking, leases and atomic files carry over. The manifest schema, source allow-list, license ids and root layout do not.
3. **No Rust code runs an emulator yet.** The launch knowledge is in the PowerShell spike scripts.
4. **The new goal conflicts with three layers of the plan:** the product scope, the engine decision, and license rule 4 ("app testing only"). The third comes first: playing third-party games on Google's packages is hard to fit under SDK License §3.1, so the user has to decide it.
5. **Smallest slice:** `mtp run <apk>`, which opens Google's stock window with an x86_64 game installed and started. It needs two new crates and no daemon, gRPC or GUI. Key mapping comes in a second step.
6. **Build on a GitHub Actions Windows runner, and run the binaries on the dev host.** The repo is public and Actions is enabled, but no workflow exists. The runner can't be relied on for emulator, GPU or input tests.

## 1. What is reusable

Line counts: `mtp-sdk` 5,421, `mtp-cli` 568, `pin-update` 513, tests about 5,300. Last recorded run: 232 offline tests passed (`.tmp/evidence/phase2/final-review-tests.txt`).

| Module (`crates/mtp-sdk/src/`) | Any engine? | Tied to Google by |
| --- | --- | --- |
| `download.rs`, `hash.rs`, `event.rs`, `windows.rs` | Yes | Nothing important |
| `archive.rs` | Yes | Assumes one top-level folder; expansion ratio capped at 8 (`:32-39`), which a sparse disk image could exceed |
| `fsutil.rs` | Yes | Nothing; Windows-only by design (`:5`) |
| `home.rs` | Mostly | Layout names `sdk/` and `tools/magisk/` |
| `store.rs` leases, records, checks | Mostly | `emulator_exe()`, `system_image_dir()`, the empty `platform-tools` rule (`:24`, `:248-262`) |
| `source.rs` | Mechanism yes | Fixed host list (`:32-42`) |
| `license.rs` | Mechanism yes | Two hard-coded ids (`:21-23`) |
| `install.rs` | Partly | The gate, the XML checks and Magisk are wired in (`:518-655`, `:1234`) |
| `manifest.rs` | Rework | Requires `channel-0`, `android-sdk-license`, a `dl.google.com` prefix, SHA-1, and a Magisk entry (`:193-270`) |
| `repository.rs`, `magisk.rs`, `tools/pin-update` | No | Google XML and Magisk only |

Another engine needs a manifest schema 2: a source kind per package (Google XML, or a GitHub release with SHA-256), a license id per package, and optional Magisk.

**Other Google images.** The android-36 `google_apis` and `google_apis_playstore` x86_64 images (both revision 7) are channel-0 under plain `android-sdk-license`, so `validate` would accept them. Source: [google_apis XML](https://dl.google.com/android/repository/sys-img/google_apis/sys-img2-3.xml) and [playstore XML](https://dl.google.com/android/repository/sys-img/google_apis_playstore/sys-img2-3.xml), read 2026-12-23. Whether those API 36 images still translate ARM code is **not verified here**.

**Spike scripts.** `start-instance.ps1`, `spike-env.ps1`, `new-avd.ps1`, `stop-instance.ps1` and `apply-identity.ps1` specify flags, environment, ports, AVD files, process-tree ownership and `resetprop` order. The process rules (explicit stdio, PID plus path check, never pick another port) apply to any engine; the rest is Google-only.

**The old packages are gone.** `.tmp/avd` and `.tmp/mtp-sdk/sdk` are empty; `.tmp/sdk` is missing. Logs, license records and a working `mtp.exe` (`.tmp/mtp-bin/bin/`) remain. A new boot needs about 1.3 GB downloaded again.

**Older design worth recovering.** Commit `6bda00d` holds a detailed phase for a direct ADB client (`phase-03-mtp-adb-client.md`), wanted whatever the engine.

## 2. Effect on the plan

Sections are in `plans/261101-1256-mtplayer-engine/plan.md` unless a phase is named.

### Recorded user decisions a gaming goal would reverse

| Decision (where) | Suggestion | Status |
| --- | --- | --- |
| "Keymapping and macros are not required" (Decisions taken, first bullet; Non-goals 1) | Add key mapping and gamepad | Reversed by the new goal |
| "v1 runs x86_64 apps only" (Decisions, third bullet; Non-goals 6; criterion 7) | Need some ARM route, since many games ship ARM code only | Effectively reversed; the method is open |
| `default` image without GMS (Decisions, session 4; Constraints "No Google Play or GMS"; Non-goals 2) | Allow a Play or Google APIs image | Open; user decides |
| "No proprietary ARM translator" (Constraints) | Keep the ban on shipping one; decide whether using Google's inside its own image is allowed | Open |
| "No source builds" and "stock engine" (Decisions, session 4) | Do not reverse for the first slice; reopen only if stock limits block the goal | Keep for now |
| "No image changes", root by `adb root` (Decisions, session 4) | Keep for Google files. Play images are user builds, so `adb root` and runtime `resetprop` identity would probably be lost there (inference) | Conflict to surface |
| "App testing only" (Constraints, license rule 4; README license section) | Playing games is not app development | **Must be decided first** |
| No MuMu benchmark (session 5, decision 6; `CLAUDE.md` hard rules) | "As good as MuMu" has no measure without one | Only the user can reopen it |
| Native emulator window, no embedding (Phase 6, Display) | Own player window, for the key overlay | Plan text, not a logged user decision |

### Acceptance criteria

| Criterion | Verdict |
| --- | --- |
| 1 boot times | Keep; measured figures already pass on the first host |
| 2 instance counts | Keep, move later. 2 GB guests are probably small for games (inference) |
| 3 within 10% of the stock emulator | **Invalid as a goal.** It proves MTPlayer adds little overhead, not that games play well. Replace with frame rate, frame-time and input-latency targets on named games |
| 4 cloning and identity, 5 root | Keep, lower priority |
| 6 testing tools | Keep install, screenshots and files early; the rest moves later |
| 7 ARM-only refusal | Keep the check, change the outcome once an ARM route exists |
| 8, 9 uninstall, licenses | Keep |
| Missing | Key mapping, gamepad, audio, full screen, app compatibility list, sign-in and Play policy |

### Phases

| Phase | Verdict |
| --- | --- |
| 1 spike | Boot, isolation and instance results stand. Task 5 must be redesigned around games; task 6 becomes more important |
| 2 provisioning | Keep. Not done: re-pin first |
| 3 engine fork | Stays deferred, but "When to start it" needs new triggers: ARM support, frame pacing, input latency |
| 4 daemon | **Split.** Launcher and `mtp-adb` move first; daemon, clone, batch and identity move after a playable slice |
| 5 testing tools | APK install and the ABI check move forward; bundletool, GPS and sensors move back |
| 6 GUI | Split into a player window (early) and a manager (later). Tauri suits only the manager |
| 7 packaging | Keep. "Uninstall MuMu" should depend on the new game criteria |

The 17-25 week estimate covers none of the added scope.

## 3. Pending gates

| Gate | Still matters? |
| --- | --- |
| Interactive license prompt check (Phase 2, "The check left for the user") | Yes, but **it cannot pass as written**. It uses `cargo run`, and Rust is not installed. It also expects exit 3 after both texts, while the pin check runs before the first text (`install.rs:578-596`, `:1234-1243`), so it should exit 5. Re-pin, then use a built `mtp.exe` |
| Boot re-measure with WSL2 and Docker (session 5, decision 2) | Low value. The named Ubuntu distro is gone (`wsl -l -v` lists only `docker-desktop`), so ask the user to restate or drop it |
| Stock baseline benchmark (Phase 1 task 5) | Yes, reshaped: run real games, not only `fio` and a synthetic score. This is the go/no-go for the stock engine |
| ABI check (Phase 1 task 6) | **Most important gate.** Change the input from work APKs to the games the user wants to play |
| §3.2 confirmation (`BACKLOG.md`) | Yes, and add the §3.1 question about playing |

## 4. Smallest vertical slice

**Outcome:** `mtp run game.apk` boots one instance, installs the game, starts it, and the user plays with the mouse in the emulator's own window.

**Test app:** Shattered Pixel Dungeon v4.0.4 (GPL-3.0). I listed the release APK: it contains `x86_64`, `x86`, `arm64-v8a` and `armeabi-v7a` libraries, so it needs no translation. [Release](https://github.com/00-Evan/shattered-pixel-dungeon/releases/tag/v4.0.4). It proves the pipe, not demanding 3D or ARM support. The §3.1 question applies here too.

**Step 0: unblock**

- `packages/manifest.json`, `LICENSES.md` and the embedded-pin test in `manifest.rs`: move to emulator 37.3.10 (`emulator-windows_x64-16970787.zip`). `mtp --manifest <file>` already accepts a new pin file, so the existing `mtp.exe` can try it before any rebuild. Recheck the `CLAUDE.md` traps, found on 37.2.13.
- `.github/workflows/windows.yml`: see section 5.

**Step 1: play in the stock window**

| Crate | Files | Interface |
| --- | --- | --- |
| `crates/mtp-engine` (new) | `lib.rs`, `goldfish.rs`, `avd.rs`, `process.rs`, `ports.rs` | `trait Engine { fn start(&self, spec: &InstanceSpec) -> Result<Running>; }`; `Running { pid, created_at, adb: SocketAddr }` |
| `crates/mtp-adb` (new) | `wire.rs`, `device.rs`, `stream.rs`, `install.rs` | `Device::connect(addr)`, `shell(cmd) -> Output`, `install(&Path)` |
| `crates/mtp-sdk` (existing) | `apk.rs` (new) | `native_abis(&Path) -> Vec<Abi>`, from zip entry names |
| `crates/mtp-cli` (existing) | `run_cmd.rs` (new) | `mtp run <apk> [--name N]` |

Flow: `Home::sdk_root()` and `SdkRoot::lease()` (both exist), write the AVD files as `new-avd.ps1` does, start with the flags and environment of `start-instance.ps1`, wait for `sys.boot_completed`, check ABIs, install, start the launcher activity.

Shortcuts that keep it small:

- **No gRPC.** Use a cold boot with `-no-snapshot` (median 23.8 s in the spike), which avoids the "wait 90 s before saving" trap. Closing the window ends the instance.
- **No ADB authentication.** The spike recorded `ro.adb.secure: 0` on this image (`.tmp/evidence/spike0-adb-checks.txt`). A Play image will probably need it.
- **No `adb.exe`**, consistent with the plan. A direct connection to the emulator's adb port with no adb server running is expected to work, but was **not tested** by the spike.
- **No daemon.** This relaxes Phase 4's rule that only the daemon starts emulators; the daemon later calls `mtp-engine`.

**Step 1 done when:** one command reaches a playable game with sound, a second run keeps the save file, and no process is left after the window closes.

**Step 2: own window and key mapping**

- `crates/mtp-control`: gRPC client for `EmulatorController`.
- `crates/mtp-player`: a native window, `video.rs`, `input.rs`, `keymap.rs`, with one JSON key map per package.

The proto offers `sendTouch`, `streamInputEvent`, and `streamScreenshot` with an `MMAP` transport; its comment warns that mmap "can result in tearing" ([`emulator_controller.proto`](https://android.googlesource.com/platform/external/qemu/+/refs/heads/emu-master-dev/android/android-grpc/services/emulator-controller/proto/emulator_controller.proto); read on the source branch, so confirm the shipped version in `<sdk>/emulator/lib/`). Raw 1080x2400 RGBA at 60 fps is about 620 MB/s, so plain gRPC frames are unlikely to be good enough for games.

Measure this before building the player. If it is too slow, try a transparent overlay above the stock window that sends touches over gRPC. If both fail, that is evidence for reopening Phase 3.

## 5. Building without installing Rust

Host: no `cargo`, `rustc`, `cl` or `clang` on `PATH`; Docker Desktop is installed but stopped.

**Native dependencies** (from `Cargo.lock` and crate sources):

- `ring` 0.17.14, through `ureq` and `rustls`, is the only one that needs a C compiler. Its published crate ships pre-assembled x86_64 Windows objects, so NASM is not needed (read in its `build.rs:340-358` and `pregenerated/`).
- The other crates need no C library.
- Planned: `tonic`/`prost` normally need `protoc` at build time; committing generated code avoids that. Tauri officially supports only the MSVC target.

| Route | Existing crates | Later Tauri | Cost and catch |
| --- | --- | --- | --- |
| **GitHub Actions `windows-2025`** (recommended) | Should build unchanged: [runner image](https://github.com/actions/runner-images/blob/main/images/windows/Windows2025-Readme.md) lists Rust 1.100.1 and VS 2022; the repo needs 1.89 | Yes | [Free for public repos](https://docs.github.com/en/billing/concepts/product-billing/github-actions). Slow edit loop. Needs commits pushed, which the user must allow |
| **Docker with `cargo-xwin`** | Expected to work; its clang-cl compiles `ring` | Possible; Tauri calls cross-compiling a ["last resort"](https://v2.tauri.app/distribute/windows-installer/) | Image is about 1.7 GB compressed. [Using it accepts Microsoft's license](https://github.com/rust-cross/cargo-xwin), so the user must agree first |
| **Docker with mingw** (`x86_64-pc-windows-gnu`) | Expected to work; GCC compiles `ring` | Not officially supported | [No MSVC licensing](https://doc.rust-lang.org/rustc/platform-support/windows-gnu.html); a different ABI from the release build |
| **Portable toolchain in `.tmp/`** | Expected with Rust's gnu build plus [llvm-mingw](https://github.com/mstorsjo/llvm-mingw/releases) (about 190 MB zip) | Not officially supported | Fastest loop, but still puts Rust on the host. **Ask the user** whether this breaks their choice |

"Expected" means inferred from dependencies; no route was built.

**Recommendation.** Use Actions for formatting, clippy, the 232 tests and an `mtp.exe` artifact, then test that artifact on the host against the real emulator. If that loop is too slow, add the mingw container, which needs no license acceptance.

**Cross-built tests have a path trap.** Tests bake in `env!("CARGO_MANIFEST_DIR")` and `env!("CARGO_BIN_EXE_mtp")` (`crates/mtp-cli/tests/cli.rs:10,20`, `fsutil.rs:342,358`). Built in a container, these hold Linux paths, so on Windows the CLI tests would not find `mtp.exe`, and others could create folders at the drive root. Read the paths at run time before running cross-built tests on the host. Wine is a weak substitute, because tests use junctions and Windows share modes.

**What none of these routes can test:**

- WHPX boot. GitHub calls nested virtualization ["not officially supported"](https://docs.github.com/en/actions/concepts/runners/github-hosted-runners).
- The RTX 3060 or GTX 1660 driver path, frame pacing, audio and input latency.
- Multi-instance memory use or the interactive license prompt.
- An install of Google's packages in CI, since a workflow must not accept the license for the user.

These stay as host tests. `mtp-adb` and `mtp-control` can use fake loopback servers in CI, as `tests/support/http.rs` does for downloads.

## Order of work

1. User decides the §3.1 question and names five to ten games.
2. Check those APKs for x86_64 libraries, which sets the ARM decision.
3. Add the CI workflow and re-pin.
4. Build Step 1, then measure real games and the Step 2 frame path.
5. Only then decide whether to stay on the stock engine.

## Unresolved questions

1. Is playing third-party games on Google's SDK packages acceptable to the user, given §3.1, or must gaming use another engine and image?
2. Which games define "as good as", and may MuMu be measured as the reference?
3. Does a portable toolchain under `.tmp/` count as installing Rust? May CI commits be pushed?
4. Do the android-36 `google_apis` images still run ARM code, and does `adb root` work on them?
5. Is `streamScreenshot` with `MMAP` fast enough, and do the 37.2.13 traps still hold, on 37.3.10?
