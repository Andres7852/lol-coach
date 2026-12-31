use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use thiserror::Error;

pub const MAX_COMPRESSED_BYTES: u64 = 150 * 1024 * 1024;
pub const MAX_DECOMPRESSED_BYTES: u64 = 400 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum SnapshotError {
    #[error("Network error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("SQLite error: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("SHA-256 mismatch: expected {expected}, got {actual}")]
    HashMismatch { expected: String, actual: String },
    #[error("Snapshot integrity check failed")]
    IntegrityFailed,
    #[error("Invalid manifest filename: {0}")]
    InvalidFilename(String),
    #[error("Snapshot exceeds allowed size limit")]
    SizeLimitExceeded,
    #[error("Invalid manifest URL (must be https://)")]
    InvalidUrl,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotManifest {
    pub schema_version: i64,
    pub snapshot_version: String,
    pub patch: String,
    pub full_patch: Option<String>,
    pub built_at: String,
    pub filename: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SnapshotMeta {
    pub snapshot_version: String,
    pub patch: String,
    pub built_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "status")]
pub enum SyncStatus {
    Updated { meta: SnapshotMeta },
    UpToDate { meta: SnapshotMeta },
    OfflineFallback { meta: Option<SnapshotMeta>, reason: String },
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn is_safe_filename(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.contains("..")
        && name.ends_with(".zst")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

pub fn read_local_snapshot_meta(snapshot_path: &Path) -> Result<Option<SnapshotMeta>, SnapshotError> {
    if !snapshot_path.is_file() {
        return Ok(None);
    }
    let conn = Connection::open_with_flags(
        snapshot_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let mut stmt = conn.prepare("SELECT key, value FROM meta")?;
    let pairs: HashMap<String, String> = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .filter_map(Result::ok)
        .collect();

    let (Some(version), Some(patch), Some(built_at)) = (
        pairs.get("snapshot_version"),
        pairs.get("patch"),
        pairs.get("built_at"),
    ) else {
        return Ok(None);
    };
    Ok(Some(SnapshotMeta {
        snapshot_version: version.clone(),
        patch: patch.clone(),
        built_at: built_at.clone(),
    }))
}

pub fn verify_sqlite_integrity(path: &Path) -> Result<bool, SnapshotError> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let check: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    Ok(check == "ok")
}

pub fn install_compressed_snapshot(
    compressed: &[u8],
    manifest: &SnapshotManifest,
    data_dir: &Path,
) -> Result<SnapshotMeta, SnapshotError> {
    if !is_safe_filename(&manifest.filename) {
        return Err(SnapshotError::InvalidFilename(manifest.filename.clone()));
    }
    let actual_len = compressed.len() as u64;
    if actual_len > MAX_COMPRESSED_BYTES || manifest.size_bytes > MAX_COMPRESSED_BYTES {
        return Err(SnapshotError::SizeLimitExceeded);
    }
    let actual_sha = sha256_hex(compressed);
    if !actual_sha.eq_ignore_ascii_case(&manifest.sha256) {
        return Err(SnapshotError::HashMismatch {
            expected: manifest.sha256.clone(),
            actual: actual_sha,
        });
    }

    std::fs::create_dir_all(data_dir)?;
    let decoder = zstd::stream::read::Decoder::new(compressed)?;
    let mut limited = decoder.take(MAX_DECOMPRESSED_BYTES + 1);
    let mut decompressed = Vec::new();
    limited.read_to_end(&mut decompressed)?;
    if decompressed.len() as u64 > MAX_DECOMPRESSED_BYTES {
        return Err(SnapshotError::SizeLimitExceeded);
    }

    let tmp_name = format!("snapshot.{}.tmp", std::process::id());
    let tmp_path = data_dir.join(tmp_name);
    let final_path = data_dir.join("snapshot.db");
    if let Err(e) = std::fs::write(&tmp_path, &decompressed) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(SnapshotError::Io(e));
    }

    let valid = verify_sqlite_integrity(&tmp_path).unwrap_or(false);
    if !valid {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(SnapshotError::IntegrityFailed);
    }

    if let Err(e) = std::fs::rename(&tmp_path, &final_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(SnapshotError::Io(e));
    }
    Ok(SnapshotMeta {
        snapshot_version: manifest.snapshot_version.clone(),
        patch: manifest.patch.clone(),
        built_at: manifest.built_at.clone(),
    })
}

fn asset_url_from_manifest(manifest_url: &str, filename: &str) -> Result<String, SnapshotError> {
    if !manifest_url.starts_with("https://") {
        return Err(SnapshotError::InvalidUrl);
    }
    if !is_safe_filename(filename) {
        return Err(SnapshotError::InvalidFilename(filename.to_string()));
    }
    let base = manifest_url
        .rsplit_once('/')
        .map(|(b, _)| b)
        .ok_or(SnapshotError::InvalidUrl)?;
    Ok(format!("{base}/{filename}"))
}

pub async fn sync_snapshot_if_newer(
    manifest_url: &str,
    data_dir: &Path,
    client: &reqwest::Client,
) -> SyncStatus {
    let local_path = data_dir.join("snapshot.db");
    let local_meta = read_local_snapshot_meta(&local_path).ok().flatten();

    if !manifest_url.starts_with("https://") {
        return SyncStatus::OfflineFallback {
            meta: local_meta,
            reason: SnapshotError::InvalidUrl.to_string(),
        };
    }

    let manifest_resp = match client.get(manifest_url).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            return SyncStatus::OfflineFallback {
                meta: local_meta,
                reason: format!("HTTP {} al consultar manifest.json", r.status().as_u16()),
            };
        }
        Err(e) => {
            return SyncStatus::OfflineFallback {
                meta: local_meta,
                reason: e.to_string(),
            };
        }
    };

    let manifest = match manifest_resp.json::<SnapshotManifest>().await {
        Ok(m) => m,
        Err(e) => {
            return SyncStatus::OfflineFallback {
                meta: local_meta,
                reason: format!("manifest.json inválido: {e}"),
            };
        }
    };

    if manifest.size_bytes > MAX_COMPRESSED_BYTES {
        return SyncStatus::OfflineFallback {
            meta: local_meta,
            reason: SnapshotError::SizeLimitExceeded.to_string(),
        };
    }

    if let Some(ref current) = local_meta {
        if current.snapshot_version == manifest.snapshot_version {
            return SyncStatus::UpToDate {
                meta: current.clone(),
            };
        }
    }

    let asset_url = match asset_url_from_manifest(manifest_url, &manifest.filename) {
        Ok(u) => u,
        Err(e) => {
            return SyncStatus::OfflineFallback {
                meta: local_meta,
                reason: e.to_string(),
            };
        }
    };

    let bytes = match client.get(&asset_url).send().await {
        Ok(r) if r.status().is_success() => match r.bytes().await {
            Ok(b) if b.len() as u64 <= MAX_COMPRESSED_BYTES => b,
            Ok(_) => {
                return SyncStatus::OfflineFallback {
                    meta: local_meta,
                    reason: SnapshotError::SizeLimitExceeded.to_string(),
                };
            }
            Err(e) => {
                return SyncStatus::OfflineFallback {
                    meta: local_meta,
                    reason: e.to_string(),
                };
            }
        },
        Ok(r) => {
            return SyncStatus::OfflineFallback {
                meta: local_meta,
                reason: format!("HTTP {} descargando snapshot", r.status().as_u16()),
            };
        }
        Err(e) => {
            return SyncStatus::OfflineFallback {
                meta: local_meta,
                reason: e.to_string(),
            };
        }
    };

    let data_dir_owned = data_dir.to_path_buf();
    match tokio::task::spawn_blocking(move || {
        install_compressed_snapshot(&bytes, &manifest, &data_dir_owned)
    })
    .await
    {
        Ok(Ok(meta)) => SyncStatus::Updated { meta },
        Ok(Err(e)) => SyncStatus::OfflineFallback {
            meta: local_meta,
            reason: e.to_string(),
        },
        Err(e) => SyncStatus::OfflineFallback {
            meta: local_meta,
            reason: e.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn make_valid_snapshot_bytes(version: &str, patch: &str) -> (Vec<u8>, SnapshotManifest) {
        let dir = tempdir().expect("tempdir");
        let db_path = dir.path().join("src.db");
        let conn = Connection::open(&db_path).expect("open");
        conn.execute_batch(
            "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .expect("create meta");
        conn.execute("INSERT INTO meta (key, value) VALUES ('snapshot_version', ?1)", [version])
            .expect("insert version");
        conn.execute("INSERT INTO meta (key, value) VALUES ('patch', ?1)", [patch])
            .expect("insert patch");
        conn.execute(
            "INSERT INTO meta (key, value) VALUES ('built_at', '2026-12-31T09:00:00Z')",
            [],
        )
        .expect("insert built_at");
        drop(conn);

        let raw = std::fs::read(&db_path).expect("read db");
        let compressed = zstd::stream::encode_all(raw.as_slice(), 3).expect("compress");
        let sha = sha256_hex(&compressed);
        let manifest = SnapshotManifest {
            schema_version: 1,
            snapshot_version: version.into(),
            patch: patch.into(),
            full_patch: Some(format!("{patch}.1")),
            built_at: "2026-12-31T09:00:00Z".into(),
            filename: "snapshot.db.zst".into(),
            size_bytes: compressed.len() as u64,
            sha256: sha,
        };
        (compressed, manifest)
    }

    #[test]
    fn install_compressed_snapshot_verifies_sha_and_swaps() {
        let dir = tempdir().expect("tempdir");
        let (bytes, manifest) = make_valid_snapshot_bytes("16.1-20261231", "16.1");
        let meta = install_compressed_snapshot(&bytes, &manifest, dir.path()).expect("install");
        assert_eq!(meta.patch, "16.1");
        assert_eq!(
            read_local_snapshot_meta(&dir.path().join("snapshot.db")).expect("read"),
            Some(meta)
        );
    }

    #[test]
    fn hash_mismatch_rejects_and_keeps_existing_snapshot() {
        let dir = tempdir().expect("tempdir");
        let (bytes, manifest) = make_valid_snapshot_bytes("16.1-old", "16.1");
        install_compressed_snapshot(&bytes, &manifest, dir.path()).expect("install old");

        let mut bad_manifest = manifest.clone();
        bad_manifest.snapshot_version = "16.2-bad".into();
        bad_manifest.sha256 = "0".repeat(64);
        let err = install_compressed_snapshot(&bytes, &bad_manifest, dir.path()).unwrap_err();
        assert!(matches!(err, SnapshotError::HashMismatch { .. }));

        let meta = read_local_snapshot_meta(&dir.path().join("snapshot.db"))
            .expect("read")
            .expect("meta exists");
        assert_eq!(meta.snapshot_version, "16.1-old");
    }

    #[test]
    fn rejects_unsafe_filenames_and_http_urls() {
        assert!(!is_safe_filename("../evil.zst"));
        assert!(!is_safe_filename("%2e%2e%2fevil.zst"));
        assert!(!is_safe_filename("a?b=1.zst"));
        assert!(is_safe_filename("snapshot.db.zst"));
        assert!(matches!(
            asset_url_from_manifest("http://evil.com/manifest.json", "snapshot.db.zst"),
            Err(SnapshotError::InvalidUrl)
        ));
    }
}
