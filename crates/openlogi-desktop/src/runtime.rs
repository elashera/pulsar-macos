//! The GUI's event loop: everything the app does that isn't a render.
//!
//! One task, spawned onto GPUI's executor, owning the state that outlives any
//! single event — the merged device set and the asset resolver — and one
//! `select!` arm per source that can change it: the agent's IPC updates, the
//! camera scan, and `pulsar://` deeplinks.

use std::sync::Arc;
use std::time::Duration;

use gpui::{AppContext as _, AsyncApp};
use openlogi_camera::Camera;
use openlogi_core::brand::DeeplinkCommand;
use openlogi_core::config::Config;
use openlogi_ipc::AgentSnapshot;
use swr_core::SwrClient;
use swr_gpui::GpuiRuntime;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tracing::warn;

use crate::services::assets;
use crate::services::ipc;
use crate::state::{self, AppState, ConfigPersistence, Sources};
use crate::{app, windows};

/// How often the UI re-enumerates USB cameras. They are UVC devices the agent
/// never opens, so nothing tells the GUI when one is plugged in — this is the
/// one thing here that still has to be asked on a timer.
const CAMERA_SCAN_PERIOD: Duration = Duration::from_secs(2);

/// Deliver a saved-reload verdict only to the transaction that requested it.
fn apply_saved_config_reload(
    context: ipc::ConfigReloadContext,
    result: Result<openlogi_ipc::SavedConfigVerdict, openlogi_ipc::ConfigReloadError>,
    cx: &mut gpui::App,
) {
    AppState::apply(cx, |state| match context {
        ipc::ConfigReloadContext::General => state.apply_saved_config_reload_result(result),
        ipc::ConfigReloadContext::DisableKeys(context) => {
            state.apply_disable_keys_reload_result(context, result)
        }
        ipc::ConfigReloadContext::Reconciled(request_id) => {
            state.apply_reconciled_config_reload_result(request_id, result)
        }
    });
}

/// Deliver a plain config-load result to the general configuration state.
fn apply_config_load(result: Result<(), openlogi_ipc::ConfigReloadError>, cx: &mut gpui::App) {
    AppState::apply(cx, |state| state.apply_config_reload_result(result));
}

/// What process startup hands the event loop.
pub(crate) struct Startup {
    pub(crate) config: Config,
    pub(crate) persistence: ConfigPersistence,
    /// Device commands the UI sends the agent.
    pub(crate) ipc_commands: UnboundedSender<ipc::Command>,
    /// Agent state, pushed by the IPC client thread.
    pub(crate) updates: UnboundedReceiver<ipc::GuiUpdate>,
    /// `openlogi://` URLs, from the tray or another app.
    pub(crate) deeplinks: UnboundedReceiver<DeeplinkCommand>,
}

