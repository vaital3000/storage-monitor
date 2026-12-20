use chrono::TimeDelta;
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};
use storage_monitor_core::{
    action::{EntryResult, EntryStatus, Limits, Mode},
    cleanup::{self, Held, Request},
    module::{Context, FactValue, Item, Level, Module, Step},
    settings::Settings,
    system::{Reply, System, TestSystem},
};
use storage_monitor_module_xcode::Xcode;

fn discover(sys: &TestSystem) -> Vec<Item> {
    Xcode
        .discover(&Context {
            sys,
            home: sys.root(),
            data_dir: sys.root(),
            settings: &Settings::default(),
        })
        .unwrap()
}

fn find<'a>(items: &'a [Item], title: &str) -> &'a Item {
    items
        .iter()
        .find(|i| i.title == title)
        .unwrap_or_else(|| panic!("missing {title}"))
}

fn request(i: &Item) -> Request {
    Request {
        item: i.id.clone(),
        action: i.actions[0].id.clone(),
        options: vec![],
        skip_reason: None,
    }
}

fn dir(sys: &TestSystem, relative: &str) -> PathBuf {
    let path = sys.root().join("Library/Developer").join(relative);
    fs::create_dir_all(&path).unwrap();
    path
}

fn touch(sys: &TestSystem, path: &Path, age: i64) {
    fs::File::open(path)
        .unwrap()
        .set_modified((sys.now() - TimeDelta::days(age)).into())
        .unwrap();
}

fn workspace(folder: &Path, path: &Path) {
    let mut metadata = plist::Dictionary::new();
    metadata.insert("WorkspacePath".into(), path.to_str().unwrap().into());
    plist::to_file_binary(folder.join("info.plist"), &metadata).unwrap();
}

fn value<'a>(item: &'a Item, key: &str) -> &'a FactValue {
    &item.facts.iter().find(|f| f.key == key).unwrap().value
}

#[test]
fn derived_data_identifies_worktrees_but_only_targets_the_build_folder() {
    let sys = TestSystem::new();
    let first = dir(&sys, "Xcode/DerivedData/Runner-one");
    let second = dir(&sys, "Xcode/DerivedData/Runner-two");
    let project = sys
        .root()
        .join("Store/.worktrees/feature/ios/Runner.xcworkspace");
    fs::create_dir_all(&project).unwrap();
    workspace(&first, &project);
    workspace(
        &second,
        &sys.root()
            .join(".codex/worktrees/fix/Store/ios/Runner.xcworkspace"),
    );
    let items = discover(&sys);
    let app = find(&items, "Runner · feature");
    assert_eq!(app.subtitle.as_deref(), Some("Store/ios"));
    assert_eq!(value(app, "workspace"), &FactValue::Path(project.clone()));
    assert_eq!(
        value(app, "workspaceStatus"),
        &FactValue::Text("Found".into())
    );
    let missing = find(&items, "Runner · fix");
    assert_eq!(missing.subtitle.as_deref(), Some("Store/ios"));
    assert_eq!(
        value(missing, "workspaceStatus"),
        &FactValue::Text("Not found".into())
    );
    assert_eq!(missing.verdict.level, Level::Review);
    let held = Held::new([(&Xcode as &dyn Module, items.as_slice())]);
    cleanup::execute(
        &[request(app)],
        &held,
        &Limits::for_home(sys.root().to_owned()),
        &sys,
        Mode::Trash,
        &mut |_| {},
    );
    assert!(!first.exists() && second.exists() && project.exists());
}

