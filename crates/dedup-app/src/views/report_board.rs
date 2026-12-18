use dedup_core::{ConfidenceLevel, DuplicateGroup, MediaCategory, classify_media};
use gpui_kit::{
    component::{Icon, IconName, scroll::Scrollbar, v_virtual_list},
    *,
};
use rust_i18n::t;
use std::rc::Rc;

use crate::app::MediaDedupApp;
use crate::platform;
use crate::state::{QuickSelectStrategy, WorkflowStep};
use crate::theme::{MONO_FONT, ThemeColors, UI_FONT};
use crate::ui::{AppButtonVariant, app_button, badge, card, mono_badge, stat_card};

pub fn render_report_board(
    app: &mut MediaDedupApp,
    window: &mut Window,
    colors: &ThemeColors,
    cx: &mut Context<MediaDedupApp>,
) -> impl IntoElement {
    let Some(report) = app.report.as_ref() else {
        return card(colors)
            .p(px(32.0))
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_color(colors.text_muted)
            .child("暂无检测报告")
            .into_any_element();
    };

    let stats_row = div()
        .flex()
        .gap(px(12.0))
        .w_full()
        .child(stat_card(
            t!("report.total_media").to_string(),
            report.summary.total_media.to_string(),
            colors.info_cyan,
            colors,
        ))
        .child(stat_card(
            t!("report.groups").to_string(),
            report.summary.duplicate_groups.to_string(),
            colors.info_purple,
            colors,
        ))
        .child(stat_card(
            t!("report.high_conf").to_string(),
            report.summary.high_confidence.to_string(),
            colors.keep,
            colors,
        ))
        .child(stat_card(
            t!("report.elapsed").to_string(),
            format!("{:.1}s", report.summary.processing_time_seconds),
            colors.accent,
            colors,
        ));

    let toolbar = card(colors)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .px(px(14.0))
        .py(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_muted)
                        .child("快捷保留:"),
                )
                .child(app_button(
                    "qs-largest",
                    "保留最大文件",
                    AppButtonVariant::Secondary,
                    false,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.apply_quick_select(QuickSelectStrategy::Largest);
                        cx.notify();
                    }),
                ))
                .child(app_button(
                    "qs-res",
                    "保留最高分辨率",
                    AppButtonVariant::Secondary,
                    false,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.apply_quick_select(QuickSelectStrategy::HighestResolution);
                        cx.notify();
                    }),
                ))
                .child(app_button(
                    "qs-dur",
                    "保留最长时长",
                    AppButtonVariant::Secondary,
                    false,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.apply_quick_select(QuickSelectStrategy::LongestDuration);
                        cx.notify();
                    }),
                ))
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.text_subtle)
                        .child(format!("({})", t!("report.open_hint"))),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(app_button(
                    "btn-new-scan",
                    "重新扫描",
                    AppButtonVariant::Outline,
                    false,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.step = WorkflowStep::Select;
                        cx.notify();
                    }),
                ))
                .child(app_button(
                    "btn-save-task",
                    t!("report.save_task").to_string(),
                    AppButtonVariant::Secondary,
                    false,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.save_current_task();
                        cx.notify();
                    }),
                ))
                .child(app_button(
                    "btn-clean-all",
                    t!("report.process_all").to_string(),
                    AppButtonVariant::Danger,
                    app.cleaning_files,
                    colors,
                    cx.listener(|this, _, _, cx| {
                        this.clean_all_unchecked(cx);
                        cx.notify();
                    }),
                )),
        );

    let viewport_w = f32::from(window.viewport_size().width);
    let available_w = (viewport_w - 40.0 - 28.0).max(264.0);
    let cols = ((available_w + 12.0) / (264.0 + 12.0)).floor().max(1.0) as usize;
    let item_sizes: Rc<Vec<Size<Pixels>>> = Rc::new(
        report
            .duplicate_groups
            .iter()
            .map(|group| {
                let rows = group.items.len().div_ceil(cols).max(1);
                let h = 84.0 + (rows as f32) * 286.0 + ((rows.saturating_sub(1)) as f32) * 12.0;
                size(px(available_w), px(h))
            })
            .collect(),
    );

    let colors_copy = *colors;
    let vlist = v_virtual_list(
        cx.entity(),
        "report-vlist",
        item_sizes,
        move |app, range, _window, cx| {
            let Some(report) = app.report.as_ref() else {
                return Vec::new();
            };
            range
                .filter_map(|ix| report.duplicate_groups.get(ix))
                .map(|group| {
                    div().pb(px(12.0)).w_full().child(render_duplicate_group(
                        app,
                        group,
                        &colors_copy,
                        cx,
                    ))
                })
                .collect()
        },
    )
    .track_scroll(&app.report_scroll_handle);

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .size_full()
        .child(stats_row)
        .child(toolbar)
        .child(
            div()
                .relative()
                .flex_1()
                .w_full()
                .overflow_hidden()
                .child(vlist)
                .child(Scrollbar::vertical(&app.report_scroll_handle)),
        )
        .into_any_element()
}

