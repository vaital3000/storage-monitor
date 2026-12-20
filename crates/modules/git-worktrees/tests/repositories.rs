use std::{fs, path::Path};
use storage_monitor_core::{
    action::{EntryResult, EntryStatus, Limits, Mode},
    cleanup::{self, Held, Request},
    module::{Command, Context, Level, Module},
    settings::Settings,
    system::RealSystem,
};
use storage_monitor_module_git_worktrees::GitWorktrees;

fn git(ctx: &Context, dir: &Path, args: &[&str]) {
    ctx.run_ok(
        &Command::new("git")
            .cwd(dir)
            .args([
                "-c",
                "user.name=Tester",
                "-c",
                "user.email=test@example.test",
                "-c",
                "commit.gpgSign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args.iter().copied()),
    )
    .unwrap();
}

#[test]
fn linked_checkout_is_unique_main_is_absent_and_late_edits_block_cleanup() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let repo = home.join("project");
    let linked = home.join("topic with spaces");
    let settings = Settings::default();
    let ctx = Context {
        settings: &settings,
        sys: &RealSystem,
        home: &home,
        data_dir: &home,
    };
    git(&ctx, &home, &["init", "-b", "main", "project"]);
    git(&ctx, &repo, &["commit", "--allow-empty", "-m", "base"]);
    git(
        &ctx,
        &repo,
        &["worktree", "add", "-b", "feature", "../topic with spaces"],
    );
    let module = GitWorktrees::default();
    let items = module.discover(&ctx).unwrap();
    assert_eq!(items.len(), 1);
    let item = &items[0];
    assert_eq!(item.path.as_deref(), Some(linked.as_path()));
    assert_eq!(item.verdict.level, Level::Safe);
    assert!(item.size.bytes > 0);
    let mut request = Request {
        item: item.id.clone(),
        action: "remove".into(),
        options: vec![],
        skip_reason: None,
    };
    let held = Held::new([(&module as &dyn Module, items.as_slice())]);
    let limits = Limits::for_home(home.clone());
    let preview = |r: &Request| {
        cleanup::preview(
            std::slice::from_ref(r),
            &held,
            &limits,
            &RealSystem,
            Mode::Trash,
        )
        .entries
        .remove(0)
    };
    assert!(preview(&request).reversible);
    request.options.push("deleteBranch".into());
    assert!(!preview(&request).reversible);
    request.options.clear();
    fs::write(linked.join("new.txt"), "unsaved").unwrap();
    let outcome = cleanup::execute(
        std::slice::from_ref(&request),
        &held,
        &limits,
        &RealSystem,
        Mode::Permanent,
        &mut |_| {},
    );
    assert!(!matches!(
        outcome.entries[0].result,
        EntryResult::Removed { .. }
    ));
    assert!(linked.join("new.txt").exists());
    let dirty = module.discover(&ctx).unwrap();
    assert_eq!(dirty[0].verdict.level, Level::Keep);
    let dirty_held = Held::new([(&module as &dyn Module, dirty.as_slice())]);
    assert!(matches!(
        cleanup::preview(
            &[request],
            &dirty_held,
            &limits,
            &RealSystem,
            Mode::Permanent
        )
        .entries[0]
            .status,
        EntryStatus::Blocked(_)
    ));
    git(&ctx, &linked, &["add", "new.txt"]);
    git(&ctx, &linked, &["commit", "-m", "unpublished"]);
    assert_eq!(module.discover(&ctx).unwrap()[0].verdict.level, Level::Keep);
    git(&ctx, &repo, &["worktree", "lock", "../topic with spaces"]);
    let locked = module.discover(&ctx).unwrap();
    assert!(locked[0].actions.is_empty());
}

#[test]
fn missing_and_detached_checkouts_are_reported_without_following_symlinks() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let home = base.join("repo");
    let ctx = Context {
        sys: &RealSystem,
        home: &home,
        data_dir: &base,
        settings: &Settings::default(),
    };
    git(&ctx, &base, &["init", "-b", "main", "repo"]);
    git(&ctx, &home, &["commit", "--allow-empty", "-m", "base"]);
    git(&ctx, &home, &["worktree", "add", "--detach", "../other"]);
    let module = GitWorktrees::default();
    let items = module.discover(&ctx).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].verdict.level, Level::Safe);
    let request = Request {
        item: items[0].id.clone(),
        action: "remove".into(),
        options: vec![],
        skip_reason: None,
    };
    let held = Held::new([(&module as &dyn Module, items.as_slice())]);
    let preview = cleanup::preview(
        &[request],
        &held,
        &Limits::for_home(home.clone()),
        &RealSystem,
        Mode::Trash,
    );
    assert!(matches!(preview.entries[0].status, EntryStatus::Blocked(_)));
    ctx.sys.remove(&base.join("other")).unwrap();
    let stale = module.discover(&ctx).unwrap();
    assert_eq!(stale.len(), 1);
    assert_eq!(stale[0].actions[0].id, "prune");
    assert_eq!(stale[0].size.bytes, 0);
    let held = Held::new([(&module as &dyn Module, stale.as_slice())]);
    let req = [Request {
        item: stale[0].id.clone(),
        action: "prune".into(),
        options: vec![],
        skip_reason: None,
    }];
    let refused = cleanup::preview(
        &req,
        &held,
        &Limits::for_home(base.join("elsewhere")),
        &RealSystem,
        Mode::Trash,
    );
    assert!(matches!(refused.entries[0].status, EntryStatus::Blocked(_)));
    let ran = cleanup::execute(
        &req,
        &held,
        &Limits::for_home(home.clone()),
        &RealSystem,
        Mode::Trash,
        &mut |_| {},
    );
    assert!(matches!(ran.entries[0].result, EntryResult::Removed { .. }));
    assert!(module.discover(&ctx).unwrap().is_empty());
}

