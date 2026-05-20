#![allow(dead_code)]

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// ── 配置结构体 ────────────────────────────────────────────────

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Config {
    pub copilot: CopilotConfig,
    #[serde(default)]
    pub report: ReportConfig,
    pub upload: UploadConfig,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct CopilotConfig {
    pub prompt: String,
}

#[derive(Debug, Deserialize, Serialize, Clone, Default)]
pub struct ReportConfig {
    #[serde(default)]
    pub local_dir: String,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct UploadConfig {
    pub method: String,
    #[serde(default)]
    pub http: HttpUploadConfig,
    #[serde(default)]
    pub smb: SmbUploadConfig,
}

#[derive(Debug, Deserialize, Serialize, Clone, Default)]
pub struct HttpUploadConfig {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub token: String,
}

#[derive(Debug, Deserialize, Serialize, Clone, Default)]
pub struct SmbUploadConfig {
    #[serde(default)]
    pub path: String,
}

// ── 默认配置内容 ──────────────────────────────────────────────

const DEFAULT_CONFIG: &str = r#"[copilot]
prompt = "review最近提交的代码，最后总结是否建议合并"

[report]
local_dir = ""

[upload]
method = "http"

[upload.http]
url = "http://your-nginx-server/upload"
token = ""

[upload.smb]
path = ""
"#;

// ── 首次运行错误类型 ──────────────────────────────────────────

/// Returned by load_config() when the config file did not exist and was just created.
/// The caller (main) should print a message and exit.
#[derive(Debug)]
pub struct FirstRunError {
    pub config_path: PathBuf,
}

impl std::fmt::Display for FirstRunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "首次运行：已创建默认配置 {}，请编辑后重新运行 cr push", self.config_path.display())
    }
}

impl std::error::Error for FirstRunError {}

// ── 配置加载 ──────────────────────────────────────────────────

pub fn config_path() -> Result<PathBuf> {
    let base = dirs::config_dir().context("无法获取配置目录")?;
    Ok(base.join("cr").join("config.toml"))
}

pub fn load_config() -> Result<Config> {
    let path = config_path()?;
    if !path.exists() {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, DEFAULT_CONFIG)?;
        return Err(anyhow::Error::new(FirstRunError { config_path: path }));
    }
    let content = std::fs::read_to_string(&path)
        .with_context(|| format!("无法读取配置文件: {}", path.display()))?;
    let config: Config = toml::from_str(&content)
        .with_context(|| format!("配置文件格式错误: {}", path.display()))?;
    Ok(config)
}

fn main() -> Result<()> {
    let _config = match load_config() {
        Ok(cfg) => cfg,
        Err(e) => {
            if let Some(first_run) = e.downcast_ref::<FirstRunError>() {
                eprintln!("⚙️  已创建默认配置文件: {}", first_run.config_path.display());
                eprintln!("   请编辑配置后重新运行 cr push");
                std::process::exit(1);
            }
            return Err(e);
        }
    };
    println!("cr push tool - placeholder");
    Ok(())
}
