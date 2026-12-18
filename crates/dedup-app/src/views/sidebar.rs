use gpui_kit::{prelude::FluentBuilder, *};
use rust_i18n::t;

use crate::app::MediaDedupApp;
use crate::state::AppScreen;
use crate::theme::{MONO_FONT, ThemeColors};
use crate::ui::{mono_badge, status_dot};

pub fn render_sidebar(
    app: &mut MediaDedupApp,
    colors: &ThemeColors,
    cx: &mut Context<MediaDedupApp>,
) -> impl IntoElement {
    let screen = app.screen;
    let task_count = app.tasks.len();
    let runtime_ready = app.runtime_report.is_ready_for_detection();
    let accel = app.runtime_report.accelerator_label;

    div()
        .flex()
        .flex_col()
        .justify_between()
        .w(px(216.0))
        .h_full()
        .p(px(12.0))
        .bg(colors.sidebar_bg)
        .border_r_1()
        .border_color(colors.border)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .px(px(10.0))
                        .pb(px(6.0))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_subtle)
                        .child("WORKSPACE"),
                )
                .child(sidebar_item(
                    "side-workflow",
                    t!("nav.workflow").to_string(),
                    "Ctrl+1",
                    None,
                    screen == AppScreen::Workflow,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.screen = AppScreen::Workflow;
                        cx.notify();
                    }),
                ))
                .child(sidebar_item(
                    "side-tasks",
                    t!("nav.tasks").to_string(),
                    "Ctrl+2",
                    (task_count > 0).then(|| task_count.to_string()),
                    screen == AppScreen::Tasks,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.screen = AppScreen::Tasks;
                        cx.notify();
                    }),
                ))
                .child(sidebar_item(
                    "side-settings",
                    t!("nav.settings").to_string(),
                    "Ctrl+3",
                    None,
                    screen == AppScreen::Settings,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.screen = AppScreen::Settings;
                        cx.notify();
                    }),
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .id("side-runtime-card")
                        .cursor_pointer()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .p(px(10.0))
                        .rounded(px(8.0))
                        .bg(colors.surface)
                        .border_1()
                        .border_color(if runtime_ready {
                            colors.border
                        } else {
                            colors.warning
                        })
                        .hover(|s| s.bg(colors.surface_hover))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.runtime_modal_open = !this.runtime_modal_open;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(status_dot(if runtime_ready {
                                            colors.keep
                                        } else {
                                            colors.warning
                                        }))
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(colors.text)
                                                .child(t!("nav.runtime").to_string()),
                                        ),
                                )
                                .child(mono_badge(
                                    if runtime_ready { "OK" } else { "SETUP" },
                                    if runtime_ready {
                                        colors.keep
                                    } else {
                                        colors.warning
                                    },
                                    if runtime_ready {
                                        colors.keep_bg
                                    } else {
                                        colors.warning_bg
                                    },
                                )),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_family(MONO_FONT)
                                .text_color(colors.text_muted)
                                .child(accel),
                        ),
                ),
        )
}

fn sidebar_item(
    id: &'static str,
    label: String,
    shortcut: &'static str,
    count_badge: Option<String>,
    active: bool,
    colors: &ThemeColors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = if active {
        colors.accent_bg
    } else {
        colors.surface_hover
    };

    div()
        .id(id)
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_between()
        .px(px(10.0))
        .py(px(8.0))
        .rounded(px(7.0))
        .bg(if active {
            colors.accent_bg
        } else {
            rgba(0x00000000)
        })
        .hover(move |s| s.bg(hover_bg))
        .on_click(on_click)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().w(px(3.0)).h(px(14.0)).rounded(px(2.0)).bg(if active {
                    colors.accent
                } else {
                    rgba(0x00000000)
                }))
                .child(
                    div()
                        .text_sm()
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if active {
                            colors.text
                        } else {
                            colors.text_muted
                        })
                        .child(label),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .when_some(count_badge, |el, count| {
                    el.child(mono_badge(count, colors.accent, colors.accent_bg))
                })
                .child(
                    div()
                        .text_xs()
                        .font_family(MONO_FONT)
                        .text_color(colors.text_subtle)
                        .child(shortcut),
                ),
        )
}
