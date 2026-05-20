use std::io::Write;
use tempfile::NamedTempFile;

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
