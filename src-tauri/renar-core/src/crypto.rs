use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use rand::rngs::OsRng;
use rand::RngCore;
use rusqlite::serialize::OwnedData;
use rusqlite::{ffi, Connection, MAIN_DB};
use serde::Serialize;
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use crate::db;
use crate::error::{MoneyError, MoneyResult};

pub const VAULT_MAGIC: &[u8; 5] = b"MNYV1";
pub const SALT_LEN: usize = 16;
pub const NONCE_LEN: usize = 12;
pub const KEY_LEN: usize = 32;
pub const HEADER_LEN: usize = VAULT_MAGIC.len() + SALT_LEN + NONCE_LEN;
pub const MAX_VAULT_BYTES: u64 = 256 * 1024 * 1024;
pub const MIN_PASSWORD_CHARS: usize = 8;

/// Argon2id parameters per ADR-001 (OWASP minimum: 64 MiB, 3 iterations, 1 lane).
const ARGON2_M_COST_KIB: u32 = 65536;
const ARGON2_T_COST: u32 = 3;
const ARGON2_P_COST: u32 = 1;

#[derive(Debug, Clone, Serialize)]
pub struct VaultStatus {
    pub is_unlocked: bool,
    pub vault_path: Option<String>,
}

/// Active unlocked vault session held in memory.
/// The derived 256-bit key is wrapped in `Zeroizing` so it is wiped on drop/lock.
pub struct VaultSession {
    pub vault_path: PathBuf,
    pub key: Zeroizing<[u8; KEY_LEN]>,
    pub salt: [u8; SALT_LEN],
    pub conn: Connection,
}

/// Shared application state backed by `Arc<Mutex<...>>` so heavy commands can run
/// safely inside `spawn_blocking` without blocking the async runtime or UI thread.
#[derive(Clone)]
pub struct AppState {
    pub session: Arc<Mutex<Option<VaultSession>>>,
    pub unlock_guard: Arc<Mutex<(u32, Option<Instant>)>>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            session: Arc::new(Mutex::new(None)),
            unlock_guard: Arc::new(Mutex::new((0, None))),
        }
    }

    /// Executes a read-only closure against the active vault SQLite connection.
    pub fn with_session_read<F, T>(&self, f: F) -> MoneyResult<T>
    where
        F: FnOnce(&Connection) -> MoneyResult<T>,
    {
        let guard = self
            .session
            .lock()
            .map_err(|_| MoneyError::Crypto("Lock stato sessione corrotto".to_string()))?;
        let session = guard.as_ref().ok_or(MoneyError::VaultLocked)?;
        f(&session.conn)
    }

    /// Executes a mutating closure against the active vault SQLite connection and atomically
    /// persists the encrypted vault to disk. If either `f` or `save_session` fails, the
    /// in-memory SQLite connection is rolled back to its pre-mutation snapshot (`MEDIO-7`).
    pub fn with_session_write<F, T>(&self, f: F) -> MoneyResult<T>
    where
        F: FnOnce(&mut Connection) -> MoneyResult<T>,
    {
        let mut guard = self
            .session
            .lock()
            .map_err(|_| MoneyError::Crypto("Lock stato sessione corrotto".to_string()))?;
        let session = guard.as_mut().ok_or(MoneyError::VaultLocked)?;

        let snapshot = serialize_connection(&mut session.conn)?;
        let result = match f(&mut session.conn) {
            Ok(val) => val,
            Err(err) => {
                if let Err(rb_err) = restore_snapshot(&mut session.conn, &snapshot) {
                    eprintln!("Errore rollback in-memory dopo fallimento operazione: {rb_err}");
                }
                return Err(err);
            }
        };

        if let Err(save_err) = save_session(session) {
            if let Err(rb_err) = restore_snapshot(&mut session.conn, &snapshot) {
                eprintln!("Errore rollback in-memory dopo fallimento save_session: {rb_err}");
            }
            return Err(save_err);
        }

        Ok(result)
    }

    /// Verifies that a vault is currently unlocked without running a DB query.
    pub fn ensure_unlocked(&self) -> MoneyResult<()> {
        let guard = self
            .session
            .lock()
            .map_err(|_| MoneyError::Crypto("Lock stato sessione corrotto".to_string()))?;
        if guard.is_some() {
            Ok(())
        } else {
            Err(MoneyError::VaultLocked)
        }
    }
}

