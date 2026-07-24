use std::io::Write;
use tempfile::NamedTempFile;
use cr::Verdict;

#[test]
fn test_load_config_from_toml() {
    let mut f = NamedTempFile::new().unwrap();
    write!(f, r#"
[copilot]
prompt = "review代码，最后总结是否建议合并"

[report]
local_dir = ""

[upload]
method = "http"

[upload.http]
url = "http://example.com/upload"
token = "abc"

[upload.smb]
path = ""
"#).unwrap();

    let content = std::fs::read_to_string(f.path()).unwrap();
    let config: cr::Config = toml::from_str(&content).unwrap();
    assert_eq!(config.copilot.prompt, "review代码，最后总结是否建议合并");
    assert_eq!(config.upload.method, "http");
    assert_eq!(config.upload.http.url, "http://example.com/upload");
}

#[test]
fn test_sanitize_branch_name() {
    assert_eq!(cr::sanitize_name("feature/login"), "feature-login");
    assert_eq!(cr::sanitize_name("fix/bug#123"), "fix-bug-123");
    assert_eq!(cr::sanitize_name("main"), "main");
    assert_eq!(cr::sanitize_name("release/v1.0.0"), "release-v1.0.0");
}

#[test]
fn test_report_filename_format() {
    let name = cr::report_filename("myapp", "feature-login", "abc1234", "Alice", None);
    assert_eq!(name, "cr-report-myapp-feature-login-abc1234-Alice.md");
}

#[test]
fn test_find_existing_report_found() {
    let dir = tempfile::tempdir().unwrap();
    let report_name = "cr-report-myapp-main-abc1234.md";
    std::fs::write(dir.path().join(report_name), "content").unwrap();
    let result = cr::find_existing_report(dir.path(), report_name);
    assert!(result.is_some());
    assert_eq!(result.unwrap().file_name().unwrap(), report_name);
}

#[test]
fn test_find_existing_report_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let result = cr::find_existing_report(dir.path(), "cr-report-myapp-main-abc1234.md");
    assert!(result.is_none());
}

#[test]
fn test_verdict_reject() {
    assert_eq!(cr::parse_verdict("经过review，不建议合并"), Verdict::Reject);
}

#[test]
fn test_verdict_approve() {
    assert_eq!(cr::parse_verdict("代码质量不错，建议合并"), Verdict::Approve);
}

#[test]
fn test_verdict_reject_takes_priority() {
    assert_eq!(cr::parse_verdict("虽有亮点但不建议合并，建议合并后再检查"), Verdict::Reject);
}

#[test]
fn test_verdict_unknown() {
    assert_eq!(cr::parse_verdict("代码看起来还行，没有明显问题"), Verdict::Unknown);
}

#[test]
fn test_generate_report_contains_key_fields() {
    let info = cr::GitInfo {
        project: "myapp".to_string(),
        branch: "main".to_string(),
        short_hash: "abc1234".to_string(),
        author: "Alice".to_string(),
    };
    let report = cr::generate_report(
        &info,
        "这是 copilot 的输出内容，建议合并",
        &cr::Verdict::Approve,
        Some("http://server/reports/cr-report-myapp-main-abc1234.md"),
        true,
    );
    assert!(report.contains("myapp"));
    assert!(report.contains("main"));
    assert!(report.contains("abc1234"));
    assert!(report.contains("✅ 建议合并"));
    assert!(report.contains("这是 copilot 的输出内容"));
    assert!(report.contains("http://server/reports/"));
    assert!(report.contains("✅ 已执行"));
}

#[test]
fn test_run_copilot_uses_configured_args_without_implicit_prompt_flag() {
    let output = cr::run_copilot("printf", &["%s".to_string()], "codex prompt").unwrap();
    assert_eq!(output, "codex prompt\n");
}

#[test]
fn test_first_run_default_config_uses_full_copilot_args() {
    let dir = tempfile::tempdir().unwrap();
    let old_config_home = std::env::var_os("XDG_CONFIG_HOME");
    std::env::set_var("XDG_CONFIG_HOME", dir.path());

    let err = cr::load_config().unwrap_err();
    let first_run = err.downcast_ref::<cr::FirstRunError>().unwrap();
    let content = std::fs::read_to_string(&first_run.config_path).unwrap();
    let config: cr::Config = toml::from_str(&content).unwrap();

    assert_eq!(config.copilot.command, "copilot");
    assert_eq!(
        config.copilot.extra_args,
        vec![
            "--autopilot",
            "--yolo",
            "--allow-all",
            "--max-autopilot-continues",
            "10",
            "-p"
        ]
    );
    assert!(content.contains("如需改用 codex"));

    match old_config_home {
        Some(value) => std::env::set_var("XDG_CONFIG_HOME", value),
        None => std::env::remove_var("XDG_CONFIG_HOME"),
    }
}
