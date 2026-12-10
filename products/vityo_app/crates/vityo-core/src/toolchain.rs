use std::{
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::channel,
    },
    thread,
    time::Instant,
};

use vityo_runtime_config::runtime_config;

use crate::{CoreError, config::ToolchainPref};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolchainKind {
    Pafio,
    Styio,
    StyioLspd,
}

impl ToolchainKind {
    pub fn binary_name(self) -> &'static str {
        match self {
            Self::Pafio => "pafio",
            Self::Styio => "styio",
            Self::StyioLspd => "styio_lspd",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolchainProbeResult {
    pub kind: ToolchainKind,
    pub resolved_path: Option<PathBuf>,
    pub version: Option<String>,
    pub searched_sources: Vec<String>,
    pub error: Option<String>,
}

pub fn discover_toolchain(kind: ToolchainKind, pref: &ToolchainPref) -> ToolchainProbeResult {
    let mut searched = Vec::new();
    let explicit = match kind {
        ToolchainKind::Pafio => pref.pafio_bin.as_ref(),
        ToolchainKind::Styio => pref.styio_bin.as_ref(),
        ToolchainKind::StyioLspd => pref.styio_lspd_bin.as_ref(),
    };
    if let Some(path) = explicit {
        searched.push(format!("explicit:{}", path.display()));
        return probe_with_path(kind, path.clone(), searched);
    }

    let binary = kind.binary_name();
    let bundled = bundled_toolchain_path(binary);
    searched.push(format!("bundled:{}", bundled.display()));
    if bundled.is_file() {
        return probe_with_path(kind, bundled, searched);
    }

    searched.push("PATH".to_owned());
    if let Some(path) = search_path(binary) {
        return probe_with_path(kind, path, searched);
    }
    ToolchainProbeResult {
        kind,
        resolved_path: None,
        version: None,
        searched_sources: searched,
        error: Some(format!("{} was not found", kind.binary_name())),
    }
}

fn probe_with_path(
    kind: ToolchainKind,
    path: PathBuf,
    searched_sources: Vec<String>,
) -> ToolchainProbeResult {
    match probe_binary(kind, &path) {
        Ok(version) => ToolchainProbeResult {
            kind,
            resolved_path: Some(path),
            version: Some(version),
            searched_sources,
            error: None,
        },
        Err(error) => ToolchainProbeResult {
            kind,
            resolved_path: Some(path),
            version: None,
            searched_sources,
            error: Some(error.to_string()),
        },
    }
}

fn bundled_toolchain_path(binary: &str) -> PathBuf {
    let binary = if cfg!(windows) {
        format!("{binary}.exe")
    } else {
        binary.to_owned()
    };
    let executable = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("vityo"));
    if cfg!(target_os = "macos") {
        executable
            .parent()
            .and_then(|macos| macos.parent())
            .map(|contents| contents.join("Helpers").join(&binary))
            .unwrap_or_else(|| PathBuf::from("Contents/Helpers").join(&binary))
    } else {
        executable
            .parent()
            .map(|root| root.join("components").join(&binary))
            .unwrap_or_else(|| PathBuf::from("components").join(&binary))
    }
}

fn search_path(binary: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for directory in std::env::split_paths(&path) {
        let candidate = directory.join(binary);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let exe = directory.join(format!("{binary}.exe"));
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

pub fn probe_binary(kind: ToolchainKind, candidate_path: &Path) -> Result<String, CoreError> {
    if !candidate_path.is_file() {
        return Err(CoreError::ToolchainProbe(format!(
            "{} does not exist",
            candidate_path.display()
        )));
    }
    let mut child = Command::new(candidate_path)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let snapshot = runtime_config();
    let maximum = snapshot.ide.toolchain.probe_output_bytes;
    let chunk_bytes = snapshot.ide.toolchain.probe_read_chunk_bytes;
    let stdout_reader = child
        .stdout
        .take()
        .map(|pipe| thread::spawn(move || read_bounded_pipe(pipe, maximum, chunk_bytes)));
    let stderr_reader = child
        .stderr
        .take()
        .map(|pipe| thread::spawn(move || read_bounded_pipe(pipe, maximum, chunk_bytes)));
    let status = child.wait()?;
    let stdout = stdout_reader
        .and_then(|reader| reader.join().ok())
        .unwrap_or_default();
    let stderr = stderr_reader
        .and_then(|reader| reader.join().ok())
        .unwrap_or_default();
    if status.success() {
        let version = stdout.lines().next().unwrap_or_default().trim().to_owned();
        if version.is_empty() {
            Err(CoreError::ToolchainProbe(format!(
                "{} produced an empty version",
                kind.binary_name()
            )))
        } else {
            Ok(version)
        }
    } else {
        Err(CoreError::ToolchainProbe(format!(
            "{} --version failed with status {:?}: {}",
            kind.binary_name(),
            status.code(),
            stderr
        )))
    }
}

fn read_bounded_pipe(mut pipe: impl Read, maximum: usize, chunk_bytes: usize) -> String {
    let mut retained = Vec::with_capacity(maximum.min(1024));
    let mut chunk = vec![0_u8; chunk_bytes];
    loop {
        match pipe.read(chunk.as_mut_slice()) {
            Ok(0) | Err(_) => break,
            Ok(read) => {
                let remaining = maximum.saturating_sub(retained.len());
                retained.extend_from_slice(&chunk[..read.min(remaining)]);
            }
        }
    }
    String::from_utf8_lossy(&retained).into_owned()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionKind {
    Check,
    Build,
    Run,
    Test,
}

impl ExecutionKind {
    fn command(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Build => "build",
            Self::Run => "run",
            Self::Test => "test",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecutionUnavailableCause {
    WorkspaceMissing,
    ManifestMissing,
    ToolchainMissing(Vec<ToolchainKind>),
    ProbeFailed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecutionRouteStatus {
    Probing,
    Live {
        pafio: PathBuf,
        styio: PathBuf,
    },
    Unavailable {
        cause: ExecutionUnavailableCause,
        reason: String,
    },
}

pub fn evaluate_execution_route(
    workspace_root: Option<&Path>,
    pref: &ToolchainPref,
) -> ExecutionRouteStatus {
    let Some(root) = workspace_root else {
        return ExecutionRouteStatus::Unavailable {
            cause: ExecutionUnavailableCause::WorkspaceMissing,
            reason: "no workspace is open".to_owned(),
        };
    };
    if !root.join("pafio.toml").is_file() {
        return ExecutionRouteStatus::Unavailable {
            cause: ExecutionUnavailableCause::ManifestMissing,
            reason: "pafio.toml is missing".to_owned(),
        };
    }
    let pafio = discover_toolchain(ToolchainKind::Pafio, pref);
    let styio = discover_toolchain(ToolchainKind::Styio, pref);
    let missing = [
        (ToolchainKind::Pafio, &pafio),
        (ToolchainKind::Styio, &styio),
    ]
    .into_iter()
    .filter_map(|(kind, result)| result.resolved_path.is_none().then_some(kind))
    .collect::<Vec<_>>();
    if !missing.is_empty() {
        return ExecutionRouteStatus::Unavailable {
            cause: ExecutionUnavailableCause::ToolchainMissing(missing),
            reason: "required toolchain binaries were not found".to_owned(),
        };
    }
    if let Some(error) = pafio.error.clone().or_else(|| styio.error.clone()) {
        return ExecutionRouteStatus::Unavailable {
            cause: ExecutionUnavailableCause::ProbeFailed(error.clone()),
            reason: error,
        };
    }
    ExecutionRouteStatus::Live {
        pafio: pafio.resolved_path.unwrap(),
        styio: styio.resolved_path.unwrap(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionOutcome {
    pub kind: ExecutionKind,
    pub succeeded: bool,
    pub exit_code: Option<i32>,
    pub duration_ms: u128,
    pub stdout: String,
    pub stderr: String,
    pub status_line: String,
    pub receipt_summary: Option<String>,
}

pub fn run_pafio_command(
    workspace_root: &Path,
    pafio_bin: &Path,
    styio_bin: &Path,
    kind: ExecutionKind,
    cancel_flag: Arc<AtomicBool>,
    on_output: impl Fn(String) + Send + Sync + 'static,
) -> ExecutionOutcome {
    let settings = runtime_config();
    let started = Instant::now();
    tracing::debug!(workspace = %workspace_root.display(), "starting pafio execution");
    let mut command = Command::new(pafio_bin);
    command
        .arg("--json")
        .arg(kind.command())
        .arg("--styio-bin")
        .arg(styio_bin)
        .current_dir(workspace_root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_clear();
    if let Some(path) = std::env::var_os("PATH") {
        command.env("PATH", path);
    }
    if let Some(home) = std::env::var_os("HOME") {
        command.env("HOME", home);
    }

    let spawn_result = command.spawn();
    let mut child = match spawn_result {
        Ok(child) => child,
        Err(error) => {
            return ExecutionOutcome {
                kind,
                succeeded: false,
                exit_code: None,
                duration_ms: started.elapsed().as_millis(),
                stdout: String::new(),
                stderr: error.to_string(),
                status_line: format!("failed to start {}", pafio_bin.display()),
                receipt_summary: None,
            };
        }
    };

    let (sender, receiver) = channel::<(bool, String)>();
    let callback = Arc::new(on_output);
    let mut readers = Vec::new();
    if let Some(pipe) = child.stdout.take() {
        let sender = sender.clone();
        let callback = callback.clone();
        readers.push(thread::spawn(move || {
            for line in BufReader::new(pipe).lines() {
                let Ok(line) = line else { break };
                let _ = sender.send((true, line.clone()));
                callback(line);
            }
        }));
    }
    if let Some(pipe) = child.stderr.take() {
        let sender = sender.clone();
        let callback = callback.clone();
        readers.push(thread::spawn(move || {
            for line in BufReader::new(pipe).lines() {
                let Ok(line) = line else { break };
                let _ = sender.send((false, line.clone()));
                callback(line);
            }
        }));
    }
    drop(sender);

    let mut cancelled = false;
    loop {
        if cancel_flag.load(Ordering::SeqCst) {
            cancelled = true;
            let _ = child.kill();
        }
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => thread::sleep(std::time::Duration::from_millis(
                settings.ide.toolchain.execution_poll_interval_ms,
            )),
            Err(_) => break,
        }
    }
    let status = child.wait().ok();
    for reader in readers {
        let _ = reader.join();
    }

    let mut stdout = String::new();
    let mut stderr = String::new();
    while let Ok((is_stdout, line)) = receiver.try_recv() {
        let target = if is_stdout { &mut stdout } else { &mut stderr };
        target.push_str(&line);
        target.push('\n');
    }
    let exit_code = status.and_then(|status| status.code());
    let succeeded = !cancelled && status.is_some_and(|status| status.success());
    let status_line = if cancelled {
        format!("{:?} cancelled", kind)
    } else {
        format!("{:?} exited with {:?}", kind, exit_code)
    };
    let receipt_summary = stdout
        .lines()
        .rev()
        .find(|line| line.contains("receipt") || line.contains("summary"))
        .map(str::to_owned);
    ExecutionOutcome {
        kind,
        succeeded,
        exit_code,
        duration_ms: started.elapsed().as_millis(),
        stdout,
        stderr,
        status_line,
        receipt_summary,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    fn executable_script(name: &str, body: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "vityo-core-toolchain-{name}-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&root).unwrap();
        let script = root.join(name);
        fs::write(&script, body).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        script
    }

    #[test]
    fn probes_real_executable_version() {
        let script = executable_script("probe-bin", "#!/bin/sh\necho 'pafio 0.1.0-test'\n");
        let version = probe_binary(ToolchainKind::Pafio, &script).unwrap();
        assert_eq!(version, "pafio 0.1.0-test");
        let _ = fs::remove_dir_all(script.parent().unwrap());
    }

    #[test]
    fn execution_route_classifies_missing_workspace_manifest_and_binary() {
        let pref = ToolchainPref::default();
        assert!(matches!(
            evaluate_execution_route(None, &pref),
            ExecutionRouteStatus::Unavailable {
                cause: ExecutionUnavailableCause::WorkspaceMissing,
                ..
            }
        ));
        let root = std::env::temp_dir().join(format!("vityo-route-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        assert!(matches!(
            evaluate_execution_route(Some(&root), &pref),
            ExecutionRouteStatus::Unavailable {
                cause: ExecutionUnavailableCause::ManifestMissing,
                ..
            }
        ));
        fs::write(root.join("pafio.toml"), "[package]\n").unwrap();
        assert!(matches!(
            evaluate_execution_route(Some(&root), &pref),
            ExecutionRouteStatus::Unavailable {
                cause: ExecutionUnavailableCause::ToolchainMissing(_),
                ..
            }
        ));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn runs_real_process_and_streams_output() {
        let script = executable_script(
            "fake-pafio",
            "#!/bin/sh\necho starting\necho '{\"receipt\":\"ok\"}'\nexit 0\n",
        );
        let root = std::env::temp_dir().join(format!("vityo-exec-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let lines = Arc::new(std::sync::Mutex::new(Vec::new()));
        let lines_clone = lines.clone();
        let outcome = run_pafio_command(
            &root,
            &script,
            &script,
            ExecutionKind::Check,
            Arc::new(AtomicBool::new(false)),
            move |line| lines_clone.lock().unwrap().push(line),
        );
        assert!(outcome.succeeded);
        assert_eq!(outcome.exit_code, Some(0));
        assert!(outcome.stdout.contains("starting"));
        assert!(outcome.receipt_summary.is_some());
        assert!(lines.lock().unwrap().iter().any(|line| line == "starting"));
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(script.parent().unwrap());
    }

    #[test]
    fn cancel_flag_kills_viable_child_without_internal_timeout() {
        let script = executable_script("sleep-pafio", "#!/bin/sh\necho ready\nsleep 30\n");
        let root = std::env::temp_dir().join(format!("vityo-cancel-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_clone = cancel.clone();
        let canceller = thread::spawn(move || {
            thread::sleep(std::time::Duration::from_millis(80));
            cancel_clone.store(true, Ordering::SeqCst);
        });
        let outcome =
            run_pafio_command(&root, &script, &script, ExecutionKind::Run, cancel, |_| {});
        canceller.join().unwrap();
        assert!(!outcome.succeeded);
        assert!(outcome.duration_ms < 10_000);
        assert!(outcome.status_line.contains("cancelled"));
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(script.parent().unwrap());
    }
}
