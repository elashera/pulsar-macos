//! Updates settings page.
//!
//! Pulsar ships with update checks and external release links disabled in this
//! forked desktop flow.

use super::{App, Entity, IconName, ParentElement, SettingGroup, SettingItem, SettingPage, Updater, div};
use crate::ui::theme::Typography as _;
use gpui::Styled as _;

/// The Updates page stays present so existing navigation does not drift, but
/// the update engine is intentionally disabled in this build.
pub(super) fn updates_page(_updater: Entity<Updater>) -> SettingPage {
    let notice = SettingGroup::new().item(SettingItem::render(|_, _, cx: &mut App| {
        let pal = crate::ui::theme::palette(cx);
        div()
            .text_body()
            .text_color(pal.text_muted)
            .child("Updates and external release links are disabled in this Pulsar build.")
    }));

    SettingPage::new(tr!("updates.updates"))
        .icon(IconName::ArrowDown)
        .resettable(false)
        .description("No automatic update checks, downloads, or release links.")
        .group(notice)
}
