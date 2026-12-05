//! Checking GitHub for a newer release on startup, and installing it.
//!
//! The check runs on a background thread and never blocks the app. Where
//! DB Napkin was installed from its .deb (Linux) or is a normal .app (macOS),
//! "Update now" downloads and installs the new version in place; otherwise
//! (on Windows, or when built from source) it opens the release page. A
//! Flatpak or snap is kept up to date by its store, so it doesn't check.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub const RELEASES_API: &str = "https://api.github.com/repos/gmiddleton/db-napkin/releases/latest";
pub const RELEASES_PAGE: &str = "https://github.com/gmiddleton/db-napkin/releases/latest";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    /// e.g. "2.6.0"
    pub version: String,
    /// The release's web page.
    pub page: String,
    /// The download for this kind of computer, if the release has one.
    pub asset: Option<String>,
}

/// What the update bar shows.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Idle,
    Available(Release),
    Downloading { release: Release, done: u64, total: Option<u64> },
    Installing(Release),
    Installed(Release),
    Failed { release: Release, message: String },
}

/// How "Update now" can install on this computer.
#[derive(Clone, Debug, PartialEq)]
pub enum Method {
    /// Installed from the .deb: download it and install with apt.
    Deb,
    /// A macOS app bundle at this path: replace it with the one in the .dmg.
    MacApp(PathBuf),
    /// A Flatpak or a snap: the store updates it, so there's no check.
    Store,
    /// Anything else (e.g. built from source): open the release page.
    Browser,
}

/// "v2.6.0" or "2.6.0" as numbers; anything after the three numbers is ignored.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim().trim_start_matches('v');
    let mut parts = s.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty());
    let mut n = || parts.next()?.parse::<u64>().ok();
    Some((n()?, n()?, n()?))
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    matches!((parse_version(latest), parse_version(current)), (Some(l), Some(c)) if l > c)
}

/// The release file for this kind of computer.
pub fn asset_name() -> Option<&'static str> {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("db-napkin_amd64.deb")
    } else if cfg!(target_os = "macos") {
        Some("DB-Napkin.dmg")
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some("DB-Napkin.exe")
    } else {
        None
    }
}

/// Reads GitHub's "latest release" JSON.
pub fn parse_release(json: &str, asset: Option<&str>) -> Option<Release> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let tag = v.get("tag_name")?.as_str()?;
    let (a, b, c) = parse_version(tag)?;
    let page = v.get("html_url").and_then(|u| u.as_str()).unwrap_or(RELEASES_PAGE).to_string();
    let asset = asset.and_then(|name| {
        v.get("assets")?.as_array()?.iter().find_map(|x| {
            (x.get("name")?.as_str()? == name).then(|| x.get("browser_download_url")?.as_str().map(String::from))?
        })
    });
    Some(Release { version: format!("{a}.{b}.{c}"), page, asset })
}

/// Network errors in plain words.
fn describe(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(404) => "the download wasn't found".to_string(),
        ureq::Error::StatusCode(code) => format!("the server replied with error {code}"),
        ureq::Error::Timeout(_) => "the connection timed out".to_string(),
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed => "couldn't connect; are you online?".to_string(),
        other => other.to_string(),
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .user_agent(format!("db-napkin/{CURRENT}"))
        .build()
        .into()
}

/// Asks GitHub for the latest release. `Ok(None)` means up to date.
pub fn check(api: &str) -> Result<Option<Release>, String> {
    let mut resp = agent()
        .get(api)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(describe)?;
    let body = resp.body_mut().read_to_string().map_err(describe)?;
    let release = parse_release(&body, asset_name()).ok_or("unexpected reply from GitHub")?;
    Ok(is_newer(&release.version, CURRENT).then_some(release))
}

/// Downloads `url` to `dest`, reporting (bytes so far, total if known).
pub fn download(url: &str, dest: &Path, mut progress: impl FnMut(u64, Option<u64>)) -> Result<(), String> {
    let mut resp = agent().get(url).call().map_err(describe)?;
    let total = resp.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse().ok());
    let mut reader = resp.body_mut().with_config().limit(500 * 1024 * 1024).reader();
    let mut file = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut done = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        std::io::Write::write_all(&mut file, &buf[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        progress(done, total);
    }
    Ok(())
}

