use std::{fs, path::{Path, PathBuf}, time::Duration};

use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use directories::ProjectDirs;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;
use zeroize::Zeroize;

const SCHEMA_VERSION: i64 = 1;
const APP_QUALIFIER: &str = "dev";
const APP_ORGANIZATION: &str = "Ali";
const APP_NAME: &str = "Minecraft-Rust";

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("Password hashing failed")]
    PasswordHash,
    #[error("Email or password is incorrect")]
    InvalidCredentials,
    #[error("Email is already registered")]
    EmailTaken,
    #[error("Game username is invalid")]
    InvalidUsername,
    #[error("Email is invalid")]
    InvalidEmail,
    #[error("Password must contain at least 12 characters")]
    WeakPassword,
    #[error("Stored password hash is invalid")]
    CorruptPasswordHash,
    #[error("Database integrity check failed: {0}")]
    Integrity(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Account {
    pub id: String,
    pub email: String,
    pub game_username: String,
    pub created_at: String,
}

pub struct Store {
    connection: Connection,
    path: PathBuf,
}

impl Store {
    /// Opens the per-user application database and applies safe SQLite settings.
    pub fn open_default() -> Result<Self, StoreError> {
        let dirs = ProjectDirs::from(APP_QUALIFIER, APP_ORGANIZATION, APP_NAME)
            .ok_or_else(|| std::io::Error::other("Could not resolve application data directory"))?;
        Self::open(dirs.data_dir().join("profiles.sqlite3"))
    }

    /// Opens a database at an explicit path. Useful for tests and portable setups.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
            set_private_dir_permissions(parent)?;
        }

        let connection = Connection::open(&path)?;
        connection.busy_timeout(Duration::from_secs(10))?;
        connection.pragma_update(None, "foreign_keys", "ON")?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "synchronous", "FULL")?;
        connection.pragma_update(None, "secure_delete", "ON")?;
        connection.pragma_update(None, "trusted_schema", "OFF")?;

        let mut store = Self { connection, path };
        store.migrate()?;
        store.check_integrity()?;
        set_private_file_permissions(&store.path)?;
        Ok(store)
    }

    pub fn database_path(&self) -> &Path {
        &self.path
    }

    fn migrate(&mut self) -> Result<(), StoreError> {
        let current: i64 = self.connection.pragma_query_value(
            None,
            "user_version",
            |row| row.get(0),
        )?;

        if current > SCHEMA_VERSION {
            return Err(StoreError::Integrity(format!(
                "Database schema {current} is newer than supported schema {SCHEMA_VERSION}"
            )));
        }

        if current < 1 {
            let tx = self.connection.transaction()?;
            tx.execute_batch(
                "CREATE TABLE local_accounts (
                    id TEXT PRIMARY KEY NOT NULL,
                    email TEXT NOT NULL COLLATE NOCASE UNIQUE,
                    password_hash TEXT NOT NULL,
                    game_username TEXT NOT NULL,
                    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
                    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
                );
                CREATE INDEX idx_local_accounts_email ON local_accounts(email COLLATE NOCASE);
                PRAGMA user_version = 1;"
            )?;
            tx.commit()?;
        }
        Ok(())
    }

    fn check_integrity(&self) -> Result<(), StoreError> {
        let result: String = self.connection.query_row(
            "PRAGMA quick_check(1)",
            [],
            |row| row.get(0),
        )?;
        if result != "ok" {
            return Err(StoreError::Integrity(result));
        }
        Ok(())
    }

    /// Creates a local launcher account. The password is never stored in plaintext.
    pub fn register(
        &mut self,
        email: &str,
        password: &mut String,
        game_username: &str,
    ) -> Result<Account, StoreError> {
        let email = match normalize_email(email) {
            Ok(value) => value,
            Err(error) => {
                password.zeroize();
                return Err(error);
            }
        };
        if let Err(error) = validate_username(game_username) {
            password.zeroize();
            return Err(error);
        }
        if password.chars().count() < 12 {
            password.zeroize();
            return Err(StoreError::WeakPassword);
        }

        let salt = SaltString::generate(&mut OsRng);
        let password_hash = match Argon2::default().hash_password(password.as_bytes(), &salt) {
            Ok(hash) => hash.to_string(),
            Err(_) => {
                password.zeroize();
                return Err(StoreError::PasswordHash);
            }
        };
        password.zeroize();

        let id = Uuid::new_v4().to_string();
        let result = self.connection.execute(
            "INSERT INTO local_accounts (id, email, password_hash, game_username)
             VALUES (?1, ?2, ?3, ?4)",
            params![id, email, password_hash, game_username],
        );

        match result {
            Ok(_) => self.get_account_by_id(&id)?.ok_or(StoreError::InvalidCredentials),
            Err(rusqlite::Error::SqliteFailure(code, _))
                if code.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                Err(StoreError::EmailTaken)
            }
            Err(error) => Err(StoreError::Database(error)),
        }
    }

    /// Verifies a local account password and returns its saved game profile.
    pub fn login(
        &self,
        email: &str,
        password: &mut String,
    ) -> Result<Account, StoreError> {
        let normalized = match normalize_email(email) {
            Ok(value) => value,
            Err(_) => {
                password.zeroize();
                return Err(StoreError::InvalidCredentials);
            }
        };

        let row: Option<(String, String, String, String)> = match self.connection
            .query_row(
                "SELECT id, email, password_hash, game_username
                 FROM local_accounts WHERE email = ?1 COLLATE NOCASE",
                params![normalized],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()
        {
            Ok(row) => row,
            Err(error) => {
                password.zeroize();
                return Err(StoreError::Database(error));
            }
        };

        let Some((id, stored_email, encoded_hash, game_username)) = row else {
            password.zeroize();
            return Err(StoreError::InvalidCredentials);
        };

        let parsed_hash = match PasswordHash::new(&encoded_hash) {
            Ok(hash) => hash,
            Err(_) => {
                password.zeroize();
                return Err(StoreError::CorruptPasswordHash);
            }
        };
        let verified = Argon2::default()
            .verify_password(password.as_bytes(), &parsed_hash)
            .is_ok();
        password.zeroize();

        if !verified {
            return Err(StoreError::InvalidCredentials);
        }

        let created_at: String = self.connection.query_row(
            "SELECT created_at FROM local_accounts WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )?;

        Ok(Account {
            id,
            email: stored_email,
            game_username,
            created_at,
        })
    }

    /// Updates the game name saved for a local account.
    pub fn update_game_username(
        &mut self,
        account_id: &str,
        game_username: &str,
    ) -> Result<(), StoreError> {
        validate_username(game_username)?;
        let changed = self.connection.execute(
            "UPDATE local_accounts
             SET game_username = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')
             WHERE id = ?2",
            params![game_username, account_id],
        )?;
        if changed == 0 {
            return Err(StoreError::InvalidCredentials);
        }
        Ok(())
    }

    pub fn get_account_by_id(&self, account_id: &str) -> Result<Option<Account>, StoreError> {
        let account = self.connection.query_row(
            "SELECT id, email, game_username, created_at
             FROM local_accounts WHERE id = ?1",
            params![account_id],
            |row| {
                Ok(Account {
                    id: row.get(0)?,
                    email: row.get(1)?,
                    game_username: row.get(2)?,
                    created_at: row.get(3)?,
                })
            },
        ).optional()?;
        Ok(account)
    }
}

fn normalize_email(email: &str) -> Result<String, StoreError> {
    let value = email.trim().to_ascii_lowercase();
    if value.len() > 254
        || value.is_empty()
        || value.contains(char::is_whitespace)
        || value.matches('@').count() != 1
        || !value.split('@').nth(1).is_some_and(|domain| domain.contains('.'))
    {
        return Err(StoreError::InvalidEmail);
    }
    Ok(value)
}

fn validate_username(username: &str) -> Result<(), StoreError> {
    let valid = (3..=16).contains(&username.len())
        && username.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if valid { Ok(()) } else { Err(StoreError::InvalidUsername) }
}

#[cfg(unix)]
fn set_private_dir_permissions(path: &Path) -> Result<(), std::io::Error> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn set_private_dir_permissions(_path: &Path) -> Result<(), std::io::Error> {
    Ok(())
}

#[cfg(unix)]
fn set_private_file_permissions(path: &Path) -> Result<(), std::io::Error> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
fn set_private_file_permissions(_path: &Path) -> Result<(), std::io::Error> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn register_login_and_persist_profile() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("profiles.sqlite3");
        let account = {
            let mut store = Store::open(&path).unwrap();
            let mut password = "correct horse battery staple".to_owned();
            let account = store.register("Ali@example.com", &mut password, "AliPlayer").unwrap();
            assert!(password.is_empty());
            let mut wrong = "incorrect password".to_owned();
            assert!(matches!(store.login("ali@example.com", &mut wrong), Err(StoreError::InvalidCredentials)));
            let mut correct = "correct horse battery staple".to_owned();
            let logged_in = store.login("ALI@example.com", &mut correct).unwrap();
            assert_eq!(logged_in.id, account.id);
            assert_eq!(logged_in.game_username, "AliPlayer");
            account
        };

        let store = Store::open(&path).unwrap();
        let loaded = store.get_account_by_id(&account.id).unwrap().unwrap();
        assert_eq!(loaded, account);
    }

    #[test]
    fn rejects_weak_password_and_invalid_username() {
        let dir = tempdir().unwrap();
        let mut store = Store::open(dir.path().join("profiles.sqlite3")).unwrap();
        let mut weak = "short".to_owned();
        assert!(matches!(store.register("ali@example.com", &mut weak, "AliPlayer"), Err(StoreError::WeakPassword)));
        let mut strong = "correct horse battery staple".to_owned();
        assert!(matches!(store.register("ali@example.com", &mut strong, "bad name"), Err(StoreError::InvalidUsername)));
    }

    #[test]
    fn duplicate_email_is_rejected_case_insensitively() {
        let dir = tempdir().unwrap();
        let mut store = Store::open(dir.path().join("profiles.sqlite3")).unwrap();
        let mut first = "correct horse battery staple".to_owned();
        store.register("ali@example.com", &mut first, "AliPlayer").unwrap();
        let mut second = "another correct horse".to_owned();
        assert!(matches!(store.register("ALI@example.com", &mut second, "OtherPlayer"), Err(StoreError::EmailTaken)));
    }
}
