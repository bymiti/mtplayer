//! `mtp play` and `mtp stop`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use mtp_engine::{AppPackage, Error, Instance, Result, Sdk, is_package_name};
use mtp_sdk::Home;

use crate::PlayArgs;
use crate::sdk_cmd::{load_manifest, resolve_home};

const START_TIMEOUT: Duration = Duration::from_secs(300);
const STOP_TIMEOUT: Duration = Duration::from_secs(90);

pub fn play(home: Option<PathBuf>, manifest: Option<PathBuf>, args: PlayArgs) -> ExitCode {
    finish(run_play(home, manifest, &args))
}

pub fn stop(home: Option<PathBuf>) -> ExitCode {
    finish(run_stop(home))
}

fn finish(result: Result<()>) -> ExitCode {
    let Err(error) = result else {
        return ExitCode::SUCCESS;
    };
    eprintln!("error: {error}");
    match error {
        Error::Sdk(error) => ExitCode::from(error.exit_code()),
        _ => ExitCode::FAILURE,
    }
}

fn run_stop(home: Option<PathBuf>) -> Result<()> {
    let (home, _) = resolve_home(home)?;
    let stopped = Instance::new(&home).stop(STOP_TIMEOUT)?;
    println!("{}", if stopped { "stopped" } else { "not running" });
    Ok(())
}

fn run_play(home: Option<PathBuf>, manifest: Option<PathBuf>, args: &PlayArgs) -> Result<()> {
    let (home, _) = resolve_home(home)?;
    let instance = Instance::new(&home);
    let scratch = instance.dir().join("incoming");
    let result = play_in(&instance, &home, manifest, args, &scratch);
    if scratch.exists() {
        // Extracted APKs are only needed until Android has its own copy.
        let _ = std::fs::remove_dir_all(&scratch);
    }
    result
}

fn play_in(
    instance: &Instance,
    home: &Path,
    manifest: Option<PathBuf>,
    args: &PlayArgs,
    scratch: &Path,
) -> Result<()> {
    // The app is checked before Android starts, so a bad file fails at once.
    let installed = args.app.as_deref().filter(|app| is_installed_name(app));
    let app = match &args.app {
        Some(path) if installed.is_none() => Some(AppPackage::open(Path::new(path), scratch)?),
        _ => None,
    };

    if !instance.is_running() {
        let sdk = find_sdk(instance, home, manifest, args.sdk.as_deref())?;
        println!("starting {}", sdk.image_name());
        instance.start(&sdk)?;
    }
    let clock = Instant::now();
    let mut android = instance.wait_until_ready(START_TIMEOUT)?;
    println!("ready    after {:.0} s", clock.elapsed().as_secs_f64());

    if let Some(app) = &app {
        println!("install  {}", app.package);
        android.install(app)?;
    }
    if let Some(package) = app.as_ref().map(|a| a.package.as_str()).or(installed) {
        android.open(package)?;
        println!("opened   {package}");
    }
    Ok(())
}

/// A file wins over a package name, because `game.apk` is also a valid package name.
fn is_installed_name(app: &str) -> bool {
    let lower = app.to_ascii_lowercase();
    let is_file = [".apk", ".xapk", ".apks", ".apkm"]
        .iter()
        .any(|extension| lower.ends_with(extension));
    is_package_name(app) && !is_file && !Path::new(app).exists()
}

fn find_sdk(
    instance: &Instance,
    home: &Path,
    manifest: Option<PathBuf>,
    folder: Option<&Path>,
) -> Result<Sdk> {
    if let Some(folder) = folder {
        return Sdk::from_folder(folder);
    }
    let (manifest, _) = load_manifest(manifest)?;
    let root = Home::new(home).sdk_root(&manifest.set)?.ok_or_else(|| {
        Error::Engine(
            "Google's emulator and image aren't installed. Run `mtp sdk install`, or pass \
             `--sdk <folder>` to use an Android SDK that is already on this PC."
                .into(),
        )
    })?;
    root.lease(instance.lease_owner(), "instance")?;
    Sdk::from_root(&root)
}