/// Start the event loop. Returns once it is spawned; the task runs for the life
/// of the process.
pub(crate) fn spawn(startup: Startup, cx: &mut gpui::App) {
    cx.spawn(async move |cx| {
        let Startup {
            config,
            persistence,
            ipc_commands,
            mut updates,
            mut deeplinks,
        } = startup;

        // Enumerate webcams off the UI thread: AVFoundation discovery can
        // stall for hundreds of ms on first touch, which must never block
        // the first paint (or, below, a snapshot merge mid-render).
        let cams = cx
            .background_executor()
            .spawn(async { openlogi_camera::enumerate_cameras() })
            .await;

        // Install the shared AppState entity up front, then open the window at
        // launch; closing it leaves the app live in the menu bar. Start with no
        // devices and never block startup on HID enumeration — a sleeping or
        // unresponsive device must not be able to wedge the main thread before
        // the window opens. The agent's first snapshot wires up devices,
        // bindings and the hook live.
        // Built once: the initial device list resolves against it here, and the
        // event loop below keeps resolving against the same one.
        let resolver = assets::AssetResolver::new();
        cx.update(|cx| {
            let swr_runtime: Arc<dyn swr_core::Runtime> = Arc::new(GpuiRuntime::new(cx));
            let swr = SwrClient::builder()
                .default_options(swr_defaults())
                .build(swr_runtime.clone());
            if AppState::try_global(cx).is_none() {
                let state = cx.new(|_| {
                    let mut state = AppState::new(Sources {
                        config,
                        inventories: &[],
                        standalone: &[],
                        resolver: &resolver,
                        cameras: &cams,
                        persistence,
                        ipc_commands,
                    });
                    state.connect_device_reads(swr.clone(), swr_runtime.clone());
                    state
                });
                AppState::set_global(state, cx);
                AppState::load_current_device_reads(cx);
            } else {
                AppState::update(cx, |state, _| {
                    state.connect_device_reads(swr.clone(), swr_runtime);
                });
            }
            windows::main_window::open(cx);
        });

        // One-time sweep of the legacy pre-rendered glow PNGs the old overlay
        // baked into the user cache; the glow is painted live now, so they're
        // dead bytes. Off-thread so it never delays the first paint.
        std::thread::spawn(assets::cleanup_legacy_glow_pngs);

        #[cfg(target_os = "macos")]
        ensure_registration_at_startup(cx);

        let mut rt = Runtime::new(cams, resolver);
        let mut camera_scan = Box::pin(cx.background_executor().timer(CAMERA_SCAN_PERIOD));
        // Cleared when the IPC update channel closes (the client thread died),
        // so the select stops polling a closed receiver.
        let mut ipc_open = true;
        loop {
            tokio::select! {
                update = updates.recv(), if ipc_open => {
                    // `None` means the IPC client thread is gone (runtime /
                    // thread spawn failure) — without this the window would
                    // show its connecting spinner forever. Every answer it sent
                    // has been drained, so the commands it still held will never
                    // be answered.
                    let Some(update) = update else {
                        ipc_open = false;
                        warn!("IPC update channel closed — agent state unavailable");
                        cx.update(|cx| {
                            set_agent_link(state::AgentLink::Unreachable { retrying: false }, cx);
                            AppState::apply(cx, AppState::abandon_light_writes);
                        });
                        continue;
                    };
                    rt.on_agent_update(update, cx);
                }
                // GPUI drives this task on its own executor, never inside a
                // Tokio runtime, so a `tokio::time::interval` panics the moment
                // it is built ("there is no reactor running"). The background
                // executor's timer is what the rest of the app schedules on. It
                // is armed once and re-armed only after it fires, so a busy IPC
                // arm cannot keep starving the scan the way a per-iteration
                // timer would, and a late tick simply runs late instead of
                // catching up — the same behaviour `MissedTickBehavior::Delay`
                // asked for.
                () = &mut camera_scan => {
                    camera_scan.set(cx.background_executor().timer(CAMERA_SCAN_PERIOD));
                    rt.rescan_cameras(cx).await;
                }
                Some(cmd) = deeplinks.recv() => {
                    cx.update(|cx| rt.deeplinks.dispatch(cmd, cx));
                }
                else => break,
            }
        }
    })
    .detach();
}

/// Ensure the agent's launchd service is registered, at startup: a fresh
/// install registers on first GUI launch, an app update triggers the
/// re-registration Apple requires for a changed executable. The spawn
/// cascade in `services::ipc` also registers on demand — whichever runs
/// first wins; this one still covers the update re-register while the agent
/// is alive. Preference-independent (see `platform::registration`), so there
/// is no stale input to stage around. On the background executor (XPC must
/// not delay first paint); skipped for dev profiles, whose registration
/// stays an explicit toggle.
#[cfg(target_os = "macos")]
fn ensure_registration_at_startup(cx: &mut gpui::AsyncApp) {
    if openlogi_core::paths::is_dev_profile() {
        return;
    }
    cx.background_executor()
        .spawn(async {
            if let Err(error) = crate::platform::registration::ensure_registered() {
                tracing::warn!(error, "startup service registration failed");
            }
        })
        .detach();
}

/// State the event loop carries between events.
struct Runtime {
    /// The camera set last merged into the UI.
    cams: Vec<Camera>,
    /// Consecutive empty camera scans while cameras were showing — see the
    /// grace in [`Runtime::rescan_cameras`].
    camera_misses: u8,
    /// The agent's last reported state, so a camera hotplug can re-run the
    /// merge without waiting for the agent to change something of its own.
    snapshot: Option<AgentSnapshot>,
    /// The asset resolver stats the asset roots and parses the index, and
    /// remembers every asset it has read from disk, so it is built once and
    /// reused across snapshots: each one rebuilds the device list, and a
    /// keyboard render alone costs milliseconds to read. The files behind it
    /// ship with the app and never change while it runs.
    resolver: assets::AssetResolver,
    /// `openlogi://` commands, including a link waiting for the device list
    /// each snapshot refreshes.
    deeplinks: app::deeplink::Deeplinks,
}

