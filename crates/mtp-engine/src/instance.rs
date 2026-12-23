//! One Android instance: its files, its emulator process, and the apps in it.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use mtp_adb::{Adb, AdbKey};
use mtp_sdk::SdkRoot;
use serde::{Deserialize, Serialize};

use crate::app::{AppPackage, is_package_name};
use crate::windows::{Process, keep_handles_private};
use crate::{At, Error, Result};

/// The only instance so far. Its ports stay clear of 5554-5585, which stock emulators, MuMu
/// and any adb server's scan use.
const NAME: &str = "main";
const CONSOLE_PORT: u16 = 5600;
const ADB_PORT: u16 = 5601;
const GRPC_PORT: u16 = 8600;
/// Where the emulator puts its own adb server if the SDK root has an `adb.exe`.
const ADB_SERVER_PORT: u16 = 5700;

const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const POLL: Duration = Duration::from_millis(500);
const ADB_TIMEOUT: Duration = Duration::from_secs(10);
/// Android verifies and compiles an app before it answers an install.
const INSTALL_TIMEOUT: Duration = Duration::from_secs(300);

const OPEN_TIMEOUT: Duration = Duration::from_secs(10);

/// An SDK root with Google's emulator and one x86_64 image with Google Play.
#[derive(Debug)]
pub struct Sdk {
    root: PathBuf,
    /// The image folder below the root, with `\` and no trailing separator.
    image: String,
}

impl Sdk {
    /// Uses a root that `mtp sdk install` made.
    pub fn from_root(root: &SdkRoot) -> Result<Self> {
        let image = root.image_sysdir_relative().ok_or_else(|| {
            Error::Engine(format!("{} has no system image", root.path().display()))
        })?;
        Ok(Self {
            root: root.path().to_path_buf(),
            image: image.replace('/', "\\").trim_end_matches('\\').to_string(),
        })
    }

    /// Uses an Android SDK that is already on the PC, with its newest Google Play image. The
    /// SDK is only read.
    pub fn from_folder(root: &Path) -> Result<Self> {
        let images = root.join("system-images");
        let mut newest = None;
        for entry in fs::read_dir(&images).at(&images)? {
            let name = entry.at(&images)?.file_name();
            let name = name.to_string_lossy();
            let Some(version) = name.strip_prefix("android-").and_then(api_version) else {
                continue;
            };
            let image = format!("system-images\\{name}\\google_apis_playstore\\x86_64");
            if root.join(&image).join("system.img").exists() {
                newest = newest.max(Some((version, image)));
            }
        }
        let (_, image) = newest.ok_or_else(|| {
            Error::Engine(format!(
                "{} has no x86_64 Google Play image",
                root.display()
            ))
        })?;
        let sdk = Self {
            root: root.to_path_buf(),
            image,
        };
        if !sdk.emulator().exists() {
            return Err(Error::Engine(format!("{} has no emulator", root.display())));
        }
        Ok(sdk)
    }

    fn emulator(&self) -> PathBuf {
        self.root.join("emulator").join("emulator.exe")
    }

    /// The image, as `android-36 google_apis_playstore`.
    pub fn image_name(&self) -> String {
        let parts: Vec<_> = self.image.split('\\').skip(1).take(2).collect();
        parts.join(" ")
    }
}