fn restore_snapshot(conn: &mut Connection, snapshot: &[u8]) -> MoneyResult<()> {
    *conn = deserialize_connection(snapshot)?;
    Ok(())
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

/// Validates that `path` exists, is a regular file (not a symlink, directory, or special file),
/// and does not exceed `max_bytes`. Uses `symlink_metadata` to avoid following symlinks (`BASSO-1`).
pub fn ensure_regular_file(path: &Path, label: &str, max_bytes: u64) -> MoneyResult<fs::Metadata> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(MoneyError::NotFound(format!(
                "{label} non trovato: {}",
                path.display()
            )));
        }
        Err(e) => return Err(MoneyError::Io(e.to_string())),
    };

    if meta.file_type().is_symlink() {
        return Err(MoneyError::Validation(format!(
            "{label} non può essere un collegamento simbolico: {}",
            path.display()
        )));
    }
    if !meta.is_file() {
        return Err(MoneyError::Validation(format!(
            "{label} deve essere un file regolare: {}",
            path.display()
        )));
    }
    if meta.len() > max_bytes {
        return Err(MoneyError::Validation(format!(
            "{label} troppo grande ({} byte, massimo {max_bytes} byte)",
            meta.len()
        )));
    }
    Ok(meta)
}

/// Opens `path` as a regular file without following symlinks (`O_NOFOLLOW` on Unix),
/// verifies via `fstat` that it is a regular file within `max_bytes`, and reads its bytes
/// from the same file descriptor (eliminating TOCTOU races).
pub fn read_regular_file_bounded(path: &Path, max_bytes: u64) -> MoneyResult<Vec<u8>> {
    use std::io::Read;

    #[cfg(unix)]
    let file = {
        use std::os::unix::fs::OpenOptionsExt;

        #[cfg(any(target_os = "linux", target_os = "android"))]
        const O_NOFOLLOW_FLAG: i32 = 0o400000;
        #[cfg(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "freebsd",
            target_os = "netbsd",
            target_os = "openbsd",
            target_os = "dragonfly"
        ))]
        const O_NOFOLLOW_FLAG: i32 = 0x0100;
        #[cfg(not(any(
            target_os = "linux",
            target_os = "android",
            target_os = "macos",
            target_os = "ios",
            target_os = "freebsd",
            target_os = "netbsd",
            target_os = "openbsd",
            target_os = "dragonfly"
        )))]
        const O_NOFOLLOW_FLAG: i32 = 0;

        #[cfg(any(target_os = "linux", target_os = "android"))]
        const ELOOP_ERRNO: i32 = 40;
        #[cfg(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "freebsd",
            target_os = "netbsd",
            target_os = "openbsd",
            target_os = "dragonfly"
        ))]
        const ELOOP_ERRNO: i32 = 62;

        if O_NOFOLLOW_FLAG == 0 {
            let _ = ensure_regular_file(path, "File", max_bytes)?;
        }

        match fs::OpenOptions::new()
            .read(true)
            .custom_flags(O_NOFOLLOW_FLAG)
            .open(path)
        {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(MoneyError::NotFound(format!(
                    "File non trovato: {}",
                    path.display()
                )));
            }
            #[cfg(any(
                target_os = "linux",
                target_os = "android",
                target_os = "macos",
                target_os = "ios",
                target_os = "freebsd",
                target_os = "netbsd",
                target_os = "openbsd",
                target_os = "dragonfly"
            ))]
            Err(e) if e.raw_os_error() == Some(ELOOP_ERRNO) => {
                return Err(MoneyError::Validation(format!(
                    "Il file non può essere un collegamento simbolico: {}",
                    path.display()
                )));
            }
            Err(e) => return Err(MoneyError::Io(e.to_string())),
        }
    };

    #[cfg(not(unix))]
    let file = {
        let _ = ensure_regular_file(path, "File", max_bytes)?;
        match fs::File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(MoneyError::NotFound(format!(
                    "File non trovato: {}",
                    path.display()
                )));
            }
            Err(e) => return Err(MoneyError::Io(e.to_string())),
        }
    };

    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(MoneyError::Validation(format!(
            "Il percorso deve essere un file regolare: {}",
            path.display()
        )));
    }
    if meta.len() > max_bytes {
        return Err(MoneyError::Validation(format!(
            "File troppo grande ({} byte, massimo {max_bytes} byte)",
            meta.len()
        )));
    }

    let cap = meta.len().min(max_bytes) as usize;
    let mut buf = Vec::with_capacity(cap);
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut buf)?;
    if buf.len() as u64 > max_bytes {
        return Err(MoneyError::Validation(format!(
            "File troppo grande (supera il massimo di {max_bytes} byte)"
        )));
    }
    Ok(buf)
}

