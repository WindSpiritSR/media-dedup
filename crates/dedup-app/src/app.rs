use dedup_core::{
    AnalysisPhase, DedupConfig, LogLevel, MediaCategory, PipelineEvent, ReportData, classify_media,
    run_pipeline,
};
use gpui_kit::{
    component::{
        Sizable as _, VirtualListScrollHandle,
        input::{InputEvent, InputState},
    },
    prelude::FluentBuilder,
    *,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::constants::MAX_LOG_LINES;
use crate::platform;
use crate::runtime_check::{
    OrtVariant, RuntimeCheckReport, check_runtime_resources, download_ffmpeg_windows,
    download_onnx_model, download_ort_windows,
};
use crate::state::{
    AppScreen, LanguageCode, QuickSelectStrategy, RuntimeSettings, SavedTask, ThemeMode,
    WorkflowStep, load_settings, load_tasks, resolve_app_root, save_settings, save_tasks,
};
use crate::theme::{MONO_FONT, ThemeColors, UI_FONT};
use crate::updater::{
    UpdateInfo, UpdateStatus, check_for_updates, download_installer, launch_installer,
};
use crate::views::{
    runtime_modal::render_runtime_modal, settings::render_settings_view, tasks::render_tasks_view,
    title_bar::render_title_bar, workflow::render_workflow_view,
};

pub struct MediaDedupApp {
    pub app_root: PathBuf,
    pub screen: AppScreen,
    pub step: WorkflowStep,
    pub settings: RuntimeSettings,
    pub runtime_report: RuntimeCheckReport,
    pub runtime_modal_open: bool,
    pub lang_menu_open: bool,
    pub theme_menu_open: bool,
    pub runtime_downloading: bool,
    pub runtime_downloading_target: Option<&'static str>,
    pub runtime_download_progress: Option<(u64, Option<u64>)>,
    pub runtime_status_msg: Option<String>,
    pub picking_folder: bool,
    pub cleaning_files: bool,
    pub scanning_media: bool,
    pub scan_progress: Option<(usize, usize)>,
    pub selected_paths: Vec<PathBuf>,
    pub discovered_files: Vec<PathBuf>,
    pub discovered_count: usize,
    pub detect_status_text: String,
    pub detect_warning_text: Option<String>,
    pub detect_progress_ratio: f32,
    pub cancelling_detection: bool,
    pub active_subtasks: BTreeMap<(String, &'static str), (usize, usize)>,
    pub log_lines: Vec<String>,
    pub cancel_flag: Option<Arc<AtomicBool>>,
    pub report: Option<ReportData>,
    pub report_scroll_handle: VirtualListScrollHandle,
    pub keep_by_group: HashMap<usize, HashSet<PathBuf>>,
    pub tasks: Vec<SavedTask>,
    pub update_status: UpdateStatus,
    pub tokio_rt: Option<tokio::runtime::Runtime>,
    pub clip_threshold_input: Entity<InputState>,
    pub local_threshold_input: Entity<InputState>,
    pub audio_threshold_input: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl MediaDedupApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let app_root = resolve_app_root();
        let settings = load_settings();
        rust_i18n::set_locale(settings.language.as_locale());
        let runtime_report = check_runtime_resources(&app_root, &settings);
        let tasks = load_tasks();
        let tokio_rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .ok();

        let clip_init = format!("{:.2}", settings.defaults.clip_threshold);
        let local_init = format!("{:.2}", settings.defaults.local_match_threshold);
        let audio_init = format!("{:.2}", settings.defaults.audio_threshold);

        let clip_threshold_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(clip_init)
                .min(0.50)
                .max(0.99)
                .step(0.01)
                .placeholder("0.50 ~ 0.99")
        });
        let local_threshold_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(local_init)
                .min(0.05)
                .max(0.95)
                .step(0.01)
                .placeholder("0.05 ~ 0.95")
        });
        let audio_threshold_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(audio_init)
                .min(0.50)
                .max(0.99)
                .step(0.01)
                .placeholder("0.50 ~ 0.99")
        });

        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe_in(
            &clip_threshold_input,
            window,
            |this, state, ev: &InputEvent, _window, cx| {
                if matches!(ev, InputEvent::Change)
                    && let Ok(v) = state.read(cx).value().trim().parse::<f32>()
                {
                    this.settings.defaults.clip_threshold = v.clamp(0.50, 0.99);
                }
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &local_threshold_input,
            window,
            |this, state, ev: &InputEvent, _window, cx| {
                if matches!(ev, InputEvent::Change)
                    && let Ok(v) = state.read(cx).value().trim().parse::<f32>()
                {
                    this.settings.defaults.local_match_threshold = v.clamp(0.05, 0.95);
                }
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &audio_threshold_input,
            window,
            |this, state, ev: &InputEvent, _window, cx| {
                if matches!(ev, InputEvent::Change)
                    && let Ok(v) = state.read(cx).value().trim().parse::<f32>()
                {
                    this.settings.defaults.audio_threshold = v.clamp(0.50, 0.99);
                }
            },
        ));

        let auto_check_update = settings.auto_check_update;
        let mut app = Self {
            app_root,
            screen: AppScreen::Workflow,
            step: WorkflowStep::Select,
            settings,
            runtime_report,
            runtime_modal_open: false,
            lang_menu_open: false,
            theme_menu_open: false,
            runtime_downloading: false,
            runtime_downloading_target: None,
            runtime_download_progress: None,
            runtime_status_msg: None,
            picking_folder: false,
            cleaning_files: false,
            scanning_media: false,
            scan_progress: None,
            selected_paths: Vec::new(),
            discovered_files: Vec::new(),
            discovered_count: 0,
            detect_status_text: String::new(),
            detect_warning_text: None,
            detect_progress_ratio: 0.0,
            cancelling_detection: false,
            active_subtasks: BTreeMap::new(),
            log_lines: Vec::new(),
            cancel_flag: None,
            report: None,
            report_scroll_handle: VirtualListScrollHandle::new(),
            keep_by_group: HashMap::new(),
            tasks,
            update_status: UpdateStatus::Idle,
            tokio_rt,
            clip_threshold_input,
            local_threshold_input,
            audio_threshold_input,
            _subscriptions: subscriptions,
        };
        if auto_check_update {
            app.check_updates(true, cx);
        }
        app
    }

    pub fn recheck_runtime(&mut self) {
        self.runtime_report = check_runtime_resources(&self.app_root, &self.settings);
    }

    pub fn persist_settings(&self) {
        let _ = save_settings(&self.settings);
    }

    pub fn set_language(&mut self, lang: LanguageCode) {
        self.settings.language = lang;
        rust_i18n::set_locale(lang.as_locale());
        self.persist_settings();
    }

    pub fn sync_gpui_theme(&self, cx: &mut App) {
        let mode = match self.settings.theme {
            ThemeMode::Dark => gpui_kit::component::ThemeMode::Dark,
            ThemeMode::Light => gpui_kit::component::ThemeMode::Light,
        };
        gpui_kit::component::Theme::change(mode, None, cx);
    }

    pub fn set_theme(&mut self, mode: ThemeMode, cx: &mut App) {
        self.settings.theme = mode;
        self.sync_gpui_theme(cx);
        self.persist_settings();
    }

    pub fn scan_and_set_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() || self.scanning_media {
            return;
        }
        let mut unique_inputs = Vec::new();
        let mut seen_inputs = HashSet::new();
        for p in paths {
            if (p.is_dir() || p.is_file()) && seen_inputs.insert(p.clone()) {
                unique_inputs.push(p);
            }
        }
        if unique_inputs.is_empty() {
            return;
        }

        self.scanning_media = true;
        self.scan_progress = Some((0, 0));

        let (prog_tx, prog_rx) = mpsc::channel::<(usize, usize)>();
        let (done_tx, done_rx) = mpsc::channel::<Vec<PathBuf>>();
        let inputs_for_thread = unique_inputs.clone();

        std::thread::spawn(move || {
            let mut candidate_files = Vec::new();
            for input in &inputs_for_thread {
                if input.is_file() {
                    candidate_files.push(input.clone());
                } else if input.is_dir() {
                    for entry in walkdir::WalkDir::new(input)
                        .follow_links(false)
                        .into_iter()
                        .filter_map(Result::ok)
                    {
                        if entry.file_type().is_file() {
                            candidate_files.push(entry.into_path());
                        }
                    }
                }
            }

            let total = candidate_files.len();
            let _ = prog_tx.send((0, total));

            let mut media_files = Vec::new();
            let mut seen_media = HashSet::new();
            for (idx, path) in candidate_files.into_iter().enumerate() {
                if classify_media(&path) != MediaCategory::Unknown
                    && seen_media.insert(path.clone())
                {
                    media_files.push(path);
                }
                let done = idx + 1;
                if done % 32 == 0 || done == total {
                    let _ = prog_tx.send((done, total));
                }
            }
            media_files.sort();
            let _ = done_tx.send(media_files);
        });

        cx.spawn(async move |this, cx| {
            loop {
                let mut latest_prog = None;
                while let Ok(p) = prog_rx.try_recv() {
                    latest_prog = Some(p);
                }
                let finished = done_rx.try_recv().ok();
                let should_break = finished.is_some();

                let _ = this.update(cx, |app, cx| {
                    if let Some(p) = latest_prog {
                        app.scan_progress = Some(p);
                    }
                    if let Some(files) = finished {
                        app.scanning_media = false;
                        app.scan_progress = None;
                        app.discovered_count = files.len();
                        app.discovered_files = files;
                        app.selected_paths = unique_inputs.clone();
                    }
                    cx.notify();
                });

                if should_break {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
            }
        })
        .detach();
    }

    pub fn pick_target_folder(&mut self, cx: &mut Context<Self>) {
        if self.picking_folder || self.scanning_media {
            return;
        }
        self.picking_folder = true;

        cx.spawn(async move |this, cx| {
            let folder = cx
                .background_executor()
                .spawn(async move { platform::pick_folder() })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.picking_folder = false;
                if let Some(folder) = folder {
                    app.scan_and_set_paths(vec![folder], cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn start_detection(&mut self, cx: &mut Context<Self>) {
        let Some(first_path) = self.selected_paths.first().cloned() else {
            return;
        };
        if self.discovered_files.is_empty() {
            return;
        }
        self.persist_settings();

        let input_dir = if first_path.is_dir() {
            first_path
        } else {
            first_path.parent().map(PathBuf::from).unwrap_or(first_path)
        };
        let mut cfg = DedupConfig::with_input_dir(input_dir);
        cfg.explicit_files = Some(self.discovered_files.clone());
        cfg.output_dir = self
            .settings
            .resolve_path(&self.app_root, &self.settings.output_dir);
        let cache_dir = self
            .settings
            .resolve_path(&self.app_root, &self.settings.cache_dir);
        cfg.cache_dir = cache_dir.clone();
        cfg.thumbnail_dir = cache_dir.join("thumbnails");
        cfg.model_dir = self
            .settings
            .resolve_path(&self.app_root, &self.settings.model_dir);
        cfg.backbone = self.settings.defaults.backbone;
        cfg.device = self.settings.defaults.device;
        cfg.sampling_mode = self.settings.defaults.sampling_mode;
        cfg.interval_secs = self.settings.defaults.interval_secs;
        cfg.sample_frames_count = self.settings.defaults.sample_frames_count;
        cfg.fast_hash = self.settings.defaults.fast_hash;
        cfg.clip_threshold = self.settings.defaults.clip_threshold;
        cfg.local_match_threshold = self.settings.defaults.local_match_threshold;
        cfg.top_k = self.settings.defaults.top_k;
        cfg.batch_size = self.settings.defaults.batch_size;
        cfg.verify_frames = self.settings.defaults.verify_frames;
        cfg.check_audio = self.settings.defaults.check_audio;
        cfg.audio_threshold = self.settings.defaults.audio_threshold;
        cfg.ffmpeg_path = self.runtime_report.ffmpeg.path.clone();
        cfg.ffprobe_path = self.runtime_report.ffprobe.path.clone();
        cfg.ort_dylib_path = self.runtime_report.ort_lib.path.clone();

        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Some(cancel.clone());
        self.step = WorkflowStep::Detect;
        self.detect_status_text = "正在校验运行环境与配置...".to_string();
        self.detect_warning_text = None;
        self.detect_progress_ratio = 0.0;
        self.cancelling_detection = false;
        self.active_subtasks.clear();
        self.log_lines.clear();

        let (tx, rx) = mpsc::channel::<PipelineEvent>();
        let (done_tx, done_rx) = mpsc::channel::<Result<ReportData, String>>();

        std::thread::spawn(move || {
            let res = run_pipeline(&cfg, &cancel, Some(&tx)).map_err(|e| e.to_string());
            let _ = done_tx.send(res);
        });

        cx.spawn(async move |this, cx| {
            loop {
                let mut drained = Vec::new();
                while let Ok(ev) = rx.try_recv() {
                    drained.push(ev);
                }
                let finished = done_rx.try_recv().ok();

                let should_break = finished.is_some();
                let _ = this.update(cx, |app, cx| {
                    for ev in drained {
                        app.apply_pipeline_event(ev);
                    }
                    if let Some(res) = finished {
                        app.cancel_flag = None;
                        app.cancelling_detection = false;
                        app.active_subtasks.clear();
                        match res {
                            Ok(report) => {
                                app.report = Some(report);
                                app.apply_quick_select(QuickSelectStrategy::Largest);
                                app.step = WorkflowStep::Report;
                            }
                            Err(err) => {
                                app.push_log(format!("[Error] {err}"));
                                app.detect_status_text = format!("失败: {err}");
                            }
                        }
                    }
                    cx.notify();
                });

                if should_break {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
            }
        })
        .detach();
    }

    pub fn cancel_detection(&mut self) {
        if let Some(flag) = &self.cancel_flag {
            flag.store(true, Ordering::Relaxed);
            self.cancelling_detection = true;
            self.active_subtasks.clear();
            self.detect_status_text = "正在取消...".to_string();
        }
    }

    fn apply_pipeline_event(&mut self, ev: PipelineEvent) {
        if self.cancelling_detection
            && !matches!(
                ev,
                PipelineEvent::Cancelled | PipelineEvent::Finished { .. }
            )
        {
            if let PipelineEvent::Log { level, message } = ev {
                self.push_log(format!("[{level:?}] {message}"));
            }
            return;
        }
        match ev {
            PipelineEvent::Discovered { total_media } => {
                self.detect_status_text =
                    format!("已发现 {total_media} 个媒体文件，正在读取元数据...");
                self.push_log(format!("发现媒体文件: {total_media}"));
            }
            PipelineEvent::CacheHit { cached, to_process } => {
                if to_process > 0 {
                    self.detect_status_text =
                        format!("命中缓存 {cached} 项，待处理 {to_process} 项...");
                } else {
                    self.detect_status_text =
                        format!("全部 {cached} 项已命中缓存，准备检索相似项...");
                }
                self.push_log(format!("命中缓存: {cached}, 待处理: {to_process}"));
            }
            PipelineEvent::Progress {
                phase,
                processed,
                total,
                current_file,
            } => {
                if matches!(phase, AnalysisPhase::Embed) {
                    if let Some(ref f) = current_file {
                        self.active_subtasks.remove(&(f.clone(), "抽帧"));
                    }
                    // Keep only the current Embed file active in the "特征" slot.
                    self.active_subtasks.retain(|(p, tag), _| {
                        *tag != "特征" || current_file.as_deref() == Some(p.as_str())
                    });
                } else if matches!(phase, AnalysisPhase::Verify)
                    && current_file.as_deref().is_some_and(|s| {
                        s.starts_with("XFeat") || s.starts_with("SIFT") || s.starts_with("局部特征")
                    })
                {
                    self.active_subtasks.retain(|(_, tag), _| *tag != "校验");
                } else if matches!(phase, AnalysisPhase::Index | AnalysisPhase::Report) {
                    self.active_subtasks.clear();
                }
                self.detect_progress_ratio = if total > 0 {
                    processed as f32 / total as f32
                } else {
                    0.0
                };
                let phase_label = match phase {
                    AnalysisPhase::Load => "读取元数据",
                    AnalysisPhase::Extract => "抽取关键帧",
                    AnalysisPhase::Embed => "计算视觉特征",
                    AnalysisPhase::Index => "检索相似候选",
                    AnalysisPhase::Verify => "局部特征校验",
                    AnalysisPhase::Report => "生成去重报告",
                };
                let short_target = current_file
                    .as_deref()
                    .and_then(|s| std::path::Path::new(s).file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .or(current_file)
                    .unwrap_or_default();
                self.detect_status_text = if short_target.is_empty() {
                    format!("[{phase_label}] {processed}/{total}")
                } else {
                    format!("[{phase_label}] {processed}/{total} · {short_target}")
                };
            }
            PipelineEvent::SubTaskProgress {
                phase,
                current_file,
                processed,
                total,
            } => {
                let tag = match phase {
                    AnalysisPhase::Extract => "抽帧",
                    AnalysisPhase::Embed => "特征",
                    AnalysisPhase::Verify => "校验",
                    _ => "处理",
                };
                if total > 0 && processed >= total {
                    self.active_subtasks.remove(&(current_file, tag));
                } else {
                    self.active_subtasks
                        .insert((current_file, tag), (processed, total));
                }
            }
            PipelineEvent::CandidatesFound {
                dhash_pairs,
                vector_pairs,
            } => {
                self.push_log(format!("候选对: dHash={dhash_pairs}, 向量={vector_pairs}"));
            }
            PipelineEvent::Log { level, message } => {
                if matches!(level, LogLevel::Info) {
                    self.detect_status_text = message.clone();
                } else if matches!(level, LogLevel::Warn) && message.contains("回退") {
                    self.detect_warning_text = Some(message.clone());
                }
                self.push_log(format!("[{level:?}] {message}"));
            }
            PipelineEvent::Finished { report_path } => {
                self.push_log(format!("报告已生成: {}", report_path.display()));
                self.detect_progress_ratio = 1.0;
            }
            PipelineEvent::Cancelled => {
                self.push_log("任务已取消".to_string());
                self.detect_status_text = "已取消".to_string();
            }
        }
    }

    fn push_log(&mut self, line: String) {
        self.log_lines.push(line);
        if self.log_lines.len() > MAX_LOG_LINES {
            let excess = self.log_lines.len() - MAX_LOG_LINES;
            self.log_lines.drain(0..excess);
        }
    }

    pub fn apply_quick_select(&mut self, strategy: QuickSelectStrategy) {
        let Some(report) = &self.report else {
            return;
        };
        self.keep_by_group.clear();
        for group in &report.duplicate_groups {
            if group.items.is_empty() {
                continue;
            }
            let best_idx = match strategy {
                QuickSelectStrategy::Largest => group
                    .items
                    .iter()
                    .enumerate()
                    .max_by_key(|(_, item)| item.file_size)
                    .map(|(i, _)| i)
                    .unwrap_or(0),
                QuickSelectStrategy::HighestResolution => group
                    .items
                    .iter()
                    .enumerate()
                    .max_by_key(|(_, item)| u64::from(item.width) * u64::from(item.height))
                    .map(|(i, _)| i)
                    .unwrap_or(0),
                QuickSelectStrategy::LongestDuration => group
                    .items
                    .iter()
                    .enumerate()
                    .max_by(|(_, a), (_, b)| a.duration_seconds.total_cmp(&b.duration_seconds))
                    .map(|(i, _)| i)
                    .unwrap_or(0),
            };
            let mut set = HashSet::new();
            set.insert(group.items[best_idx].path.clone());
            self.keep_by_group.insert(group.group_id, set);
        }
    }

    pub fn toggle_keep(&mut self, group_id: usize, path: PathBuf) {
        let set = self.keep_by_group.entry(group_id).or_default();
        if !set.remove(&path) {
            set.insert(path);
        }
    }

    pub fn clean_group(&mut self, group_id: usize, cx: &mut Context<Self>) {
        if self.cleaning_files {
            return;
        }
        let Some(report) = &self.report else {
            return;
        };
        let Some(group) = report
            .duplicate_groups
            .iter()
            .find(|g| g.group_id == group_id)
        else {
            return;
        };
        let keep = self.keep_by_group.get(&group_id);
        let to_delete: Vec<PathBuf> = group
            .items
            .iter()
            .filter(|i| !keep.is_some_and(|k| k.contains(&i.path)))
            .map(|i| i.path.clone())
            .collect();
        self.spawn_delete_paths(to_delete, cx);
    }

    pub fn clean_all_unchecked(&mut self, cx: &mut Context<Self>) {
        if self.cleaning_files {
            return;
        }
        let Some(report) = &self.report else {
            return;
        };
        let mut to_delete = Vec::new();
        for group in &report.duplicate_groups {
            let keep = self.keep_by_group.get(&group.group_id);
            for item in &group.items {
                if !keep.is_some_and(|k| k.contains(&item.path)) {
                    to_delete.push(item.path.clone());
                }
            }
        }
        self.spawn_delete_paths(to_delete, cx);
    }

    fn spawn_delete_paths(&mut self, to_delete: Vec<PathBuf>, cx: &mut Context<Self>) {
        if self.cleaning_files || to_delete.is_empty() {
            return;
        }
        self.cleaning_files = true;
        let delete_mode = self.settings.delete_mode;
        let allow_fallback = self.settings.allow_delete_fallback;

        cx.spawn(async move |this, cx| {
            let outcomes = cx
                .background_executor()
                .spawn(async move {
                    platform::delete_media_files(&to_delete, delete_mode, allow_fallback)
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.cleaning_files = false;
                let mut deleted: HashSet<PathBuf> = HashSet::new();
                for o in outcomes {
                    if o.ok {
                        deleted.insert(o.path);
                    } else if let Some(err) = o.error {
                        tracing::warn!("Failed to delete {}: {err}", o.path.display());
                    }
                }
                if let Some(rep) = &mut app.report {
                    for g in &mut rep.duplicate_groups {
                        g.items.retain(|i| !deleted.contains(&i.path));
                    }
                    rep.duplicate_groups.retain(|g| g.items.len() >= 2);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn save_current_task(&mut self) {
        let Some(report) = self.report.clone() else {
            return;
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let task = SavedTask {
            id: format!("task-{now}"),
            created_unix: now,
            scan_dir: report.meta.scan_dir.clone(),
            report,
            keep_by_group: self.keep_by_group.clone(),
        };
        self.tasks.insert(0, task);
        let _ = save_tasks(&self.tasks);
    }

    pub fn open_saved_task(&mut self, task_id: &str) {
        if let Some(task) = self.tasks.iter().find(|t| t.id == task_id).cloned() {
            self.report = Some(task.report);
            self.keep_by_group = task.keep_by_group;
        }
    }

    pub fn delete_saved_task(&mut self, index: usize) {
        if index < self.tasks.len() {
            self.tasks.remove(index);
            let _ = save_tasks(&self.tasks);
        }
    }

    fn spawn_runtime_download<F, Fut>(
        &mut self,
        target: &'static str,
        initial_msg: String,
        cx: &mut Context<Self>,
        task_fn: F,
    ) where
        F: FnOnce(mpsc::Sender<(u64, Option<u64>)>) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Result<String, String>> + Send + 'static,
    {
        if self.runtime_downloading {
            return;
        }
        let Some(rt) = &self.tokio_rt else {
            self.runtime_status_msg = Some("Tokio runtime unavailable".to_string());
            return;
        };
        self.runtime_downloading = true;
        self.runtime_downloading_target = Some(target);
        self.runtime_download_progress = Some((0, None));
        self.runtime_status_msg = Some(initial_msg);

        let (prog_tx, prog_rx) = mpsc::channel::<(u64, Option<u64>)>();
        let (done_tx, done_rx) = mpsc::channel::<Result<String, String>>();
        let handle = rt.handle().clone();

        handle.spawn(async move {
            let res = task_fn(prog_tx).await;
            let _ = done_tx.send(res);
        });

        cx.spawn(async move |this, cx| {
            loop {
                let mut latest_prog = None;
                while let Ok(p) = prog_rx.try_recv() {
                    latest_prog = Some(p);
                }
                let finished = done_rx.try_recv().ok();
                let should_break = finished.is_some();

                let _ = this.update(cx, |app, cx| {
                    if let Some(p) = latest_prog {
                        app.runtime_download_progress = Some(p);
                    }
                    if let Some(res) = finished {
                        app.runtime_downloading = false;
                        app.runtime_downloading_target = None;
                        app.runtime_download_progress = None;
                        match res {
                            Ok(msg) => {
                                app.runtime_status_msg = Some(msg);
                                app.recheck_runtime();
                            }
                            Err(err) => {
                                app.runtime_status_msg = Some(format!("下载失败: {err}"));
                            }
                        }
                    }
                    cx.notify();
                });

                if should_break {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
            }
        })
        .detach();
    }

    pub fn start_ort_download(&mut self, variant: OrtVariant, cx: &mut Context<Self>) {
        let app_root = self.app_root.clone();
        let mirror = self.settings.mirror_preset;
        let cancel = Arc::new(AtomicBool::new(false));
        let (target, label) = match variant {
            OrtVariant::DirectMl => ("ort-gpu", "GPU (DirectML)"),
            OrtVariant::Cpu => ("ort-cpu", "CPU"),
        };
        self.spawn_runtime_download(
            target,
            format!("正在下载 ONNX Runtime ({label})..."),
            cx,
            move |tx| async move {
                download_ort_windows(&app_root, variant, mirror, cancel, move |done, total| {
                    let _ = tx.send((done, total));
                })
                .await
                .map(|dir| format!("ONNX Runtime ({label}) 已安装至 {}", dir.display()))
            },
        );
    }

    pub fn start_model_download(
        &mut self,
        filename: &'static str,
        hf_subpath: &'static str,
        cx: &mut Context<Self>,
    ) {
        let model_dir = self
            .settings
            .resolve_path(&self.app_root, &self.settings.model_dir);
        let mirror = self.settings.mirror_preset;
        let cancel = Arc::new(AtomicBool::new(false));
        self.spawn_runtime_download(
            filename,
            format!("正在下载模型 {filename}..."),
            cx,
            move |tx| async move {
                download_onnx_model(
                    &model_dir,
                    filename,
                    hf_subpath,
                    mirror,
                    cancel,
                    move |done, total| {
                        let _ = tx.send((done, total));
                    },
                )
                .await
                .map(|path| format!("模型已保存至 {}", path.display()))
            },
        );
    }

    pub fn start_ffmpeg_download(&mut self, cx: &mut Context<Self>) {
        let app_root = self.app_root.clone();
        let mirror = self.settings.mirror_preset;
        let cancel = Arc::new(AtomicBool::new(false));
        self.spawn_runtime_download(
            "ffmpeg",
            "正在下载 FFmpeg...".to_string(),
            cx,
            move |tx| async move {
                download_ffmpeg_windows(&app_root, mirror, cancel, move |done, total| {
                    let _ = tx.send((done, total));
                })
                .await
                .map(|dir| format!("FFmpeg 已安装至 {}", dir.display()))
            },
        );
    }

    pub fn check_updates(&mut self, from_auto_check: bool, cx: &mut Context<Self>) {
        if matches!(
            self.update_status,
            UpdateStatus::Checking
                | UpdateStatus::Downloading { .. }
                | UpdateStatus::LaunchingInstaller(_)
        ) {
            return;
        }
        let Some(rt) = &self.tokio_rt else {
            if !from_auto_check {
                self.update_status = UpdateStatus::Error("Tokio runtime unavailable".to_string());
            }
            return;
        };

        self.update_status = UpdateStatus::Checking;
        let mirror = self.settings.mirror_preset;
        let (done_tx, done_rx) = mpsc::channel::<Result<Option<UpdateInfo>, String>>();
        rt.handle().spawn(async move {
            let res = check_for_updates(mirror).await;
            let _ = done_tx.send(res);
        });

        cx.spawn(async move |this, cx| {
            loop {
                if let Ok(res) = done_rx.try_recv() {
                    let _ = this.update(cx, |app, cx| {
                        match res {
                            Ok(Some(info)) => {
                                if app.settings.auto_update && info.installer_asset.is_some() {
                                    app.download_and_install_update(info, cx);
                                } else {
                                    app.update_status = UpdateStatus::Available(info);
                                }
                            }
                            Ok(None) => {
                                app.update_status = UpdateStatus::UpToDate;
                            }
                            Err(err) => {
                                if from_auto_check {
                                    app.update_status = UpdateStatus::Idle;
                                } else {
                                    app.update_status = UpdateStatus::Error(err);
                                }
                            }
                        }
                        cx.notify();
                    });
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
            }
        })
        .detach();
    }

    pub fn download_and_install_update(&mut self, info: UpdateInfo, cx: &mut Context<Self>) {
        let Some(asset) = info.installer_asset.clone() else {
            let _ = opener::open(&info.html_url);
            return;
        };
        if matches!(
            self.update_status,
            UpdateStatus::Downloading { .. } | UpdateStatus::LaunchingInstaller(_)
        ) {
            return;
        }
        let Some(rt) = &self.tokio_rt else {
            self.update_status = UpdateStatus::Error("Tokio runtime unavailable".to_string());
            return;
        };

        let version = info.version.clone();
        self.update_status = UpdateStatus::Downloading {
            version: version.clone(),
            downloaded: 0,
            total: Some(asset.size),
        };

        let (prog_tx, prog_rx) = mpsc::channel::<(u64, Option<u64>)>();
        let (done_tx, done_rx) = mpsc::channel::<Result<PathBuf, String>>();

        rt.handle().spawn(async move {
            let res = download_installer(&asset.download_url, &asset.name, move |done, total| {
                let _ = prog_tx.send((done, total));
            })
            .await;
            let _ = done_tx.send(res);
        });

        cx.spawn(async move |this, cx| {
            loop {
                let mut latest_prog = None;
                while let Ok(p) = prog_rx.try_recv() {
                    latest_prog = Some(p);
                }
                let finished = done_rx.try_recv().ok();
                let should_break = finished.is_some();

                let _ = this.update(cx, |app, cx| {
                    if let Some((downloaded, total)) = latest_prog {
                        app.update_status = UpdateStatus::Downloading {
                            version: version.clone(),
                            downloaded,
                            total,
                        };
                    }
                    if let Some(res) = finished {
                        match res {
                            Ok(installer_path) => {
                                app.update_status =
                                    UpdateStatus::LaunchingInstaller(version.clone());
                                match launch_installer(&installer_path, &app.app_root) {
                                    Ok(()) => {
                                        cx.notify();
                                        std::process::exit(0);
                                    }
                                    Err(err) => {
                                        app.update_status = UpdateStatus::Error(err);
                                    }
                                }
                            }
                            Err(err) => {
                                app.update_status = UpdateStatus::Error(err);
                            }
                        }
                    }
                    cx.notify();
                });

                if should_break {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
            }
        })
        .detach();
    }
}

impl Render for MediaDedupApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = ThemeColors::from_mode(self.settings.theme);

        let main_view: AnyElement = match self.screen {
            AppScreen::Workflow => {
                render_workflow_view(self, window, &colors, cx).into_any_element()
            }
            AppScreen::Tasks => render_tasks_view(self, &colors, cx).into_any_element(),
            AppScreen::Settings => render_settings_view(self, &colors, cx).into_any_element(),
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            .font_family(UI_FONT)
            .bg(colors.window_bg)
            .text_color(colors.text)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                let key = ev.keystroke.key.as_str();
                if ev.keystroke.modifiers.control {
                    match key {
                        "1" => {
                            this.screen = AppScreen::Workflow;
                            cx.notify();
                        }
                        "2" => {
                            this.screen = AppScreen::Tasks;
                            cx.notify();
                        }
                        "3" => {
                            this.screen = AppScreen::Settings;
                            cx.notify();
                        }
                        _ => {}
                    }
                } else if key == "escape" {
                    if this.runtime_modal_open {
                        this.runtime_modal_open = false;
                        cx.notify();
                    } else if this.lang_menu_open || this.theme_menu_open {
                        this.lang_menu_open = false;
                        this.theme_menu_open = false;
                        cx.notify();
                    }
                }
            }))
            .child(render_title_bar(self, &colors, cx))
            .child(div().flex_1().w_full().overflow_hidden().child(main_view))
            .when(self.lang_menu_open || self.theme_menu_open, |el| {
                let is_lang = self.lang_menu_open;
                let current_lang = self.settings.language;
                let current_theme = self.settings.theme;

                el.child(
                    div()
                        .id("titlebar-menu-backdrop")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.lang_menu_open = false;
                                this.theme_menu_open = false;
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .id("titlebar-dropdown-menu")
                                .absolute()
                                .top(px(44.0))
                                .right(if is_lang { px(186.0) } else { px(152.0) })
                                .w(px(148.0))
                                .p(px(6.0))
                                .rounded(px(8.0))
                                .bg(colors.surface)
                                .border_1()
                                .border_color(colors.border_strong)
                                .shadow_lg()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .when(is_lang, |menu| {
                                    menu.child(dropdown_item(
                                        "menu-lang-zh",
                                        "中文",
                                        current_lang == LanguageCode::Zh,
                                        &colors,
                                        cx.listener(|this, _, _, cx| {
                                            this.set_language(LanguageCode::Zh);
                                            this.lang_menu_open = false;
                                            cx.notify();
                                        }),
                                    ))
                                    .child(dropdown_item(
                                        "menu-lang-en",
                                        "English",
                                        current_lang == LanguageCode::En,
                                        &colors,
                                        cx.listener(|this, _, _, cx| {
                                            this.set_language(LanguageCode::En);
                                            this.lang_menu_open = false;
                                            cx.notify();
                                        }),
                                    ))
                                })
                                .when(!is_lang, |menu| {
                                    menu.child(dropdown_item(
                                        "menu-theme-dark",
                                        "Dark",
                                        current_theme == ThemeMode::Dark,
                                        &colors,
                                        cx.listener(|this, _, _, cx| {
                                            this.set_theme(ThemeMode::Dark, cx);
                                            this.theme_menu_open = false;
                                            cx.notify();
                                        }),
                                    ))
                                    .child(dropdown_item(
                                        "menu-theme-light",
                                        "Light",
                                        current_theme == ThemeMode::Light,
                                        &colors,
                                        cx.listener(|this, _, _, cx| {
                                            this.set_theme(ThemeMode::Light, cx);
                                            this.theme_menu_open = false;
                                            cx.notify();
                                        }),
                                    ))
                                }),
                        ),
                )
            })
            .when(self.runtime_modal_open, |el| {
                el.child(
                    div()
                        .id("runtime-modal-backdrop")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(rgba(0x00000099))
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.runtime_modal_open = false;
                            cx.notify();
                        }))
                        .child(render_runtime_modal(self, &colors, cx)),
                )
            })
            .when(self.scanning_media, |el| {
                let (done, total) = self.scan_progress.unwrap_or((0, 0));
                let ratio = if total > 0 {
                    (done as f32 / total as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let count_text = if total > 0 {
                    format!("{done}/{total}")
                } else {
                    "正在统计文件...".to_string()
                };

                el.child(
                    div()
                        .id("media-scan-overlay")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(rgba(0x00000099))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            crate::ui::card(&colors)
                                .flex()
                                .flex_col()
                                .gap(px(12.0))
                                .p(px(22.0))
                                .w(px(380.0))
                                .border_color(colors.border_strong)
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_base()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(colors.text)
                                                .child("处理中"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_family(MONO_FONT)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(colors.accent)
                                                .child(count_text),
                                        ),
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
                                ),
                        ),
                )
            })
    }
}

fn dropdown_item(
    id: &'static str,
    label: &'static str,
    selected: bool,
    colors: &ThemeColors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = colors.surface_hover;
    div()
        .id(id)
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_between()
        .px(px(10.0))
        .py(px(7.0))
        .rounded(px(6.0))
        .bg(if selected {
            colors.accent_bg
        } else {
            rgba(0x00000000)
        })
        .text_sm()
        .font_weight(if selected {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(if selected { colors.accent } else { colors.text })
        .hover(move |s| s.bg(hover_bg))
        .on_click(on_click)
        .child(label)
        .when(selected, |el| {
            el.child(
                gpui_kit::component::Icon::new(gpui_kit::component::IconName::Check)
                    .xsmall()
                    .text_color(colors.accent),
            )
        })
}
