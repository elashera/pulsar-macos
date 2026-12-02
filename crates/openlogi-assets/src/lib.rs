//! The device-asset registry as it sits on disk: the index, each depot's
//! manifest, and the hotspot metadata, plus the path check every read of them
//! goes through.
//!
//! Nothing here touches the network or decides where the files live.
//! `openlogi-desktop` reads them from the asset roots it ships with.

mod error;
mod files;
pub mod index;
pub mod manifest;
pub mod metadata;

pub use error::AssetError;
pub use files::safe_component_path;
pub use index::{
    BUTTONS_RENDER_FILES, DeviceEntry, FRONT_RENDER_FILES, FileEntry, INDEX_NAME, Index,
    METADATA_FILES,
};
pub use manifest::{DepotManifest, ManifestDevice, ManifestResource, variant_model_id};
pub use metadata::{Assignment, Direction, ImageEntry, Metadata, Origin, Point};