/// Restricts file permissions to owner-only (`0o600`) on Unix/macOS platforms.
pub fn restrict_private_file_permissions(path: &Path) -> MoneyResult<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o600);
        fs::set_permissions(path, perms)?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

fn check_unlock_backoff(state: &AppState) -> MoneyResult<()> {
    let guard = state
        .unlock_guard
        .lock()
        .map_err(|_| MoneyError::Crypto("Lock rate-limit corrotto".to_string()))?;
    if let (_, Some(until)) = *guard {
        let now = Instant::now();
        if now < until {
            let secs = (until - now).as_secs().max(1);
            return Err(MoneyError::Validation(format!(
                "Troppi tentativi errati: riprova tra {secs} secondi"
            )));
        }
    }
    Ok(())
}

fn record_unlock_outcome(state: &AppState, success: bool) {
    if let Ok(mut guard) = state.unlock_guard.lock() {
        if success {
            *guard = (0, None);
        } else {
            let attempts = guard.0.saturating_add(1);
            let until = if attempts >= 3 {
                let shift = (attempts - 3).min(5);
                let delay_secs = (1u64 << shift).min(30);
                Some(Instant::now() + Duration::from_secs(delay_secs))
            } else {
                None
            };
            *guard = (attempts, until);
        }
    }
}

/// Derives a 256-bit encryption key from the master password and 16-byte salt using Argon2id.
pub fn derive_key(password: &str, salt: &[u8; SALT_LEN]) -> MoneyResult<Zeroizing<[u8; KEY_LEN]>> {
    if password.is_empty() {
        return Err(MoneyError::Validation(
            "La password master non può essere vuota".to_string(),
        ));
    }
    let params = Params::new(
        ARGON2_M_COST_KIB,
        ARGON2_T_COST,
        ARGON2_P_COST,
        Some(KEY_LEN),
    )
    .map_err(|e| MoneyError::Crypto(format!("Parametri Argon2id non validi: {e}")))?;

    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    argon2
        .hash_password_into(password.as_bytes(), salt, &mut *key)
        .map_err(|e| MoneyError::Crypto(format!("Derivazione chiave fallita: {e}")))?;
    Ok(key)
}

/// Encrypts raw SQLite bytes into the `.renarvault`/`.moneyvault` binary format:
/// `[MNYV1 (5B)] + [salt (16B)] + [nonce (12B)] + [AES-256-GCM ciphertext]`.
pub fn encrypt_with_key(
    plaintext: &[u8],
    key: &[u8; KEY_LEN],
    salt: &[u8; SALT_LEN],
) -> MoneyResult<Vec<u8>> {
    let mut nonce_bytes = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce_bytes);

    let cipher_key = Key::<Aes256Gcm>::from_slice(key);
    let cipher = Aes256Gcm::new(cipher_key);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(nonce, plaintext)
        .map_err(|e| MoneyError::Crypto(format!("Cifratura AES-256-GCM fallita: {e}")))?;

    let mut out = Vec::with_capacity(HEADER_LEN + ciphertext.len());
    out.extend_from_slice(VAULT_MAGIC);
    out.extend_from_slice(salt);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

