# Running OpenLogi on Linux

> [!NOTE]
> Linux support is in active development. HID++ device enumeration supports
> **Logi Bolt** (USB PID `0xC548`) and **Logi Unifying** (PID `0xC52B` and
> others) receivers, as well as Bluetooth-direct devices.

There are no published packages: every route below builds from a checkout of
this repository.

## Prerequisites

- **Quit Solaar** (or any other Logitech manager) before starting OpenLogi — the
  two applications fight over HID++ access.
- A kernel with `hidraw` and `uinput` module support (standard on all major
  distros).
- `systemd` + `udev` (standard on Ubuntu, Fedora, Arch, Debian, openSUSE, …).
- The build toolchain and system libraries listed in
  [DEVELOPMENT.md](DEVELOPMENT.md#toolchain).

## Build from source

From the repository root, with the stable Rust toolchain:

```sh
cargo build --release \
  -p openlogi -p openlogi-desktop -p openlogi-overlay -p openlogi-agent
```

Four production executables land in `target/release/`:

| Binary | Role |
|---|---|
| `openlogi` | CLI — inventory, diagnostics |
| `openlogi-desktop` | Desktop GUI |
| `openlogi-overlay` | Actions Ring overlay helper |
| `openlogi-agent` | Background agent — HID++ loop, input hook |

Run them from there, then install the [udev rules](#device-access-udev-rules)
and, if you want the agent at login, turn on
[autostart](#autostart-launch-at-login).

## Build a package

`cargo run -p xtask -- linux package` builds the binaries and writes a `.deb`,
`.rpm`, and `.pkg.tar.zst` to `target/release/`; see
[DEVELOPMENT.md](DEVELOPMENT.md#packaging-linux-deb--rpm--pkgtarzst). Install
the one for your distribution with its package manager. The package installs
the binaries, the udev rules, the agent's systemd user unit, the desktop entry,
and the icon, and its scripts reload udev and the desktop/icon caches.

## NixOS

The Flake in the repository's `packaging/` directory provides a package and a
NixOS module for x86_64 and aarch64 Linux. Importing the module is preferred
over adding the package to `environment.systemPackages` by itself: the module
also registers the udev rules required for device access and manages the
agent's user service. Point the input at your checkout:

```nix
{
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  inputs.openlogi = {
    url = "path:/path/to/checkout/packaging";
    inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs = { nixpkgs, openlogi, ... }: {
    nixosConfigurations.my-host = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux"; # or aarch64-linux
      modules = [
        openlogi.nixosModules.default
        {
          programs.openlogi = {
            enable = true;
            # Starts openlogi-agent with graphical-session.target by default.
            launchAtLogin = true;
          };
        }
      ];
    };
  };
}
```

Set `programs.openlogi.launchAtLogin = false` to install the package and udev
rules without automatically starting the agent. It remains available as
`systemctl --user start openlogi-agent.service`.

For a build without installing the module, from the repository root:

```sh
nix build ./packaging#openlogi
```

## Flatpak

`packaging/linux/flatpak/org.openlogi.OpenLogi.yml` builds and installs a
Flatpak from the checkout; the command is in the manifest's header.

> [!IMPORTANT]
> A Flatpak cannot write to `/etc`, so the udev rules have to be installed on
> the host separately. **Until you do, no devices are detected at all**: the
> sandbox is allowed to reach `/dev/hidraw*`, `/dev/uinput` and
> `/dev/input/event*`, but the kernel still refuses your user access to them,
> so the app opens to an empty device list.

The same rules the packages install ship inside the app:

```sh
flatpak run --command=cat org.openlogi.OpenLogi \
  /app/share/openlogi/udev/70-openlogi.rules |
  sudo tee /etc/udev/rules.d/70-openlogi.rules >/dev/null

sudo udevadm control --reload-rules
sudo udevadm trigger
```

Nothing extra is needed for `/dev/uinput`: the rules create its node at boot
with `static_node=uinput`, and opening it loads the module. See
[Device access: udev rules](#device-access-udev-rules) for what the rules grant
and how to verify them.

The agent installs its input hook once at startup, so restart the app after
granting access:

```sh
flatpak kill org.openlogi.OpenLogi
```

Then launch it again. There is no user service to enable — unlike the packages,
the application launches its own agent.

## Device access: udev rules

OpenLogi needs:

- **Read/write access to `/dev/uinput`** — to create the virtual input device
  for button remapping. Write access alone is not enough: device creation opens
  the node read/write, so a rule from another package that sets its mode to
  `0620` blocks it.
- **Read/write access to `/dev/hidraw*`** — to send HID++ commands to the Bolt
  receiver, or to the device itself when it is paired over Bluetooth.
- **Read access to the mouse's `/dev/input/event*` node** — the hook grabs the
  pointer there to capture button presses. Bluetooth mice need the bundled rule
  for this: their event node hangs off `/devices/virtual/misc/uhid`, which has
  no seat, so `logind` never grants the ACL on its own.

Install the bundled udev rules to grant access to the active-seat user without
requiring `sudo` or group membership (requires `systemd-logind`):

```sh
sudo cp packaging/linux/udev/70-openlogi.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules
sudo udevadm trigger
```

Or let the app do it: **Settings → Permissions → Grant access…** asks polkit
for an administrator password, then runs `openlogi-desktop --install-udev-rules`
as root. That writes the same file, reloads udev, and re-applies the rules to
connected devices. It is not offered in the Flatpak or on NixOS, where the
rules are installed as described in those sections.

Verify access (should open without error):

```sh
# Check uinput
test -r /dev/uinput && test -w /dev/uinput && echo "uinput OK"

# Check a hidraw node
ls -la /dev/hidraw*

# Check the mouse's event node — look for a "+" (ACL) in the mode, or your
# user in the ACL itself. Without it the agent logs
# "could not install OS mouse hook".
getfacl /dev/input/event*
```

The GUI Settings → Permissions page shows a live `Granted` / `Not granted`
indicator; check it after installing the rules (no restart needed).

> **Device already connected?** `udevadm trigger` re-evaluates rules but does
> not re-grant `uaccess` ACLs on nodes that were already open when the rules
> were installed. If access is still denied, unplug and replug your receiver or
> mouse (or power-cycle for wireless devices) to let udev apply the new rules on
> reconnect.

### Non-systemd systems (SysV init, OpenRC)

Replace `TAG+="uaccess"` in the rules file with `MODE="0660", GROUP="input"`,
then add your user to the `input` group:

```sh
sudo usermod -aG input "$USER"
# Re-login for the group change to take effect.
```

## Autostart (launch at login)

The background agent (`openlogi-agent`) must be running for the GUI and CLI to
show connected devices. Enable it for your user session:

```sh
systemctl --user enable --now openlogi-agent.service
```

Alternatively, toggle **Settings → General → Launch at login** in the GUI. When
a packaged unit is already installed it simply enables that one. Otherwise — a
build from source, or an install under a custom prefix — it generates a unit at
`~/.local/share/systemd/user/openlogi-agent.service` pointing at the running
binary.

Either way `~/.config/systemd/user/openlogi-agent.service` stays yours: systemd
ranks it above both locations, so a unit you write there overrides whatever
OpenLogi does. Use `systemctl --user edit openlogi-agent.service` for a drop-in
that survives package upgrades.

OpenLogi never overwrites or deletes a unit it did not generate, at either
location, and it only turns off an autostart it turned on. Enabling the service
yourself with the command above keeps working regardless of the GUI toggle.

## Verify the installation

```sh
# List connected Logitech devices:
openlogi list

# Launch the GUI:
openlogi-desktop
```

## Hyprland and Omarchy

When the agent runs inside a Hyprland session, native actions use the
Hyprland/Omarchy-compatible commands below:

| OpenLogi action | Linux behavior |
|---|---|
| `LaunchpadShow` | `omarchy-menu toggle` |
| `PreviousDesktop` | `hyprctl dispatch workspace e-1` |
| `NextDesktop` | `hyprctl dispatch workspace e+1` |
| `LockScreen` | `omarchy-system-lock` |

The lock action never sends `Super+L` on Hyprland because Omarchy uses that
shortcut to change the workspace layout. If an Omarchy helper is unavailable
or exits unsuccessfully, OpenLogi falls back to the corresponding compositor
shortcut; the lock fallback is `Super+Ctrl+L`.

The agent selects this behavior when `HYPRLAND_INSTANCE_SIGNATURE` is present.
Because the agent normally runs as a systemd user service, verify that its
manager environment contains both that variable and `XDG_RUNTIME_DIR`:

```sh
systemctl --user show-environment | \
    grep -E '^(HYPRLAND_INSTANCE_SIGNATURE|XDG_RUNTIME_DIR)='
```

If either variable is missing, configure the session to import it into the
systemd user manager before restarting `openlogi-agent.service`. The helper
executables are resolved from `/usr/bin` and `/usr/local/bin`; missing helpers
use the keyboard fallbacks above.

## Known limitations

| Limitation | Status |
|---|---|
| Wayland: per-application profile switching | Native on wlroots compositors (sway, Hyprland, …); GNOME needs the [companion extension](../crates/openlogi-hook/gnome-shell-extension/README.md); KDE falls back to XWayland. wlroots reports the xdg-shell `app_id` while X11 and GNOME report `WM_CLASS`, so a profile keyed under one does not match under the other |
| Button capture: middle / mode-shift / thumbwheel | Side buttons only today |
