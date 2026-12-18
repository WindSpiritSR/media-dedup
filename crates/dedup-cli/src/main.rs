use clap::{Parser, ValueEnum};
use dedup_core::{
    ComputeDevice, DedupConfig, EmbedderBackbone, PipelineEvent, SamplingMode, run_pipeline,
};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliBackbone {
    Clip,
    Dinov2,
}

impl From<CliBackbone> for EmbedderBackbone {
    fn from(val: CliBackbone) -> Self {
        match val {
            CliBackbone::Clip => Self::Clip,
            CliBackbone::Dinov2 => Self::Dinov2,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliDevice {
    Auto,
    Directml,
    Coreml,
    Cuda,
    Cpu,
}

impl From<CliDevice> for ComputeDevice {
    fn from(val: CliDevice) -> Self {
        match val {
            CliDevice::Auto => Self::Auto,
            CliDevice::Directml => Self::DirectMl,
            CliDevice::Coreml => Self::CoreMl,
            CliDevice::Cuda => Self::Cuda,
            CliDevice::Cpu => Self::Cpu,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliSamplingMode {
    Interval,
    Percent,
}

impl From<CliSamplingMode> for SamplingMode {
    fn from(val: CliSamplingMode) -> Self {
        match val {
            CliSamplingMode::Interval => Self::Interval,
            CliSamplingMode::Percent => Self::Percent,
        }
    }
}

const APP_VERSION: &str = match option_env!("DEDUP_APP_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

#[derive(Debug, Parser)]
#[command(
    name = "dedup-cli",
    version = APP_VERSION,
    about = "MediaDedup headless Rust engine CLI"
)]
struct CliArgs {
    #[arg(long)]
    input_dir: PathBuf,
    #[arg(long, default_value = "./results")]
    output_dir: PathBuf,
    #[arg(long, default_value = "./cache")]
    cache_dir: PathBuf,
    #[arg(long, default_value = "./models")]
    model_dir: PathBuf,
    #[arg(long, value_enum, default_value_t = CliBackbone::Clip)]
    backbone: CliBackbone,
    #[arg(long, value_enum, default_value_t = CliDevice::Auto)]
    device: CliDevice,
    #[arg(long, value_enum, default_value_t = CliSamplingMode::Interval)]
    sampling_mode: CliSamplingMode,
    #[arg(long, default_value_t = 2.0)]
    interval: f64,
    #[arg(long, default_value_t = 0.85)]
    clip_threshold: f32,
    #[arg(long, default_value_t = 0.20)]
    local_threshold: f32,
    #[arg(long, default_value_t = 20)]
    top_k: usize,
    #[arg(long, default_value_t = 32)]
    batch_size: usize,
    #[arg(long)]
    ffmpeg: Option<PathBuf>,
    #[arg(long)]
    ffprobe: Option<PathBuf>,
    #[arg(long, default_value_t = false)]
    check_audio: bool,
    #[arg(long, default_value_t = 0.85)]
    audio_threshold: f32,
    #[arg(long, default_value_t = false)]
    no_resume: bool,
    #[arg(long, default_value_t = false)]
    json_events: bool,
}

fn main() {
    tracing_subscriber::fmt::init();
    let args = CliArgs::parse();

    let mut config = DedupConfig::with_input_dir(args.input_dir);
    config.output_dir = args.output_dir;
    config.thumbnail_dir = args.cache_dir.join("thumbnails");
    config.cache_dir = args.cache_dir;
    config.model_dir = args.model_dir;
    config.backbone = args.backbone.into();
    config.device = args.device.into();
    config.sampling_mode = args.sampling_mode.into();
    config.interval_secs = args.interval;
    config.clip_threshold = args.clip_threshold;
    config.local_match_threshold = args.local_threshold;
    config.top_k = args.top_k;
    config.batch_size = args.batch_size;
    config.ffmpeg_path = args.ffmpeg;
    config.ffprobe_path = args.ffprobe;
    config.check_audio = args.check_audio;
    config.audio_threshold = args.audio_threshold;
    config.resume = !args.no_resume;

    let cancel = AtomicBool::new(false);
    let (tx, rx) = mpsc::channel::<PipelineEvent>();
    let json_events = args.json_events;

    let printer = std::thread::spawn(move || {
        for ev in rx {
            if json_events {
                if let Ok(line) = serde_json::to_string(&ev) {
                    println!("{line}");
                }
            } else {
                match ev {
                    PipelineEvent::Discovered { total_media } => {
                        println!("Discovered {total_media} media files");
                    }
                    PipelineEvent::CacheHit { cached, to_process } => {
                        println!("Cache hit: {cached}, to process: {to_process}");
                    }
                    PipelineEvent::Progress {
                        phase,
                        processed,
                        total,
                        ..
                    } => {
                        println!("[{phase:?}] {processed}/{total}");
                    }
                    PipelineEvent::SubTaskProgress { .. } => {}
                    PipelineEvent::CandidatesFound {
                        dhash_pairs,
                        vector_pairs,
                    } => {
                        println!("Candidates: dHash={dhash_pairs}, vector={vector_pairs}");
                    }
                    PipelineEvent::Finished { report_path } => {
                        println!("Report saved: {}", report_path.display());
                    }
                    PipelineEvent::Log { level, message } => {
                        println!("[{level:?}] {message}");
                    }
                    PipelineEvent::Cancelled => {
                        println!("Cancelled");
                    }
                }
            }
        }
    });

    match run_pipeline(&config, &cancel, Some(&tx)) {
        Ok(report) => {
            drop(tx);
            let _ = printer.join();
            println!(
                "Done: {} groups ({:.2}s)",
                report.summary.duplicate_groups, report.summary.processing_time_seconds
            );
        }
        Err(err) => {
            drop(tx);
            let _ = printer.join();
            eprintln!("Error: {err}");
            std::process::exit(1);
        }
    }
}
