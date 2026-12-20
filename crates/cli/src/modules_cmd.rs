//! `storage-monitor modules`: the cleanup modules of this build, and what one of them finds.
//!
//! The clean command shares discovery and the guarded cleanup engine with the desktop.

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use serde::Serialize;
use storage_monitor_core::module::{Availability, Context, Item, Level, Module};
use storage_monitor_core::paths;
use storage_monitor_core::system::RealSystem;
use storage_monitor_modules::registry;

use crate::quiet_on_broken_pipe;
use crate::report::human_bytes;

/// One module as `modules list` reports it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ModuleReport {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    tools: &'static [&'static str],
    available: bool,
    /// Why it cannot run here, when it cannot.
    reason: Option<String>,
}

/// What `modules run` reports.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RunReport<'a> {
    module: &'static str,
    items: &'a [Item],
}

/// Where a module looks: the machine's home and the app's data dir, which
/// `STORAGE_MONITOR_DATA_DIR` moves.
struct Places {
    settings: storage_monitor_core::settings::Settings,
    home: PathBuf,
    data_dir: PathBuf,
}

impl Places {
    fn of_this_machine() -> Result<Self, String> {
        Ok(Self {
            settings: storage_monitor_core::settings::Settings::load(&paths::data_dir())?,
            home: paths::home_dir().ok_or("cannot determine the home folder")?,
            data_dir: paths::data_dir(),
        })
    }

    fn context<'a>(&'a self, sys: &'a RealSystem) -> Context<'a> {
        Context {
            settings: &self.settings,
            sys,
            home: &self.home,
            data_dir: &self.data_dir,
        }
    }
}

pub fn list(json: bool) -> Result<ExitCode, String> {
    let places = Places::of_this_machine()?;
    let sys = RealSystem;
    let ctx = places.context(&sys);
    let reports: Vec<ModuleReport> = registry()
        .iter()
        .map(|module| {
            let descriptor = module.descriptor();
            let reason = match module.availability(&ctx) {
                Availability::Available => None,
                Availability::Unavailable { reason } => Some(reason),
            };
            ModuleReport {
                id: descriptor.id,
                name: descriptor.name,
                description: descriptor.description,
                tools: descriptor.tools,
                available: reason.is_none(),
                reason,
            }
        })
        .collect();
    if reports.is_empty() && !json {
        // On stderr, so that `modules list | wc -l` still counts modules.
        eprintln!("This build ships no cleanup modules.");
    }
    print(json, &reports, |out| {
        for report in &reports {
            let status = match &report.reason {
                None => "available".to_owned(),
                Some(reason) => format!("unavailable: {reason}"),
            };
            writeln!(out, "{}\t{}\t{status}", report.id, report.name)?;
            writeln!(out, "\t{}", report.description)?;
        }
        Ok(())
    })?;
    Ok(ExitCode::SUCCESS)
}

pub fn run(id: &str, json: bool, root: Option<PathBuf>) -> Result<ExitCode, String> {
    let modules = registry();
    let module = find(&modules, id)?;
    let mut places = Places::of_this_machine()?;
    if let Some(root) = root {
        if !root.is_dir() {
            return Err(format!("{} is not a directory", root.display()));
        }
        places.home = root.canonicalize().map_err(|e| e.to_string())?;
        places.settings.folders.clear();
        places.settings.default_root = None;
    }
    let sys = RealSystem;
    let ctx = places.context(&sys);
    if let Availability::Unavailable { reason } = module.availability(&ctx) {
        return Err(format!("the {id} module cannot run here: {reason}"));
    }
    let items = module
        .discover(&ctx)
        .map_err(|err| format!("the {id} module could not look around: {err}"))?;
    let report = RunReport {
        module: module.descriptor().id,
        items: &items,
    };
    print(json, &report, |out| {
        for item in &items {
            let size = if item.size.estimated {
                format!("~{}", human_bytes(item.size.bytes))
            } else {
                human_bytes(item.size.bytes)
            };
            writeln!(
                out,
                "{:<6}  {size:>9}  {}",
                level(item.verdict.level),
                item.title
            )?;
            for reason in &item.verdict.reasons {
                writeln!(out, "{:>19}{}", "", reason.text)?;
            }
        }
        Ok(())
    })?;
    Ok(ExitCode::SUCCESS)
}