#[test]
fn plans_are_scoped_to_the_repo_and_recheck_ignored_nested_repositories() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let repo = home.join("repo");
    let linked = home.join("linked");
    let ctx = Context {
        sys: &RealSystem,
        home: &home,
        data_dir: &home,
        settings: &Settings::default(),
    };
    git(&ctx, &home, &["init", "-b", "main", "repo"]);
    git(&ctx, &repo, &["commit", "--allow-empty", "-m", "base"]);
    git(
        &ctx,
        &repo,
        &["worktree", "add", "-b", "topic", "../linked"],
    );
    let module = GitWorktrees::default();
    let items = module.discover(&ctx).unwrap();
    let held = Held::new([(&module as &dyn Module, items.as_slice())]);
    let requests = [Request {
        item: items[0].id.clone(),
        action: "remove".into(),
        options: vec!["deleteBranch".into()],
        skip_reason: None,
    }];
    let limits = Limits::for_home(home.clone());
    let run = || {
        cleanup::execute(
            &requests,
            &held,
            &limits,
            &RealSystem,
            Mode::Permanent,
            &mut |_| {},
        )
    };
    fs::write(repo.join(".git/info/exclude"), "generated/\n").unwrap();
    git(&ctx, &linked, &["init", "-b", "main", "generated"]);
    assert!(matches!(
        run().entries[0].result,
        EntryResult::Failed { .. }
    ));
    assert!(linked.join("generated/.git").is_dir());
    ctx.sys.remove(&linked.join("generated")).unwrap();
    fs::create_dir(linked.join("generated")).unwrap();
    fs::write(linked.join("generated/data"), vec![1u8; 65536]).unwrap();
    assert!(matches!(
        run().entries[0].result,
        EntryResult::Failed { .. }
    ));
    ctx.sys.remove(&linked.join("generated")).unwrap();
    let result = run();
    assert!(
        matches!(result.entries[0].result, EntryResult::Removed { .. }),
        "{result:?}"
    );
    assert!(!linked.exists());
    assert!(repo.join(".git").exists());
    let refs = ctx
        .run_ok(
            &Command::new("git")
                .cwd(&repo)
                .args(["branch", "--list", "topic"]),
        )
        .unwrap();
    assert!(refs.stdout.is_empty());
}

#[test]
fn an_orphan_marker_cannot_authorize_deleting_personal_files() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let ctx = Context {
        sys: &RealSystem,
        home: &home,
        data_dir: &home,
        settings: &Settings::default(),
    };
    let folder = home.join("orphan");
    fs::create_dir(&folder).unwrap();
    fs::write(
        folder.join(".git"),
        format!("gitdir: {}/missing/.git/worktrees/orphan\n", home.display()),
    )
    .unwrap();
    let module = GitWorktrees::default();
    let items = module.discover(&ctx).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].kind, "orphaned");
    assert_eq!(items[0].verdict.level, Level::Safe);
    fs::write(folder.join("local.txt"), "mine").unwrap();
    assert!(module.revalidate(&items[0], &RealSystem).is_err());
    let items = module.discover(&ctx).unwrap();
    assert_eq!(items[0].verdict.level, Level::Keep);
    assert!(items[0].actions.is_empty());
}

/// Exercise Git itself with a private Trash, including on headless CI.
struct GitSandbox(storage_monitor_core::system::TestSystem);
use storage_monitor_core::system::{Invocation, Output, System, SystemError};

impl System for GitSandbox {
    fn symlink_metadata(&self, path: &Path) -> Result<fs::Metadata, SystemError> {
        self.0.symlink_metadata(path)
    }
    fn move_to_trash(&self, path: &Path) -> Result<(), SystemError> {
        self.0.move_to_trash(path)
    }
    fn remove(&self, path: &Path) -> Result<(), SystemError> {
        self.0.remove(path)
    }
    fn now(&self) -> chrono::DateTime<chrono::Utc> {
        RealSystem.now()
    }
    fn locate(&self, tool: &str) -> Option<std::path::PathBuf> {
        assert_eq!(tool, "git");
        RealSystem.locate(tool)
    }
    fn run(&self, invocation: &Invocation) -> Result<Output, SystemError> {
        RealSystem.run(invocation)
    }
}

