//! Single-key assignment on a compact Mac keyboard. A click only edits the
//! dialog draft. Save uses the same binding target as the action inspector.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _, Window, div, px,
    relative,
};
use gpui_kit::component::{Disableable as _, Selectable as _, WindowExt as _, h_flex, v_flex};
use openlogi_core::binding::Action;

use super::inspector::ShortcutMode;
use crate::features::binding_editor::PickFn;
use crate::state::{AppState, DeviceRecord};
use crate::ui::components::{control_button, save_cancel_footer};
use crate::ui::theme::{self, SelectableStyle as _, Typography as _};
use gpui::prelude::FluentBuilder as _;

// The ASCII legends follow the shortcut vocabulary; macOS maps printable
// characters to the active input source when posting them.
const ROWS: &[&[&str]] = &[
    &[
        "Escape", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
    ],
    &[
        "`",
        "1",
        "2",
        "3",
        "4",
        "5",
        "6",
        "7",
        "8",
        "9",
        "0",
        "-",
        "=",
        "Backspace",
    ],
    &[
        "Tab", "Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P", "[", "]", "\\",
    ],
    &[
        "Caps Lock",
        "A",
        "S",
        "D",
        "F",
        "G",
        "H",
        "J",
        "K",
        "L",
        ";",
        "'",
        "Enter",
    ],
    &[
        "Shift", "Z", "X", "C", "V", "B", "N", "M", ",", ".", "/", "Shift",
    ],
    &[
        "fn", "Ctrl", "Option", "Cmd", "Space", "Cmd", "Option", "Left", "Up", "Down", "Right",
    ],
];

fn legend(key: &'static str) -> &'static str {
    match key {
        "Escape" => "esc",
        "Backspace" => "⌫",
        "Enter" => "↵",
        "Tab" => "⇥",
        "Caps Lock" => "⇪",
        "Shift" => "⇧",
        "Ctrl" => "⌃",
        "Option" => "⌥ option",
        "Cmd" => "⌘ cmd",
        "Space" => "␣",
        "Left" => "←",
        "Up" => "↑",
        "Down" => "↓",
        "Right" => "→",
        key => key,
    }
}

fn width_units(key: &str) -> f32 {
    match key {
        "Space" => 4.4,
        "Shift" | "Enter" => 2.1,
        "Caps Lock" | "Backspace" | "Tab" => 1.55,
        "Cmd" | "Option" => 1.5,
        _ => 1.,
    }
}

#[derive(Clone, Copy, Default)]
struct Draft {
    key: Option<&'static str>,
    mode: ShortcutMode,
}

impl Draft {
    fn action(self) -> Option<Action> {
        self.mode.action(self.key?)
    }

    fn for_action(action: Option<&Action>) -> Self {
        for &key in ROWS.iter().flat_map(|row| row.iter()) {
            for mode in [ShortcutMode::Tap, ShortcutMode::Hold] {
                let draft = Self {
                    key: Some(key),
                    mode,
                };
                if action.is_some() && draft.action().as_ref() == action {
                    return draft;
                }
            }
        }
        Self::default()
    }
}

pub(super) fn picker_button(
    current: Option<&Action>,
    holds: bool,
    on_pick: &PickFn,
) -> impl IntoElement {
    let current = current.cloned();
    let on_pick = on_pick.clone();
    control_button("assign-key")
        .debug_selector(|| "assign-key".into())
        .w_full()
        .label(tr!("actions.choose_key"))
        .on_click(move |_, window, cx| {
            open(current.as_ref(), holds, &on_pick, window, cx);
        })
}

fn target(
    cx: &App,
) -> Option<(
    crate::state::DeviceKey,
    Option<String>,
    crate::state::BindingLayer,
)> {
    let state = AppState::try_read(cx)?;
    Some((
        state.current_record().map(DeviceRecord::device_key)?,
        state.editing_app().map(str::to_owned),
        state.binding_layer(),
    ))
}

/// The key caps. A click stages the key in `draft` and redraws the dialog.
fn keyboard(draft: &Rc<Cell<Draft>>, pal: theme::Palette) -> gpui::Div {
    let mut keyboard = v_flex()
        .p_2()
        .gap_1()
        .border_1()
        .border_color(pal.border)
        .rounded_lg();
    for (row_index, row) in ROWS.iter().enumerate() {
        let mut line = h_flex().w_full().gap_1();
        for (column, &key) in row.iter().enumerate() {
            if key == "Down" {
                continue;
            }
            let arrow = matches!(key, "Left" | "Right" | "Up");
            let cap = |key: &'static str| {
                let selected = draft.get().key == Some(key);
                let draft = draft.clone();
                control_button(format!("key-{row_index}-{column}-{key}"))
                    .debug_selector(move || format!("keyboard-key-{key}-{column}"))
                    .w_full()
                    .min_w_0()
                    .px_0()
                    .h(px(if arrow { 17. } else { 36. }))
                    .disabled(matches!(key, "Caps Lock" | "fn"))
                    .selected(selected)
                    .when(selected, |b| {
                        b.selected_border(true, pal).selected_fill(true)
                    })
                    .label(legend(key))
                    .tooltip(key)
                    .on_click(move |_, window, _| {
                        draft.set(Draft {
                            key: Some(key),
                            ..draft.get()
                        });
                        window.refresh();
                    })
            };
            let column = v_flex()
                .h(px(36.))
                .justify_end()
                .flex_basis(relative(width_units(key) / 17.))
                .flex_grow(1.)
                .min_w_0();
            line = line.child(if key == "Up" {
                column.justify_between().child(cap("Up")).child(cap("Down"))
            } else {
                column.child(cap(key))
            });
        }
        keyboard = keyboard.child(line);
    }
    keyboard
}

