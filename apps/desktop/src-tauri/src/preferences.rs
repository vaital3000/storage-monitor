//! The native picker authorizes new folders. A path from the webview alone
//! cannot widen deletion permissions.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use storage_monitor_core::{action::Limits, settings::Settings};
use tauri::State;

use crate::{
    actions::BatchLock, module_manager::ModuleManager, scan_manager::ScanManager, views::ScanState,
};

pub struct Preferences {
    data: PathBuf,
    pub settings: Settings,
    warning: Option<String>,
    picked: Vec<PathBuf>,
}

impl Preferences {
    pub fn load(data: &Path) -> Self {
        let (settings, warning) = match Settings::load(data) {
            Ok(settings) => (settings, None),
            Err(error) => (
                Settings::default(),
                Some(format!(
                    "Could not read settings. Using defaults. Saving will replace the damaged file. {error}"
                )),
            ),
        };
        Self {
            data: data.to_owned(),
            settings,
            warning,
            picked: Vec::new(),
        }
    }

    fn save(&mut self, home: &Path, next: Settings) -> Result<(), String> {
        for folder in &next.folders {
            if !self.settings.folders.contains(folder)
                && (!self.picked.contains(folder) || !Limits::available_folder(home, folder))
            {
                return Err("Choose a folder with Add folder.".into());
            }
        }
        next.save(&self.data)?;
        self.settings = next;
        self.warning = None;
        self.picked.clear();
        Ok(())
    }
}

#[derive(Serialize)]
pub struct SettingsView {
    home: PathBuf,
    settings: Settings,
    warning: Option<String>,
}

fn home(modules: &ModuleManager) -> Result<&Path, String> {
    modules
        .home()
        .ok_or_else(|| "cannot determine the home folder".into())
}

#[tauri::command]
pub fn default_root(modules: State<'_, ModuleManager>) -> Result<PathBuf, String> {
    Ok(modules.settings().root(home(&modules)?).to_owned())
}

#[tauri::command]
pub fn settings_get(modules: State<'_, ModuleManager>) -> Result<SettingsView, String> {
    let prefs = modules.preferences();
    Ok(SettingsView {
        home: home(&modules)?.to_owned(),
        settings: prefs.settings.clone(),
        warning: prefs.warning.clone(),
    })
}

#[tauri::command]
pub fn settings_save(
    modules: State<'_, ModuleManager>,
    manager: State<'_, ScanManager>,
    batches: State<'_, Arc<BatchLock>>,
    settings: Settings,
) -> Result<(), String> {
    let _batch = batches.try_enter()?;
    let mut prefs = modules.preferences();
    let previous = &prefs.settings;
    let scope_changed = settings.folders != previous.folders
        || settings.default_root != previous.default_root
        || settings.exclusions != previous.exclusions;
    let rediscover = scope_changed
        || settings.demo_stale_days != previous.demo_stale_days
        || settings.worktree_stale_days != previous.worktree_stale_days
        || settings.github_pr_lookup != previous.github_pr_lookup
        || settings.xcode_derived_days != previous.xcode_derived_days
        || settings.xcode_simulator_days != previous.xcode_simulator_days
        || settings.xcode_archive_days != previous.xcode_archive_days
        || settings.docker_image_days != previous.docker_image_days
        || settings.docker_container_days != previous.docker_container_days;
    if scope_changed && manager.status().state == ScanState::Running {
        return Err(
            "Wait for the scan to finish before changing scan folders or exclusions.".into(),
        );
    }
    prefs.save(home(&modules)?, settings)?;
    if scope_changed {
        manager.clear();
    }
    if rediscover {
        modules.invalidate();
    }
    Ok(())
}

#[tauri::command]
pub fn pick_folder(modules: State<'_, ModuleManager>) -> Result<Option<PathBuf>, String> {
    let Some(path) = choose_directory()? else {
        return Ok(None);
    };
    let folder = path.canonicalize().map_err(|e| e.to_string())?;
    if !Limits::available_folder(home(&modules)?, &folder) {
        return Err("Choose a folder other than home or its parents.".into());
    }
    let mut prefs = modules.preferences();
    if !prefs.picked.contains(&folder) {
        prefs.picked.push(folder.clone());
    }
    Ok(Some(folder))
}

#[cfg(all(target_os = "macos", not(test)))]
fn choose_directory() -> Result<Option<PathBuf>, String> {
    use objc2_app_kit::{NSModalResponseOK, NSOpenPanel};
    use objc2_foundation::MainThreadMarker;
    let marker = MainThreadMarker::new().ok_or("The folder picker needs the main thread.")?;
    let panel = NSOpenPanel::openPanel(marker);
    panel.setCanChooseDirectories(true);
    panel.setCanChooseFiles(false);
    panel.setAllowsMultipleSelection(false);
    if panel.runModal() != NSModalResponseOK {
        return Ok(None);
    }
    panel
        .URL()
        .and_then(|url| url.path())
        .map(|path| Some(PathBuf::from(path.to_string())))
        .ok_or_else(|| "The selected folder has no local path.".into())
}

#[cfg(any(not(target_os = "macos"), test))]
fn choose_directory() -> Result<Option<PathBuf>, String> {
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_preferences_recover_with_no_grants_and_no_overwrite_until_save() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path();
        let path = data.join("settings.json");
        std::fs::write(&path, "broken").unwrap();
        let mut prefs = Preferences::load(data);
        assert!(prefs.warning.is_some());
        assert_eq!(prefs.settings, Settings::default());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "broken");
        prefs.save(data, Settings::default()).unwrap();
        assert!(Preferences::load(data).warning.is_none());
    }

    #[test]
    fn only_a_picked_folder_can_be_added_and_removed_folders_need_a_new_pick() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path();
        let home = data.join("home");
        let work = data.canonicalize().unwrap().join("work");
        std::fs::create_dir(&work).unwrap();
        let mut prefs = Preferences::load(data);
        let next = Settings {
            folders: vec![work.clone()],
            ..Settings::default()
        };
        assert!(prefs.save(&home, next.clone()).is_err());
        assert_eq!(prefs.settings, Settings::default());
        prefs.picked.push(work);
        prefs.save(&home, next.clone()).unwrap();
        assert_eq!(Preferences::load(data).settings, next);
        prefs.save(&home, Settings::default()).unwrap();
        assert!(prefs.save(&home, next).is_err());
    }
}
