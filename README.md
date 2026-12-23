# MTPlayer
An Android player for Windows that aims to replace MuMuPlayer and BlueStacks. It
runs on Google's own emulator and Android image, with the Play Store, and it also
installs app files.

It has key mapping, mouse look, several instances, mirrored input and recorded
operations. It is at an early stage: it is controlled from the command line, and games
run in the emulator's own window. The
[plan](plans/261223-1809-mtplayer-player-parity/plan.md) lists what comes next.

## Playing

```text
mtp sdk install          once: download Google's emulator and Android image
mtp play                 start Android with the Play Store
mtp play game.apk        install an app file and open it
mtp play com.some.game   open an installed app
mtp controls             play with keyboard and mouse
mtp stop                 shut Android down
```

- **App files:** APK, XAPK, APKS and APKM. Installing a newer file keeps the app's data.
- **Processors:** apps with x86_64 or arm64-v8a code run. An app with only 32-bit code
  is refused.
- **Using an SDK you already have:** `mtp play --sdk <folder>` runs the newest Google
  Play image in an Android SDK on this PC, such as `%LOCALAPPDATA%\Android\Sdk`, and
  only reads it. An instance stays with the image it was created with.
- **Needs:** the Windows Hypervisor Platform feature turned on.
- **Processor cores:** Android gets one, which is usually fastest. With more, the
  emulator starts them with different clocks, Android falls back to a slow emulated
  clock, and time reads take about 50 times as long. Try `mtp play --cores 4` if a game
  needs more, and compare.
- **Network ports:** the first instance uses 5600, 5601 and 8600, and 5700 if the SDK has
  an `adb.exe`. Each further one uses the next 2, 1 and 1. They are open only on this PC.
  If one is taken, `mtp play` says so and stops.
- **Your data** is in `<home>/instances/<name>`. Deleting that folder while the instance
  is stopped deletes every app and login in it.

### Keyboard and mouse

Open a game, then run `mtp controls` and click into the game's window. Each game has its
own key map, chosen by the app on screen. `--keys <name>` picks another.

| Key | What it does |
| --- | --- |
| F7 | show or hide the marks on the screen |
| F8 | start or finish editing keys |
| F9 | start or stop recording |
| F10 | replay the recording, or stop it |
| F12 | turn mapping off to type, and on again |

While editing, point the mouse at a button of the game and press the key for it:

