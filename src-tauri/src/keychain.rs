use crate::error::{AppError, AppResult};
use once_cell::sync::Lazy;
use std::collections::HashMap;
use std::sync::Mutex;

pub const SERVICE: &str = "app.apforge.desktop";

/// Process-local cache for OS Keychain lookups so repeated UI reads (settings,
/// search, onboarding) do not repeatedly hit macOS SecurityAgent IPC.
static KEYCHAIN_CACHE: Lazy<Mutex<HashMap<String, Option<String>>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

pub trait SecretStore: Send + Sync {
    fn set_secret(&self, account: &str, secret: &str) -> AppResult<()>;
    fn get_secret(&self, account: &str) -> AppResult<Option<String>>;
    fn delete_secret(&self, account: &str) -> AppResult<()>;
    fn has_secret(&self, account: &str) -> AppResult<bool> {
        Ok(self.get_secret(account)?.is_some())
    }
}

/// OS credential store. On macOS this talks to Keychain. A successful call is a
/// Keychain check only when the process is running on macOS.
pub struct OsKeychain;

fn env_secret(account: &str) -> Option<String> {
    let key = match account {
        "mineru_api" => "APFORGE_MINERU_API_KEY",
        "llm_api" => "APFORGE_LLM_API_KEY",
        "embedding_api" => "APFORGE_EMBEDDING_API_KEY",
        _ => return None,
    };
    std::env::var(key).ok().filter(|v| !v.trim().is_empty())
}

impl SecretStore for OsKeychain {
    fn set_secret(&self, account: &str, secret: &str) -> AppResult<()> {
        if env_secret(account).is_some() {
            return Ok(());
        }
        let entry = keyring::Entry::new(SERVICE, account)
            .map_err(|e| AppError::msg(format!("Keychain unavailable: {e}")))?;
        entry
            .set_password(secret)
            .map_err(|e| AppError::msg(format!("Could not save the key: {e}")))?;
        if let Ok(mut cache) = KEYCHAIN_CACHE.lock() {
            cache.insert(account.to_string(), Some(secret.to_string()));
        }
        Ok(())
    }

    fn get_secret(&self, account: &str) -> AppResult<Option<String>> {
        if let Some(value) = env_secret(account) {
            return Ok(Some(value));
        }
        if let Ok(cache) = KEYCHAIN_CACHE.lock() {
            if let Some(cached) = cache.get(account) {
                return Ok(cached.clone());
            }
        }
        let entry = keyring::Entry::new(SERVICE, account)
            .map_err(|e| AppError::msg(format!("Keychain unavailable: {e}")))?;
        let fetched = match entry.get_password() {
            Ok(value) => Some(value),
            Err(keyring::Error::NoEntry) => None,
            Err(err) => return Err(AppError::msg(format!("Could not read the key: {err}"))),
        };
        if let Ok(mut cache) = KEYCHAIN_CACHE.lock() {
            cache.insert(account.to_string(), fetched.clone());
        }
        Ok(fetched)
    }

    fn delete_secret(&self, account: &str) -> AppResult<()> {
        let entry = keyring::Entry::new(SERVICE, account)
            .map_err(|e| AppError::msg(format!("Keychain unavailable: {e}")))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => {
                if let Ok(mut cache) = KEYCHAIN_CACHE.lock() {
                    cache.insert(account.to_string(), None);
                }
                Ok(())
            }
            Err(err) => Err(AppError::msg(format!("Could not remove the key: {err}"))),
        }
    }
}

/// In-memory stand-in used by tests and by mock mode when the OS store is absent.
#[derive(Default)]
pub struct MemoryKeychain {
    inner: Mutex<HashMap<String, String>>,
}

impl SecretStore for MemoryKeychain {
    fn set_secret(&self, account: &str, secret: &str) -> AppResult<()> {
        self.inner
            .lock()
            .map_err(|_| AppError::msg("Keychain lock failed"))?
            .insert(account.to_string(), secret.to_string());
        Ok(())
    }

    fn get_secret(&self, account: &str) -> AppResult<Option<String>> {
        Ok(self
            .inner
            .lock()
            .map_err(|_| AppError::msg("Keychain lock failed"))?
            .get(account)
            .cloned())
    }

    fn delete_secret(&self, account: &str) -> AppResult<()> {
        self.inner
            .lock()
            .map_err(|_| AppError::msg("Keychain lock failed"))?
            .remove(account);
        Ok(())
    }
}

pub fn mineru_account() -> &'static str {
    "mineru_api"
}

pub fn llm_account() -> &'static str {
    "llm_api"
}

pub fn embedding_account() -> &'static str {
    "embedding_api"
}
