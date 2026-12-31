//! For the `build.rs` of a Soapbox game. Puts the files the game needs next
//! to the program, so it also runs when started outside of Cargo, and lists
//! them for the packaging scripts.
//!
//! Call this inside `fn main()` in your game's `build.rs`.
//!
//! ```no_run
//! soapbox_build::Files::new().copy();
//! ```
//!
//! Add `soapbox-build` under `[build-dependencies]`. Use [`Files::with`] for
//! your own assets and [`Files::with_as`] to rename a file when copying it.
//! The starter uses `<package>.package-files` to include only this game's files.
//! The game's features determine which runtime files are added automatically.
//!
//! - Steam's library, which Soapbox's `steam` feature needs. On Linux and
//!   macOS the program is also told to look for it in its own folder. Only the
//!   game's own build script can do that, which is why this crate exists.
//! - The license of the font in `default-font`, which has to ship with it.

use std::error::Error;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use serde_json::Value;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// The files to put next to the program.
#[derive(Default, Debug)]
pub struct Files {
    /// Where each is, and its name next to the program if that's another.
    paths: Vec<(PathBuf, Option<String>)>,
}

impl Files {
    /// Only what the library itself needs.
    pub fn new() -> Self {
        Self::default()
    }

    /// Also copy this file or folder, given relative to the game's
    /// `Cargo.toml`. It ends up next to the program under its own name.
    pub fn with(mut self, path: impl AsRef<Path>) -> Self {
        self.paths.push((path.as_ref().into(), None));
        self
    }

    /// Like [`with`](Self::with), but choose the destination relative to the
    /// program. For example, use `"licenses/Game.txt"` to rename a license.
    /// Parent directories are created as needed.
    pub fn with_as(mut self, path: impl AsRef<Path>, name: &str) -> Self {
        self.paths.push((path.as_ref().into(), Some(name.into())));
        self
    }

    /// Copy everything and list the files in `<package>.package-files`.
    /// Builds with the game's `server` feature write `<package>.server.package-files`
    /// instead, or both lists if `client` is also enabled. Older scripts can
    /// still read the top-level names in `<package>.files`.
    ///
    /// # Panics
    ///
    /// If a file is missing or can't be copied. That stops the build with the
    /// reason.
    pub fn copy(self) {
        if let Err(e) = self.try_copy() {
            panic!("soapbox-build: {e}");
        }
    }

    fn try_copy(self) -> Result<()> {
        let root = PathBuf::from(var("CARGO_MANIFEST_DIR")?);
        let out = profile_dir(Path::new(&var("OUT_DIR")?))?;
        let mut files: Vec<_> = self.paths.into_iter().map(|(from, name)| (root.join(from), name)).collect();

        println!("cargo:rerun-if-changed=build.rs");
        println!("cargo:rerun-if-changed=Cargo.toml");
        println!("cargo:rerun-if-env-changed=STEAM_SDK_LOCATION");

        let used = Dependencies::read(&root)?;
        if let Some(sys) = used.folder("steamworks-sys") {
            let sdk = env::var_os("STEAM_SDK_LOCATION").map_or_else(|| sys.join("lib/steam"), PathBuf::from);
            let (os, arch) = (var("CARGO_CFG_TARGET_OS")?, var("CARGO_CFG_TARGET_ARCH")?);
            if let Some(library) = steam_library(&os, &arch) {
                files.push((sdk.join("redistributable_bin").join(library), None));
            }
            match os.as_str() {
                "linux" => println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN"),
                "macos" => println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path"),
                _ => {}
            }
        }
        if let Some(soapbox) = used.folder("soapbox").filter(|_| used.has_feature("soapbox", "default-font")) {
            files.push((soapbox.join("assets/fonts/FiraSans-License.txt"), None));
        }

        let mut names = String::new();
        let mut entries = String::new();
        for (from, name) in &files {
            let name = name.as_deref().or_else(|| from.file_name().and_then(OsStr::to_str));
            let name = name.ok_or_else(|| format!("{from:?} has no file name"))?;
            println!("cargo:rerun-if-changed={}", from.display());
            copy(from, &out, Path::new(name), &mut entries).map_err(|e| format!("copying {}: {e}", from.display()))?;
            names += name;
            names.push('\n');
        }
        // Older packaging scripts expect only top-level names.
        let package = var("CARGO_PKG_NAME")?;
        fs::write(out.join(format!("{package}.files")), names)?;
        // Cargo can reuse a cached client after building the server in the same profile.
        let server = env::var_os("CARGO_FEATURE_SERVER").is_some();
        if !server || env::var_os("CARGO_FEATURE_CLIENT").is_some() {
            fs::write(out.join(format!("{package}.package-files")), &entries)?;
        }
        if server {
            fs::write(out.join(format!("{package}.server.package-files")), entries)?;
        }
        Ok(())
    }
}

