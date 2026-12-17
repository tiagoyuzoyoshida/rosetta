use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use rosetta::setup::update::{
    asset_name, download_url, is_current, tag_from_latest_url, update, Outcome, Remote,
    UpdateError, REPOSITORY,
};
use tempfile::TempDir;

const OLD_BINARY: &[u8] = b"old binary";
const LATEST_URL: &str = "https://github.com/o/r/releases/tag/v9.9.9";

// A script being written holds a write descriptor that a concurrent spawn
// inherits until its exec; executing the script then fails with ETXTBSY.
static PROCESS_LOCK: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    PROCESS_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

struct Fake {
    latest: Result<String, String>,
    binary: Option<PathBuf>,
}

impl Remote for Fake {
    fn latest_url(&self) -> Result<String, String> {
        self.latest.clone()
    }

    fn download(&self, _url: &str, dest: &Path) -> Result<(), String> {
        let source = self.binary.as_ref().ok_or("offline")?;
        fs::copy(source, dest)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

struct Setup {
    dir: TempDir,
    exe: PathBuf,
}

fn setup() -> Setup {
    let dir = TempDir::new().unwrap();
    let exe = dir.path().join("rosetta");
    fs::write(&exe, OLD_BINARY).unwrap();
    Setup { dir, exe }
}

fn fake_binary(setup: &Setup, version_line: &str, version_exit: u8) -> PathBuf {
    let path = setup.dir.path().join("downloaded");
    let script = format!(
        "#!/bin/sh\ncase \"$1\" in\n  --version) echo '{version_line}'; exit {version_exit} ;;\nesac\n",
    );
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    path
}

fn leftovers(setup: &Setup) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(setup.dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".update"))
        .collect();
    names.sort();
    names
}

fn run(setup: &Setup, remote: &Fake, version: &str) -> Result<Outcome, UpdateError> {
    update(remote, &setup.exe, version, "linux", "x86_64")
}

#[test]
fn asset_name_covers_four_platforms() {
    assert_eq!(
        asset_name("linux", "x86_64").as_deref(),
        Some("rosetta-linux-x86_64")
    );
    assert_eq!(
        asset_name("linux", "aarch64").as_deref(),
        Some("rosetta-linux-aarch64")
    );
    assert_eq!(
        asset_name("macos", "x86_64").as_deref(),
        Some("rosetta-macos-x86_64")
    );
    assert_eq!(
        asset_name("macos", "aarch64").as_deref(),
        Some("rosetta-macos-aarch64")
    );
    assert_eq!(asset_name("windows", "x86_64"), None);
    assert_eq!(asset_name("linux", "riscv64"), None);
}

#[test]
fn tag_from_latest_url_reads_tag_and_rejects_others() {
    assert_eq!(
        tag_from_latest_url("https://github.com/o/r/releases/tag/v1.2.3").as_deref(),
        Some("v1.2.3")
    );
    assert_eq!(tag_from_latest_url("https://github.com/o/r/releases"), None);
    assert_eq!(
        tag_from_latest_url("https://github.com/o/r/releases/tag/"),
        None
    );
}

#[test]
fn is_current_ignores_v_prefix() {
    assert!(is_current("v0.1.0", "0.1.0"));
    assert!(is_current("0.1.0", "0.1.0"));
    assert!(is_current("v0.1.0", "v0.1.0"));
    assert!(!is_current("v0.2.0", "0.1.0"));
}

#[test]
fn download_url_matches_install_sh() {
    assert_eq!(
        download_url("https://github.com/o/r", "v1.2.3", "rosetta-linux-x86_64"),
        "https://github.com/o/r/releases/download/v1.2.3/rosetta-linux-x86_64"
    );
}

#[test]
fn already_current_leaves_binary_untouched() {
    let _guard = serial();
    let setup = setup();
    let remote = Fake {
        latest: Ok(LATEST_URL.into()),
        binary: None,
    };
    let outcome = run(&setup, &remote, "9.9.9").unwrap();
    assert_eq!(
        outcome,
        Outcome::AlreadyCurrent {
            version: "9.9.9".into()
        }
    );
    assert_eq!(fs::read(&setup.exe).unwrap(), OLD_BINARY);
    assert!(leftovers(&setup).is_empty());
}

