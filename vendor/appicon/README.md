# appicon

Switch a macOS app's icon at runtime — the Dock tile, the icon Finder and Launchpad
show, or both.

macOS never got iOS's `setAlternateIconName`, so an app offering a user-pickable icon
has to drive two unrelated pieces of AppKit, and they cover different surfaces:

| Surface | AppKit | Lasts |
|---|---|---|
| Dock tile, ⌘-Tab switcher | `NSApplication.applicationIconImage` | while the process lives |
| Finder, Launchpad, the Dock when the app is not running | `NSWorkspace.setIcon(_:forFile:)` | until something rewrites the bundle |

## Usage

```rust
// At launch, re-apply whatever the user picked last time.
appicon::set(appicon::Icon::File(chosen))?;
```

`set` / `reset` do both surfaces for the running app's own bundle. `set_dock` /
`reset_dock` and `set_file` / `reset_file` are the halves, for when you want one of
them; `has_custom_icon` reports whether a path carries one right now.

## What the persistent half does to the bundle

`set_file` is AppKit's own *Get Info → paste an icon*: an `Icon\r` file at the root of
the target, and `kHasCustomIcon` raised in its `com.apple.FinderInfo`. Three
consequences are worth knowing before shipping it:

- `codesign --verify --strict` then reports `resource fork, Finder information, or
  similar detritus not allowed`. Gatekeeper is unaffected — `spctl -a` still accepts
  the app as notarized — because neither the executable nor the sealed resources are
  touched.
- Anything that replaces the bundle (any updater shipping a new `.app`) drops the
  icon. `set` is idempotent, so calling it on every launch is the repair.
- Writing into *another* app's bundle is what macOS 14's App Management permission
  gates. An app setting its own icon is the untouched case.

## Threads

The Dock tile must be set from the main thread. The persistent icon can be set from
any thread: AppKit does not survive two overlapping icon writes — light contention
returns a bare `false`, heavier contention segfaults inside the framework — so this
crate serializes them.

## Platforms

The crate compiles everywhere, so cross-platform code needs no `cfg`. An app icon in
this sense is a macOS concept: elsewhere every call returns `Error::Unsupported` and
`has_custom_icon` is `false`.

## License

MIT OR Apache-2.0.
