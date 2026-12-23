# ARM app support on an x86_64 Windows host, December 2026

> A later check refuted or corrected some claims here. The
> [corrections in the plan](../261223-1809-mtplayer-player-parity/plan.md#research)
> override this report.

Evidence labels: **[checked]** = I read the source, file or metadata myself. **[project]** = the project's own measurement or log, not reproduced. **[claim]** = a statement only. **[inference]** = my reasoning. Nothing was run on this PC.

## Conclusions

1. **ARM translation no longer blocks the goal, but the current engine and image decisions do.** An open ARM64 translator now exists: [Digitalis](https://github.com/DigitalisX64/digitalis), Apache-2.0, started in April 2026, built on Google's Berberis. It overturns our earlier finding that no usable free translator exists.
2. **A free Apache-2.0 project can ship Digitalis.** It can't ship `libndk_translation` or Houdini, which is what MuMu, BlueStacks and LDPlayer use.
3. **Google's official images already run arm64 apps** (API 34 and later, `google_apis` and `google_apis_playstore`). Their license covers app development only, so they are legitimate for our old goal and not for a consumer game player.
4. **The `default` android-36 image we pinned has no translator, and the published Digitalis Android 16 bundle probably doesn't match it.** The bundle is built from QPR2; our image is the earlier QPR0.
5. **Performance: good for GPU-bound games, weak for CPU-bound ones.** Digitalis reports about 21% of native on Geekbench 6 and 90% on 3DMark Wild Life Extreme.
6. **"As good as MuMu" is not proven for any open translator.** 32-bit ARM apps, anti-emulator checks and some large games remain gaps.

**Recommendation:** make Digitalis the shipped translator, in an AOSP image that MTPlayer has the right to modify. Before committing, run the gate at the end of this report. If the user won't reverse the "no source builds" and "no image changes" decisions, the honest scope stays "app testing", with ARM through Google's own image.

## State of each translator

| Option | arm64 on x86_64 Android? | Terms | Verdict |
|---|---|---|---|
| Berberis, upstream | No. Only riscv64 has a decoder and JIT | Apache-2.0 | Base only |
| **Digitalis** and forks | **Yes**, arm64 only | Apache-2.0 | **Use** |
| `libndk_translation` | Yes | Proprietary, inside SDK images | User download, app development only |
| Houdini / Intel Bridge Technology | Yes, some builds also 32-bit | Proprietary, paid B2B | Neither ship nor fetch |
| FEX, Box64 | No. They run x86 code on ARM hosts | MIT | Wrong direction |
| Dynarmic | CPU core only, no Android integration | 0BSD | Not a native bridge |
| QEMU user mode | Possible in principle | GPL-2.0 | No current Android bridge found |
| Full arm64 guest under TCG | Not a practical route | GPL-2.0 | Reject |

### Berberis upstream

[checked] On AOSP `main`, [`lite_translator/`](https://android.googlesource.com/platform/frameworks/libs/binary_translation/+/refs/heads/main/lite_translator) holds only `riscv64_to_x86_64`, and `interpreter/` only `riscv64`. An `arm64` folder exists in `guest_state`, but no translator. The newest commit on `main` is from 2025-03-27. I did not inspect the android17 release branches.

### Digitalis

- [checked] It adds an ARM64 interpreter, a fast JIT, an optimizing JIT and 21 proxy libraries. `Android.bp` declares `Android-Apache-2.0`; the translator repo has no top-level LICENSE file.
- [checked] [Prebuilt bundles](https://github.com/DigitalisX64/digitalis_prebuilts/releases) for Android 16 and 17 are about 7.6 MB, dated 2026-11-23. A full build needs about 300 GB of disk, but their CI builds the translator alone on a standard GitHub runner. That avoids a local build on our PCs.
- [checked] Commits continued up to 2026-12-20. Most Digitalis-specific work comes from a handful of people, so continuity is a real risk.
- [project] The [verified list](https://digitalisx64.github.io/apps.html) has 135 apps, including Honkai: Star Rail, Among Us, Subway Surfers and Fate/Grand Order (JP). "Verified" means it launches and runs without a crash, not that a long session was played.
- [project] Clash of Clans is blocked by its anti-emulator check, not by translation. eBay's servers reject the device, even with a native x86_64 build.
- [checked] No SVE/SME support, and [94.1% of sampled encodings](https://github.com/DigitalisX64/digitalis/blob/android16/docs/unsupported-opcodes.md) have fast-JIT coverage. The rest mostly are SVE/SME/FP8, which the project says no Android device exposes to apps.

Downstream users matter because they are closer to our case:

| Project | What it shows |
|---|---|
| [Kemu](https://github.com/kuloPo/Kemu) (GPL-2.0-or-later) | Windows gaming emulator: WHPX, Android Emulator source, own AOSP 16 image, Digitalis. v1.0.0 released 2026-12-14, 821 MB installer |
| [Desktop Subsystem for Android](https://github.com/thisisthepy/desktop-subsystem-for-android/blob/main/dsa/guest/arm-translation/README.md) (Apache-2.0) | Digitalis is the default in its x64 image; Google's translator is an optional user fetch |
| [Oh-My-ArknightsEmu](https://github.com/long45343/Oh-My-ArknightsEmu) (GPL-3.0) | [project] Arknights combat at 57.5 FPS with a 60 FPS cap, using its own Digitalis patches |
| [Refract](https://github.com/MIXIDtheSilly/Refract) (GPL-3.0 plus an extra term) | Installs Digitalis into Google's API 36 emulator image on Windows |

Do not copy patches from the GPL projects into our Apache-2.0 code.

### `libndk_translation` in official images

[checked] I read `build.prop` directly out of the zips on `dl.google.com`:

| Image, x86_64 | ABI list | Native bridge |
|---|---|---|
| `default` 36 (r02), 37.2 (r08) | `x86_64` | `0` (none) |
| `google_apis` 34, 35, 36, 36.1, 37.0, 37.2 | `x86_64,arm64-v8a` | `libndk_translation.so` |
| `google_apis_playstore` 34, 36, 37.2 | `x86_64,arm64-v8a` | `libndk_translation.so` |
| `google_apis` and `playstore` 33 | `x86_64` | `0` |
| `google_apis` and `playstore` 30 | also `x86`, `armeabi-v7a` and `armeabi` | not shown in this file |

So API 30 is the official image with 32-bit ARM, and API 33 has no translation at all. `google_apis` images are `userdebug`; Play Store images are `user`, so `adb root` is unavailable there. Digitalis reports that Google's library is itself a Berberis build with a closed ARM64 back end.

**Terms** [checked, from Google's repository XML]:

- API 34 and later use the plain `android-sdk-license`. §3.1 permits use "solely to develop applications for compatible implementations of Android". §3.4 forbids copying, modifying and redistributing.
- The API 30 and 31 Play Store images use `android-sdk-arm-dbt-license`. It is the same text plus §4.7, which limits ARM execution to "application development and debug only".
- Google's [2020 announcement](https://android-developers.googleblog.com/2020/03/run-arm-apps-on-android-emulator.html) states the same limit for the technology in general.

Several projects extract this library for redroid or Waydroid. Being tolerated is not a license.

### Houdini / Intel Bridge Technology

- [checked] Intel sells it to businesses: royalty per unit, per server core per year, or per monthly active user for PC clients including game emulators. Prices are on request ([Intel](https://www.intel.com/content/www/us/en/developer/topic-technology/bridge-technology.html)). Intel claims 97% compatibility over the top 100 free Play apps.
- **Leaked copies expire.** The build used in Waydroid and WSA stopped working around 2026-09-01 ([WSABuilds hotfix](https://github.com/MustardChef/WSABuilds/releases/tag/Windows_10_2407.40000.4.0_LTS_8), [patch repo](https://github.com/Vvamp/Libhoudini-hpe-14-timebomb-patch)). LDPlayer 14's copy reportedly expired on 2026-11-01 ([patch repo](https://github.com/0o120/LD_Player_14_libhoudini_Expiration_Patch)).
- [project] One Android 17 Houdini build contains `GenuineIntel` checks and failed on an AMD Ryzen even after patching ([issue](https://github.com/Stark869/project-dessert-x86/issues/117)). Our main PC is a Ryzen. This is build-specific: BlueStacks' older Houdini runs on Ryzen.

### Full arm64 guest under TCG

WHPX accelerates only x86 guests here, so every instruction, including the Android system itself, would be interpreted or JIT-translated. [Microsoft's guidance](https://learn.microsoft.com/en-us/dotnet/maui/android/emulator/troubleshooting) says Arm images are unaccelerated and slow. I found no 2026 benchmark. A native bridge translates only the app's own libraries, which is why it wins.

## Performance and compatibility

All figures below are **[project]**.

| Measurement | Result | Source |
|---|---|---|
| Digitalis, Geekbench 6 single / multi | 529 / 1,592, against 2,511 / 7,136 native (21% / 22%) | [Release notes, 2026-08-16](https://github.com/DigitalisX64/digitalis/blob/android16/docs/RELEASE_NOTES.md) |
| Digitalis, 3DMark Wild Life Extreme | 4,903 against 5,458 native (90%) | same |
| Digitalis, native code kernels | 1.3x to 6.4x slower than native, in rows with reliable data | [Benchmarks, 2026-10-19](https://github.com/DigitalisX64/digitalis/blob/android16/docs/benchmark-results.md) |
| PUBG Training Grounds: Google translator on Android 17, against BlueStacks with Houdini | 29.3 against 30.0 FPS, both at the in-game "High" setting | [RustEmuDroid](https://github.com/felipemarques/RustEmuDroid/blob/HEAD/docs/game-testing.md) |
| PUBG lobby and inventory, same pair | 25.2 against 29.6 FPS; first close stalled 1.6 s against 0.17 s | same |
| PUBG on Kemu 0.7.1 with Digitalis | Crashed at startup in one test (build 21718); an earlier test (build 21783) reached 60 FPS in the tutorial | [Record](https://github.com/felipemarques/RustEmuDroid/blob/HEAD/benchmarks/pubg-mobile/windows-kemu-qt-21718.md) |
| Trickcal (Unity, arm64 only), Google translator 0.2.3, QEMU with WHPX | 58 FPS in battle, 2 h 24 min without a crash | [Open Mobile Emulator](https://github.com/115dkk/Open-Mobile-Emulator/blob/HEAD/docs/evidence/M0/metrics.md) |

What this means:

- Steady-state play can match the commercial players. The visible gap is **first-run stutter**, and its cause in PUBG was not isolated. In a separate test, first execution of new ARM code took 1.46 ms on Android 17 against 0.35 ms on BlueStacks.
- The same tester saw BlueStacks reach 59.9 FPS because PUBG offered it a higher frame-rate option. **Device identity and graphics support cap FPS as much as translation does.**
- I found no controlled comparison of Digitalis against Houdini or Google's translator on the same game and PC. That is the most important missing number.

## How MuMu, BlueStacks and LDPlayer do it

- **MuMu: Houdini, in a NetEase build.** A MuMu 12 log shows a `libnb.so` wrapper loading `libhoudini.so`, version `12.0.1_z.Netease_ev4` ([issue](https://github.com/Elvlin/exvius-offline/issues/1)). A second report shows the same wrapper with Houdini 15 on MuMu's Android 15 ([lesson](https://misakanet.org/lessons/zygiskassistant-breaks-mumus-houdini-arm-translation-so-arm64-only-apps-crash-wi/)).
- **BlueStacks 5 (Android 9): Houdini 9.0.7a**, from its initialization log ([RustEmuDroid](https://github.com/felipemarques/RustEmuDroid/blob/HEAD/docs/game-testing.md)).
- **LDPlayer:** announced Intel Bridge Technology on 2026-06-25 ([press release](https://www.gamespress.com/LDPlayer-Improves-Cross-Architecture-Compatibility-With-Intel-Bridge-T)).
- **Google Play Games on PC:** Intel Bridge Technology, on Intel and AMD PCs ([docs](https://developer.android.com/games/playgames/start)). This corrects our 2026-11-01 report, which said Intel only.

These are third-party logs for MuMu and BlueStacks. Neither vendor's contract terms are public; that they license it from Intel is likely but unverified.

## What a free Apache-2.0 project may do

This is a reading of the license texts, not legal advice.

**(a) Ship**
- Digitalis binaries and source, with Apache-2.0 notices. The bundle also contains bionic, ICU, BoringSSL, SQLite and others, so their notices must ship too.
- An AOSP-built image containing it, with per-component notices and the kernel's GPL source.
- Open point: Google says ARM translation "enables the execution of intellectual property owned by Arm". I found no Arm action against Digitalis and no license from Arm either. Ask counsel before any commercial use.

**(b) Have the user download under official terms**
- Google's `google_apis` or Play Store image, unmodified, after the user accepts the license, **for developing and testing apps**.
- MTPlayer must not advertise that route for playing games. The user, not only MTPlayer, would be outside §3.1.
- Fetching the image only to extract the translator into another image (as DSA offers) is copying and modifying under §3.4. I would not do it.

**(c) Neither**
- Houdini from WSA, ChromeOS, Google Play Games or another emulator, or any patched copy. A paid Intel contract is the only clean route, and per-user royalties don't fit a free project.
- `libndk_translation` repackaged or mirrored.

## How common are x86_64 libraries?

**I found no reliable 2026 statistic for popular games, so treat any percentage as unsupported.** What I could check:

- **Popular games** [checked, tiny sample]: Aptoide's metadata gave a usable current ABI list for only six of the 50 games I queried. **One of six included x86_64** (Roblox). PUBG Mobile, Arknights, Azur Lane, EA SPORTS FC Mobile and Dragon Ball Legends listed ARM only. This is weak evidence, because a store may hold only the ARM build.
- **Open-source apps** [checked]: in F-Droid's index, 2,112 of 2,446 native apps updated in the past year include x86_64 (86%). They are not representative of games.
- Google recommends x86-64 builds for Play Games on PC but [still certifies ARM games](https://developer.android.com/games/playgames/start), which suggests many games lack them.
- Play delivers per-device splits. An x86_64 instance with Play can receive a native build that an APK mirror doesn't offer.

An x86_64-only emulator would therefore miss most of the target games. [inference]

**32-bit ARM:** Digitalis and Google's API 34+ images don't run it. Play has required 64-bit since 2019, so this mainly affects old or sideloaded games. MuMu-class players do better here.

## What this means for MTPlayer

The pinned `default` image reports build `BE2A.250530` (QPR0). Refract [documents](https://github.com/MIXIDtheSilly/Refract/blob/main/docs/digitalis_waydroid.md) that a Digitalis bundle with the wrong bionic layout crashes every ARM64 program, and that Google's `BE2A.250530` image needs the QPR0 layout. The published `android16` bundle tracks QPR2. It would very likely need a rebuild for our image. [inference]

| Route | Gives | Recorded decisions it reverses |
|---|---|---|
| **1. Google `google_apis` image, unmodified** | arm64 with little work; `adb root` still works | "v1 runs x86_64 apps only"; the `default` image choice; "No proprietary ARM translator"; "No Google Play or GMS". **App testing only** |
| **2. Digitalis added to Google's `default` image** (writable system, as Refract does on `google_apis`) | arm64 without an AOSP build | "No image changes"; "x86_64 apps only". §3.1 and §3.4 still apply, so it doesn't unlock gaming |
| **3. Own AOSP image with Digitalis** | A redistributable image, gaming allowed, control of device identity | "No source builds"; "No image changes"; the image choice; "x86_64 apps only"; the ARM and gaming non-goals |
| 4. Buy Intel Bridge Technology | Closest to MuMu | "No proprietary ARM translator", plus cost |

**Route 3 is the only one that fits the new goal.** Google's emulator binary is under the same SDK license, so a gaming product also needs an engine built from open source. A full image build needs about 300 GB; neither drive has it (about 102 GB and 83 GB free), so it needs a CI or cloud build.

Route 2 may have a RAM-only form, using bind mounts plus `resetprop` and a framework restart. It would keep Google's files unchanged. I found nobody doing this on the stock emulator, and Digitalis says its properties can't be set at runtime, although that assumes no `resetprop`.

## Suggested gate before committing

1. With the user's approval, install Kemu 1.0.0 on the Ryzen PC. It is the closest existing build of route 3.
2. Test 10 games the user actually plays: launch, login, 20 minutes of play, FPS and longest stall.
3. Run the same games on a `google_apis` 36 or 37 image, within app-testing terms, to separate translator faults from emulator faults.
4. Go if at least 8 of 10 are playable. Otherwise the goal needs a narrower game list.

The threshold is my suggestion. The gate has no MuMu comparison, in line with the recorded decision.

## Not verified

- Digitalis against Houdini or Google's translator, same game and PC.
- Digitalis on Windows with WHPX on our hardware. Its published numbers come from a Linux-hosted emulator.
- Whether the `android17` bundle matches Google's `default` 37.0 image.
- Current x86_64 share among top games. APKMirror blocked automated checks, so I stopped.
- Anti-cheat behaviour in competitive games such as Mobile Legends, Free Fire and Wild Rift under Digitalis.
