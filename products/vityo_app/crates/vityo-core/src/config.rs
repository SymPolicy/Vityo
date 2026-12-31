use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde::{Deserialize, Serialize};

use crate::CoreError;

pub const AGENT_SECRET_SERVICE: &str = "land.vityo.flow-hero.agent";
pub const AGENT_SECRET_ACCOUNT: &str = "openai-compatible";

#[derive(Debug, Clone)]
pub struct ConfigStore {
    root: PathBuf,
}

impl ConfigStore {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn default_user_dir() -> PathBuf {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".vityo")
            .join("workbench")
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn read_theme(&self) -> Result<ThemePref, CoreError> {
        self.read_json_or_default("theme.json")
    }

    pub fn write_theme(&self, theme: ThemePref) -> Result<(), CoreError> {
        self.write_json("theme.json", &theme)
    }

    pub fn read_workspace(&self) -> Result<WorkspacePref, CoreError> {
        self.read_json_or_default("workspace.json")
    }

    pub fn write_workspace(&self, pref: &WorkspacePref) -> Result<(), CoreError> {
        let mut normalized = pref.clone();
        normalized.normalize();
        self.write_json("workspace.json", &normalized)
    }

    pub fn read_toolchain(&self) -> Result<ToolchainPref, CoreError> {
        self.read_json_or_default("toolchain.json")
    }

    pub fn write_toolchain(&self, pref: &ToolchainPref) -> Result<(), CoreError> {
        self.write_json("toolchain.json", pref)
    }

    pub fn read_model_config(&self) -> Result<ModelConfig, CoreError> {
        self.read_json_or_default("model-config.json")
    }

    pub fn write_model_config(&self, config: &ModelConfig) -> Result<(), CoreError> {
        config.validate()?;
        self.write_json("model-config.json", config)
    }

    pub fn read_provider_config(&self) -> Result<serde_json::Value, CoreError> {
        let path = self.root.join("provider.json");
        let content = fs::read_to_string(path)?;
        Ok(serde_json::from_str(&content)?)
    }

    pub fn write_provider_config(
        &self,
        config: &ModelConfig,
        use_bearer_auth: bool,
    ) -> Result<PathBuf, CoreError> {
        config.validate()?;
        let auth = if use_bearer_auth {
            ProviderAuth {
                mode: "bearer_token",
                secret_ref: Some(SecretRef {
                    service: AGENT_SECRET_SERVICE.to_owned(),
                    account: AGENT_SECRET_ACCOUNT.to_owned(),
                }),
            }
        } else {
            ProviderAuth {
                mode: "none",
                secret_ref: None,
            }
        };
        let provider = ProviderFile {
            adapter: "openai_compatible_chat",
            endpoint_base: &config.endpoint_base,
            model: &config.default_model,
            capabilities: ProviderCapabilities {
                context_tokens: config.context_tokens,
                output_tokens: config.output_tokens,
                supports_tools: true,
                max_concurrency: ModelConfig::default_max_concurrency(),
            },
            limits: ProviderLimits {
                max_total_tokens: None,
                max_cost_micros: None,
            },
            auth,
        };
        let path = self.root.join("provider.json");
        self.write_json("provider.json", &provider)?;
        Ok(path)
    }

