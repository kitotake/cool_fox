//! The process environment behind a trait, so tests never depend on the real one.
//! Like `cmd`'s `if not defined`, an EMPTY value counts as unset.

use std::collections::BTreeMap;

pub trait EnvSource: Send + Sync {
    fn get(&self, key: &str) -> Option<String>;
    /// Every variable (used to build the child's environment).
    fn all(&self) -> Vec<(String, String)>;

    fn is_set(&self, key: &str) -> bool {
        self.get(key).is_some()
    }
}

pub struct SystemEnv;

impl EnvSource for SystemEnv {
    fn get(&self, key: &str) -> Option<String> {
        std::env::var_os(key).map(|v| v.to_string_lossy().into_owned()).filter(|v| !v.is_empty())
    }
    fn all(&self) -> Vec<(String, String)> {
        std::env::vars_os()
            .map(|(k, v)| (k.to_string_lossy().into_owned(), v.to_string_lossy().into_owned()))
            .collect()
    }
}

#[derive(Default, Clone, Debug)]
pub struct MapEnv(pub BTreeMap<String, String>);

impl MapEnv {
    pub fn with(mut self, k: &str, v: &str) -> Self {
        self.0.insert(k.to_string(), v.to_string());
        self
    }
}

impl EnvSource for MapEnv {
    fn get(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned().filter(|v| !v.is_empty())
    }
    fn all(&self) -> Vec<(String, String)> {
        self.0.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    }
}
