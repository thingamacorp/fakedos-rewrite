use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};

#[derive(Clone, Debug, Deserialize)]
pub struct UnixEntry {
    pub name: String,
    pub directory: bool,
    pub executable: bool,
    pub size: u64,
    pub permissions: String,
    pub content: Option<String>,
}
#[derive(Clone, Debug, Default, Deserialize)]
pub struct UnixFs {
    pub directories: BTreeMap<String, Vec<UnixEntry>>,
}
impl UnixFs {
    pub fn load(path: &Path) -> Result<Self, String> {
        serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())
    }
}
