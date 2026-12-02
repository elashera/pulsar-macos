//! Switch a macOS app's icon at runtime — the Dock tile, the icon Finder and
//! Launchpad show, or both.
//!
//! macOS never got iOS's `setAlternateIconName`, so an app offering a
//! user-pickable icon has to drive two unrelated pieces of `AppKit`, and they
//! cover different surfaces:
//!
//! | Surface | `AppKit` | Lasts |
//! |---|---|---|
//! | Dock tile, ⌘-Tab switcher | `NSApplication.applicationIconImage` | while the process lives |
//! | Finder, Launchpad, the Dock when the app is not running | `NSWorkspace.setIcon(_:forFile:)` | until something rewrites the bundle |
//!
//! [`set`] does both for the app's own bundle; [`set_dock`] and [`set_file`]
//! are the halves, for when you want only one.
//!
//! ```no_run
//! # fn main() -> Result<(), appicon::Error> {
//! // At launch, re-apply whatever the user picked last time.
//! let chosen = std::path::Path::new("Contents/Resources/Icons/midnight.icns");
//! appicon::set(appicon::Icon::File(chosen))?;
//! # Ok(()) }
//! ```
//!
//! # What the persistent half does to the bundle
//!
//! [`set_file`] is `AppKit`'s own *Get Info → paste an icon*: it writes an
//! `Icon\r` file at the root of the target and raises `kHasCustomIcon` in the
//! target's `com.apple.FinderInfo`. Three consequences are worth knowing
//! before shipping it:
//!
//! - `codesign --verify --strict` on a signed app then reports
//!   `resource fork, Finder information, or similar detritus not allowed`.
//!   Gatekeeper is unaffected — `spctl -a` still accepts the app as notarized —
//!   because neither the executable nor the sealed resources are touched.
//! - Anything that replaces the bundle (any updater shipping a new `.app`)
//!   drops the icon. [`set`] is idempotent, so calling it on every launch is
//!   the repair.
//! - Writing into *another* app's bundle is what macOS 14's App Management
//!   permission gates. An app setting its own icon is the untouched case;
//!   pointing [`set_file`] at a bundle you do not own may prompt the user.
//!
//! # Platforms
//!
//! The crate compiles everywhere so cross-platform code needs no `cfg`. An app
//! icon in this sense is a macOS concept: elsewhere every call returns
//! [`Error::Unsupported`] and [`has_custom_icon`] is `false`.

#![warn(missing_docs)]

use std::fmt;
use std::path::{Path, PathBuf};

mod sys;

/// Where a replacement icon's pixels come from.
///
/// Anything `AppKit` can decode: `.icns` (all resolutions at once, and what a
/// bundle wants), `.png`, `.jpg`, `.tiff`.
#[derive(Debug, Clone, Copy)]
pub enum Icon<'a> {
    /// An image file on disk.
    File(&'a Path),
    /// Encoded image bytes — an icon compiled into the binary, say.
    Bytes(&'a [u8]),
}

/// Why an icon could not be applied.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The process is not running from an `.app`, so there is no bundle whose
    /// icon [`set`] could set. Use [`set_file`] with an explicit path.
    NotBundled,
    /// The Dock tile can only be set from the main thread.
    NotMainThread,
    /// `AppKit` could not decode the [`Icon`].
    Decode,
    /// The target is not writable by this process — a bundle owned by another
    /// user, or one on read-only storage.
    NotWritable(PathBuf),
    /// `AppKit` refused to write the icon, for a reason it does not report.
    Rejected(PathBuf),
    /// Not macOS.
    Unsupported,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotBundled => f.write_str("the running process is not inside an .app bundle"),
            Self::NotMainThread => f.write_str("the Dock icon must be set from the main thread"),
            Self::Decode => f.write_str("the icon could not be decoded"),
            Self::NotWritable(path) => write!(f, "{} is not writable", path.display()),
            Self::Rejected(path) => {
                write!(f, "`AppKit` refused to set the icon on {}", path.display())
            }
            Self::Unsupported => f.write_str("setting an app icon is macOS-only"),
        }
    }
}

impl std::error::Error for Error {}

/// Give the running app `icon` on both surfaces: its Dock tile now, and its
/// bundle from now on.
///
/// Idempotent — re-applying the same icon is the intended way to survive an
/// update that replaced the bundle. Must be called from the main thread.
pub fn set(icon: Icon<'_>) -> Result<(), Error> {
    let bundle = sys::bundle_path()?;
    sys::set_dock(Some(icon))?;
    sys::set_file(&bundle, Some(icon))
}

/// Put the running app back on the icon its bundle was signed with, on both
/// surfaces. Must be called from the main thread.
pub fn reset() -> Result<(), Error> {
    let bundle = sys::bundle_path()?;
    sys::set_dock(None)?;
    sys::set_file(&bundle, None)
}

/// Set the Dock tile and ⌘-Tab icon of the running process only.
///
/// Nothing is written to disk, so this needs no permission and leaves the
/// bundle's signature alone — and it is forgotten when the process exits.
/// Must be called from the main thread.
pub fn set_dock(icon: Icon<'_>) -> Result<(), Error> {
    sys::set_dock(Some(icon))
}

/// Restore the Dock tile of the running process to the bundle's own icon.
/// Must be called from the main thread.
pub fn reset_dock() -> Result<(), Error> {
    sys::set_dock(None)
}

/// Store `icon` on `path` — any file, folder, or bundle — as its custom icon,
/// the one Finder, Launchpad and the Dock read.
///
/// See [the module docs](self#what-the-persistent-half-does-to-the-bundle) for
/// what this writes and what it costs. Callable from any thread: `AppKit`
/// refuses two overlapping icon writes, so they are serialized here.
pub fn set_file(path: &Path, icon: Icon<'_>) -> Result<(), Error> {
    sys::set_file(path, Some(icon))
}

/// Remove `path`'s custom icon, leaving no trace of it behind.
pub fn reset_file(path: &Path) -> Result<(), Error> {
    sys::set_file(path, None)
}

/// Whether `path` currently carries a custom icon.
#[must_use]
pub fn has_custom_icon(path: &Path) -> bool {
    sys::has_custom_icon(path)
}
