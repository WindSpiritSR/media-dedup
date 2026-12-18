use gpui_kit::*;
use rust_i18n::t;

use crate::app::MediaDedupApp;
use crate::state::{AppScreen, WorkflowStep};
use crate::theme::{MONO_FONT, ThemeColors};
use crate::ui::{AppButtonVariant, app_button, card, mono_badge, section_header};

pub fn render_tasks_view(
    app: &mut MediaDedupApp,
    colors: &ThemeColors,
    cx: &mut Context<MediaDedupApp>,
) -> impl IntoElement {
    let mut list = div().flex().flex_col().gap(px(10.0)).w_full();

    if app.tasks.is_empty() {
        list = list.child(
            card(colors)
                .p(px(32.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_muted)
                        .child("暂无已保存的去重任务"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.text_subtle)
                        .child("在去重报告页面点击「保存任务」后，记录会出现在这里"),
                ),
        );
    } else {
        for (idx, task) in app.tasks.iter().enumerate() {
            let task_id = task.id.clone();
            let scan_dir = task.scan_dir.clone();
            let groups = task.report.summary.duplicate_groups;
            let total = task.report.summary.total_media;
            let elapsed = task.report.summary.processing_time_seconds;

            list = list.child(
                card(colors)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .p(px(14.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .flex_1()
                            .overflow_hidden()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .font_family(MONO_FONT)
                                    .text_color(colors.text)
                                    .child(scan_dir),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(mono_badge(
                                        format!("TOTAL {total}"),
                                        colors.info_cyan,
                                        colors.info_cyan_bg,
                                    ))
                                    .child(mono_badge(
                                        format!("GROUPS {groups}"),
                                        colors.info_purple,
                                        colors.info_purple_bg,
                                    ))
                                    .child(mono_badge(
                                        format!("{elapsed:.1}s"),
                                        colors.text_muted,
                                        colors.surface_alt,
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(app_button(
                                ("open-task", idx),
                                "打开报告",
                                AppButtonVariant::Primary,
                                false,
                                colors,
                                cx.listener(move |this, _, _, cx| {
                                    this.open_saved_task(&task_id);
                                    this.screen = AppScreen::Workflow;
                                    this.step = WorkflowStep::Report;
                                    cx.notify();
                                }),
                            ))
                            .child(app_button(
                                ("del-task", idx),
                                "删除记录",
                                AppButtonVariant::Outline,
                                false,
                                colors,
                                cx.listener(move |this, _, _, cx| {
                                    this.delete_saved_task(idx);
                                    cx.notify();
                                }),
                            )),
                    ),
            );
        }
    }

    div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .size_full()
        .p(px(20.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(section_header(
                    t!("nav.tasks").to_string(),
                    Some("查看、重新打开或清理已保存的去重任务报告".into()),
                    colors,
                ))
                .child(app_button(
                    "btn-tasks-back",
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
            div()
                .id("tasks-scroll")
                .flex_1()
                .overflow_y_scroll()
                .child(list),
        )
}
