//! Workspace: where the database, the config and the current XML live.

use std::path::{Path, PathBuf};

use crate::check::{self, CheckOptions, CheckReport};
use crate::config::Config;
use crate::db::Db;
use crate::error::{Error, Result};
use crate::model::Library;
use crate::rekordbox;

/// Paths shared by the CLI and the web interface.
#[derive(Debug, Clone)]
pub struct Workspace {
    pub db_path: PathBuf,
    pub config_path: PathBuf,
    /// Overrides the saved XML for a single run.
    pub xml_override: Option<PathBuf>,
}

impl Default for Workspace {
    fn default() -> Self {
        Self {
            db_path: PathBuf::from("dj.db"),
            config_path: PathBuf::from("dj.toml"),
            xml_override: None,
        }
    }
}

impl Workspace {
    /// Workspace in `dir`: `dir/dj.db` and `dir/dj.toml`.
    pub fn in_dir(dir: &Path) -> Self {
        Self {
            db_path: dir.join("dj.db"),
            config_path: dir.join("dj.toml"),
            xml_override: None,
        }
    }

    /// Finds the project folder, so the CLI and the desktop app share one `dj.db`.
    ///
    /// Order: the `KOVAR_HOME` environment variable; the current folder if it holds
    /// `dj.db`; the nearest folder above the running program that holds `dj.db` or
    /// the workspace `Cargo.toml` (a program built with `cargo build --release` lives
    /// in `<project>/target/release`); otherwise the current folder.
    pub fn discover() -> Self {
        Self::in_dir(&discover_home(
            std::env::var_os("KOVAR_HOME").map(PathBuf::from),
            std::env::current_dir().ok(),
            std::env::current_exe().ok(),
        ))
    }

    pub fn db(&self) -> Result<Db> {
        Db::open(&self.db_path)
    }

    pub fn config(&self) -> Result<Config> {
        Config::load(&self.config_path)
    }

    /// XML path: `--xml` first, otherwise the last imported one.
    pub fn xml_path(&self) -> Result<PathBuf> {
        if let Some(p) = &self.xml_override {
            return Ok(p.clone());
        }
        self.db()?.xml_path()?.ok_or(Error::NoImport)
    }

    /// Reads the current collection.
    pub fn load_library(&self) -> Result<(PathBuf, Library)> {
        let path = self.xml_path()?;
        if !path.exists() {
            return Err(Error::Input(format!(
                "The rekordbox XML {} no longer exists. Export your collection again and import it.",
                path.display()
            )));
        }
        let lib = rekordbox::load(&path)?;
        Ok((path, lib))
    }

    /// Reads an XML, remembers its path and returns the collection.
    pub fn import(&self, path: &Path) -> Result<Library> {
        let lib = rekordbox::load(path)?;
        // Absolute path, so later runs from other folders still find it.
        let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        self.db()?
            .record_import(&abs, lib.tracks.len(), lib.playlists.len())?;
        Ok(lib)
    }

    /// Runs the library check on `lib` and applies the ignored findings from the database.
    pub fn check(&self, lib: &Library, opts: &CheckOptions) -> Result<CheckReport> {
        let mut report = check::run(lib, opts);
        report.apply_ignored(&self.db()?.ignored_findings()?);
        Ok(report)
    }
}

/// Pure part of [`Workspace::discover`], testable without touching the environment.
fn discover_home(env: Option<PathBuf>, cwd: Option<PathBuf>, exe: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = env.filter(|d| !d.as_os_str().is_empty()) {
        return dir;
    }
    if let Some(dir) = cwd.as_ref().filter(|d| d.join("dj.db").is_file()) {
        return dir.clone();
    }
    if let Some(exe_dir) = exe.as_deref().and_then(Path::parent) {
        for dir in exe_dir.ancestors().take(6) {
            if dir.join("dj.db").is_file() || is_workspace_root(dir) {
                return dir.to_path_buf();
            }
        }
    }
    // Portable use (unzipped release): kovar.exe and dj.exe share a dj.db next to them,
    // wherever they are started from.
    if let Some(exe_dir) = exe.as_deref().and_then(Path::parent) {
        return exe_dir.to_path_buf();
    }
    cwd.unwrap_or_else(|| PathBuf::from("."))
}

fn is_workspace_root(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("Cargo.toml"))
        .map(|t| t.contains("[workspace]"))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_wins() {
        let d = discover_home(Some(PathBuf::from("x")), None, None);
        assert_eq!(d, PathBuf::from("x"));
    }

    #[test]
    fn exe_inside_target_release_finds_project() {
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("Cargo.toml"), "[workspace]\n").unwrap();
        let release = project.path().join("target").join("release");
        std::fs::create_dir_all(&release).unwrap();
        let other = tempfile::tempdir().unwrap();
        let d = discover_home(
            None,
            Some(other.path().to_path_buf()),
            Some(release.join("kovar.exe")),
        );
        assert_eq!(d, project.path());
    }

    #[test]
    fn current_folder_with_db() {
        let cwd = tempfile::tempdir().unwrap();
        std::fs::write(cwd.path().join("dj.db"), b"").unwrap();
        let d = discover_home(None, Some(cwd.path().to_path_buf()), None);
        assert_eq!(d, cwd.path());
    }

    #[test]
    fn fallback_is_the_program_folder() {
        let cwd = tempfile::tempdir().unwrap();
        let exe_dir = tempfile::tempdir().unwrap();
        let d = discover_home(
            None,
            Some(cwd.path().to_path_buf()),
            Some(exe_dir.path().join("kovar.exe")),
        );
        assert_eq!(d, exe_dir.path());
        let d = discover_home(None, Some(cwd.path().to_path_buf()), None);
        assert_eq!(d, cwd.path());
    }
}