#[test]
fn trash_moves_checkout_prunes_its_registration_and_preserves_the_branch() {
    let sys = GitSandbox(storage_monitor_core::system::TestSystem::new());
    let home = sys.0.root();
    let repo = home.join("repo");
    let ctx = Context {
        sys: &sys,
        home,
        data_dir: home,
        settings: &Settings::default(),
    };
    git(&ctx, home, &["init", "-b", "main", "repo"]);
    git(&ctx, &repo, &["commit", "--allow-empty", "-m", "base"]);
    git(
        &ctx,
        &repo,
        &["worktree", "add", "-b", "topic", "../linked"],
    );
    let module = GitWorktrees::default();
    let items = module.discover(&ctx).unwrap();
    let held = Held::new([(&module as &dyn Module, items.as_slice())]);
    let requests = [Request {
        item: items[0].id.clone(),
        action: "remove".into(),
        options: vec![],
        skip_reason: None,
    }];
    let result = cleanup::execute(
        &requests,
        &held,
        &Limits::for_home(home.to_owned()),
        &sys,
        Mode::Trash,
        &mut |_| {},
    );
    assert!(
        matches!(result.entries[0].result, EntryResult::Removed { .. }),
        "{result:?}"
    );
    assert!(!home.join("linked").exists());
    assert_eq!(fs::read_dir(sys.0.trash_dir()).unwrap().count(), 1);
    assert!(!repo.join(".git/worktrees/linked").exists());
    git(&ctx, &repo, &["show-ref", "--verify", "refs/heads/topic"]);
}

#[test]
fn redirected_registration_storage_cannot_offer_a_prune() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let repo = home.join("repo");
    let ctx = Context {
        sys: &RealSystem,
        home: &home,
        data_dir: &home,
        settings: &Settings::default(),
    };
    git(&ctx, &home, &["init", "-b", "main", "repo"]);
    git(&ctx, &repo, &["commit", "--allow-empty", "-m", "base"]);
    git(&ctx, &repo, &["worktree", "add", "--detach", "../linked"]);
    ctx.sys.remove(&home.join("linked")).unwrap();
    let module = GitWorktrees::default();
    let items = module.discover(&ctx).unwrap();
    assert_eq!(items[0].kind, "prunable");
    let storage = repo.join(".git/worktrees");
    let other = home.join("other");
    fs::create_dir_all(other.join("linked")).unwrap();
    for file in ["gitdir", "commondir", "HEAD"] {
        fs::copy(
            storage.join("linked").join(file),
            other.join("linked").join(file),
        )
        .unwrap();
    }
    ctx.sys.remove(&storage).unwrap();
    std::os::unix::fs::symlink(&other, &storage).unwrap();
    assert!(module.revalidate(&items[0], &RealSystem).is_err());
    assert!(module.discover(&ctx).unwrap().is_empty());
}

#[test]
fn trash_defers_pruning_and_branch_deletion_while_another_checkout_is_missing() {
    let sys = GitSandbox(storage_monitor_core::system::TestSystem::new());
    let home = sys.0.root();
    let repo = home.join("repo");
    let ctx = Context {
        sys: &sys,
        home,
        data_dir: home,
        settings: &Settings::default(),
    };
    git(&ctx, home, &["init", "-b", "main", "repo"]);
    git(&ctx, &repo, &["commit", "--allow-empty", "-m", "base"]);
    git(
        &ctx,
        &repo,
        &["worktree", "add", "-b", "topic", "../linked"],
    );
    git(&ctx, &repo, &["worktree", "add", "--detach", "../missing"]);
    sys.remove(&home.join("missing")).unwrap();
    let module = GitWorktrees::default();
    let items = module.discover(&ctx).unwrap();
    let item = items.iter().find(|i| i.kind == "worktree").unwrap();
    let action = &item.actions[0];
    assert!(
        action.options.is_empty(),
        "the registration would still lock the branch"
    );
    assert_eq!(module.plan(item, action, &[], Mode::Trash).len(), 1);
    let held = Held::new([(&module as &dyn Module, items.as_slice())]);
    let requests = [Request {
        item: item.id.clone(),
        action: "remove".into(),
        options: vec![],
        skip_reason: None,
    }];
    let outcome = cleanup::execute(
        &requests,
        &held,
        &Limits::for_home(home.to_owned()),
        &sys,
        Mode::Trash,
        &mut |_| {},
    );
    assert!(matches!(
        outcome.entries[0].result,
        EntryResult::Removed { .. }
    ));
    assert!(repo.join(".git/worktrees/missing").is_dir());
}
