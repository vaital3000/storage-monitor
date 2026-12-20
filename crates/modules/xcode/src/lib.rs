//! Xcode owns build folders. CoreSimulator owns devices and runtimes.
mod derived;
mod folders;
mod simulators;

use chrono::{DateTime, Utc};
use storage_monitor_core::{
    action::Mode,
    module::{
        ActionSpec, Availability, Context, Descriptor, Fact, FactValue, Item, Level, Module,
        ModuleError, Presentation, Reason, Size, Step, Target, Verdict,
    },
    scan::NodeKind,
    system::System,
};

pub struct Xcode;
fn verdict(level: Level, code: &str, reason: impl Into<String>) -> Verdict {
    Verdict::new(level, vec![Reason::new(code, reason)])
}

fn fact(key: &str, label: &str, value: impl Into<String>) -> Fact {
    Fact::new(key, label, FactValue::Text(value.into()))
}

fn old(now: DateTime<Utc>, then: Option<DateTime<Utc>>, days: u16) -> bool {
    then.is_some_and(|date| (now - date).num_days() >= i64::from(days))
}

fn item(
    kind: &str,
    key: &str,
    title: String,
    size: Size,
    last_used: Option<DateTime<Utc>>,
    verdict: Verdict,
) -> Item {
    let mut facts = vec![];
    if let Some(date) = last_used {
        facts.push(Fact::new(
            "lastUsed",
            "Last activity",
            FactValue::Date(date),
        ))
    }
    Item {
        id: format!("xcode:{kind}:{key}"),
        module: "xcode".into(),
        kind: kind.into(),
        title,
        subtitle: None,
        path: None,
        size,
        last_used,
        verdict,
        facts,
        actions: vec![],
    }
}

fn offer(i: &mut Item, id: &str, label: &str, bytes: u64) {
    if i.verdict.level != Level::Keep {
        i.actions.push(ActionSpec {
            id: id.into(),
            label: label.into(),
            estimated_free: bytes,
            options: vec![],
        });
    }
}

impl Module for Xcode {
    fn descriptor(&self) -> Descriptor {
        Descriptor {
            id: "xcode",
            name: "Xcode",
            description: "Build data, simulators, archives and caches.",
            tools: &["xcrun"],
        }
    }

    fn availability(&self, ctx: &Context) -> Availability {
        if ctx.home.join("Library/Developer").is_dir() || simulators::available(ctx.sys) {
            Availability::Available
        } else {
            Availability::Unavailable {
                reason: "No developer folders found. Select an Xcode installation to inspect simulators.".into(),
            }
        }
    }

    fn presentation(&self) -> Option<Presentation> {
        Some(Presentation {
            group_by: None,
            sections: [
                "derivedData",
                "device",
                "runtime",
                "archive",
                "deviceSupport",
                "xcodeCache",
                "maintenance",
            ]
            .map(str::to_owned)
            .into(),
            columns: vec!["state".into(), "lastUsed".into()],
        })
    }

    fn discover(&self, ctx: &Context) -> Result<Vec<Item>, ModuleError> {
        let mut items = folders::discover(ctx);
        if simulators::available(ctx.sys) {
            match simulators::discover(ctx.sys, ctx.settings.xcode_simulator_days) {
                Ok(sim) => items.extend(sim),
                Err(e) if items.is_empty() => return Err(e),
                Err(_) => {
                    for i in &mut items {
                        i.facts.push(fact(
                            "simctl",
                            "Simulators",
                            "Unavailable. Check the selected Xcode installation.",
                        ))
                    }
                }
            }
        }
        Ok(items)
    }

    fn standalone(&self, i: &Item) -> bool {
        i.kind == "maintenance"
    }

    fn plan(&self, i: &Item, action: &ActionSpec, _: &[String], _: Mode) -> Vec<Step> {
        if i.actions.first() != Some(action) {
            return vec![];
        }
        if let Some(path) = &i.path {
            return vec![Step::Delete(Target::new(path, NodeKind::Dir))];
        }
        simulators::plan(i).into_iter().collect()
    }

    fn revalidate(&self, i: &Item, sys: &dyn System) -> Result<(), String> {
        let valid = match &i.path {
            Some(path) => folders::unchanged(i, path),
            None => simulators::unchanged(i, sys),
        };
        if valid {
            Ok(())
        } else {
            Err("Xcode data changed or could not be verified. Refresh Xcode and review the plan again.".into())
        }
    }
}
