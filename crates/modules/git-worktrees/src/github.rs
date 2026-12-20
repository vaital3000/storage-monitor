//! Optional GitHub enrichment. Only an authenticated gh talking to github.com
//! receives repository and branch names. Never forward a remote URL or token.
use chrono::{DateTime, Utc};
use serde::Deserialize;
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};
use storage_monitor_core::module::{Command, Context};

pub(crate) fn github_repo(remote: &str) -> Option<String> {
    let repo = [
        "https://github.com/",
        "git@github.com:",
        "ssh://git@github.com/",
    ]
    .iter()
    .find_map(|prefix| remote.strip_prefix(prefix))?;
    let repo = repo.strip_suffix(".git").unwrap_or(repo);
    let (owner, name) = repo.split_once('/')?;
    if [owner, name].iter().any(|v| {
        matches!(*v, "" | "." | "..")
            || !v
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
    }) {
        return None;
    }
    Some(repo.to_string())
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Pull {
    pub number: u64,
    pub state: String,
    pub merged_at: Option<DateTime<Utc>>,
    pub head_ref_oid: String,
    is_cross_repository: bool,
    pub url: String,
}

impl Pull {
    pub fn covers(&self, head: &str) -> bool {
        self.state == "MERGED" && self.head_ref_oid == head
    }
}

#[derive(Default)]
pub(crate) struct Lookup(Mutex<Cache>);

#[derive(Default)]
struct Cache {
    last: Option<Instant>,
    entries: HashMap<(String, String), (Instant, Vec<Pull>)>,
}

const TTL: Duration = Duration::from_secs(300);
const INTERVAL: Duration = Duration::from_millis(250);

pub(crate) fn authenticated(ctx: &Context) -> bool {
    ctx.settings.github_pr_lookup
        && ctx.sys.locate("gh").is_some()
        && ctx
            .run_ok(
                &Command::new("gh")
                    .args(["auth", "status", "--hostname", "github.com"])
                    .env("GH_PROMPT_DISABLED", "1"),
            )
            .is_ok()
}

impl Lookup {
    pub fn get(&self, ctx: &Context, repo: &str, branch: &str, head: &str) -> Option<Pull> {
        let key = (repo.to_owned(), branch.to_owned());
        let mut cache = self.0.lock().ok()?;
        cache.entries.retain(|_, (when, _)| when.elapsed() < TTL);
        if !cache.entries.contains_key(&key) {
            if let Some(last) = cache.last {
                std::thread::sleep(INTERVAL.saturating_sub(last.elapsed()));
            }
            cache.last = Some(Instant::now());
            let command = Command::new("gh")
                .args([
                    "pr",
                    "list",
                    "--repo",
                    &format!("github.com/{repo}"),
                    "--head",
                    branch,
                    "--state",
                    "all",
                    "--limit",
                    "30",
                    "--json",
                    "number,state,mergedAt,url,headRefOid,isCrossRepository",
                ])
                .env("GH_PROMPT_DISABLED", "1");
            let out = ctx.run_ok(&command).ok()?;
            let prs: Vec<Pull> = serde_json::from_slice(&out.stdout).ok()?;
            cache.entries.insert(key.clone(), (Instant::now(), prs));
        }
        let (_, prs) = cache.entries.get(&key)?;
        prs.iter()
            .filter(|pr| {
                !pr.is_cross_repository
                    && pr.url == format!("https://github.com/{repo}/pull/{}", pr.number)
            })
            .max_by_key(|pr| (pr.state == "OPEN", pr.covers(head), pr.number))
            .cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use storage_monitor_core::{settings::Settings, system::TestSystem};

    #[test]
    fn only_known_github_remotes_are_queried() {
        for url in [
            "https://github.com/a/r.git",
            "git@github.com:a/r.git",
            "ssh://git@github.com/a/r",
        ] {
            assert_eq!(github_repo(url).as_deref(), Some("a/r"));
        }
        for url in [
            "https://github.com.evil/a/r",
            "https://secret@github.com/a/r",
            "git@github.com:a/b/c",
            "https://github.com/a/..",
            "/tmp/local",
        ] {
            assert!(github_repo(url).is_none());
        }
    }

    #[test]
    fn recorded_merged_pr_is_cached_but_does_not_cover_a_new_commit() {
        let sys = TestSystem::new();
        let ctx = Context {
            sys: &sys,
            settings: &Settings::default(),
            home: sys.root(),
            data_dir: sys.root(),
        };
        assert!(!authenticated(&ctx));
        sys.install("gh");
        sys.replay(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/gh-merged.json"));
        let cache = Lookup::default();
        for head in ["7a4e9d4d00edfec4b6b80aa6fcb7c80b4b8ac973", "changed"] {
            let pr = cache
                .get(
                    &ctx,
                    "vaital3000/storage-monitor",
                    "feat/phase-2b-modules",
                    head,
                )
                .unwrap();
            assert_eq!(pr.number, 21);
            assert_eq!(pr.covers(head), head != "changed");
        }
        assert_eq!(sys.ran().len(), 1);
    }
}
