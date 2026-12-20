use crate::{
    GitWorktrees, ID,
    actions::actions,
    git::{self, Checkout},
    github,
    verdict::{judge, reason},
};
use std::{
    collections::{BTreeSet, HashSet},
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};
use storage_monitor_core::{
    module::{Context, Fact, FactValue as Value, Item, Level, ModuleError, Size},
    scan::{ScanOptions, ScanProgress, Tree, scan},
};

#[derive(Default)]
struct Candidates {
    repos: BTreeSet<PathBuf>,
    orphans: BTreeSet<(PathBuf, PathBuf)>,
}

pub fn absent(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
}

pub fn orphan(path: &Path, repo: &Path) -> bool {
    git::marker(path)
        .is_some_and(|(main, admin)| main == repo && absent(&admin) && absent(&main.join(".git")))
}

// Without an index there is no way to tell generated data from unpublished work.
pub fn marker_only(root: &Path) -> bool {
    fs::read_dir(root)
        .is_ok_and(|mut entries| entries.all(|entry| entry.is_ok_and(|e| e.file_name() == ".git")))
}

fn candidates(ctx: &Context) -> Result<Candidates, ModuleError> {
    let mut found = Candidates::default();
    for folder in std::iter::once(ctx.home).chain(ctx.settings.folders.iter().map(PathBuf::as_path))
    {
        let Ok(root) = folder.canonicalize() else {
            continue;
        };
        if folder != ctx.home && folder != root {
            continue;
        }
        let Ok(meta) = fs::metadata(&root) else {
            continue;
        };
        let filters = ctx.settings.filters(&root).map_err(ModuleError::Other)?;
        let mut stack = vec![root];
        while let Some(path) = stack.pop() {
            let Ok(entries) = fs::read_dir(&path) else {
                continue;
            };
            for entry in entries.flatten() {
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_symlink() {
                    continue;
                }
                let child = entry.path();
                if filters.matches(&child) {
                    continue;
                }
                if entry.file_name() == ".git" {
                    if kind.is_dir() && child.join("worktrees").is_dir() {
                        found.repos.insert(path.clone());
                    } else if kind.is_file() {
                        if let Some((main, _)) = git::marker(&path) {
                            if git::linked(&main, &path) {
                                found.repos.insert(main);
                            } else if orphan(&path, &main) {
                                found.orphans.insert((path.clone(), main));
                            }
                        }
                    }
                } else if kind.is_dir()
                    && entry.file_name() != ".Trash"
                    && entry.metadata().is_ok_and(|m| m.dev() == meta.dev())
                {
                    stack.push(child);
                }
            }
        }
    }
    Ok(found)
}

fn text(key: &str, label: &str, value: impl Into<String>) -> Fact {
    Fact::new(key, label, Value::Text(value.into()))
}

fn base(repo: &Path, path: &Path, kind: &str) -> Item {
    let title = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    Item {
        id: format!("{ID}:{}", path.display()),
        module: ID.into(),
        kind: kind.into(),
        title,
        subtitle: Some(path.display().to_string()),
        path: Some(path.into()),
        size: Size::exact(0),
        last_used: None,
        verdict: reason(Level::Keep, "unverified", "Unable to verify this checkout"),
        facts: vec![Fact::new(
            "repository",
            "Repository",
            Value::Path(repo.into()),
        )],
        actions: vec![],
    }
}

/// A second repository inside a checkout has its own lifecycle. Never remove
/// it as a side effect of cleaning the outer worktree.
fn measure(item: &mut Item) -> bool {
    let path = item.path.as_ref().unwrap();
    let Some(size) = checked_size(path) else {
        return false;
    };
    item.size = Size::exact(size);
    true
}

pub fn checked_size(path: &Path) -> Option<u64> {
    let Ok(result) = scan(&ScanOptions::new(path.to_owned()), &ScanProgress::default()) else {
        return None;
    };
    (result.tree.errors().is_empty()
        && !result.tree.iter().any(|(id, node)| {
            node.name.as_ref() == ".git" && result.tree.parent(id) != Some(Tree::ROOT)
        }))
    .then_some(result.stats.bytes)
}