#[test]
fn derived_data_flags_results_and_symbols_even_on_old_builds() {
    let sys = TestSystem::new();
    for (name, artifacts) in [
        (
            "Tests",
            vec!["Logs/Test/App.xcresult", "TestResults/Other.xcresult"],
        ),
        (
            "Release",
            vec![
                "Build/Intermediates.noindex/ArchiveIntermediates/App/BuildProductsPath/Release-iphoneos/App.app.dSYM",
                "Logs/Test/App.xcresult",
            ],
        ),
        (
            "Simulator",
            vec!["Build/Products/Debug-iphonesimulator/App.app.dSYM"],
        ),
        ("Archive", vec!["Output/App.xcarchive"]),
    ] {
        let folder = dir(
            &sys,
            &format!("Xcode/DerivedData/{name}-abcdefghijklmnopqrstuvwxyz"),
        );
        for path in artifacts {
            fs::create_dir_all(folder.join(path)).unwrap();
        }
        touch(&sys, &folder, 90);
    }
    let items = discover(&sys);
    let tests = find(&items, "Tests");
    assert_eq!(value(tests, "testResults"), &FactValue::Count(2));
    assert_eq!(tests.verdict.level, Level::Review);
    assert!(tests.actions[0].label.contains("test results"));
    let release = find(&items, "Release");
    assert_eq!(release.verdict.level, Level::Review);
    assert_eq!(value(release, "symbols"), &FactValue::Count(1));
    for label in ["dSYMs", "test results"] {
        assert!(release.actions[0].label.contains(label));
    }
    for code in ["symbols", "testResults"] {
        assert!(release.verdict.reasons.iter().any(|r| r.code == code));
    }
    assert_eq!(find(&items, "Archive").verdict.level, Level::Review);
    assert_eq!(find(&items, "Simulator").verdict.level, Level::Safe);
}

#[test]
fn derived_data_rechecks_when_symbols_arrive_after_discovery() {
    let sys = TestSystem::new();
    let folder = dir(&sys, "Xcode/DerivedData/App-abcdefghijklmnopqrstuvwxyz");
    fs::create_dir_all(folder.join("Build/Products")).unwrap();
    touch(&sys, &folder, 90);
    let items = discover(&sys);
    let app = find(&items, "App");
    assert_eq!(app.verdict.level, Level::Safe);
    fs::create_dir_all(folder.join("Build/Products/App.app.dSYM")).unwrap();
    assert!(Xcode.revalidate(app, &sys).is_err());
    assert_eq!(find(&discover(&sys), "App").verdict.level, Level::Review);
}

#[test]
fn derived_data_treats_untrusted_paths_as_labels_and_keeps_nested_checkouts() {
    let sys = TestSystem::new();
    let folder = dir(
        &sys,
        "Xcode/DerivedData/Fallback-abcdefghijklmnopqrstuvwxyz",
    );
    symlink(sys.root(), sys.root().join("redirect")).unwrap();
    workspace(&folder, &sys.root().join("redirect/Store.xcodeproj"));
    fs::create_dir_all(folder.join("SourcePackages/checkouts/Kit/.git")).unwrap();
    let items = discover(&sys);
    let app = find(&items, "Store");
    assert_eq!(
        value(app, "workspaceStatus"),
        &FactValue::Text("Not checked".into())
    );
    assert_eq!(app.verdict.level, Level::Keep);
    assert!(app.actions.is_empty());
}

