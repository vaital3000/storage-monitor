use chrono::{DateTime, Utc};
use std::{
    fs,
    path::{Path, PathBuf},
};
use storage_monitor_core::{
    module::{Command, Context},
    system::System,
};

pub fn git(dir: &Path) -> Command {
    Command::new("git")
        .args([
            "--no-optional-locks",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
            "-C",
        ])
        .arg(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
}

pub fn read(sys: &dyn System, dir: &Path, args: &[&str]) -> Option<String> {
    let out = Context::read(sys, &git(dir).args(args.iter().copied())).ok()?;
    if !out.success() {
        return None;
    }
    Some(
        String::from_utf8(out.stdout)
            .ok()?
            .trim_end_matches('\n')
            .to_owned(),
    )
}

fn pointer(file: &Path) -> Option<String> {
    let meta = fs::symlink_metadata(file).ok()?;
    if !meta.is_file() || meta.len() > 8192 {
        return None;
    }
    fs::read_to_string(file).ok()
}

/// Return the repository identified by an actual linked-worktree marker.
/// A submodule, a separate git directory and an arbitrary .git file do not qualify.
pub fn marker(root: &Path) -> Option<(PathBuf, PathBuf)> {
    let line = pointer(&root.join(".git"))?;
    let admin = root.join(line.trim_end_matches('\n').strip_prefix("gitdir: ")?);
    let worktrees = admin.parent()?;
    let common = worktrees.parent()?;
    if worktrees.file_name()? != "worktrees"
        || common.file_name()? != ".git"
        || admin.file_name().is_none()
    {
        return None;
    }
    let repo = common.parent()?;
    Some((
        repo.canonicalize().unwrap_or_else(|_| repo.to_owned()),
        admin,
    ))
}

pub fn linked(repo: &Path, root: &Path) -> bool {
    let Some((main, admin)) = marker(root) else {
        return false;
    };
    let Ok(actual) = admin.canonicalize() else {
        return false;
    };
    main == repo
        && actual.parent() == Some(repo.join(".git/worktrees").as_path())
        && pointer(&actual.join("gitdir"))
            .and_then(|path| actual.join(path.trim_end_matches('\n')).canonicalize().ok())
            .is_some_and(|p| p == root.join(".git"))
        && pointer(&actual.join("commondir"))
            .and_then(|path| actual.join(path.trim_end_matches('\n')).canonicalize().ok())
            .is_some_and(|p| p == repo.join(".git"))
}

#[derive(Default, Debug)]
pub struct Checkout {
    pub path: PathBuf,
    pub head: String,
    pub branch: Option<String>,
    pub locked: bool,
    pub prunable: bool,
}

fn parse_list(raw: &str) -> Vec<Checkout> {
    // -z preserves newlines, quotes and Unicode. The first entry always owns
    // the common git directory, even when its branch is detached.
    raw.split("\0\0")
        .skip(1)
        .filter_map(|record| {
            let mut lines = record.split('\0');
            let path = PathBuf::from(lines.next()?.strip_prefix("worktree ")?);
            if !path.is_absolute() {
                return None;
            }
            let mut entry = Checkout {
                path,
                ..Default::default()
            };
            for line in lines {
                if let Some(head) = line.strip_prefix("HEAD ") {
                    entry.head = head.to_owned();
                }
                if let Some(branch) = line.strip_prefix("branch refs/heads/") {
                    entry.branch = Some(branch.to_owned());
                }
                entry.locked |= line == "locked" || line.starts_with("locked ");
                entry.prunable |= line == "prunable" || line.starts_with("prunable ");
            }
            Some(entry)
        })
        .collect()
}

pub fn list(sys: &dyn System, repo: &Path) -> Option<Vec<Checkout>> {
    // Pruning writes to the whole registration directory. Check it again
    // on every list, including the final one just before execution.
    let registry = repo.join(".git/worktrees");
    if registry.canonicalize().ok()? != registry {
        return None;
    }
    for entry in fs::read_dir(registry).ok()? {
        if entry.ok()?.file_type().ok()?.is_symlink() {
            return None;
        }
    }
    let raw = read(sys, repo, &["worktree", "list", "--porcelain", "-z"])?;
    if raw.split('\0').next()?.strip_prefix("worktree ")? != repo.to_str()? {
        return None;
    }
    Some(parse_list(&raw))
}

#[derive(Debug, Default)]
pub struct Status {
    pub modified: u64,
    pub untracked: u64,
    pub ahead: Option<u64>,
    pub behind: Option<u64>,
    pub upstream: Option<String>,
}

impl Status {
    pub fn clean(&self) -> bool {
        self.modified == 0 && self.untracked == 0
    }
}

pub fn status(sys: &dyn System, entry: &Checkout) -> Option<Status> {
    // Avoid invoking repository-defined tools when looking for changes.
    if read(sys, &entry.path, &["rev-parse", "--show-toplevel"])? != entry.path.to_str()? {
        return None;
    }
    let per_worktree = read(
        sys,
        &entry.path,
        &["config", "--bool", "--get", "extensions.worktreeConfig"],
    );
    for scope in ["--local", "--worktree"] {
        if scope == "--worktree" && per_worktree.as_deref() != Some("true") {
            continue;
        }
        let filters = Context::read(
            sys,
            &git(&entry.path).args([
                "config",
                scope,
                "--includes",
                "--get-regexp",
                r"^filter\..*\.(clean|process)$",
            ]),
        )
        .ok()?;
        if filters.status != Some(1) {
            return None;
        }
    }
    let raw = read(
        sys,
        &entry.path,
        &[
            "status",
            "--porcelain=v2",
            "--branch",
            "-z",
            "--untracked-files=all",
            "--ignore-submodules=none",
        ],
    )?;
    let mut result = Status::default();
    let mut lines = raw.split('\0');
    let mut head = None;
    let mut branch = None;
    while let Some(line) = lines.next() {
        if let Some(value) = line.strip_prefix("# branch.oid ") {
            head = Some(value);
        } else if let Some(value) = line.strip_prefix("# branch.head ") {
            branch = Some(value);
        } else if let Some(value) = line.strip_prefix("# branch.upstream ") {
            result.upstream = Some(value.to_owned());
        } else if let Some(value) = line.strip_prefix("# branch.ab +") {
            let (ahead, behind) = value.split_once(" -")?;
            result.ahead = Some(ahead.parse().ok()?);
            result.behind = Some(behind.parse().ok()?);
        } else if line.starts_with("? ") {
            result.untracked += 1;
        } else if !line.is_empty() && !line.starts_with("# ") {
            result.modified += 1;
            if line.starts_with("2 ") {
                lines.next()?;
            }
        }
    }
    if head != Some(entry.head.as_str())
        || branch != Some(entry.branch.as_deref().unwrap_or("(detached)"))
    {
        return None;
    }
    Some(result)
}

pub fn default_ref(sys: &dyn System, repo: &Path) -> Option<String> {
    let symbolic = read(
        sys,
        repo,
        &["symbolic-ref", "-q", "refs/remotes/origin/HEAD"],
    );
    symbolic
        .into_iter()
        .chain(["refs/heads/main".to_owned(), "refs/heads/master".to_owned()])
        .find(|r| read(sys, repo, &["rev-parse", "--verify", r]).is_some())
}

pub fn contained(sys: &dyn System, repo: &Path, head: &str, default: Option<&str>) -> Option<bool> {
    let out = Context::read(
        sys,
        &git(repo).args(["merge-base", "--is-ancestor", head, default?]),
    )
    .ok()?;
    match out.status {
        Some(0) => Some(true),
        Some(1) => Some(false),
        _ => None,
    }
}

pub fn date(sys: &dyn System, repo: &Path, head: &str) -> Option<DateTime<Utc>> {
    let epoch = read(sys, repo, &["log", "-1", "--format=%ct", head, "--"])?;
    DateTime::from_timestamp(epoch.parse().ok()?, 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn primary_is_skipped_and_paths_are_not_split_on_whitespace() {
        let trees = parse_list(
            "worktree /project\0HEAD a\0\0worktree /a b\nc\0HEAD b\0detached\0locked why\0\0worktree /gone\0prunable missing\0\0",
        );
        assert_eq!(trees.len(), 2);
        assert_eq!(trees[0].path, Path::new("/a b\nc"));
        assert!(trees[0].locked && trees[0].branch.is_none() && trees[1].prunable);
    }
}
