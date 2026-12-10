use std::{fs, path::PathBuf, process::Command};
use vityo_core::config::{ConfigStore, ModelConfig};
use vityo_runtime::{JobError, JobKind, ServiceRuntime};

#[test]
fn reload_affects_new_jobs_and_provider_profiles() {
    let Some(root) = std::env::var_os("VITYO_POLICY_TEST_ROOT") else {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&root).unwrap();
        let run = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "reload_affects_new_jobs_and_provider_profiles"])
            .env("VITYO_POLICY_TEST_ROOT", &root)
            .env("VITYO_RUNTIME_CONFIG", root.join("runtime.json"))
            .status()
            .unwrap();
        fs::remove_dir_all(root).unwrap();
        assert!(run.success());
        return;
    };
    let root = PathBuf::from(root);
    let path = root.join("runtime.json");
    fs::write(
        &path,
        r#"{"ide":{"runtime":{"maximumJobs":1,"maximumJobOutputBytes":2}}}"#,
    )
    .unwrap();
    let mut service = ServiceRuntime::default();
    service.jobs.start("first".into(), JobKind::Task).unwrap();
    assert_eq!(
        service.jobs.start("second".into(), JobKind::Task),
        Err(JobError::CapacityExceeded)
    );
    fs::write(&path, r#"{"ide":{"runtime":{"maximumJobs":2,"maximumJobOutputBytes":4},"modelDefaults":{"candidates":["example"],"defaultModel":"example","maxConcurrency":7}}}"#).unwrap();
    service.jobs.start("second".into(), JobKind::Task).unwrap();
    for id in ["first", "second"] {
        service.jobs.append_output(id, b"1234").unwrap();
    }
    assert_eq!(service.jobs.output("first").unwrap(), b"34");
    assert_eq!(service.jobs.output("second").unwrap(), b"1234");
    let store = ConfigStore::new(root);
    let defaults = ModelConfig::default();
    store.write_provider_config(&defaults, true).unwrap();
    let provider = store.read_provider_config().unwrap();
    assert_eq!(provider["model"], "example");
    assert_eq!(provider["capabilities"]["maxConcurrency"], 7);
    assert!(provider["auth"]["secretRef"].is_object());
}
