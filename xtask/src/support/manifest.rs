use std::path::Path;

use anyhow::{Context as _, Result};
use serde::Deserialize;

/// The `[workspace.package]` fields this crate reads.
#[derive(Deserialize)]
pub(crate) struct WorkspacePackage {
    /// The MSRV floor, which the `msrv` CI job pins `RUSTUP_TOOLCHAIN` to.
    #[serde(rename = "rust-version")]
    pub(crate) rust_version: String,
}

#[derive(Deserialize)]
struct Manifest {
    workspace: Workspace,
}

#[derive(Deserialize)]
struct Workspace {
    package: WorkspacePackage,
}

/// Read `[workspace.package]` out of the root `Cargo.toml` under `root`.
pub(crate) fn workspace_package(root: &Path) -> Result<WorkspacePackage> {
    let path = root.join("Cargo.toml");
    let text = fs_err::read_to_string(&path)?;
    let manifest: Manifest =
        toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
    Ok(manifest.workspace.package)
}
