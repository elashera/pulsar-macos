//! View-owned identification. Leaving the workspace, switching devices,
//! cancellation and window closure all release the temporary capture.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use gpui_kit::component::Disableable as _;
use openlogi_ipc::{Identification, IdentifyButton};
use tokio::sync::{mpsc, oneshot};

use super::*;
use crate::services::ipc::{Command, IdentifyMouseButton};
use crate::ui::components::control_button;

struct Session {
    token: u64,
    commands: mpsc::UnboundedSender<Command>,
}

impl Session {
    fn request(&self, command: IdentifyButton) -> oneshot::Receiver<Identification> {
        let (reply, receiver) = oneshot::channel();
        let _ = self.commands.send(
            IdentifyMouseButton {
                token: self.token,
                command,
                reply,
            }
            .into(),
        );
        receiver
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        drop(self.request(IdentifyButton::Stop));
    }
}

impl MouseModelView {
    pub(super) fn identify_control(&self, hotspots: &[Hotspot], cx: &Context<Self>) -> gpui::Div {
        let available = AppState::try_read(cx)
            .and_then(AppState::current_record)
            .is_some_and(|device| device.is_online() && device.route.is_some());
        let view = cx.entity();
        let controls: Vec<_> = hotspots.iter().map(|h| h.id).collect();
        h_flex()
            .flex_wrap()
            .px_4()
            .pt_2()
            .gap_2()
            .child(
                control_button("identify-button")
                    .debug_selector(|| "identify-button".into())
                    .disabled(!available)
                    .label(if self.identification.is_some() {
                        tr!("common.cancel")
                    } else {
                        tr!("actions.identify_button")
                    })
                    .on_click(move |_, window, cx| {
                        view.update(cx, |view, cx| {
                            view.identify_message = None;
                            if view.identification.take().is_none() {
                                view.start_identification(controls.clone(), window, cx);
                            }
                            cx.notify();
                        });
                    }),
            )
            .children(
                self.identify_message
                    .map(|message| div().child(tr!(message))),
            )
    }

    fn start_identification(
        &mut self,
        controls: Vec<MouseControlId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let Some(key) = self.current_device_key.clone() else {
            return;
        };
        let Some(state) = AppState::try_read(cx) else {
            return;
        };
        let session = Session {
            token: (u64::from(std::process::id()) << 32)
                | u64::from(NEXT.fetch_add(1, Ordering::Relaxed)),
            commands: state.ipc_sender(),
        };
        self.identify_message = Some("actions.identify_preparing");
        self.mode = EditorMode::Idle;
        self.focus_handle.focus(window, cx);
        let handle = window.window_handle();
        self.identification = Some(cx.spawn(async move |view, cx| {
            let mut command = IdentifyButton::Start(key.to_string());
            loop {
                let result = session
                    .request(command)
                    .await
                    .unwrap_or(Identification::Ended);
                let waiting = handle
                    .update(cx, |_, window, cx| {
                        view.update(cx, |view, cx| {
                            let visible = window.is_window_active()
                                && view.focus_handle.contains_focused(window, cx)
                                && AppState::try_read(cx)
                                    .and_then(AppState::current_record)
                                    .is_some_and(|record| {
                                        record.device_key() == key && record.is_online()
                                    });
                            if visible
                                && matches!(
                                    result,
                                    Identification::Waiting | Identification::Preparing
                                )
                            {
                                let message = if result == Identification::Waiting {
                                    "actions.identify_wait"
                                } else {
                                    "actions.identify_preparing"
                                };
                                if view.identify_message != Some(message) {
                                    view.identify_message = Some(message);
                                    cx.notify();
                                }
                                return true;
                            }
                            view.identify_message = None;
                            if visible {
                                view.finish_identification(result, &controls);
                            }
                            view.identification = None;
                            cx.notify();
                            false
                        })
                        .unwrap_or(false)
                    })
                    .unwrap_or(false);
                if !waiting {
                    return;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                command = IdentifyButton::Poll;
            }
        }));
    }

    fn finish_identification(&mut self, result: Identification, controls: &[MouseControlId]) {
        if let Identification::Pressed(button) = result {
            let control = MouseControlId::from_active_button(button);
            if controls.contains(&control) {
                self.select(control);
            } else {
                self.identify_message = Some("actions.identify_unmapped");
            }
        } else {
            self.identify_message = Some("actions.identify_end");
        }
    }
}
