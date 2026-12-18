use dedup_core::{ComputeDevice, EmbedderBackbone, SamplingMode};
use gpui_kit::{
    component::{input::NumberInput, scroll::ScrollableElement as _},
    prelude::FluentBuilder,
    *,
};
use rust_i18n::t;

use crate::app::MediaDedupApp;
use crate::state::{AppScreen, WorkflowStep};
use crate::theme::{MONO_FONT, ThemeColors};
use crate::ui::{AppButtonVariant, app_button, card, mono_badge, section_header, segmented_option};
use crate::views::report_board::render_report_board;

pub fn render_workflow_view(
    app: &mut MediaDedupApp,
    window: &mut Window,
    colors: &ThemeColors,
    cx: &mut Context<MediaDedupApp>,
) -> impl IntoElement {
    let step = app.step;
    let has_folder = !app.selected_paths.is_empty();
    let has_report = app.report.is_some();
    let task_count = app.tasks.len();
    let tasks_label = if task_count > 0 {
        format!("{} ({task_count})", t!("nav.tasks"))
    } else {
        t!("nav.tasks").to_string()
    };

    let step_bar = card(colors)
        .flex()
        .items_center()
        .justify_between()
        .px(px(14.0))
        .py(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(step_pill(
                    "step-select",
                    "01",
                    t!("step.select").to_string(),
                    step == WorkflowStep::Select,
                    true,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.step = WorkflowStep::Select;
                        cx.notify();
                    }),
                ))
                .child(step_sep(colors))
                .child(step_pill(
                    "step-config",
                    "02",
                    t!("step.config").to_string(),
                    step == WorkflowStep::Config,
                    has_folder,
                    colors,
                    cx.listener(move |this, _, _, cx| {
                        if has_folder {
                            this.step = WorkflowStep::Config;
                            cx.notify();
                        }
                    }),
                ))
                .child(step_sep(colors))
                .child(step_pill(
                    "step-detect",
                    "03",
                    t!("step.detect").to_string(),
                    step == WorkflowStep::Detect,
                    false,
                    colors,
                    |_, _, _| {},
                ))
                .child(step_sep(colors))
                .child(step_pill(
                    "step-report",
                    "04",
                    t!("step.report").to_string(),
                    step == WorkflowStep::Report,
                    has_report,
                    colors,
                    cx.listener(move |this, _, _, cx| {
                        if has_report {
                            this.step = WorkflowStep::Report;
                            cx.notify();
                        }
                    }),
                )),
        )
        .child(app_button(
            "btn-open-tasks",
            tasks_label,
            AppButtonVariant::Outline,
            false,
            colors,
            cx.listener(|this, _, _, cx| {
                this.screen = AppScreen::Tasks;
                cx.notify();
            }),
        ));

    let body: AnyElement = match step {
        WorkflowStep::Select => render_select_step(app, colors, cx).into_any_element(),
        WorkflowStep::Config => render_config_step(app, colors, cx).into_any_element(),
        WorkflowStep::Detect => render_detect_step(app, colors, cx).into_any_element(),
        WorkflowStep::Report => render_report_board(app, window, colors, cx).into_any_element(),
    };

    div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .size_full()
        .p(px(20.0))
        .child(step_bar)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_hidden()
                .child(body),
        )
}

fn step_sep(colors: &ThemeColors) -> impl IntoElement {
    div().w(px(16.0)).h(px(1.0)).bg(colors.border_strong)
}

fn step_pill(
    id: &'static str,
    num: &'static str,
    label: String,
    active: bool,
    enabled: bool,
    colors: &ThemeColors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let mut el = div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(10.0))
        .py(px(5.0))
        .rounded(px(7.0))
        .bg(if active {
            colors.accent_bg
        } else {
            rgba(0x00000000)
        })
        .border_1()
        .border_color(if active {
            colors.accent
        } else {
            rgba(0x00000000)
        })
        .child(mono_badge(
            num,
            if active {
                colors.accent
            } else {
                colors.text_subtle
            },
            if active {
                colors.surface
            } else {
                colors.surface_alt
            },
        ))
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
                } else if enabled {
                    colors.text_muted
                } else {
                    colors.text_subtle
                })
                .child(label),
        );

    if enabled {
        let hover_bg = if active {
            colors.accent_bg
        } else {
            colors.surface_hover
        };
        el = el
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .on_click(on_click);
    }

    el
}

