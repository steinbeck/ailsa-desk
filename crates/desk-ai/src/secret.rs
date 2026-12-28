//! API keys: kept in the key store of the operating system, never printed, never written down.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Mutex, PoisonError};
use zeroize::Zeroizing;

/// A key or token. It can be used, but not shown by accident.
#[derive(Clone)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(text: impl Into<String>) -> Self {
        Self(Zeroizing::new(text.into().trim().to_owned()))
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(…)")
    }
}

/// Where keys are kept. `connection` is the id of a connection in the settings, never a key.
pub trait KeyStore: Send + Sync {
    fn get(&self, connection: &str) -> Result<Option<Secret>, KeyStoreError>;
    fn set(&self, connection: &str, key: &Secret) -> Result<(), KeyStoreError>;
    fn forget(&self, connection: &str) -> Result<(), KeyStoreError>;
}

/// The key store did not work, for example because it is locked or, on Linux, not installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyStoreError(pub String);

impl fmt::Display for KeyStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for KeyStoreError {}

/// Keychain on macOS, Credential Manager on Windows, Secret Service on Linux.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemKeys;

const SERVICE: &str = "Ailsa-Desk";

impl SystemKeys {
    fn entry(connection: &str) -> Result<keyring::Entry, KeyStoreError> {
        keyring::Entry::new(SERVICE, connection).map_err(|e| KeyStoreError(e.to_string()))
    }
}

impl KeyStore for SystemKeys {
    fn get(&self, connection: &str) -> Result<Option<Secret>, KeyStoreError> {
        match Self::entry(connection)?.get_password() {
            Ok(key) => Ok(Some(Secret::new(key))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(KeyStoreError(e.to_string())),
        }
    }
    fn set(&self, connection: &str, key: &Secret) -> Result<(), KeyStoreError> {
        Self::entry(connection)?.set_password(key.expose()).map_err(|e| KeyStoreError(e.to_string()))
    }
    fn forget(&self, connection: &str) -> Result<(), KeyStoreError> {
        match Self::entry(connection)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(KeyStoreError(e.to_string())),
        }
    }
}

/// Keys in memory, for tests and for systems without a key store: gone when the app ends.
#[derive(Default)]
pub struct MemoryKeys(Mutex<HashMap<String, Secret>>);

impl KeyStore for MemoryKeys {
    fn get(&self, connection: &str) -> Result<Option<Secret>, KeyStoreError> {
        Ok(self.0.lock().unwrap_or_else(PoisonError::into_inner).get(connection).cloned())
    }
    fn set(&self, connection: &str, key: &Secret) -> Result<(), KeyStoreError> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).insert(connection.to_owned(), key.clone());
        Ok(())
    }
    fn forget(&self, connection: &str) -> Result<(), KeyStoreError> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).remove(connection);
        Ok(())
    }
}

/// Takes known secrets out of text before it is shown or stored. Services like to quote the key in their complaint.
#[derive(Debug, Clone, Default)]
pub(crate) struct Scrubber(Vec<Secret>);

impl Scrubber {
    pub fn new(secrets: Vec<Secret>) -> Self {
        Self(secrets.into_iter().filter(|s| s.expose().len() >= 8).collect())
    }
    pub fn clean(&self, text: &str) -> String {
        let mut text = text.to_owned();
        for secret in &self.0 {
            if text.contains(secret.expose()) {
                text = text.replace(secret.expose(), "[key]");
            }
        }
        text
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_not_printed() {
        let s = Secret::new(" sk-marker-123456 \n");
        assert_eq!(format!("{s:?} {:?}", Some(&s)), "Secret(…) Some(Secret(…))");
        assert_eq!(s.expose(), "sk-marker-123456");
        assert_eq!(Scrubber::new(vec![s]).clean("bad key sk-marker-123456!"), "bad key [key]!");
    }

    /// Only on the machines of the CI: on a computer in use this would touch the user's own key store, and Linux
    /// machines without a desktop have none.
    #[test]
    fn the_store_of_the_system_keeps_and_forgets_a_key() {
        if std::env::var_os("CI").is_none() || cfg!(target_os = "linux") {
            return;
        }
        let connection = format!("test-{}", std::process::id());
        let keys = SystemKeys;
        assert!(keys.get(&connection).expect("readable").is_none());
        keys.set(&connection, &Secret::new("sk-ä-1")).expect("writable");
        assert_eq!(keys.get(&connection).expect("readable").map(|k| k.expose().to_owned()), Some("sk-ä-1".to_owned()));
        keys.forget(&connection).expect("removable");
        keys.forget(&connection).expect("forgetting twice is no error");
        assert!(keys.get(&connection).expect("readable").is_none());
    }
}
