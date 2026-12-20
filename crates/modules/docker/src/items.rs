use crate::{
    engine::{Engine, name},
    report::{Report, bytes, count, date, flag, hex, image_id, text},
};
use chrono::{DateTime, Utc};
use std::{
    collections::{BTreeMap, BTreeSet},
    hash::{DefaultHasher, Hash, Hasher},
};
use storage_monitor_core::{
    module::{ActionSpec, Fact, FactValue as Value, Item, Level, Reason, Size, Verdict},
    settings::Settings,
};

fn label(key: &str, title: &str, value: &str) -> Fact {
    Fact::new(key, title, Value::Text(value.into()))
}
fn number(key: &str, title: &str, n: Option<u64>) -> Fact {
    match n {
        Some(n) => Fact::new(key, title, Value::Count(n)),
        None => label(key, title, "Unknown"),
    }
}
fn verdict(level: Level, code: &str, message: &str) -> Verdict {
    Verdict::new(level, vec![Reason::new(code, message)])
}
fn keep(message: &str) -> Verdict {
    verdict(Level::Keep, "protected", message)
}

fn action(id: &str, title: &str, size: u64) -> ActionSpec {
    ActionSpec {
        id: id.into(),
        label: title.into(),
        estimated_free: size,
        options: vec![],
    }
}
fn old(now: DateTime<Utc>, then: Option<DateTime<Utc>>, days: u16) -> bool {
    then.is_some_and(|then| (now - then).num_days() >= i64::from(days))
}

pub fn fact<'a>(item: &'a Item, key: &str) -> Option<&'a str> {
    item.facts.iter().find_map(|f| match &f.value {
        Value::Text(value) if f.key == key => Some(value.as_str()),
        _ => None,
    })
}

pub struct Inventory<'a> {
    pub engine: &'a Engine,
    pub report: &'a Report,
    pub settings: &'a Settings,
    pub now: DateTime<Utc>,
    pub disk: Option<u64>,
}