#[test]
fn build_data_uses_plists_and_allocated_bytes_without_following_links() {
    let sys = TestSystem::new();
    let folder = dir(&sys, "Xcode/DerivedData/Old-abc");
    let mut metadata = plist::Dictionary::new();
    metadata.insert(
        "WorkspacePath".into(),
        "/Users/other/App.xcworkspace".into(),
    );
    plist::to_file_binary(folder.join("info.plist"), &metadata).unwrap();
    fs::write(folder.join("data"), vec![1u8; 8192]).unwrap();
    touch(&sys, &folder, 14);
    let shared = dir(&sys, "Xcode/DerivedData/ModuleCache.noindex");
    touch(&sys, &shared, 300);
    dir(&sys, "Xcode/DerivedData/CompilationCache.noindex");
    dir(&sys, "Xcode/DerivedData/unrelated");
    symlink(
        &shared,
        folder
            .parent()
            .unwrap()
            .join("Other-abcdefghijklmnopqrstuvwxyz"),
    )
    .unwrap();
    let items = discover(&sys);
    assert_eq!(items.len(), 3);
    let app = find(&items, "App");
    assert_eq!(
        value(app, "workspaceStatus"),
        &FactValue::Text("Not checked".into())
    );
    assert_eq!(app.path.as_ref(), Some(&folder));
    assert!(app.size.bytes > 0 && !app.size.estimated);
    assert_eq!(app.verdict.level, Level::Safe);
    assert_eq!(
        find(&items, "ModuleCache.noindex").verdict.level,
        Level::Review
    );
    let held = Held::new([(&Xcode as &dyn Module, items.as_slice())]);
    let req = [request(app)];
    let limits = Limits::for_home(sys.root().to_owned());
    assert!(cleanup::preview(&req, &held, &limits, &sys, Mode::Trash).entries[0].reversible);
    let outcome = cleanup::execute(&req, &held, &limits, &sys, Mode::Trash, &mut |_| {});
    assert!(matches!(
        outcome.entries[0].result,
        EntryResult::Removed { .. }
    ));
    assert!(!folder.exists() && shared.exists());
    assert!(sys.trash_dir().join("Old-abc").exists());
}

#[test]
fn archives_support_versions_and_caches_are_narrowly_scoped() {
    let sys = TestSystem::new();
    let old = dir(&sys, "Xcode/Archives/2025-01-01/Store.xcarchive");
    touch(&sys, &old, 100);
    let new = dir(&sys, "Xcode/Archives/2025-12-25/Current.xcarchive");
    touch(&sys, &new, 7);
    dir(&sys, "Xcode/Archives/2025-01-01/notes");
    dir(&sys, "Xcode/iOS DeviceSupport/17.9 (21A)");
    dir(&sys, "Xcode/iOS DeviceSupport/17.10 (21B)");
    dir(&sys, "Xcode/watchOS DeviceSupport/10.0");
    dir(&sys, "Xcode/UserData/Previews/Simulator Devices");
    dir(&sys, "CoreSimulator/Caches");
    dir(&sys, "CoreSimulator/Devices");
    let items = discover(&sys);
    assert_eq!(items.len(), 7);
    let level = |p: &Path| {
        items
            .iter()
            .find(|i| i.path.as_deref() == Some(p))
            .unwrap()
            .verdict
            .level
    };
    assert_eq!(level(&old), Level::Review);
    assert_eq!(level(&new), Level::Keep);
    for (name, result) in [
        ("17.9 (21A)", Level::Review),
        ("17.10 (21B)", Level::Keep),
        ("10.0", Level::Keep),
    ] {
        assert_eq!(
            items
                .iter()
                .find(|i| i.title.contains(name))
                .unwrap()
                .verdict
                .level,
            result
        );
    }
    assert_eq!(
        items
            .iter()
            .filter(|i| i.kind == "xcodeCache" && i.verdict.level == Level::Review)
            .count(),
        2
    );
    assert!(
        items
            .iter()
            .filter(|i| i.verdict.level == Level::Keep)
            .all(|i| i.actions.is_empty())
    );
}

#[test]
fn changed_folder_cannot_be_cleaned() {
    let sys = TestSystem::new();
    let folder = dir(&sys, "Xcode/DerivedData/Example-abcdefghijklmnopqrstuvwxyz");
    let items = discover(&sys);
    let app = find(&items, "Example");
    assert_eq!(app.verdict.level, Level::Review);
    fs::write(folder.join("build.db"), vec![1u8; 8192]).unwrap();
    assert!(Xcode.revalidate(app, &sys).is_err());
}

const DEVICE: &str = "11111111-1111-4111-8111-111111111111";
const OTHER: &str = "33333333-3333-4333-8333-333333333333";
const IMAGE: &str = "22222222-2222-4222-8222-222222222222";
const RUNTIME: &str = "com.apple.CoreSimulator.SimRuntime.iOS-18-6";
fn device(id: &str, state: &str, available: bool) -> Value {
    json!({"udid":id,"name":"Phone","state":state,"isAvailable":available,"lastBootedAt":"2025-01-01T00:00:00Z","dataPathSize":12345})
}