/// `37.0` becomes `(37, 0)`. Previews such as `38.0-beta1` don't count.
fn api_version(text: &str) -> Option<(u32, u32)> {
    let (major, minor) = text.split_once('.').unwrap_or((text, "0"));
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// The emulator process an instance runs in.
#[derive(Serialize, Deserialize)]
struct Running {
    pid: u32,
    started: u64,
}

/// The files of one instance, under `<home>/instances/main`.
pub struct Instance {
    dir: PathBuf,
}

impl Instance {
    /// The instance in an MTPlayer home. Nothing is created until it starts.
    pub fn new(home: &Path) -> Self {
        Self {
            dir: home.join("instances").join(NAME),
        }
    }

    /// Where the instance keeps its files.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The name this instance leases an SDK root under.
    pub fn lease_owner(&self) -> &'static str {
        NAME
    }

    fn emulator_home(&self) -> PathBuf {
        self.dir.join("home")
    }

    fn running_path(&self) -> PathBuf {
        self.dir.join("running.json")
    }

    fn process(&self) -> Option<Process> {
        let text = fs::read_to_string(self.running_path()).ok()?;
        let saved: Running = serde_json::from_str(&text).ok()?;
        Process::open(saved.pid).filter(|p| p.started() == Some(saved.started))
    }

    /// Whether the instance's own emulator process is running.
    pub fn is_running(&self) -> bool {
        self.process().is_some()
    }

    /// Writes the instance's settings. The image can't change later, because Android's data
    /// belongs to the version that created it.
    fn prepare(&self, sdk: &Sdk) -> Result<()> {
        let avds = self.dir.join("avd");
        let avd = avds.join(format!("{NAME}.avd"));
        let config = avd.join("config.ini");
        let image = format!("image.sysdir.1={}\\", sdk.image);
        if config.exists() {
            let text = fs::read_to_string(&config).at(&config)?;
            if !text.lines().any(|line| line.trim() == image) {
                return Err(Error::Engine(format!(
                    "this instance was created with another Android image, and its data can't \
                     move to {}. Use the first image, or move {} away to start fresh.",
                    sdk.image_name(),
                    self.dir.display()
                )));
            }
        } else {
            fs::create_dir_all(&avd).at(&avd)?;
            let api = sdk.image.split('\\').nth(1).unwrap_or_default();
            let pointer = avds.join(format!("{NAME}.ini"));
            let text = format!("path={}\ntarget={api}\n", avd.display());
            fs::write(&pointer, text).at(&pointer)?;
            fs::write(&config, avd_config(&image)).at(&config)?;
        }
        for folder in ["tmp", "local\\Temp"] {
            let path = self.dir.join(folder);
            fs::create_dir_all(&path).at(&path)?;
        }
        Ok(())
    }

    /// The variables that keep every file and port of the emulator inside this instance.
    fn environment(&self, sdk: &Sdk) -> [(&'static str, OsString); 9] {
        [
            ("ANDROID_SDK_ROOT", sdk.root.clone().into()),
            ("ANDROID_HOME", sdk.root.clone().into()),
            ("ANDROID_AVD_HOME", self.dir.join("avd").into()),
            ("ANDROID_EMULATOR_HOME", self.emulator_home().into()),
            (
                "ANDROID_ADB_SERVER_PORT",
                ADB_SERVER_PORT.to_string().into(),
            ),
            // Stops that adb server from scanning the ports of MuMu and other emulators.
            ("ADB_EMU", "0".into()),
            ("TMP", self.dir.join("tmp").into()),
            ("TEMP", self.dir.join("tmp").into()),
            ("LOCALAPPDATA", self.dir.join("local").into()),
        ]
    }

    /// Starts the emulator and returns without waiting for Android.
    pub fn start(&self, sdk: &Sdk) -> Result<()> {
        self.prepare(sdk)?;
        AdbKey::load_or_create(&self.emulator_home())?;
        for port in [CONSOLE_PORT, ADB_PORT, GRPC_PORT] {
            if TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_err() {
                return Err(Error::Engine(format!(
                    "port {port} is in use by another program. Close it and try again."
                )));
            }
        }
        let log = |name: &str| {
            let path = self.dir.join(name);
            File::create(&path).at(path)
        };
        keep_handles_private();
        let exe = sdk.emulator();
        let mut child = Command::new(&exe)
            .args(["-avd", NAME, "-port", &CONSOLE_PORT.to_string()])
            .args(["-grpc", &GRPC_PORT.to_string(), "-grpc-use-token"])
            .args(["-accel", "on", "-gpu", "host"])
            .args(["-no-metrics", "-no-boot-anim", "-no-snapshot"])
            .envs(self.environment(sdk))
            .current_dir(&self.dir)
            .stdin(Stdio::null())
            .stdout(log("emulator.log")?)
            .stderr(log("emulator.err.log")?)
            // Without its own group, Ctrl+C in the terminal would also stop Android.
            .creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW)
            .spawn()
            .at(&exe)?;
        let saved = self.remember(child.id());
        if saved.is_err() {
            // An emulator that no later command could find must not stay behind.
            let _ = child.kill();
        }
        saved
    }

    fn remember(&self, pid: u32) -> Result<()> {
        let started = Process::open(pid)
            .and_then(|process| process.started())
            .ok_or_else(|| self.failed("the emulator exited at once"))?;
        let path = self.running_path();
        let text = serde_json::to_string(&Running { pid, started }).expect("numbers serialize");
        fs::write(&path, text).at(path)
    }

    fn failed(&self, what: &str) -> Error {
        let log = self.dir.join("emulator.log");
        Error::Engine(format!("{what}. Its log is {}", log.display()))
    }

    /// Waits until Android has started, and connects to it.
    pub fn wait_until_ready(&self, timeout: Duration) -> Result<Android> {
        let key = AdbKey::load_or_create(&self.emulator_home())?;
        let deadline = Instant::now() + timeout;
        let mut refusal = None;
        loop {
            if !self.is_running() {
                return Err(self.failed("the emulator stopped"));
            }
            match Adb::connect(ADB_PORT, &key, ADB_TIMEOUT) {
                Ok(mut adb) => {
                    let booted = adb.shell("getprop sys.boot_completed");
                    if booted.is_ok_and(|value| value.trim() == "1") {
                        return Ok(Android { adb });
                    }
                }
                // adbd isn't up yet. It can also start before it has read the key, and it
                // refuses every key until then.
                Err(error) => refusal = Some(error),
            }
            if Instant::now() > deadline {
                let reason = refusal.map(|e| format!(" ({e})")).unwrap_or_default();
                let what = format!("Android didn't answer in {} s{reason}", timeout.as_secs());
                return Err(self.failed(&what));
            }
            sleep(POLL);
        }
    }

    /// Shuts Android down cleanly. Returns false when it wasn't running.
    pub fn stop(&self, timeout: Duration) -> Result<bool> {
        let Some(process) = self.process() else {
            return Ok(false);
        };
        let mut android = self.wait_until_ready(timeout)?;
        // Android closes the connection while it shuts down, so the answer can be an error.
        let _ = android.adb.shell("reboot -p");
        if !process.wait(timeout) {
            return Err(self.failed("Android didn't shut down"));
        }
        stop_adb_server();
        let path = self.running_path();
        fs::remove_file(&path).at(path)?;
        Ok(true)
    }
}