fn render_select_step(
    app: &mut MediaDedupApp,
    colors: &ThemeColors,
    cx: &mut Context<MediaDedupApp>,
) -> impl IntoElement {
    let folder_text = match app.selected_paths.as_slice() {
        [] => "尚未选择目录（可点击右侧按钮或直接拖入多个文件夹/文件）".to_string(),
        [single] => single.display().to_string(),
        [first, ..] => format!(
            "已选择 {} 个路径（{} 等）",
            app.selected_paths.len(),
            first.display()
        ),
    };
    let file_count = app.discovered_count;
    let has_folder = !app.selected_paths.is_empty();
    let drop_accent = colors.accent;
    let drop_bg = colors.accent_bg;

    card(colors)
        .id("select-drop-zone")
        .flex()
        .flex_col()
        .gap(px(18.0))
        .p(px(24.0))
        .drag_over::<ExternalPaths>(move |style, _, _, _| {
            style.border_color(drop_accent).bg(drop_bg)
        })
        .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
            let dropped = paths.paths().to_vec();
            if !dropped.is_empty() {
                this.scan_and_set_paths(dropped, cx);
                cx.notify();
            }
        }))
        .child(section_header(
            t!("select.folder_label").to_string(),
            Some("选择或拖入包含图片或视频的本地文件夹，系统将自动发现媒体文件".into()),
            colors,
        ))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .p(px(12.0))
                .rounded(px(8.0))
                .bg(colors.surface_alt)
                .border_1()
                .border_color(if has_folder {
                    colors.accent
                } else {
                    colors.border
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_sm()
                        .font_family(MONO_FONT)
                        .text_color(if has_folder {
                            colors.text
                        } else {
                            colors.text_muted
                        })
                        .child(folder_text),
                )
                .child(app_button(
                    "btn-pick-folder",
                    t!("select.choose_folder").to_string(),
                    AppButtonVariant::Primary,
                    app.picking_folder || app.scanning_media,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.pick_target_folder(cx);
                        cx.notify();
                    }),
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pt(px(4.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_sm()
                                .text_color(colors.text_muted)
                                .child("已发现媒体文件"),
                        )
                        .child(mono_badge(
                            file_count.to_string(),
                            if file_count > 0 {
                                colors.info_cyan
                            } else {
                                colors.text_muted
                            },
                            if file_count > 0 {
                                colors.info_cyan_bg
                            } else {
                                colors.surface_alt
                            },
                        )),
                )
                .when(has_folder, |el| {
                    el.child(app_button(
                        "btn-to-config",
                        t!("select.next").to_string(),
                        AppButtonVariant::Primary,
                        false,
                        colors,
                        cx.listener(|this, _, _, cx| {
                            this.step = WorkflowStep::Config;
                            cx.notify();
                        }),
                    ))
                }),
        )
}