fn var(name: &str) -> Result<String> {
    env::var(name).map_err(|e| format!("{name}: {e}. Call this from build.rs").into())
}

/// Where Cargo puts the finished program: the parent of the `build` folder
/// that `OUT_DIR` is somewhere inside.
fn profile_dir(out_dir: &Path) -> Result<PathBuf> {
    out_dir
        .ancestors()
        .find(|p| p.file_name() == Some(OsStr::new("build")))
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .ok_or_else(|| format!("no build folder in {}", out_dir.display()).into())
}

/// Steam's library for one system, inside its `redistributable_bin`.
fn steam_library(os: &str, arch: &str) -> Option<&'static str> {
    Some(match (os, arch) {
        ("windows", "x86") => "steam_api.dll",
        ("windows", _) => "win64/steam_api64.dll",
        ("linux", "x86") => "linux32/libsteam_api.so",
        ("linux", "aarch64") => "linuxarm64/libsteam_api.so",
        ("linux", _) => "linux64/libsteam_api.so",
        ("macos", _) => "osx/libsteam_api.dylib",
        _ => return None,
    })
}

/// What Cargo picked for this game. A build script is only told about its own
/// package, so this asks Cargo.
struct Dependencies(Value);

impl Dependencies {
    fn read(root: &Path) -> Result<Self> {
        let mut cargo = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
        cargo.args(["metadata", "--format-version=1", "--offline", "--filter-platform", &var("TARGET")?]);
        // The default feature can enable dependency features directly, for
        // example default = ["soapbox/default-font"].
        let features: Vec<String> =
            env::vars().filter_map(|(k, _)| k.strip_prefix("CARGO_FEATURE_").map(|f| f.to_lowercase())).collect();
        let wanted = declared_features(root, &features)?;
        cargo.arg("--no-default-features").arg("--features").arg(wanted.join(","));
        let output = cargo.current_dir(root).output()?;
        if !output.status.success() {
            return Err(format!("cargo metadata: {}", String::from_utf8_lossy(&output.stderr)).into());
        }
        Ok(Self(serde_json::from_slice(&output.stdout)?))
    }

    /// The package's resolved entry, if the game's dependencies include it.
    fn node(&self, name: &str) -> Option<&Value> {
        let root = self.0["resolve"]["root"].as_str()?;
        let nodes = self.0["resolve"]["nodes"].as_array()?;
        let node = |id: &str| nodes.iter().find(|n| n["id"] == id);
        // Only what this package reaches: others in its workspace may use more.
        let (mut seen, mut next) = (vec![root], vec![root]);
        while let Some(id) = next.pop() {
            if id != root && self.package(id)?["name"] == name {
                return node(id);
            }
            for dep in node(id)?["deps"].as_array()? {
                let normal = dep["dep_kinds"].as_array().is_some_and(|k| k.iter().any(|k| k["kind"].is_null()));
                if let Some(id) = dep["pkg"].as_str().filter(|id| normal && !seen.contains(id)) {
                    seen.push(id);
                    next.push(id);
                }
            }
        }
        None
    }

    fn package(&self, id: &str) -> Option<&Value> {
        self.0["packages"].as_array()?.iter().find(|p| p["id"] == id)
    }

    fn folder(&self, name: &str) -> Option<PathBuf> {
        let package = self.package(self.node(name)?["id"].as_str()?)?;
        Path::new(package["manifest_path"].as_str()?).parent().map(Path::to_path_buf)
    }

    fn has_feature(&self, name: &str, feature: &str) -> bool {
        self.node(name).and_then(|n| n["features"].as_array()).is_some_and(|f| f.iter().any(|f| f == feature))
    }
}

