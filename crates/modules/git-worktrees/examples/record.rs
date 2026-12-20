//! Record only the public PR fields used by the GitHub lookup. Never store stderr.
use std::{fs, path::Path};
use storage_monitor_core::{
    module::{Command, Context},
    system::RealSystem,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = [
        "pr",
        "list",
        "--repo",
        "github.com/vaital3000/storage-monitor",
        "--head",
        "feat/phase-2b-modules",
        "--state",
        "all",
        "--limit",
        "30",
        "--json",
        "number,state,mergedAt,url,headRefOid,isCrossRepository",
    ];
    let command = Command::new("gh").args(args).env("GH_PROMPT_DISABLED", "1");
    let output = Context::read(&RealSystem, &command)?;
    if !output.success() {
        return Err("Cannot record the public PR. Check gh auth status.".into());
    }
    let stdout = String::from_utf8(output.stdout)?;
    let records: Vec<serde_json::Value> = serde_json::from_str(&stdout)?;
    if !records
        .iter()
        .any(|r| r["number"] == 21 && r["state"] == "MERGED")
    {
        return Err("Expected merged PR #21. Keeping the original recording.".into());
    }
    let fixture = serde_json::json!({
        "tool": "gh", "args": args, "stdout": stdout, "stderr": "", "status": 0
    });
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/gh-merged.json");
    fs::write(path, format!("{fixture:#}\n"))?;
    Ok(())
}