fn render_config_step(
    app: &mut MediaDedupApp,
    colors: &ThemeColors,
    cx: &mut Context<MediaDedupApp>,
) -> impl IntoElement {
    let backbone = app.settings.defaults.backbone;
    let device = app.settings.defaults.device;
    let sampling = app.settings.defaults.sampling_mode;
    let check_audio = app.settings.defaults.check_audio;

    div()
        .id("config-scroll")
        .size_full()
        .overflow_y_scrollbar()
        .child(
            card(colors)
                .flex()
                .flex_col()
                .gap(px(16.0))
                .p(px(24.0))
        .child(section_header(
            t!("step.config").to_string(),
            Some("配置视觉特征提取模型、计算后端与相似度判定阈值".into()),
            colors,
        ))
        .child(config_row(
            t!("config.backbone").to_string(),
            "CLIP 适合语义与画面构图去重，DINOv2 对局部细节更敏感",
            colors,
            div()
                .flex()
                .gap(px(8.0))
                .child(segmented_option(
                    "cfg-clip",
                    "CLIP ViT-B/32",
                    backbone == EmbedderBackbone::Clip,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.settings.defaults.backbone = EmbedderBackbone::Clip;
                        cx.notify();
                    }),
                ))
                .child(segmented_option(
                    "cfg-dinov2",
                    "DINOv2 Small",
                    backbone == EmbedderBackbone::Dinov2,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.settings.defaults.backbone = EmbedderBackbone::Dinov2;
                        cx.notify();
                    }),
                )),
        ))
        .child(config_row(
            t!("config.device").to_string(),
            "优先使用 DirectML/GPU 加速，无独立显卡或异常时可回退 CPU",
            colors,
            div()
                .flex()
                .gap(px(8.0))
                .child(segmented_option(
                    "cfg-dev-auto",
                    "Auto (GPU)",
                    device == ComputeDevice::Auto,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.settings.defaults.device = ComputeDevice::Auto;
                        cx.notify();
                    }),
                ))
                .child(segmented_option(
                    "cfg-dev-cpu",
                    "CPU",
                    device == ComputeDevice::Cpu,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.settings.defaults.device = ComputeDevice::Cpu;
                        cx.notify();
                    }),
                )),
        ))
        .child(config_row(
            t!("config.sampling").to_string(),
            "视频抽帧策略：固定时间间隔或按视频时长百分比均匀抽帧",
            colors,
            div()
                .flex()
                .gap(px(8.0))
                .child(segmented_option(
                    "cfg-samp-interval",
                    "按时间间隔",
                    sampling == SamplingMode::Interval,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.settings.defaults.sampling_mode = SamplingMode::Interval;
                        cx.notify();
                    }),
                ))
                .child(segmented_option(
                    "cfg-samp-percent",
                    "按百分比均匀抽帧",
                    sampling == SamplingMode::Percent,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.settings.defaults.sampling_mode = SamplingMode::Percent;
                        cx.notify();
                    }),
                )),
        ))
        .child(config_row(
            t!("config.clip_threshold").to_string(),
            "初筛画面整体“长得像不像”，用来挑出疑似重复的候选组。数值越高越严格（只保留极相似的），范围 0.50 ~ 0.99",
            colors,
            div()
                .w(px(150.0))
                .child(NumberInput::new(&app.clip_threshold_input)),
        ))
        .child(config_row(
            t!("config.local_threshold").to_string(),
            "复核画面细节特征点能否一一对上，用来排除“构图相似但并非同一素材”的误判。数值越高越严格，范围 0.05 ~ 0.95",
            colors,
            div()
                .w(px(150.0))
                .child(NumberInput::new(&app.local_threshold_input)),
        ))
        .child(config_row(
            t!("config.check_audio").to_string(),
            "开启后，对于视频重复检测，同时分析视频中的音频是否相似，过滤画面相似但音频不同的视频",
            colors,
            div()
                .flex()
                .gap(px(8.0))
                .child(segmented_option(
                    "cfg-audio-off",
                    "关闭",
                    !check_audio,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.settings.defaults.check_audio = false;
                        cx.notify();
                    }),
                ))
                .child(segmented_option(
                    "cfg-audio-on",
                    "开启",
                    check_audio,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.settings.defaults.check_audio = true;
                        cx.notify();
                    }),
                )),
        ))
        .when(check_audio, |el| {
            el.child(config_row(
                t!("config.audio_threshold").to_string(),
                "判定两个视频音频是否相似的最低余弦相似度阈值，数值越高越严格，范围 0.50 ~ 0.99（默认 0.85）",
                colors,
                div()
                    .w(px(150.0))
                    .child(NumberInput::new(&app.audio_threshold_input)),
            ))
        })
        .child(
            div()
                .flex()
                .justify_between()
                .pt(px(8.0))
                .child(app_button(
                    "btn-back-select",
                    "上一步",
                    AppButtonVariant::Outline,
                    false,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.step = WorkflowStep::Select;
                        cx.notify();
                    }),
                ))
                .child(app_button(
                    "btn-start-detect",
                    t!("config.start").to_string(),
                    AppButtonVariant::Primary,
                    false,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.start_detection(cx);
                        cx.notify();
                    }),
                )),
        ),
    )
}

fn config_row(
    title: String,
    desc: &'static str,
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
                .child(div().text_xs().text_color(colors.text_muted).child(desc)),
        )
        .child(control)
}

