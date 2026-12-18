use redb::{Database, TableDefinition};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

use crate::constants::CACHE_DB_FILENAME;
use crate::error::{DedupError, DedupResult};
use crate::hasher::DHashPair;
use crate::types::{
    EmbedderBackbone, MediaCategory, MediaMetadata, NormalizedEmbedding, SamplingMode,
};

const FINGERPRINTS_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("fingerprints");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedFingerprint {
    pub metadata: MediaMetadata,
    pub embedding: Vec<f32>,
    pub dhash_normal: Option<u64>,
    pub dhash_mirror: Option<u64>,
    pub thumbnail_path: Option<PathBuf>,
}

impl CachedFingerprint {
    pub fn into_embedding(&self) -> NormalizedEmbedding {
        NormalizedEmbedding::from_trusted_normalized(self.embedding.clone())
    }

    pub fn dhash_pair(&self) -> Option<DHashPair> {
        match (self.dhash_normal, self.dhash_mirror) {
            (Some(normal), Some(mirror)) => Some(DHashPair { normal, mirror }),
            _ => None,
        }
    }
}

pub struct FingerprintCache {
    db: Database,
}

pub struct CacheKeyParams<'a> {
    pub path: &'a Path,
    pub file_size: u64,
    pub modified_unix_ms: i64,
    pub backbone: EmbedderBackbone,
    pub sampling_mode: SamplingMode,
    pub interval_secs: f64,
    pub sample_frames_count: usize,
    pub frame_size: u32,
}

impl FingerprintCache {
    pub fn open(cache_dir: &Path) -> DedupResult<Self> {
        fs::create_dir_all(cache_dir)?;
        let db_path = cache_dir.join(CACHE_DB_FILENAME);
        let db = Database::create(db_path).map_err(|e| DedupError::Cache(e.to_string()))?;
        let write_txn = db
            .begin_write()
            .map_err(|e| DedupError::Cache(e.to_string()))?;
        {
            let _ = write_txn
                .open_table(FINGERPRINTS_TABLE)
                .map_err(|e| DedupError::Cache(e.to_string()))?;
        }
        write_txn
            .commit()
            .map_err(|e| DedupError::Cache(e.to_string()))?;
        Ok(Self { db })
    }

    pub fn build_key(params: &CacheKeyParams<'_>) -> String {
        let mut hasher = Sha256::new();
        hasher.update(params.path.to_string_lossy().as_bytes());
        hasher.update(params.file_size.to_le_bytes());
        hasher.update(params.modified_unix_ms.to_le_bytes());
        hasher.update(
            format!(
                "{:?}:{:?}:{:.3}:{}:{}",
                params.backbone,
                params.sampling_mode,
                params.interval_secs,
                params.sample_frames_count,
                params.frame_size
            )
            .as_bytes(),
        );
        let digest = hasher.finalize();
        format!("{digest:x}")
    }

    pub fn get(&self, key: &str) -> DedupResult<Option<CachedFingerprint>> {
        let read_txn = self
            .db
            .begin_read()
            .map_err(|e| DedupError::Cache(e.to_string()))?;
        let table = read_txn
            .open_table(FINGERPRINTS_TABLE)
            .map_err(|e| DedupError::Cache(e.to_string()))?;
        let Some(guard) = table
            .get(key)
            .map_err(|e| DedupError::Cache(e.to_string()))?
        else {
            return Ok(None);
        };
        let entry: CachedFingerprint =
            bincode::deserialize(guard.value()).map_err(|e| DedupError::Cache(e.to_string()))?;
        Ok(Some(entry))
    }

    pub fn put(&self, key: &str, entry: &CachedFingerprint) -> DedupResult<()> {
        let encoded = bincode::serialize(entry).map_err(|e| DedupError::Cache(e.to_string()))?;
        let write_txn = self
            .db
            .begin_write()
            .map_err(|e| DedupError::Cache(e.to_string()))?;
        {
            let mut table = write_txn
                .open_table(FINGERPRINTS_TABLE)
                .map_err(|e| DedupError::Cache(e.to_string()))?;
            table
                .insert(key, encoded.as_slice())
                .map_err(|e| DedupError::Cache(e.to_string()))?;
        }
        write_txn
            .commit()
            .map_err(|e| DedupError::Cache(e.to_string()))?;
        Ok(())
    }
}

pub fn stat_media_file(
    path: &Path,
    category: MediaCategory,
) -> DedupResult<(u64, i64, MediaCategory)> {
    let meta = fs::metadata(path)?;
    let size = meta.len();
    let modified_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    Ok((size, modified_ms, category))
}
