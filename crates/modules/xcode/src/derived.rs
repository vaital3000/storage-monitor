//! Project identity is advisory. Only the folder found under DerivedData is a target.
use super::{fact, verdict};
use std::{
    fs,
    io::ErrorKind,
    path::{Component, Path, PathBuf},
};
use storage_monitor_core::{
    module::{Context, Fact, FactValue, Item, Level, Reason, Verdict},
    scan::{Node, NodeId, NodeKind, Tree},
};

pub(super) fn project(path: &Path) -> Option<(String, Option<PathBuf>)> {
    let info = path.join("info.plist");
    if fs::symlink_metadata(&info).is_ok_and(|m| m.is_file() && m.len() <= 1024 * 1024)
        && let Ok(dict) = plist::from_file::<_, plist::Dictionary>(&info)
        && let Some(workspace) = dict.get("WorkspacePath").and_then(plist::Value::as_string)
        && let workspace = Path::new(workspace)
        && workspace.is_absolute()
        && !workspace.components().any(|c| c == Component::ParentDir)
        && let Some(title) = workspace.file_stem().and_then(|s| s.to_str())
    {
        return Some((title.into(), Some(workspace.into())));
    }
    let (title, suffix) = path.file_name()?.to_str()?.rsplit_once('-')?;
    (!title.is_empty()
        && matches!(suffix.len(), 26 | 28)
        && suffix.bytes().all(|c| c.is_ascii_lowercase()))
    .then(|| (title.into(), None))
}

// A plist can name an arbitrary location. Only check local paths in scope,
// stopping at the first redirect. A failed check never authorizes cleanup.
fn status(ctx: &Context, workspace: &Path) -> &'static str {
    let mut roots =
        std::iter::once(ctx.home).chain(ctx.settings.folders.iter().map(PathBuf::as_path));
    let Some((root, relative)) =
        roots.find_map(|root| workspace.strip_prefix(root).ok().map(|p| (root, p)))
    else {
        return "Not checked";
    };
    let mut path = root.to_owned();
    for part in relative {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_dir() => (),
            Err(e) if e.kind() == ErrorKind::NotFound => return "Not found",
            _ => return "Not checked",
        }
    }
    "Found"
}

pub(super) fn identify(ctx: &Context, item: &mut Item, workspace: Option<&Path>) {
    let state = if let Some(path) = workspace {
        item.facts.push(Fact::new(
            "workspace",
            "Workspace",
            FactValue::Path(path.into()),
        ));
        let parent = path.parent().unwrap_or(path);
        // Show the checkout folder even when all workspaces are called Runner.
        // Repo/.worktrees/<checkout>/... and .codex/worktrees/<checkout>/Repo/...
        let parts: Vec<_> = parent.iter().filter_map(|s| s.to_str()).collect();
        let checkout = parts
            .iter()
            .rposition(|p| matches!(*p, ".worktrees" | "worktrees"));
        let label = match checkout {
            Some(n) if n > 0 && n + 1 < parts.len() => {
                item.title.push_str(&format!(" · {}", parts[n + 1]));
                let mut context = Vec::new();
                if parts[n] == ".worktrees" {
                    context.push(parts[n - 1]);
                }
                context.extend_from_slice(&parts[n + 2..]);
                context.join("/")
            }
            _ => parent
                .strip_prefix(ctx.home)
                .unwrap_or(parent)
                .display()
                .to_string(),
        };
        item.subtitle = Some(label);
        status(ctx, path)
    } else {
        let suffix = item
            .path
            .as_deref()
            .and_then(Path::file_name)
            .and_then(|s| s.to_str())
            .and_then(|s| s.rsplit_once('-'));
        if let Some((_, hash)) = suffix {
            item.subtitle = Some(format!("Unknown workspace · {}", &hash[..8]));
        }
        "Unknown"
    };
    item.facts
        .push(fact("workspaceStatus", "Workspace status", state));
}

#[derive(Default)]
pub(super) struct Artifacts {
    symbols: u64,
    results: u64,
    archives: u64,
}

impl Artifacts {
    pub fn record(&mut self, tree: &Tree, id: NodeId, node: &Node) {
        if node.kind != NodeKind::Dir || id == Tree::ROOT {
            return;
        }
        if node.name.ends_with(".xcresult") {
            self.results += 1;
        } else if node.name.ends_with(".xcarchive") {
            self.archives += 1;
        } else if node.name.ends_with(".dSYM") {
            // Only exclude known debug simulator products. Unknown layouts
            // may hold the only matching symbols for a distributed binary.
            let simulator = tree.ancestors(id).iter().any(|&parent| {
                tree.get(parent).is_some_and(|n| {
                    matches!(
                        n.name.as_ref(),
                        "Debug-iphonesimulator"
                            | "Debug-appletvsimulator"
                            | "Debug-watchsimulator"
                            | "Debug-xrsimulator"
                    )
                })
            });
            if !simulator {
                self.symbols += 1;
            }
        }
    }

    pub fn decision(&self, old: bool, days: u16) -> Verdict {
        let mut reasons = Vec::new();
        if self.symbols > 0 {
            reasons.push(Reason::new("symbols", "Keep these dSYMs until you have a matching copy for crash reports. Rebuilding may produce different symbols."));
        }
        if self.archives > 0 {
            reasons.push(Reason::new(
                "archives",
                "Back up any release archives you need before deleting this folder.",
            ));
        }
        if self.results > 0 {
            reasons.push(Reason::new(
                "testResults",
                "Save any test results you need. A new build cannot recreate past test runs.",
            ));
        }
        if !reasons.is_empty() {
            Verdict::new(Level::Review, reasons)
        } else if old {
            verdict(
                Level::Safe,
                "oldBuild",
                format!(
                    "Rebuildable data. Folder unchanged for at least {days} days. The next build may take longer."
                ),
            )
        } else {
            verdict(
                Level::Review,
                "recentBuild",
                format!(
                    "Modified in the last {days} days or age unknown. You can delete this folder once the build finishes. Xcode will rebuild the cache as needed."
                ),
            )
        }
    }

    pub fn describe(&self, item: &mut Item) {
        let state = if item.verdict.level == Level::Keep {
            "Unverified"
        } else {
            for (key, label, count) in [
                ("symbols", "dSYMs to check", self.symbols),
                ("archives", "Archives", self.archives),
                ("testResults", "Test results", self.results),
            ] {
                if count > 0 {
                    item.facts
                        .push(Fact::new(key, label, FactValue::Count(count)));
                }
            }
            if self.symbols > 0 {
                "Check dSYMs"
            } else if self.archives > 0 {
                "Check archives"
            } else if self.results > 0 {
                "Check tests"
            } else if item.verdict.level == Level::Safe {
                "Rebuildable"
            } else {
                "Recent build"
            }
        };
        item.facts.push(fact("state", "Status", state));
    }
}

pub(super) fn delete_label(item: &Item) -> String {
    let warnings: Vec<_> = item
        .verdict
        .reasons
        .iter()
        .filter_map(|r| match r.code.as_str() {
            "symbols" => Some("dSYMs"),
            "archives" => Some("archives"),
            "testResults" => Some("test results"),
            _ => None,
        })
        .collect();
    if warnings.is_empty() {
        "Delete build data".into()
    } else {
        format!("Delete build data including {}", warnings.join(", "))
    }
}
