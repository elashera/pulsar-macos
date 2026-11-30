//! About settings page.

use super::{
    App, Button, ButtonVariants, ClipboardItem, Entity, FontWeight, IconName, ParentElement,
    SettingGroup, SettingItem, SettingPage, SettingsView, SharedString, Sizable, Styled, div,
    h_flex, img, px, v_flex,
};
use crate::app::menu::open_config_folder;
use crate::ui::theme::Typography as _;

/// The About page: a hero card with the build identity, the local diagnostics
/// copy action, the on-disk config location, and a trademark disclaimer.
pub(super) fn about_page(view: Entity<SettingsView>, copied: bool) -> SettingPage {
    let hero = SettingGroup::new().item(SettingItem::render(move |_, _, cx| {
        about_hero(&view, copied, cx)
    }));
    let config = SettingGroup::new().item(SettingItem::render(move |_, _, cx| about_config(cx)));
    let footer = SettingGroup::new().item(SettingItem::render(move |_, _, cx| {
        let pal = crate::ui::theme::palette(cx);
        div()
            .text_caption()
            .text_color(pal.text_muted)
            .child(tr!("about.trademark_notice"))
    }));
    SettingPage::new(tr!("about.about"))
        .icon(IconName::Info)
        .resettable(false)
        .description(tr!("about.about_tagline"))
        .group(hero)
        .group(config)
        .group(footer)
}

/// The About hero row: logo, product name, build version, and local
/// diagnostics copy action. External links stay intentionally absent.
fn about_hero(view: &Entity<SettingsView>, copied: bool, cx: &mut App) -> gpui::Div {
    let pal = crate::ui::theme::palette(cx);
    let diag_label = if copied {
        tr!("common.copied")
    } else {
        tr!("about.copy_diagnostics")
    };
    h_flex()
        .w_full()
        .items_start()
        .gap_3()
        .child(
            img(crate::app_assets::LOGO)
                .w(px(96.))
                .h(px(96.))
                .flex_shrink_0(),
        )
        .child(
            v_flex()
                .min_w_0()
                .flex_1()
                .gap_2()
                .child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_heading().child("Pulsar"))
                        .child(
                            div()
                                .text_body()
                                .text_color(pal.text_muted)
                                .child(env!("CARGO_PKG_VERSION")),
                        ),
                )
                .child(
                    div()
                        .text_caption()
                        .text_color(pal.text_muted)
                        .child("Local build with outbound links and update surfaces removed."),
                )
                .child(copy_diagnostics_action(view, diag_label, cx)),
        )
}

fn copy_diagnostics_action(
    view: &Entity<SettingsView>,
    label: SharedString,
    _cx: &App,
) -> gpui::Div {
    let view = view.clone();

    h_flex().flex_none().child(
        Button::new("about-copy-diagnostics")
            .ghost()
            .small()
            .flex_none()
            .min_w(gpui::rems(8.5))
            .icon(IconName::Copy)
            .label(label)
            .on_click(move |_, _, cx| {
                let report = crate::services::diagnostics::collect(cx).to_markdown();
                cx.write_to_clipboard(ClipboardItem::new_string(report));
                view.update(cx, |this, cx| {
                    this.copied = true;
                    this.copied_gen = this.copied_gen.wrapping_add(1);
                    let generation = this.copied_gen;
                    cx.notify();
                    cx.spawn(async move |handle, cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_secs(2))
                            .await;
                        handle
                            .update(cx, |this, cx| {
                                if this.copied_gen == generation {
                                    this.copied = false;
                                    cx.notify();
                                }
                            })
                            .ok();
                    })
                    .detach();
                });
            }),
    )
}

/// The config-file location row with a reveal-in-file-manager button.
fn about_config(cx: &App) -> gpui::Div {
    let pal = crate::ui::theme::palette(cx);
    let path = openlogi_core::paths::config_path()
        .map_or_else(|_| String::new(), |p| p.display().to_string());

    h_flex()
        .w_full()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            v_flex()
                .gap_1()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(openlogi_core::paths::CONFIG_FILE),
                )
                .child(
                    div()
                        .text_caption()
                        .text_color(pal.text_muted)
                        .truncate()
                        .child(path),
                ),
        )
        .child(
            div().flex_shrink_0().child(
                Button::new("about-reveal-config")
                    .outline()
                    .label(tr!("about.show_in_file_manager"))
                    .on_click(|_, _, cx| open_config_folder(cx)),
            ),
        )
}
