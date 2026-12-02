//! The platform split: `AppKit` on macOS, a stub that reports
//! [`Error::Unsupported`](crate::Error::Unsupported) everywhere else.

#[cfg(target_os = "macos")]
pub(crate) use macos::{bundle_path, has_custom_icon, set_dock, set_file};

#[cfg(not(target_os = "macos"))]
pub(crate) use fallback::{bundle_path, has_custom_icon, set_dock, set_file};

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt as _;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, PoisonError};

    use objc2::AnyThread as _;
    use objc2::rc::Retained;
    use objc2_app_kit::{NSApplication, NSImage, NSWorkspace, NSWorkspaceIconCreationOptions};
    use objc2_foundation::{MainThreadMarker, NSBundle, NSData, NSString};

    use crate::{Error, Icon};

    /// `kHasCustomIcon` in the Finder flags.
    const HAS_CUSTOM_ICON: u16 = 0x0400;

    /// Two threads inside `setIcon:forFile:options:` at once is not something
    /// `AppKit` survives: light contention returns the same bare `false` it
    /// uses for a permission problem, and heavier contention segfaults inside
    /// the framework. Serializing the writes turns a load-dependent crash into
    /// a wait no caller has to know about.
    static WRITES: Mutex<()> = Mutex::new(());

    /// The running process's own `.app`, or [`Error::NotBundled`] when it is a
    /// bare binary — where `mainBundle` reports the executable's directory,
    /// which is emphatically not something to write an icon onto.
    pub(crate) fn bundle_path() -> Result<PathBuf, Error> {
        let path = PathBuf::from(NSBundle::mainBundle().bundlePath().to_string());
        if path.extension().is_some_and(|ext| ext == "app") {
            Ok(path)
        } else {
            Err(Error::NotBundled)
        }
    }

    pub(crate) fn set_dock(icon: Option<Icon<'_>>) -> Result<(), Error> {
        let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
        let image = icon.map(decode).transpose()?;
        // SAFETY: `setApplicationIconImage:` documents nil as "restore the
        // bundle's icon", and `image` is an `NSImage` — the declared type.
        unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(image.as_deref()) };
        Ok(())
    }

    pub(crate) fn set_file(path: &Path, icon: Option<Icon<'_>>) -> Result<(), Error> {
        let image = icon.map(decode).transpose()?;
        let workspace = NSWorkspace::sharedWorkspace();
        let target = nsstring(path);
        // Nothing here is guarded by the lock's data — it exists only to keep
        // two icon writes from overlapping — so a poisoned lock is still a
        // usable one.
        let _serialized = WRITES.lock().unwrap_or_else(PoisonError::into_inner);
        // The one thing `AppKit` reports is a bare `false`; ask the filesystem
        // which of the two plausible reasons it was.
        if !workspace.setIcon_forFile_options(
            image.as_deref(),
            &target,
            NSWorkspaceIconCreationOptions(0),
        ) {
            let path = path.to_path_buf();
            return Err(if writable(&path) {
                Error::Rejected(path)
            } else {
                Error::NotWritable(path)
            });
        }
        // Finder keeps the icon it last drew; without this nudge the change
        // can wait for a relaunch to show up.
        workspace.noteFileSystemChanged_(&target);
        Ok(())
    }

    pub(crate) fn has_custom_icon(path: &Path) -> bool {
        finder_info(path)
            .is_some_and(|info| u16::from_be_bytes([info[8], info[9]]) & HAS_CUSTOM_ICON != 0)
    }

    fn decode(icon: Icon<'_>) -> Result<Retained<NSImage>, Error> {
        match icon {
            Icon::File(path) => NSImage::initWithContentsOfFile(NSImage::alloc(), &nsstring(path)),
            Icon::Bytes(bytes) => {
                NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(bytes))
            }
        }
        .ok_or(Error::Decode)
    }

    fn nsstring(path: &Path) -> Retained<NSString> {
        NSString::from_str(&path.to_string_lossy())
    }

    /// The 32-byte `com.apple.FinderInfo`, whose Finder flags sit at bytes
    /// 8..10 big-endian for files and folders alike.
    fn finder_info(path: &Path) -> Option<[u8; 32]> {
        let path = CString::new(path.as_os_str().as_bytes()).ok()?;
        let mut info = [0u8; 32];
        // SAFETY: both C strings outlive the call, and the length passed is
        // the buffer's own.
        let read = unsafe {
            libc::getxattr(
                path.as_ptr(),
                c"com.apple.FinderInfo".as_ptr(),
                info.as_mut_ptr().cast(),
                info.len(),
                0,
                0,
            )
        };
        (read == info.len().try_into().ok()?).then_some(info)
    }

    fn writable(path: &Path) -> bool {
        let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
            return false;
        };
        // SAFETY: `path` is a valid C string for the duration of the call.
        unsafe { libc::access(path.as_ptr(), libc::W_OK) == 0 }
    }
}

#[cfg(not(target_os = "macos"))]
mod fallback {
    use std::path::{Path, PathBuf};

    use crate::{Error, Icon};

    pub(crate) fn bundle_path() -> Result<PathBuf, Error> {
        Err(Error::Unsupported)
    }

    pub(crate) fn set_dock(_icon: Option<Icon<'_>>) -> Result<(), Error> {
        Err(Error::Unsupported)
    }

    pub(crate) fn set_file(_path: &Path, _icon: Option<Icon<'_>>) -> Result<(), Error> {
        Err(Error::Unsupported)
    }

    pub(crate) fn has_custom_icon(_path: &Path) -> bool {
        false
    }
}
