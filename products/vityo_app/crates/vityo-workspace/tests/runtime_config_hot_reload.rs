use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use vityo_workspace::{FileServiceError, WorkspaceFileService};

fn unique_directory(name: &str) -> PathBuf {
    let suffix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = std::env::temp_dir().join(format!("vityo-workspace-config-{name}-{suffix}"));
    fs::create_dir_all(&directory).unwrap();
    directory
}

#[test]
fn workspace_file_limits_hot_reload_through_the_process_singleton() {
    let Some(directory) = std::env::var_os("VITYO_WORKSPACE_TEST_ROOT") else {
        let directory = unique_directory("hot-reload");
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "workspace_file_limits_hot_reload_through_the_process_singleton",
            ])
            .env("VITYO_WORKSPACE_TEST_ROOT", &directory)
            .env("VITYO_RUNTIME_CONFIG", directory.join("runtime.json"))
            .status()
            .unwrap();
        fs::remove_dir_all(directory).unwrap();
        assert!(child.success());
        return;
    };
    let directory = PathBuf::from(directory);
    let config_path = directory.join("runtime.json");
    let root = directory.join("root");
    fs::create_dir_all(&root).unwrap();
    fs::write(
        &config_path,
        r#"{"ide":{"workspace":{"maximumFileBytes":8}}}"#,
    )
    .unwrap();

    let mut service = WorkspaceFileService::default();
    service.open_scope("workspace", &root).unwrap();
    let too_large = vec![b'x'; 9];
    assert_eq!(
        service.write("workspace", "file.txt", &too_large, false, false),
        Err(FileServiceError::CapacityExceeded)
    );

    fs::write(
        &config_path,
        r#"{"ide":{"workspace":{"maximumFileBytes":16}}}"#,
    )
    .unwrap();
    service
        .write("workspace", "file.txt", &too_large, false, false)
        .unwrap();

    fs::write(
        &config_path,
        r#"{"ide":{"workspace":{"maximumFileBytes":2,"unknownKey":true}}}"#,
    )
    .unwrap();
    assert_eq!(service.read("workspace", "file.txt").unwrap(), too_large);

    fs::remove_file(&config_path).unwrap();
    assert_eq!(service.read("workspace", "file.txt").unwrap(), too_large);
}
