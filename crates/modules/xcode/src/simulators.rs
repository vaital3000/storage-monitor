use super::{fact, item, offer, old, verdict};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use storage_monitor_core::{
    module::{Command, Context, Effect, Fact, FactValue, Item, Level, ModuleError, Size, Step},
    system::System,
};

const PREFIX: &str = "com.apple.CoreSimulator.SimRuntime.";
#[derive(Deserialize)]
struct Devices {
    devices: BTreeMap<String, Vec<Device>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Device {
    udid: String,
    name: String,
    state: String,
    is_available: Option<bool>,
    data_path_size: Option<u64>,
    last_booted_at: Option<DateTime<Utc>>,
    last_used_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Runtime {
    identifier: String,
    runtime_identifier: String,
    size_bytes: Option<u64>,
    state: Option<String>,
    deletable: Option<bool>,
    last_used_at: Option<DateTime<Utc>>,
}

/// The system xcrun shim can open an installation dialog on first use.
pub(super) fn available(sys: &dyn System) -> bool {
    sys.locate("xcrun").is_some()
        && Context::read(sys, &Command::new("xcode-select").arg("-p")).is_ok_and(|out| {
            out.success()
                && !out.stdout.is_empty()
                && !out
                    .stdout
                    .starts_with(b"/Library/Developer/CommandLineTools")
        })
}

fn invalid() -> ModuleError {
    ModuleError::Other(
        "Could not verify simulator inventory. Check the selected Xcode installation and refresh."
            .into(),
    )
}

fn read<T: serde::de::DeserializeOwned>(
    sys: &dyn System,
    args: [&str; 3],
) -> Result<T, ModuleError> {
    let output = Context::read(sys, &Command::new("xcrun").arg("simctl").args(args))?;
    if !output.success() {
        return Err(invalid());
    }
    serde_json::from_slice(&output.stdout).map_err(|_| invalid())
}
// simctl also accepts aliases and broad selectors. Never pass arbitrary strings.
fn uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}

fn platform(key: &str) -> Result<String, ModuleError> {
    let key = key
        .strip_prefix(PREFIX)
        .filter(|s| !s.is_empty())
        .ok_or_else(invalid)?;
    Ok(key.split_once('-').map_or_else(
        || key.to_owned(),
        |(os, version)| format!("{os} {}", version.replace('-', ".")),
    ))
}

fn size(bytes: Option<u64>) -> Size {
    bytes.map_or(Size::estimated(0), Size::exact)
}

fn status(i: &mut Item, state: &str) {
    i.facts.push(fact("state", "Status", state));
    if i.size.estimated {
        i.facts.push(fact("sizeNote", "Size", "Unknown"))
    }
}

pub(super) fn discover(sys: &dyn System, days: u16) -> Result<Vec<Item>, ModuleError> {
    let devices: Devices = read(sys, ["list", "devices", "-j"])?;
    let now = sys.now();
    let mut items = vec![];
    let mut ids = BTreeSet::new();
    let mut unavailable = vec![];
    let mut bytes = 0u64;
    let mut complete = true;
    for (key, group) in &devices.devices {
        let os = platform(key)?;
        for d in group {
            if !uuid(&d.udid) || !ids.insert(d.udid.to_ascii_uppercase()) {
                return Err(invalid());
            }
            let last = d.last_booted_at.max(d.last_used_at);
            let decision = if d.state != "Shutdown" {
                verdict(
                    Level::Keep,
                    "active",
                    "Only shut down simulators can be deleted.",
                )
            } else if d.is_available == Some(false) {
                unavailable.push(d.udid.clone());
                bytes = bytes.saturating_add(d.data_path_size.unwrap_or_default());
                verdict(
                    Level::Safe,
                    "unavailable",
                    "Simulator unavailable. Deleting it permanently removes its apps and data.",
                )
            } else if d.is_available == Some(true) && old(now, last, days) {
                verdict(
                    Level::Review,
                    "idle",
                    format!(
                        "Inactive for at least {days} days. Deleting this simulator permanently removes its apps and data."
                    ),
                )
            } else {
                verdict(Level::Keep, "recent", "Recently used or activity unknown.")
            };
            complete &= d.is_available == Some(true)
                || (d.is_available == Some(false) && d.state == "Shutdown");
            let mut i = item(
                "device",
                &d.udid,
                d.name.clone(),
                size(d.data_path_size),
                last,
                decision,
            );
            i.subtitle = Some(os.clone());
            i.facts.push(fact("udid", "Device ID", &d.udid));
            i.facts.push(fact("platform", "Runtime", &os));
            status(
                &mut i,
                if d.is_available == Some(false) && d.state == "Shutdown" {
                    "Unavailable"
                } else {
                    &d.state
                },
            );
            offer(
                &mut i,
                "delete",
                "Permanently delete simulator and its data",
                d.data_path_size.unwrap_or_default(),
            );
            items.push(i);
        }
    }
    if complete && !unavailable.is_empty() {
        unavailable.sort();
        let count = unavailable.len();
        let mut i = item(
            "maintenance",
            &unavailable.join(","),
            "Delete unavailable simulators".into(),
            Size::exact(0),
            None,
            verdict(
                Level::Review,
                "bulk",
                "Applies to all unavailable simulators, including hidden rows.",
            ),
        );
        i.facts.push(Fact::new(
            "affected",
            "Devices",
            FactValue::Count(count as u64),
        ));
        offer(
            &mut i,
            "deleteUnavailable",
            &format!("Permanently delete all {count} unavailable simulators and their data"),
            bytes,
        );
        items.push(i)
    }
    // Without the device map, there is no evidence that a runtime is unused.
    let runtimes = read::<BTreeMap<String, Runtime>>(sys, ["runtime", "list", "-j"]);
    match runtimes {
        Ok(images) => {
            for (id, image) in images {
                if !uuid(&id) || image.identifier != id {
                    return Err(invalid());
                }
                let key = &image.runtime_identifier;
                let count = devices.devices.get(key).map_or(0, Vec::len);
                let state = image.state.as_deref().unwrap_or("Unknown");
                let decision = if count > 0 {
                    verdict(
                        Level::Keep,
                        "devices",
                        "Simulator devices depend on this runtime.",
                    )
                } else if image.deletable != Some(true) || state != "Ready" {
                    verdict(
                        Level::Keep,
                        "protected",
                        "The runtime is protected or not ready.",
                    )
                } else if old(now, image.last_used_at, days) {
                    verdict(
                        Level::Review,
                        "unused",
                        format!(
                            "No devices and unused for at least {days} days. Reinstall this runtime to use it again."
                        ),
                    )
                } else {
                    verdict(Level::Keep, "recent", "Recently used or activity unknown.")
                };
                let mut i = item(
                    "runtime",
                    &id,
                    platform(key)?,
                    size(image.size_bytes),
                    image.last_used_at,
                    decision,
                );
                i.subtitle = Some("Simulator runtime".into());
                status(&mut i, state);
                i.facts.push(fact("image", "Runtime ID", &id));
                i.facts.push(Fact::new(
                    "devices",
                    "Devices",
                    FactValue::Count(count as u64),
                ));
                offer(
                    &mut i,
                    "delete",
                    "Permanently delete simulator runtime",
                    image.size_bytes.unwrap_or_default(),
                );
                items.push(i)
            }
        }
        Err(e) if items.is_empty() => return Err(e),
        Err(_) => {
            for i in &mut items {
                i.facts
                    .push(fact("runtimeStatus", "Runtime list", "Unavailable"))
            }
        }
    }
    for i in &mut items {
        i.facts.push(Fact::new(
            "days",
            "Inactivity threshold (days)",
            FactValue::Count(days.into()),
        ))
    }
    Ok(items)
}

pub(super) fn unchanged(i: &Item, sys: &dyn System) -> bool {
    let Some(days) = i.facts.iter().find_map(|f| match f.value {
        FactValue::Count(n) if f.key == "days" => u16::try_from(n).ok(),
        _ => None,
    }) else {
        return false;
    };
    available(sys) && discover(sys, days).is_ok_and(|items| items.contains(i))
}

pub(super) fn plan(i: &Item) -> Option<Step> {
    let id = i.id.strip_prefix(&format!("xcode:{}:", i.kind))?;
    let cmd = Command::new("xcrun").arg("simctl");
    let command = match i.kind.as_str() {
        "device" if uuid(id) => cmd.args(["delete", id]),
        "runtime" if uuid(id) => cmd.args(["runtime", "delete", id]),
        "maintenance" if id.split(',').all(uuid) => cmd.args(["delete", "unavailable"]),
        _ => return None,
    };
    Some(Step::Run {
        command,
        effect: Effect::Destroys,
    })
}