fn run(cmd: &mut Command) -> Result<std::process::Output, String> {
    cmd.output().map_err(|e| format!("couldn't run {:?}: {e}", cmd.get_program()))
}

fn is_root() -> bool {
    run(Command::new("id").arg("-u")).is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "0")
}

/// Works out how this copy of DB Napkin can be updated.
pub fn install_method() -> Method {
    let Ok(exe) = std::env::current_exe() else { return Method::Browser };
    if cfg!(target_os = "linux") && from_store(&exe, std::env::var_os("SNAP").map(PathBuf::from).as_deref(), Path::new("/.flatpak-info").exists()) {
        return Method::Store;
    }
    if cfg!(target_os = "linux") && asset_name().is_some() {
        let from_deb = exe.canonicalize().ok().as_deref() == Some(Path::new("/usr/bin/db-napkin"))
            && run(Command::new("dpkg-query").args(["-W", "db-napkin"])).is_ok_and(|o| o.status.success());
        if from_deb {
            return Method::Deb;
        }
    }
    if cfg!(target_os = "macos") {
        // …/DB Napkin.app/Contents/MacOS/db-napkin
        if let Some(bundle) = exe.ancestors().nth(3).filter(|b| b.extension().is_some_and(|e| e == "app")) {
            let writable = bundle.parent().is_some_and(|dir| {
                let probe = dir.join(".db-napkin-write-test");
                let ok = std::fs::write(&probe, b"").is_ok();
                let _ = std::fs::remove_file(&probe);
                ok
            });
            if writable {
                return Method::MacApp(bundle.to_path_buf());
            }
        }
    }
    Method::Browser
}

/// Whether this copy is a Flatpak (the sandbox has /.flatpak-info) or a snap
/// (it runs from inside $SNAP). Other apps' snaps can pass $SNAP on to
/// programs they start, so the variable alone isn't enough.
fn from_store(exe: &Path, snap: Option<&Path>, flatpak_info: bool) -> bool {
    flatpak_info || snap.is_some_and(|dir| !dir.as_os_str().is_empty() && exe.starts_with(dir))
}

/// Installs a downloaded .deb with apt, asking for the password through the
/// desktop's usual prompt (pkexec) unless already running as root.
pub fn install_deb(deb: &Path) -> Result<(), String> {
    let deb = deb.to_string_lossy().to_string();
    let out = if is_root() {
        run(Command::new("apt-get").args(["install", "-y", &deb]).env("DEBIAN_FRONTEND", "noninteractive"))?
    } else {
        run(Command::new("pkexec").args(["env", "DEBIAN_FRONTEND=noninteractive", "apt-get", "install", "-y", &deb]))
            .map_err(|_| "couldn't ask for your password (pkexec isn't installed)".to_string())?
    };
    match out.status.code() {
        Some(0) => Ok(()),
        // pkexec: the password prompt was dismissed or refused.
        Some(126) | Some(127) => Err("the update was cancelled".to_string()),
        _ => {
            let err = String::from_utf8_lossy(&out.stderr);
            let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("apt couldn't install it");
            Err(last.trim().to_string())
        }
    }
}

