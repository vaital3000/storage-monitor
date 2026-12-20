use std::path::Path;
use storage_monitor_core::{
    action::{EntryResult, EntryStatus, Limits, Mode},
    cleanup::{self, Held, Request},
    module::{Availability, Context, FactValue, Item, Level, Module},
    settings::Settings,
    system::{Reply, TestSystem},
};
use storage_monitor_module_docker::Docker;

const HOST: &str = "unix:///var/run/docker.sock";
const IMG: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const CID: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
fn ctx<'a>(sys: &'a TestSystem, settings: &'a Settings) -> Context<'a> {
    Context {
        home: sys.root(),
        data_dir: sys.root(),
        sys,
        settings,
    }
}
fn engine(sys: &TestSystem, id: &str) {
    sys.install("docker");
    sys.script(
        "docker",
        &["context", "show"],
        Reply::ok().stdout("desktop-linux\n"),
    );
    sys.script(
        "docker",
        &[
            "context",
            "inspect",
            "desktop-linux",
            "--format",
            "{{.Endpoints.docker.Host}}",
        ],
        Reply::ok().stdout(HOST),
    );
    sys.script(
        "docker",
        &[
            "--host",
            HOST,
            "info",
            "--format",
            "{{.ID}}|{{.OperatingSystem}}",
        ],
        Reply::ok().stdout(format!("{id}|Docker Desktop")),
    );
}
fn script(sys: &TestSystem, args: &[&str], out: &str) {
    let mut argv = vec!["--host", HOST];
    argv.extend_from_slice(args);
    sys.script("docker", &argv, Reply::ok().stdout(out));
}
fn inventory(sys: &TestSystem, links: u64) {
    engine(sys, "engine-1");
    let df = serde_json::json!({
        "Images":[{"ID":format!("sha256:{IMG}"),"Repository":"app","Tag":"latest","Containers":"0","CreatedAt":"2025-01-15 01:02:03 +0000 UTC","Size":"2GB","SharedSize":"1.5GB","UniqueSize":"500MB"}],
        "Containers":[{"ID":CID,"Names":"web","State":"exited","Size":"2.2kB","Status":"Exited (0)"}],
        "Volumes":[{"Name":"project_data","Driver":"local","Links":links.to_string(),"Size":"800MB"}],
        "BuildCache":[{"ID":"layer1","InUse":"false","Shared":"false","UsageCount":"2","Size":"1.2GB","LastUsedAt":"2025-10-10 02:10:20.845 +0000 UTC"},{"ID":"layer2","InUse":true,"Shared":true,"Size":"1GB"}]
    });
    script(
        sys,
        &["system", "df", "-v", "--format", "json"],
        &df.to_string(),
    );
    script(
        sys,
        &[
            "container",
            "inspect",
            "--format",
            "{{.Id}}|{{.Image}}|{{.Created}}|{{.State.Status}}|{{.State.FinishedAt}}",
            CID,
        ],
        &format!("{CID}|sha256:ccc|2025-01-01T00:00:00Z|exited|2025-12-24T00:00:00Z"),
    );
    script(
        sys,
        &[
            "image",
            "inspect",
            "--format",
            "{{.Id}}|{{.Created}}|{{.Metadata.LastTagTime}}|{{len .RepoTags}}",
            &format!("sha256:{IMG}"),
        ],
        &format!("sha256:{IMG}|2025-01-15T00:00:00Z|2025-10-10T00:00:00Z|1"),
    );
    script(
        sys,
        &[
            "volume",
            "inspect",
            "--format",
            "{{.Name}}|{{.CreatedAt}}|{{.Driver}}|{{len .Options}}",
            "project_data",
        ],
        "project_data|2025-02-01T00:00:00Z|local|0",
    );
    script(
        sys,
        &[
            "image",
            "ls",
            "--filter",
            "dangling=true",
            "--quiet",
            "--no-trunc",
        ],
        "",
    );
    script(
        sys,
        &[
            "network",
            "ls",
            "--filter",
            "dangling=true",
            "--quiet",
            "--no-trunc",
        ],
        "",
    );
}
fn request(item: &Item) -> Request {
    Request {
        item: item.id.clone(),
        action: item.actions[0].id.clone(),
        options: vec![],
        skip_reason: None,
    }
}
fn find<'a>(items: &'a [Item], kind: &str) -> &'a Item {
    items.iter().find(|i| i.kind == kind).unwrap()
}

