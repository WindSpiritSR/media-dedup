use dedup_core::DeleteMode;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct DeleteOutcome {
    pub path: PathBuf,
    pub ok: bool,
    pub error: Option<String>,
}

pub fn pick_folder() -> Option<PathBuf> {
    rfd::FileDialog::new().pick_folder()
}

pub fn open_with_system_default(path: &Path) -> Result<(), String> {
    let owned = path.to_path_buf();
    std::thread::spawn(move || {
        if let Err(err) = opener::open(&owned) {
            tracing::warn!("Failed to open {}: {err}", owned.display());
        }
    });
    Ok(())
}

pub fn delete_media_files(
    paths: &[PathBuf],
    mode: DeleteMode,
    allow_permanent_fallback: bool,
) -> Vec<DeleteOutcome> {
    paths
        .iter()
        .map(|path| delete_single(path, mode, allow_permanent_fallback))
        .collect()
}

fn delete_single(path: &Path, mode: DeleteMode, allow_permanent_fallback: bool) -> DeleteOutcome {
    if !path.exists() {
        return DeleteOutcome {
            path: path.to_path_buf(),
            ok: false,
            error: Some("File not found".into()),
        };
    }

    let result = match mode {
        DeleteMode::Trash => match trash::delete(path) {
            Ok(()) => Ok(()),
            Err(trash_err) if allow_permanent_fallback => {
                std::fs::remove_file(path).map_err(|e| format!("{trash_err}; fallback failed: {e}"))
            }
            Err(trash_err) => Err(trash_err.to_string()),
        },
        DeleteMode::Permanent => std::fs::remove_file(path).map_err(|e| e.to_string()),
    };

    match result {
        Ok(()) => DeleteOutcome {
            path: path.to_path_buf(),
            ok: true,
            error: None,
        },
        Err(err) => DeleteOutcome {
            path: path.to_path_buf(),
            ok: false,
            error: Some(err),
        },
    }
}
