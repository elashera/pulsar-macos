use std::sync::LazyLock;

use gpui::SharedString;
use openlogi_core::binding::{Action, ApplicationTarget};

const SOUND_SETTINGS_URL: &str = "x-apple.systempreferences:com.apple.Sound-Settings.extension";
const ACCESSIBILITY_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_Accessibility";
const BLUETOOTH_SETTINGS_URL: &str = "x-apple.systempreferences:com.apple.BluetoothSettings";
const MOUSE_SETTINGS_URL: &str = "x-apple.systempreferences:com.apple.Mouse-Settings.extension";
const MICROPHONE_PRIVACY_URL: &str =
    "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_Microphone";

static BASE_MOUSE_SYSTEM_ACTIONS: LazyLock<Vec<Action>> = LazyLock::new(|| {
    let mut actions = vec![Action::DpiShift];
    if cfg!(target_os = "macos") {
        actions.splice(
            0..0,
            [
                Action::ToggleMicrophoneMute,
                Action::MuteMicrophone,
                Action::UnmuteMicrophone,
                open_target(SOUND_SETTINGS_URL, "Sound Settings"),
                open_target(ACCESSIBILITY_SETTINGS_URL, "Accessibility Settings"),
                open_target(BLUETOOTH_SETTINGS_URL, "Bluetooth Settings"),
                open_target(MOUSE_SETTINGS_URL, "Mouse Settings"),
                open_target(MICROPHONE_PRIVACY_URL, "Microphone Privacy Settings"),
            ],
        );
    }
    actions
});

static BASE_MOUSE_SYSTEM_ACTIONS_WITH_GSHIFT: LazyLock<Vec<Action>> = LazyLock::new(|| {
    let mut actions = BASE_MOUSE_SYSTEM_ACTIONS.clone();
    actions.push(Action::GShift);
    actions
});

pub(crate) fn extra_mouse_actions(offer_gshift: bool) -> &'static [Action] {
    if offer_gshift {
        BASE_MOUSE_SYSTEM_ACTIONS_WITH_GSHIFT.as_slice()
    } else {
        BASE_MOUSE_SYSTEM_ACTIONS.as_slice()
    }
}

pub(crate) fn localized_label(action: &Action) -> Option<SharedString> {
    match action {
        Action::OpenApplication(target) if target.path() == SOUND_SETTINGS_URL => {
            Some(tr!("actions.open_sound_settings"))
        }
        Action::OpenApplication(target) if target.path() == ACCESSIBILITY_SETTINGS_URL => {
            Some(tr!("actions.open_accessibility_settings"))
        }
        Action::OpenApplication(target) if target.path() == BLUETOOTH_SETTINGS_URL => {
            Some(tr!("actions.open_bluetooth_settings"))
        }
        Action::OpenApplication(target) if target.path() == MOUSE_SETTINGS_URL => {
            Some(tr!("actions.open_mouse_settings"))
        }
        Action::OpenApplication(target) if target.path() == MICROPHONE_PRIVACY_URL => {
            Some(tr!("actions.open_microphone_privacy_settings"))
        }
        _ => None,
    }
}

pub(crate) fn icon_path(action: &Action) -> Option<&'static str> {
    match action {
        Action::OpenApplication(target)
            if target.path() == SOUND_SETTINGS_URL
                || target.path() == ACCESSIBILITY_SETTINGS_URL
                || target.path() == BLUETOOTH_SETTINGS_URL
                || target.path() == MOUSE_SETTINGS_URL
                || target.path() == MICROPHONE_PRIVACY_URL =>
        {
            Some("action-icons/settings.svg")
        }
        _ => None,
    }
}

#[expect(
    clippy::expect_used,
    reason = "every caller passes a constant target, which the tests construct"
)]
fn open_target(path: &str, display_name: &str) -> Action {
    Action::OpenApplication(
        ApplicationTarget::new(path, display_name).expect("static system target must be valid"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::binding_editor::action_icon_path;
    use crate::services::i18n::LOCALE_LOCK;
    use crate::ui::action::localized_action_label;

    #[test]
    fn extra_mouse_actions_include_system_targets_and_mic_actions() {
        let actions = extra_mouse_actions(false);
        assert!(actions.contains(&Action::ToggleMicrophoneMute));
        assert!(actions.iter().any(|action| matches!(action, Action::OpenApplication(target) if target.path() == SOUND_SETTINGS_URL)));
        assert!(
            actions
                .iter()
                .any(|action| matches!(action, Action::DpiShift))
        );
        assert!(
            !actions
                .iter()
                .any(|action| matches!(action, Action::GShift))
        );
    }

    #[test]
    fn gshift_variant_is_only_offered_when_requested() {
        assert!(
            extra_mouse_actions(true)
                .iter()
                .any(|action| matches!(action, Action::GShift))
        );
    }

    #[test]
    fn built_in_system_actions_use_custom_labels_and_icons() {
        let _locale = LOCALE_LOCK.lock().unwrap();
        rust_i18n::set_locale("en");

        let cases = [
            (
                open_target(SOUND_SETTINGS_URL, "Sound Settings"),
                "Open Sound Settings",
                "action-icons/settings.svg",
            ),
            (
                open_target(ACCESSIBILITY_SETTINGS_URL, "Accessibility Settings"),
                "Open Accessibility Settings",
                "action-icons/settings.svg",
            ),
        ];

        for (action, expected_label, expected_icon) in cases {
            assert_eq!(localized_action_label(&action).to_string(), expected_label);
            assert_eq!(action_icon_path(&action), expected_icon);
        }
    }
}
