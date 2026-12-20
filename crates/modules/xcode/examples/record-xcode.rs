//! Save the shape of one device and its runtime. Omit local paths, names and identifiers.
use serde_json::{Value, json};
use std::{fs, path::Path};
use storage_monitor_core::{
    module::{Command, Context},
    system::RealSystem,
};

fn read(args: &[&str]) -> Result<Value, Box<dyn std::error::Error>> {
    let out = Context::read(
        &RealSystem,
        &Command::new("xcrun").args(args.iter().copied()),
    )?;
    if !out.success() {
        return Err("Select an Xcode installation with simctl".into());
    }
    Ok(serde_json::from_slice(&out.stdout)?)
}

fn save(file: &str, args: &[&str], data: Value) -> std::io::Result<()> {
    let fixture =
        json!({"tool":"xcrun","args":args,"stdout":data.to_string(),"status":0,"stderr":""});
    fs::write(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(file),
        format!("{fixture:#}\n"),
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let selected = Context::read(&RealSystem, &Command::new("xcode-select").arg("-p"))?;
    if !selected.success()
        || selected
            .stdout
            .starts_with(b"/Library/Developer/CommandLineTools")
    {
        return Err("Select Xcode first".into());
    }
    let fixture = json!({"tool":"xcode-select","args":["-p"],"stdout":"/Applications/Xcode.app/Contents/Developer\n","status":0,"stderr":""});
    fs::write(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/selected.json"),
        format!("{fixture:#}\n"),
    )?;
    let devices = ["simctl", "list", "devices", "-j"];
    let runtimes = ["simctl", "runtime", "list", "-j"];
    let d = read(&devices)?;
    let r = read(&runtimes)?;
    let (runtime, device) = r
        .as_object()
        .ok_or("Missing runtime map")?
        .values()
        .find_map(|r| {
            let key = r["runtimeIdentifier"].as_str()?;
            Some((r, d["devices"][key].as_array()?.first()?))
        })
        .ok_or("Create a simulator first")?;
    let mut row = json!({"name":"Example simulator","udid":"11111111-1111-4111-8111-111111111111"});
    for key in [
        "dataPathSize",
        "isAvailable",
        "state",
        "lastBootedAt",
        "lastUsedAt",
    ] {
        if let Some(value) = device.get(key) {
            row[key] = value.clone()
        }
    }
    let id = "22222222-2222-4222-8222-222222222222";
    let mut image = json!({"identifier":id});
    for key in [
        "runtimeIdentifier",
        "version",
        "sizeBytes",
        "lastUsedAt",
        "deletable",
        "state",
        "kind",
    ] {
        if let Some(value) = runtime.get(key) {
            image[key] = value.clone()
        }
    }
    let key = runtime["runtimeIdentifier"].as_str().unwrap();
    save("devices.json", &devices, json!({"devices":{(key):[row]}}))?;
    save("runtimes.json", &runtimes, json!({(id):image}))?;
    Ok(())
}