fn render_detect_step(
    app: &mut MediaDedupApp,
    colors: &ThemeColors,
    cx: &mut Context<MediaDedupApp>,
) -> impl IntoElement {
    let progress_text = app.detect_status_text.clone();
    let warning_text = app.detect_warning_text.clone();
    let ratio = app.detect_progress_ratio.clamp(0.0, 1.0);
    let pct = (ratio * 100.0).round() as u32;
    let active_tasks: Vec<(String, &'static str, usize, usize)> = app
        .active_subtasks
        .iter()
        .map(|((path, tag), &(done, total))| {
            let name = std::path::Path::new(path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.clone());
            (name, *tag, done, total)
        })
        .collect();
    let logs = app.log_lines.clone();

    let logs_raw = logs.join("\n");
    let logs_for_copy = logs_raw.clone();
    let logs_markdown = if logs_raw.is_empty() {
        "等待日志输出...".to_string()
    } else {
        format!("````\n{logs_raw}\n````")
    };

    card(colors)
        .flex()
        .flex_col()
        .gap(px(14.0))
        .p(px(24.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_1()
                        .min_w_0()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_2xl()
                                .font_weight(FontWeight::BOLD)
                                .font_family(MONO_FONT)
                                .text_color(colors.accent)
                                .child(format!("{pct}%")),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors.text)
                                .child(progress_text),
                        ),
                )
                .child(app_button(
                    "btn-cancel-detect",
                    if app.cancelling_detection {
                        "正在取消...".to_string()
                    } else {
                        t!("detect.cancel").to_string()
                    },
                    AppButtonVariant::Danger,
                    app.cancelling_detection,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.cancel_detection();
                        cx.notify();
                    }),
                )),
        )
        .child(
            div()
                .w_full()
                .h(px(8.0))
                .rounded(px(999.0))
                .bg(colors.surface_alt)
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(ratio))
                        .rounded(px(999.0))
                        .bg(colors.accent),
                ),
        )
        .child({
            let mut panel = div()
                .id("subtasks-scroll")
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(6.0))
                .p(px(10.0))
                .h(px(116.0))
                .flex_shrink_0()
                .rounded(px(7.0))
                .bg(colors.surface_alt)
                .border_1()
                .border_color(colors.border);

            if active_tasks.is_empty() {
                panel = panel.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size_full()
                        .text_xs()
                        .text_color(colors.text_subtle)
                        .child("当前无进行中的文件子任务"),
                );
            } else {
                panel = panel.justify_start();
                for (file_name, tag, done_items, total_items) in active_tasks {
                    let v_ratio = if total_items > 0 {
                        (done_items as f32 / total_items as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let v_pct = (v_ratio * 100.0).round() as u32;
                    let (tag_fg, tag_bg, bar_color) = match tag {
                        "特征" => (
                            colors.info_purple,
                            colors.info_purple_bg,
                            colors.info_purple,
                        ),
                        "校验" => (colors.warning, colors.warning_bg, colors.warning),
                        _ => (colors.info_cyan, colors.info_cyan_bg, colors.info_cyan),
                    };
                    panel = panel.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .h(px(20.0))
                            .child(mono_badge(tag, tag_fg, tag_bg))
                            .child(
                                div()
                                    .w(px(160.0))
                                    .flex_shrink_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_xs()
                                    .text_color(colors.text_muted)
                                    .child(file_name),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .h(px(6.0))
                                    .rounded(px(999.0))
                                    .bg(colors.surface)
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h_full()
                                            .w(relative(v_ratio))
                                            .rounded(px(999.0))
                                            .bg(bar_color),
                                    ),
                            )
                            .child(
                                div()
                                    .w(px(110.0))
                                    .flex_shrink_0()
                                    .text_right()
                                    .text_xs()
                                    .font_family(MONO_FONT)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(tag_fg)
                                    .child(format!("{done_items}/{total_items} 帧 ({v_pct}%)")),
                            ),
                    );
                }
            }

            panel.overflow_y_scrollbar()
        })
        .when_some(warning_text, |el, warn| {
            el.child(
                div()
                    .p(px(10.0))
                    .rounded(px(7.0))
                    .bg(colors.warning_bg)
                    .border_1()
                    .border_color(colors.warning)
                    .text_xs()
                    .text_color(colors.warning)
                    .child(warn),
            )
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_muted)
                        .child(t!("detect.logs").to_string()),
                )
                .child(app_button(
                    "btn-copy-logs",
                    "复制日志",
                    AppButtonVariant::Outline,
                    logs_raw.is_empty(),
                    colors,
                    move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(logs_for_copy.clone()));
                    },
                )),
        )
        .child(
            div()
                .p(px(12.0))
                .rounded(px(8.0))
                .bg(colors.terminal_bg)
                .border_1()
                .border_color(colors.border)
                .h(px(340.0))
                .overflow_hidden()
                .child(
                    gpui_kit::component::text::TextView::markdown(
                        "detect-logs-view",
                        logs_markdown,
                    )
                    .selectable(true)
                    .scrollable(true)
                    .size_full()
                    .text_xs()
                    .font_family(MONO_FONT)
                    .text_color(rgba(0xcbd5e1ff)),
                ),
        )
}