/// Ends the adb server the emulator may have started on MTPlayer's own port.
fn stop_adb_server() {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, ADB_SERVER_PORT));
    if let Ok(mut socket) = TcpStream::connect_timeout(&address, Duration::from_millis(500)) {
        let _ = socket.set_read_timeout(Some(Duration::from_secs(2)));
        let _ = socket.write_all(b"0009host:kill");
        let _ = socket.read(&mut [0; 4]);
    }
}

fn avd_config(image: &str) -> String {
    let cores = std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).clamp(2, 4));
    format!(
        "AvdId={NAME}\nPlayStore.enabled=yes\nabi.type=x86_64\nhw.cpu.arch=x86_64\n\
         tag.id=google_apis_playstore\n{image}\nhw.cpu.ncore={cores}\nhw.ramSize=4096\n\
         hw.gpu.enabled=yes\nhw.gpu.mode=host\nhw.keyboard=yes\nhw.mainKeys=no\n\
         hw.lcd.width=1600\nhw.lcd.height=900\nhw.lcd.density=240\n\
         hw.initialOrientation=landscape\nhw.audioOutput=yes\nshowDeviceFrame=no\n\
         disk.dataPartition.size=32G\n"
    )
}

/// A started Android that commands can be sent to.
pub struct Android {
    adb: Adb,
}

impl Android {
    /// Installs an app, or updates it and keeps its data.
    pub fn install(&mut self, app: &AppPackage) -> Result<()> {
        self.adb.set_timeout(INSTALL_TIMEOUT)?;
        let created = self.adb.shell("pm install-create -r")?;
        let session = created
            .split_once('[')
            .and_then(|(_, rest)| rest.split_once(']'))
            .and_then(|(id, _)| id.parse::<u32>().ok())
            .ok_or_else(|| Error::Engine(format!("Android gave no install session: {created}")))?;
        if let Err(error) = self.write_and_commit(app, session) {
            let _ = self.adb.shell(&format!("pm install-abandon {session}"));
            return Err(error);
        }
        for (name, path) in &app.obbs {
            let (mut file, size) = open_file(path)?;
            let remote = format!("/sdcard/Android/obb/{}/{name}", app.package);
            self.adb.push(&remote, &mut file, size)?;
        }
        self.adb.set_timeout(ADB_TIMEOUT)?;
        Ok(())
    }

