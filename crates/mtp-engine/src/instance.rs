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

/// The instance that commands use when none is named.
pub const DEFAULT_INSTANCE: &str = "main";
/// The first ports. They stay clear of 5554-5585, which stock emulators, MuMu and any adb
/// server's scan use. Instance number N adds 2N to the console and adb ports, and N to the
/// others.
const CONSOLE_PORT: u16 = 5600;
const GRPC_PORT: u16 = 8600;
/// Where the emulator puts its own adb server if the SDK root has an `adb.exe`.
const ADB_SERVER_PORT: u16 = 5700;
/// Keeps each range of ports away from the next one.
const MAX_INSTANCES: u16 = 50;

const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const POLL: Duration = Duration::from_millis(500);
const ADB_TIMEOUT: Duration = Duration::from_secs(10);
/// Android verifies and compiles an app before it answers an install.
const INSTALL_TIMEOUT: Duration = Duration::from_secs(300);

/// Right after a boot, Android needs a while before it opens an installed app.
const SLOW_ANSWER: Duration = Duration::from_secs(60);
const OPEN_TIMEOUT: Duration = Duration::from_secs(90);
/// With more than one core, the emulator starts them with different clock values. Android then
/// gives up the processor's clock for an emulated one, and each time read takes about fifty
/// times as long. One core ran a 3D game at 60 FPS where four reached 51.
const DEFAULT_CORES: u32 = 1;
const MAX_CORES: u32 = 8;
/// How long an app that has just opened has to stay in front.
const SETTLE: Duration = Duration::from_secs(3);
const HOME_SCREEN: &str = "com.google.android.apps.nexuslauncher";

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

/// What stays the same about an instance.
#[derive(Serialize, Deserialize)]
struct Identity {
    number: u16,
}

/// One Android instance, with its files under `<home>/instances/<name>`.
#[derive(Clone, Debug)]
pub struct Instance {
    name: String,
    number: u16,
    dir: PathBuf,
}

/// How to reach a running instance's emulator.
pub struct Endpoint {
    pub console_port: u16,
    pub grpc_port: u16,
    /// The emulator's own secret for this run. Never print it.
    pub token: String,
    /// The size of Android's display.
    pub display: (u32, u32),
}

impl Instance {
    /// The named instance in an MTPlayer home. Nothing is created until it starts.
    pub fn new(home: &Path, name: &str) -> Result<Self> {
        let valid = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if name.is_empty() || name.len() > 20 || !name.chars().all(valid) {
            return Err(Error::Engine(format!(
                "{name:?} can't name an instance. Use up to 20 of a-z, 0-9 and -."
            )));
        }
        let instances = home.join("instances");
        let dir = instances.join(name);
        let number = match read_number(&dir)? {
            Some(number) => number,
            None if name == DEFAULT_INSTANCE => 0,
            None => {
                let mut used = vec![0];
                for other in Self::names(home)? {
                    used.extend(read_number(&instances.join(other))?);
                }
                (1..MAX_INSTANCES)
                    .find(|n| !used.contains(n))
                    .ok_or_else(|| Error::Engine("there are too many instances".into()))?
            }
        };
        Ok(Self {
            name: name.to_string(),
            number,
            dir,
        })
    }

    /// An instance that must already have been created.
    pub fn existing(home: &Path, name: &str) -> Result<Self> {
        let instance = Self::new(home, name)?;
        if instance.config_path().exists() {
            return Ok(instance);
        }
        Err(Error::Engine(format!(
            "there is no instance {name}. `mtp play --instance {name}` creates it."
        )))
    }

    /// Every created instance, by name.
    pub fn all(home: &Path) -> Result<Vec<Self>> {
        let mut found = Vec::new();
        for name in Self::names(home)? {
            if let Ok(instance) = Self::existing(home, &name) {
                found.push(instance);
            }
        }
        found.sort_by_key(|instance| instance.number);
        Ok(found)
    }

