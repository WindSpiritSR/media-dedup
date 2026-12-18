use gpui_kit::{prelude::FluentBuilder, *};

use crate::theme::{MONO_FONT, ThemeColors, UI_FONT};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AppButtonVariant {
    Primary,
    Secondary,
    Outline,
    Success,
    Danger,
}

pub fn app_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: AppButtonVariant,
    disabled: bool,
    colors: &ThemeColors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (bg, border, fg, hover_bg, hover_fg, active_bg) = match variant {
        AppButtonVariant::Primary => (
            colors.accent,
            colors.accent,
            rgb(0xffffff),
            rgba(0x2563ebff),
            rgb(0xffffff),
            rgba(0x1d4ed8ff),
        ),
        AppButtonVariant::Secondary => (
            colors.surface_alt,
            colors.border_strong,
            colors.text,
            colors.surface_hover,
            colors.text,
            colors.surface,
        ),
        AppButtonVariant::Outline => (
            colors.surface,
            colors.border_strong,
            colors.text_muted,
            colors.surface_hover,
            colors.text,
            colors.surface_alt,
        ),
        AppButtonVariant::Success => (
            colors.keep_bg,
            colors.keep,
            colors.keep,
            colors.keep_bg,
            colors.keep,
            colors.surface_alt,
        ),
        AppButtonVariant::Danger => (
            colors.danger_bg,
            colors.danger,
            colors.danger,
            colors.danger,
            rgb(0xffffff),
            colors.danger,
        ),
    };

    let mut el = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .flex_shrink_0()
        .px(px(14.0))
        .h(px(32.0))
        .rounded(px(7.0))
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_color(fg)
        .text_sm()
        .line_height(relative(1.2))
        .font_weight(FontWeight::MEDIUM)
        .font_family(UI_FONT)
        .whitespace_nowrap()
        .child(
            div()
                .flex()
                .items_center()
                .line_height(relative(1.2))
                .child(label.into()),
        );

    if disabled {
        el = el.opacity(0.55).cursor_default();
    } else {
        el = el
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
            .active(move |s| s.bg(active_bg))
            .on_mouse_down(MouseButton::Left, |_, window, _| {
                window.prevent_default();
            })
            .on_click(on_click);
    }

    el
}

pub fn card(colors: &ThemeColors) -> Div {
    div()
        .rounded(px(10.0))
        .bg(colors.surface)
        .border_1()
        .border_color(colors.border)
}

pub fn badge(label: impl Into<SharedString>, fg: Rgba, bg: Rgba) -> Div {
    div()
        .px(px(8.0))
        .py(px(2.0))
        .rounded(px(999.0))
        .bg(bg)
        .text_color(fg)
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .child(label.into())
}

pub fn mono_badge(label: impl Into<SharedString>, fg: Rgba, bg: Rgba) -> Div {
    badge(label, fg, bg).font_family(MONO_FONT)
}

pub fn status_dot(color: Rgba) -> Div {
    div()
        .w(px(7.0))
        .h(px(7.0))
        .flex_shrink_0()
        .rounded(px(999.0))
        .bg(color)
}

pub fn section_header(
    title: impl Into<SharedString>,
    subtitle: Option<SharedString>,
    colors: &ThemeColors,
) -> Div {
    let mut col = div().flex().flex_col().gap(px(2.0)).child(
        div()
            .text_lg()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text)
            .child(title.into()),
    );
    if let Some(sub) = subtitle {
        col = col.child(div().text_sm().text_color(colors.text_muted).child(sub));
    }
    col
}

pub fn segmented_option(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    colors: &ThemeColors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let hover_bg = if active {
        colors.accent_bg
    } else {
        colors.surface_hover
    };
    div()
        .id(id)
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(6.0))
        .cursor_pointer()
        .text_sm()
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .bg(if active {
            colors.accent_bg
        } else {
            colors.surface_alt
        })
        .border_1()
        .border_color(if active { colors.accent } else { colors.border })
        .text_color(if active {
            colors.accent
        } else {
            colors.text_muted
        })
        .hover(move |s| s.bg(hover_bg))
        .on_click(on_click)
        .child(label.into())
}

pub fn app_switch(
    id: impl Into<ElementId>,
    checked: bool,
    colors: &ThemeColors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let track_bg = if checked {
        colors.accent
    } else {
        colors.surface_alt
    };
    let track_border = if checked {
        colors.accent
    } else {
        colors.border_strong
    };
    let knob_bg = if checked {
        rgb(0xffffff)
    } else {
        colors.text_muted
    };

    div()
        .id(id)
        .cursor_pointer()
        .flex()
        .items_center()
        .w(px(38.0))
        .h(px(22.0))
        .p(px(2.0))
        .rounded(px(999.0))
        .bg(track_bg)
        .border_1()
        .border_color(track_border)
        .justify_end()
        .when(!checked, |el| el.justify_start())
        .on_mouse_down(MouseButton::Left, |_, window, _| {
            window.prevent_default();
        })
        .on_click(on_click)
        .child(div().w(px(16.0)).h(px(16.0)).rounded(px(999.0)).bg(knob_bg))
}

pub fn stat_card(
    title: impl Into<SharedString>,
    value: impl Into<SharedString>,
    _accent: Rgba,
    colors: &ThemeColors,
) -> Div {
    card(colors)
        .flex()
        .flex_col()
        .gap(px(6.0))
        .p(px(14.0))
        .flex_1()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_muted)
                .child(title.into()),
        )
        .child(
            div()
                .text_2xl()
                .font_weight(FontWeight::BOLD)
                .font_family(MONO_FONT)
                .text_color(colors.text)
                .child(value.into()),
        )
}