    fn read_json_or_default<T>(&self, name: &str) -> Result<T, CoreError>
    where
        T: for<'de> Deserialize<'de> + Default,
    {
        let path = self.root.join(name);
        match fs::read_to_string(path) {
            Ok(content) => Ok(serde_json::from_str(&content)?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
            Err(error) => Err(error.into()),
        }
    }

    fn write_json<T: Serialize>(&self, name: &str, value: &T) -> Result<(), CoreError> {
        fs::create_dir_all(&self.root)?;
        let target = self.root.join(name);
        atomic_write(&target, serde_json::to_vec_pretty(value)?.as_slice())
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemePref {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct WorkspacePref {
    pub root: Option<PathBuf>,
    #[serde(default)]
    pub recent: Vec<PathBuf>,
    #[serde(default)]
    pub attached_roots: Vec<PathBuf>,
}

impl WorkspacePref {
    pub fn normalize(&mut self) {
        let mut seen = HashSet::new();
        self.recent.retain(|path| seen.insert(path.clone()));
        self.recent.truncate(12);
        let mut attached_seen = HashSet::new();
        self.attached_roots
            .retain(|path| attached_seen.insert(path.clone()));
        self.attached_roots.truncate(12);
        if let Some(root) = &self.root {
            self.recent.retain(|path| path != root);
            self.recent.insert(0, root.clone());
            self.recent.truncate(12);
            if !self.attached_roots.contains(root) {
                self.attached_roots.insert(0, root.clone());
                self.attached_roots.truncate(12);
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ToolchainPref {
    pub pafio_bin: Option<PathBuf>,
    pub styio_bin: Option<PathBuf>,
    pub styio_lspd_bin: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModelProviderKind {
    Custom,
    DeepSeek,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelConfig {
    pub provider: ModelProviderKind,
    pub endpoint_base: String,
    pub candidates: Vec<String>,
    pub default_model: String,
    pub context_tokens: u32,
    pub output_tokens: Option<u32>,
}

impl Default for ModelConfig {
    fn default() -> Self {
        Self::deepseek()
    }
}

impl ModelConfig {
    pub fn deepseek() -> Self {
        let defaults: serde_json::Value =
            serde_json::from_str(include_str!("../assets/model-defaults.json"))
                .expect("model-defaults.json must be valid");
        Self {
            provider: ModelProviderKind::DeepSeek,
            endpoint_base: defaults["endpoint_base"]
                .as_str()
                .expect("endpoint_base")
                .to_owned(),
            candidates: defaults["candidates"]
                .as_array()
                .expect("candidates")
                .iter()
                .filter_map(|c| c.as_str().map(str::to_owned))
                .collect(),
            default_model: defaults["default_model"]
                .as_str()
                .expect("default_model")
                .to_owned(),
            context_tokens: defaults["context_tokens"].as_u64().expect("context_tokens") as u32,
            output_tokens: defaults["output_tokens"].as_u64().map(|v| v as u32),
        }
    }

    pub fn default_max_concurrency() -> usize {
        let defaults: serde_json::Value =
            serde_json::from_str(include_str!("../assets/model-defaults.json"))
                .expect("model-defaults.json must be valid");
        defaults["max_concurrency"]
            .as_u64()
            .expect("max_concurrency") as usize
    }

    pub fn validate(&self) -> Result<(), CoreError> {
        validate_endpoint(&self.endpoint_base)?;
        if self.default_model.trim().is_empty() {
            return Err(CoreError::InvalidConfig("model must not be empty"));
        }
        if self.context_tokens == 0 {
            return Err(CoreError::InvalidConfig("context tokens must be positive"));
        }
        if self.output_tokens == Some(0)
            || self
                .output_tokens
                .is_some_and(|output| output > self.context_tokens)
        {
            return Err(CoreError::InvalidConfig("invalid output token limit"));
        }
        Ok(())
    }
}

fn validate_endpoint(endpoint: &str) -> Result<(), CoreError> {
    let rest = endpoint
        .strip_prefix("https://")
        .ok_or(CoreError::InvalidConfig("endpoint must use https"))?;
    if rest.is_empty() || rest.chars().any(char::is_whitespace) {
        return Err(CoreError::InvalidConfig("endpoint host must not be empty"));
    }
    if rest.contains('?') || rest.contains('#') {
        return Err(CoreError::InvalidConfig(
            "endpoint must not contain query or fragment",
        ));
    }
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return Err(CoreError::InvalidConfig(
            "endpoint host must not be empty or contain user info",
        ));
    }
    if !valid_url_authority(authority) {
        return Err(CoreError::InvalidConfig("endpoint host or port is invalid"));
    }
    Ok(())
}

fn valid_url_authority(authority: &str) -> bool {
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let Some((host, suffix)) = rest.split_once(']') else {
            return false;
        };
        if host.is_empty() {
            return false;
        }
        if suffix.is_empty() {
            return true;
        }
        let Some(port) = suffix.strip_prefix(':') else {
            return false;
        };
        (host, port)
    } else {
        match authority.split(':').collect::<Vec<_>>().as_slice() {
            [host] => return !host.is_empty(),
            [host, port] => (*host, *port),
            _ => return false,
        }
    };
    !host.is_empty()
        && !port.is_empty()
        && port.len() <= 5
        && port.bytes().all(|byte| byte.is_ascii_digit())
        && port.parse::<u16>().is_ok()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProviderFile<'a> {
    adapter: &'a str,
    endpoint_base: &'a str,
    model: &'a str,
    capabilities: ProviderCapabilities,
    limits: ProviderLimits,
    auth: ProviderAuth,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProviderCapabilities {
    context_tokens: u32,
    output_tokens: Option<u32>,
    supports_tools: bool,
    max_concurrency: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProviderLimits {
    max_total_tokens: Option<u32>,
    max_cost_micros: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProviderAuth {
    mode: &'static str,
    secret_ref: Option<SecretRef>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SecretRef {
    service: String,
    account: String,
}

pub fn atomic_write(path: &Path, contents: &[u8]) -> Result<(), CoreError> {
    let parent = path
        .parent()
        .ok_or(CoreError::InvalidConfig("path has no parent"))?;
    fs::create_dir_all(parent)?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(CoreError::InvalidConfig("path has no file name"))?;
    let temporary = parent.join(format!(".{file_name}.{}.tmp", uuid::Uuid::new_v4()));
    fs::write(&temporary, contents)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(windows)]
    if path.exists() {
        fs::remove_file(path)?;
    }
    fs::rename(&temporary, path)?;
    Ok(())
}

pub trait AgentSecretStore: Send + Sync {
    fn store_token(&self, token: &str) -> Result<(), CoreError>;
    fn delete_token(&self) -> Result<(), CoreError>;
    fn has_token(&self) -> Result<bool, CoreError>;
}

pub struct KeyringAgentSecretStore;

impl AgentSecretStore for KeyringAgentSecretStore {
    fn store_token(&self, token: &str) -> Result<(), CoreError> {
        let entry = keyring::Entry::new(AGENT_SECRET_SERVICE, AGENT_SECRET_ACCOUNT)
            .map_err(|error| CoreError::Agent(error.to_string()))?;
        entry
            .set_password(token)
            .map_err(|error| CoreError::Agent(error.to_string()))
    }

    fn delete_token(&self) -> Result<(), CoreError> {
        let entry = keyring::Entry::new(AGENT_SECRET_SERVICE, AGENT_SECRET_ACCOUNT)
            .map_err(|error| CoreError::Agent(error.to_string()))?;
        entry
            .delete_credential()
            .map_err(|error| CoreError::Agent(error.to_string()))
    }

    fn has_token(&self) -> Result<bool, CoreError> {
        let entry = keyring::Entry::new(AGENT_SECRET_SERVICE, AGENT_SECRET_ACCOUNT)
            .map_err(|error| CoreError::Agent(error.to_string()))?;
        match entry.get_password() {
            Ok(_) => Ok(true),
            Err(_) => Ok(false),
        }
    }
}

#[derive(Default)]
pub struct MemorySecretStore {
    token: Mutex<Option<String>>,
}

impl AgentSecretStore for MemorySecretStore {
    fn store_token(&self, token: &str) -> Result<(), CoreError> {
        *self
            .token
            .lock()
            .map_err(|_| CoreError::Agent("secret store poisoned".into()))? =
            Some(token.to_owned());
        Ok(())
    }

    fn delete_token(&self) -> Result<(), CoreError> {
        *self
            .token
            .lock()
            .map_err(|_| CoreError::Agent("secret store poisoned".into()))? = None;
        Ok(())
    }

    fn has_token(&self) -> Result<bool, CoreError> {
        Ok(self
            .token
            .lock()
            .map_err(|_| CoreError::Agent("secret store poisoned".into()))?
            .is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(name: &str) -> (PathBuf, ConfigStore) {
        let root =
            std::env::temp_dir().join(format!("vityo-core-config-{name}-{}", uuid::Uuid::new_v4()));
        (root.clone(), ConfigStore::new(root))
    }

    #[test]
    fn theme_workspace_and_toolchain_round_trip_atomically() {
        let (root, store) = temp_store("roundtrip");
        store.write_theme(ThemePref::Light).unwrap();
        assert_eq!(store.read_theme().unwrap(), ThemePref::Light);

        let mut workspace = WorkspacePref {
            root: Some(PathBuf::from("/workspace/a")),
            recent: vec![
                PathBuf::from("/workspace/a"),
                PathBuf::from("/workspace/b"),
                PathBuf::from("/workspace/b"),
            ],
            attached_roots: Vec::new(),
        };
        workspace
            .recent
            .extend((0..15).map(|index| PathBuf::from(format!("/w/{index}"))));
        store.write_workspace(&workspace).unwrap();
        let loaded = store.read_workspace().unwrap();
        assert_eq!(loaded.recent.len(), 12);
        assert_eq!(loaded.recent[0], PathBuf::from("/workspace/a"));
        assert_eq!(
            loaded
                .recent
                .iter()
                .filter(|p| p.as_path() == std::path::Path::new("/workspace/b"))
                .count(),
            1
        );

        let toolchain = ToolchainPref {
            pafio_bin: Some(PathBuf::from("/bin/pafio")),
            styio_bin: Some(PathBuf::from("/bin/styio")),
            styio_lspd_bin: None,
        };
        store.write_toolchain(&toolchain).unwrap();
        assert_eq!(store.read_toolchain().unwrap(), toolchain);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(root.join("theme.json"))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn deepseek_defaults_and_validation() {
        let config = ModelConfig::deepseek();
        assert_eq!(config.endpoint_base, "https://api.deepseek.com/v1");
        assert_eq!(config.candidates, ["deepseek-flash", "deepseek-v4-pro"]);
        assert_eq!(config.default_model, "deepseek-flash");
        assert_eq!(config.context_tokens, 1_000_000);
        assert_eq!(config.output_tokens, Some(32_768));
        config.validate().unwrap();

        for endpoint in [
            "http://api.deepseek.com/v1",
            "https://",
            "https://user@example.com/v1",
            "https://user:pass@example.com/v1",
            "https://example.com/v1?x=1",
            "https://example.com/v1#fragment",
        ] {
            let mut invalid = config.clone();
            invalid.endpoint_base = endpoint.to_owned();
            assert!(invalid.validate().is_err(), "{endpoint}");
        }
        for (model, context, output) in [
            ("", 1, None),
            ("model", 0, None),
            ("model", 1, Some(0)),
            ("model", 2, Some(3)),
        ] {
            let mut invalid = config.clone();
            invalid.default_model = model.to_owned();
            invalid.context_tokens = context;
            invalid.output_tokens = output;
            assert!(invalid.validate().is_err());
        }
    }

    #[test]
    fn provider_schema_round_trip_and_contains_no_secret() {
        let (_root, store) = temp_store("provider");
        let path = store
            .write_provider_config(&ModelConfig::deepseek(), true)
            .unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("sk-"));
        let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(value["adapter"], "openai_compatible_chat");
        assert_eq!(value["endpointBase"], "https://api.deepseek.com/v1");
        assert_eq!(value["model"], "deepseek-flash");
        assert_eq!(value["capabilities"]["contextTokens"], 1_000_000);
        assert_eq!(value["capabilities"]["outputTokens"], 32_768);
        assert_eq!(value["capabilities"]["supportsTools"], true);
        assert_eq!(value["capabilities"]["maxConcurrency"], 4);
        assert!(value["limits"]["maxTotalTokens"].is_null());
        assert!(value["limits"]["maxCostMicros"].is_null());
        assert_eq!(value["auth"]["mode"], "bearer_token");
        assert_eq!(value["auth"]["secretRef"]["service"], AGENT_SECRET_SERVICE);
        assert_eq!(value["auth"]["secretRef"]["account"], AGENT_SECRET_ACCOUNT);
        assert_eq!(value.as_object().unwrap().len(), 6);

        store
            .write_provider_config(&ModelConfig::deepseek(), false)
            .unwrap();
        let value = store.read_provider_config().unwrap();
        assert_eq!(value["auth"]["mode"], "none");
        assert!(value["auth"]["secretRef"].is_null());
    }

    #[test]
    fn memory_secret_store_is_write_only_state() {
        let store = MemorySecretStore::default();
        assert!(!store.has_token().unwrap());
        store.store_token("secret-token").unwrap();
        assert!(store.has_token().unwrap());
        store.delete_token().unwrap();
        assert!(!store.has_token().unwrap());
    }
}
