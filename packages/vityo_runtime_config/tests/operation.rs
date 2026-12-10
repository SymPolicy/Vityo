use std::{
    fs,
    future::{Future, poll_fn},
    process::Command,
    sync::Arc,
    task::{Context, Poll, Waker},
};
use vityo_runtime_config::{in_operation, runtime_config};

#[test]
fn suspended_turn_keeps_its_policy_after_reload() {
    if let Some(root) = std::env::var_os("VITYO_CONFIG_TEST_ROOT") {
        let file = std::path::Path::new(&root).join("runtime.json");
        fs::write(&file, r#"{"ide":{"modelDefaults":{"maxConcurrency":2}}}"#).unwrap();
        let mut ready = false;
        let mut cx = Context::from_waker(Waker::noop());
        let mut turn = std::pin::pin!(in_operation(async {
            let initial = runtime_config();
            poll_fn(|_| {
                if ready {
                    Poll::Ready(())
                } else {
                    ready = true;
                    Poll::Pending
                }
            })
            .await;
            assert!(Arc::ptr_eq(&runtime_config(), &initial));
            assert_eq!(initial.ide.model_defaults.max_concurrency, 2);
        }));
        assert!(turn.as_mut().poll(&mut cx).is_pending());
        let stamp = fs::metadata(&file).unwrap().modified().unwrap();
        fs::write(&file, r#"{"ide":{"modelDefaults":{"maxConcurrency":7}}}"#).unwrap();
        fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(stamp)
            .unwrap();
        let new = runtime_config();
        assert_eq!(new.ide.model_defaults.max_concurrency, 7);
        assert!(turn.as_mut().poll(&mut cx).is_ready());
        fs::write(&file, b"{").unwrap();
        assert!(Arc::ptr_eq(&new, &runtime_config()));
        return;
    }
    let root = std::env::temp_dir().join(format!("vityo-config-turn-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "suspended_turn_keeps_its_policy_after_reload",
            "--nocapture",
        ])
        .env("VITYO_CONFIG_TEST_ROOT", &root)
        .env("VITYO_RUNTIME_CONFIG", root.join("runtime.json"))
        .output()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(
        child.status.success(),
        "{}",
        String::from_utf8_lossy(&child.stderr)
    );
    assert!(String::from_utf8_lossy(&child.stderr).contains("previous valid"));
}