#[test]
fn unavailable_or_remote_engines_are_never_contacted() {
    let sys = TestSystem::new();
    let settings = Settings::default();
    let ctx = ctx(&sys, &settings);
    assert!(matches!(
        Docker.availability(&ctx),
        Availability::Unavailable { .. }
    ));
    sys.install("docker");
    sys.script("docker", &["context", "show"], Reply::ok().stdout("remote"));
    sys.script(
        "docker",
        &[
            "context",
            "inspect",
            "remote",
            "--format",
            "{{.Endpoints.docker.Host}}",
        ],
        Reply::ok().stdout("ssh://example.org"),
    );
    assert!(matches!(
        Docker.availability(&ctx),
        Availability::Unavailable { .. }
    ));
    assert_eq!(sys.ran().len(), 2);
}

#[test]
fn desktop_reports_estimates_excludes_shared_bytes_and_applies_settings() {
    let sys = TestSystem::new();
    inventory(&sys, 0);
    let home = sys.root();
    let file = home.join("Library/Containers/com.docker.docker/Data/vms/0/data/Docker.raw");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"local disk").unwrap();
    let items = Docker.discover(&ctx(&sys, &Settings::default())).unwrap();
    let image = find(&items, "image");
    assert_eq!(image.verdict.level, Level::Review);
    assert!(image.size.estimated && image.size.bytes == 500_000_000);
    assert!(
        image
            .facts
            .iter()
            .any(|f| f.key == "vmDisk" && matches!(f.value,FactValue::Bytes(n) if n>0))
    );
    let container = find(&items, "container");
    assert_eq!(container.verdict.level, Level::Review);
    assert_eq!(container.size.bytes, 2200);
    assert_eq!(find(&items, "volume").verdict.level, Level::Review);
    assert!(items.iter().any(|i| i.kind == "cache"
        && i.verdict.level == Level::Safe
        && i.size.bytes == 1_200_000_000
        && i.actions.is_empty()));
    assert!(
        items
            .iter()
            .any(|i| i.kind == "cache" && i.verdict.level == Level::Keep && i.size.bytes == 0)
    );
    inventory(&sys, 1);
    let settings = Settings {
        docker_image_days: 100,
        docker_container_days: 9,
        ..Default::default()
    };
    let fresh = Docker.discover(&ctx(&sys, &settings)).unwrap();
    for kind in ["image", "volume", "container"] {
        assert!(find(&fresh, kind).actions.is_empty());
    }
}

#[test]
fn cleanup_is_irreversible_pinned_to_the_engine_and_refuses_new_links() {
    let sys = TestSystem::new();
    inventory(&sys, 0);
    let items = Docker.discover(&ctx(&sys, &Settings::default())).unwrap();
    let held = Held::new([(&Docker as &dyn Module, items.as_slice())]);
    let req = [request(find(&items, "volume"))];
    let limits = Limits::for_home(sys.root().to_owned());
    let preview = cleanup::preview(&req, &held, &limits, &sys, Mode::Trash);
    assert_eq!(preview.entries[0].status, EntryStatus::Ready);
    assert!(!preview.entries[0].reversible);
    let run = || cleanup::execute(&req, &held, &limits, &sys, Mode::Trash, &mut |_| {});
    engine(&sys, "switched");
    assert!(matches!(
        run().entries[0].result,
        EntryResult::Failed { .. }
    ));
    inventory(&sys, 1);
    assert!(matches!(
        run().entries[0].result,
        EntryResult::Failed { .. }
    ));
    inventory(&sys, 0);
    script(&sys, &["volume", "rm", "project_data"], "project_data");
    assert!(matches!(
        run().entries[0].result,
        EntryResult::Removed { .. }
    ));
    assert_eq!(
        sys.ran()
            .iter()
            .filter(|a| a.iter().any(|s| s == "rm"))
            .count(),
        1
    );
}