/// Replaces the app bundle with the one inside a downloaded .dmg.
pub fn install_mac(dmg: &Path, bundle: &Path) -> Result<(), String> {
    let mount = std::env::temp_dir().join(format!("db-napkin-update-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&mount);
    let attach = run(Command::new("hdiutil").arg("attach").arg("-nobrowse").arg("-readonly").arg("-mountpoint").arg(&mount).arg(dmg))?;
    if !attach.status.success() {
        return Err("couldn't open the downloaded disk image".to_string());
    }
    let result = (|| {
        let src = std::fs::read_dir(&mount)
            .map_err(|e| e.to_string())?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .find(|p| p.extension().is_some_and(|e| e == "app"))
            .ok_or("the disk image has no app in it")?;
        let fresh = bundle.with_extension("app.new");
        let old = bundle.with_extension("app.old");
        let _ = std::fs::remove_dir_all(&fresh);
        let _ = std::fs::remove_dir_all(&old);
        if !run(Command::new("ditto").arg(&src).arg(&fresh))?.status.success() {
            return Err("couldn't copy the new version".to_string());
        }
        std::fs::rename(bundle, &old).map_err(|e| e.to_string())?;
        if let Err(e) = std::fs::rename(&fresh, bundle) {
            let _ = std::fs::rename(&old, bundle);
            return Err(e.to_string());
        }
        let _ = std::fs::remove_dir_all(&old);
        Ok(())
    })();
    let _ = run(Command::new("hdiutil").arg("detach").arg("-quiet").arg(&mount));
    result
}

/// Starts the newly installed version, opening `file` if given.
pub fn relaunch(method: &Method, file: Option<&Path>) {
    let mut cmd = match method {
        Method::Deb => Command::new("/usr/bin/db-napkin"),
        Method::MacApp(bundle) => {
            let mut c = Command::new("open");
            c.arg("-n").arg(bundle);
            if file.is_some() {
                c.arg("--args");
            }
            c
        }
        Method::Store | Method::Browser => return,
    };
    if let Some(f) = file {
        cmd.arg(f);
    }
    let _ = cmd.spawn();
}

/// Opens a web page in the default browser.
pub fn open_url(url: &str) {
    // On Windows, Explorer hands a web address to the default browser.
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    let _ = Command::new(opener).arg(url).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(parse_version("v2.6.0"), Some((2, 6, 0)));
        assert_eq!(parse_version("2.10.3-beta"), Some((2, 10, 3)));
        assert_eq!(parse_version("nope"), None);
        assert!(is_newer("v2.6.0", "2.5.0"));
        assert!(is_newer("2.10.0", "2.9.9"));
        assert!(!is_newer("v2.5.0", "2.5.0"));
        assert!(!is_newer("v2.4.9", "2.5.0"));
        assert!(!is_newer("garbage", "2.5.0"));
    }

    #[test]
    fn reads_githubs_release_json() {
        let json = r#"{
            "tag_name": "v2.6.0",
            "html_url": "https://github.com/gmiddleton/db-napkin/releases/tag/v2.6.0",
            "assets": [
                {"name": "DB-Napkin.dmg", "browser_download_url": "https://example.com/DB-Napkin.dmg"},
                {"name": "db-napkin_amd64.deb", "browser_download_url": "https://example.com/db-napkin_amd64.deb"}
            ]
        }"#;
        let r = parse_release(json, Some("db-napkin_amd64.deb")).unwrap();
        assert_eq!(r.version, "2.6.0");
        assert_eq!(r.page, "https://github.com/gmiddleton/db-napkin/releases/tag/v2.6.0");
        assert_eq!(r.asset.as_deref(), Some("https://example.com/db-napkin_amd64.deb"));
        assert_eq!(parse_release(json, Some("other.zip")).unwrap().asset, None);
        assert!(parse_release("{}", None).is_none());
    }

    #[test]
    fn recognises_flatpaks_and_snaps() {
        let snap = Path::new("/snap/db-napkin/42");
        assert!(from_store(Path::new("/app/bin/db-napkin"), None, true));
        assert!(from_store(&snap.join("bin/db-napkin"), Some(snap), false));
        // Started from another app's snap, such as a terminal in a snapped editor.
        assert!(!from_store(Path::new("/usr/bin/db-napkin"), Some(Path::new("/snap/code/180")), false));
        assert!(!from_store(Path::new("/usr/bin/db-napkin"), Some(Path::new("")), false));
        assert!(!from_store(Path::new("/usr/bin/db-napkin"), None, false));
    }


    #[test]
    fn appstream_lists_this_release_first() {
        // Software centres show the newest <release>; each version needs one.
        let metainfo = include_str!("../packaging/linux/io.github.gmiddleton.db-napkin.metainfo.xml");
        let first = metainfo.split("<release version=\"").nth(1).and_then(|r| r.split('"').next());
        assert_eq!(first, Some(CURRENT), "add a <release> for {CURRENT} to the top of the metainfo's <releases>");
    }

}
