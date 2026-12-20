//! Resolve the active context once, then pin every invocation to its local socket.
use std::{os::unix::fs::MetadataExt, path::Path};
use storage_monitor_core::{
    module::{Command, Context, ModuleError},
    system::System,
};

pub struct Engine {
    pub context: String,
    pub host: String,
    pub id: String,
    pub runtime: &'static str,
}

pub fn command(host: &str) -> Command {
    Command::new("docker")
        .args(["--host", host])
        .env("DOCKER_CONTEXT", "")
        .env("DOCKER_HOST", "")
        .env("BUILDX_BUILDER", "")
}

pub fn read(sys: &dyn System, cmd: &Command) -> Result<String, ModuleError> {
    let output = Context::read(sys, cmd)?;
    if !output.success() {
        return Err(ModuleError::Other(
            "Docker did not respond. Check the active context and start its local engine.".into(),
        ));
    }
    String::from_utf8(output.stdout)
        .map_err(|_| ModuleError::Other("Invalid Docker output.".into()))
}

pub fn name(s: &str) -> bool {
    s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
}

impl Engine {
    pub fn active(sys: &dyn System) -> Result<Self, ModuleError> {
        let context = read(sys, &Command::new("docker").args(["context", "show"]))?
            .trim()
            .to_owned();
        if !name(&context) {
            return Err(ModuleError::Other("Invalid Docker context name.".into()));
        }
        let host = read(
            sys,
            &Command::new("docker").args([
                "context",
                "inspect",
                &context,
                "--format",
                "{{.Endpoints.docker.Host}}",
            ]),
        )?
        .trim()
        .to_owned();
        if !host.starts_with("unix:///") || host.chars().any(char::is_control) {
            return Err(ModuleError::Other(
                "Choose a local Docker context with a Unix socket. Remote engines are excluded."
                    .into(),
            ));
        }
        let info = read(
            sys,
            &command(&host).args(["info", "--format", "{{.ID}}|{{.OperatingSystem}}"]),
        )?;
        let (id, os) = info
            .trim()
            .split_once('|')
            .filter(|(id, _)| name(id))
            .ok_or_else(|| ModuleError::Other("Docker did not identify this engine.".into()))?;
        let runtime = if os.contains("OrbStack") || context == "orbstack" {
            "OrbStack"
        } else if os.contains("Docker Desktop") || context == "desktop-linux" {
            "Docker Desktop"
        } else if context == "colima" || context.starts_with("colima-") || os.contains("Colima") {
            "Colima"
        } else {
            "Docker Engine"
        };
        Ok(Self {
            context,
            host,
            id: id.to_owned(),
            runtime,
        })
    }

    pub fn disk(&self, home: &Path) -> Option<u64> {
        let relative = match self.runtime {
            "OrbStack" => "Library/Group Containers/HUAQ24HBR6.dev.orbstack/data/data.img",
            "Docker Desktop" => "Library/Containers/com.docker.docker/Data/vms/0/data/Docker.raw",
            "Colima" if self.context == "colima" => ".colima/_lima/colima/diffdisk",
            _ => return None,
        };
        let meta = std::fs::symlink_metadata(home.join(relative)).ok()?;
        meta.is_file().then(|| meta.blocks().saturating_mul(512))
    }

    pub fn run(&self, sys: &dyn System, args: &[&str]) -> Result<String, ModuleError> {
        read(sys, &command(&self.host).args(args.iter().copied()))
    }
}