fn render_duplicate_group(
    app: &MediaDedupApp,
    group: &DuplicateGroup,
    colors: &ThemeColors,
    cx: &mut Context<MediaDedupApp>,
) -> impl IntoElement {
    let gid = group.group_id;
    let max_pixels = group
        .items
        .iter()
        .map(|i| u64::from(i.width) * u64::from(i.height))
        .max()
        .unwrap_or(0);
    let min_pixels = group
        .items
        .iter()
        .map(|i| u64::from(i.width) * u64::from(i.height))
        .min()
        .unwrap_or(0);
    let has_res_winner = max_pixels > min_pixels && max_pixels > 0;

    let max_duration = group
        .items
        .iter()
        .map(|i| i.duration_seconds)
        .fold(0.0_f64, f64::max);
    let min_duration = group
        .items
        .iter()
        .map(|i| i.duration_seconds)
        .fold(f64::INFINITY, f64::min);
    let has_dur_winner = (max_duration - min_duration) > 0.05 && max_duration > 0.0;

    let max_size = group.items.iter().map(|i| i.file_size).max().unwrap_or(0);
    let min_size = group.items.iter().map(|i| i.file_size).min().unwrap_or(0);
    let has_size_winner = max_size > min_size && max_size > 0;

    let mut sorted_items: Vec<(usize, &dedup_core::DuplicateMediaItem, MediaCategory)> = group
        .items
        .iter()
        .enumerate()
        .map(|(idx, item)| (idx, item, classify_media(&item.path)))
        .collect();
    sorted_items.sort_by_key(|(_, _, cat)| match cat {
        MediaCategory::Image => 0u8,
        MediaCategory::Video => 1u8,
        MediaCategory::Unknown => 2u8,
    });

    let mut items_row = div().flex().flex_wrap().items_stretch().gap(px(12.0));

    for (item_idx, item, category) in sorted_items {
        let is_keep = app
            .keep_by_group
            .get(&gid)
            .is_some_and(|set| set.contains(&item.path));

        let item_pixels = u64::from(item.width) * u64::from(item.height);
        let is_best_res = has_res_winner && item_pixels == max_pixels;
        let is_best_dur = has_dur_winner && (max_duration - item.duration_seconds).abs() <= 0.05;
        let is_best_size = has_size_winner && item.file_size == max_size;

        let is_image = category == MediaCategory::Image;
        let preview_path = item
            .thumbnail_path
            .clone()
            .or_else(|| is_image.then(|| item.path.clone()));
        let open_path = item.path.clone();
        let toggle_path = item.path.clone();
        let file_name = item
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| item.path.display().to_string());

        let (type_label, type_fg, type_bg, hover_icon) = if is_image {
            ("P", colors.info_cyan, colors.info_cyan_bg, IconName::Search)
        } else {
            (
                "V",
                colors.info_purple,
                colors.info_purple_bg,
                IconName::Play,
            )
        };

        let thumb_group: SharedString = format!("thumb-grp-{gid}-{item_idx}").into();

        let thumb_content: AnyElement = if let Some(tp) = preview_path {
            img(tp)
                .w_full()
                .h_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element()
        } else {
            div()
                .text_xs()
                .text_color(colors.text_subtle)
                .child("No Preview")
                .into_any_element()
        };

        let thumb_box = div()
            .id(("open-media", gid * 1000 + item_idx))
            .group(thumb_group.clone())
            .relative()
            .w(px(242.0))
            .h(px(136.0))
            .flex_shrink_0()
            .rounded(px(6.0))
            .bg(colors.surface)
            .border_1()
            .border_color(colors.border)
            .overflow_hidden()
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .on_click(move |_, _, _| {
                let _ = platform::open_with_system_default(&open_path);
            })
            .child(thumb_content)
            .child(
                div()
                    .absolute()
                    .top(px(6.0))
                    .right(px(6.0))
                    .child(if is_keep {
                        badge(t!("report.keep").to_string(), colors.keep, colors.keep_bg)
                    } else {
                        badge("待清理", colors.danger, colors.danger_bg)
                    }),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(rgba(0x00000077))
                    .opacity(0.0)
                    .group_hover(thumb_group, |s| s.opacity(1.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .w(px(36.0))
                            .h(px(36.0))
                            .rounded(px(999.0))
                            .bg(rgba(0x000000aa))
                            .border_1()
                            .border_color(rgba(0xffffff44))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(rgb(0xffffff))
                            .child(Icon::new(hover_icon).size(px(18.0))),
                    ),
            );

        items_row = items_row.child(
            div()
                .flex()
                .flex_col()
                .justify_between()
                .gap(px(10.0))
                .p(px(10.0))
                .w(px(264.0))
                .overflow_hidden()
                .rounded(px(8.0))
                .bg(colors.surface_alt)
                .border_1()
                .border_color(if is_keep { colors.keep } else { colors.border })
                .child(
                    div().flex().flex_col().gap(px(8.0)).child(thumb_box).child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(6.0))
                            .min_w_0()
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .pt(px(1.0))
                                    .child(mono_badge(type_label, type_fg, type_bg)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_xs()
                                    .line_height(relative(1.35))
                                    .font_family(UI_FONT)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors.text)
                                    .child(file_name),
                            ),
                    ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .whitespace_nowrap()
                                .text_xs()
                                .font_family(MONO_FONT)
                                .child(metric_text(
                                    format!("{}x{}", item.width, item.height),
                                    is_best_res,
                                    colors.keep,
                                    colors.text_muted,
                                ))
                                .child(div().text_color(colors.text_subtle).child("·"))
                                .child(metric_text(
                                    format!("{:.1}s", item.duration_seconds),
                                    is_best_dur,
                                    colors.info_cyan,
                                    colors.text_muted,
                                ))
                                .child(div().text_color(colors.text_subtle).child("·"))
                                .child(metric_text(
                                    format!("{:.1} MB", item.file_size as f64 / 1_048_576.0),
                                    is_best_size,
                                    colors.info_purple,
                                    colors.text_muted,
                                )),
                        )
                        .child(if is_keep {
                            app_button(
                                ("keep-btn", gid * 1000 + item_idx),
                                format!("✓ {}", t!("report.keep")),
                                AppButtonVariant::Success,
                                false,
                                colors,
                                cx.listener(move |this, _, _, cx| {
                                    this.toggle_keep(gid, toggle_path.clone());
                                    cx.notify();
                                }),
                            )
                        } else {
                            app_button(
                                ("keep-btn", gid * 1000 + item_idx),
                                "设为保留",
                                AppButtonVariant::Outline,
                                false,
                                colors,
                                cx.listener(move |this, _, _, cx| {
                                    this.toggle_keep(gid, toggle_path.clone());
                                    cx.notify();
                                }),
                            )
                        }),
                ),
        );
    }

    let (conf_label, conf_fg, conf_bg) = match group.confidence {
        ConfidenceLevel::High => ("HIGH", colors.keep, colors.keep_bg),
        ConfidenceLevel::Medium => ("MEDIUM", colors.warning, colors.warning_bg),
        ConfidenceLevel::Low => ("LOW", colors.text_muted, colors.surface_alt),
    };

    card(colors)
        .flex()
        .flex_col()
        .gap(px(12.0))
        .p(px(14.0))
        .w_full()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .font_family(MONO_FONT)
                                .text_color(colors.text)
                                .child(format!("Group #{gid}")),
                        )
                        .child(mono_badge(conf_label, conf_fg, conf_bg))
                        .child(mono_badge(
                            format!("CLIP {:.2}", group.clip_similarity),
                            colors.info_purple,
                            colors.info_purple_bg,
                        ))
                        .child(mono_badge(
                            format!("SIFT {:.2}", group.local_match_rate),
                            colors.info_cyan,
                            colors.info_cyan_bg,
                        ))
                        .children(group.audio_similarity.map(|audio_sim| {
                            mono_badge(format!("AUDIO {audio_sim:.2}"), colors.keep, colors.keep_bg)
                        })),
                )
                .child(app_button(
                    ("clean-group", gid),
                    t!("report.process_group").to_string(),
                    AppButtonVariant::Danger,
                    app.cleaning_files,
                    colors,
                    cx.listener(move |this, _, _, cx| {
                        this.clean_group(gid, cx);
                        cx.notify();
                    }),
                )),
        )
        .child(items_row)
}

fn metric_text(text: String, highlighted: bool, hi_fg: Rgba, normal_fg: Rgba) -> impl IntoElement {
    let mut el = div().text_xs().font_family(MONO_FONT).whitespace_nowrap();
    if highlighted {
        el = el.text_color(hi_fg).font_weight(FontWeight::SEMIBOLD);
    } else {
        el = el.text_color(normal_fg);
    }
    el.child(text)
}
