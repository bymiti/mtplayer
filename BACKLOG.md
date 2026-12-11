# Backlog

Candidates not picked yet. Once one is picked, it moves to `TODO.md`.

## Finish the gates before Phase 4

Only the package downloader (`mtp sdk`) is built, so MTPlayer cannot manage
instances yet. Phase 2 is in review and phases 4-7 have not started. The plan
owns the status: `plans/261101-1256-mtplayer-engine/plan.md`.

- **Waiting on the user, on Windows:**
  - Run the interactive license prompt once in a real terminal to close
    Phase 2; steps in
    `plans/reports/phase-02-261101-2313-google-package-provisioning.md`.
  - Re-measure boot with `spike/measure-cold-boot.ps1` while WSL2 and Docker
    run.
  - Provide the APKs for the ABI check (Phase 1 task 6).
- **Also pending:** the stock baseline benchmark (Phase 1 task 5).
- **Before use beyond personal scratch folders:** confirm that MTPlayer does
  not break §3.2 of the Android SDK License.
- **Then:** start Phase 4, the instance daemon and CLI.
- **Reference:** [`RoutineMiku/apkstart`](https://github.com/RoutineMiku/apkstart),
  a Windows Android app runner with its own QEMU runtime.