#[test]
fn newer_release_replaces_binary() {
    let _guard = serial();
    let setup = setup();
    let binary = fake_binary(&setup, "rosetta 9.9.9", 0);
    let remote = Fake {
        latest: Ok(LATEST_URL.into()),
        binary: Some(binary.clone()),
    };
    let outcome = run(&setup, &remote, "0.1.0").unwrap();
    assert_eq!(
        outcome,
        Outcome::Updated {
            from: "0.1.0".into(),
            to: "9.9.9".into()
        }
    );
    assert_eq!(fs::read(&setup.exe).unwrap(), fs::read(&binary).unwrap());
    assert!(leftovers(&setup).is_empty());
}

#[test]
fn download_failure_leaves_binary_and_no_temp() {
    let _guard = serial();
    let setup = setup();
    let remote = Fake {
        latest: Ok(LATEST_URL.into()),
        binary: None,
    };
    let error = run(&setup, &remote, "0.1.0").unwrap_err();
    assert_eq!(error.to_string(), "download failed: offline");
    assert_eq!(fs::read(&setup.exe).unwrap(), OLD_BINARY);
    assert!(leftovers(&setup).is_empty());
}

#[test]
fn bad_binary_fails_verification_and_leaves_binary() {
    let _guard = serial();
    let setup = setup();
    let remote = Fake {
        latest: Ok(LATEST_URL.into()),
        binary: Some(fake_binary(&setup, "rosetta 9.9.9", 1)),
    };
    let error = run(&setup, &remote, "0.1.0").unwrap_err();
    assert!(matches!(error, UpdateError::Verify(_)), "{error}");
    assert_eq!(fs::read(&setup.exe).unwrap(), OLD_BINARY);
    assert!(leftovers(&setup).is_empty());
}

#[test]
fn wrong_version_fails_verification() {
    let _guard = serial();
    let setup = setup();
    let remote = Fake {
        latest: Ok(LATEST_URL.into()),
        binary: Some(fake_binary(&setup, "rosetta 1.0.0", 0)),
    };
    let error = run(&setup, &remote, "0.1.0").unwrap_err();
    assert!(matches!(error, UpdateError::Verify(_)), "{error}");
    assert_eq!(fs::read(&setup.exe).unwrap(), OLD_BINARY);
    assert!(leftovers(&setup).is_empty());
}

#[test]
fn no_release_is_an_error() {
    let _guard = serial();
    let setup = setup();
    let remote = Fake {
        latest: Ok("https://github.com/o/r/releases".into()),
        binary: None,
    };
    let error = run(&setup, &remote, "0.1.0").unwrap_err();
    assert!(matches!(error, UpdateError::NoRelease));
    assert_eq!(
        error.to_string(),
        format!("no release found at {REPOSITORY}/releases")
    );
    assert_eq!(fs::read(&setup.exe).unwrap(), OLD_BINARY);
    assert!(leftovers(&setup).is_empty());
}

#[test]
fn unsupported_platform_is_an_error() {
    let _guard = serial();
    let setup = setup();
    let remote = Fake {
        latest: Ok(LATEST_URL.into()),
        binary: None,
    };
    let error = update(&remote, &setup.exe, "0.1.0", "windows", "x86_64").unwrap_err();
    assert_eq!(error.to_string(), "no release binary for windows x86_64");
    assert_eq!(fs::read(&setup.exe).unwrap(), OLD_BINARY);
}

#[test]
fn latest_url_404_maps_to_no_release_while_other_errors_stay_network() {
    let _guard = serial();
    let setup = setup();
    let not_found = Fake {
        latest: Err("curl: (22) The requested URL returned error: 404".into()),
        binary: None,
    };
    let error = run(&setup, &not_found, "0.1.0").unwrap_err();
    assert!(matches!(error, UpdateError::NoRelease));
    assert_eq!(
        error.to_string(),
        format!("no release found at {REPOSITORY}/releases")
    );

    let offline = Fake {
        latest: Err("curl: (6) Could not resolve host".into()),
        binary: None,
    };
    let error = run(&setup, &offline, "0.1.0").unwrap_err();
    assert!(matches!(error, UpdateError::Network(_)));
    assert_eq!(
        error.to_string(),
        "download failed: curl: (6) Could not resolve host"
    );
}
