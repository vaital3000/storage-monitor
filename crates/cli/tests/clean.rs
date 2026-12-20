use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn clean(home: &Path, plan: &str, args: &[&str]) -> Output {
    let file = home.join("plan.json");
    fs::write(&file, plan).unwrap();
    Command::new(env!("CARGO_BIN_EXE_storage-monitor"))
        .env("HOME", home)
        .env("STORAGE_MONITOR_DATA_DIR", home.join("data"))
        .arg("clean")
        .arg("--plan")
        .arg(file)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn preview_is_default_and_only_confirmed_entries_are_logged() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let plan = r#"[{"item":"demo:build-cache","action":"delete"}]"#;
    let preview = clean(&home, plan, &[]);
    assert!(preview.status.success(), "{:?}", preview);
    let json: Value = serde_json::from_slice(&preview.stdout).unwrap();
    assert_eq!(json["mode"], "trash");
    assert_eq!(json["entries"][0]["status"]["state"], "ready");
    let log = home.join("data/actions.jsonl");
    let cache = home.join("data/demo/build-cache");
    assert!(!log.exists() && cache.exists());
    let refused = clean(&home, plan, &["--mode", "permanent", "--yes"]);
    assert!(!refused.status.success() && cache.exists() && !log.exists());
    let ran = clean(
        &home,
        plan,
        &["--mode", "permanent", "--yes", "--acknowledge-permanent"],
    );
    assert!(ran.status.success(), "{ran:?}");
    assert!(!cache.exists());
    assert!(
        fs::read_to_string(log)
            .unwrap()
            .contains("demo:build-cache")
    );
}

#[test]
fn blocked_or_missing_items_do_not_authorize_a_partial_batch() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let plan = r#"[{"item":"demo:build-cache","action":"delete"},{"item":"demo:keepsake","action":"delete"}]"#;
    let out = clean(
        &home,
        plan,
        &["--yes", "--mode", "permanent", "--acknowledge-permanent"],
    );
    assert!(!out.status.success());
    assert!(home.join("data/demo/build-cache").exists());
    assert!(!home.join("data/actions.jsonl").exists());
    assert!(
        !clean(
            &home,
            r#"[{"item":"unknown:x","action":"delete"}]"#,
            &["--yes"]
        )
        .status
        .success()
    );
}