impl Inventory<'_> {
    fn item(
        &self,
        kind: &str,
        target: &str,
        title: String,
        size: Option<u64>,
        state: &str,
    ) -> Item {
        let e = self.engine;
        let mut facts = vec![
            label("state", "Status", state),
            label("runtime", "Runtime", e.runtime),
            label("context", "Context", &e.context),
            label("engine", "Engine ID", &e.id),
            label("endpoint", "Local socket", &e.host),
            label("target", "Docker object", target),
        ];
        if let Some(size) = self.disk {
            facts.push(Fact::new("vmDisk", "Host VM disk", Value::Bytes(size)))
        }
        if size.is_none() {
            facts.push(label("sizeNote", "Size", "Unknown"))
        }
        Item {
            id: format!("docker:{}:{}:{kind}:{target}", e.context, e.id),
            module: "docker".into(),
            kind: kind.into(),
            title,
            subtitle: Some(format!("{} · {}", e.runtime, e.context)),
            path: None,
            size: Size::estimated(size.unwrap_or_default()),
            last_used: None,
            verdict: keep("Docker could not verify this object"),
            facts,
            actions: vec![],
        }
    }

    fn images(&self, items: &mut Vec<Item>) {
        let report = self.report;
        // A tag is an alias for an image. Report its unique layers only once.
        let mut by_id = BTreeMap::new();
        for row in &report.images {
            let id = image_id(row);
            if hex(id) {
                by_id.entry(id).or_insert_with(Vec::new).push(row);
            }
        }
        for (id, rows) in by_id {
            let row = rows[0];
            let info = report.image_info.get(id).filter(|v| v.len() == 4);
            let full = info.map_or(id, |v| v[0].trim_start_matches("sha256:"));
            let aliases: BTreeSet<_> = rows
                .iter()
                .filter(|r| !matches!(text(r, "Repository"), "" | "<none>"))
                .map(|r| format!("{}:{}", text(r, "Repository"), text(r, "Tag")))
                .collect();
            let title = aliases
                .first()
                .cloned()
                .unwrap_or_else(|| format!("Untagged {}", &full[..12]));
            let linked = count(row, "Containers");
            let dangling = report
                .dangling
                .as_ref()
                .is_some_and(|ids| ids.contains(full));
            let created = info
                .and_then(|v| date(&v[1]))
                .or_else(|| date(text(row, "CreatedAt")));
            let tagged = info.and_then(|v| date(&v[2]));
            let uses: Vec<_> = report
                .container_info
                .values()
                .filter(|v| v.len() == 5 && v[1].trim_start_matches("sha256:") == full)
                .collect();
            let last = uses
                .iter()
                .filter_map(|v| date(&v[2]))
                .chain(tagged)
                .chain(created)
                .max();
            let used = !uses.is_empty() || linked.is_some_and(|n| n > 0);
            let mut item = self.item(
                "image",
                &format!("sha256:{full}"),
                title,
                bytes(row, "UniqueSize"),
                if used {
                    "In use"
                } else if dangling {
                    "Dangling"
                } else if linked == Some(0) {
                    "Unused"
                } else {
                    "Unknown"
                },
            );
            item.last_used = last;
            item.facts.extend([
                number("containers", "Containers", linked),
                label(
                    "lastSource",
                    "Estimate",
                    "Estimated from tag, creation and container dates",
                ),
                label(
                    "aliases",
                    "Tags",
                    &aliases.into_iter().collect::<Vec<_>>().join(", "),
                ),
            ]);
            for (key, title) in [
                ("Size", "Full size"),
                ("UniqueSize", "Unique"),
                ("SharedSize", "Shared"),
            ] {
                if let Some(size) = bytes(row, key) {
                    item.facts.push(Fact::new(key, title, Value::Bytes(size)))
                }
            }
            if let Some(time) = tagged {
                item.facts
                    .push(Fact::new("lastTag", "Last tagged", Value::Date(time)))
            }
            let verified = info.and_then(|v| v[3].parse::<u64>().ok());
            let days = self.settings.docker_image_days;
            item.verdict = if used {
                keep("A container references this image")
            } else if linked != Some(0)
                || verified.is_none()
                || rows.iter().any(|r| count(r, "Containers") != Some(0))
            {
                keep("Image references could not be verified")
            } else if verified.is_some_and(|n| n > 1) {
                keep("Multiple tags point to this image")
            } else if dangling && verified == Some(0) {
                verdict(Level::Safe, "dangling", "Dangling image with no containers")
            } else if old(self.now, last, days) {
                verdict(
                    Level::Review,
                    "oldImage",
                    &format!("No containers and last estimated use at least {days} days ago"),
                )
            } else {
                keep("Recent image or unknown last use")
            };
            if item.verdict.level != Level::Keep {
                item.actions.push(action(
                    "remove",
                    "Remove image permanently",
                    item.size.bytes,
                ));
            }
            items.push(item);
        }
    }

    fn containers(&self, items: &mut Vec<Item>) {
        for row in &self.report.containers {
            let id = text(row, "ID");
            if !hex(id) {
                continue;
            }
            let info = self.report.container_info.get(id).filter(|v| v.len() == 5);
            let full = info.map_or(id, |v| &v[0]);
            let reported = text(row, "State");
            // If the container changed state between df and inspect, even
            // system prune must wait for another consistent discovery.
            let state = if info.is_some_and(|v| v[3] == reported) {
                reported
            } else {
                "Unknown"
            };
            let mut item = self.item(
                "container",
                full,
                text(row, "Names").into(),
                bytes(row, "Size"),
                state,
            );
            item.facts.push(label("image", "Image", text(row, "Image")));
            let days = self.settings.docker_container_days;
            let finished = info.and_then(|v| date(&v[4]));
            item.last_used = finished;
            if let Some(info) = info {
                item.facts.push(label("created", "Created", &info[2]));
            }
            if state == "exited"
                && info.is_some_and(|v| v[3] == "exited")
                && old(self.now, finished, days)
            {
                item.verdict = verdict(
                    Level::Review,
                    "oldContainer",
                    &format!(
                        "Exited at least {days} days ago. Removing it discards its writable layer."
                    ),
                );
                item.actions.push(action(
                    "remove",
                    "Remove container permanently",
                    item.size.bytes,
                ));
            } else {
                item.verdict = keep(if state == "exited" {
                    "Recently exited or exit time unavailable"
                } else {
                    "Only exited containers can be removed"
                });
            }
            items.push(item);
        }
    }

    fn volumes(&self, items: &mut Vec<Item>) {
        for row in &self.report.volumes {
            let id = text(row, "Name");
            if !name(id) {
                continue;
            }
            let links = count(row, "Links");
            let info = self.report.volume_info.get(id).filter(|v| v.len() == 4);
            let mut item = self.item(
                "volume",
                id,
                id.into(),
                bytes(row, "Size"),
                match links {
                    Some(0) => "Unlinked",
                    Some(_) => "In use",
                    None => "Unknown",
                },
            );
            item.facts.extend([
                number("links", "Links", links),
                label("driver", "Driver", text(row, "Driver")),
            ]);
            if let Some(info) = info {
                item.id.push_str(&format!(":{}", info[1]));
                item.facts.push(label("created", "Created", &info[1]));
            }
            if links == Some(0)
                && text(row, "Driver") == "local"
                && info.is_some_and(|v| v[2] == "local" && v[3] == "0" && date(&v[1]).is_some())
            {
                item.verdict = verdict(
                    Level::Review,
                    "unlinked",
                    "No container links. This volume can contain a database or other persistent data.",
                );
                item.actions.push(action(
                    "remove",
                    "Delete volume and its data permanently",
                    item.size.bytes,
                ));
            } else {
                item.verdict = keep("In use, externally managed or unable to verify the volume");
            }
            items.push(item);
        }
    }

    fn cache(&self, items: &mut Vec<Item>) {
        let mut seen = BTreeSet::new();
        for row in &self.report.cache {
            let id = text(row, "ID");
            if id.is_empty() || !seen.insert(id) {
                continue;
            }
            let in_use = flag(row, "InUse");
            let shared = flag(row, "Shared");
            let size = bytes(row, "Size");
            let title = format!(
                "{} · {}",
                text(row, "CacheType"),
                id.chars().take(12).collect::<String>()
            );
            let mut item = self.item(
                "cache",
                id,
                title,
                if shared == Some(false) { size } else { Some(0) },
                match in_use {
                    Some(false) => "Unused",
                    Some(true) => "In use",
                    None => "Unknown",
                },
            );
            item.last_used = date(text(row, "LastUsedAt"));
            item.facts
                .push(number("usage", "Uses", count(row, "UsageCount")));
            if let Some(shared) = shared {
                item.facts
                    .push(Fact::new("shared", "Shared", Value::Flag(shared)))
            }
            if let Some(size) = size {
                item.facts
                    .push(Fact::new("layer", "Layer size", Value::Bytes(size)))
            }
            item.verdict = if in_use == Some(false) {
                verdict(
                    Level::Safe,
                    "unusedCache",
                    "Rebuildable cache. Use Prune build cache to remove unused entries together.",
                )
            } else {
                keep("Cache is in use or its status is unknown")
            };
            items.push(item);
        }
    }

    fn maintenance(&self, items: &mut Vec<Item>) {
        let report = self.report;
        // Pin a bulk request to the observed set. Do not silently enlarge it
        // after a refresh, including when a CLI plan is read on a later day.
        let add =
            |id: &str, title: &str, description: &str, mut scope: Vec<String>, estimate: u64| {
                scope.sort();
                let mut revision = DefaultHasher::new();
                scope.hash(&mut revision);
                let mut item = self.item("maintenance", id, title.into(), Some(0), "Permanent");
                item.id.push_str(&format!(":{:016x}", revision.finish()));
                item.verdict = verdict(Level::Review, "prune", description);
                item.facts
                    .push(number("affected", "Candidates", Some(scope.len() as u64)));
                item.actions.push(action(id, description, estimate));
                item
            };
        let cache: Vec<_> = items
            .iter()
            .filter(|i| i.kind == "cache" && i.verdict.level == Level::Safe)
            .collect();
        let cache_scope: Vec<_> = cache.iter().map(|i| i.id.clone()).collect();
        let cache_bytes = cache
            .iter()
            .fold(0u64, |sum, i| sum.saturating_add(i.size.bytes));
        let mut plans = vec![];
        let complete_cache = report.cache.len()
            == items.iter().filter(|i| i.kind == "cache").count()
            && report.cache.iter().all(|row| flag(row, "InUse").is_some());
        if complete_cache && !cache_scope.is_empty() {
            plans.push(add(
                "builderPrune",
                "Prune build cache",
                "Remove all unused build cache permanently",
                cache_scope.clone(),
                cache_bytes,
            ));
        }
        if let Some(dangling) = &report.dangling {
            let images: Vec<_> = items
                .iter()
                .filter(|i| i.verdict.reasons.iter().any(|r| r.code == "dangling"))
                .collect();
            let image_scope: Vec<_> = images.iter().map(|i| i.id.clone()).collect();
            let safe_images = dangling.len() == image_scope.len();
            let image_bytes = images
                .iter()
                .fold(0u64, |sum, i| sum.saturating_add(i.size.bytes));
            if safe_images && !image_scope.is_empty() {
                plans.push(add(
                    "imagePrune",
                    "Prune dangling images",
                    "Remove all dangling images permanently",
                    image_scope.clone(),
                    image_bytes,
                ));
            }
            let containers: Vec<_> = items.iter().filter(|i| i.kind == "container").collect();
            // The broad command also deletes stopped containers. Respect their
            // age threshold and exclude unknown/transitional states.
            let eligible = containers.len() == report.containers.len()
                && containers.iter().all(|i| {
                    fact(i, "state") == Some("running") || i.verdict.level == Level::Review
                });
            if let Some(networks) = &report.networks
                && safe_images
                && complete_cache
                && eligible
            {
                let mut scope = cache_scope;
                scope.extend(image_scope);
                scope.extend(networks.iter().map(|n| format!("network:{n}")));
                scope.extend(
                    containers
                        .iter()
                        .filter(|i| i.verdict.level == Level::Review)
                        .map(|i| i.id.clone()),
                );
                if !scope.is_empty() {
                    let estimate = containers
                        .iter()
                        .filter(|i| i.verdict.level == Level::Review)
                        .fold(cache_bytes.saturating_add(image_bytes), |sum, i| {
                            sum.saturating_add(i.size.bytes)
                        });
                    plans.push(add(
                        "systemPrune",
                        "Prune Docker system",
                        "Permanently remove stopped containers, unused networks, dangling images and unused build cache. Volumes stay.",
                        scope,
                        estimate,
                    ));
                }
            }
        }
        items.extend(plans);
    }

    pub fn items(&self) -> Vec<Item> {
        let mut items = Vec::new();
        self.images(&mut items);
        self.containers(&mut items);
        self.volumes(&mut items);
        self.cache(&mut items);
        self.maintenance(&mut items);
        for item in &mut items {
            if item.kind != "cache" {
                item.facts.push(number(
                    "imageDays",
                    "Image age (days)",
                    Some(u64::from(self.settings.docker_image_days)),
                ));
                item.facts.push(number(
                    "containerDays",
                    "Exit age (days)",
                    Some(u64::from(self.settings.docker_container_days)),
                ));
            }
            if let Some(used) = item.last_used {
                item.facts
                    .push(Fact::new("lastUsed", "Last use", Value::Date(used)));
            }
        }
        items
    }
}