    fn names(home: &Path) -> Result<Vec<String>> {
        let dir = home.join("instances");
        if !dir.exists() {
            return Ok(Vec::new());
        }
        fs::read_dir(&dir)
            .at(&dir)?
            .map(|entry| Ok(entry.at(&dir)?.file_name().to_string_lossy().into_owned()))
            .collect()
    }

    /// The instance's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Where the instance keeps its files.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn console_port(&self) -> u16 {
        CONSOLE_PORT + 2 * self.number
    }

    /// The port Android's adbd answers on.
    pub fn adb_port(&self) -> u16 {
        self.console_port() + 1
    }

    fn grpc_port(&self) -> u16 {
        GRPC_PORT + self.number
    }

    fn adb_server_port(&self) -> u16 {
        ADB_SERVER_PORT + self.number
    }

    fn avd_dir(&self) -> PathBuf {
        self.dir.join("avd").join(format!("{}.avd", self.name))
    }

    fn config_path(&self) -> PathBuf {
        self.avd_dir().join("config.ini")
    }

    fn save_identity(&self) -> Result<()> {
        fs::create_dir_all(&self.dir).at(&self.dir)?;
        let path = self.dir.join("instance.json");
        let identity = Identity {
            number: self.number,
        };
        let text = serde_json::to_string(&identity).expect("a number serializes");
        fs::write(&path, text).at(path)
    }

    fn write_pointer(&self, target: &str) -> Result<()> {
        let path = self.dir.join("avd").join(format!("{}.ini", self.name));
        let text = format!("path={}\ntarget={target}\n", self.avd_dir().display());
        fs::write(&path, text).at(path)
    }

    /// Copies this stopped instance, with its apps, data and logins, to a new one.
    pub fn clone_to(&self, target: &Instance) -> Result<()> {
        if self.is_running() {
            return Err(Error::Engine(format!(
                "stop {} first, so that its disk is complete",
                self.name
            )));
        }
        if target.dir.exists() {
            return Err(Error::Engine(format!("{} already exists", target.name)));
        }
        // The copy gets its real name last, so an interrupted one is never taken for an
        // instance. No instance name can contain a dot.
        let draft = self.dir.with_file_name(format!("{}.copying", target.name));
        if draft.exists() {
            fs::remove_dir_all(&draft).at(&draft)?;
        }
        let avd = draft.join("avd").join(format!("{}.avd", target.name));
        copy_tree(&self.avd_dir(), &avd, &PER_LAUNCH)?;
        let config = avd.join("config.ini");
        let text = fs::read_to_string(&config).at(&config)?;
        let text = text.replace(
            &format!("AvdId={}\n", self.name),
            &format!("AvdId={}\n", target.name),
        );
        fs::write(&config, text).at(&config)?;
        copy_tree(&self.emulator_home(), &draft.join("home"), &[])?;
        fs::rename(&draft, &target.dir).at(&target.dir)?;
        target.save_identity()?;
        target.write_pointer("android")
    }

    /// How to reach the running emulator, from the file it writes for its clients.
    pub fn endpoint(&self) -> Result<Endpoint> {
        if !self.is_running() {
            return Err(Error::Engine(format!("{} isn't running", self.name)));
        }
        let folder = self.dir.join("local\\Temp\\avd\\running");
        let port = format!("grpc.port={}", self.grpc_port());
        for entry in fs::read_dir(&folder).at(&folder)? {
            let path = entry.at(&folder)?.path();
            let text = fs::read_to_string(&path).unwrap_or_default();
            if !text.lines().any(|line| line == port) {
                continue;
            }
            if let Some(token) = text.lines().find_map(|l| l.strip_prefix("grpc.token=")) {
                return Ok(Endpoint {
                    console_port: self.console_port(),
                    grpc_port: self.grpc_port(),
                    token: token.to_string(),
                    display: self.display()?,
                });
            }
        }
        Err(self.failed("the emulator's control port isn't ready"))
    }

    fn display(&self) -> Result<(u32, u32)> {
        let path = self.config_path();
        let text = fs::read_to_string(&path).at(&path)?;
        let value = |key: &str| {
            text.lines()
                .find_map(|line| line.strip_prefix(key)?.trim().parse::<u32>().ok())
                .filter(|value| *value > 0)
                .ok_or_else(|| Error::Engine(format!("{} has no {key}", path.display())))
        };
        Ok((value("hw.lcd.width=")?, value("hw.lcd.height=")?))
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
    pub fn prepare(&self, sdk: &Sdk) -> Result<()> {
        self.save_identity()?;
        let config = self.config_path();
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
            let avd = self.avd_dir();
            fs::create_dir_all(&avd).at(&avd)?;
            self.write_pointer(sdk.image.split('\\').nth(1).unwrap_or_default())?;
            fs::write(&config, avd_config(&self.name, &image)).at(&config)?;
        }
        self.add_missing_settings()?;
        for folder in ["tmp", "local\\Temp"] {
            let path = self.dir.join(folder);
            fs::create_dir_all(&path).at(&path)?;
        }
        Ok(())
    }

    /// Sets how many processor cores Android gets from its next start.
    pub fn set_cores(&self, cores: u32) -> Result<()> {
        if !(1..=MAX_CORES).contains(&cores) {
            return Err(Error::Engine(format!("use 1 to {MAX_CORES} cores")));
        }
        let path = self.config_path();
        let text = fs::read_to_string(&path).at(&path)?;
        let is_cores = |line: &&str| line.split('=').next().map(str::trim) == Some("hw.cpu.ncore");
        let mut text: String = text
            .lines()
            .filter(|line| !is_cores(line))
            .flat_map(|line| [line, "\n"])
            .collect();
        text.push_str(&format!("hw.cpu.ncore={cores}\n"));
        fs::write(&path, text).at(path)
    }

    /// Gives instances from an earlier version the settings they lack. A setting that is
    /// there stays, because it may be the user's own.
    fn add_missing_settings(&self) -> Result<()> {
        let path = self.config_path();
        let mut text = fs::read_to_string(&path).at(&path)?;
        let before = text.len();
        for setting in UNUSED_HARDWARE {
            let key = setting.split_once('=').map_or(setting, |(key, _)| key);
            let known = |line: &str| line.split_once('=').is_some_and(|(k, _)| k.trim() == key);
            if !text.lines().any(known) {
                if !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str(setting);
                text.push('\n');
            }
        }
        if text.len() == before {
            return Ok(());
        }
        fs::write(&path, text).at(path)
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
                self.adb_server_port().to_string().into(),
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
        for port in [self.console_port(), self.adb_port(), self.grpc_port()] {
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
            .args([
                "-avd",
                &self.name,
                "-port",
                &self.console_port().to_string(),
            ])
            .args(["-grpc", &self.grpc_port().to_string(), "-grpc-use-token"])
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
            match Adb::connect(self.adb_port(), &key, ADB_TIMEOUT) {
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
        stop_adb_server(self.adb_server_port());
        let path = self.running_path();
        fs::remove_file(&path).at(path)?;
        Ok(true)
    }
}

/// Ends the adb server the emulator may have started on MTPlayer's own port.
fn stop_adb_server(port: u16) {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    if let Ok(mut socket) = TcpStream::connect_timeout(&address, Duration::from_millis(500)) {
        let _ = socket.set_read_timeout(Some(Duration::from_secs(2)));
        let _ = socket.write_all(b"0009host:kill");
        let _ = socket.read(&mut [0; 4]);
    }
}

fn avd_config(name: &str, image: &str) -> String {
    format!(
        "AvdId={name}\nPlayStore.enabled=yes\nabi.type=x86_64\nhw.cpu.arch=x86_64\n\
         tag.id=google_apis_playstore\n{image}\nhw.cpu.ncore={DEFAULT_CORES}\nhw.ramSize=4096\n\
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

    /// The package name of the app on screen.
    pub fn front_app(&mut self) -> Result<Option<String>> {
        let text = self
            .adb
            .shell("dumpsys activity activities | grep -m1 topResumedActivity || true")?;
        Ok(text
            .split_whitespace()
            .find_map(|word| word.split_once('/'))
            .map(|(package, _)| package.to_string())
            .filter(|package| is_package_name(package)))
    }

    /// Opens an installed app.
    pub fn open(&mut self, package: &str) -> Result<()> {
        if !is_package_name(package) {
            return Err(Error::Engine(format!("{package:?} is not a package name")));
        }
        // An "isn't responding" box about some background app would cover the game.
        self.adb.set_timeout(SLOW_ANSWER)?;
        self.adb.shell(
            "settings put system screen_off_timeout 2147483647; \
             settings put global hide_error_dialogs 1",
        )?;
        let installed = self.adb.shell(&format!("pm path {package}"));
        if matches!(installed, Err(mtp_adb::Error::Command { .. })) {
            return Err(Error::Engine(format!("{package} isn't installed")));
        }
        installed?;
        let command = format!("monkey -p {package} -c android.intent.category.LAUNCHER 1");
        let deadline = Instant::now() + OPEN_TIMEOUT;
        loop {
            match self.adb.shell(&command) {
                Ok(_) => {
                    sleep(SETTLE);
                    // While Android finishes booting, its home screen can still come up over
                    // an app that has just opened.
                    if self.front_app()?.is_some_and(|front| front != HOME_SCREEN) {
                        break;
                    }
                }
                Err(mtp_adb::Error::Command { .. }) => {}
                Err(error) => return Err(error.into()),
            }
            if Instant::now() > deadline {
                return Err(Error::Engine(format!("{package} doesn't open")));
            }
            sleep(POLL);
        }
        Ok(())
    }
}

/// Hardware that games on a PC don't use. The simulated motion sensors alone keep a good
/// part of a processor core busy all the time.
const UNUSED_HARDWARE: [&str; 14] = [
    "hw.accelerometer=no",
    "hw.accelerometer_uncalibrated=no",
    "hw.gyroscope=no",
    "hw.sensors.gyroscope_uncalibrated=no",
    "hw.sensors.humidity=no",
    "hw.sensors.light=no",
    "hw.sensors.magnetic_field=no",
    "hw.sensors.magnetic_field_uncalibrated=no",
    "hw.sensors.orientation=no",
    "hw.sensors.pressure=no",
    "hw.sensors.proximity=no",
    "hw.sensors.temperature=no",
    "hw.camera.back=none",
    "hw.camera.front=none",
];

/// Files the emulator writes again at each launch, and locks.
const PER_LAUNCH: [&str; 8] = [
    "snapshots",
    "tmpAdbCmds",
    "hardware-qemu.ini",
    "hardware-qemu.ini.lock",
    "multiinstance.lock",
    "emu-launch-params.txt",
    "read-snapshot.txt",
    "snapshot.trace",
];

fn copy_tree(from: &Path, to: &Path, skip: &[&str]) -> Result<()> {
    fs::create_dir_all(to).at(to)?;
    for entry in fs::read_dir(from).at(from)? {
        let entry = entry.at(from)?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        if skip.iter().any(|name| entry.file_name() == *name) {
            continue;
        }
        if entry.file_type().at(&source)?.is_dir() {
            copy_tree(&source, &target, &[])?;
        } else {
            fs::copy(&source, &target).at(&source)?;
        }
    }
    Ok(())
}

fn read_number(dir: &Path) -> Result<Option<u16>> {
    let path = dir.join("instance.json");
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(&path).at(&path)?;
    let identity: Option<Identity> = serde_json::from_str(&text).ok();
    identity
        .filter(|identity| identity.number < MAX_INSTANCES)
        .map(|identity| Some(identity.number))
        .ok_or_else(|| Error::Engine(format!("{} is damaged", path.display())))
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
        let instance = Instance::new(home.path(), "main").unwrap();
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
    fn an_older_instance_gets_new_settings_and_keeps_the_users_own() {
        let home = tempfile::tempdir().unwrap();
        let sdk = sdk_with(&["android-36/google_apis_playstore/x86_64"]);
        let sdk = Sdk::from_folder(sdk.path()).unwrap();
        let instance = Instance::new(home.path(), "main").unwrap();
        instance.prepare(&sdk).unwrap();
        let read = || fs::read_to_string(instance.config_path()).unwrap();
        let old = read()
            .replace("hw.gyroscope=no\n", "")
            .replace("hw.accelerometer=no", "hw.accelerometer = yes");
        fs::write(instance.config_path(), old).unwrap();
        instance.prepare(&sdk).unwrap();
        assert!(read().contains("hw.gyroscope=no\n"));
        assert!(!read().contains("hw.accelerometer=no"));

        assert!(read().contains("hw.cpu.ncore=1\n"));
        instance.set_cores(4).unwrap();
        assert!(read().contains("hw.cpu.ncore=4\n") && !read().contains("ncore=1"));
        assert!(instance.set_cores(0).is_err());
    }

    #[test]
    fn instances_get_their_own_ports_and_keep_them() {
        let home = tempfile::tempdir().unwrap();
        let sdk = sdk_with(&["android-36/google_apis_playstore/x86_64"]);
        let sdk = Sdk::from_folder(sdk.path()).unwrap();
        let make = |name: &str| {
            let instance = Instance::new(home.path(), name).unwrap();
            instance.prepare(&sdk).unwrap();
            instance
        };
        let (two, main, three) = (make("two"), make("main"), make("three"));
        assert_eq!((main.console_port(), main.grpc_port()), (5600, 8600));
        assert_eq!((two.console_port(), two.grpc_port()), (5602, 8601));
        assert_eq!(three.adb_port(), 5605);
        fs::remove_dir_all(two.dir()).unwrap();
        assert_eq!(make("three").adb_port(), 5605);
        assert_eq!(make("four").adb_port(), 5603);
        let all = Instance::all(home.path()).unwrap();
        let names: Vec<_> = all.iter().map(Instance::name).collect();
        assert_eq!(names, ["main", "four", "three"]);
        assert_eq!(main.display().unwrap(), (1600, 900));
        for bad in ["", "..", "a/b", "A", "a.b", &"a".repeat(21)] {
            assert!(Instance::new(home.path(), bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_clone_has_the_data_but_its_own_name_and_ports() {
        let home = tempfile::tempdir().unwrap();
        let sdk = sdk_with(&["android-36/google_apis_playstore/x86_64"]);
        let sdk = Sdk::from_folder(sdk.path()).unwrap();
        let main = Instance::new(home.path(), "main").unwrap();
        main.prepare(&sdk).unwrap();
        AdbKey::load_or_create(&main.emulator_home()).unwrap();
        fs::write(main.avd_dir().join("data.qcow2"), "saved").unwrap();
        fs::write(main.avd_dir().join("multiinstance.lock"), "").unwrap();

        let two = Instance::new(home.path(), "two").unwrap();
        main.clone_to(&two).unwrap();
        let read = |path: PathBuf| fs::read_to_string(path).unwrap();
        assert_eq!(read(two.avd_dir().join("data.qcow2")), "saved");
        assert!(!two.avd_dir().join("multiinstance.lock").exists());
        assert!(read(two.config_path()).starts_with("AvdId=two\n"));
        assert!(read(two.dir().join("avd/two.ini")).contains("two.avd"));
        assert_eq!(Instance::existing(home.path(), "two").unwrap().number, 1);
        two.prepare(&sdk).unwrap();
        assert!(main.clone_to(&two).is_err());
    }

    #[test]
    fn another_process_with_the_saved_pid_is_not_the_instance() {
        let home = tempfile::tempdir().unwrap();
        let instance = Instance::new(home.path(), "main").unwrap();
        fs::create_dir_all(instance.dir()).unwrap();
        let text = format!("{{\"pid\":{},\"started\":1}}", std::process::id());
        fs::write(instance.running_path(), text).unwrap();
        assert!(!instance.is_running());
        assert!(!instance.stop(Duration::ZERO).unwrap());
    }
}