fn inventory(sys: &TestSystem, devices: Vec<Value>, deletable: bool) {
    sys.install("xcrun");
    sys.install("xcode-select");
    sys.replay(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/selected.json"));
    sys.script(
        "xcrun",
        &["simctl", "list", "devices", "-j"],
        Reply::ok().stdout(json!({"devices":{(RUNTIME):devices}}).to_string()),
    );
    let runtimes = json!({(IMAGE): {
        "identifier":IMAGE,"runtimeIdentifier":RUNTIME,"state":"Ready",
        "deletable":deletable,"lastUsedAt":"2025-01-01T00:00:00Z","sizeBytes":789
    }});
    sys.script(
        "xcrun",
        &["simctl", "runtime", "list", "-j"],
        Reply::ok().stdout(runtimes.to_string()),
    );
}

#[test]
fn fixture_replays_an_installed_runtime_with_devices() {
    let sys = TestSystem::new();
    sys.install("xcrun");
    sys.install("xcode-select");
    for file in ["selected.json", "devices.json", "runtimes.json"] {
        sys.replay(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join(file),
        );
    }
    let items = discover(&sys);
    assert!(find(&items, "Example simulator").last_used.is_some());
    let runtime = items.iter().find(|i| i.kind == "runtime").unwrap();
    assert_eq!(runtime.verdict.level, Level::Keep);
    assert!(runtime.size.bytes > 0);
}

#[test]
fn recent_or_booted_devices_and_missing_evidence_are_protected() {
    for (d, level) in [
        (device(DEVICE, "Booted", false), Level::Keep),
        (device(DEVICE, "Booting", false), Level::Keep),
        (device(DEVICE, "Shutdown", false), Level::Safe),
        (device(DEVICE, "Shutdown", true), Level::Review),
        (
            {
                let mut d = device(DEVICE, "Shutdown", true);
                d["lastUsedAt"] = json!("2025-12-29T00:00:00Z");
                d
            },
            Level::Keep,
        ),
        (
            {
                let mut d = device(DEVICE, "Shutdown", true);
                d["lastBootedAt"] = Value::Null;
                d
            },
            Level::Keep,
        ),
    ] {
        let sys = TestSystem::new();
        inventory(&sys, vec![d], true);
        let items = discover(&sys);
        let phone = find(&items, "Phone");
        assert_eq!(phone.verdict.level, level);
        assert_eq!(phone.actions.is_empty(), level == Level::Keep);
        assert_eq!(phone.size.bytes, 12345);
        assert!(
            items
                .iter()
                .find(|i| i.kind == "runtime")
                .unwrap()
                .actions
                .is_empty()
        );
    }
}

#[test]
fn device_cleanup_checks_state_again_and_logs_permanent_execution() {
    let sys = TestSystem::new();
    inventory(&sys, vec![device(DEVICE, "Shutdown", true)], true);
    let items = discover(&sys);
    let req = [request(find(&items, "Phone"))];
    let limits = Limits::for_home(sys.root().to_owned());
    let held = Held::new([(&Xcode as &dyn Module, items.as_slice())]);
    let preview = cleanup::preview(&req, &held, &limits, &sys, Mode::Trash);
    assert!(!preview.entries[0].reversible);
    let run = || cleanup::execute(&req, &held, &limits, &sys, Mode::Trash, &mut |_| {});
    inventory(&sys, vec![device(DEVICE, "Booted", true)], true);
    assert!(matches!(
        run().entries[0].result,
        EntryResult::Failed { .. }
    ));
    inventory(&sys, vec![device(DEVICE, "Shutdown", true)], true);
    sys.script("xcrun", &["simctl", "delete", DEVICE], Reply::ok());
    let result = run();
    assert_eq!(result.entries[0].mode, Mode::Permanent);
    assert!(matches!(
        result.entries[0].result,
        EntryResult::Removed { .. }
    ));
    assert_eq!(result.entries[0].commands.len(), 1);
}

#[test]
fn unavailable_is_standalone_and_pinned_to_the_set_of_devices() {
    let sys = TestSystem::new();
    let d = device(DEVICE, "Shutdown", false);
    inventory(&sys, vec![d.clone()], true);
    let items = discover(&sys);
    let bulk = items.iter().find(|i| i.kind == "maintenance").unwrap();
    let held = Held::new([(&Xcode as &dyn Module, items.as_slice())]);
    let limits = Limits::for_home(sys.root().to_owned());
    let preview = cleanup::preview(
        &[request(bulk), request(find(&items, "Phone"))],
        &held,
        &limits,
        &sys,
        Mode::Trash,
    );
    assert!(matches!(preview.entries[0].status, EntryStatus::Blocked(_)));
    assert_eq!(bulk.size.bytes, 0);
    assert_eq!(bulk.actions[0].estimated_free, 12345);
    let steps = Xcode.plan(bulk, &bulk.actions[0], &[], Mode::Trash);
    assert!(
        matches!(&steps[0],Step::Run{command,..} if command.line()=="xcrun simctl delete unavailable")
    );
    inventory(&sys, vec![d, device(OTHER, "Shutdown", false)], true);
    assert!(Xcode.revalidate(bulk, &sys).is_err());
}

#[test]
fn only_deletable_old_unused_runtimes_offer_deletion() {
    let sys = TestSystem::new();
    inventory(&sys, vec![], true);
    let items = discover(&sys);
    let image = items.iter().find(|i| i.kind == "runtime").unwrap();
    assert_eq!(image.verdict.level, Level::Review);
    let steps = Xcode.plan(image, &image.actions[0], &[], Mode::Trash);
    assert!(
        matches!(&steps[0],Step::Run{command,..} if command.line()==format!("xcrun simctl runtime delete {IMAGE}"))
    );
    inventory(&sys, vec![device(DEVICE, "Shutdown", false)], true);
    assert!(Xcode.revalidate(image, &sys).is_err());
    inventory(&sys, vec![], false);
    assert!(Xcode.revalidate(image, &sys).is_err());
}

#[test]
fn malformed_device_list_cannot_authorize_runtime_or_bulk_deletion() {
    let sys = TestSystem::new();
    inventory(&sys, vec![device("all", "Shutdown", false)], true);
    let result = Xcode.discover(&Context {
        sys: &sys,
        home: sys.root(),
        data_dir: sys.root(),
        settings: &Settings::default(),
    });
    assert!(result.is_err() || result.unwrap().iter().all(|i| i.actions.is_empty()));
}

#[test]
fn xcode_hash_without_plist_and_changed_age_settings() {
    let sys = TestSystem::new();
    let cache = dir(
        &sys,
        "Xcode/DerivedData/No-plist-abcdefghijklmnopqrstuvwxyzab",
    );
    touch(&sys, &cache, 17);
    let items = discover(&sys);
    assert_eq!(find(&items, "No-plist").verdict.level, Level::Safe);
    assert_eq!(
        value(find(&items, "No-plist"), "workspaceStatus"),
        &FactValue::Text("Unknown".into())
    );
    let prefs = Settings {
        xcode_derived_days: 20,
        ..Default::default()
    };
    let items = Xcode
        .discover(&Context {
            sys: &sys,
            home: sys.root(),
            data_dir: sys.root(),
            settings: &prefs,
        })
        .unwrap();
    assert_eq!(find(&items, "No-plist").verdict.level, Level::Review);
}

#[test]
fn symlink_in_a_parent_of_a_cache_cannot_redirect_cleanup() {
    let sys = TestSystem::new();
    let hidden = dir(&sys, "elsewhere/Caches");
    symlink(
        hidden.parent().unwrap(),
        sys.root().join("Library/Developer/CoreSimulator"),
    )
    .unwrap();
    assert!(discover(&sys).is_empty());
}

#[test]
fn shared_blocks_across_projects_are_attributed_once() {
    let sys = TestSystem::new();
    let a = dir(&sys, "Xcode/DerivedData/A-abcdefghijklmnopqrstuvwxyzab");
    let b = dir(&sys, "Xcode/DerivedData/B-abcdefghijklmnopqrstuvwxyzab");
    fs::write(a.join("module"), vec![2u8; 65536]).unwrap();
    fs::hard_link(a.join("module"), b.join("module")).unwrap();
    let items = discover(&sys);
    let first = find(&items, "A");
    let second = find(&items, "B");
    use std::os::unix::fs::MetadataExt;
    let size = |p: &Path| fs::metadata(p).unwrap().blocks() * 512;
    assert_eq!(first.size.bytes, size(&a) + size(&a.join("module")));
    assert_eq!(second.size.bytes, size(&b));
    assert_eq!(second.actions[0].estimated_free, second.size.bytes);
    assert!(Xcode.revalidate(second, &sys).is_ok());
}

#[test]
fn no_selected_toolchain_keeps_folder_cleanup_available_without_launching_xcrun() {
    let sys = TestSystem::new();
    dir(&sys, "Xcode/DerivedData/ModuleCache.noindex");
    sys.install("xcrun");
    sys.install("xcode-select");
    sys.script("xcode-select", &["-p"], Reply::exit(1));
    let items = discover(&sys);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].kind, "xcodeCache");
    assert_eq!(sys.ran(), vec![vec!["xcode-select", "-p"]]);
}

