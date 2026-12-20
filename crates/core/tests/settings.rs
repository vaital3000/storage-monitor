use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use storage_monitor_core::action::{BlockReason, Limits, Mode};
use storage_monitor_core::scan::{ScanOptions, ScanProgress, scan};
use storage_monitor_core::settings::Settings;

#[test]
fn settings_round_trip_and_invalid_edits_leave_the_last_save_intact() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let mut prefs = Settings::load(&data).unwrap();
    assert_eq!(prefs.deletion_mode, Mode::Trash);
    assert_eq!(prefs.root(dir.path()), dir.path());
    assert!(!data.exists());
    let root = dir.path().canonicalize().unwrap().join("work");
    fs::create_dir(&root).unwrap();
    prefs.folders.push(root.clone());
    prefs.default_root = Some(root.clone());
    prefs.deletion_mode = Mode::Permanent;
    prefs.exclusions = vec!["*.tmp".into(), "build/**".into()];
    prefs.demo_stale_days = 90;
    prefs.save(&data).unwrap();
    assert_eq!(Settings::load(&data).unwrap(), prefs);
    assert_eq!(prefs.root(dir.path()), root);
    let path = data.join("settings.json");
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let saved = fs::read(&path).unwrap();
    for bad in ["", "/tmp", "../work", "[", "foo/../work"] {
        let mut edit = prefs.clone();
        edit.exclusions.push(bad.into());
        assert!(edit.save(&data).is_err(), "{bad}");
    }
    prefs.demo_stale_days = 0;
    assert!(prefs.save(&data).is_err());
    prefs.demo_stale_days = 1;
    prefs.folders.clear();
    assert!(prefs.save(&data).is_err());
    assert_eq!(fs::read(&path).unwrap(), saved);
    fs::write(&path, "{").unwrap();
    assert!(Settings::load(&data).is_err());
}

#[test]
fn glob_filters_apply_to_files_directories_and_branch_rescans() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for path in [
        "a/log.tmp",
        "a/cache/hide",
        "a/b/cache/keep",
        "b/cache/keep",
        "a/node_modules/x",
    ] {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "x").unwrap();
    }
    let mut options = ScanOptions::new(root.into());
    options.filters = Settings {
        exclusions: vec!["*.tmp".into(), "a/cache".into(), "node_modules".into()],
        ..Default::default()
    }
    .filters(root)
    .unwrap();
    for opts in [options.clone(), options.rooted_at(root.join("a"))] {
        let result = scan(&opts, &ScanProgress::default()).unwrap();
        for path in ["a/log.tmp", "a/cache", "a/node_modules"] {
            assert!(result.tree.find(&root.join(path)).is_none(), "{path}");
        }
        assert!(result.tree.find(&root.join("a/b/cache/keep")).is_some());
    }
}

#[test]
fn added_folders_protect_ancestors_and_cannot_redirect_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let home = base.join("home");
    let nested = home.join("code/work");
    let drive = base.join("drive");
    let other = base.join("other");
    let denied = home.join("Library/Keychains");
    for path in [&nested, &drive, &other, &denied] {
        fs::create_dir_all(path).unwrap();
        fs::write(path.join("item"), "data").unwrap();
    }
    let protected = Limits::for_roots(&home, &["/usr".into(), "/usr/bin".into()]);
    assert!(
        protected
            .check(std::path::Path::new("/usr/bin/env"))
            .is_err()
    );
    let roots = vec![nested.clone(), drive.clone(), denied.clone()];
    let limits = Limits::for_roots(&home, &roots);
    for root in [&nested, &drive, &home.join("code")] {
        assert_eq!(limits.check(root), Err(BlockReason::IsRoot));
    }
    assert!(limits.check(&drive.join("item")).is_ok());
    let narrow = limits.clone().within(nested.clone());
    assert_eq!(
        narrow.check(&drive.join("item")),
        Err(BlockReason::OutsideRoots)
    );
    assert!(narrow.check(&nested.join("item")).is_ok());
    assert!(limits.check(&nested.join("item")).is_ok());
    assert!(limits.check(&denied.join("item")).is_err());
    assert_eq!(
        limits.check(&other.join("item")),
        Err(BlockReason::OutsideRoots)
    );
    fs::rename(&drive, base.join("offline")).unwrap();
    symlink(&other, &drive).unwrap();
    assert!(
        Limits::for_roots(&home, &roots)
            .check(&drive.join("item"))
            .is_err()
    );
}
