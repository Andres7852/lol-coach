use std::collections::HashMap;
use std::sync::Mutex;
use thiserror::Error;

pub const SERVICE_NAME: &str = "com.local.lol-ai-coach";
pub const KEY_RIOT_API: &str = "riot_api_key";
pub const KEY_GEMINI_API: &str = "gemini_api_key";

#[derive(Debug, Error)]
pub enum SecretError {
    #[error("OS keyring error: {0}")]
    Keyring(String),
}

pub trait SecretStore: Send + Sync {
    fn get_secret(&self, key: &str) -> Result<Option<String>, SecretError>;
    fn set_secret(&self, key: &str, value: &str) -> Result<(), SecretError>;
    fn delete_secret(&self, key: &str) -> Result<(), SecretError>;
}

pub struct OsKeyringStore;

impl SecretStore for OsKeyringStore {
    fn get_secret(&self, key: &str) -> Result<Option<String>, SecretError> {
        let entry = keyring::Entry::new(SERVICE_NAME, key)
            .map_err(|e| SecretError::Keyring(e.to_string()))?;
        match entry.get_password() {
            Ok(val) if !val.trim().is_empty() => Ok(Some(val)),
            Ok(_) => Ok(None),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(SecretError::Keyring(e.to_string())),
        }
    }

    fn set_secret(&self, key: &str, value: &str) -> Result<(), SecretError> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return self.delete_secret(key);
        }
        let entry = keyring::Entry::new(SERVICE_NAME, key)
            .map_err(|e| SecretError::Keyring(e.to_string()))?;
        entry
            .set_password(trimmed)
            .map_err(|e| SecretError::Keyring(e.to_string()))
    }

    fn delete_secret(&self, key: &str) -> Result<(), SecretError> {
        let entry = keyring::Entry::new(SERVICE_NAME, key)
            .map_err(|e| SecretError::Keyring(e.to_string()))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(SecretError::Keyring(e.to_string())),
        }
    }
}

#[derive(Default)]
pub struct InMemorySecretStore {
    map: Mutex<HashMap<String, String>>,
}

impl SecretStore for InMemorySecretStore {
    fn get_secret(&self, key: &str) -> Result<Option<String>, SecretError> {
        let guard = self
            .map
            .lock()
            .map_err(|_| SecretError::Keyring("lock poisoned".into()))?;
        Ok(guard.get(key).cloned())
    }

    fn set_secret(&self, key: &str, value: &str) -> Result<(), SecretError> {
        let mut guard = self
            .map
            .lock()
            .map_err(|_| SecretError::Keyring("lock poisoned".into()))?;
        let trimmed = value.trim();
        if trimmed.is_empty() {
            guard.remove(key);
        } else {
            guard.insert(key.to_string(), trimmed.to_string());
        }
        Ok(())
    }

    fn delete_secret(&self, key: &str) -> Result<(), SecretError> {
        let mut guard = self
            .map
            .lock()
            .map_err(|_| SecretError::Keyring("lock poisoned".into()))?;
        guard.remove(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_memory_secret_store_roundtrip_and_clear() {
        let store = InMemorySecretStore::default();
        assert_eq!(store.get_secret(KEY_RIOT_API).expect("get"), None);
        store
            .set_secret(KEY_RIOT_API, "  RGAPI-test  ")
            .expect("set");
        assert_eq!(
            store.get_secret(KEY_RIOT_API).expect("get"),
            Some("RGAPI-test".to_string())
        );
        store.set_secret(KEY_RIOT_API, "   ").expect("clear empty");
        assert_eq!(store.get_secret(KEY_RIOT_API).expect("get"), None);
    }
}
