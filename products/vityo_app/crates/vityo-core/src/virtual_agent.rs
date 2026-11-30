use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::{Sender, channel},
    },
    thread::JoinHandle,
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{CoreError, config::ConfigStore};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileEntry {
    pub id: String,
    pub agent_id: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub fast: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelCatalogEntry {
    pub id: String,
    pub display_name: String,
    pub provider: Option<String>,
    pub efforts: Vec<String>,
    pub supports_fast: bool,
    pub default_profile_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCatalogEntry {
    pub id: String,
    pub display_name: String,
    pub installed: bool,
    pub profiles: Vec<ProfileEntry>,
    pub models: Vec<ModelCatalogEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtualAgentCatalog {
    pub va_bin: Option<PathBuf>,
    pub registry_path: Option<PathBuf>,
    pub agents: Vec<AgentCatalogEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentSelection {
    pub agent_id: String,
    pub profile_id: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default)]
    pub fast: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedAgentSelection {
    pub profile_id: String,
    pub patch: Option<Value>,
    pub model: String,
    pub effort: Option<String>,
    pub fast: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VaLinkMode {
    Ready,
    Running,
    Unavailable(String),
    Error(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum VaEvent {
    TextDelta(String),
    ToolActivity(String),
    Status(String),
    TurnComplete {
        stop_reason: Option<String>,
        truncated: bool,
    },
    Error(String),
    PermissionRequest {
        rpc_id: Value,
        title: String,
        options: Vec<(String, String)>,
    },
    ServerClosed,
}

struct PendingRequest {
    method: String,
    tx: Sender<Result<Value, String>>,
}

type PendingRequests = Arc<Mutex<HashMap<u64, PendingRequest>>>;

#[derive(Debug, Clone, PartialEq, Eq)]
struct CanonicalProfileId {
    harness: String,
    provider: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    fast: bool,
}

pub fn locate_va_binary() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("VA_BIN")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    {
        return Some(path);
    }
    if let Some(path) = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| home.join(".local/bin/va"))
        .filter(|p| p.is_file())
    {
        return Some(path);
    }
    find_on_path(if cfg!(windows) { "va.exe" } else { "va" })
}

fn find_on_path(binary: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        let candidate = dir.join(binary);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn locate_registry_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("VIRTUAL_AGENT_HOME")
        .map(PathBuf::from)
        .map(|p| p.join("registry.json"))
        .filter(|p| p.is_file())
    {
        return Some(path);
    }
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| home.join(".virtual-agent/registry.json"))
        .filter(|p| p.is_file())
}

impl VirtualAgentCatalog {
    pub fn discover() -> Result<Self, CoreError> {
        let va_bin = locate_va_binary();
        let registry_path = locate_registry_path();
        let registry = registry_path
            .as_ref()
            .map(|path| -> Result<Value, CoreError> {
                Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
            })
            .transpose()?;
        let find = va_bin.as_ref().and_then(|binary| run_va_find(binary).ok());
        Ok(Self::from_parts(va_bin, registry_path, registry, find))
    }

    pub fn from_parts(
        va_bin: Option<PathBuf>,
        registry_path: Option<PathBuf>,
        registry: Option<Value>,
        find: Option<Value>,
    ) -> Self {
        let registry_agents = registry
            .as_ref()
            .and_then(|value| value.get("agents"))
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let registry_profiles = registry
            .as_ref()
            .and_then(|value| value.get("profiles"))
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let registered_installed = installed_registered_ids(find.as_ref());

        let mut profiles_by_agent: BTreeMap<String, Vec<ProfileEntry>> = BTreeMap::new();
        let mut profile_providers: HashMap<String, Option<String>> = HashMap::new();
        for (profile_id, profile) in &registry_profiles {
            if json_direct_flag(profile, "disabled") || json_direct_flag(profile, "retired") {
                continue;
            }
            let agent_id = profile
                .get("agent")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if agent_id.is_empty() {
                continue;
            }
            let canonical = parse_canonical_profile_id(profile_id);
            let (model, provider_override) = normalize_profile_model(profile, &canonical);
            let effort = normalize_effort(
                profile
                    .get("effort")
                    .and_then(Value::as_str)
                    .or(canonical.effort.as_deref()),
            )
            .or(canonical.effort.clone());
            let fast = canonical.fast
                || json_flag(profile, "fast")
                || json_flag(profile, "supportsFast")
                || model
                    .as_deref()
                    .is_some_and(|model| model.ends_with("-fast"))
                || profile_id.ends_with("-fast");
            profile_providers.insert(profile_id.clone(), provider_override);
            profiles_by_agent
                .entry(agent_id.to_owned())
                .or_default()
                .push(ProfileEntry {
                    id: profile_id.clone(),
                    agent_id: agent_id.to_owned(),
                    model,
                    effort,
                    fast,
                });
        }

        let mut agents = Vec::new();
        for (agent_id, agent_spec) in &registry_agents {
            if json_direct_flag(agent_spec, "disabled") || json_direct_flag(agent_spec, "retired") {
                profiles_by_agent.remove(agent_id);
                continue;
            }
            let mut profiles = profiles_by_agent.remove(agent_id).unwrap_or_default();
            profiles.sort_by(|left, right| left.id.cmp(&right.id));
            let display_name = agent_spec
                .get("clientName")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .or_else(|| infer_harness_display_name(&profiles))
                .unwrap_or_else(|| humanize_agent_id(agent_id));
            let installed = registered_installed.contains(agent_id);
            let agent_declares_effort = profiles.iter().any(|profile| profile.effort.is_some())
                || json_contains_text(agent_spec, "{effort}")
                || agent_spec.get("effortModelSuffixes").is_some();
            let agent_fast = agent_fast_capable(agent_spec, &profiles);
            let mut agent_efforts = profiles
                .iter()
                .filter_map(|profile| profile.effort.clone())
                .collect::<Vec<_>>();
            if agent_declares_effort {
                for fallback in ["Low", "Medium", "High"] {
                    if !agent_efforts.iter().any(|effort| effort == fallback) {
                        agent_efforts.push(fallback.into());
                    }
                }
            }
            agent_efforts.sort_by_key(|effort| effort_rank(effort));
            agent_efforts.dedup();
            let mut grouped: BTreeMap<String, (Option<String>, Vec<ProfileEntry>)> =
                BTreeMap::new();
            for profile in profiles.clone() {
                let Some(model) = profile.model.clone() else {
                    continue;
                };
                let canonical = parse_canonical_profile_id(&profile.id);
                let provider = profile_providers
                    .get(&profile.id)
                    .cloned()
                    .flatten()
                    .or(canonical.provider)
                    .or_else(|| infer_provider_from_model(&model));
                let group = grouped.entry(model).or_default();
                if group.0.is_none() {
                    group.0 = provider;
                }
                group.1.push(profile);
            }
            let mut models = Vec::new();
            for (model, (provider, mut entries)) in grouped {
                entries.sort_by(|left, right| left.id.cmp(&right.id));
                let efforts = agent_efforts.clone();
                let supports_fast = agent_fast || entries.iter().any(|entry| entry.fast);
                let default_profile_id = entries
                    .first()
                    .map(|entry| entry.id.clone())
                    .unwrap_or_default();
                models.push(ModelCatalogEntry {
                    display_name: display_model_name(&model),
                    id: model,
                    provider,
                    efforts,
                    supports_fast,
                    default_profile_id,
                });
            }
            models.sort_by(|left, right| left.display_name.cmp(&right.display_name));
            agents.push(AgentCatalogEntry {
                id: agent_id.clone(),
                display_name,
                installed,
                profiles,
                models,
            });
        }
        agents.sort_by(|left, right| {
            right
                .installed
                .cmp(&left.installed)
                .then_with(|| left.display_name.cmp(&right.display_name))
        });
        Self {
            va_bin,
            registry_path,
            agents,
        }
    }

    pub fn default_selection(&self) -> Option<AgentSelection> {
        let agent = self
            .agents
            .iter()
            .find(|agent| agent.installed && !agent.profiles.is_empty())
            .or_else(|| self.agents.iter().find(|agent| !agent.profiles.is_empty()))?;
        let profile = agent.profiles.first()?;
        Some(AgentSelection {
            agent_id: agent.id.clone(),
            profile_id: profile.id.clone(),
            model: profile.model.clone().unwrap_or_else(|| profile.id.clone()),
            effort: profile.effort.clone(),
            fast: profile.fast,
        })
    }

    pub fn resolve_selection(
        &self,
        selection: &AgentSelection,
    ) -> Result<ResolvedAgentSelection, CoreError> {
        let agent = self
            .agents
            .iter()
            .find(|agent| agent.id == selection.agent_id)
            .ok_or_else(|| {
                CoreError::Validation(format!("unknown agent: {}", selection.agent_id))
            })?;
        let desired_effort = selection.effort.as_deref().map(normalize_effort_str);
        let exact = agent.profiles.iter().find(|profile| {
            profile.model.as_deref() == Some(selection.model.as_str())
                && match &desired_effort {
                    Some(effort) => profile.effort.as_deref() == Some(effort.as_str()),
                    None => true,
                }
        });
        let same_model = agent
            .profiles
            .iter()
            .find(|profile| profile.model.as_deref() == Some(selection.model.as_str()));
        let configured = agent.profiles.iter().find(|p| p.id == selection.profile_id);
        let profile = exact
            .or(same_model)
            .or(configured)
            .or_else(|| agent.profiles.first())
            .ok_or_else(|| {
                CoreError::Validation(format!("agent {} has no profiles", selection.agent_id))
            })?;

        let mut patch = Map::new();
        let effective_model = if selection.fast && !selection.model.ends_with("-fast") {
            format!("{}-fast", selection.model)
        } else {
            selection.model.clone()
        };
        if !effective_model.is_empty() {
            patch.insert("model".into(), Value::String(effective_model.clone()));
        }
        if let Some(effort) = desired_effort {
            patch.insert("effort".into(), Value::String(effort.to_ascii_lowercase()));
        }
        Ok(ResolvedAgentSelection {
            profile_id: profile.id.clone(),
            patch: (!patch.is_empty()).then_some(Value::Object(patch)),
            model: effective_model,
            effort: selection.effort.clone(),
            fast: selection.fast,
        })
    }

    pub fn link_mode(&self) -> VaLinkMode {
        if self.va_bin.is_none() {
            return VaLinkMode::Unavailable("未找到 va 可执行文件".into());
        }
        if self.profile_count() == 0 {
            return VaLinkMode::Unavailable("Virtual-Agent 没有已注册 Profile".into());
        }
        VaLinkMode::Ready
    }

    pub fn installed_agent_count(&self) -> usize {
        self.agents.iter().filter(|agent| agent.installed).count()
    }

    pub fn profile_count(&self) -> usize {
        self.agents.iter().map(|agent| agent.profiles.len()).sum()
    }
}

pub fn load_agent_selection(config: &ConfigStore) -> Result<Option<AgentSelection>, CoreError> {
    let path = config.root().join("agent-selection.json");
    match std::fs::read_to_string(path) {
        Ok(content) => Ok(Some(serde_json::from_str(&content)?)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

pub fn save_agent_selection(
    config: &ConfigStore,
    selection: &AgentSelection,
) -> Result<(), CoreError> {
    std::fs::create_dir_all(config.root())?;
    let path = config.root().join("agent-selection.json");
    let bytes = serde_json::to_vec_pretty(selection)?;
    let tmp = config.root().join("agent-selection.json.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(tmp, path)?;
    Ok(())
}

fn run_va_find(binary: &Path) -> Result<Value, CoreError> {
    let output = Command::new(binary).arg("find").arg("--json").output()?;
    if !output.status.success() {
        return Err(CoreError::Agent(format!(
            "va find failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

fn installed_registered_ids(find: Option<&Value>) -> HashSet<String> {
    find.and_then(|value| value.get("agents"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|entry| !entry.get("binary").is_none_or(Value::is_null))
        .filter_map(|entry| entry.get("registered").and_then(Value::as_array))
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

fn parse_canonical_profile_id(id: &str) -> CanonicalProfileId {
    let parts: Vec<_> = id.split(':').collect();
    let effort_names = ["low", "medium", "high", "xhigh", "max"];
    let mut provider = None;
    let mut model = None;
    let mut effort = None;
    if parts.len() >= 4 {
        provider = Some(parts[1].to_owned());
        model = Some(parts[2].to_owned());
        if effort_names.contains(&parts[3].to_ascii_lowercase().as_str()) {
            effort = normalize_effort(Some(parts[3]));
        }
    } else if parts.len() == 3 {
        if effort_names.contains(&parts[2].to_ascii_lowercase().as_str()) {
            model = Some(parts[1].to_owned());
            effort = normalize_effort(Some(parts[2]));
        } else {
            provider = Some(parts[1].to_owned());
            model = Some(parts[2].to_owned());
        }
    } else if parts.len() == 2 {
        model = Some(parts[1].to_owned());
    }
    let fast = parts.iter().any(|part| part.eq_ignore_ascii_case("fast"))
        || model
            .as_deref()
            .is_some_and(|model| model.ends_with("-fast"));
    CanonicalProfileId {
        harness: parts.first().copied().unwrap_or(id).to_owned(),
        provider,
        model,
        effort,
        fast,
    }
}

fn parse_model_array_string(model: &str) -> Option<Vec<String>> {
    if !model.trim_start().starts_with('[') {
        return None;
    }
    serde_json::from_str::<Value>(model)
        .ok()
        .and_then(|value| {
            value.as_array().map(|values| {
                values
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
        })
        .filter(|values| !values.is_empty())
}

fn normalize_profile_model(
    profile: &Value,
    canonical: &CanonicalProfileId,
) -> (Option<String>, Option<String>) {
    let mut provider = canonical.provider.clone();
    let model = match profile.get("model") {
        Some(Value::String(model)) if !model.is_empty() => {
            if let Some(values) = parse_model_array_string(model) {
                if values.len() >= 2 {
                    provider = provider.or_else(|| Some(values[0].clone()));
                    Some(format!("{}/{}", values[0], values[1]))
                } else {
                    values.first().cloned()
                }
            } else {
                Some(model.clone())
            }
        }
        Some(Value::Array(models)) => {
            let values: Vec<_> = models.iter().filter_map(Value::as_str).collect();
            if values.len() >= 2 {
                provider = provider.or_else(|| Some(values[0].to_owned()));
                Some(format!("{}/{}", values[0], values[1]))
            } else {
                values.first().map(|value| (*value).to_owned())
            }
        }
        _ => canonical.model.clone(),
    };
    (model.or_else(|| canonical.model.clone()), provider)
}

fn normalize_effort(value: Option<&str>) -> Option<String> {
    value.map(normalize_effort_str)
}

fn normalize_effort_str(value: &str) -> String {
    match value.to_ascii_lowercase().as_str() {
        "low" => "Low".into(),
        "medium" => "Medium".into(),
        "high" => "High".into(),
        "xhigh" | "x-high" | "extra-high" => "XHigh".into(),
        "max" => "Max".into(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        }
    }
}

fn effort_rank(effort: &str) -> usize {
    match effort.to_ascii_lowercase().as_str() {
        "low" => 0,
        "medium" => 1,
        "high" => 2,
        "xhigh" | "x-high" | "extra-high" => 3,
        "max" => 4,
        _ => 5,
    }
}

fn humanize_agent_id(id: &str) -> String {
    let base = id.strip_suffix("-auto").unwrap_or(id).replace('-', " ");
    let mut chars = base.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => id.to_owned(),
    }
}

fn infer_harness_display_name(profiles: &[ProfileEntry]) -> Option<String> {
    profiles
        .first()
        .map(|profile| parse_canonical_profile_id(&profile.id).harness)
        .filter(|name| !name.is_empty())
}

fn infer_provider_from_model(model: &str) -> Option<String> {
    model
        .split('/')
        .next()
        .filter(|head| *head != model)
        .map(str::to_owned)
}

fn display_model_name(model: &str) -> String {
    model
        .split('/')
        .next_back()
        .unwrap_or(model)
        .split('-')
        .map(|part| {
            let mut chars = part.chars();
            match part.to_ascii_lowercase().as_str() {
                "gpt" => "GPT".into(),
                "glm" => "GLM".into(),
                "swe" => "SWE".into(),
                "deepseek" => "DeepSeek".into(),
                "opencode" => "OpenCode".into(),
                _ => match chars.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                    None => String::new(),
                },
            }
        })
        .collect::<Vec<_>>()
        .join("-")
}

fn json_contains_text(value: &Value, needle: &str) -> bool {
    match value {
        Value::String(text) => text.contains(needle),
        Value::Array(values) => values.iter().any(|value| json_contains_text(value, needle)),
        Value::Object(values) => values
            .values()
            .any(|value| json_contains_text(value, needle)),
        _ => false,
    }
}

fn agent_fast_capable(spec: &Value, profiles: &[ProfileEntry]) -> bool {
    profiles.iter().any(|profile| profile.fast)
        || json_flag(spec, "fast")
        || json_flag(spec, "supportsFast")
        || json_key_present(spec, "serviceTier")
        || json_contains_text(spec, "-fast")
}

fn json_direct_flag(value: &Value, key: &str) -> bool {
    value.get(key).is_some_and(|nested| {
        nested.as_bool().unwrap_or(false)
            || nested.as_str().is_some_and(|text| {
                matches!(text.to_ascii_lowercase().as_str(), "true" | "yes" | "1")
            })
    })
}

fn json_flag(value: &Value, key: &str) -> bool {
    match value {
        Value::Object(values) => values.iter().any(|(name, nested)| {
            if name.eq_ignore_ascii_case(key) {
                nested.as_bool().unwrap_or(false)
                    || nested.as_str().is_some_and(|text| {
                        matches!(text.to_ascii_lowercase().as_str(), "true" | "yes" | "1")
                    })
            } else {
                json_flag(nested, key)
            }
        }),
        Value::Array(values) => values.iter().any(|nested| json_flag(nested, key)),
        _ => false,
    }
}

fn json_key_present(value: &Value, key: &str) -> bool {
    match value {
        Value::Object(values) => values
            .iter()
            .any(|(name, nested)| name.eq_ignore_ascii_case(key) || json_key_present(nested, key)),
        Value::Array(values) => values.iter().any(|nested| json_key_present(nested, key)),
        _ => false,
    }
}

pub struct VaServeClient {
    child: Mutex<Child>,
    stdin: Arc<Mutex<ChildStdin>>,
    next_id: AtomicU64,
    pending: PendingRequests,
    events: Sender<VaEvent>,
    reader: Mutex<Option<JoinHandle<()>>>,
}

impl VaServeClient {
    pub fn spawn(va_bin: &Path, events: Sender<VaEvent>) -> Result<Arc<Self>, CoreError> {
        let mut child = Command::new(va_bin)
            .arg("serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdin = child
            .stdin
            .take()
            .ok_or(CoreError::Agent("va serve stdin unavailable".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or(CoreError::Agent("va serve stdout unavailable".into()))?;
        let pending: PendingRequests = Arc::new(Mutex::new(HashMap::new()));
        let client = Arc::new(Self {
            child: Mutex::new(child),
            stdin: Arc::new(Mutex::new(stdin)),
            next_id: AtomicU64::new(1),
            pending: pending.clone(),
            events,
            reader: Mutex::new(None),
        });
        let reader_events = client.events.clone();
        let reader = std::thread::spawn(move || read_va_stdout(stdout, pending, reader_events));
        *client.reader.lock().unwrap_or_else(|e| e.into_inner()) = Some(reader);
        let pong = client.request("ping", json!({}))?;
        if pong.get("protocol").and_then(Value::as_str) != Some("a4aa.v1") {
            return Err(CoreError::Agent("va serve did not speak a4aa.v1".into()));
        }
        Ok(client)
    }

    pub fn open_session(
        &self,
        profile_id: &str,
        cwd: &Path,
        patch: Option<Value>,
    ) -> Result<Value, CoreError> {
        self.request("session/open", session_open_params(profile_id, cwd, patch))
    }

    pub fn prompt(
        &self,
        session_id: &str,
        text: &str,
        model: Option<&str>,
        effort: Option<&str>,
    ) -> Result<Value, CoreError> {
        let mut params = Map::new();
        params.insert("sessionId".into(), Value::String(session_id.to_owned()));
        params.insert("text".into(), Value::String(text.to_owned()));
        if let Some(model) = model.filter(|model| !model.is_empty()) {
            params.insert("model".into(), Value::String(model.to_owned()));
        }
        if let Some(effort) = effort.filter(|effort| !effort.is_empty()) {
            params.insert("effort".into(), Value::String(effort.to_owned()));
        }
        self.request("session/prompt", Value::Object(params))
    }

    pub fn cancel(&self, session_id: &str) -> Result<Value, CoreError> {
        self.request("session/cancel", json!({ "sessionId": session_id }))
    }

    pub fn close_session(&self, session_id: &str) -> Result<Value, CoreError> {
        self.request("session/close", json!({ "sessionId": session_id }))
    }

    pub fn respond_permission(
        &self,
        rpc_id: Value,
        selected_option_id: Option<String>,
    ) -> Result<(), CoreError> {
        self.write_frame(&permission_response_frame(rpc_id, selected_option_id))
    }

    fn request(&self, method: &str, params: Value) -> Result<Value, CoreError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = channel();
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                id,
                PendingRequest {
                    method: method.to_owned(),
                    tx,
                },
            );
        if let Err(error) = self.write_frame(&rpc_request_frame(id, method, params)) {
            self.pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&id);
            return Err(error);
        }
        match rx.recv() {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(error)) => Err(CoreError::Agent(error)),
            Err(_) => Err(CoreError::Agent("va serve response channel closed".into())),
        }
    }

    fn write_frame(&self, value: &Value) -> Result<(), CoreError> {
        let encoded = serde_json::to_string(value)?;
        let mut stdin = self.stdin.lock().unwrap_or_else(|e| e.into_inner());
        stdin.write_all(encoded.as_bytes())?;
        stdin.write_all(b"\n")?;
        stdin.flush()?;
        Ok(())
    }
}

impl Drop for VaServeClient {
    fn drop(&mut self) {
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn session_open_params(profile_id: &str, cwd: &Path, patch: Option<Value>) -> Value {
    let mut params = Map::new();
    params.insert("profile".into(), Value::String(profile_id.to_owned()));
    params.insert("cwd".into(), Value::String(cwd.display().to_string()));
    if let Some(patch) = patch {
        params.insert("patch".into(), patch);
    }
    Value::Object(params)
}

fn rpc_request_frame(id: u64, method: &str, params: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
}

fn permission_response_frame(rpc_id: Value, selected_option_id: Option<String>) -> Value {
    let result = match selected_option_id {
        Some(selected) => json!({"selected": selected}),
        None => json!({"cancelled": true}),
    };
    json!({"jsonrpc":"2.0","id":rpc_id,"result":result})
}

fn read_va_stdout(stdout: impl std::io::Read, pending: PendingRequests, events: Sender<VaEvent>) {
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => {
                let _ = events.send(VaEvent::ServerClosed);
                break;
            }
            Ok(_) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                match serde_json::from_str::<Value>(trimmed) {
                    Ok(value) => handle_va_frame(value, &pending, &events),
                    Err(error) => {
                        let _ =
                            events.send(VaEvent::Error(format!("va serve 返回非法 JSON: {error}")));
                    }
                }
            }
            Err(error) => {
                let _ = events.send(VaEvent::Error(format!("va serve 读取失败: {error}")));
                break;
            }
        }
    }
    let pending_requests = pending
        .lock()
        .map(|mut pending| pending.drain().map(|(_, tx)| tx).collect::<Vec<_>>())
        .unwrap_or_default();
    for tx in pending_requests {
        let _ = tx.tx.send(Err("va serve closed".into()));
    }
}

fn handle_va_frame(value: Value, pending: &PendingRequests, events: &Sender<VaEvent>) {
    if let Some(method) = value.get("method").and_then(Value::as_str) {
        match method {
            "session/event" => {
                let params = value.get("params").cloned().unwrap_or(Value::Null);
                for event in parse_session_event(&params) {
                    let _ = events.send(event);
                }
            }
            "permission/request" => {
                let params = value.get("params").cloned().unwrap_or(Value::Null);
                let options = params
                    .get("options")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|option| {
                        if let Some(values) = option.as_array() {
                            let id = values
                                .first()
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_owned();
                            let label = values
                                .get(1)
                                .and_then(Value::as_str)
                                .unwrap_or(if id.is_empty() { "允许" } else { id.as_str() })
                                .to_owned();
                            return (id, label);
                        }
                        let id = option
                            .get("id")
                            .or_else(|| option.get("optionId"))
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned();
                        let label = option
                            .get("label")
                            .or_else(|| option.get("title"))
                            .or_else(|| option.get("name"))
                            .and_then(Value::as_str)
                            .unwrap_or(if id.is_empty() { "允许" } else { id.as_str() })
                            .to_owned();
                        (id, label)
                    })
                    .filter(|(id, _)| !id.is_empty())
                    .collect();
                let _ = events.send(VaEvent::PermissionRequest {
                    rpc_id: value.get("id").cloned().unwrap_or(Value::Null),
                    title: params
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or("Agent 请求权限")
                        .to_owned(),
                    options,
                });
            }
            _ => {}
        }
        return;
    }
    let Some(id) = value.get("id").and_then(Value::as_u64) else {
        return;
    };
    let tx = pending
        .lock()
        .ok()
        .and_then(|mut pending| pending.remove(&id));
    if let Some(pending_request) = tx {
        if let Some(error) = value.get("error") {
            let message = error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("va serve error")
                .to_owned();
            if pending_request.method == "session/prompt" {
                let _ = events.send(VaEvent::Error(message.clone()));
            }
            let _ = pending_request.tx.send(Err(message));
        } else {
            let result = value.get("result").cloned().unwrap_or(Value::Null);
            if pending_request.method == "session/prompt" {
                let _ = events.send(VaEvent::TurnComplete {
                    stop_reason: result
                        .get("stopReason")
                        .or_else(|| result.get("stop_reason"))
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    truncated: result
                        .get("truncated")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                });
            }
            let _ = pending_request.tx.send(Ok(result));
        }
    }
}

fn parse_session_event(params: &Value) -> Vec<VaEvent> {
    let event = params.get("event").unwrap_or(params);
    match event.get("kind").and_then(Value::as_str) {
        Some("message-chunk") => event
            .get("text")
            .and_then(Value::as_str)
            .map(|text| vec![VaEvent::TextDelta(text.to_owned())])
            .unwrap_or_default(),
        Some("tool-call") => event
            .get("summary")
            .and_then(Value::as_str)
            .map(|summary| vec![VaEvent::ToolActivity(summary.to_owned())])
            .unwrap_or_default(),
        Some("usage") => vec![VaEvent::Status("已更新用量统计".into())],
        Some("truncated") => vec![VaEvent::Status("输出被截断".into())],
        _ => extract_text_like(event)
            .map(|text| vec![VaEvent::TextDelta(text)])
            .unwrap_or_default(),
    }
}

fn extract_text_like(value: &Value) -> Option<String> {
    extract_text_like_at(value, 0)
}

fn extract_text_like_at(value: &Value, depth: usize) -> Option<String> {
    if depth > 5 {
        return None;
    }
    for key in ["delta", "text", "content"] {
        if let Some(text) = value
            .get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
        {
            return Some(text.to_owned());
        }
    }
    if matches!(
        value.get("type").and_then(Value::as_str),
        Some("agent_message_chunk" | "agentMessageChunk")
    ) {
        return value
            .get("content")
            .and_then(Value::as_str)
            .map(str::to_owned);
    }
    match value {
        Value::Object(values) => values
            .values()
            .find_map(|nested| extract_text_like_at(nested, depth + 1)),
        Value::Array(values) => values
            .iter()
            .find_map(|nested| extract_text_like_at(nested, depth + 1)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn registry_fixture() -> Value {
        json!({
            "agents": {
                "alpha-auto": {"id":"alpha-auto","clientName":"Alpha","lane":"rpc","supportsFast":true,"args":["--effort","{effort}"]},
                "beta-auto": {"id":"beta-auto","clientName":"Beta Agent","lane":"cli"},
                "gamma-auto": {"id":"gamma-auto","clientName":"Gamma Harness","lane":"acp"},
                "missing-auto": {"id":"missing-auto","clientName":"Missing","lane":"cli"},
                "retired-auto": {"id":"retired-auto","clientName":"Retired","retired":true},
                "disabled-auto": {"id":"disabled-auto","clientName":"Disabled","disabled":true}
            },
            "profiles": {
                "Alpha:ExampleCorp:Model-One:High": {"agent":"alpha-auto","model":"model-one","effort":"high"},
                "Alpha:ExampleCorp:Model-One:Medium": {"agent":"alpha-auto","model":"model-one","effort":"medium"},
                "Alpha:ExampleCorp:Model-Two:Max": {"agent":"alpha-auto","model":"model-two","effort":"max"},
                "Alpha:ExampleCorp:Model-Three:XHigh": {"agent":"alpha-auto","model":"model-three","effort":"xhigh"},
                "Beta:Beta-Model-Four:High": {"agent":"beta-auto","model":"beta-model-four-high","effort":"high"},
                "Gamma:Gamma-Account:Gamma-Flash:High": {"agent":"gamma-auto","model":"[\"gamma-account\",\"gamma-flash\"]","effort":"high","extraField":{"nested":true}},
                "Missing:Thing:Model": {"agent":"missing-auto","model":"thing/model"},
                "Retired:Thing:Model": {"agent":"retired-auto","model":"thing/model"},
                "Alpha:ExampleCorp:Model-One:XHigh": {"agent":"alpha-auto","model":"model-one","effort":"xhigh","disabled":true}
            },
            "bindings": {},
            "unknownTopLevel": true
        })
    }

    fn find_fixture() -> Value {
        json!({"agents":[
            {"agent":"alpha","binary":"/tmp/alpha","registered":["alpha-auto"]},
            {"agent":"beta","binary":"/tmp/beta","registered":["beta-auto","beta-alt-auto"]},
            {"agent":"gamma","binary":null,"registered":["gamma-auto"]}
        ]})
    }

    #[test]
    fn catalog_parses_registry_and_find_fixtures() {
        let catalog = VirtualAgentCatalog::from_parts(
            Some(PathBuf::from("/tmp/va")),
            Some(PathBuf::from("/tmp/registry.json")),
            Some(registry_fixture()),
            Some(find_fixture()),
        );
        assert_eq!(catalog.installed_agent_count(), 2);
        assert_eq!(catalog.profile_count(), 7);
        assert!(catalog.agents[0].installed);
        let alpha = catalog
            .agents
            .iter()
            .find(|agent| agent.id == "alpha-auto")
            .unwrap();
        assert_eq!(alpha.display_name, "Alpha");
        let sol = alpha
            .models
            .iter()
            .find(|model| model.id == "model-one")
            .unwrap();
        assert_eq!(sol.provider.as_deref(), Some("ExampleCorp"));
        assert_eq!(sol.efforts, vec!["Low", "Medium", "High", "XHigh", "Max"]);
        assert!(sol.supports_fast);
        let beta = catalog
            .agents
            .iter()
            .find(|agent| agent.id == "beta-auto")
            .unwrap();
        assert_eq!(beta.models[0].provider, None);
        let gamma = catalog
            .agents
            .iter()
            .find(|agent| agent.id == "gamma-auto")
            .unwrap();
        assert_eq!(gamma.models[0].id, "gamma-account/gamma-flash");
        assert_eq!(gamma.models[0].provider.as_deref(), Some("Gamma-Account"));
        assert!(
            !gamma.installed,
            "null binary means unavailable even when registered"
        );
        assert!(
            catalog
                .agents
                .iter()
                .all(|agent| agent.id != "retired-auto" && agent.id != "disabled-auto")
        );
    }

    #[test]
    fn agent_fast_capability_uses_registry_fields_not_agent_names() {
        let registry = json!({
            "agents": {
                "unknown-local-agent": {"clientName":"Unknown","supportsFast":true},
                "service-tier-agent": {"clientName":"Tiered","launch":{"serviceTier":"fast"}},
                "plain-agent": {"clientName":"Plain"}
            },
            "profiles": {
                "Unknown:Provider:Model": {"agent":"unknown-local-agent","model":"provider/model"},
                "Tiered:Provider:Model": {"agent":"service-tier-agent","model":"provider/model"},
                "Plain:Provider:Model": {"agent":"plain-agent","model":"provider/model"}
            }
        });
        let catalog = VirtualAgentCatalog::from_parts(None, None, Some(registry), None);
        let supports = |id: &str| {
            catalog
                .agents
                .iter()
                .find(|agent| agent.id == id)
                .unwrap()
                .models[0]
                .supports_fast
        };
        assert!(supports("unknown-local-agent"));
        assert!(supports("service-tier-agent"));
        assert!(!supports("plain-agent"));
    }

    #[test]
    fn resolve_selection_prefers_exact_effort_profile() {
        let catalog = VirtualAgentCatalog::from_parts(
            None,
            None,
            Some(registry_fixture()),
            Some(find_fixture()),
        );
        let selection = AgentSelection {
            agent_id: "alpha-auto".into(),
            profile_id: "Alpha:ExampleCorp:Model-One:High".into(),
            model: "model-one".into(),
            effort: Some("Medium".into()),
            fast: false,
        };
        let resolved = catalog.resolve_selection(&selection).unwrap();
        assert_eq!(resolved.profile_id, "Alpha:ExampleCorp:Model-One:Medium");
        assert_eq!(
            resolved.patch,
            Some(json!({"model":"model-one","effort":"medium"}))
        );

        let gamma = catalog
            .resolve_selection(&AgentSelection {
                agent_id: "gamma-auto".into(),
                profile_id: "Gamma:Gamma-Account:Gamma-Flash:High".into(),
                model: "gamma-account/gamma-flash".into(),
                effort: Some("High".into()),
                fast: false,
            })
            .unwrap();
        assert_eq!(
            gamma.patch,
            Some(json!({"model":"gamma-account/gamma-flash","effort":"high"}))
        );
    }

    #[test]
    fn resolve_selection_patches_model_effort_and_fast_variant() {
        let catalog = VirtualAgentCatalog::from_parts(
            None,
            None,
            Some(registry_fixture()),
            Some(find_fixture()),
        );
        let selection = AgentSelection {
            agent_id: "alpha-auto".into(),
            profile_id: "Alpha:ExampleCorp:Model-One:High".into(),
            model: "model-one".into(),
            effort: Some("XHigh".into()),
            fast: true,
        };
        let resolved = catalog.resolve_selection(&selection).unwrap();
        assert_eq!(
            resolved.patch,
            Some(json!({"model":"model-one-fast","effort":"xhigh"}))
        );
        assert_eq!(resolved.model, "model-one-fast");
    }

    #[test]
    fn selection_persistence_round_trips() {
        let dir = std::env::temp_dir().join(format!("vityo-va-selection-{}", std::process::id()));
        let store = ConfigStore::new(dir.clone());
        let selection = AgentSelection {
            agent_id: "alpha-auto".into(),
            profile_id: "Alpha:ExampleCorp:Model-One:High".into(),
            model: "model-one".into(),
            effort: Some("High".into()),
            fast: true,
        };
        save_agent_selection(&store, &selection).unwrap();
        assert_eq!(load_agent_selection(&store).unwrap(), Some(selection));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn session_event_streaming_and_permission_frames_parse() {
        let pending = Arc::new(Mutex::new(HashMap::new()));
        let (events, rx) = channel();
        handle_va_frame(
            json!({
                "jsonrpc":"2.0","method":"session/event","params":{"sessionId":"s","event":{"kind":"message-chunk","text":"hello"}}
            }),
            &pending,
            &events,
        );
        assert_eq!(rx.recv().unwrap(), VaEvent::TextDelta("hello".into()));
        handle_va_frame(
            json!({
                "jsonrpc":"2.0","method":"session/event","params":{"sessionId":"s","event":{
                    "kind":"raw","raw":{"update":{"sessionUpdate":"agent_message_chunk","content":{"text":"nested"}}}
                }}
            }),
            &pending,
            &events,
        );
        assert_eq!(rx.recv().unwrap(), VaEvent::TextDelta("nested".into()));
        handle_va_frame(
            json!({
                "jsonrpc":"2.0","id":91,"method":"permission/request","params":{
                    "title":"Run tests","options":[["allow","Allow once","allow_once"],{"id":"deny","label":"Deny"}]
                }
            }),
            &pending,
            &events,
        );
        assert_eq!(
            rx.recv().unwrap(),
            VaEvent::PermissionRequest {
                rpc_id: json!(91),
                title: "Run tests".into(),
                options: vec![
                    ("allow".into(), "Allow once".into()),
                    ("deny".into(), "Deny".into())
                ]
            }
        );
        assert_eq!(
            permission_response_frame(json!(91), Some("allow".into())),
            json!({"jsonrpc":"2.0","id":91,"result":{"selected":"allow"}})
        );
        assert_eq!(
            permission_response_frame(json!(91), None),
            json!({"jsonrpc":"2.0","id":91,"result":{"cancelled":true}})
        );
    }

    #[test]
    fn json_rpc_response_dispatch_round_trips() {
        let pending: PendingRequests = Arc::new(Mutex::new(HashMap::new()));
        let (tx, rx) = channel();
        pending.lock().unwrap().insert(
            7,
            PendingRequest {
                method: "session/open".into(),
                tx,
            },
        );
        let (events, _) = channel();
        handle_va_frame(
            json!({"jsonrpc":"2.0","id":7,"result":{"sessionId":"abc"}}),
            &pending,
            &events,
        );
        assert_eq!(rx.recv().unwrap().unwrap()["sessionId"], "abc");
        assert!(pending.lock().unwrap().is_empty());
    }

    #[test]
    fn session_open_and_rpc_frames_use_a4aa_wire_shape() {
        let params = session_open_params(
            "Alpha:ExampleCorp:Model-One:High",
            Path::new("/tmp/workspace"),
            Some(json!({"model":"model-one-fast","effort":"high"})),
        );
        assert_eq!(
            params,
            json!({
                "profile":"Alpha:ExampleCorp:Model-One:High",
                "cwd":"/tmp/workspace",
                "patch":{"model":"model-one-fast","effort":"high"}
            })
        );
        assert_eq!(
            rpc_request_frame(9, "session/open", params),
            json!({
                "jsonrpc":"2.0",
                "id":9,
                "method":"session/open",
                "params":{
                    "profile":"Alpha:ExampleCorp:Model-One:High",
                    "cwd":"/tmp/workspace",
                    "patch":{"model":"model-one-fast","effort":"high"}
                }
            })
        );
    }

    #[test]
    fn prompt_responses_emit_turn_complete_or_error_events() {
        let pending: PendingRequests = Arc::new(Mutex::new(HashMap::new()));
        let (tx, rx) = channel();
        pending.lock().unwrap().insert(
            11,
            PendingRequest {
                method: "session/prompt".into(),
                tx,
            },
        );
        let (events, event_rx) = channel();
        handle_va_frame(
            json!({"jsonrpc":"2.0","id":11,"result":{"stopReason":"end_turn","text":"done","truncated":false}}),
            &pending,
            &events,
        );
        assert_eq!(
            event_rx.recv().unwrap(),
            VaEvent::TurnComplete {
                stop_reason: Some("end_turn".into()),
                truncated: false
            }
        );
        assert_eq!(rx.recv().unwrap().unwrap()["text"], "done");

        let (tx, rx) = channel();
        pending.lock().unwrap().insert(
            12,
            PendingRequest {
                method: "session/prompt".into(),
                tx,
            },
        );
        handle_va_frame(
            json!({"jsonrpc":"2.0","id":12,"error":{"code":-32603,"message":"turn failed"}}),
            &pending,
            &events,
        );
        assert_eq!(
            event_rx.recv().unwrap(),
            VaEvent::Error("turn failed".into())
        );
        assert_eq!(rx.recv().unwrap().unwrap_err(), "turn failed");
    }

    #[test]
    fn stdout_reader_dispatches_notifications_and_responses() {
        let input = concat!(
            "{\"jsonrpc\":\"2.0\",\"method\":\"session/event\",\"params\":{\"event\":{\"kind\":\"message-chunk\",\"text\":\"hi\"}}}\n",
            "{\"jsonrpc\":\"2.0\",\"id\":3,\"result\":{\"protocol\":\"a4aa.v1\"}}\n"
        );
        let pending: PendingRequests = Arc::new(Mutex::new(HashMap::new()));
        let (tx, rx) = channel();
        pending.lock().unwrap().insert(
            3,
            PendingRequest {
                method: "ping".into(),
                tx,
            },
        );
        let (events, event_rx) = channel();
        read_va_stdout(Cursor::new(input), pending, events);
        assert_eq!(event_rx.recv().unwrap(), VaEvent::TextDelta("hi".into()));
        assert_eq!(rx.recv().unwrap().unwrap()["protocol"], "a4aa.v1");
        assert_eq!(event_rx.recv().unwrap(), VaEvent::ServerClosed);
    }
}
