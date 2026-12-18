use gpui_kit::{
    component::{Icon, IconName, Sizable as _},
    prelude::FluentBuilder,
    *,
};
use rust_i18n::t;

use crate::app::MediaDedupApp;
use crate::runtime_check::{OrtVariant, ResourceSource};
use crate::theme::{MONO_FONT, ThemeColors, UI_FONT};
use crate::ui::{AppButtonVariant, app_button, badge, card, mono_badge, status_dot};

#[derive(Clone, Copy, PartialEq, Eq)]
enum InstalledAction {
    None,
    InstallLocal,
    Reinstall,
}

pub fn render_runtime_modal(
    app: &mut MediaDedupApp,
    colors: &ThemeColors,
    cx: &mut Context<MediaDedupApp>,
) -> impl IntoElement {
    let report = &app.runtime_report;
    let downloading = app.runtime_downloading;
    let active_target = app.runtime_downloading_target;
    let download_progress = app.runtime_download_progress;
    let status_msg = app.runtime_status_msg.clone();
    let ready_all = report.is_ready_for_detection();

    let ffmpeg_detail = if report.ffmpeg.available {
        format!(
            "{:?}{}",
            report.ffmpeg.source,
            report
                .ffmpeg
                .version
                .as_deref()
                .map(|v| format!(" · {v}"))
                .unwrap_or_default()
        )
    } else {
        t!("runtime.missing").to_string()
    };

    let ort_detail = if report.ort_lib.available {
        format!(
            "{:?}{}",
            report.ort_lib.source,
            report
                .ort_lib
                .version
                .as_deref()
                .map(|v| format!(" · {v}"))
                .unwrap_or_default()
        )
    } else {
        t!("runtime.missing").to_string()
    };

    let mut models_col = div().flex().flex_col().gap(px(8.0));
    for (idx, m) in report.models.iter().enumerate() {
        let filename = m.filename;
        let hf_subpath = m.hf_subpath;
        let available = m.available;
        let is_this_downloading = active_target == Some(filename);
        let state_text = if available {
            format!("{:.1} MB", m.size_bytes as f64 / 1_048_576.0)
        } else {
            format!("{} ({})", t!("runtime.missing"), m.path.display())
        };

        models_col = models_col.child(resource_row(
            ("dl-model", idx),
            m.name,
            state_text,
            available,
            InstalledAction::None,
            downloading,
            is_this_downloading,
            colors,
            cx.listener(move |this, _, _, cx| {
                this.start_model_download(filename, hf_subpath, cx);
                cx.notify();
            }),
        ));
    }

    let close_hover = colors.surface_hover;
    let close_active = colors.surface_alt;

    card(colors)
        .id("runtime-modal-card")
        .flex()
        .flex_col()
        .gap(px(14.0))
        .p(px(22.0))
        .w(px(700.0))
        .max_w(px(760.0))
        .border_color(colors.border_strong)
        .on_click(|_, _, cx| {
            cx.stop_propagation();
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.text)
                                .child(t!("runtime.title").to_string()),
                        )
                        .child(mono_badge(
                            report.accelerator_label,
                            colors.info_cyan,
                            colors.info_cyan_bg,
                        )),
                )
                .child(
                    div()
                        .id("close-runtime-modal-x")
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(28.0))
                        .h(px(28.0))
                        .rounded(px(6.0))
                        .text_color(colors.text_muted)
                        .hover(move |s| s.bg(close_hover).text_color(colors.text))
                        .active(move |s| s.bg(close_active))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.runtime_modal_open = false;
                            cx.notify();
                        }))
                        .child(Icon::new(IconName::WindowClose).small()),
                ),
        )
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_subtle)
                .child("核心运行库"),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(resource_row(
                    "btn-runtime-dl-ffmpeg",
                    t!("runtime.ffmpeg").to_string(),
                    ffmpeg_detail,
                    report.ffmpeg.available,
                    if report.ffmpeg.source == ResourceSource::Managed {
                        InstalledAction::Reinstall
                    } else {
                        InstalledAction::InstallLocal
                    },
                    downloading,
                    active_target == Some("ffmpeg"),
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.start_ffmpeg_download(cx);
                        cx.notify();
                    }),
                ))
                .child(ort_row(
                    ort_detail,
                    report.ort_lib.available,
                    downloading,
                    active_target,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.start_ort_download(OrtVariant::DirectMl, cx);
                        cx.notify();
                    }),
                    cx.listener(|this, _, _, cx| {
                        this.start_ort_download(OrtVariant::Cpu, cx);
                        cx.notify();
                    }),
                )),
        )
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_subtle)
                .child(t!("runtime.models").to_string()),
        )
        .child(models_col)
        .when_some(status_msg, |el, msg| {
            let (progress_ratio, progress_text) = match download_progress {
                Some((done, Some(total))) if total > 0 => {
                    let ratio = (done as f32 / total as f32).clamp(0.0, 1.0);
                    let pct = (ratio * 100.0).round() as u32;
                    let text = format!(
                        "{:.1} / {:.1} MB ({pct}%)",
                        done as f64 / 1_048_576.0,
                        total as f64 / 1_048_576.0
                    );
                    (Some(ratio), Some(text))
                }
                Some((done, None)) if downloading => (
                    None,
                    Some(format!("已下载 {:.1} MB", done as f64 / 1_048_576.0)),
                ),
                _ => (None, None),
            };

            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .p(px(10.0))
                    .rounded(px(6.0))
                    .bg(colors.accent_bg)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_xs()
                                    .font_family(UI_FONT)
                                    .text_color(colors.accent)
                                    .child(msg),
                            )
                            .when_some(progress_text, |row, ptxt| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_xs()
                                        .font_family(MONO_FONT)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(colors.accent)
                                        .child(ptxt),
                                )
                            }),
                    )
                    .when_some(progress_ratio, |col, ratio| {
                        col.child(
                            div()
                                .w_full()
                                .h(px(6.0))
                                .rounded(px(999.0))
                                .bg(colors.surface)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(ratio))
                                        .rounded(px(999.0))
                                        .bg(colors.accent),
                                ),
                        )
                    }),
            )
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .pt(px(8.0))
                .border_t_1()
                .border_color(colors.border)
                .child(app_button(
                    "btn-runtime-recheck",
                    t!("runtime.recheck").to_string(),
                    AppButtonVariant::Outline,
                    downloading,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.recheck_runtime();
                        cx.notify();
                    }),
                ))
                .child(app_button(
                    "close-runtime-modal",
                    if ready_all { "完成" } else { "关闭" },
                    if ready_all {
                        AppButtonVariant::Primary
                    } else {
                        AppButtonVariant::Secondary
                    },
                    false,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.runtime_modal_open = false;
                        cx.notify();
                    }),
                )),
        )
}

