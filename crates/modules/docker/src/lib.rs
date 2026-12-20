//! Local Docker inventory, independent of the desktop and of any Docker SDK.
pub mod engine;
mod items;
mod report;

use engine::{Engine, command};
use items::{Inventory, fact};
use report::Report;
use storage_monitor_core::{
    action::Mode,
    module::{
        ActionSpec, Availability, Context, Descriptor, Effect, FactValue, Item, Module,
        ModuleError, Presentation, Step,
    },
    settings::Settings,
    system::System,
};

pub struct Docker;

impl Module for Docker {
    fn descriptor(&self) -> Descriptor {
        Descriptor {
            id: "docker",
            name: "Docker",
            description: "Local images, containers, volumes and build cache.",
            tools: &["docker"],
        }
    }
    fn availability(&self, ctx: &Context) -> Availability {
        match Engine::active(ctx.sys) {
            Ok(_) => Availability::Available,
            Err(error) => Availability::Unavailable {
                reason: error.to_string(),
            },
        }
    }
    fn presentation(&self) -> Option<Presentation> {
        Some(Presentation {
            group_by: None,
            sections: ["image", "container", "volume", "cache", "maintenance"]
                .map(str::to_owned)
                .into(),
            columns: vec!["state".into(), "lastUsed".into()],
        })
    }
    fn discover(&self, ctx: &Context) -> Result<Vec<Item>, ModuleError> {
        let engine = Engine::active(ctx.sys)?;
        let report = Report::load(&engine, ctx.sys)?;
        Ok(Inventory {
            engine: &engine,
            report: &report,
            settings: ctx.settings,
            now: ctx.sys.now(),
            disk: engine.disk(ctx.home),
        }
        .items())
    }
    fn standalone(&self, item: &Item) -> bool {
        item.kind == "maintenance"
    }
    fn plan(&self, item: &Item, action: &ActionSpec, _: &[String], _: Mode) -> Vec<Step> {
        let (Some(host), Some(target)) = (fact(item, "endpoint"), fact(item, "target")) else {
            return vec![];
        };
        let cmd = command(host);
        let cmd = match (item.kind.as_str(), action.id.as_str()) {
            ("image", "remove") => cmd.args(["image", "rm", target]),
            ("container", "remove") => cmd.args(["container", "rm", target]),
            ("volume", "remove") => cmd.args(["volume", "rm", target]),
            ("maintenance", "imagePrune") => cmd.args(["image", "prune", "--force"]),
            ("maintenance", "builderPrune") => cmd.args(["builder", "prune", "--all", "--force"]),
            ("maintenance", "systemPrune") => cmd.args(["system", "prune", "--force"]),
            _ => return vec![],
        };
        vec![Step::Run {
            command: cmd,
            effect: Effect::Destroys,
        }]
    }
    fn revalidate(&self, item: &Item, sys: &dyn System) -> Result<(), String> {
        let engine = Engine::active(sys).map_err(|e| e.to_string())?;
        if fact(item, "endpoint") != Some(&engine.host)
            || fact(item, "context") != Some(&engine.context)
            || fact(item, "engine") != Some(&engine.id)
        {
            return Err(
                "The active Docker engine changed. Refresh Docker and review the plan again."
                    .into(),
            );
        }
        let days = |key: &str| {
            item.facts
                .iter()
                .find_map(|f| match f.value {
                    FactValue::Count(n) if f.key == key => u16::try_from(n).ok(),
                    _ => None,
                })
                .ok_or("Missing Docker age threshold")
        };
        let settings = Settings {
            docker_image_days: days("imageDays")?,
            docker_container_days: days("containerDays")?,
            ..Default::default()
        };
        let report = Report::load(&engine, sys).map_err(|e| e.to_string())?;
        let current = Inventory {
            engine: &engine,
            report: &report,
            settings: &settings,
            now: sys.now(),
            disk: None,
        }
        .items();
        if current.iter().any(|i| {
            i.id == item.id
                && i.actions == item.actions
                && !i.actions.is_empty()
                && i.size == item.size
                && i.last_used == item.last_used
                && i.verdict == item.verdict
                && i.title == item.title
                && fact(i, "aliases") == fact(item, "aliases")
        }) {
            Ok(())
        } else {
            Err("Docker objects changed. Refresh Docker and review the plan again.".into())
        }
    }
}