/// Decrypts vault bytes using the master password.
/// Returns `(plaintext_sqlite_bytes, derived_key, salt)`.
pub fn decrypt_vault_bytes(
    vault_bytes: &[u8],
    password: &str,
) -> MoneyResult<(Zeroizing<Vec<u8>>, Zeroizing<[u8; KEY_LEN]>, [u8; SALT_LEN])> {
    if vault_bytes.len() < HEADER_LEN + 16 {
        return Err(MoneyError::Crypto(
            "File vault non valido o troncato".to_string(),
        ));
    }
    if &vault_bytes[0..5] != VAULT_MAGIC {
        return Err(MoneyError::Crypto(
            "Formato file non riconosciuto (header MNYV1 mancante)".to_string(),
        ));
    }

    let mut salt = [0u8; SALT_LEN];
    salt.copy_from_slice(&vault_bytes[5..5 + SALT_LEN]);

    let mut nonce_bytes = [0u8; NONCE_LEN];
    nonce_bytes.copy_from_slice(&vault_bytes[5 + SALT_LEN..HEADER_LEN]);

    let ciphertext = &vault_bytes[HEADER_LEN..];
    let key = derive_key(password, &salt)?;

    let cipher_key = Key::<Aes256Gcm>::from_slice(&*key);
    let cipher = Aes256Gcm::new(cipher_key);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let plaintext = cipher.decrypt(nonce, ciphertext).map_err(|_| {
        MoneyError::Crypto("Password errata o file vault danneggiato".to_string())
    })?;

    Ok((Zeroizing::new(plaintext), key, salt))
}

