//! Runs Android instances on Google's stock emulator, and installs and opens apps in it.
//! It only reads the SDK root it is given; everything it writes goes under the MTPlayer home.
#![deny(unsafe_code)]

mod app;
mod instance;
mod manifest_xml;
mod windows;

use std::path::PathBuf;

pub use app::{AppPackage, is_package_name};
pub use instance::{Android, DEFAULT_INSTANCE, Endpoint, Instance, Sdk};

/// Why an instance or an app could not run.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}: {source}", path.display())]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error(transparent)]
    Adb(#[from] mtp_adb::Error),
    #[error(transparent)]
    Sdk(#[from] mtp_sdk::Error),
    #[error("{}: {message}", path.display())]
    App { path: PathBuf, message: String },
    #[error("{0}")]
    Engine(String),
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) trait At<T> {
    fn at(self, path: impl Into<PathBuf>) -> Result<T>;
}

impl<T> At<T> for std::io::Result<T> {
    fn at(self, path: impl Into<PathBuf>) -> Result<T> {
        self.map_err(|source| Error::Io {
            path: path.into(),
            source,
        })
    }
}