impl Runtime {
    fn new(cams: Vec<Camera>, resolver: assets::AssetResolver) -> Self {
        Self {
            cams,
            camera_misses: 0,
            snapshot: None,
            resolver,
            deeplinks: app::deeplink::Deeplinks::default(),
        }
    }

    /// One update from the agent.
    #[expect(
        clippy::too_many_lines,
        reason = "one arm per agent update, each handing it to its AppState owner"
    )]
    fn on_agent_update(&mut self, update: ipc::GuiUpdate, cx: &AsyncApp) {
        match update {
            ipc::GuiUpdate::Snapshot(snapshot) => {
                self.apply_snapshot(&snapshot, cx);
                self.snapshot = Some(*snapshot);
            }
            ipc::GuiUpdate::Reconnecting => {
                cx.update(|cx| AppState::apply(cx, AppState::agent_link_lost));
            }
            ipc::GuiUpdate::Unreachable => {
                cx.update(|cx| {
                    set_agent_link(state::AgentLink::Unreachable { retrying: false }, cx);
                });
            }
            ipc::GuiUpdate::OutdatedGui => {
                cx.update(|cx| set_agent_link(state::AgentLink::OutdatedGui, cx));
            }
            ipc::GuiUpdate::LightCommandResult {
                key,
                request_id,
                command,
                result,
            } => {
                cx.update(|cx| {
                    AppState::apply(cx, |state| {
                        state.apply_light_command_result(key, request_id, command, result)
                    });
                });
            }
            ipc::GuiUpdate::DisableKeysWriteResult { context, result } => cx.update(|cx| {
                AppState::apply(cx, |state| {
                    state.apply_disable_keys_write_result(context, result)
                });
            }),
            ipc::GuiUpdate::PairingUndeliverable(failure) => {
                cx.update(|cx| windows::add_device::apply_undeliverable(cx, failure));
            }
            ipc::GuiUpdate::PairingCancelled => {
                cx.update(windows::add_device::apply_cancelled);
            }
            ipc::GuiUpdate::FlowPairingRefused(refusal) => cx.update(|cx| {
                AppState::apply(cx, |state| state.apply_flow_pairing_refusal(refusal));
            }),
            ipc::GuiUpdate::ConfigLoadResult { result } => {
                cx.update(|cx| apply_config_load(result, cx));
            }
            ipc::GuiUpdate::ConfigReloadResult { context, result } => {
                cx.update(|cx| apply_saved_config_reload(context, result, cx));
            }
            ipc::GuiUpdate::DpiWritten {
                key,
                write,
                dpi,
                result,
            } => {
                cx.update(|cx| {
                    AppState::apply(cx, |state| {
                        state.apply_dpi_written(&key, write, dpi, result)
                    });
                });
            }
            ipc::GuiUpdate::FnLockWritten { key, result } => {
                cx.update(|cx| {
                    AppState::apply(cx, |state| state.apply_fn_lock_written(&key, result));
                });
            }
            ipc::GuiUpdate::ReportRateWritten { key, route, result } => {
                cx.update(|cx| {
                    AppState::apply(cx, |state| {
                        state.apply_report_rate_written(&key, &route, result)
                    });
                });
            }
            ipc::GuiUpdate::PointerSpeedWritten { key, result } => {
                cx.update(|cx| {
                    AppState::apply(cx, |state| state.apply_pointer_speed_written(&key, result));
                });
            }
            ipc::GuiUpdate::SidetoneWritten { key, result } => {
                cx.update(|cx| {
                    AppState::apply(cx, |state| state.apply_sidetone_written(&key, result));
                });
            }
            ipc::GuiUpdate::ForceSensingWritten {
                key,
                write,
                force,
                result,
            } => {
                cx.update(|cx| {
                    AppState::apply(cx, |state| {
                        state.apply_force_sensing_written(&key, write, force, result)
                    });
                });
            }
            ipc::GuiUpdate::BacklightWritten {
                key,
                route,
                write,
                result,
            } => {
                cx.update(|cx| {
                    AppState::apply(cx, |state| {
                        state.apply_backlight_written(&key, &route, write, result)
                    });
                });
            }
            ipc::GuiUpdate::EasySwitchHostRenamed {
                key,
                route,
                write,
                result,
            } => {
                cx.update(|cx| {
                    AppState::apply(cx, |state| {
                        state.apply_easy_switch_host_renamed(&key, &route, write, result)
                    });
                });
            }
            ipc::GuiUpdate::DeviceUnpaired {
                route,
                intent,
                result,
            } => {
                cx.update(|cx| {
                    AppState::apply(cx, |state| state.apply_unpaired(&route, intent, result));
                });
            }
        }
    }

    /// Merge one agent snapshot plus the locally enumerated camera set into the
    /// UI state, then offer the result to the background asset sync.
    ///
    /// Called from two places on purpose. The agent tells us when *its* half of
    /// the device list changed; cameras are UVC rather than HID++, so they
    /// never come over IPC and the UI scans for them itself — but they feed the
    /// same merge, so a camera hotplug has to be able to drive it with the last
    /// known snapshot.
    fn apply_snapshot(&mut self, snapshot: &AgentSnapshot, cx: &AsyncApp) {
        cx.update(|cx| {
            windows::add_device::apply_state(cx, snapshot.pairing.clone());
        });
        cx.update(|cx| {
            let changes = AppState::update(cx, |state, cx| {
                let changes = state.apply_agent_snapshot(snapshot, &self.resolver, &self.cams);
                changes.events.clone().emit(cx);
                changes
            });
            #[cfg(target_os = "macos")]
            crate::platform::permission_guide::dismiss_once_granted(&snapshot.status, cx);
            // A reconnect can drop an in-flight reply without changing the
            // inventory. Retry any cache entry that the reply lifecycle reset
            // to Unknown on every completed snapshot; resolved entries no-op.
            if changes.inventory_ready {
                AppState::load_current_device_reads(cx);
            }
            if changes.inventory_changed() {
                app::menu::rebuild(cx);
            }
            self.deeplinks.retry(cx);
        });
    }

    /// Re-enumerate cameras and, when the set changed, re-run the merge with
    /// the agent's last snapshot.
    async fn rescan_cameras(&mut self, cx: &AsyncApp) {
        // Nothing to show it to. The app runs from the menu bar with every
        // window closed, and this scan is the only work left that is not driven
        // by an agent change — so idling in the tray should cost nothing. The
        // first tick after a window opens picks up whatever changed.
        if cx.update(|cx| cx.windows().is_empty()) {
            return;
        }
        // Off the UI thread: AVFoundation discovery is far too slow for the
        // render path.
        let scanned = cx
            .background_executor()
            .spawn(async { openlogi_camera::enumerate_cameras() })
            .await;
        // An empty scan gets a two-tick grace before it evicts anything: a USB
        // control seize (e.g. another process's CLI) blinks the camera out of
        // discovery for a moment, and one blink must not tear down the card —
        // or the detail page — the user is looking at.
        if scanned.is_empty() && !self.cams.is_empty() && self.camera_misses < 2 {
            self.camera_misses += 1;
            return;
        }
        self.camera_misses = 0;
        if scanned == self.cams {
            return;
        }
        self.cams = scanned;
        // Taken and put back rather than borrowed: the merge needs the rest of
        // `self` mutably, and cloning a snapshot copies the whole device list.
        if let Some(snapshot) = self.snapshot.take() {
            self.apply_snapshot(&snapshot, cx);
            self.snapshot = Some(snapshot);
        }
    }
}

/// Defaults for device reads that set no options of their own: a value stays
/// fresh for the half hour a session typically lasts, and outlives a device
/// unplugging so a reconnect is a cache hit.
fn swr_defaults() -> swr_core::QueryOptions {
    swr_core::QueryOptions {
        stale_time: Duration::from_mins(30),
        gc_time: Duration::from_hours(1),
        refresh_interval: None,
        ..swr_core::QueryOptions::default()
    }
}

/// Update [`AppState`]'s agent link, refreshing the windows only when it
/// actually changed (the IPC client may repeat a notice across reconnect
/// episodes).
fn set_agent_link(link: state::AgentLink, cx: &mut gpui::App) {
    AppState::apply(cx, |state| state.set_agent_link(link));
}
