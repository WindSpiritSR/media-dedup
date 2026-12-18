use gpui_kit::{
    component::{ActiveTheme as _, Icon, IconName, Sizable as _},
    prelude::FluentBuilder,
    *,
};
use rust_i18n::t;

use crate::app::MediaDedupApp;
use crate::constants::APP_VERSION;
use crate::state::{AppScreen, ThemeMode};
use crate::theme::ThemeColors;
use crate::ui::status_dot;

pub fn render_title_bar(
    app: &mut MediaDedupApp,
    colors: &ThemeColors,
    cx: &mut Context<MediaDedupApp>,
) -> impl IntoElement {
    let runtime_ready = app.runtime_report.is_ready_for_detection();
    let theme_icon = match app.settings.theme {
        ThemeMode::Dark => IconName::Moon,
        ThemeMode::Light => IconName::Sun,
    };
    let sub_title = match app.screen {
        AppScreen::Workflow => None,
        AppScreen::Tasks => Some(t!("nav.tasks").to_string()),
        AppScreen::Settings => Some(t!("nav.settings").to_string()),
    };
    let ui_font = cx.theme().font_family.clone();

    div()
        .id("app-title-bar")
        .flex()
        .items_center()
        .w_full()
        .h(px(40.0))
        .pl(px(14.0))
        .bg(colors.titlebar_bg)
        .border_b_1()
        .border_color(colors.border)
        .font_family(ui_font)
        .child(
            div()
                .id("hdr-brand")
                .cursor_pointer()
                .flex()
                .items_center()
                .gap(px(10.0))
                .flex_shrink_0()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.screen = AppScreen::Workflow;
                    this.lang_menu_open = false;
                    this.theme_menu_open = false;
                    cx.notify();
                }))
                .child(
                    div()
                        .w(px(18.0))
                        .h(px(18.0))
                        .rounded(px(5.0))
                        .bg(colors.accent)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(0xffffff))
                        .child("M"),
                )
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.text)
                                .whitespace_nowrap()
                                .child("MediaDedup"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.text_subtle)
                                .whitespace_nowrap()
                                .child(format!("v{APP_VERSION}")),
                        ),
                )
                .when_some(sub_title, |el, sub| {
                    el.child(div().text_xs().text_color(colors.text_subtle).child("/"))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors.text_muted)
                                .whitespace_nowrap()
                                .child(sub),
                        )
                }),
        )
        .child(
            div()
                .id("titlebar-drag-spacer")
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .pr(px(10.0))
                .flex_shrink_0()
                .child(header_chip(
                    "hdr-runtime",
                    if runtime_ready {
                        format!("{} · {}", t!("nav.runtime"), t!("runtime.ready"))
                    } else {
                        format!("{} · {}", t!("nav.runtime"), t!("runtime.missing"))
                    },
                    Some(if runtime_ready {
                        colors.keep
                    } else {
                        colors.warning
                    }),
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.lang_menu_open = false;
                        this.theme_menu_open = false;
                        this.runtime_modal_open = !this.runtime_modal_open;
                        cx.notify();
                    }),
                ))
                .child(header_icon_btn(
                    "hdr-lang",
                    IconName::Globe,
                    app.lang_menu_open,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.theme_menu_open = false;
                        this.lang_menu_open = !this.lang_menu_open;
                        cx.notify();
                    }),
                ))
                .child(header_icon_btn(
                    "hdr-theme",
                    theme_icon,
                    app.theme_menu_open,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.lang_menu_open = false;
                        this.theme_menu_open = !this.theme_menu_open;
                        cx.notify();
                    }),
                ))
                .child(header_icon_btn(
                    "hdr-settings",
                    IconName::Settings,
                    app.screen == AppScreen::Settings,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.lang_menu_open = false;
                        this.theme_menu_open = false;
                        this.screen = if this.screen == AppScreen::Settings {
                            AppScreen::Workflow
                        } else {
                            AppScreen::Settings
                        };
                        cx.notify();
                    }),
                )),
        )
        .child(render_window_controls(colors))
}

