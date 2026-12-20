use crate::error::{AppError, AppResult};
use std::collections::HashMap;
use std::sync::Mutex;

pub const SERVICE: &str = "app.apforge.desktop";

pub trait SecretStore: Send + Sync {
    fn set_secret(&self, account: &str, secret: &str) -> AppResult<()>;
    fn get_secret(&self, account: &str) -> AppResult<Option<String>>;
    fn delete_secret(&self, account: &str) -> AppResult<()>;
    fn has_secret(&self, account: &str) -> AppResult<bool> {
        Ok(self.get_secret(account)?.is_some())
    }
}

/// OS keychain adapter. On macOS this talks to Keychain. On Linux it uses the
/// platform credential store when one is available. This VM is not macOS, so a
/// successful call here is not a Keychain verification.
pub struct OsKeychain;

impl SecretStore for OsKeychain {
    fn set_secret(&self, account: &str, secret: &str) -> AppResult<()> {
        let entry = keyring::Entry::new(SERVICE, account)
            .map_err(|e| AppError::msg(format!("Keychain unavailable: {e}")))?;
        entry
            .set_password(secret)
            .map_err(|e| AppError::msg(format!("Could not save the key: {e}")))
    }

    fn get_secret(&self, account: &str) -> AppResult<Option<String>> {
        let entry = keyring::Entry::new(SERVICE, account)
            .map_err(|e| AppError::msg(format!("Keychain unavailable: {e}")))?;
        match entry.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => Err(AppError::msg(format!("Could not read the key: {err}"))),
        }
    }

    fn delete_secret(&self, account: &str) -> AppResult<()> {
        let entry = keyring::Entry::new(SERVICE, account)
            .map_err(|e| AppError::msg(format!("Keychain unavailable: {e}")))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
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