fn open(
    current: Option<&Action>,
    holds: bool,
    on_pick: &PickFn,
    window: &mut Window,
    cx: &mut App,
) {
    let mut initial = Draft::for_action(current);
    if !holds {
        initial.mode = ShortcutMode::Tap;
    }
    let draft = Rc::new(Cell::new(initial));
    let on_pick = on_pick.clone();
    let original_target = target(cx);
    window.open_dialog(cx, move |dialog, window, cx| {
        let pal = theme::palette(cx);
        let value = draft.get();
        let width = (f32::from(window.viewport_size().width) - 32.).clamp(320., 760.);
        let keyboard = keyboard(&draft, pal);
        let mut mode_bar = h_flex().gap_2();
        for (mode, label) in [
            (ShortcutMode::Tap, tr!("actions.shortcut_tap")),
            (ShortcutMode::Hold, tr!("actions.shortcut_hold")),
        ] {
            let draft = draft.clone();
            let selected = value.mode == mode;
            mode_bar = mode_bar.child(
                control_button(format!("keyboard-{mode:?}"))
                    .debug_selector(move || format!("keyboard-{mode:?}"))
                    .label(label)
                    .disabled(mode == ShortcutMode::Hold && !holds)
                    .selected(selected)
                    .when(selected, |b| {
                        b.selected_border(true, pal).selected_fill(true)
                    })
                    .on_click(move |_, window, _| {
                        draft.set(Draft {
                            mode,
                            ..draft.get()
                        });
                        window.refresh();
                    }),
            );
        }
        let on_pick = on_pick.clone();
        let original_target = original_target.clone();
        dialog
            .w(px(width))
            .title(tr!("actions.choose_key"))
            .child(keyboard)
            .child(
                h_flex()
                    .justify_between()
                    .child(mode_bar)
                    .child(div().text_body().child(value.key.unwrap_or(""))),
            )
            .footer(save_cancel_footer())
            .on_ok(move |_, window, cx| {
                let Some(action) = value.action() else {
                    return false;
                };
                if original_target == target(cx) {
                    (on_pick)(action, window, cx);
                }
                true
            })
    });
}