#[test]
fn prune_is_separate_and_never_targets_volumes() {
    let sys = TestSystem::new();
    inventory(&sys, 0);
    let items = Docker.discover(&ctx(&sys, &Settings::default())).unwrap();
    let held = Held::new([(&Docker as &dyn Module, items.as_slice())]);
    let prune = items
        .iter()
        .find(|i| i.kind == "maintenance" && i.actions.iter().any(|a| a.id == "systemPrune"))
        .unwrap();
    let limits = Limits::for_home(sys.root().to_owned());
    let preview = cleanup::preview(
        &[request(prune), request(find(&items, "image"))],
        &held,
        &limits,
        &sys,
        Mode::Trash,
    );
    assert!(matches!(preview.entries[0].status, EntryStatus::Blocked(_)));
    let preview = cleanup::preview(&[request(prune)], &held, &limits, &sys, Mode::Trash);
    assert!(!preview.entries[0].reversible);
    assert!(format!("{preview:?}").contains("system prune --force"));
    assert!(!format!("{preview:?}").contains("--volumes"));
}

#[test]
fn recorded_orbstack_output_keeps_cache_entries_visible() {
    let sys = TestSystem::new();
    engine(&sys, "engine-1");
    sys.replay(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/docker-df.json"));
    script(
        &sys,
        &[
            "image",
            "ls",
            "--filter",
            "dangling=true",
            "--quiet",
            "--no-trunc",
        ],
        "",
    );
    script(
        &sys,
        &[
            "network",
            "ls",
            "--filter",
            "dangling=true",
            "--quiet",
            "--no-trunc",
        ],
        "",
    );
    let items = Docker.discover(&ctx(&sys, &Settings::default())).unwrap();
    assert!(items.iter().any(|i| i.kind == "cache"));
}

fn cache_report(sys: &TestSystem, cache: serde_json::Value) {
    engine(sys, "engine-1");
    let df = serde_json::json!({"Images":null,"Containers":null,"Volumes":null,"BuildCache":cache});
    script(
        sys,
        &["system", "df", "-v", "--format", "json"],
        &df.to_string(),
    );
    for kind in ["image", "network"] {
        script(
            sys,
            &[
                kind,
                "ls",
                "--filter",
                "dangling=true",
                "--quiet",
                "--no-trunc",
            ],
            "",
        );
    }
}

#[test]
fn unknown_cache_status_prevents_both_bulk_commands() {
    let sys = TestSystem::new();
    cache_report(
        &sys,
        serde_json::json!([{"ID":"known","InUse":false},{"ID":"unknown","InUse":"?"}]),
    );
    let items = Docker.discover(&ctx(&sys, &Settings::default())).unwrap();
    assert!(items.iter().all(|i| i.actions.is_empty()));
}

#[test]
fn prune_refuses_a_larger_scope_and_only_executes_the_exact_confirmed_command() {
    let sys = TestSystem::new();
    let cache = serde_json::json!([{"ID":"old","InUse":false,"Shared":false,"Size":"16MB"}]);
    cache_report(&sys, cache.clone());
    let items = Docker.discover(&ctx(&sys, &Settings::default())).unwrap();
    let prune = items
        .iter()
        .find(|i| i.actions.iter().any(|a| a.id == "builderPrune"))
        .unwrap();
    let held = Held::new([(&Docker as &dyn Module, items.as_slice())]);
    let run = || {
        cleanup::execute(
            &[request(prune)],
            &held,
            &Limits::for_home(sys.root().to_owned()),
            &sys,
            Mode::Trash,
            &mut |_| {},
        )
    };
    cache_report(
        &sys,
        serde_json::json!([cache[0],{"ID":"new","InUse":false}]),
    );
    assert!(matches!(
        run().entries[0].result,
        EntryResult::Failed { .. }
    ));
    cache_report(&sys, cache);
    script(&sys, &["builder", "prune", "--all", "--force"], "");
    let outcome = run();
    let entry = &outcome.entries[0];
    assert_eq!(entry.mode, Mode::Permanent);
    assert_eq!(
        entry.commands[0],
        [
            "docker", "--host", HOST, "builder", "prune", "--all", "--force"
        ]
    );
    assert_eq!(outcome.freed_bytes, 16_000_000);
}

#[test]
fn dangling_image_means_verified_untagged_and_not_in_use() {
    let sys = TestSystem::new();
    for linked in [0, 1] {
        engine(&sys, "engine-1");
        let row = serde_json::json!({"ID":IMG,"Containers":linked,"Repository":"<none>","Tag":"<none>","UniqueSize":"5MB"});
        let df = serde_json::json!({"Images":[row,row],"Containers":null,"Volumes":null,"BuildCache":null});
        script(
            &sys,
            &["system", "df", "-v", "--format", "json"],
            &df.to_string(),
        );
        script(
            &sys,
            &[
                "image",
                "inspect",
                "--format",
                "{{.Id}}|{{.Created}}|{{.Metadata.LastTagTime}}|{{len .RepoTags}}",
                IMG,
            ],
            &format!("sha256:{IMG}|2025-12-31T01:01:01Z|0001-01-01T00:00:00Z|0"),
        );
        script(
            &sys,
            &[
                "image",
                "ls",
                "--filter",
                "dangling=true",
                "--quiet",
                "--no-trunc",
            ],
            &format!("sha256:{IMG}"),
        );
        script(
            &sys,
            &[
                "network",
                "ls",
                "--filter",
                "dangling=true",
                "--quiet",
                "--no-trunc",
            ],
            "",
        );
        let items = Docker.discover(&ctx(&sys, &Settings::default())).unwrap();
        assert_eq!(items.iter().filter(|i| i.kind == "image").count(), 1);
        let image = find(&items, "image");
        if linked == 0 {
            assert_eq!(image.verdict.level, Level::Safe);
            let held = Held::new([(&Docker as &dyn Module, items.as_slice())]);
            let preview = cleanup::preview(
                &[request(image)],
                &held,
                &Limits::for_home(sys.root().to_owned()),
                &sys,
                Mode::Trash,
            );
            assert!(format!("{preview:?}").contains(&format!("image rm sha256:{IMG}")));
            assert!(
                items
                    .iter()
                    .any(|i| i.actions.iter().any(|a| a.id == "imagePrune"))
            );
        } else {
            assert!(image.actions.is_empty());
            assert!(items.iter().all(|i| i.kind != "maintenance"));
        }
    }
}

#[test]
fn a_running_container_that_just_stopped_cannot_be_pruned() {
    let sys = TestSystem::new();
    engine(&sys, "engine-1");
    let df = serde_json::json!({"Images":null,"Volumes":null,"Containers":[{"ID":CID,"State":"running","Names":"api"}],"BuildCache":[{"ID":"existing","InUse":false}]});
    script(
        &sys,
        &["system", "df", "-v", "--format", "json"],
        &df.to_string(),
    );
    script(
        &sys,
        &[
            "container",
            "inspect",
            "--format",
            "{{.Id}}|{{.Image}}|{{.Created}}|{{.State.Status}}|{{.State.FinishedAt}}",
            CID,
        ],
        &format!("{CID}|sha256:ccc|2025-01-01T00:00:00Z|exited|2025-12-31T00:00:00Z"),
    );
    for kind in ["image", "network"] {
        script(
            &sys,
            &[
                kind,
                "ls",
                "--filter",
                "dangling=true",
                "--quiet",
                "--no-trunc",
            ],
            "",
        );
    }
    let items = Docker.discover(&ctx(&sys, &Settings::default())).unwrap();
    assert!(find(&items, "container").actions.is_empty());
    assert!(
        !items
            .iter()
            .any(|i| i.actions.iter().any(|a| a.id == "systemPrune"))
    );
}
