use dedup_core::DeleteMode;
use gpui_kit::{prelude::FluentBuilder, *};
use rust_i18n::t;

use crate::app::MediaDedupApp;
use crate::constants::APP_VERSION;
use crate::state::{AppScreen, LanguageCode, MirrorPreset, ThemeMode};
use crate::theme::ThemeColors;
use crate::ui::{
    AppButtonVariant, app_button, app_switch, card, mono_badge, section_header, segmented_option,
};
use crate::updater::UpdateStatus;

pub fn render_settings_view(
    app: &mut MediaDedupApp,
    colors: &ThemeColors,
    cx: &mut Context<MediaDedupApp>,
) -> impl IntoElement {
    let lang = app.settings.language;
    let theme = app.settings.theme;
    let delete_mode = app.settings.delete_mode;
    let mirror = app.settings.mirror_preset;
    let auto_check_update = app.settings.auto_check_update;
    let auto_update = app.settings.auto_update;
    let update_status = app.update_status.clone();

    div()
        .id("settings-scroll")
        .flex()
        .flex_col()
        .gap(px(16.0))
        .size_full()
        .overflow_y_scroll()
        .p(px(20.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(section_header(
                    t!("settings.title").to_string(),
                    Some("外观主题、界面语言、文件清理安全策略与下载镜像配置".into()),
                    colors,
                ))
                .child(app_button(
                    "btn-settings-back",
                    "返回",
                    AppButtonVariant::Outline,
                    false,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.screen = AppScreen::Workflow;
                        cx.notify();
                    }),
                )),
        )
        .child(
            card(colors)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .p(px(16.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_subtle)
                        .child("APPEARANCE & LANGUAGE"),
                )
                .child(setting_row(
                    t!("settings.language").to_string(),
                    "切换界面显示语言（即时生效）",
                    colors,
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(segmented_option(
                            "set-lang-zh",
                            "中文",
                            lang == LanguageCode::Zh,
                            colors,
                            cx.listener(|this, _, _, cx| {
                                this.set_language(LanguageCode::Zh);
                                cx.notify();
                            }),
                        ))
                        .child(segmented_option(
                            "set-lang-en",
                            "English",
                            lang == LanguageCode::En,
                            colors,
                            cx.listener(|this, _, _, cx| {
                                this.set_language(LanguageCode::En);
                                cx.notify();
                            }),
                        )),
                ))
                .child(setting_row(
                    t!("settings.theme").to_string(),
                    "配合 Windows 11 Mica 云母背景的深浅色主题",
                    colors,
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(segmented_option(
                            "set-theme-dark",
                            "Dark",
                            theme == ThemeMode::Dark,
                            colors,
                            cx.listener(|this, _, _, cx| {
                                this.set_theme(ThemeMode::Dark, cx);
                                cx.notify();
                            }),
                        ))
                        .child(segmented_option(
                            "set-theme-light",
                            "Light",
                            theme == ThemeMode::Light,
                            colors,
                            cx.listener(|this, _, _, cx| {
                                this.set_theme(ThemeMode::Light, cx);
                                cx.notify();
                            }),
                        )),
                )),
        )
        .child(
            card(colors)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .p(px(16.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_subtle)
                        .child("SAFETY & NETWORK"),
                )
                .child(setting_row(
                    t!("settings.delete_mode").to_string(),
                    "建议默认使用「移入回收站」以便误删时恢复",
                    colors,
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(segmented_option(
                            "set-del-trash",
                            "移入回收站",
                            delete_mode == DeleteMode::Trash,
                            colors,
                            cx.listener(|this, _, _, cx| {
                                this.settings.delete_mode = DeleteMode::Trash;
                                this.persist_settings();
                                cx.notify();
                            }),
                        ))
                        .child(segmented_option(
                            "set-del-perm",
                            "永久删除",
                            delete_mode == DeleteMode::Permanent,
                            colors,
                            cx.listener(|this, _, _, cx| {
                                this.settings.delete_mode = DeleteMode::Permanent;
                                this.persist_settings();
                                cx.notify();
                            }),
                        )),
                ))
                .child(setting_row(
                    "下载镜像源 (FFmpeg / 模型)".to_string(),
                    "用于下载运行时依赖与 ONNX 视觉模型",
                    colors,
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(segmented_option(
                            "set-mirror-official",
                            "官方源",
                            mirror == MirrorPreset::Official,
                            colors,
                            cx.listener(|this, _, _, cx| {
                                this.settings.mirror_preset = MirrorPreset::Official;
                                this.persist_settings();
                                cx.notify();
                            }),
                        ))
                        .child(segmented_option(
                            "set-mirror-cn",
                            "国内镜像",
                            mirror == MirrorPreset::CnMirror,
                            colors,
                            cx.listener(|this, _, _, cx| {
                                this.settings.mirror_preset = MirrorPreset::CnMirror;
                                this.persist_settings();
                                cx.notify();
                            }),
                        )),
                )),
        )
        .child(render_version_card(
            auto_check_update,
            auto_update,
            &update_status,
            colors,
            cx,
        ))
}

