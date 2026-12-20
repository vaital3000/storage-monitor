use crate::{discover, git};
use std::path::{Path, PathBuf};
use storage_monitor_core::{
    action::Mode,
    module::{ActionOption, ActionSpec, Effect, FactValue, Item, Step, Target},
    scan::NodeKind,
    system::System,
};

pub fn actions(bytes: u64, can_delete_branch: bool) -> Vec<ActionSpec> {
    let mut options = vec![];
    if can_delete_branch {
        options.push(ActionOption {
            id: "deleteBranch".into(),
            label: "Also delete the local branch permanently".into(),
            default: false,
            force: false,
        });
    }
    vec![ActionSpec {
        id: "remove".into(),
        label: "Remove worktree".into(),
        estimated_free: bytes,
        options,
    }]
}

fn fact<'a>(item: &'a Item, key: &str) -> Option<&'a FactValue> {
    item.facts.iter().find(|f| f.key == key).map(|f| &f.value)
}

pub fn repo(item: &Item) -> Option<&Path> {
    match fact(item, "repository")? {
        FactValue::Path(p) => Some(p),
        _ => None,
    }
}

pub fn plan(item: &Item, options: &[String], mode: Mode) -> Vec<Step> {
    let Some(repo) = repo(item) else {
        return vec![];
    };
    let prune = || Step::Run {
        command: git::git(repo).args(["worktree", "prune"]),
        effect: Effect::Housekeeping,
    };
    if item.kind == "prunable" {
        return vec![prune()];
    }
    let Some(path) = item.path.as_ref() else {
        return vec![];
    };
    let target = Target::new(path, NodeKind::Dir);
    if item.kind == "orphaned" {
        return vec![Step::Delete(target)];
    }
    let mut steps = match mode {
        Mode::Trash if fact(item, "deferPrune").is_some() => vec![Step::Delete(target)],
        Mode::Trash => vec![Step::Delete(target), prune()],
        Mode::Permanent => vec![Step::Run {
            command: git::git(repo)
                .args(["worktree", "remove", "--force", "--"])
                .arg(path),
            effect: Effect::Removes(target),
        }],
    };
    if options.iter().any(|o| o == "deleteBranch") {
        let Some(FactValue::Text(branch)) = fact(item, "branch") else {
            return vec![];
        };
        steps.push(Step::Run {
            command: git::git(repo).args(["branch", "-D", "--", branch]),
            effect: Effect::Destroys,
        });
    }
    steps
}

pub fn validate(item: &Item, sys: &dyn System) -> bool {
    let Some(main) = repo(item) else {
        return false;
    };
    if item.kind == "orphaned" {
        return item
            .path
            .as_deref()
            .is_some_and(|p| discover::orphan(p, main) && discover::marker_only(p));
    }
    let Some(entries) = git::list(sys, main) else {
        return false;
    };
    if item.kind == "prunable" {
        if entries
            .iter()
            .any(|e| e.prunable && !e.locked && !discover::absent(&e.path))
        {
            return false;
        }
        let stale = entries
            .iter()
            .filter(|e| e.prunable && !e.locked)
            .map(|e| &e.path);
        let expected = item.facts.iter().filter_map(|f| match &f.value {
            FactValue::Path(p) if f.key.starts_with("missing") => Some(p),
            _ => None,
        });
        return stale.eq(expected);
    }
    let Some(root) = item.path.as_deref() else {
        return false;
    };
    let Some(entry) = entries
        .iter()
        .find(|e| e.path == root && !e.path.is_symlink())
    else {
        return false;
    };
    let branch = entry.branch.as_deref().unwrap_or("Detached HEAD");
    if entry.locked
        || entry.prunable
        || (fact(item, "deferPrune").is_none() && entries.iter().any(|e| e.prunable && !e.locked))
        || !git::linked(main, root)
        || discover::checked_size(root) != Some(item.size.bytes)
        || fact(item, "head") != Some(&FactValue::Text(entry.head.clone()))
        || fact(item, "branch") != Some(&FactValue::Text(branch.to_owned()))
    {
        return false;
    }
    let Some(status) = git::status(sys, entry) else {
        return false;
    };
    if !status.clean() {
        return false;
    }
    let default = git::default_ref(sys, main);
    let contained = git::contained(sys, main, &entry.head, default.as_deref());
    let unknown = || FactValue::Text("Unknown".into());
    fact(item, "defaultBranch")
        == Some(&FactValue::Text(
            default.unwrap_or_else(|| "Unknown".into()),
        ))
        && fact(item, "contained") == Some(&contained.map(FactValue::Flag).unwrap_or_else(unknown))
        && fact(item, "ahead") == Some(&status.ahead.map(FactValue::Count).unwrap_or_else(unknown))
}

pub fn metadata(item: &Item) -> Option<PathBuf> {
    (item.kind != "orphaned")
        .then(|| repo(item).map(|p| p.join(".git")))
        .flatten()
}
