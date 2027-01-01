use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use sha2::{Digest, Sha256};

use crate::crypto::{self, AppState, VaultSession, VaultStatus};
use crate::db;
use crate::error::{MoneyError, MoneyResult};

use super::{BackupResult, BACKUP_HEADER_LEN, BACKUP_MAGIC, MAX_BACKUP_BYTES};

fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let digest = hasher.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Creates an encrypted `.renarbak`/`.moneybak` backup of the currently unlocked vault with SHA-256 integrity header.
pub fn create_backup(state: &AppState, backup_path: &Path) -> MoneyResult<BackupResult> {
    let vault_bytes = {
        let mut guard = state
            .session
            .lock()
            .map_err(|_| MoneyError::Crypto("Lock stato sessione corrotto".to_string()))?;
        let session = guard.as_mut().ok_or(MoneyError::VaultLocked)?;
        crypto::save_session(session)?;
        fs::read(&session.vault_path)?
    };

    let checksum = sha256_bytes(&vault_bytes);
    let len_bytes = (vault_bytes.len() as u64).to_le_bytes();

    let mut out = Vec::with_capacity(BACKUP_HEADER_LEN + vault_bytes.len());
    out.extend_from_slice(BACKUP_MAGIC);
    out.extend_from_slice(&checksum);
    out.extend_from_slice(&len_bytes);
    out.extend_from_slice(&vault_bytes);

    crypto::atomic_write_bytes(backup_path, &out)?;

    Ok(BackupResult {
        path: backup_path.to_string_lossy().to_string(),
        sha256_hex: bytes_to_hex(&checksum),
        size_bytes: out.len() as u64,
        created_at: Utc::now().to_rfc3339(),
    })
}

/// Restores a `.renarbak`/`.moneybak` file after verifying regular-file status (`BASSO-1`),
/// SHA-256 checksum, password, and SQLite integrity.
/// Saves a `pre-restore.bak` snapshot of the existing target vault and rolls back automatically on failure.
pub fn restore_backup(
    state: &AppState,
    backup_path: &Path,
    backup_password: &str,
    target_vault_path: Option<&Path>,
) -> MoneyResult<VaultStatus> {
    let _meta = crypto::ensure_regular_file(backup_path, "File di backup", MAX_BACKUP_BYTES)?;

    let raw = fs::read(backup_path)?;
    if raw.len() < BACKUP_HEADER_LEN {
        return Err(MoneyError::Validation(
            "File backup .renarbak non valido o troncato".to_string(),
        ));
    }
    if &raw[0..5] != BACKUP_MAGIC {
        return Err(MoneyError::Validation(
            "Header backup MNYB1 non riconosciuto".to_string(),
        ));
    }

    let mut expected_sha = [0u8; 32];
    expected_sha.copy_from_slice(&raw[5..37]);

    let mut len_buf = [0u8; 8];
    len_buf.copy_from_slice(&raw[37..45]);
    let expected_len = u64::from_le_bytes(len_buf) as usize;

    let vault_bytes = &raw[BACKUP_HEADER_LEN..];
    if vault_bytes.len() != expected_len {
        return Err(MoneyError::Validation(
            "Dimensione payload backup non corrispondente".to_string(),
        ));
    }

    let actual_sha = sha256_bytes(vault_bytes);
    if actual_sha != expected_sha {
        return Err(MoneyError::Crypto(
            "Checksum SHA-256 del backup non valido: file corrotto".to_string(),
        ));
    }

    // Verify password and SQLite integrity before touching target vault
    let (db_bytes, key, salt) = crypto::decrypt_vault_bytes(vault_bytes, backup_password)?;
    let conn = crypto::deserialize_connection(&db_bytes)?;
    db::ensure_schema_migrations(&conn)?;
    let _: i64 = conn.query_row("SELECT COUNT(*) FROM accounts", [], |r| r.get(0))?;

    let target_path: PathBuf = {
        let guard = state
            .session
            .lock()
            .map_err(|_| MoneyError::Crypto("Lock stato sessione corrotto".to_string()))?;
        if let Some(p) = target_vault_path {
            p.to_path_buf()
        } else if let Some(s) = guard.as_ref() {
            s.vault_path.clone()
        } else {
            return Err(MoneyError::Validation(
                "Specificare il percorso di destinazione del vault da ripristinare".to_string(),
            ));
        }
    };

    let pre_restore_path = target_path.with_extension("pre-restore.bak");
    // NUOVO-BASSO-1: reject symlinks (including dangling symlinks) and non-regular files before reading target
    let had_existing = match fs::symlink_metadata(&target_path) {
        Ok(_) => {
            let _meta = crypto::ensure_regular_file(
                &target_path,
                "File vault di destinazione",
                MAX_BACKUP_BYTES,
            )?;
            true
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(MoneyError::Io(e.to_string())),
    };
    if had_existing {
        let existing_bytes = fs::read(&target_path)?;
        crypto::atomic_write_bytes(&pre_restore_path, &existing_bytes)?;
    }

    if let Err(err) = crypto::atomic_write_bytes(&target_path, vault_bytes) {
        if had_existing && pre_restore_path.exists() {
            if let Ok(rollback_bytes) = fs::read(&pre_restore_path) {
                let _ = crypto::atomic_write_bytes(&target_path, &rollback_bytes);
            }
        }
        return Err(err);
    }

    if pre_restore_path.exists() {
        let _ = fs::remove_file(&pre_restore_path);
    }

    let status = VaultStatus {
        is_unlocked: true,
        vault_path: Some(target_path.to_string_lossy().to_string()),
    };

    let mut guard = state
        .session
        .lock()
        .map_err(|_| MoneyError::Crypto("Lock stato sessione corrotto".to_string()))?;
    *guard = Some(VaultSession {
        vault_path: target_path,
        key,
        salt,
        conn,
    });

    Ok(status)
}