| Press | It adds |
| --- | --- |
| a key | a tap, held as long as the key |
| Ctrl + key | a tap that repeats quickly |
| Shift + key | a skill that you aim with the mouse and cast by releasing the key |
| Ctrl + W | a WASD joystick |
| Ctrl + L | mouse look, which the `` ` `` key turns on and off |
| Delete | nothing: it removes the mark under the mouse |

Mouse buttons can be mapped too. Key maps are JSON files in `<home>/keymaps`, which you
can edit and share. They hold more settings, such as a joystick's `radius` and mouse look's
`sensitivity`.

### Several Androids at once

```text
mtp play game.apk --instance main --instance two    install and open it in both
mtp clone main two                                  copy a stopped instance
mtp controls --mirror two                           play in main, and two does the same
mtp replay <key map> --instance main --instance two --times 10
mtp list
mtp stop --all
```

- **Mirroring** copies touches and keys, not what the games do with them. It stays right
  only while the games show the same screen.
- **A clone** has the same apps, data and logins, and also the same Android ID.
- **A recording** holds touches, from the mouse and from mapped keys. Plain typing isn't
  in it.
- **Memory:** plan about 6 GB for each instance.
- Some games forbid emulators, macros or several accounts, and may ban for it.

## Installing Google's packages

MTPlayer ships no Google or Magisk file. `mtp sdk install` shows each license,
then downloads the versions pinned in
[`packages/manifest.json`](packages/manifest.json), checks them against their
pinned hashes, and stores them unmodified. `mtp sdk status` reports what is
installed, and `mtp sdk remove` removes a set, unused sets or the downloads.

### Commands

```text
mtp sdk status [--verify] [--notices] [--json]
mtp sdk license <id> [--text]
mtp sdk install [--verify] [--keep-downloads] [--accept <id>=<sha1> --on-behalf-of personal|employer]
mtp sdk remove <set> [--force]
mtp sdk remove --unused
mtp sdk remove --downloads
```

`mtp sdk status` makes no network request. Its `--verify` flag hashes every file,
and `--notices` lists the `LICENSE` and `NOTICE` files the packages ship. A second
`mtp sdk install` downloads nothing, and a kept zip that fails its check is discarded
with a warning and downloaded again.

`mtp sdk remove <set>` refuses a root that an instance leases, unless you pass
`--force`. It also refuses a folder that has no MTPlayer record. `--unused` removes
every root that is neither current nor leased, along with old Magisk versions. No
`remove` form deletes your license records or the current Magisk binary.

The exit code is 0 on success, 2 for a usage error, 3 when a license isn't accepted,
4 when another MTPlayer process holds the lock, 5 when a pin is no longer offered as
stable or no longer served, and 1 for anything else.

### Where files go

Everything stays in one home folder. It is the `--home` flag if given, then the
`MTPLAYER_HOME` environment variable, then `%LOCALAPPDATA%\MTPlayer`. MTPlayer
never writes to your own Android SDK, and reads it only with `mtp play --sdk`.

```text
<home>/
  mtp-sdk.lock, leases.lock    locks for install, remove and leases
  sdk/<set>/                   ANDROID_SDK_ROOT of one set of Google's packages
  sdk/<set>.json               what that root holds, with each file's size and hash
  sdk/<set>.leases/<owner>     one file for each instance that uses the root
  staging/                     extractions in progress
  downloads/                   zips and partial files; zips go after a finished install
  licenses/<id>.json           your acceptance records
  tools/magisk/<tag>/magisk    the Magisk binary (the Google Play image can't use it)
  instances/<name>/            an Android instance: its disk, settings and logs
  keymaps/<app>.json           key maps
  operations/<app>.json        recorded operations
```

A set id such as `37.3.10-36r7-7599293-16fa3c4` names the emulator revision, the
Android API level and image revision, and the start of each pinned zip's SHA-1.
A new pin is therefore always a new root, and a root is never changed once it is
ready, because instances point at its files. A root holds Google's packages and
one empty `platform-tools` folder, which the emulator requires. `adb.exe` is not
installed.

### Where downloads come from

MTPlayer only talks to these hosts, over HTTPS, and it checks every redirect
against the same list. No setting can widen it.

- `dl.google.com` for Google's packages and their repository XML
- `github.com` for Magisk's release, which redirects to
  `release-assets.githubusercontent.com` or `objects.githubusercontent.com`

### The license gate

The repository XML is fetched first, because it holds the Android SDK License
text. No package is downloaded until you have accepted that text and acknowledged
Magisk's GPL-3.0. In a terminal, `mtp sdk install` prints each full text and asks
you to answer. It also asks whether you are installing for an employer, and if so
to confirm that you have the authority to bind it.

A script without a terminal has to name exactly what it accepts:

```text
mtp sdk license android-sdk-license --text
mtp sdk license gpl-3.0 --text
mtp sdk install --accept android-sdk-license=<sha1> --accept gpl-3.0=<sha1> --on-behalf-of personal
```

`mtp sdk license <id> --text` is the only way to get a hash, and it prints the hash
with the text. `--on-behalf-of` takes `personal` or `employer`, and has no default. The hash
must match the live text, so a changed text stops the install until it is accepted
again. A flag proves which text was meant and who it was accepted for, and it leaves
a record of both, but it can't prove that a person read the text.

When a package can be installed from a kept zip or another root, the live text is
still read if the machine can reach it. Offline, an existing acceptance stands, and
the install says the live text wasn't checked.

Google's packages are licensed for developing and testing apps (Android SDK License
section 3.1). MTPlayer's identity and spoofing features are for testing your own apps
and must not be used to get around third-party anti-fraud or attestation systems
(section 4.4).