#[allow(clippy::too_many_arguments)]
fn resource_row(
    btn_id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    detail: String,
    available: bool,
    installed_action: InstalledAction,
    any_downloading: bool,
    is_this_downloading: bool,
    colors: &ThemeColors,
    on_download: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let action_label = match installed_action {
        InstalledAction::InstallLocal => Some(if is_this_downloading {
            "下载中..."
        } else {
            "安装到本地"
        }),
        InstalledAction::Reinstall => Some(if is_this_downloading {
            "下载中..."
        } else {
            "重新安装"
        }),
        InstalledAction::None => None,
    };

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .p(px(10.0))
        .rounded(px(7.0))
        .bg(colors.surface_alt)
        .border_1()
        .border_color(colors.border)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .child(status_dot(if available {
                    colors.keep
                } else {
                    colors.warning
                }))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text)
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .child(label.into()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_xs()
                        .font_family(MONO_FONT)
                        .text_color(colors.text_muted)
                        .child(detail),
                ),
        )
        .child(if available {
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_shrink_0()
                .child(badge(
                    t!("runtime.ready").to_string(),
                    colors.keep,
                    colors.keep_bg,
                ))
                .when_some(action_label, |el, btn_text| {
                    el.child(app_button(
                        btn_id,
                        btn_text,
                        AppButtonVariant::Outline,
                        any_downloading,
                        colors,
                        on_download,
                    ))
                })
                .into_any_element()
        } else {
            app_button(
                btn_id,
                if is_this_downloading {
                    "下载中..."
                } else {
                    "下载"
                },
                AppButtonVariant::Primary,
                any_downloading,
                colors,
                on_download,
            )
            .into_any_element()
        })
}

fn ort_row(
    detail: String,
    available: bool,
    any_downloading: bool,
    active_target: Option<&'static str>,
    colors: &ThemeColors,
    on_download_gpu: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_download_cpu: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let gpu_variant = if available {
        AppButtonVariant::Outline
    } else {
        AppButtonVariant::Primary
    };
    let cpu_variant = if available {
        AppButtonVariant::Outline
    } else {
        AppButtonVariant::Secondary
    };

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .p(px(10.0))
        .rounded(px(7.0))
        .bg(colors.surface_alt)
        .border_1()
        .border_color(colors.border)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .child(status_dot(if available {
                    colors.keep
                } else {
                    colors.warning
                }))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text)
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .child(t!("runtime.ort").to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_xs()
                        .font_family(MONO_FONT)
                        .text_color(colors.text_muted)
                        .child(detail),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_shrink_0()
                .when(available, |el| {
                    el.child(badge(
                        t!("runtime.ready").to_string(),
                        colors.keep,
                        colors.keep_bg,
                    ))
                })
                .child(app_button(
                    "btn-runtime-dl-ort-gpu",
                    if active_target == Some("ort-gpu") {
                        "下载中..."
                    } else {
                        "GPU 版"
                    },
                    gpu_variant,
                    any_downloading,
                    colors,
                    on_download_gpu,
                ))
                .child(app_button(
                    "btn-runtime-dl-ort-cpu",
                    if active_target == Some("ort-cpu") {
                        "下载中..."
                    } else {
                        "CPU 版"
                    },
                    cpu_variant,
                    any_downloading,
                    colors,
                    on_download_cpu,
                )),
        )
}
