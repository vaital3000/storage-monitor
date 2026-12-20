//! Linked Git checkouts. Discovery only reads. Cleanup is planned here and executed by core.
mod actions;
mod discover;
mod git;
mod github;
mod verdict;

use std::path::PathBuf;
use storage_monitor_core::{
    action::Mode,
    module::{
        ActionSpec, Availability, Command, Context, Descriptor, Item, Module, ModuleError,
        Presentation, Step,
    },
    system::System,
};

pub const ID: &str = "git-worktrees";

#[derive(Default)]
pub struct GitWorktrees {
    lookup: github::Lookup,
}

impl Module for GitWorktrees {
    fn descriptor(&self) -> Descriptor {
        Descriptor {
            id: ID,
            name: "Git Worktrees",
            description: "Linked checkouts, their local changes and pull requests.",
            tools: &["git"],
        }
    }

    fn presentation(&self) -> Option<Presentation> {
        Some(Presentation {
            group_by: Some("repository".into()),
            columns: vec!["pr".into(), "commitDate".into()],
            sections: vec!["worktree".into(), "prunable".into(), "orphaned".into()],
        })
    }

    fn availability(&self, ctx: &Context) -> Availability {
        let Some(git) = ctx.sys.locate("git") else {
            return Availability::Unavailable {
                reason: "Git is not installed.".into(),
            };
        };
        if cfg!(target_os = "macos")
            && git == std::path::Path::new("/usr/bin/git")
            && ctx.run_ok(&Command::new("xcode-select").arg("-p")).is_err()
        {
            return Availability::Unavailable {
                reason: "Install the Xcode Command Line Tools to use Git.".into(),
            };
        }
        Availability::Available
    }

    fn discover(&self, ctx: &Context) -> Result<Vec<Item>, ModuleError> {
        discover::discover(self, ctx)
    }
    fn metadata_path(&self, item: &Item) -> Option<PathBuf> {
        actions::metadata(item)
    }
    fn plan(&self, item: &Item, _: &ActionSpec, options: &[String], mode: Mode) -> Vec<Step> {
        actions::plan(item, options, mode)
    }
    fn revalidate(&self, item: &Item, sys: &dyn System) -> Result<(), String> {
        if actions::validate(item, sys) {
            Ok(())
        } else {
            Err("Worktree changed or could not be verified. Refresh Git Worktrees and review it again.".into())
        }
    }
}
