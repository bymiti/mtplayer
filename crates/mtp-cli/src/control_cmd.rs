//! `mtp controls` and `mtp replay`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use mtp_control::{Files, Target};
use mtp_engine::{Error, Instance, Result};

use crate::play_cmd::finish;
use crate::sdk_cmd::resolve_home;
use crate::{ControlsArgs, ReplayArgs};

const ANSWER_TIMEOUT: Duration = Duration::from_secs(20);

pub fn controls(home: Option<PathBuf>, args: ControlsArgs) -> ExitCode {
    finish(run_controls(home, args))
}

pub fn replay(home: Option<PathBuf>, args: ReplayArgs) -> ExitCode {
    finish(run_replay(home, &args))
}

/// A name that is also safe as a file name.
pub fn parse_name(value: &str) -> std::result::Result<String, String> {
    match mtp_sdk::manifest::is_safe_name(value) {
        true => Ok(value.to_string()),
        false => Err("use letters, digits, dots, - and _".into()),
    }
}

fn operation_path(home: &Path, name: &str) -> PathBuf {
    home.join("operations").join(format!("{name}.json"))
}

/// Finds how to reach each instance, and refuses one that is named twice.
fn targets(home: &Path, names: &[String]) -> Result<(u16, Vec<Target>)> {
    let mut leader = 0;
    let mut found = Vec::<Target>::new();
    for name in names {
        if found.iter().any(|target| target.name == *name) {
            return Err(Error::Engine(format!("{name} is named twice")));
        }
        let endpoint = Instance::existing(home, name)?.endpoint()?;
        if found.is_empty() {
            leader = endpoint.console_port;
        }
        found.push(Target {
            name: name.clone(),
            port: endpoint.grpc_port,
            token: endpoint.token,
            display: endpoint.display,
        });
    }
    Ok((leader, found))
}

fn failed(error: mtp_control::Error) -> Error {
    Error::Engine(error.to_string())
}

fn run_controls(home: Option<PathBuf>, args: ControlsArgs) -> Result<()> {
    let (home, _) = resolve_home(home)?;
    let names: Vec<_> = [args.instance].into_iter().chain(args.mirror).collect();
    let (console_port, targets) = targets(&home, &names)?;
    let keys = match args.keys {
        Some(keys) => keys,
        None => Instance::existing(&home, &names[0])?
            .wait_until_ready(ANSWER_TIMEOUT)?
            .front_app()?
            .unwrap_or_else(|| "default".into()),
    };
    let files = Files {
        keymap: home.join("keymaps").join(format!("{keys}.json")),
        operation: operation_path(&home, &keys),
    };
    println!("playing  {}", names[0]);
    if names.len() > 1 {
        println!("mirror   {}", names[1..].join(", "));
    }
    println!("keys     {}", files.keymap.display());
    println!("F7 show or hide keys, F8 edit keys, F9 record, F10 replay, F12 mapping on or off");
    println!("Ctrl+C here ends it");
    mtp_control::control(console_port, targets, files).map_err(failed)
}

fn run_replay(home: Option<PathBuf>, args: &ReplayArgs) -> Result<()> {
    let (home, _) = resolve_home(home)?;
    let path = operation_path(&home, &args.name);
    if !path.exists() {
        return Err(Error::Engine(format!(
            "there is no operation {}. Record one with F9 in `mtp controls`.",
            args.name
        )));
    }
    let (_, targets) = targets(&home, &args.instance)?;
    mtp_control::replay(targets, &path, args.times).map_err(failed)
}
