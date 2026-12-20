use super::{derived, fact, item, offer, old, verdict};
use std::{
    collections::{HashMap, HashSet},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};
use storage_monitor_core::{
    module::{Context, Item, Level, Size},
    scan::{ScanOptions, ScanProgress, scan_with_links},
};

/// Check the complete chain, including Developer and Xcode. A redirect to
/// another allowed folder is still outside this module's scope.
fn directory(path: &Path) -> bool {
    path.canonicalize().is_ok_and(|p| p == path) && path.is_dir()
}

fn children(path: &Path) -> Vec<PathBuf> {
    if !directory(path) {
        return vec![];
    }
    let mut paths: Vec<_> = fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            e.file_type().is_ok_and(|t| t.is_dir())
                && e.file_name().to_str().is_some_and(|s| !s.starts_with('.'))
        })
        .map(|e| e.path())
        .collect();
    paths.sort();
    paths
}

fn name(path: &Path) -> &str {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
}

fn version(path: &Path) -> Option<Vec<u32>> {
    // Some versions include a device model before the OS and a build after it.
    let text = name(path).split_once(" (").map_or(name(path), |(s, _)| s);
    let v = text.split_whitespace().next_back()?;
    let mut parts = v
        .split('.')
        .map(str::parse::<u32>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    parts.resize(3, 0);
    Some(parts)
}

fn superseded(path: &Path) -> bool {
    let Some(v) = version(path) else { return false };
    path.parent().is_some_and(|parent| {
        children(parent)
            .iter()
            .filter_map(|p| version(p))
            .any(|other| other > v)
    })
}

/// Use the scanner's allocated size and hard-link rules. A fresh scan just
/// before execution also catches writes below an unchanged top directory.
fn measure(
    path: &Path,
    mut artifacts: Option<&mut derived::Artifacts>,
    mut record: impl FnMut((u64, u64), u64),
) -> Option<(String, u64)> {
    if !directory(path) {
        return None;
    }
    let meta = fs::symlink_metadata(path).ok()?;
    let result = scan_with_links(
        &ScanOptions::new(path.into()),
        &ScanProgress::default(),
        &mut record,
    )
    .ok()?;
    if !result.tree.errors().is_empty() || result.root != path {
        return None;
    }
    let mut rev = DefaultHasher::new();
    (meta.dev(), meta.ino(), meta.mtime_nsec()).hash(&mut rev);
    for (id, node) in result.tree.iter() {
        if node.name.as_ref() == ".git" {
            return None;
        }
        if let Some(build) = &mut artifacts {
            build.record(&result.tree, id, node);
        }
        (
            result.tree.parent(id),
            node.kind as u8,
            &node.name,
            node.size,
            node.logical_size,
            node.mtime,
            node.file_count,
        )
            .hash(&mut rev);
    }
    Some((
        format!("{}:{:016x}", path.to_str()?, rev.finish()),
        result.stats.bytes,
    ))
}

pub(super) fn unchanged(i: &Item, path: &Path) -> bool {
    (i.kind != "deviceSupport" || superseded(path))
        && measure(path, None, |_, _| {}).is_some_and(|(key, _)| {
            // The revision already includes this tree's full byte count. The
            // displayed share can be smaller if another project owns a link.
            i.id == format!("xcode:{}:{key}", i.kind)
        })
}

pub(super) fn discover(ctx: &Context) -> Vec<Item> {
    let mut measured = vec![];
    let now = ctx.sys.now();
    let settings = ctx.settings;
    let mut add = |path: &Path, kind: &str, title: String, workspace: Option<&Path>| {
        if !directory(path) {
            return;
        }
        let modified = fs::symlink_metadata(path)
            .ok()
            .and_then(|m| m.modified().ok())
            .map(Into::into);
        let mut links = HashMap::new();
        let mut artifacts = derived::Artifacts::default();
        let build = (kind == "derivedData").then_some(&mut artifacts);
        let (key, size, decision) = match measure(path, build, |id, size| {
            links.insert(id, size);
        }) {
            None => (
                path.display().to_string(),
                Size::estimated(0),
                verdict(
                    Level::Keep,
                    "incomplete",
                    "Cannot safely measure this folder or it contains a Git checkout.",
                ),
            ),
            Some((key, bytes)) => {
                let decision = match kind {
                    "derivedData" => artifacts.decision(
                        old(now, modified, settings.xcode_derived_days),
                        settings.xcode_derived_days,
                    ),
                    "archive" if old(now, modified, settings.xcode_archive_days) => verdict(
                        Level::Review,
                        "oldArchive",
                        "An older archive can contain the only copy of release symbols. Check your backups first.",
                    ),
                    "archive" => verdict(
                        Level::Keep,
                        "recentArchive",
                        "Recent archive or unknown age. Keep its release symbols.",
                    ),
                    "deviceSupport" if superseded(path) => verdict(
                        Level::Review,
                        "olderSupport",
                        "A newer support version is installed for this platform.",
                    ),
                    "deviceSupport" => verdict(
                        Level::Keep,
                        "currentSupport",
                        "Newest installed version or version unknown.",
                    ),
                    _ => verdict(
                        Level::Review,
                        "shared",
                        "Shared cache. Close Xcode and Simulator before cleaning. The next build or preview may take longer.",
                    ),
                };
                (key, Size::exact(bytes), decision)
            }
        };
        let mut i = item(kind, &key, title, size, modified, decision);
        i.path = Some(path.into());
        if kind == "derivedData" {
            derived::identify(ctx, &mut i, workspace);
            artifacts.describe(&mut i);
        } else {
            let state = match kind {
                "archive" => "Release archive",
                "deviceSupport" => "Device support",
                _ => "Shared",
            };
            i.facts.push(fact("state", "Status", state));
        }
        measured.push((i, links));
    };
    let developer = ctx.home.join("Library/Developer");
    let root = developer.join("Xcode");
    for path in children(&root.join("DerivedData")) {
        match name(&path) {
            "ModuleCache.noindex" | "CompilationCache.noindex" | "SDKStatCaches.noindex" => {
                add(&path, "xcodeCache", name(&path).into(), None)
            }
            _ => {
                if let Some((title, workspace)) = derived::project(&path) {
                    add(&path, "derivedData", title, workspace.as_deref())
                }
            }
        }
    }
    for group in children(&root.join("Archives")) {
        let entries = if name(&group).ends_with(".xcarchive") {
            vec![group]
        } else if chrono::NaiveDate::parse_from_str(name(&group), "%Y-%m-%d").is_ok() {
            children(&group)
        } else {
            continue;
        };
        for path in entries {
            if let Some(title) = name(&path).strip_suffix(".xcarchive") {
                add(&path, "archive", title.into(), None)
            }
        }
    }
    for platform in ["iOS", "watchOS", "tvOS", "visionOS", "xrOS", "iPadOS"] {
        for path in children(&root.join(format!("{platform} DeviceSupport"))) {
            add(
                &path,
                "deviceSupport",
                format!("{platform} {}", name(&path)),
                None,
            )
        }
    }
    for (relative, title) in [
        (
            "Xcode/UserData/Previews/Simulator Devices",
            "Preview simulators",
        ),
        ("Xcode/UserData/Previews/Caches", "Preview caches"),
        ("CoreSimulator/Caches", "CoreSimulator caches"),
    ] {
        add(&developer.join(relative), "xcodeCache", title.into(), None)
    }
    // A folder may share object files with another build or archive.
    // The scanner already counted each inode once within each folder.
    measured.sort_by(|a, b| a.0.path.cmp(&b.0.path));
    let mut seen = HashSet::new();
    measured
        .into_iter()
        .map(|(mut i, links)| {
            if !i.size.estimated {
                for (id, size) in links {
                    if !seen.insert(id) {
                        i.size.bytes = i.size.bytes.saturating_sub(size)
                    }
                }
            }
            let bytes = i.size.bytes;
            let label = if i.kind == "derivedData" {
                derived::delete_label(&i)
            } else {
                "Delete folder".into()
            };
            offer(&mut i, "delete", &label, bytes);
            i
        })
        .collect()
}