fn render_window_controls(colors: &ThemeColors) -> impl IntoElement {
    let hover_bg = colors.surface_hover;
    let active_bg = colors.surface_alt;
    let close_hover_bg = colors.danger;
    let text_color = colors.text_muted;
    let text_hover = colors.text;

    div()
        .flex()
        .items_center()
        .h_full()
        .flex_shrink_0()
        .child(
            div()
                .id("win-min")
                .flex()
                .items_center()
                .justify_center()
                .w(px(36.0))
                .h_full()
                .text_color(text_color)
                .hover(move |s| s.bg(hover_bg).text_color(text_hover))
                .active(move |s| s.bg(active_bg))
                .window_control_area(WindowControlArea::Min)
                .when(cfg!(target_os = "linux"), |el| {
                    el.on_click(|_, window, _| window.minimize_window())
                })
                .child(Icon::new(IconName::WindowMinimize).small()),
        )
        .child(
            div()
                .id("win-max")
                .flex()
                .items_center()
                .justify_center()
                .w(px(36.0))
                .h_full()
                .text_color(text_color)
                .hover(move |s| s.bg(hover_bg).text_color(text_hover))
                .active(move |s| s.bg(active_bg))
                .window_control_area(WindowControlArea::Max)
                .when(cfg!(target_os = "linux"), |el| {
                    el.on_click(|_, window, _| window.zoom_window())
                })
                .child(Icon::new(IconName::WindowMaximize).small()),
        )
        .child(
            div()
                .id("win-close")
                .flex()
                .items_center()
                .justify_center()
                .w(px(36.0))
                .h_full()
                .text_color(text_color)
                .hover(move |s| s.bg(close_hover_bg).text_color(rgb(0xffffff)))
                .active(move |s| s.bg(close_hover_bg).text_color(rgb(0xffffff)))
                .window_control_area(WindowControlArea::Close)
                .when(cfg!(target_os = "linux"), |el| {
                    el.on_click(|_, window, _| window.remove_window())
                })
                .child(Icon::new(IconName::WindowClose).small()),
        )
}

fn header_chip(
    id: &'static str,
    label: impl Into<SharedString>,
    dot: Option<Rgba>,
    colors: &ThemeColors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = colors.surface_hover;
    let active_bg = colors.surface_alt;
    let mut el = div()
        .id(id)
        .cursor_pointer()
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap(px(6.0))
        .px(px(12.0))
        .h(px(28.0))
        .rounded(px(6.0))
        .bg(colors.surface)
        .border_1()
        .border_color(colors.border)
        .text_xs()
        .text_color(colors.text_muted)
        .hover(move |s| s.bg(hover_bg))
        .active(move |s| s.bg(active_bg))
        .on_click(on_click);

    if let Some(dot_color) = dot {
        el = el.child(status_dot(dot_color));
    }

    el.child(
        div()
            .whitespace_nowrap()
            .flex_shrink_0()
            .child(label.into()),
    )
}

fn header_icon_btn(
    id: &'static str,
    icon: IconName,
    active: bool,
    colors: &ThemeColors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = if active {
        colors.accent_bg
    } else {
        colors.surface_hover
    };
    let active_bg = colors.surface_alt;
    div()
        .id(id)
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .w(px(28.0))
        .h(px(28.0))
        .rounded(px(6.0))
        .bg(if active {
            colors.accent_bg
        } else {
            colors.surface
        })
        .border_1()
        .border_color(if active { colors.accent } else { colors.border })
        .text_color(if active {
            colors.accent
        } else {
            colors.text_muted
        })
        .hover(move |s| s.bg(hover_bg))
        .active(move |s| s.bg(active_bg))
        .on_click(on_click)
        .child(Icon::new(icon).small())
}
