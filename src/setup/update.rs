use std::error::Error;
use std::fmt;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

const TAG_MARKER: &str = "/releases/tag/";
const EXECUTABLE_MODE: u32 = 0o755;

/// The release asset for a platform, as in install.sh: `rosetta-<os>-<arch>`.
/// `os` is `std::env::consts::OS` ("linux", "macos"), `arch` is `std::env::consts::ARCH`
/// ("x86_64", "aarch64"). Other values give `None`.
pub fn asset_name(os: &str, arch: &str) -> Option<String> {
    let supported = matches!(os, "linux" | "macos") && matches!(arch, "x86_64" | "aarch64");
    supported.then(|| format!("rosetta-{os}-{arch}"))
}

/// The tag at the end of a `/releases/tag/<tag>` URL, or `None`.
pub fn tag_from_latest_url(url: &str) -> Option<String> {
    let (_, tag) = url.split_once(TAG_MARKER)?;
    let tag = tag.trim_end_matches('/');
    (!tag.is_empty() && !tag.contains('/')).then(|| tag.to_string())
}

/// True when `tag` (with or without a leading `v`) equals `version`.
pub fn is_current(tag: &str, version: &str) -> bool {
    bare_version(tag) == bare_version(version)
}

/// `<repository>/releases/download/<tag>/<asset>`.
pub fn download_url(repository: &str, tag: &str, asset: &str) -> String {
    format!("{repository}/releases/download/{tag}/{asset}")
}

fn bare_version(tag: &str) -> &str {
    tag.strip_prefix('v').unwrap_or(tag)
}

/// The network, abstracted for tests.
pub trait Remote {
    /// The final URL after following `<repository>/releases/latest`.
    fn latest_url(&self) -> Result<String, String>;
    /// Downloads `url` to `dest`.
    fn download(&self, url: &str, dest: &Path) -> Result<(), String>;
}

/// The system `curl`. A non-zero exit gives `Err` with curl's stderr, trimmed.
pub struct Curl;

impl Remote for Curl {
    fn latest_url(&self) -> Result<String, String> {
        let latest = format!("{REPOSITORY}/releases/latest");
        run_curl(&[
            "-fsSL",
            "-o",
            "/dev/null",
            "-w",
            "%{url_effective}",
            &latest,
        ])
    }

    fn download(&self, url: &str, dest: &Path) -> Result<(), String> {
        let dest = dest.to_string_lossy();
        run_curl(&["-fsSL", url, "-o", &dest]).map(|_| ())
    }
}

fn run_curl(args: &[&str]) -> Result<String, String> {
    let output = Command::new("curl")
        .args(args)
        .output()
        .map_err(|_| "curl is required".to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    AlreadyCurrent { version: String },
    Updated { from: String, to: String },
}

#[derive(Debug)]
pub enum UpdateError {
    Unsupported { os: String, arch: String },
    NoRelease,
    Network(String),
    Verify(String),
    Install(String),
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UpdateError::Unsupported { os, arch } => {
                write!(f, "no release binary for {os} {arch}")
            }
            UpdateError::NoRelease => write!(f, "no release found at {REPOSITORY}/releases"),
            UpdateError::Network(error) => write!(f, "download failed: {error}"),
            UpdateError::Verify(error) => {
                write!(f, "the downloaded binary did not run: {error}")
            }
            UpdateError::Install(error) => write!(f, "cannot replace {error}"),
        }
    }
}

impl Error for UpdateError {}

/// Replaces `exe` with the latest release binary for `os` and `arch`. Returns
/// `AlreadyCurrent` when `version` is the latest tag. Until the final rename, every
/// failure leaves `exe` untouched and removes the temporary file written beside it.
pub fn update(
    remote: &dyn Remote,
    exe: &Path,
    version: &str,
    os: &str,
    arch: &str,
) -> Result<Outcome, UpdateError> {
    let asset = asset_name(os, arch).ok_or_else(|| UpdateError::Unsupported {
        os: os.to_string(),
        arch: arch.to_string(),
    })?;
    let latest_url = remote.latest_url().map_err(|err| {
        if err.contains("404") {
            UpdateError::NoRelease
        } else {
            UpdateError::Network(err)
        }
    })?;
    let tag = tag_from_latest_url(&latest_url).ok_or(UpdateError::NoRelease)?;
    if is_current(&tag, version) {
        return Ok(Outcome::AlreadyCurrent {
            version: version.to_string(),
        });
    }

    let file_name = exe.file_name().map(|name| name.to_string_lossy());
    let tmp = exe.with_file_name(format!(".{}.update", file_name.unwrap_or_default()));
    let swapped = download_verify_swap(remote, &tmp, exe, &tag, &asset);
    if swapped.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    swapped?;

    Ok(Outcome::Updated {
        from: version.to_string(),
        to: bare_version(&tag).to_string(),
    })
}

fn download_verify_swap(
    remote: &dyn Remote,
    tmp: &Path,
    exe: &Path,
    tag: &str,
    asset: &str,
) -> Result<(), UpdateError> {
    remote
        .download(&download_url(REPOSITORY, tag, asset), tmp)
        .map_err(UpdateError::Network)?;
    let install_error =
        |error: std::io::Error| UpdateError::Install(format!("{}: {error}", exe.display()));
    fs::set_permissions(tmp, fs::Permissions::from_mode(EXECUTABLE_MODE)).map_err(install_error)?;
    verify_version(tmp, bare_version(tag))?;
    fs::rename(tmp, exe).map_err(install_error)
}

fn verify_version(binary: &Path, version: &str) -> Result<(), UpdateError> {
    let output = Command::new(binary)
        .arg("--version")
        .output()
        .map_err(|error| UpdateError::Verify(error.to_string()))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(UpdateError::Verify(format!(
            "`--version` exited with {}: {}",
            output.status,
            stderr.trim()
        )));
    }
    if !stdout.contains(version) {
        return Err(UpdateError::Verify(format!(
            "`--version` printed {:?}, expected {version}",
            stdout.trim()
        )));
    }
    Ok(())
}
