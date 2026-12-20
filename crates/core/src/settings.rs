//! Preferences shared by the desktop and module discovery. Home is implicit.
//! Additional roots are the canonical paths returned by the native picker.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use glob::{MatchOptions, Pattern};
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use crate::action::Mode;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub folders: Vec<PathBuf>,
    pub default_root: Option<PathBuf>,
    pub exclusions: Vec<String>,
    pub deletion_mode: Mode,
    pub demo_stale_days: u16,
    pub worktree_stale_days: u16,
    pub github_pr_lookup: bool,
    pub xcode_derived_days: u16,
    pub xcode_simulator_days: u16,
    pub xcode_archive_days: u16,
    pub docker_image_days: u16,
    pub docker_container_days: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            folders: Vec::new(),
            default_root: None,
            exclusions: Vec::new(),
            deletion_mode: Mode::Trash,
            demo_stale_days: 30,
            worktree_stale_days: 30,
            github_pr_lookup: false,
            xcode_derived_days: 14,
            xcode_simulator_days: 60,
            xcode_archive_days: 90,
            docker_image_days: 30,
            docker_container_days: 7,
        }
    }
}

impl Settings {
    pub fn root<'a>(&'a self, home: &'a Path) -> &'a Path {
        self.default_root.as_deref().unwrap_or(home)
    }

    pub fn load(data: &Path) -> Result<Self, String> {
        let bytes = match fs::read(data.join("settings.json")) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.to_string()),
        };
        let settings: Self = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        settings.validate()?;
        Ok(settings)
    }

    pub fn save(&self, data: &Path) -> Result<(), String> {
        self.validate()?;
        let write = || -> std::io::Result<()> {
            fs::create_dir_all(data)?;
            let mut file = NamedTempFile::new_in(data)?;
            serde_json::to_writer_pretty(&mut file, self)?;
            file.as_file().sync_all()?;
            file.persist(data.join("settings.json"))?;
            Ok(())
        };
        write().map_err(|e| format!("Could not save settings. {e}"))
    }

    fn validate(&self) -> Result<(), String> {
        if self
            .default_root
            .as_ref()
            .is_some_and(|root| !self.folders.contains(root))
        {
            return Err("Choose a saved folder as the default.".into());
        }
        for (i, path) in self.folders.iter().enumerate() {
            if !path.is_absolute()
                || path.parent().is_none()
                || path
                    .components()
                    .any(|c| c == std::path::Component::ParentDir)
                || self.folders[..i].contains(path)
            {
                return Err(format!("Invalid or duplicate folder {}", path.display()));
            }
        }
        if !(1..=3650).contains(&self.demo_stale_days)
            || !(1..=3650).contains(&self.worktree_stale_days)
            || !(1..=3650).contains(&self.xcode_derived_days)
            || !(1..=3650).contains(&self.xcode_simulator_days)
            || !(1..=3650).contains(&self.xcode_archive_days)
            || !(1..=3650).contains(&self.docker_image_days)
            || !(1..=3650).contains(&self.docker_container_days)
        {
            return Err("Enter a threshold between 1 and 3650 days.".into());
        }
        self.filters(Path::new("/"))?;
        Ok(())
    }

    pub fn filters(&self, root: &Path) -> Result<Exclusions, String> {
        let mut patterns = Vec::new();
        for text in &self.exclusions {
            if text.trim().is_empty() || text.split('/').any(|p| matches!(p, "" | "." | "..")) {
                return Err(format!(
                    "Use a name or relative pattern instead of “{text}”."
                ));
            }
            let pattern =
                Pattern::new(text).map_err(|e| format!("Invalid pattern “{text}”. {e}"))?;
            patterns.push(pattern);
        }
        Ok(Exclusions {
            base: root.to_owned(),
            patterns,
        })
    }
}

/// Keep the original base even when a patch starts the walker deeper in the tree.
#[derive(Clone, Debug, Default)]
pub struct Exclusions {
    base: PathBuf,
    patterns: Vec<Pattern>,
}

impl Exclusions {
    pub fn patterns(&self) -> Vec<String> {
        self.patterns
            .iter()
            .map(|p| p.as_str().to_owned())
            .collect()
    }

    pub fn matches(&self, path: &Path) -> bool {
        if self.patterns.is_empty() {
            return false;
        }
        let Ok(relative) = path.strip_prefix(&self.base) else {
            return false;
        };
        self.patterns.iter().any(|pattern| {
            let candidate = if pattern.as_str().contains('/') {
                relative
            } else {
                Path::new(relative.file_name().unwrap_or_default())
            };
            pattern.matches_path_with(
                candidate,
                MatchOptions {
                    require_literal_separator: true,
                    ..MatchOptions::new()
                },
            )
        })
    }
}

#[test]
fn docker_thresholds_default_for_older_files_and_reject_invalid_ages() {
    let mut settings: Settings = serde_json::from_str("{}").unwrap();
    assert_eq!(settings.docker_image_days, 30);
    assert_eq!(settings.docker_container_days, 7);
    settings.docker_image_days = 0;
    assert!(settings.validate().is_err());
    settings.docker_image_days = 1;
    settings.docker_container_days = 3651;
    assert!(settings.validate().is_err());
}

#[test]
fn xcode_defaults_are_backward_compatible_and_limits_apply() {
    let mut s: Settings = serde_json::from_str("{}").unwrap();
    assert_eq!(
        (
            s.xcode_derived_days,
            s.xcode_simulator_days,
            s.xcode_archive_days
        ),
        (14, 60, 90)
    );
    s.xcode_derived_days = 0;
    assert!(s.validate().is_err());
    s.xcode_derived_days = 1;
    s.xcode_simulator_days = 3651;
    assert!(s.validate().is_err());
    s.xcode_simulator_days = 3650;
    s.xcode_archive_days = 0;
    assert!(s.validate().is_err());
}
