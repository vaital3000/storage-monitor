//! Keep only numeric fields, flags and timestamps from up to three real cache records.
use serde_json::{Value, json};
use std::{fs, path::Path};
use storage_monitor_core::system::RealSystem;
use storage_monitor_module_docker::engine::Engine;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let engine = Engine::active(&RealSystem)?;
    let args = ["system", "df", "-v", "--format", "json"];
    let data: Value = serde_json::from_str(&engine.run(&RealSystem, &args)?)?;
    let mut records = Vec::new();
    for row in data["BuildCache"]
        .as_array()
        .ok_or("No build cache")?
        .iter()
        .take(3)
    {
        let mut clean = json!({"ID":format!("cache{}",records.len()+1)});
        for key in [
            "Size",
            "Shared",
            "InUse",
            "UsageCount",
            "LastUsedAt",
            "CreatedAt",
        ] {
            clean[key] = row[key].clone();
        }
        records.push(clean);
    }
    if records.is_empty() {
        return Err("No build cache to record".into());
    }
    let report = json!({"Images":[],"Containers":[],"Volumes":[],"BuildCache":records});
    let fixture = json!({"tool":"docker","args":["--host","unix:///var/run/docker.sock","system","df","-v","--format","json"],"stdout":report.to_string(),"status":0,"stderr":""});
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/docker-df.json");
    fs::write(path, format!("{fixture:#}\n"))?;
    Ok(())
}