/// The module with this id, or an error that names the ones there are.
fn find<'a>(modules: &'a [Box<dyn Module>], id: &str) -> Result<&'a dyn Module, String> {
    if let Some(module) = modules.iter().find(|module| module.descriptor().id == id) {
        return Ok(module.as_ref());
    }
    let known: Vec<&str> = modules
        .iter()
        .map(|module| module.descriptor().id)
        .collect();
    Err(if known.is_empty() {
        format!("unknown module {id}: this build ships no cleanup modules")
    } else {
        format!("unknown module {id}; this build has: {}", known.join(", "))
    })
}

fn level(level: Level) -> &'static str {
    match level {
        Level::Safe => "safe",
        Level::Review => "review",
        Level::Keep => "keep",
    }
}

/// Writes `value` as JSON or through `text`, to a locked stdout, and treats a closed pipe as
/// the end of the conversation rather than an error.
fn print<T: Serialize>(
    json: bool,
    value: &T,
    text: impl FnOnce(&mut io::StdoutLock<'static>) -> io::Result<()>,
) -> Result<(), String> {
    let mut out = io::stdout().lock();
    let written = if json {
        serde_json::to_writer_pretty(&mut out, value)
            .map_err(io::Error::from)
            .and_then(|()| writeln!(out))
    } else {
        text(&mut out)
    };
    match written {
        Ok(()) => out.flush().or_else(quiet_on_broken_pipe),
        Err(err) => quiet_on_broken_pipe(err),
    }
    .map_err(|err| err.to_string())
}

/// Plans carry ids only. Rebuild all items and commands from the installed modules
/// and stop before execution if any entry is blocked or lacks acknowledgement.
pub fn clean(
    plan: &std::path::Path,
    mode: storage_monitor_core::action::Mode,
    yes: bool,
    acknowledged: bool,
) -> Result<ExitCode, String> {
    use storage_monitor_core::{
        action::{ActionLog, EntryResult, EntryStatus, Limits},
        cleanup::{self, Held, Request},
    };
    let bytes = std::fs::read(plan).map_err(|e| format!("Cannot read {}. {e}", plan.display()))?;
    let requests: Vec<Request> =
        serde_json::from_slice(&bytes).map_err(|e| format!("Invalid cleanup plan. {e}"))?;
    if requests.is_empty() {
        return Err("The cleanup plan is empty.".into());
    }
    let places = Places::of_this_machine()?;
    let sys = RealSystem;
    let ctx = places.context(&sys);
    let modules = registry();
    let mut found = std::collections::BTreeMap::new();
    for request in &requests {
        let (id, _) = request
            .item
            .split_once(':')
            .ok_or("Expected a module-prefixed item id.")?;
        if found.contains_key(id) {
            continue;
        }
        let module = find(&modules, id)?;
        if let Availability::Unavailable { reason } = module.availability(&ctx) {
            return Err(reason);
        }
        let items = module.discover(&ctx).map_err(|e| e.to_string())?;
        found.insert(id, (module, items));
    }
    let held = Held::new(
        found
            .values()
            .map(|(module, items)| (*module, items.as_slice())),
    );
    let limits = Limits::for_roots(&places.home, &places.settings.folders);
    let preview = cleanup::preview(&requests, &held, &limits, &sys, mode);
    let blocked = preview
        .entries
        .iter()
        .any(|e| e.status != EntryStatus::Ready);
    if !yes || blocked {
        print(true, &preview, |_| Ok(()))?;
        return Ok(if blocked {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        });
    }
    if !acknowledged && preview.entries.iter().any(|e| !e.reversible) {
        return Err("Irreversible steps require --acknowledge-permanent as well as --yes.".into());
    }
    let outcome = cleanup::execute(&requests, &held, &limits, &sys, mode, &mut |_| {});
    let recorded = ActionLog::new(paths::actions_log()).append_cleanup(&outcome);
    print(true, &outcome, |_| Ok(()))?;
    recorded.map_err(|e| format!("Cleanup ran but the action log could not be saved. {e}"))?;
    Ok(
        if outcome
            .entries
            .iter()
            .all(|e| matches!(e.result, EntryResult::Removed { .. }))
        {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        },
    )
}
