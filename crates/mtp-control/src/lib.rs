//! Game controls for running instances: key maps, mouse look, recorded operations, and the
//! same input for several instances at once.
#![deny(unsafe_code)]

mod desktop;
mod emulator;
mod key;
mod keymap;
mod mapper;
mod operation;
mod session;

use std::path::{Path, PathBuf};
use std::time::Instant;

pub use emulator::Target;
pub use key::Key;
pub use keymap::{Binding, KeyMap, Point};
pub use mapper::{Mapper, Touch};
pub use operation::{Operation, Step};
pub use session::{Files, Session, Sink};

use emulator::Emulators;

/// Why the controls can't run.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}: {message}", path.display())]
    File { path: PathBuf, message: String },
    #[error("{0}")]
    Control(String),
}

impl Error {
    pub(crate) fn file(path: &Path, message: impl ToString) -> Self {
        Self::File {
            path: path.to_path_buf(),
            message: message.to_string(),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Controls the first target from its own window, and copies the input to the others. Returns
/// when that window closes or the user presses Ctrl+C.
pub fn control(console_port: u16, targets: Vec<Target>, files: Files) -> Result<()> {
    let (width, height) = targets
        .first()
        .map(|target| target.display)
        .ok_or_else(|| Error::Control("there is no instance to control".into()))?;
    let emulators = Emulators::connect(targets)?;
    let session = Session::new(files, width as f32 / height as f32, emulators)?;
    desktop::run(console_port, session)
}

/// Plays a recorded operation on every target, `times` times.
pub fn replay(targets: Vec<Target>, path: &Path, times: u32) -> Result<()> {
    let operation = Operation::load(path)?;
    let mut emulators = Emulators::connect(targets)?;
    for _ in 0..times {
        let started = Instant::now();
        for step in &operation.steps {
            let due = std::time::Duration::from_millis(step.ms);
            std::thread::sleep(due.saturating_sub(started.elapsed()));
            emulators.touches(&[step.touch]);
        }
    }
    Ok(())
}