    fn write_and_commit(&mut self, app: &AppPackage, session: u32) -> Result<()> {
        let session = session.to_string();
        for (i, path) in app.apks.iter().enumerate() {
            let (mut file, size) = open_file(path)?;
            let (length, name) = (size.to_string(), format!("{i}.apk"));
            let arguments = ["install-write", "-S", &length, &session, &name, "-"];
            self.adb.package_command(&arguments, &mut file, size)?;
        }
        self.adb.shell(&format!("pm install-commit {session}"))?;
        Ok(())
    }

    /// Opens an installed app.
    pub fn open(&mut self, package: &str) -> Result<()> {
        if !is_package_name(package) {
            return Err(Error::Engine(format!("{package:?} is not a package name")));
        }
        self.adb
            .shell("settings put system screen_off_timeout 2147483647")?;
        let command = format!("monkey -p {package} -c android.intent.category.LAUNCHER 1");
        let deadline = Instant::now() + OPEN_TIMEOUT;
        // Right after a boot or an install, Android may not list the app for a few seconds.
        while let Err(error) = self.adb.shell(&command) {
            if !matches!(error, mtp_adb::Error::Command { .. }) {
                return Err(error.into());
            }
            if Instant::now() > deadline {
                return Err(Error::Engine(format!(
                    "{package} isn't installed, or has nothing to open"
                )));
            }
            sleep(POLL);
        }
        Ok(())
    }
}

fn open_file(path: &Path) -> Result<(File, u64)> {
    let file = File::open(path).at(path)?;
    let size = file.metadata().at(path)?.len();
    Ok((file, size))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sdk_with(images: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for image in images {
            let path = dir.path().join("system-images").join(image);
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("system.img"), "").unwrap();
        }
        fs::create_dir_all(dir.path().join("emulator")).unwrap();
        fs::write(dir.path().join("emulator/emulator.exe"), "").unwrap();
        dir
    }

    #[test]
    fn an_sdk_folder_gives_its_newest_stable_play_image() {
        let dir = sdk_with(&[
            "android-9/google_apis_playstore/x86_64",
            "android-36/google_apis_playstore/x86_64",
            "android-37.0/default/x86_64",
            "android-38.0-beta1/google_apis_playstore/x86_64",
        ]);
        let sdk = Sdk::from_folder(dir.path()).unwrap();
        assert_eq!(sdk.image_name(), "android-36 google_apis_playstore");
        let empty = sdk_with(&["android-36/default/x86_64"]);
        assert!(Sdk::from_folder(empty.path()).is_err());
    }

    #[test]
    fn an_instance_keeps_the_image_it_was_created_with() {
        let home = tempfile::tempdir().unwrap();
        let instance = Instance::new(home.path());
        let first = sdk_with(&["android-36/google_apis_playstore/x86_64"]);
        let first = Sdk::from_folder(first.path()).unwrap();
        instance.prepare(&first).unwrap();
        instance.prepare(&first).unwrap();
        let other = sdk_with(&["android-37.0/google_apis_playstore/x86_64"]);
        let other = Sdk::from_folder(other.path()).unwrap();
        let error = instance.prepare(&other).unwrap_err().to_string();
        assert!(error.contains("another Android image"), "{error}");
    }

    #[test]
    fn another_process_with_the_saved_pid_is_not_the_instance() {
        let home = tempfile::tempdir().unwrap();
        let instance = Instance::new(home.path());
        fs::create_dir_all(instance.dir()).unwrap();
        let text = format!("{{\"pid\":{},\"started\":1}}", std::process::id());
        fs::write(instance.running_path(), text).unwrap();
        assert!(!instance.is_running());
        assert!(!instance.stop(Duration::ZERO).unwrap());
    }
}
