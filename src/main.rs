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

// ── 报告生成 ──────────────────────────────────────────────────

pub fn generate_report(
    info: &GitInfo,
    copilot_output: &str,
    verdict: &Verdict,
    upload_url: Option<&str>,
    pushed: bool,
) -> String {
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let verdict_str = match verdict {
        Verdict::Approve => "✅ 建议合并",
        Verdict::Reject => "❌ 不建议合并",
        Verdict::Unknown => "⚠️ 无法判断",
    };
    let push_str = if pushed { "✅ 已执行" } else { "⏭️ 已跳过" };
    let upload_str = match upload_url {
        Some(url) => url.to_string(),
        None => "未上传".to_string(),
    };
    format!(
        "# CR Review Report\n\n\
        - **时间**: {now}\n\
        - **项目**: {project}\n\
        - **分支**: {branch}\n\
        - **Git Commit**: {hash}\n\
        - **结论**: {verdict}\n\n\
        ---\n\n\
        ## Copilot Review 输出\n\n\
        {output}\n\n\
        ---\n\n\
        ## 执行结果\n\n\
        - 报告已上传: {upload}\n\
        - Git Push: {push}\n",
        now = now,
        project = info.project,
        branch = info.branch,
        hash = info.short_hash,
        verdict = verdict_str,
        output = copilot_output,
        upload = upload_str,
        push = push_str,
    )
}

// ── 关键词解析 ─────────────────────────────────────────────────

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Verdict {
    Approve,
    Reject,
    Unknown,
}

pub fn parse_verdict(output: &str) -> Verdict {
    if output.contains("不建议合并") {
        Verdict::Reject
    } else if output.contains("建议合并") {
        Verdict::Approve
    } else {
        Verdict::Unknown
    }
}

// ── 报告目录与文件管理 ─────────────────────────────────────────

pub fn reports_dir(config: &Config) -> Result<PathBuf> {
    let dir = if config.report.local_dir.is_empty() {
        let base = dirs::data_local_dir().context("无法获取数据目录")?;
        base.join("cr").join("reports")
    } else {
        PathBuf::from(&config.report.local_dir)
    };
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("无法创建报告目录: {}", dir.display()))?;
    Ok(dir)
}

pub fn find_existing_report(dir: &std::path::Path, filename: &str) -> Option<PathBuf> {
    let path = dir.join(filename);
    if path.exists() { Some(path) } else { None }
}

// ── Git 信息 ──────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct GitInfo {
    pub project: String,
    pub branch: String,
    pub short_hash: String,
}

pub fn sanitize_name(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '.' { c } else { '-' })
        .collect()
}

pub fn report_filename(project: &str, branch: &str, short_hash: &str) -> String {
    format!("cr-report-{}-{}-{}.md", project, branch, short_hash)
}

fn run_git(args: &[&str]) -> Result<String> {
    let output = std::process::Command::new("git")
        .args(args)
        .output()
        .with_context(|| format!("无法执行 git {:?}", args))?;
    if !output.status.success() {
        anyhow::bail!(
            "git {} 失败: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

pub fn get_git_info() -> Result<GitInfo> {
    let toplevel = run_git(&["rev-parse", "--show-toplevel"])?;
    let project = std::path::PathBuf::from(&toplevel)
        .file_name()
        .map(|n| sanitize_name(&n.to_string_lossy()))
        .unwrap_or_else(|| "unknown".to_string());

    let branch_raw = run_git(&["rev-parse", "--abbrev-ref", "HEAD"])?;
    let branch = sanitize_name(&branch_raw);

    let short_hash = run_git(&["rev-parse", "--short=7", "HEAD"])?;

    Ok(GitInfo { project, branch, short_hash })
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