fn inspect(
    ctx: &Context,
    repo: &Path,
    entry: &Checkout,
    default: Option<&str>,
    pull: Option<github::Pull>,
    defer_prune: bool,
) -> Item {
    let mut item = base(repo, &entry.path, "worktree");
    let branch = entry.branch.as_deref().unwrap_or("Detached HEAD");
    item.title = entry.branch.clone().unwrap_or_else(|| {
        format!(
            "Detached {}",
            entry.head.chars().take(8).collect::<String>()
        )
    });
    item.facts.push(text("branch", "Branch", branch));
    item.facts.push(text("head", "HEAD", &entry.head));
    let complete = git::linked(repo, &entry.path) && measure(&mut item);
    if entry.locked {
        item.verdict = reason(Level::Keep, "locked", "Worktree is locked");
        return item;
    }
    if !complete {
        item.verdict = reason(
            Level::Keep,
            "incomplete",
            "Check the Git registration, nested repositories and unreadable files",
        );
        return item;
    }
    let Some(status) = git::status(ctx.sys, entry) else {
        return item;
    };
    let date = git::date(ctx.sys, repo, &entry.head);
    item.last_used = date;
    if let Some(date) = date {
        item.facts
            .push(Fact::new("commitDate", "Last commit", Value::Date(date)));
    }
    let contained = git::contained(ctx.sys, repo, &entry.head, default);
    let age = date.map(|d| (ctx.sys.now() - d).num_days());
    let merged = pull.as_ref().is_some_and(|pr| pr.covers(&entry.head));
    item.verdict = judge(
        &status,
        pull.as_ref().map(|pr| pr.state.as_str()),
        merged,
        contained,
        age,
        ctx.settings.worktree_stale_days,
    );
    let unknown = || Value::Text("Unknown".into());
    item.facts.extend([
        Fact::new("modified", "Modified", Value::Count(status.modified)),
        Fact::new("untracked", "Untracked", Value::Count(status.untracked)),
        text(
            "upstream",
            "Upstream",
            status.upstream.as_deref().unwrap_or("None"),
        ),
        Fact::new(
            "ahead",
            "Ahead",
            status.ahead.map(Value::Count).unwrap_or_else(unknown),
        ),
        Fact::new(
            "behind",
            "Behind",
            status.behind.map(Value::Count).unwrap_or_else(unknown),
        ),
        text(
            "defaultBranch",
            "Default branch",
            default.unwrap_or("Unknown"),
        ),
        Fact::new(
            "contained",
            "In default branch",
            contained.map(Value::Flag).unwrap_or_else(unknown),
        ),
    ]);
    if let Some(pr) = pull {
        item.facts.push(Fact::new(
            "pr",
            "Pull request",
            Value::Link {
                label: format!("#{} {}", pr.number, pr.state),
                url: pr.url,
            },
        ));
        if let Some(at) = pr.merged_at {
            item.facts
                .push(Fact::new("mergedAt", "Merged", Value::Date(at)));
        }
    } else {
        item.facts.push(text("pr", "Pull request", "Unknown"));
    }
    if status.clean() && item.verdict.level != Level::Keep {
        let can_delete = entry.branch.as_deref().is_some_and(|name| {
            !matches!(name, "main" | "master")
                && default.is_some_and(|d| {
                    d.trim_start_matches("refs/heads/")
                        .trim_start_matches("refs/remotes/origin/")
                        != name
                })
        });
        // Git prunes the entire repository. Defer pruning if it would
        // discard another registration. The retained registration also
        // prevents Git from deleting the branch after a move to Trash.
        if defer_prune {
            item.facts.push(Fact::new(
                "deferPrune",
                "Prune separately",
                Value::Flag(true),
            ));
        }
        item.actions = actions(item.size.bytes, can_delete && !defer_prune);
    }
    item
}

pub fn discover(module: &GitWorktrees, ctx: &Context) -> Result<Vec<Item>, ModuleError> {
    let found = candidates(ctx)?;
    let online = !found.repos.is_empty() && github::authenticated(ctx);
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    for repo in found.repos {
        let Some(entries) = git::list(ctx.sys, &repo) else {
            continue;
        };
        let default = git::default_ref(ctx.sys, &repo);
        let remote = if online {
            git::read(ctx.sys, &repo, &["config", "--get", "remote.origin.url"])
                .and_then(|url| github::github_repo(&url))
        } else {
            None
        };
        let mut missing = Vec::new();
        let defer_prune = entries.iter().any(|e| e.prunable && !e.locked);
        for mut entry in entries {
            if entry.prunable && !entry.locked && absent(&entry.path) {
                missing.push(entry.path);
                continue;
            }
            if entry.path.is_symlink() {
                continue;
            }
            if let Ok(path) = entry.path.canonicalize() {
                entry.path = path;
            }
            if repo.starts_with(&entry.path) || !seen.insert(entry.path.clone()) {
                continue;
            }
            let pull = remote
                .as_deref()
                .zip(entry.branch.as_deref())
                .and_then(|(r, b)| module.lookup.get(ctx, r, b, &entry.head));
            items.push(inspect(
                ctx,
                &repo,
                &entry,
                default.as_deref(),
                pull,
                defer_prune,
            ));
        }
        if !missing.is_empty() {
            let mut item = base(&repo, &repo, "prunable");
            item.id = format!("{ID}:prune:{}", repo.display());
            item.title = format!("Prune stale entries ({})", missing.len());
            item.path = None;
            item.verdict = reason(Level::Safe, "prunable", "Git still lists missing worktrees");
            for path in missing {
                item.facts.push(Fact::new(
                    format!("missing{}", item.facts.len()),
                    "Missing checkout",
                    Value::Path(path),
                ));
            }
            item.actions = vec![storage_monitor_core::module::ActionSpec {
                id: "prune".into(),
                label: "Prune stale entries".into(),
                estimated_free: 0,
                options: vec![],
            }];
            items.push(item);
        }
    }
    for (path, main) in found.orphans {
        if !seen.insert(path.clone()) {
            continue;
        }
        let mut item = base(&main, &path, "orphaned");
        if measure(&mut item) && marker_only(&path) {
            item.verdict = reason(
                Level::Safe,
                "orphaned",
                "Repository is missing. Only the Git marker remains.",
            );
            item.actions = actions(item.size.bytes, false);
        } else {
            item.verdict = reason(
                Level::Keep,
                "orphaned",
                "Repository is missing. Local files cannot be verified.",
            );
        }
        items.push(item);
    }
    items.sort_by(|a, b| b.size.bytes.cmp(&a.size.bytes).then(a.id.cmp(&b.id)));
    Ok(items)
}
