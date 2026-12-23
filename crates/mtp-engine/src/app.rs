//! Reads an app file: one APK, or a zip of split APKs and OBB files (XAPK, APKS, APKM).

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Seek};
use std::path::{Path, PathBuf};

use mtp_sdk::manifest::is_safe_name;
use zip::ZipArchive;

use crate::manifest_xml::{self, Identity};
use crate::{At, Error, Result};

/// The native code Google's x86_64 images run. ARM64 goes through the image's translator.
const SUPPORTED_ABIS: [&str; 2] = ["x86_64", "arm64-v8a"];
const MAX_MANIFEST: u64 = 16 << 20;

/// An app that is ready to install.
#[derive(Debug)]
pub struct AppPackage {
    pub package: String,
    /// The base APK first, then its splits.
    pub apks: Vec<PathBuf>,
    /// OBB file names with the extracted files.
    pub obbs: Vec<(String, PathBuf)>,
}

/// True for a valid Android package name, which is then also safe in a shell command.
pub fn is_package_name(name: &str) -> bool {
    name.contains('.')
        && name.split('.').all(|part| {
            part.starts_with(|c: char| c.is_ascii_alphabetic())
                && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

struct Apk {
    path: PathBuf,
    identity: Identity,
    abis: BTreeSet<String>,
}

impl Apk {
    fn is_base(&self) -> bool {
        self.identity.split.is_none()
    }
}

fn any_supported(abis: &BTreeSet<String>) -> bool {
    abis.is_empty() || SUPPORTED_ABIS.iter().any(|abi| abis.contains(*abi))
}

impl AppPackage {
    /// Reads `path`. Parts of a zip of APKs are extracted into `scratch`.
    pub fn open(path: &Path, scratch: &Path) -> Result<Self> {
        let bad = |message: String| Error::App {
            path: path.to_path_buf(),
            message,
        };
        let mut zip = open_zip(path)?;
        let (mut apks, mut obbs) = (Vec::new(), Vec::new());
        if zip.index_for_name("AndroidManifest.xml").is_some() {
            apks.push(read_apk(path)?);
        } else {
            fs::create_dir_all(scratch).at(scratch)?;
            for i in 0..zip.len() {
                let mut entry = zip.by_index(i).map_err(|e| bad(e.to_string()))?;
                let name = entry.name().map_err(|e| bad(e.to_string()))?.into_owned();
                let leaf = name.rsplit('/').next().unwrap_or_default();
                let extension = match leaf.to_ascii_lowercase().rsplit_once('.') {
                    Some((_, "apk")) => "apk",
                    Some((_, "obb")) => "obb",
                    _ => continue,
                };
                // bundletool keeps complete APKs for old devices next to the splits.
                if name.starts_with("standalones/") || name.starts_with("instant/") {
                    continue;
                }
                // The host name comes from the index, so a hostile entry can't pick a path.
                let target = scratch.join(format!("{i}.{extension}"));
                let mut file = File::create(&target).at(&target)?;
                io::copy(&mut entry, &mut file).at(&target)?;
                if extension == "apk" {
                    apks.push(read_apk(&target)?);
                } else if is_safe_name(leaf) {
                    obbs.push((leaf.to_string(), target));
                } else {
                    return Err(bad(format!("unsafe OBB name {leaf:?}")));
                }
            }
        }

        let abis: BTreeSet<_> = apks.iter().flat_map(|a| a.abis.iter().cloned()).collect();
        if !any_supported(&abis) {
            let found = abis.into_iter().collect::<Vec<_>>().join(", ");
            return Err(bad(format!(
                "this app only has {found} code, and Google's image runs x86_64 and arm64-v8a"
            )));
        }
        // An ABI split for another processor would only make Android refuse the whole app.
        apks.retain(|apk| apk.is_base() || any_supported(&apk.abis));
        apks.sort_by_key(|apk| !apk.is_base());
        let package = match apks.first() {
            Some(apk) if apk.is_base() => apk.identity.package.clone(),
            _ => return Err(bad("there is no base APK inside".into())),
        };
        if !is_package_name(&package) {
            return Err(bad(format!("bad package name {package:?}")));
        }
        let bases = apks.iter().filter(|apk| apk.is_base()).count();
        if bases > 1 || apks.iter().any(|apk| apk.identity.package != package) {
            return Err(bad("it holds more than one app".into()));
        }
        Ok(Self {
            package,
            apks: apks.into_iter().map(|apk| apk.path).collect(),
            obbs,
        })
    }
}

fn open_zip(path: &Path) -> Result<ZipArchive<BufReader<File>>> {
    let file = BufReader::new(File::open(path).at(path)?);
    ZipArchive::new(file).map_err(|e| Error::App {
        path: path.to_path_buf(),
        message: format!("not an APK, XAPK, APKS or APKM file ({e})"),
    })
}

fn read_apk(path: &Path) -> Result<Apk> {
    let mut zip = open_zip(path)?;
    let identity = read_identity(&mut zip).ok_or_else(|| Error::App {
        path: path.to_path_buf(),
        message: "its AndroidManifest.xml can't be read".into(),
    })?;
    let abis = zip
        .file_names()
        .filter_map(|name| {
            let name = name.ok()?;
            let (abi, library) = name.strip_prefix("lib/")?.split_once('/')?;
            library.ends_with(".so").then(|| abi.to_string())
        })
        .collect();
    Ok(Apk {
        path: path.to_path_buf(),
        identity,
        abis,
    })
}

fn read_identity(zip: &mut ZipArchive<impl Read + Seek>) -> Option<Identity> {
    let entry = zip.by_name("AndroidManifest.xml").ok()?;
    let mut data = Vec::new();
    entry.take(MAX_MANIFEST).read_to_end(&mut data).ok()?;
    manifest_xml::identity(&data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest_xml::tests::binary_manifest;
    use std::io::{Cursor, Write};
    use zip::write::{SimpleFileOptions, ZipWriter};

    fn zip_of(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    fn apk(split: Option<&str>, abis: &[&str]) -> Vec<u8> {
        let manifest = binary_manifest("com.example.game", split, true);
        let names: Vec<_> = abis.iter().map(|a| format!("lib/{a}/libgame.so")).collect();
        let mut files = vec![("AndroidManifest.xml", manifest)];
        files.extend(names.iter().map(|name| (name.as_str(), vec![1])));
        zip_of(&files)
    }

    fn open(data: Vec<u8>) -> Result<AppPackage> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.bin");
        fs::write(&path, data).unwrap();
        AppPackage::open(&path, &dir.path().join("scratch"))
    }

    #[test]
    fn a_plain_apk_opens_with_or_without_native_code() {
        for abis in [&[][..], &["arm64-v8a"], &["armeabi-v7a", "x86_64"]] {
            assert_eq!(open(apk(None, abis)).unwrap().package, "com.example.game");
        }
    }

    #[test]
    fn a_32_bit_only_app_is_refused_by_name() {
        let error = open(apk(None, &["armeabi-v7a"])).unwrap_err().to_string();
        assert!(error.contains("only has armeabi-v7a"), "{error}");
    }

    #[test]
    fn an_xapk_gives_base_first_drops_foreign_splits_and_keeps_obbs() {
        let arm64 = apk(Some("config.arm64_v8a"), &["arm64-v8a"]);
        let arm32 = apk(Some("config.armeabi_v7a"), &["armeabi-v7a"]);
        let app = open(zip_of(&[
            ("config.arm64_v8a.apk", arm64),
            ("config.armeabi_v7a.apk", arm32),
            ("com.example.game.apk", apk(None, &[])),
            ("Android/obb/com.example.game/main.1.game.obb", vec![5]),
            ("icon.png", vec![0]),
        ]))
        .unwrap();
        let names: Vec<_> = app.apks.iter().map(|p| p.file_name().unwrap()).collect();
        assert_eq!(names, ["2.apk", "0.apk"]);
        assert_eq!(app.obbs[0].0, "main.1.game.obb");
    }

    #[test]
    fn unsafe_or_unusable_files_are_refused() {
        let obb = zip_of(&[("a.apk", apk(None, &[])), ("x/$(reboot).obb", vec![1])]);
        let splits = zip_of(&[("a.apk", apk(Some("config.en"), &[]))]);
        let two = zip_of(&[("a.apk", apk(None, &[])), ("b.apk", apk(None, &[]))]);
        for (data, expected) in [
            (obb, "unsafe OBB"),
            (splits, "no base APK"),
            (two, "more than one app"),
            (b"text".to_vec(), "not an APK"),
        ] {
            let error = open(data).unwrap_err().to_string();
            assert!(error.contains(expected), "{error}");
        }
    }

    #[test]
    fn package_names_are_shell_safe() {
        assert!(is_package_name("com.example_2.Game"));
        for bad in [
            "game",
            "com..x",
            "com.2x",
            "a.b;reboot",
            "a.b c",
            ".a.b",
            "",
        ] {
            assert!(!is_package_name(bad), "{bad}");
        }
    }
}
