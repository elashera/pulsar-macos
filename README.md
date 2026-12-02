# Pulsar

Pulsar is a private, macOS-focused fork of [OpenLogi](https://github.com/AprilNEA/OpenLogi),
a native, local-first alternative to Logitech Options+ written in Rust: button
remapping, DPI, SmartShift, per-application profiles, the Actions Ring, and
keyboard, lighting, and webcam controls for Logitech devices over HID++ and UVC.

The crates keep upstream's `openlogi-*` names, and most of the documentation
still says "OpenLogi". The product is Pulsar: `Pulsar.app`, bundle identifiers
`org.pulsar.*`, URL scheme `pulsar://`.

## Network

The app makes no connection to the internet. It has no telemetry, no account,
no update check, and no downloads; device artwork ships inside the app.

The one feature that uses the network is **Flow**, which hands a device over
between your own computers. It is off by default. When enabled, it announces
and discovers peers with mDNS on the local network and talks QUIC to the
computers you paired, found that way or at an address you typed. See
[FLOW-DESIGN.md](docs/FLOW-DESIGN.md).

Building is a separate matter: `cargo` fetches the dependencies, from crates.io
and from a few Git repositories on GitHub.

## Build and run

Requirements: the stable Rust toolchain that `rust-toolchain.toml` selects
(1.99 or newer) and full Xcode 26+ with the Metal Toolchain component. Details
are in [DEVELOPMENT.md](docs/DEVELOPMENT.md#toolchain).

```sh
cargo run -p openlogi-desktop     # the desktop app, as target/dev/Pulsar.app
cargo run -p openlogi -- list     # the CLI: list connected devices
cargo run -p xtask -- macos package   # → target/release/Pulsar.dmg
```

Quit Logi Options+ first: only one application can own a receiver at a time.
On first launch, grant **Accessibility** and **Input Monitoring** when macOS
asks.

With no hardware attached,
`cargo run -p openlogi-agent --bin openlogi-agent-mock` serves a scripted
inventory to the app; see
[DEVELOPMENT.md](docs/DEVELOPMENT.md#developing-the-gui-without-hardware).

## Documentation

- [AGENTS.md](AGENTS.md): architecture map and the contract for coding agents
- [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md): toolchain, dev bundle, local CI, packaging
- [docs/CONFIGURATION.md](docs/CONFIGURATION.md): the TOML config, with a tested
  [example](docs/config.example.toml)
- [docs/USAGE.md](docs/USAGE.md): the `openlogi` CLI and its automation API
- [docs/PAIRING.md](docs/PAIRING.md): pairing a device with a Bolt or Unifying receiver
- [docs/FLOW-DESIGN.md](docs/FLOW-DESIGN.md) and
  [docs/FLOW-PROTOCOL.md](docs/FLOW-PROTOCOL.md): Flow
- [docs/DECISIONS.md](docs/DECISIONS.md): why non-obvious things are the way they are
- [docs/MOCK_DEVICE_TESTING.md](docs/MOCK_DEVICE_TESTING.md): device fixtures and HID++ replay
- [docs/INSTALL-linux.md](docs/INSTALL-linux.md): building and running on Linux

## Credits and license

Pulsar is built on OpenLogi by AprilNEA and its contributors. OpenLogi in turn
credits [Solaar](https://github.com/pwr-Solaar/Solaar) for documenting
Logitech's HID++ protocol in the open, and
[Mouser](https://github.com/TomBadash/Mouser) for inspiring a local,
account-free take on Options+.

The code is dual-licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

The OpenLogi logo and app icon under [`design/`](design/) are © 2026 AprilNEA,
all rights reserved, and are not covered by the licenses above; see
[`design/LICENSE`](design/LICENSE).

**Not affiliated with Logitech.** "Logitech", "MX Master", and "Options+" are
trademarks of Logitech International S.A.
