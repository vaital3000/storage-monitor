//! The CLI renders numbers, booleans and local dates as strings in verbose JSON.
use crate::engine::{Engine, name};
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use storage_monitor_core::{module::ModuleError, system::System};

pub fn text<'a>(row: &'a Value, key: &str) -> &'a str {
    row[key].as_str().unwrap_or_default()
}
pub fn count(row: &Value, key: &str) -> Option<u64> {
    row[key].as_u64().or_else(|| text(row, key).parse().ok())
}
pub fn flag(row: &Value, key: &str) -> Option<bool> {
    row[key].as_bool().or_else(|| text(row, key).parse().ok())
}
pub fn bytes(row: &Value, key: &str) -> Option<u64> {
    if let Some(n) = row[key].as_u64() {
        return Some(n);
    }
    let s = text(row, key).trim();
    let (n, unit) = s.split_at(s.find(|c: char| c.is_ascii_alphabetic())?);
    let factor: u64 = match unit.to_ascii_lowercase().as_str() {
        "b" => 1,
        "kb" => 1000,
        "mb" => 1_000_000,
        "gb" => 1_000_000_000,
        "tb" => 1_000_000_000_000,
        "pb" => 1_000_000_000_000_000,
        "kib" => 1 << 10,
        "mib" => 1 << 20,
        "gib" => 1 << 30,
        "tib" => 1 << 40,
        _ => return None,
    };
    let value = n.trim().parse::<f64>().ok()? * factor as f64;
    (value.is_finite() && value >= 0.0 && value < u64::MAX as f64).then(|| value.round() as u64)
}
pub fn date(s: &str) -> Option<DateTime<Utc>> {
    if s.starts_with("0001-") {
        return None;
    }
    let parts: Vec<_> = s.split_whitespace().take(3).collect();
    DateTime::parse_from_rfc3339(s)
        .or_else(|_| DateTime::parse_from_str(&parts.join(" "), "%Y-%m-%d %H:%M:%S%.f %z"))
        .ok()
        .map(|t| t.to_utc())
}
fn rows(report: &Value, key: &str) -> Result<Vec<Value>, ModuleError> {
    match report.get(key) {
        Some(Value::Array(rows)) if rows.iter().all(Value::is_object) => Ok(rows.clone()),
        Some(Value::Null) => Ok(vec![]),
        _ => Err(ModuleError::Other(format!(
            "Docker did not return a valid {key} list."
        ))),
    }
}

pub fn hex(s: &str) -> bool {
    (12..=64).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_hexdigit())
}

pub fn image_id(row: &Value) -> &str {
    text(row, "ID").trim_start_matches("sha256:")
}

/// Only request the few fields we need. In particular do not deserialize container
/// environments, command lines or mount locations.
fn inspect(
    engine: &Engine,
    sys: &dyn System,
    kind: &str,
    format: &str,
    ids: Vec<&str>,
) -> BTreeMap<String, Vec<String>> {
    let mut result = BTreeMap::new();
    for chunk in ids.chunks(64) {
        let mut args = vec![kind, "inspect", "--format", format];
        args.extend_from_slice(chunk);
        let Ok(raw) = engine.run(sys, &args) else {
            continue;
        };
        for line in raw.lines() {
            let Some((id, _)) = line.split_once('|') else {
                continue;
            };
            let id = id.trim_start_matches("sha256:");
            let Some(&key) = chunk.iter().find(|k| {
                let k = k.trim_start_matches("sha256:");
                if kind == "volume" {
                    id == k
                } else {
                    id.len() == 64 && hex(id) && id.starts_with(k)
                }
            }) else {
                continue;
            };
            result.insert(
                key.trim_start_matches("sha256:").to_owned(),
                line.split('|').map(String::from).collect(),
            );
        }
    }
    result
}
fn dangling(engine: &Engine, sys: &dyn System, kind: &str) -> Option<BTreeSet<String>> {
    let output = engine
        .run(
            sys,
            &[
                kind,
                "ls",
                "--filter",
                "dangling=true",
                "--quiet",
                "--no-trunc",
            ],
        )
        .ok()?;
    output
        .lines()
        .map(|line| {
            let id = line.trim_start_matches("sha256:");
            (hex(id) && id.len() == 64).then(|| id.to_owned())
        })
        .collect()
}

pub struct Report {
    pub images: Vec<Value>,
    pub containers: Vec<Value>,
    pub volumes: Vec<Value>,
    pub cache: Vec<Value>,
    pub image_info: BTreeMap<String, Vec<String>>,
    pub container_info: BTreeMap<String, Vec<String>>,
    pub volume_info: BTreeMap<String, Vec<String>>,
    pub dangling: Option<BTreeSet<String>>,
    pub networks: Option<BTreeSet<String>>,
}

impl Report {
    pub fn load(engine: &Engine, sys: &dyn System) -> Result<Self, ModuleError> {
        let raw = engine.run(sys, &["system", "df", "-v", "--format", "json"])?;
        let report: Value = serde_json::from_str(&raw)
            .map_err(|_| ModuleError::Other("Docker returned invalid disk usage JSON.".into()))?;
        let images = rows(&report, "Images")?;
        let containers = rows(&report, "Containers")?;
        let volumes = rows(&report, "Volumes")?;
        let cache = rows(&report, "BuildCache")?;
        let container_info = inspect(
            engine,
            sys,
            "container",
            "{{.Id}}|{{.Image}}|{{.Created}}|{{.State.Status}}|{{.State.FinishedAt}}",
            containers
                .iter()
                .map(|v| text(v, "ID"))
                .filter(|id| hex(id))
                .collect(),
        );
        let image_info = inspect(
            engine,
            sys,
            "image",
            "{{.Id}}|{{.Created}}|{{.Metadata.LastTagTime}}|{{len .RepoTags}}",
            images
                .iter()
                .filter(|v| hex(image_id(v)))
                .map(|v| text(v, "ID"))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
        );
        let volume_info = inspect(
            engine,
            sys,
            "volume",
            "{{.Name}}|{{.CreatedAt}}|{{.Driver}}|{{len .Options}}",
            volumes
                .iter()
                .map(|v| text(v, "Name"))
                .filter(|id| name(id))
                .collect(),
        );
        Ok(Self {
            images,
            containers,
            volumes,
            cache,
            image_info,
            container_info,
            volume_info,
            dangling: dangling(engine, sys, "image"),
            networks: dangling(engine, sys, "network"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn size_and_time_parsing_never_turn_unknown_values_into_zero() {
        for (size, expected) in [
            ("1.595GB", Some(1_595_000_000)),
            ("2 MiB", Some(2_097_152)),
            ("0B", Some(0)),
            ("-1B", None),
            ("N/A", None),
        ] {
            assert_eq!(bytes(&json!({"Size":size}), "Size"), expected);
        }
        assert_eq!(
            date("2025-01-03 04:00:00 +0300 MSK"),
            date("2025-01-03T01:00:00Z")
        );
        assert!(date("0001-01-01T00:00:00Z").is_none());
    }
}
