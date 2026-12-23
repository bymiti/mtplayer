# Open-source Android-on-PC survey

> A later check refuted or corrected some claims here. The
> [corrections in the plan](../261223-1809-mtplayer-player-parity/plan.md#research)
> override this report.

Date: 2026-12-23. Method: GitHub search API (15+ queries), source and docs at `HEAD`, release asset listings, web search. Nothing was installed, run or cloned.

Evidence labels: **[src]** I read code, patches or a release's file list. **[docs]** I read the project's own docs or test records. **[claim]** README statement only. No performance or compatibility result here was reproduced by me.

## Conclusions

1. **Three facts behind the old plan have changed.**
   - *An open ARM64 translator exists.* [Digitalis](https://github.com/DigitalisX64/digitalis) adds an ARM64 backend to AOSP's Berberis. The November report's "Berberis is riscv64 only" is still true of upstream, but no longer of the field.
   - *Cuttlefish images boot on Windows.* openWSA records Google's prebuilt `aosp_cf_x86_64_only_phone` (Android 17) reaching `sys.boot_completed=1` on crosvm/WHPX in 42-56 s, with Vulkan and GLES on the host GPU ([record](https://github.com/Xtopia5616/openWSA/blob/main/docs/status/2026-11-28-m2-cuttlefish-whp.md)) [docs]. The August red-team report called this the question v1 stood on.
   - *The next-generation emulator source is public.* AOSP branch [`emu-main-next`](https://android.googlesource.com/platform/external/qemu/+refs/heads/emu-main-next) resolves, and ModAVD ships a patched Windows build of it. This answers open question 1 of the November engine report.
2. **No project found matches MuMu or BlueStacks.** None publishes a head-to-head benchmark. The best game evidence is ModAVD's. The best desktop integration is WSA-Next's and DSA's.
3. **The field splits into four lanes:** wrap Google's emulator (apkstart, Androidbox, EmuFleet); fork it (ModAVD); own image on another VMM (DSA, openWSA, Serapis); reuse Microsoft's WSA host (WSA-Next and others). A fifth, no-VM lane (Gesher, Andruna) is not useful to us.
4. **Licensing decides the lane for a games product.** Android SDK License §3.1 allows use "solely to develop applications for compatible implementations of Android", and §3.4 forbids redistribution ([terms](https://developer.android.com/studio/terms)). Playing games on Google's emulator binary or images is hard to fit inside §3.1. Open Mobile Emulator [reached the same view](https://github.com/115dkk/Open-Mobile-Emulator/blob/main/docs/adr/0006-guest-image-distribution.md). Popular projects do it anyway, which is not permission. This is my reading, not legal advice.
5. **Suggested direction.** Keep the current stock lane for app testing. Evaluate one clean lane for the new goal: crosvm + gfxstream + an AOSP image + Digitalis. Start with a spike that uses other projects' published binaries, so no build is needed. Use ModAVD as the fallback engine.

### Recorded user decisions each step would reverse

| Suggestion | Decision in `plan.md` it reverses |
|---|---|
| Keymapping, gamepad, macros | 2026-11-01 "Keymapping and macros are not required"; non-goal 1 |
| ARM apps, by any translator | 2026-11-01 "v1 runs x86_64 apps only"; "own ARM translation is a separate plan after v1" |
| Google Play image | Session 4 image choice (`default`, no GMS); non-goal 2 |
| crosvm, ModAVD or an own fork | Session 4 "engine is Google's stock prebuilt emulator" |
| Building crosvm, gfxstream or AOSP ourselves | Session 4 "no source builds" |
| Shipping a GPL engine | "It distributes no GPL engine, kernel or Magisk binary" |
| Games on Google's packages | License constraint 4, "app testing only" |

## RoutineMiku/apkstart (source read)

[Repo](https://github.com/RoutineMiku/apkstart): MIT, JavaScript/Electron, created 2026-10-29, last push 2026-12-15, 13,524 stars, 186 open issues. The v0.6.6 installer shows about 97,000 downloads.

| Question | Finding |
|---|---|
| Which QEMU | **Google's stock Android Emulator**, not its own. [`provision.js`](https://github.com/RoutineMiku/apkstart/blob/main/src/core/provision.js) lines 31-42 read Google's repository XML, with `emulator-windows_x64-16847572.zip` as fallback [src]. The "self-owned QEMU runtime" tagline is misleading |
| Guest image | `google_apis_playstore/x86_64-34_r14.zip`, Android 14 with Play (lines 39-42, 93) [src] |
| GPU path | Emulator `-gpu`. The function default is `software`; `host` is tried by hardware, and AMD hosts get `-feature -Vulkan` ([`emulator.js`](https://github.com/RoutineMiku/apkstart/blob/main/src/core/emulator.js) 425, 687, 709-715) [src] |
| ARM translator | Google's `ndk_translation`, already in that image [docs]; an open issue reports arm64 WeChat crashing in it |
| Acceleration | WHPX, or the AEHD kernel driver [src]. Google sunsets AEHD on 2026-12-31 |
| Binary source | First its own GitHub/Gitee release, then dl.google.com [docs] |
| Window | Reparents the emulator's Qt window into its own (`SetParent`) [docs] |

**License problem, confirmed.** The README says releases do not contain Google's system image or QEMU. I listed `ApkStart-runtime-v0.6.7.zip`: it contains `emulator.exe`, `qemu-system-x86_64.exe`, `adb.exe` and `google_apis_playstore/x86_64/system.img.xz` (1.12 GB). Shipping these conflicts with §3.4 as I read it.

**Reuse:** ideas only: double-click APK install, one shortcut and taskbar identity per app, offline orientation detection, idle parking. **Lesson:** the demand is for "open an APK like a Windows program". Its open issues are mostly install, display and startup failures.

I did not read its `build/` scripts (a local tool rule blocked that path). The release workflow and asset list cover the point.

## The most relevant others

### ModAVD: the strongest engine reference

[Repo](https://github.com/ModAVD/ModAVD): 122 stars, created 2026-10-18, pushed today, v0.56.1.

- **Engine:** a real fork. The classic series has 194 QEMU and 117 gfxstream patches in 0.53.0; the new engine has 17 goldfish, 5 QEMU 11 and 6 gfxstream patches ([BASE.md](https://github.com/ModAVD/ModAVD/blob/main/patches/BASE.md)) [src]. Windows zips ship with an 853 MB source bundle.
- **Image:** Google Play Android 17, downloaded from Google after license acceptance, not shipped [docs].
- **ARM:** Google's translator, plus its own AGPL "execution bridge" for hardened games. A [Digitalis build](https://github.com/ModAVD/ModAVDDigitalis) was added this week [src].
- **Games:** on one AMD CPU + NVIDIA PC, the maintainer records Arknights at about 61 fps, Honkai: Star Rail about 54 and Endfield about 43, at 1280×720 with a 60 fps cap, on 0.44.0 ([results](https://modavd.github.io/en/develop/testing)) [docs]. These are classic-engine results.
- **License:** mixed. Docs and tools Apache-2.0; the bridge, manager and CLI AGPL-3.0; patches follow the file they change.
- **Reuse:** gfxstream patches (Apache-2.0) and the test method. The fixes list is a map of what breaks in games: NVIDIA black frames, WHPX clock drift, ASTC textures, memory reclaim. Do not copy the AGPL parts into our Apache-2.0 code.

### DSA (desktop-subsystem-for-android): the closest clean stack

[Repo](https://github.com/thisisthepy/desktop-subsystem-for-android): Apache-2.0, Rust, 105 stars, created 2026-10-15, v1.1.2, pushed today.

- **VMM:** Windows Host Compute System (Hyper-V), not WHPX. VM creation needs administrator rights, so it runs in a service ([`hcs.rs`](https://github.com/thisisthepy/desktop-subsystem-for-android/blob/main/dsa/host/platform/windows/src/hcs.rs)) [src].
- **Image:** its own Android 16/17 build, published with signature and kernel source (`system.vhdx` 1.8 GB, `arm-translation.zip` 10 MB) [src: asset list].
- **GPU:** gfxstream Vulkan, with ANGLE for GLES [docs].
- **ARM:** Digitalis by default; Google's translator is an optional user download. 64-bit only [docs].
- **Google Play:** optional LiteGapps download on the user's machine [docs].
- **Gaps:** no keymapper or multi-instance feature in the README, and no game results.
- **Reuse:** code (Apache-2.0, Rust), especially window management, protocol and the way optional Google parts are fetched. The most license-compatible find.

### openWSA (Xtopia5616): proof of the crosvm lane

[Repo](https://github.com/Xtopia5616/openWSA): 0 stars, one author, created and last pushed 2026-12-10, v0.2.3 bundle 1.3 GB.

- **Engine:** upstream crosvm at a pinned commit plus 29 patches ([list](https://github.com/Xtopia5616/openWSA/tree/main/vmm/crosvm)): display, input, audio, DPI, WHPX synthetic clock and doorbells [src].
- **Image:** own AOSP 17, with Digitalis built from source [docs].
- **GPU:** gfxstream passes Vulkan and GLES 3.2 probes on **one Intel Arc iGPU only**. NVIDIA and AMD are "to be verified" in its [matrix](https://github.com/Xtopia5616/openWSA/blob/main/docs/gpu-compatibility.md) [docs]. Both our hosts are NVIDIA.
- **Compatibility:** the report covers two of its own probe APKs. No real game.
- **License:** GPL-3.0 launcher, BSD-3 crosvm patches, Apache-2.0 image patches.
- **Reuse:** the crosvm patches (BSD-3) and the decision records. Its low adoption means the results have had little outside checking.

### Serapis: second crosvm data point

[Repo](https://github.com/rakamhndra/serapis): Apache-2.0, Rust, 35 stars, v0.4.0-alpha today. It boots the same Cuttlefish CI build on Windows 10 and shows one window per app, with a 30-minute, eight-window soak ([record](https://github.com/rakamhndra/serapis/blob/main/docs/evidence/2026-12-20-m3-acceptance.md)) [docs]. The Windows alpha documents a **2D presenter**, no ARM and no Play. **Reuse:** code, and its image rule: AOSP CI images are for development only, because their redistribution status is unclear ([images.md](https://github.com/rakamhndra/serapis/blob/main/docs/reference/images.md)).

### WSA-Next (wesmar): the best integration, not reusable as a base

[Repo](https://github.com/wesmar/wsa-next): MIT for its own code, C++, 2,474 stars, created 2026-11-22, v0.5.7.

- **Engine:** Microsoft's WSA 2407 host, vendor partition and patched `gfxstream_backend.dll` [docs].
- **Image:** AOSP 15 built from source, with or without Google apps.
- **ARM:** 32-bit through Houdini, 64-bit through Google's `ndk_translation`, patched.
- **GPU:** GLES 3.0 through ANGLE/D3D11. GLES 3.1 and Vulkan are experimental and off by default.
- **Input:** an on-screen keymapper with tap, swipe, WASD, aim and MOBA modes [docs].
- **Limit:** its releases carry Microsoft and Google binaries that the MIT license does not cover, as its README says. **Reuse:** keymapper design and MIT code. **Lesson:** its write-up of why ARM apps fail (JNI hooking, seccomp, app zygote) is the best compatibility checklist found.

### Androidbox and EmuFleet: what our current plan would become

- [Androidbox](https://github.com/Wolklaw/AndroidBox): MIT, Python, 240 stars, v1.23.5. Runs the stock emulator with `-no-window -grpc-use-token`, reads frames with gRPC `streamScreenshot` over an MMAP file, and sends input by gRPC ([source](https://github.com/Wolklaw/AndroidBox/tree/main/androidbox)) [src]. Images are Google Play Android 16, and Android 11 for 32-bit ARM. It has keymapping, gamepads, macros, multi-instance and profiles [docs]. [Notebookcheck](https://www.notebookcheck.net/Tired-of-ads-in-Bluestacks-Nox-MuMu-and-others-I-tried-Androidbox-an-open-source-Android-emulator.1479513.0.html) (2026-12-15) liked it but called performance its main weakness; it gave no numbers.
- [EmuFleet](https://github.com/loruorg/emufleet): MIT, **Rust + Tauri**, 1 star, created 2026-12-19. Same engine; SDK installer, cloning, multi-instance sync, macros, game controls and an MCP server [docs; file list seen]. It overlaps most of our phases 4-6 in our stack.

Both are permissively licensed, so MTPlayer could reuse code instead of writing phases 4-6 from zero. They also mean a plain manager over Google's emulator is no longer distinctive.

### Open Mobile Emulator

[Repo](https://github.com/115dkk/Open-Mobile-Emulator): GPL-2.0, Rust, 4 stars. Custom QEMU 11.1.1 on WHPX with a Bliss OS guest; the translator comes from the Bliss image. **Lesson:** the most careful provenance rules in the field. Its own blob-free Android 15 image has no translator, so ARM-only games do not run on it yet ([limitations in `docs/`](https://github.com/115dkk/Open-Mobile-Emulator/tree/main/docs)).

## Digitalis in detail

| Item | Finding |
|---|---|
| License | Apache-2.0 for the entry and prebuilt repos. The translator repo has no license file GitHub detects; the file I opened carries an Apache-2.0 header [src] |
| Activity | Pushed 2026-12-22; prebuilts for Android 16 and 17 dated 2026-11-23 |
| Coverage | 94.1% of its encoding corpus in the fast tier; no SVE/SME ([doc](https://github.com/DigitalisX64/digitalis/blob/HEAD/docs/unsupported-opcodes.md)) [docs] |
| Apps | Its gate reports 135 of 137 APKs passing; one failure is Clash of Clans' emulator check ([notes](https://github.com/DigitalisX64/digitalis/blob/HEAD/docs/RELEASE_NOTES.md)) [docs] |
| Speed | 1.3× to 6.4× slower than native x86_64 where a reliable baseline exists ([results](https://github.com/DigitalisX64/digitalis/blob/HEAD/docs/benchmark-results.md)) [docs] |
| Limits | arm64 only, no 32-bit ARM. Must be built into the image: openWSA found the prebuilt package failed in an Android 17 build and used source instead [docs] |

I found no comparison with `ndk_translation` or Houdini, and no 3D game frame rates.

## Containers, reference devices and WSA forks

| Project | License / last push / stars | Engine and image | GPU / ARM | Windows | Use to us |
|---|---|---|---|---|---|
| [Waydroid](https://github.com/waydroid/waydroid) | GPL-3.0 / 2026-12-19 / 12,725 | LXC container, LineageOS | Host Mesa / added by [scripts](https://github.com/casualsnek/waydroid_script) with proprietary translators | Only through WSL2 wrappers, all under 10 stars ([example](https://github.com/calm032019/Windroid)) | Design: image update channel |
| [redroid](https://github.com/remote-android/redroid-doc) | No repo license detected / 2026-05-17 / 7,368 | Docker container | Host GPU / extracted translators | [redroid-desktop](https://github.com/abbychau/redroid-desktop): crosvm + WHPX, 0 stars, no license, so its code is not reusable | Lesson |
| [Cuttlefish](https://github.com/google/android-cuttlefish) | Mixed, not checked per file; GitHub detects no single license / 2026-12-22 / 780 | crosvm on KVM, AOSP CI images | gfxstream / none by default | Not officially; works through openWSA and Serapis | Code, and the guest contract |
| Bliss OS / [Android-x86](https://github.com/android-x86) | Mixed; new Bliss tablet tree is AGPL-3.0 or commercial / active | Bare-metal style image; Bliss 20.2 alpha dated 2026-12-04 on [SourceForge](https://sourceforge.net/projects/blissos-x86/) | Mesa, no gfxstream host path found / proprietary | As a QEMU guest | Lesson; Android-x86 itself is dormant |
| [WSABuilds](https://github.com/MustardChef/WSABuilds) | AGPL-3.0 / 2026-09-15 / 19,428 | Microsoft's Android 13 WSA, repacked | D3D / Houdini | Yes | None: Microsoft binaries |
| [WSA-AOSP](https://github.com/Ognisty321/WSA-AOSP) | No license / 2026-12-11 / 40 | WSA host + Android 17 | gfxstream rebuilt, Vulkan 1.4 [claim] / Google's | Yes | Lesson |
| [OpenWsa](https://github.com/Chanyouhi/OpenWsa) (Chanyouhi) | Apache-2.0 / 2026-12-01 / 257 | HCS + Android 15 | D3D11/ANGLE/Vulkan / **Houdini, Magisk and GMS in the release** [claim] | Yes | Lesson; "clean-room" does not cover its blobs |

## No-VM runtimes

- [Gesher](https://github.com/gesher-runtime/gesher): 104 stars, ART and the framework ported to Windows. The license is **proprietary, redistribution prohibited**. Do not copy.
- [Andruna](https://github.com/abaye123/andruna): AGPL-3.0, Rust, alpha. Reports 60 open-source F-Droid apps opening; no Vulkan.

Both state that compatibility is partial. Neither fits a games goal.

Search also returned many "BlueStacks killer" repos with 0-44 stars, few commits and large performance claims. I skipped them.

## What MTPlayer could take

| Source | Kind | What |
|---|---|---|
| DSA, Serapis (Apache-2.0) | Code | Window per app, host-guest protocol, optional-component downloads |
| openWSA crosvm patches (BSD-3) | Code | Windows display, input, audio and WHPX fixes |
| Digitalis (Apache-2.0) | Component | ARM64 apps without Google's blob |
| Androidbox, EmuFleet (MIT) | Code | gRPC display and input, keymaps, macros, sync |
| ModAVD gfxstream patches (Apache-2.0) | Code | Game rendering fixes |
| WSA-Next | Design | Keymapper modes, ARM failure catalogue |
| apkstart | Lesson | APK-first UX; what not to ship |

## Suggested next check

One spike on miti-b550, needing user approval because it runs third-party binaries: start DSA and openWSA's published bundles, then test the RTX 3060 for host-GPU Vulkan, one arm64-only game's frame rate, a second instance, and coexistence with WSL2 and Docker. Stop the clean lane if the GPU path fails on NVIDIA.

## Unresolved questions

1. Does crosvm + gfxstream work and perform on NVIDIA under Windows? No record found.
2. How does Digitalis compare with `ndk_translation` and Houdini in real 3D games?
3. May a tool make each user download AOSP CI Cuttlefish images? I found no explicit terms; Serapis reached the same gap.
4. Does the user accept an Android without Google Play by default, with user-added Google apps as DSA does?
5. Is 32-bit ARM required? Only proprietary translators cover it among the projects read.
6. How does ModAVD build Windows binaries (native or cross-compiled)? I did not read its build page.
7. Will young, mostly single-maintainer projects last? DSA, openWSA and Serapis are all under three months old.

Status: DONE_WITH_CONCERNS
