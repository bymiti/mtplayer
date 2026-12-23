//! The `mtp` command line.

mod control_cmd;
mod play_cmd;
mod prompt;
mod sdk_cmd;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand, ValueEnum};
use mtp_sdk::{Authority, SetId};

#[derive(Parser)]
#[command(
    name = "mtp",
    version,
    about = "MTPlayer: runs Android games and apps on Windows"
)]
struct Cli {
    /// The MTPlayer home folder. Defaults to MTPLAYER_HOME, then %LOCALAPPDATA%\MTPlayer.
    #[arg(long, global = true, value_name = "DIR")]
    home: Option<PathBuf>,
    /// A manifest to use instead of the one in this release, for development and tests.
    #[arg(long, global = true, value_name = "FILE")]
    manifest: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Start Android, and install and open an app in it.
    Play(PlayArgs),
    /// Shut Android down.
    Stop(StopArgs),
    /// Show every Android instance.
    List,
    /// Copy a stopped instance with its apps, data and logins to a new one.
    Clone {
        /// The instance to copy.
        from: String,
        /// The new instance's name.
        to: String,
    },
    /// Play with keyboard and mouse, and copy the input to other instances.
    Controls(ControlsArgs),
    /// Play an operation that was recorded with F9 in `mtp controls`.
    Replay(ReplayArgs),
    /// Manage Google's packages and the Magisk binary.
    Sdk {
        #[command(subcommand)]
        command: SdkCommand,
    },
}

#[derive(Args)]
struct PlayArgs {
    /// An APK, XAPK, APKS or APKM file, or the package name of an installed app. Without
    /// it, only Android opens, with the Play Store.
    app: Option<String>,
    /// Use an Android SDK that is already on this PC instead of `mtp sdk install`. It is
    /// only read.
    #[arg(long, value_name = "DIR")]
    sdk: Option<PathBuf>,
    /// The instance to use. A new name creates one. Repeat it to do the same in several.
    #[arg(long, value_name = "NAME", default_value = mtp_engine::DEFAULT_INSTANCE)]
    instance: Vec<String>,
    /// How many processor cores Android gets, from its next start on. One is the default and
    /// usually the fastest. The README says why.
    #[arg(long, value_name = "N")]
    cores: Option<u32>,
}

#[derive(Args)]
struct StopArgs {
    /// The instances to stop.
    #[arg(default_value = mtp_engine::DEFAULT_INSTANCE)]
    instance: Vec<String>,
    /// Stop every running instance.
    #[arg(long, conflicts_with = "instance")]
    all: bool,
}

#[derive(Args)]
struct ControlsArgs {
    /// The instance whose window you play in.
    #[arg(long, value_name = "NAME", default_value = mtp_engine::DEFAULT_INSTANCE)]
    instance: String,
    /// An instance that gets the same input. Repeat it for several.
    #[arg(long, value_name = "NAME")]
    mirror: Vec<String>,
    /// The key map to use. By default it is the one of the app on screen.
    #[arg(long, value_name = "NAME", value_parser = control_cmd::parse_name)]
    keys: Option<String>,
}

#[derive(Args)]
struct ReplayArgs {
    /// The operation. It has the name of the key map it was recorded with.
    #[arg(value_parser = control_cmd::parse_name)]
    name: String,
    /// The instance to play it in. Repeat it for several.
    #[arg(long, value_name = "NAME", default_value = mtp_engine::DEFAULT_INSTANCE)]
    instance: Vec<String>,
    /// How many times to play it.
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..))]
    times: u32,
}

#[derive(Subcommand)]
enum SdkCommand {
    /// Show licenses, SDK roots, Magisk and pending downloads. Makes no network request.
    Status(StatusArgs),
    /// Accept the licenses, then download, check and install the pinned packages.
    Install(InstallArgs),
    /// Remove an SDK root, unused data, or the downloads.
    Remove(RemoveArgs),
    /// Show where a license comes from and, with --text, its full text and its hash.
    License(LicenseArgs),
}

#[derive(Args)]
struct StatusArgs {
    /// Hash every file and list each difference.
    #[arg(long)]
    verify: bool,
    /// Print JSON.
    #[arg(long)]
    json: bool,
    /// List every LICENSE and NOTICE file the packages ship.
    #[arg(long)]
    notices: bool,
}

#[derive(Args)]
struct InstallArgs {
    /// Hash already installed files instead of checking only their sizes.
    #[arg(long)]
    verify: bool,
    /// Keep the zips after the install finishes.
    #[arg(long)]
    keep_downloads: bool,
    /// Accept exactly this text of a license, without a prompt. Repeat for each pending
    /// license. Get the hash from `mtp sdk license <id> --text`.
    #[arg(long, value_name = "ID=SHA1", value_parser = sdk_cmd::parse_accept, requires = "on_behalf_of")]
    accept: Vec<(String, mtp_sdk::hash::Sha1Hex)>,
    /// On whose behalf --accept is given. "employer" states you have full legal authority
    /// to bind your employer to the license. There is no default.
    #[arg(long, value_enum, value_name = "WHO", requires = "accept")]
    on_behalf_of: Option<OnBehalfOf>,
}

#[derive(Clone, Copy, ValueEnum)]
enum OnBehalfOf {
    Personal,
    Employer,
}

impl From<OnBehalfOf> for Authority {
    fn from(value: OnBehalfOf) -> Self {
        match value {
            OnBehalfOf::Personal => Authority::Personal,
            OnBehalfOf::Employer => Authority::Employer,
        }
    }
}

#[derive(Args)]
#[command(group = clap::ArgGroup::new("target").required(true))]
struct RemoveArgs {
    /// The set to remove, such as 37.3.10-36r7-7599293-16fa3c4.
    #[arg(group = "target", value_parser = |s: &str| SetId::parse(s).map_err(|e| e.to_string()))]
    set: Option<SetId>,
    /// Remove every root that is neither current nor leased, and old Magisk versions.
    #[arg(long, group = "target")]
    unused: bool,
    /// Remove the zips and partial files MTPlayer downloaded, including ones from old pins.
    #[arg(long, group = "target")]
    downloads: bool,
    /// Remove a root even though instances lease it.
    #[arg(long)]
    force: bool,
}

#[derive(Args)]
struct LicenseArgs {
    /// android-sdk-license or gpl-3.0.
    id: String,
    /// Print the full text and its hash.
    #[arg(long)]
    text: bool,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Play(args) => play_cmd::play(cli.home, cli.manifest, args),
        Command::Stop(args) => play_cmd::stop(cli.home, args),
        Command::List => play_cmd::list(cli.home),
        Command::Clone { from, to } => play_cmd::clone(cli.home, &from, &to),
        Command::Controls(args) => control_cmd::controls(cli.home, args),
        Command::Replay(args) => control_cmd::replay(cli.home, args),
        Command::Sdk { command } => sdk_cmd::run(cli.home, cli.manifest, command),
    }
}
