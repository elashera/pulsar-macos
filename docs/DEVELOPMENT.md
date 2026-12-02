# Developing OpenLogi

This document covers the local development workflow. OpenLogi is the upstream
project and the name the crates and most of this handbook use; this fork ships
as **Pulsar** (`Pulsar.app`, bundle identifiers `org.pulsar.*`). For an
overview, see the [README](../README.md).

## Toolchain

- Stable Rust (Edition 2024, MSRV 1.99 — the floor tracks current stable)
- macOS: Xcode 26+ with the optional **Metal Toolchain** component. The Metal
  Toolchain is what GPUI's `gpui_macos` build script compiles shaders with; the
  version floor is `actool`, which packaging uses to compile the app icon from
  its Icon Composer document. `OPENLOGI_DEVELOPER_DIR` overrides which Xcode is
  used when several are installed.
- Linux: system libraries — on Debian/Ubuntu:
  `sudo apt-get install libudev-dev gcc g++ clang libfontconfig-dev libwayland-dev libxkbcommon-x11-dev libx11-xcb-dev libssl-dev libzstd-dev pkg-config`
- `create-dmg` for packaging (`brew install create-dmg`); `cargo-bundle` is
  installed automatically by `cargo run -p xtask -- macos bundle`

## Building from source

Nix/devenv is optional. A normal Rust toolchain is enough.

### Without Nix

```sh
# rustup installs the stable toolchain pinned in rust-toolchain.toml
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
# macOS: full Xcode 26+ with the Metal Toolchain (not only Command Line Tools)
# Linux: see system libraries under Toolchain above
# optional helpers: brew install cmake create-dmg sccache
# then, from the repository root:
cargo run -p openlogi --release -- list
cargo run -p openlogi-desktop --release
```