#[test]
fn no_tools_and_no_developer_folders_is_unavailable() {
    let sys = TestSystem::new();
    let ctx = Context {
        sys: &sys,
        home: sys.root(),
        data_dir: sys.root(),
        settings: &Settings::default(),
    };
    assert!(matches!(
        Xcode.availability(&ctx),
        storage_monitor_core::module::Availability::Unavailable { .. }
    ));
}

#[test]
fn deleting_unavailable_devices_is_disabled_if_one_is_booted() {
    let sys = TestSystem::new();
    inventory(
        &sys,
        vec![
            device(DEVICE, "Shutdown", false),
            device(OTHER, "Booted", false),
        ],
        true,
    );
    assert!(discover(&sys).iter().all(|i| i.kind != "maintenance"));
}

#[test]
fn missing_xcode_select_never_launches_the_xcrun_shim() {
    let sys = TestSystem::new();
    sys.install("xcrun");
    dir(&sys, "CoreSimulator/Caches");
    let items = discover(&sys);
    assert_eq!(items.len(), 1);
    assert!(sys.ran().is_empty());
}

#[test]
fn saved_root_is_protected_in_both_modes() {
    let sys = TestSystem::new();
    let cache = dir(&sys, "Xcode/DerivedData/ModuleCache.noindex");
    let items = discover(&sys);
    let held = Held::new([(&Xcode as &dyn Module, items.as_slice())]);
    let limits = Limits::for_roots(sys.root(), std::slice::from_ref(&cache));
    for mode in [Mode::Trash, Mode::Permanent] {
        let result = cleanup::preview(&[request(&items[0])], &held, &limits, &sys, mode);
        assert!(matches!(result.entries[0].status, EntryStatus::Blocked(_)));
    }
    assert!(cache.exists());
}

#[test]
fn simulator_threshold_is_applied_to_devices_and_runtimes() {
    let prefs = Settings {
        xcode_simulator_days: 500,
        ..Default::default()
    };
    for devices in [vec![device(DEVICE, "Shutdown", true)], vec![]] {
        let sys = TestSystem::new();
        inventory(&sys, devices, true);
        let items = Xcode
            .discover(&Context {
                sys: &sys,
                home: sys.root(),
                data_dir: sys.root(),
                settings: &prefs,
            })
            .unwrap();
        assert!(items.iter().all(|i| i.actions.is_empty()));
        assert_eq!(items[0].verdict.reasons[0].code, "recent");
    }
}