/// Atomically writes `data` to `target_path` via a `.tmp` sibling file created with
/// owner-only permissions (`0o600` on Unix from creation time, preventing TOCTOU per `MEDIO-1`),
/// `sync_all`, and rename. Any failure cleans up the temporary file.
pub fn atomic_write_bytes(target_path: &Path, data: &[u8]) -> MoneyResult<()> {
    if let Some(parent) = target_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let file_name = target_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| MoneyError::Io("Percorso file non valido".to_string()))?;

    let mut rnd = [0u8; 8];
    OsRng.fill_bytes(&mut rnd);
    let suffix: String = rnd.iter().map(|b| format!("{b:02x}")).collect();
    let tmp_path = target_path.with_file_name(format!(".{file_name}.{suffix}.tmp"));

    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }

    let write_res: MoneyResult<()> = (|| {
        let mut tmp_file = opts.open(&tmp_path)?;
        tmp_file.write_all(data)?;
        tmp_file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    // Defense in depth against unusual umask/filesystems
    if let Err(err) = restrict_private_file_permissions(&tmp_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(err) = fs::rename(&tmp_path, target_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(MoneyError::Io(format!(
            "Sostituzione atomica fallita: {err}"
        )));
    }

    Ok(())
}

/// Serializes an in-memory SQLite `Connection` to raw bytes without touching disk.
pub fn serialize_connection(conn: &mut Connection) -> MoneyResult<Zeroizing<Vec<u8>>> {
    let owned = conn.serialize(MAIN_DB)?;
    Ok(Zeroizing::new(owned.to_vec()))
}

/// Deserializes raw SQLite bytes into a writable in-memory `Connection`.
pub fn deserialize_connection(bytes: &[u8]) -> MoneyResult<Connection> {
    if bytes.is_empty() {
        return Err(MoneyError::Database(
            "Buffer SQLite vuoto: impossibile deserializzare".to_string(),
        ));
    }
    let mut conn = Connection::open_in_memory()?;
    let len = bytes.len();
    // SAFETY: `sqlite3_malloc64` allocates SQLite-managed memory freed by `OwnedData::drop` / `sqlite3_deserialize`.
    let owned = unsafe {
        let raw = ffi::sqlite3_malloc64(len as u64).cast::<u8>();
        let ptr = NonNull::new(raw).ok_or_else(|| {
            MoneyError::Database("Allocazione memoria SQLite fallita".to_string())
        })?;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.as_ptr(), len);
        OwnedData::from_raw_nonnull(ptr, len)
    };
    conn.deserialize(MAIN_DB, owned, false)?;
    db::configure_connection(&conn)?;
    Ok(conn)
}

/// Persists the active `VaultSession` to disk atomically using its in-memory key.
pub fn save_session(session: &mut VaultSession) -> MoneyResult<()> {
    let db_bytes = serialize_connection(&mut session.conn)?;
    let encrypted = encrypt_with_key(&db_bytes, &session.key, &session.salt)?;
    atomic_write_bytes(&session.vault_path, &encrypted)
}

/// Creates a brand-new encrypted vault, initializes schema + Italian categories,
/// writes it atomically to disk, and keeps it unlocked in `state`.
pub fn create_vault(state: &AppState, path: &Path, password: &str) -> MoneyResult<VaultStatus> {
    if password.chars().count() < MIN_PASSWORD_CHARS {
        return Err(MoneyError::Validation(format!(
            "La password master deve contenere almeno {MIN_PASSWORD_CHARS} caratteri"
        )));
    }
    if path.exists() {
        return Err(MoneyError::Validation(
            "Il file vault esiste già al percorso selezionato".to_string(),
        ));
    }

    let mut salt = [0u8; SALT_LEN];
    OsRng.fill_bytes(&mut salt);
    let key = derive_key(password, &salt)?;

    let conn = Connection::open_in_memory()?;
    db::configure_connection(&conn)?;
    db::init_schema(&conn)?;
    db::seed_default_categories(&conn)?;

    let mut session = VaultSession {
        vault_path: path.to_path_buf(),
        key,
        salt,
        conn,
    };

    save_session(&mut session)?;

    let status = VaultStatus {
        is_unlocked: true,
        vault_path: Some(path.to_string_lossy().to_string()),
    };

    let mut guard = state
        .session
        .lock()
        .map_err(|_| MoneyError::Crypto("Lock stato sessione corrotto".to_string()))?;
    *guard = Some(session);

    Ok(status)
}

/// Unlocks an existing vault file in memory without modifying the file on disk.
pub fn unlock_vault(state: &AppState, path: &Path, password: &str) -> MoneyResult<VaultStatus> {
    check_unlock_backoff(state)?;
    let _meta = ensure_regular_file(path, "File vault", MAX_VAULT_BYTES)?;

    let vault_bytes = fs::read(path)?;
    let (db_bytes, key, salt) = match decrypt_vault_bytes(&vault_bytes, password) {
        Ok(ok) => ok,
        Err(err) => {
            record_unlock_outcome(state, false);
            return Err(err);
        }
    };
    record_unlock_outcome(state, true);
    let conn = deserialize_connection(&db_bytes)?;
    db::ensure_schema_migrations(&conn)?;

    let session = VaultSession {
        vault_path: path.to_path_buf(),
        key,
        salt,
        conn,
    };

    let status = VaultStatus {
        is_unlocked: true,
        vault_path: Some(path.to_string_lossy().to_string()),
    };

    let mut guard = state
        .session
        .lock()
        .map_err(|_| MoneyError::Crypto("Lock stato sessione corrotto".to_string()))?;
    *guard = Some(session);

    Ok(status)
}

/// Locks the vault and drops/zeroizes the in-memory key and SQLite connection.
pub fn lock_vault(state: &AppState) -> MoneyResult<VaultStatus> {
    let mut guard = state
        .session
        .lock()
        .map_err(|_| MoneyError::Crypto("Lock stato sessione corrotto".to_string()))?;
    *guard = None;

    Ok(VaultStatus {
        is_unlocked: false,
        vault_path: None,
    })
}

/// Changes the master password of the currently unlocked vault, rotating salt and key,
/// and atomically rewriting the vault file on disk. Protected by progressive backoff (`BASSO-3`).
pub fn change_password(
    state: &AppState,
    current_password: &str,
    new_password: &str,
) -> MoneyResult<()> {
    check_unlock_backoff(state)?;

    if new_password.chars().count() < MIN_PASSWORD_CHARS {
        return Err(MoneyError::Validation(format!(
            "La nuova password deve contenere almeno {MIN_PASSWORD_CHARS} caratteri"
        )));
    }

    // NUOVO-BASSO-2: keep lock ordering uniform by releasing `session` guard before
    // acquiring `unlock_guard` in both failure and success branches.
    let candidate_ok = {
        let guard = state
            .session
            .lock()
            .map_err(|_| MoneyError::Crypto("Lock stato sessione corrotto".to_string()))?;
        let session = guard.as_ref().ok_or(MoneyError::VaultLocked)?;

        let candidate_key = derive_key(current_password, &session.salt)?;
        bool::from(candidate_key.ct_eq(&*session.key))
    };

    if !candidate_ok {
        record_unlock_outcome(state, false);
        return Err(MoneyError::Crypto(
            "Password attuale non corretta".to_string(),
        ));
    }
    record_unlock_outcome(state, true);

    let mut new_salt = [0u8; SALT_LEN];
    OsRng.fill_bytes(&mut new_salt);
    let new_key = derive_key(new_password, &new_salt)?;

    let mut guard = state
        .session
        .lock()
        .map_err(|_| MoneyError::Crypto("Lock stato sessione corrotto".to_string()))?;
    let session = guard.as_mut().ok_or(MoneyError::VaultLocked)?;

    let db_bytes = serialize_connection(&mut session.conn)?;
    let encrypted = encrypt_with_key(&db_bytes, &new_key, &new_salt)?;
    atomic_write_bytes(&session.vault_path, &encrypted)?;

    session.salt = new_salt;
    session.key = new_key;

    Ok(())
}

/// Returns the current lock/unlock status of the vault.
pub fn vault_status(state: &AppState) -> MoneyResult<VaultStatus> {
    let guard = state
        .session
        .lock()
        .map_err(|_| MoneyError::Crypto("Lock stato sessione corrotto".to_string()))?;
    Ok(match guard.as_ref() {
        Some(s) => VaultStatus {
            is_unlocked: true,
            vault_path: Some(s.vault_path.to_string_lossy().to_string()),
        },
        None => VaultStatus {
            is_unlocked: false,
            vault_path: None,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_vault_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("renar_test_{name}_{nanos}.renarvault"))
    }

    #[test]
    fn test_argon2_aes_roundtrip_and_no_plaintext() {
        let path = temp_vault_path("roundtrip");
        let state = AppState::new();
        let password = "SuperSecretPassword2026!";

        create_vault(&state, &path, password).expect("create_vault should succeed");

        let raw_disk = fs::read(&path).expect("vault file should exist");
        assert_eq!(&raw_disk[0..5], VAULT_MAGIC);
        assert!(raw_disk.len() > HEADER_LEN);
        let raw_str = String::from_utf8_lossy(&raw_disk);
        assert!(!raw_str.contains("SQLite format 3"));
        assert!(!raw_str.contains("Stipendio"));
        assert!(!raw_str.contains("Spesa Alimentare"));

        let locked = lock_vault(&state).unwrap();
        assert!(!locked.is_unlocked);

        let unlocked = unlock_vault(&state, &path, password).expect("unlock should succeed");
        assert!(unlocked.is_unlocked);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn test_wrong_password_fails_cleanly_without_corrupting_vault() {
        let path = temp_vault_path("wrong_pw");
        let state = AppState::new();
        let password = "CorrectPassword123";

        create_vault(&state, &path, password).unwrap();
        let original_bytes = fs::read(&path).unwrap();
        lock_vault(&state).unwrap();

        let err = unlock_vault(&state, &path, "WrongPassword999").unwrap_err();
        assert!(err.to_string().contains("Password errata"));

        let after_bytes = fs::read(&path).unwrap();
        assert_eq!(original_bytes, after_bytes);

        unlock_vault(&state, &path, password).unwrap();
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn test_change_password_rotates_key_and_salt() {
        let path = temp_vault_path("change_pw");
        let state = AppState::new();
        create_vault(&state, &path, "OldPassword123").unwrap();

        change_password(&state, "OldPassword123", "NewPassword456").unwrap();
        lock_vault(&state).unwrap();

        assert!(unlock_vault(&state, &path, "OldPassword123").is_err());
        assert!(unlock_vault(&state, &path, "NewPassword456").is_ok());

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn test_create_vault_rejects_short_password_and_emoji_bytes() {
        let path = temp_vault_path("short_pw");
        let state = AppState::new();
        let err = create_vault(&state, &path, "short7").unwrap_err();
        assert!(err.to_string().contains("almeno 8 caratteri"));
        assert!(!path.exists());

        // BASSO-4: 4 emojis = 16 UTF-8 bytes, but only 4 characters -> MUST be rejected
        let emoji_pw = "🔑🔐🔒🛡";
        assert_eq!(emoji_pw.len(), 16);
        assert_eq!(emoji_pw.chars().count(), 4);
        let err_emoji = create_vault(&state, &path, emoji_pw).unwrap_err();
        assert!(err_emoji.to_string().contains("almeno 8 caratteri"));
        assert!(!path.exists());
    }

    #[test]
    fn test_unlock_vault_rate_limit_backoff() {
        let path = temp_vault_path("backoff");
        let state = AppState::new();
        create_vault(&state, &path, "CorrectPass123").unwrap();
        lock_vault(&state).unwrap();

        for _ in 0..3 {
            assert!(unlock_vault(&state, &path, "WrongPass123").is_err());
        }

        let blocked = unlock_vault(&state, &path, "CorrectPass123").unwrap_err();
        assert!(blocked.to_string().contains("Troppi tentativi errati"));

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn test_change_password_rate_limit_backoff() {
        let path = temp_vault_path("change_pw_backoff");
        let state = AppState::new();
        create_vault(&state, &path, "CorrectPass123").unwrap();

        for _ in 0..3 {
            assert!(change_password(&state, "WrongPass123", "NewValidPass456").is_err());
        }

        let blocked = change_password(&state, "CorrectPass123", "NewValidPass456").unwrap_err();
        assert!(blocked.to_string().contains("Troppi tentativi errati"));

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn test_atomic_write_permissions_and_cleanup_on_error() {
        let dir = std::env::temp_dir().join(format!(
            "renar_atomic_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("secret.csv");

        atomic_write_bytes(&file, b"sensitive").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"sensitive");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        // Rename onto an existing directory fails -> must clean up any .tmp file
        let target_dir = dir.join("as_dir");
        fs::create_dir_all(&target_dir).unwrap();
        assert!(atomic_write_bytes(&target_dir, b"fail").is_err());

        let tmp_leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(tmp_leftovers.is_empty(), "No .tmp leftovers allowed");

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn test_ensure_regular_file_rejects_symlink() {
        let dir = std::env::temp_dir().join(format!(
            "renar_sym_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let real = dir.join("real.renarvault");
        let link = dir.join("link.renarvault");
        fs::write(&real, b"data").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();

        let err = ensure_regular_file(&link, "File vault", 1024).unwrap_err();
        assert!(err.to_string().contains("collegamento simbolico"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_with_session_write_rolls_back_ram_on_save_failure() {
        let dir = std::env::temp_dir().join(format!(
            "renar_rb_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("vault.renarvault");
        let state = AppState::new();
        create_vault(&state, &path, "StrongPass123").unwrap();

        // Point vault_path at a directory so save_session / atomic_write_bytes fails
        let bad_target = dir.join("is_a_dir");
        fs::create_dir_all(&bad_target).unwrap();
        {
            let mut guard = state.session.lock().unwrap();
            guard.as_mut().unwrap().vault_path = bad_target;
        }

        let err = state
            .with_session_write(|conn| {
                db::create_account(
                    conn,
                    db::CreateAccountInput {
                        name: "ContoFantasma".to_string(),
                        account_type: db::AccountType::Checking,
                        currency: Some("EUR".to_string()),
                        account_number: None,
                        initial_balance_cents: 50000,
                    },
                )
            })
            .unwrap_err();
        assert!(err.to_string().contains("Sostituzione atomica fallita"));

        // RAM state must be rolled back: no account exists!
        let accounts = state
            .with_session_read(|conn| db::list_accounts(conn, true))
            .unwrap();
        assert!(accounts.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