fn render_version_card(
    auto_check_update: bool,
    auto_update: bool,
    update_status: &UpdateStatus,
    colors: &ThemeColors,
    cx: &mut Context<MediaDedupApp>,
) -> impl IntoElement {
    let is_busy = matches!(
        update_status,
        UpdateStatus::Checking
            | UpdateStatus::Downloading { .. }
            | UpdateStatus::LaunchingInstaller(_)
    );

    let (status_text, status_color) = match update_status {
        UpdateStatus::Idle => (String::new(), colors.text_muted),
        UpdateStatus::Checking => (
            t!("settings.checking_update").to_string(),
            colors.text_muted,
        ),
        UpdateStatus::UpToDate => (t!("settings.up_to_date").to_string(), colors.keep),
        UpdateStatus::Available(info) => (
            t!("settings.update_available", version = info.version.as_str()).to_string(),
            colors.accent,
        ),
        UpdateStatus::Downloading {
            version,
            downloaded,
            total,
        } => {
            let progress = match total {
                Some(t) if *t > 0 => format!("{}%", (*downloaded * 100) / *t),
                _ => format!("{:.1} MB", *downloaded as f64 / (1024.0 * 1024.0)),
            };
            (
                format!("正在下载 v{version} ({progress})..."),
                colors.accent,
            )
        }
        UpdateStatus::LaunchingInstaller(version) => {
            (format!("正在启动 v{version} 安装程序..."), colors.keep)
        }
        UpdateStatus::Error(err) => (format!("检查失败: {err}"), colors.danger),
    };

    let available_info = match update_status {
        UpdateStatus::Available(info) => Some(info.clone()),
        _ => None,
    };

    let check_btn_label = if matches!(update_status, UpdateStatus::Checking) {
        t!("settings.checking_update").to_string()
    } else {
        t!("settings.check_update").to_string()
    };

    card(colors)
        .flex()
        .flex_col()
        .gap(px(10.0))
        .p(px(16.0))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_subtle)
                .child(t!("settings.version_section").to_string().to_uppercase()),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.0))
                .p(px(12.0))
                .rounded(px(8.0))
                .bg(colors.surface_alt)
                .border_1()
                .border_color(colors.border)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(colors.text)
                                        .child(t!("settings.current_version").to_string()),
                                )
                                .child(mono_badge(
                                    format!("v{APP_VERSION}"),
                                    colors.accent,
                                    colors.accent_bg,
                                )),
                        )
                        .when(!status_text.is_empty(), |el| {
                            el.child(div().text_xs().text_color(status_color).child(status_text))
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .when_some(available_info, |el, info| {
                            el.child(app_button(
                                "btn-install-update",
                                t!("settings.install_update").to_string(),
                                AppButtonVariant::Primary,
                                is_busy,
                                colors,
                                cx.listener(move |this, _, _, cx| {
                                    this.download_and_install_update(info.clone(), cx);
                                    cx.notify();
                                }),
                            ))
                        })
                        .child(app_button(
                            "btn-check-update",
                            check_btn_label,
                            AppButtonVariant::Secondary,
                            is_busy,
                            colors,
                            cx.listener(|this, _, _, cx| {
                                this.check_updates(false, cx);
                                cx.notify();
                            }),
                        )),
                ),
        )
        .child(setting_row(
            t!("settings.auto_check_update").to_string(),
            t!("settings.auto_check_update_desc").to_string(),
            colors,
            app_switch(
                "switch-auto-check-update",
                auto_check_update,
                colors,
                cx.listener(|this, _, _, cx| {
                    this.settings.auto_check_update = !this.settings.auto_check_update;
                    this.persist_settings();
                    cx.notify();
                }),
            ),
        ))
        .child(setting_row(
            t!("settings.auto_update").to_string(),
            t!("settings.auto_update_desc").to_string(),
            colors,
            app_switch(
                "switch-auto-update",
                auto_update,
                colors,
                cx.listener(|this, _, _, cx| {
                    this.settings.auto_update = !this.settings.auto_update;
                    this.persist_settings();
                    if this.settings.auto_update
                        && let UpdateStatus::Available(info) = this.update_status.clone()
                    {
                        this.download_and_install_update(info, cx);
                    }
                    cx.notify();
                }),
            ),
        ))
}

fn setting_row(
    title: String,
    desc: impl Into<SharedString>,
    colors: &ThemeColors,
    control: impl IntoElement,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .p(px(12.0))
        .rounded(px(8.0))
        .bg(colors.surface_alt)
        .border_1()
        .border_color(colors.border)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text)
                        .child(title),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.text_muted)
                        .child(desc.into()),
                ),
        )
        .child(control)
}
