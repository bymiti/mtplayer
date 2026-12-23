# Engine, guest image and license choices for a consumer-grade player

> A later check refuted or corrected some claims here. The
> [corrections in the plan](../261223-1809-mtplayer-player-parity/plan.md#research)
> override this report.

Date: 2026-12-23. Builds on the [engine stack](researcher-261101-1241-android-emulator-engine-stack.md), [gates spike](spike-261101-1629-image-and-engine-gates.md), [stock emulator spike](spike-261101-1700-stock-emulator-gates.md) and [license](research-261101-1652-android-sdk-license-for-mtplayer.md) reports. Not legal advice. Nothing was installed, built or booted.

Evidence labels: **[measured]** by this repo; **[source]** I read code, a license or a package index; **[docs]** official or project documentation; **[self-reported]** a project's own test numbers, not reproduced here.

## 1. Conclusions

1. **Google's emulator binary and SDK images do not fit a consumer game player.** §3.1 grants use "solely to develop applications for compatible implementations of Android". Playing games is not that, and §3.4 bars any other purpose. Having each user download and accept does not help: it solves redistribution, not purpose. The old plan's license position holds only for app testing.
2. **The blocker recorded on 2026-11-01 now has a way round.** The old plan said every license-clean image needs an AOSP source build. Desktop Subsystem for Android (DSA) instead repacks Google's public Cuttlefish CI output, re-signs it with its own keys, and publishes Android 16 and 17 images. Its image README says "without building AOSP".
3. **An open ARM64 translator now exists.** Digitalis (Apache-2.0) adds an ARM64 backend to AOSP Berberis. The November finding "riscv64 only, not usable for ARM" is out of date. It runs 64-bit ARM only.
4. **Two pairings have evidence, and neither is both clean and mature:**
   - Fork of Google's open emulator + Google's SDK image (ModAVD): the best game evidence, but the image breaks §3.1.
   - crosvm + gfxstream + CI image + Digitalis (Oh-My-ArknightsEmu): clean parts, but one author, one game, no product layer.
5. **Recommendation:** target *an open engine on WHPX with gfxstream + a repacked CI image + Digitalis*. Before committing, run one spike to choose the engine: the next-generation AOSP emulator or crosvm. Keep the stock emulator only as an app-testing mode or a benchmark baseline.
6. **Google Play cannot be licensed for this product.** Ship without it. microG or user-installed Google apps can be opt-in add-ons with stated risk.

## 2. Does Google's SDK fit a game player?

Read directly from the [Android SDK License](https://developer.android.com/studio/terms) on 2026-12-23 **[source]**:

| Clause | Wording | Consumer player |
|---|---|---|
| 1.1 | SDK "specifically including the Android system files, packaged APIs, and Google APIs add-ons" | System images are covered |
| 3.1 | License "to use the SDK solely to develop applications for compatible implementations of Android" | **Does not fit.** A player's user develops nothing |
| 3.2 | "You may not use this SDK to develop applications for other platforms (including non-compatible implementations of Android) or to develop another SDK" | Not the main obstacle, but it gives no permission either |
| 3.3 | "Google reserves all rights not expressly granted to you" | Silence is not permission |
| 3.4 | "You may not use the SDK for any purpose not expressly permitted"; "you may not copy (except for backup purposes), modify, adapt, redistribute, decompile, reverse engineer, disassemble, or create derivative works" | **Does not fit**, and also bars patched or bundled images |
| 3.5 | Open-source components "are governed solely by the terms of that open source software license" | **The way out for the engine:** build or ship it from source under its own licenses |

Points that do not change this:

- **§7.1** mentions using the SDK "to run applications developed by a third party". It disclaims Google's responsibility for those apps. It does not widen §3.1.
- **§3.5** could arguably cover the stock emulator binary, which is mostly open source. That is an argument, not a safe product basis. It does not cover closed parts of images, such as Google apps and `libndk_translation`.
- **No enforcement was found** in the November research. That is tolerance, not permission.
- [Open Mobile Emulator](https://github.com/115dkk/Open-Mobile-Emulator/blob/main/docs/KNOWN_LIMITATIONS.md) reached the same reading: "Running games is outside that scope".

**Preview packages are worse.** Google's prebuilt next-generation engine (`emulators;latest`, 37.1.12) is dev channel under `android-sdk-preview-license` ([repository XML](https://dl.google.com/android/repository/repository2-3.xml)) **[source]**. The old plan's stable-only rule excludes it. The stable `emulator` package is now 37.3.10; the plan pinned 37.2.13.

## 3. Engine comparison

"Coexists" means it runs with Hyper-V, WSL2 and Docker on.

| | Stock emulator + SDK image | Fork of open emulator source | Upstream QEMU + WHPX | crosvm on Windows | WSL2 (Cuttlefish, Waydroid, redroid) |
|---|---|---|---|---|---|
| GPU path | gfxstream | gfxstream | virgl (GL); Venus only in a fork | gfxstream + ANGLE | Mesa Dozen over D3D12 |
| GLES / Vulkan | 3.x / yes | 3.x, 3.2 optional / yes | GL only in practice / fork only | 3.1+ shaders seen / yes | 3.2 / 1.2-1.3 on Dozen |
| Coexists | Yes [measured] | Yes, same WHPX | Yes | Yes, WHPX | Yes, needs nested virtualization |
| Cold boot | 23.8 s median; first boot 60-66 s [measured] | 21 s on one old instance [self-reported] | No figure found | 22.5 s [self-reported] | No figure found |
| Build cost | None | About 90 GB free, VS Build Tools, Bazel | MSYS2; small | MSVC, LLVM, CMake, Rust | None to use; may rebuild the WSL kernel |
| Engine license | SDK License | GPL-2.0 + Apache-2.0 | GPL-2.0 | BSD-3-Clause | Mixed |
| Consumer use | **No** | Yes | Yes | Yes | Yes, image-dependent |

### 3.1 Fork of the open emulator source

[ModAVD](https://github.com/ModAVD/ModAVD) proves this route is feasible. It started on 2026-10-18 and has mainly one contributor.

- It ships its own Windows builds of both the classic and next-generation (QEMU 11) engines, with a full source bundle beside each release. The current package is 337 MB.
- **Build cost is lower than our estimate.** The [build page](https://modavd.github.io/en/develop/build) gives about 11.6 GiB of source and 15 GiB of cache for the new engine, with about 90 GiB free as a reference. Our spike estimated 75 + 35 GB. The classic engine is far larger: 64 GB of source plus 45 GB per debug build.
- **Game results [self-reported]** ([games](https://modavd.github.io/en/develop/testing), [test results](https://modavd.github.io/en/develop/test-results)), on a 7950X3D and RTX 4070 SUPER at 720p:
  - Classic engine: Arknights about 61 fps, Honkai: Star Rail about 54, Endfield about 43.
  - New engine, Arknights only: median 60.9, 1% low 27.8.
- That host is much faster than ours. Intel CPUs, AMD and Intel GPUs, and 16 GB machines are its least tested configurations.
- **The catch:** it downloads Google's Play image under the SDK License and relies on Google's closed translator. We can reuse the engine approach, not the image.

New-engine limit from our spike **[source]**: host GPU is wired only for API 37 and above. Choosing it means Android 17, not 16.

### 3.2 crosvm on Windows

Our November report ranked this low because upstream documentation called the Windows flags possibly non-functional. [Oh-My-ArknightsEmu](https://github.com/long45343/Oh-My-ArknightsEmu/blob/main/PROGRESS.md) now reports it working **[self-reported]**:

- Cuttlefish CI images for Android 13, 15, 16 and 17 boot to the desktop with accelerated GLES and Vulkan.
- Arknights combat averages 57.5 fps on Android 17 with Digitalis.
- It needed timer, audio, networking and gfxstream patches.

Caution: the repository is under three weeks old, has one star, and is GPL-3.0. It says the cleaned-up scripts and builds have not been re-tested on a live boot. Treat it as evidence of feasibility, not a dependency; copying its code brings GPL-3.0 obligations.

### 3.3 Upstream QEMU with WHPX

- **virgl works on Windows, GL only.** Open Mobile Emulator ships QEMU 11.1.1 with virglrenderer 1.3.0 and says Vulkan-only games are unsupported. Its evidence is from an NVIDIA host.
- **Venus on a Windows host exists only in a fork.** [WINQ-EMU](https://cmspam.github.io/winq-emu/) claims it, calls itself alpha, and targets desktop Linux. I found no Android result.
- **gfxstream:** I found no working integration for stock QEMU on Windows. The nearest is Google's own QEMU 11 fork (3.1).
- [ZEROSAIL](https://github.com/Benthic-Systems/ZEROSAIL), a Rust supervisor over QEMU and Bliss OS, reports failing its 30 fps goal for Fate/Grand Order (p90 60.2 ms per frame) **[self-reported]**.

Easiest to package, weakest for modern games.

### 3.4 WSL2 and Hyper-V

- **Waydroid/redroid:** [Waydroid](https://docs.waydro.id/faq/get-waydroid-to-work-through-a-vm) sends NVIDIA users to software rendering. I found no working accelerated setup on NVIDIA in WSL2, and no redroid evidence. Not viable.
- **Cuttlefish in WSL2:** [Ika](https://github.com/DesktopECHO/ika/blob/main/GRAPHICS.md) runs LineageOS 23.2 this way using its own patched Dozen. It documents missing Dozen features, GPU hangs on a Radeon 780M, nested virtualization, and sometimes turning off Virtualization-based Security on AMD. Too fragile for consumers.
- **Direct Hyper-V (HCS), no WSL:** [DSA](https://github.com/thisisthepy/desktop-subsystem-for-android) (Apache-2.0) creates the VM through the Host Compute System and remotes Vulkan with gfxstream to the host driver. Its licensing is the cleanest I found, but it needs an administrator-level service, is built around one window per app, and I found no game benchmark.

### 3.5 GPU vendors

| Vendor | What the evidence supports |
|---|---|
| NVIDIA | Best covered: our stock-emulator boot, ModAVD, Open Mobile Emulator |
| Intel | DSA traces on Arc; WINQ-EMU on a B580; past stock-emulator black-screen fix |
| AMD | **Weakest.** No Windows game result found |

Both our hosts are NVIDIA, so AMD and Intel support cannot be verified in-house.

## 4. Guest images

| Image | Available ready-made | Boots on | May we redistribute? |
|---|---|---|---|
| **Cuttlefish CI** (`aosp_cf_x86_64_only_phone`, Android 16/17) | Yes, ci.android.com | crosvm on Windows [self-reported]; HCS after DSA's changes. **AEMU: untested** | Yes in principle: AOSP licenses, plus GPL kernel source. No separate terms were found on the CI site |
| **DSA images** (16, 17) | Yes, about 1.5-1.8 GB, with Digitalis | DSA's own host only; launcher and SystemUI removed | Apache-2.0 plus listed parts. Use the recipe, not the image |
| **Google SDK images** | Yes | AEMU | **No** (§3.4) |
| **Bliss OS 16.9.7** (Android 13) | Yes, old | QEMU + virgl | **No** as shipped: contains a closed translator, and Google apps in some builds |
| **Bliss 18 self-build** (Android 15) | Open Mobile Emulator publishes one, no translator | QEMU + virgl | GPL-3.0 or commercial license, per [Bliss](https://docs.blissos.org/legal/licensing) |
| **LineageOS via Ika** (Android 16) | Yes, about 1.4 GB, Linux packages | crosvm in WSL2 | Unclear: I found no LICENSE file at the usual path |
| **Waydroid** | Yes | Linux container only, not a VM image | [GPL-3.0 or commercial](https://waydro.id/licensing.html); vanilla only |
| **BlueStacks images** (via OpenStacks) | From BlueStacks' servers | Patched QEMU | **No.** Avoid |

**The no-build image recipe.** DSA's [image README](https://github.com/thisisthepy/desktop-subsystem-for-android/blob/develop/subsystems/dsa/guest/image/README.md) and `fetch.sh` **[source]** pin a CI build number and SHA-256 values, download `target_files` and `otatools`, change files, re-sign and lay out the disk. This needs Linux tools (WSL2 works) and a few GB, not a 250 GB AOSP tree. For comparison, Open Mobile Emulator measured 250 GB disk, 48 GB RAM and 4-6 hours for a full tree build, which exceeds our dev host.

Two obligations follow. CI builds use public test keys, so we must re-sign with private ones. And CI artifacts get deleted, so inputs must be mirrored the day they are pinned.

**ARM apps.** [Digitalis](https://github.com/DigitalisX64/digitalis) publishes prebuilt bundles of about 7 MB for Android 16 and 17. No open 32-bit ARM translator was found, so older 32-bit games will not run. MuMu-level compatibility is unproven.

## 5. Google Play

| Option | Verdict |
|---|---|
| Ship Google apps | **No.** Google states GMS "is only available through a license with Google" ([page](https://www.android.com/gms/)). Waydroid's licensing page says generic platforms are not eligible |
| SDK Play images | Technically the best Play support. Same §3.1 problem, and no redistribution |
| User installs Google apps | What DSA does: ships none, downloads a public package only on request, after showing source and terms. This lowers our distribution risk but does not license the user's copy |
| Device registration | Google runs a page for uncertified devices. It can allow sign-in; it does not grant certification |
| microG | Open source and redistributable; needs signature spoofing in the image, which our own image allows. At best Basic integrity, sometimes failing |
| Aurora Store | GPL-3.0. Likely conflicts with Google Play's terms, and puts accounts at risk. Do not bundle or promote |

**Play Integrity:** expect Device and Strong verdicts to fail with every option. Games that enforce them will not run. Do not build bypasses: [Play's terms](https://play.google.com/intl/en_us/about/play-terms/) forbid helping others "circumvent, disable or defeat any of the security features". Full Play parity is not a realistic promise.

## 6. Recorded decisions each suggestion would reverse

All were taken by the user on 2026-11-01. Each needs an explicit new decision.

| Suggestion | Reverses |
|---|---|
| Consumer game player | License rule 4, "App testing only (§3.1)"; non-goal "gaming-oriented UI" |
| Own or forked engine | "Engine is Google's stock prebuilt emulator"; Phase 3 deferral |
| Building that engine | "No source builds"; also needs Visual Studio tools and, for crosvm, Rust on some build machine |
| Repacked CI image | "Image is `android-36;default`" and "no image changes". Not the AOSP no-build rule |
| Shipping engine and image | "It distributes no GPL engine, kernel or Magisk binary" |
| Next-generation engine | "Android 16 (API 36)", since it needs API 37 |
| Digitalis | "v1 runs x86_64 apps only"; non-goal "ARM translation in v1" |
| Optional Google apps or microG | "No Google Play or GMS" |
| HCS instead of WHPX | "WHPX only"; and criterion 8, no extra admin steps |

## 7. Suggested next step: one engine spike

Goal: the same repacked Android 17 CI image, with Digitalis, on both candidates.

1. **Next-generation emulator.** Its unknown is whether a Cuttlefish image boots at all: the engine expects goldfish vendor files. A prebuilt open engine, such as ModAVD's, could answer this without building.
2. **crosvm + gfxstream.** Its unknown is whether the published results reproduce, and on Ryzen 5800X/RTX 3060 and i5-9600K/GTX 1660.

Measure cold boot, frame rate and 1% low in two ARM64 games, memory per instance, and GPU errors.

- If the first boots, prefer it: it brings snapshots, sensors and Google's upstream maintenance.
- If not, choose crosvm, or accept one AOSP goldfish build on a rented machine. Digitalis already has a `sdk_phone64_x86_64_digitalis` target for that.

Disk is tight. With 102 GB free on C: and 83 GB on D:, only one engine tree fits, and the 90 GB reference fits C: alone.

## 8. Not verified

- No third-party project was run; their numbers are self-reported.
- Whether a Cuttlefish image boots on the next-generation emulator.
- Whether Google places separate terms on CI artifacts beyond the per-component notices.
- AMD GPU behaviour on Windows for any open engine.
- Digitalis compatibility across popular games, and with anti-cheat.
- Legal conclusions: get a lawyer before a public release.