If you use [direnv](https://direnv.net) without devenv installed, `.envrc`
prints a notice and leaves your shell alone. Install rustup/cargo yourself
and keep working.

### With devenv (optional)

`devenv.nix` provisions sccache, the stable Rust toolchain, platform libraries,
nfpm on Linux, and the macOS packaging/env helpers GPUI needs
(`create-dmg`, `DEVELOPER_DIR`, and `SDKROOT`). Tasks:

```sh
devenv tasks run openlogi:gui      # run the desktop app
devenv tasks run openlogi:check    # host-OS gate: fmt + clippy + tests + rustdoc
devenv tasks run openlogi:ci       # every GitHub Actions CI job this host can reproduce
devenv tasks run openlogi:dmg      # build the macOS DMG
```

After a `devenv.nix` change, reload direnv so the new env takes effect:

```sh
direnv reload    # or: exit your shell and `cd` back in
```

Without that, GPUI's `gpui_macos` build script can't find Apple's `metal`
shader compiler, and link errors about missing `_write` / `_sysconf` /
`_waitpid` symbols show up because the Nix `apple-sdk-14.4` stub doesn't
expose `libSystem` the way Apple's real linker wants.

### Nix package

The Flake in `packaging/` exposes native `x86_64-linux` and `aarch64-linux`
packages plus the NixOS module. It is separate from the devenv shell. Nix only
looks for a Flake in the working directory and its parents, so name it from the
repository root:

```sh
nix flake check ./packaging --all-systems --no-build  # evaluate every output
nix build ./packaging#openlogi                        # build + test this host's package
nix run ./packaging#openlogi -- list                  # run the packaged CLI
```

The package expression and NixOS module live beside the other Linux packaging
inputs in `packaging/linux/`. `nix fmt` formats all Nix expressions through the
Flake's pinned formatter. It takes no Flake argument, so run it from
`packaging/`.

The root `flake.nix` only re-exports the `packaging/` Flake with a deprecation
warning. It has no committed lock file; the Nix CI job still evaluates it.

### Dev app bundle (macOS)

On macOS the desktop binary is launched from inside a throwaway
`target/dev/Pulsar.app` — a Cargo `runner` wired in `.cargo/config.toml`
(`.cargo/run-macos.sh`) that hands the build to `xtask macos dev-bundle`. This
makes the dev build show as **Pulsar Dev** in the menu bar and Dock, with the
real app icon; a bare `cargo run` binary has no bundle, so macOS would otherwise
fall back to the `openlogi-desktop` executable name and a generic icon. The
binary is hardlinked in (no copy) unless the bundle is being signed, and the
icon is generated on demand. The runner is a transparent passthrough for
everything else (the CLI, tests); set `OPENLOGI_DEV_BUNDLE=0` to launch the raw
`openlogi-desktop` binary instead.

Each run also stops the dev agent and overlay left behind by the previous one,
then starts the freshly built agent and waits for its IPC socket before the
GUI launches — so the window connects immediately instead of sitting on its
connecting frame while the GUI's production fallback re-spawns the agent.
The helpers are launched through LaunchServices so they get their own TCC
identity, which also means they are not children of the GUI: closing its
window or pressing Ctrl-C ends only the GUI, and a surviving dev agent
relaunches itself ~20 s later once its watcher notices the rewritten binary.
Set `OPENLOGI_DEV_AGENT=0` to run against an agent you started yourself —
nothing is stopped, built, embedded, or started then.

Packaged local dev bundles (`cargo run` and
`cargo run -p xtask -- macos bundle`) use `-dev` bundle identifiers and the
`openlogi-dev` XDG profile (`~/.config/openlogi-dev`,
`~/.local/share/openlogi-dev`, and its own `agent.sock`). That keeps the dev
GUI and agent from sharing the installed production app's Accessibility grant,
single-instance lock, config, or IPC socket.

Those identifiers are a channel, not a guess from the build type:
`macos bundle` takes `--channel dev|production` (dev by default) and verifies
what it stamped, and `macos dmg` refuses a non-production bundle once it is
given a signing identity. Reproduce the shipped layout locally with
`--channel production`, but don't sign and run it — it would take over the
installed app's grants and config.

To install the CLI binary on `PATH`:

```sh
cargo install --path crates/openlogi
```

### macOS input-hook safety

The agent's input-hook watchdog gives CoreGraphics permission probes a 10-second budget. After a probe returns, tap servicing and teardown use a fresh 1.5-second budget. Teardown keeps that short budget when Accessibility is revoked or the re-arm limit is reached. The watchdog exits the agent if cleanup stalls, so macOS releases the process-owned tap.

## Developing the GUI without hardware

`openlogi-agent-mock` serves the real agent IPC contract from a scripted
in-memory inventory, so the desktop app can be developed with no Logitech
device (or receiver) attached:

```sh
cargo run -p openlogi-agent --bin openlogi-agent-mock   # then, in another terminal:
OPENLOGI_DEV_AGENT=0 cargo run -p openlogi-desktop
```

The mock defaults itself to the `openlogi-dev` profile (as if `OPENLOGI_PROFILE=dev`
were set), which is the profile the dev app bundle already uses — so it meets the
dev GUI on the dev socket, and an installed *release* build, which is on the
production profile, keeps running untouched. (A locally built bundle installed
into `/Applications` carries `-dev` identifiers and therefore shares the dev
profile: it and the mock contend for the same lock, and whichever starts second
exits.) `OPENLOGI_DEV_AGENT=0` keeps the runner from building and embedding
the real agent for the GUI to auto-spawn; add `OPENLOGI_ALLOW_EXTERNAL_AGENT=1`
if your installed production agent is running, since the runner's guard against
it predates the profile split and cannot know the dev GUI is on a separate
socket. Pass `OPENLOGI_PROFILE=prod` to serve the production socket instead; the
mock then contends for the production agent's single-instance lock and refuses
to start while it is running.

The script covers an online mouse (DPI and SmartShift writes persist and read
back, battery drains so poll-driven repaints are visible), an offline mouse, a
lighting-capable keyboard, a directly-attached device, a full Bolt pairing
flow (discovery → passkey → paired), and Flow pairing: two nearby computers
appear, choosing one or typing any address shows the code `418672`, and the
other computer's user confirms 3 s after you do. The paired computer is saved
in the profile's `config.toml`, as the agent saves it, and the snapshot lists
the peers saved there. Its agent version carries a `-mock` suffix,
so a mock session is identifiable in the UI. It is a dev tool only and is never
bundled.

While the mock runs, type a command in its terminal and press Enter to change
what it reports. `help` lists the commands, and `devices` numbers the devices
that the other commands address:

```text
devices              # 1 is the online Bolt mouse in the built-in script
battery 1 5          # it reads 5% and the overlay shows a low-battery notice
offline 1            # it goes offline; reads and writes fail
fail 3 error         # the keyboard stays online, but every request fails
lock caps on         # the overlay shows the Caps Lock indicator
backlight 2 4        # the overlay shows backlight level 2 of 4
flow link Work PC unstable  # a saved Flow peer's link: connected, unstable, or lost
flow incoming        # with Flow pairing open, a computer pairs with this one
flow confirm         # the other computer's user confirms the code first
flow fail timeout    # the attempt fails: cancel, mismatch, timeout, unreachable,
                     # busy, version, lost, or save
disconnect           # every client loses its connection and reconnects
```

The low-battery notice and the lock-key indicator follow the notification
switches in Settings, as they do with the real agent. `advance <seconds>` moves
time only in a `--fixture` run.

The proposed architecture for recorded device profiles, raw HID++ replay, and
deterministic hardware scenarios is documented in
[Mock device and hardware record/replay architecture](MOCK_DEVICE_TESTING.md).

### Component gallery

Use the debug-only component gallery to review shared controls across light and
dark themes and every supported interface scale without config, IPC, or hardware:

```sh
OPENLOGI_COMPONENT_GALLERY=1 cargo run -p openlogi-desktop
```

Gallery mode opens one isolated window and bypasses the normal single-instance,
config, and agent startup paths. The environment variable is
ignored by release builds.

### Headless rendering in a sandbox

An Amp orb has no physical display, but its Desktop tab runs a labwc Wayland
compositor with one 1280×720 output (`HEADLESS-1`) and Xwayland on `:0`. The
mock agent and the GUI can run there, and screenshots and input work through
Wayland tools. `.agents/setup` installs them: `grim` captures the output, `wtype`
types, and `wlrctl` moves, clicks, and scrolls the pointer and lists windows.
Debian 12 has no `wlrctl` package, so setup builds v0.2.2 from source into
`/usr/local/bin` and keeps its build dependencies installed. `ydotool` needs
`/dev/uinput`, which only root can open in an orb, and `xdotool` cannot drive
Wayland windows.

[`.agents/scripts/orb-gui.sh`](../.agents/scripts/orb-gui.sh) wraps the steps
below:

```sh
.agents/scripts/orb-gui.sh start                 # Desktop, build, mock and GUI
.agents/scripts/orb-gui.sh start --fixture fixtures/devices/mx-master-3s-001/profile.json
OPENLOGI_COMPONENT_GALLERY=1 .agents/scripts/orb-gui.sh restart   # gallery
.agents/scripts/orb-gui.sh move 640 400          # hover
.agents/scripts/orb-gui.sh click 1058 58         # Settings on the device list
.agents/scripts/orb-gui.sh run wtype 'search text'
.agents/scripts/orb-gui.sh run wlrctl pointer scroll 5
.agents/scripts/orb-gui.sh shot /tmp/settings.png
.agents/scripts/orb-gui.sh stop
```

What it does, and what to keep if you run the steps by hand:

- `amp orb desktop ensure` starts the Desktop and writes its environment to
  `~/.cache/amp/desktop/environment`: `WAYLAND_DISPLAY=wayland-0`,
  `XDG_RUNTIME_DIR=~/.cache/amp/desktop/runtime`, and `DISPLAY=:0`. Source that
  file before running any of the tools above.
- The Desktop also opens a maximized Chrome. The script minimizes it with
  `wlrctl toplevel minimize app_id:google-chrome`, so agent-browser can still use it.
- Launch the GUI with `WAYLAND_DISPLAY` set. Under the X11 backend GPUI runs, but
  its window never reaches a `grim` capture.
- The mock and the GUI must see the same `XDG_RUNTIME_DIR`: the dev IPC socket is
  `$XDG_RUNTIME_DIR/openlogi-dev/agent.sock`. Start the mock first, wait for the
  socket, then start the GUI with `OPENLOGI_DEV_AGENT=0`.
- Run both as orb services (`amp orb service start <name> --command …`), never
  with `nohup`, `&`, or tmux: those processes die when the Amp CLI restarts. The
  script names them `openlogi-mock` and `openlogi-gui`; read their output with
  `amp orb service logs <name>`. After a code change, rebuild, then stop and start
  `openlogi-gui` (`orb-gui.sh restart`).
- `wlrctl pointer move` is relative. For absolute coordinates, move by
  `-10000 -10000` to pin the pointer at the top-left corner first.
- The pointer stays where the last command left it, so captures keep its hover
  state. `shot` waits half a second for GPUI to repaint after the last input.
- `view_media` is rate-limited. To inspect many captures, join them first, for
  example `magick a.png b.png +append -resize 50% ab.png`.

The Desktop renders at scale 1, so captures are 1280×720 at 1×. Mock success in
an orb proves rendering and IPC-driven state only, not HID writes, permissions,
input hooks, or the macOS build.

## Project layout

```
crates/
  openlogi/         the `openlogi` binary — a thin wrapper over openlogi-cli
  openlogi-core/    types, config (TOML), paths, button + action catalog — no HID, no async
  openlogi-inject/  OS input synthesis: CGEvent, uinput/MPRIS, and SendInput
  openlogi-hidpp/   vendored HID++ protocol crate (lib name `hidpp`)
  openlogi-hid/     device discovery, HID++ reads/writes, and control capture over async-hid
  openlogi-assets/  device-render registry schema, read from disk
  openlogi-cli/     CLI implementation: command tree + `run()`, called by the `openlogi` binary
  openlogi-flow/    Flow protobuf protocol, framing, pairing, identity, and QUIC transport
  openlogi-agent-core/  shared orchestration + the agent/GUI IPC contract
  openlogi-agent/   the `openlogi-agent` binary — background agent owning device I/O and the hook
  openlogi-hook/    OS mouse hook: macOS CGEventTap, Linux evdev/uinput, Windows WH_MOUSE_LL
  openlogi-ui/      presentation shared by the two GPUI processes: ring geometry/icons,
                    the GPUI asset source, locale negotiation — gpui, no gpui-component
  openlogi-desktop/     the `openlogi-desktop` binary — GPUI + gpui-component IPC client
  openlogi-overlay/ the `openlogi-overlay` binary — the cursor-centred Actions Ring
```

## Agent guidance

Shared rules have one tracked source: [`.agents/rules/`](../.agents/rules/).
Edit and link those `.md` files, not a client-specific copy. The tracked
`.claude/rules` symlink points to `../.agents/rules` inside the checkout.
Existing references to `.claude/rules/<name>.md` still resolve through that alias.
Crate-specific contracts stay in each crate's `AGENTS.md`; task workflows stay
in `.agents/skills/`. No rule generator or install step is required.

The root [AGENTS.md](../AGENTS.md) holds global instructions and the rule index.
`.claude/CLAUDE.md` imports only that entrypoint. Claude Code discovers `.md`
rules through `.claude/rules` and uses their `paths` metadata for conditional
loading.
Other clients must follow the index; `.agents/rules/` is not a universal
automatic discovery path. Keep the index as ordinary Markdown links: importing
every rule from the root would load unrelated guidance into Claude's context.

### Check the checkout and client loading

From the repository root, in a POSIX shell or Git Bash:

```sh
git ls-files --stage -- .claude/rules .agents/rules
test -L .claude/rules && test -f .claude/rules/rust.md
readlink .claude/rules
```

Expect regular rule files under `.agents/rules/` and one `120000` entry
for `.claude/rules`, whose link target is `../.agents/rules`. The file checks
must succeed too: the index mode alone does not prove a working symlink.

On Windows, enable Developer Mode or obtain symlink creation permission before
cloning with `git clone -c core.symlinks=true <repository-url> <new-directory>`.
With `core.symlinks=false`, Git writes a text file containing the target instead
of a directory link; Claude cannot discover the rules through it. Changing the
config alone does not repair an existing checkout. Preserve local changes and
use a fresh symlink-enabled checkout. Until then, read the canonical rules via
the root index; do not replace the alias with independently maintained copies.

Verify loading in the client, not only the filesystem. In a fresh Claude Code
session, use `/context` or an `InstructionsLoaded` hook to inspect loaded files:

- Read `README.md`: Rust and GUI path rules should not load solely from that read.
- Read `crates/openlogi-core/src/lib.rs`: the Rust rule should load, but not GUI.
- Read `crates/openlogi-desktop/src/app.rs`: the GUI rule should now load too.

Follow [Claude's loading diagnostics](https://code.claude.com/docs/en/memory#troubleshoot-memory-issues)
if those results differ. Filesystem checks and unchanged `paths` metadata are
not evidence that a particular client version loaded the rules correctly.

## Local CI

The PR test pipeline is `.github/workflows/ci.yml`. To run every job this
machine can reproduce — including typos, the ast-grep guards, MSRV, cargo-deny,
and the Windows cross-lint the host-OS gate does not run:

```sh
cargo xtask ci
cargo xtask ci --list                        # job → command table
devenv tasks run openlogi:ci                 # same, from devenv
```

The runner sets `RUSTFLAGS=-D warnings` the way CI does. Jobs that need another
OS are reported as skipped; a skip is not a pass. The full job map (and which
diff requires which job) is [`.agents/rules/ci.md`](../.agents/rules/ci.md).

For structural searches and guard changes, use the [ast-grep skill](../.agents/skills/ast-grep/SKILL.md). The [guard workflow](../.agents/rules/ci.md#ast-grep-rules) defines placement beside the owner, root discovery, and verification.

### Pre-push gate

Before pushing, read [the local gate and push checklist](../.agents/rules/ci.md#local-gate-hard-stop-before-push--scale-it-to-the-affected-graph).
That file owns tier selection, exact commands, and additional checks required by
the diff. `devenv tasks run openlogi:check` runs the full host-OS tier, not the
whole CI pipeline. A Rust-bearing rebase or conflict resolution requires the
full tier. Non-Rust changes use the applicable non-Rust checks.

## GitHub workflow

Read this section before preparing, adopting, reviewing, or merging a PR.
These procedures do not authorize remote writes: obtain approval before pushing,
opening or merging PRs, publishing, or approving/rerunning workflows.

### Preparing and merging PRs

- **Always `git fetch upstream master` (or origin) immediately before a rebase.** Rebase
  onto the refreshed tip, not a stale local `master`.
- Merging PRs: **squash by default** with a hand-written subject
  `type(scope): description (#N)` (merge commits are disabled).
  Rebase-merge only when every commit on the branch is already release-quality
  conventional. Wait for the Greptile review check and CI before merging — findings get
  fixed, replied to, and resolved, not ignored.
- PR bodies: `## Summary`, `## Changes` (per-crate bullets), `## Testing` listing the
  exact commands run plus hardware-verification status (say "not runtime-tested on
  hardware" when true — real-hardware verification is the maintainer's job, so every
  fix PR states how to test it), and a closing `Fixes #N` line. Screenshots for UI
  changes.
- Issues use the `type:`/`area:`/`platform:`/`needs:`/`status:` label families. Deferred or out-of-scope work becomes a linked issue, not a
  TODO comment.

### Adopting contributor PRs

Contributor PRs are adopted, not rejected: check `maintainerCanModify`, rebase onto
**fresh** master in a worktree, fix review findings, run the applicable local gate
on the rebased tip (a Rust-bearing rebase takes the full tier), **then** push to the
fork branch; preserve authorship (`Co-authored-by` when re-homing work).
Squash-then-rebase is fine when the PR is far behind and commit-by-commit conflicts
thrash.

### CI / Actions when adopting PRs

- CI concurrency is **per branch** (`ci-${{ workflow }}-${{ ref }}` with
  `cancel-in-progress: true`). Approving or re-running an **old SHA** on the same
  branch cancels the current-head run. Only approve / re-run workflows whose
  `head_sha` equals the PR's current head.
- After a force-push, wait for the new runs; do not re-approve stale
  `action_required` jobs from earlier commits on that branch.
- First-time-fork PRs may sit in `action_required` until a maintainer approves the
  workflow run — that is fine; still do not push until the local gate is green.

## Packaging the macOS DMG

```sh
cargo run -p xtask -- macos package    # → target/release/Pulsar.dmg
# Cross-compile a distribution DMG (aarch64 or x86_64):
cargo run -p xtask -- macos package --target x86_64-apple-darwin
```

Environment overrides:

- `OPENLOGI_SIGN_IDENTITY=<identity>` — codesign the `.app` and `.dmg` with the
  given Developer ID.

The build downloads nothing. The DMG has no background image: a 760×512 Finder
window with 128px icons at `(212, 250)` for the app and `(548, 250)` for
`Applications`.

## Packaging Linux `.deb` / `.rpm` / `.pkg.tar.zst`

Requires [nfpm](https://nfpm.goreleaser.com/) on `PATH`; the package arch is
derived from the host (override with `PKG_ARCH`):

```sh
cargo run -p xtask -- linux package
# → target/release/*.deb / *.rpm / *.pkg.tar.zst
```

The package contents (binaries, udev rules, systemd user unit, desktop entry,
icon) are declared in `packaging/linux/nfpm.yaml`.

After nfpm, `linux package` re-encodes two of the packages: the `.deb` data
member becomes `data.tar.xz` (xz level 9), and the `.pkg.tar.zst` becomes a
level-19 zstd frame with a 128 MiB window. The four binaries share most of
their code, and only a window that spans the whole tar finds it; this halves
both packages. Leave `deb.compression` unset in `nfpm.yaml`, because the
rewrite expects nfpm's gzip data member. The `.rpm` keeps nfpm's compression.
The two encodes add about three minutes per architecture (164 s on a 6-core
x86_64 machine).

The Nix package uses the same shared resources and is declared in
`packaging/linux/package.nix`; see the Nix package section above for its build
commands.
