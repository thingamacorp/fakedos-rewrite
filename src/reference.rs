use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Reference {
    #[serde(default)]
    pub unix_dispatch: UnixDispatch,
    #[serde(default)]
    pub dispatch: Vec<DispatchRecord>,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub help: Vec<(String, String)>,
    #[serde(default)]
    pub mem: Vec<String>,
    #[serde(default)]
    pub chkdsk: Vec<String>,
    #[serde(default)]
    pub file_contents: BTreeMap<String, String>,
    #[serde(default)]
    pub functions: BTreeMap<String, Function>,
    #[serde(default)]
    pub traces: BTreeMap<String, Vec<TraceEvent>>,
    #[serde(default)]
    pub ghost_commands: Vec<GhostCommand>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct UnixDispatch {
    #[serde(default)]
    pub commands: Vec<String>,
    #[serde(default)]
    pub responses: Vec<UnixResponse>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct UnixResponse {
    pub command: String,
    pub args: String,
    pub events: Vec<TraceEvent>,
    pub unresolved: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DispatchRecord {
    pub command: String,
    pub handler: Option<String>,
    pub events: Vec<TraceEvent>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TraceEvent {
    pub kind: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub ms: u64,
}
#[derive(Clone, Debug, Deserialize)]
pub struct GhostCommand {
    pub case: u32,
    pub text: String,
    pub variants: Vec<String>,
    pub errors: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Function {
    pub address: String,
    pub strings: Vec<Literal>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Literal {
    pub text: String,
}

impl Reference {
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())
    }
    pub fn strings(&self, name: &str) -> Vec<String> {
        self.functions
            .iter()
            .find(|(k, _)| k.contains(name))
            .map(|(_, f)| f.strings.iter().map(|s| s.text.clone()).collect())
            .unwrap_or_default()
    }
}

pub fn default_data() -> PathBuf {
    std::env::var_os("FAKEDOS_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("research/local/recovered"))
}