/// Cargo passes `dev-tools` as `CARGO_FEATURE_DEV_TOOLS`, which could also
/// mean `dev_tools`. Look up how the manifest spells it.
fn declared_features(root: &Path, enabled: &[String]) -> Result<Vec<String>> {
    let output = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args(["metadata", "--format-version=1", "--offline", "--no-deps"])
        .current_dir(root)
        .output()?;
    if !output.status.success() {
        return Err(format!("cargo metadata: {}", String::from_utf8_lossy(&output.stderr)).into());
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)?;
    let manifest = root.join("Cargo.toml");
    let packages = metadata["packages"].as_array().into_iter().flatten();
    let package = packages.into_iter().find(|p| p["manifest_path"].as_str().is_some_and(|m| Path::new(m) == manifest));
    let declared = package.and_then(|p| p["features"].as_object()).ok_or("the game isn't in its own workspace")?;
    Ok(declared.keys().filter(|f| enabled.contains(&f.to_lowercase().replace('-', "_"))).cloned().collect())
}

/// List only files in this source tree, even in a shared target directory.
fn copy(from: &Path, out: &Path, relative: &Path, entries: &mut String) -> std::io::Result<()> {
    let name = relative.to_str().filter(|s| !s.is_empty() && !s.contains(['\n', '\r']));
    let Some(name) = name.filter(|_| relative.components().all(|c| matches!(c, std::path::Component::Normal(_))))
    else {
        return Err(std::io::Error::other(format!("invalid package path {relative:?}")));
    };
    let to = out.join(relative);
    let source = fs::metadata(from)?;
    if source.is_dir() {
        fs::create_dir_all(&to)?;
        let mut children = fs::read_dir(from)?.collect::<std::io::Result<Vec<_>>>()?;
        children.sort_by_key(fs::DirEntry::file_name);
        for entry in children {
            copy(&entry.path(), out, &relative.join(entry.file_name()), entries)?;
        }
        return Ok(());
    }
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    // Git Bash and PowerShell can both read forward slashes on Windows.
    #[cfg(windows)]
    entries.push_str(&name.replace('\\', "/"));
    #[cfg(not(windows))]
    entries.push_str(name);
    entries.push('\n');
    // Another game may have written different contents of the same length more recently.
    fs::copy(from, to).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_renamed_asset_creates_only_directories_inside_the_package() {
        let root = env::temp_dir().join(format!("soapbox-rename-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let source = root.join("LICENSE");
        fs::write(&source, "terms").unwrap();
        let out = root.join("out");
        let mut list = String::new();
        for invalid in ["../escaped", "legal/../escaped", "two\nlines", ""] {
            assert!(copy(&source, &out, Path::new(invalid), &mut list).is_err());
        }
        assert!(!out.exists());
        copy(&source, &out, Path::new("legal/Game terms.txt"), &mut list).unwrap();
        assert_eq!(list, "legal/Game terms.txt\n");
        assert_eq!(fs::read_to_string(out.join("legal/Game terms.txt")).unwrap(), "terms");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn finds_the_profile_folder_in_old_and_new_layouts() {
        for out in ["/g/target/release/build/game-1a2b/out", "/g/target/release/build/game/1a2b/out"] {
            assert_eq!(profile_dir(Path::new(out)).unwrap(), Path::new("/g/target/release"));
        }
        assert!(profile_dir(Path::new("/g/target")).is_err());
    }

    #[test]
    fn only_source_files_are_listed_and_stale_contents_are_replaced() {
        let dir = env::temp_dir().join(format!("soapbox-build-{}", std::process::id()));
        fs::create_dir_all(dir.join("from/inner")).unwrap();
        fs::write(dir.join("from/inner/a.txt"), "one").unwrap();
        fs::create_dir_all(dir.join("to/inner")).unwrap();
        fs::write(dir.join("to/inner/a.txt"), "old").unwrap();
        fs::write(dir.join("to/inner/unrelated.txt"), "another game").unwrap();
        let mut list = String::new();
        copy(&dir.join("from"), &dir, Path::new("to"), &mut list).unwrap();
        assert_eq!(Path::new(list.trim_end()), Path::new("to/inner/a.txt"));
        assert_eq!(fs::read_to_string(dir.join("to/inner/a.txt")).unwrap(), "one");
        fs::write(dir.join("from/inner/a.txt"), "longer").unwrap();
        copy(&dir.join("from"), &dir, Path::new("to"), &mut String::new()).unwrap();
        assert_eq!(fs::read_to_string(dir.join("to/inner/a.txt")).unwrap(), "longer");
        assert!(copy(&dir.join("missing"), &dir, Path::new("to"), &mut String::new()).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
