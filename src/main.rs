#![allow(dead_code)]

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write as IoWrite};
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
    #[serde(default = "default_ai_command")]
    pub command: String,
    #[serde(default)]
    pub extra_args: Vec<String>,
    pub prompt: String,
}

fn default_ai_command() -> String {
    "copilot".to_string()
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
# 默认使用 copilot；prompt 会自动追加到 extra_args 之后。
# 等价命令：
# copilot --autopilot --yolo --allow-all --max-autopilot-continues 10 -p "<prompt>"
command = "copilot"
extra_args = ["--autopilot", "--yolo", "--allow-all", "--max-autopilot-continues", "10", "-p"]

# 如需改用 codex：
# command = "codex"
# extra_args = ["exec", "--dangerously-bypass-approvals-and-sandbox"]
#
# 如需改用 claude code：
# command = "claude"
# extra_args = ["-p"]
prompt = "review最近提交的代码，使用中文输出报告，在报告中指明建议合并还是不建议合并"

[report]
local_dir = ""

[upload]
method = "http"

[upload.http]
url = "http://172.28.87.30:8090/upload"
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
    pub author: String,
}

pub fn sanitize_name(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '.' { c } else { '-' })
        .collect()
}

pub fn report_filename(project: &str, branch: &str, short_hash: &str, author: &str, issue: Option<&str>) -> String {
    match issue {
        Some(n) => format!("cr-report-{}-{}-{}-{}-#{}.md", project, branch, short_hash, author, n),
        None    => format!("cr-report-{}-{}-{}-{}.md", project, branch, short_hash, author),
    }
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

    let author_raw = run_git(&["log", "-1", "--format=%an"])?;
    let author = sanitize_name(&author_raw);

    Ok(GitInfo { project, branch, short_hash, author })
}

/// 从 refspec 目标端提取纯分支名：
/// - 去掉 `refs/heads/`、`refs/for/` 前缀
/// - 截断 `%`（Gerrit push options）及其后内容
/// - 截断 `~`（如 `branch~2`）
fn extract_branch_name(refspec_target: &str) -> String {
    let s = refspec_target
        .trim_start_matches("refs/heads/")
        .trim_start_matches("refs/for/");
    // 截断 Gerrit push options（%r=xxx, %topic=xxx ...）
    let s = s.split('%').next().unwrap_or(s);
    // 截断 ~N
    let s = s.split('~').next().unwrap_or(s);
    sanitize_name(s.trim())
}

/// 解析 git push 实际要推送到的远端分支名。
///
/// 解析优先级：
/// 1. git_args 中形如 `refs/heads/foo`、`HEAD:foo`、`local:remote` 的显式 refspec
/// 2. git_args 中的单个裸名（如 `review`），查 .git/config push refspec
/// 3. 当前分支在 .git/config 中配置的 merge 引用（tracking branch）
/// 4. 回退到本地分支名
pub fn resolve_remote_branch(local_branch: &str, git_args: &[&str]) -> String {
    // 1. 从 git_args 里找显式 refspec（跳过 --flags 和 remote 名）
    for arg in git_args.iter().filter(|a| !a.starts_with('-')) {
        if let Some(remote) = arg.strip_prefix("HEAD:") {
            return extract_branch_name(remote);
        }
        if arg.contains(':') {
            // local:remote 形式，取冒号后半部分
            let remote = arg.splitn(2, ':').nth(1).unwrap_or("");
            if !remote.is_empty() {
                return extract_branch_name(remote);
            }
        }
    }

    // 2. git_args 中的单个裸名可能是 .git/config 里定义的 push remote shorthand
    //    先收集所有非 flag、非 remote-url 的裸参数
    let bare: Vec<&str> = git_args.iter()
        .filter(|a| !a.starts_with('-') && !a.contains("://") && !a.contains('@'))
        .copied()
        .collect();

    // bare[0] 通常是 remote 名（如 origin），bare[1] 是 refspec
    if bare.len() >= 2 {
        let refspec = bare[1];
        if refspec.contains(':') {
            let remote = refspec.splitn(2, ':').nth(1).unwrap_or("");
            if !remote.is_empty() {
                return extract_branch_name(remote);
            }
        }
        return extract_branch_name(refspec);
    }

    // remote 名（bare[0]），查 .git/config 该 remote 的 push refspec
    let remote_name = bare.first().copied().unwrap_or("origin");
    let push_refspec_key = format!("remote.{}.push", remote_name);
    if let Ok(refspec) = run_git(&["config", "--get", &push_refspec_key]) {
        // refspec 可能是 refs/heads/foo 或 HEAD:refs/for/foo%r=xxx
        let target = if refspec.contains(':') {
            refspec.splitn(2, ':').nth(1).unwrap_or(&refspec).to_string()
        } else {
            refspec
        };
        let branch = extract_branch_name(&target);
        if !branch.is_empty() {
            return branch;
        }
    }

    // 3. 查当前分支的 tracking merge ref：branch.<name>.merge
    let merge_key = format!("branch.{}.merge", local_branch);
    if let Ok(merge_ref) = run_git(&["config", "--get", &merge_key]) {
        let branch = extract_branch_name(&merge_ref);
        if !branch.is_empty() {
            return branch;
        }
    }

    // 4. 回退：使用本地分支名
    local_branch.to_string()
}

/// 从 commit message 中提取第一个 #数字 单号，如 "#16381"
pub fn extract_issue_number(commit_msg: &str) -> Option<String> {
    for word in commit_msg.split_whitespace() {
        let w = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '#');
        if w.starts_with('#') {
            let digits: String = w[1..].chars().take_while(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() {
                return Some(digits);
            }
        }
    }
    None
}

// ── Copilot 执行 ──────────────────────────────────────────────

pub fn run_copilot(command: &str, extra_args: &[String], prompt: &str) -> Result<String> {
    // Windows 上 npm 全局命令实际是 .cmd 脚本，需通过 cmd /C 调用
    #[cfg(target_os = "windows")]
    let mut child = {
        let mut all_args: Vec<&str> = vec!["/C", command];
        all_args.extend(extra_args.iter().map(|s| s.as_str()));
        all_args.push(prompt);
        std::process::Command::new("cmd")
            .args(&all_args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::inherit())
            .spawn()
            .with_context(|| format!("无法启动 {} 命令，请确认已安装并在 PATH 中", command))?
    };
    #[cfg(not(target_os = "windows"))]
    let mut child = std::process::Command::new(command)
        .args(extra_args)
        .arg(prompt)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::inherit())
        .spawn()
        .with_context(|| format!("无法启动 {} 命令，请确认已安装并在 PATH 中", command))?;

    let stdout = child.stdout.take().context("无法获取 AI 命令的 stdout")?;
    let reader = BufReader::new(stdout);
    let mut full_output = String::new();
    let stdout_handle = std::io::stdout();

    for line in reader.lines() {
        let line = line.context("读取 AI 命令输出时出错")?;
        {
            let mut out = stdout_handle.lock();
            out.write_all(line.as_bytes()).context("写入终端失败")?;
            out.write_all(b"\n").context("写入终端失败")?;
            out.flush().context("刷新终端失败")?;
        }
        full_output.push_str(&line);
        full_output.push('\n');
    }

    let status = child.wait().context("等待 AI 命令进程结束时出错")?;
    if !status.success() {
        anyhow::bail!("{} 命令退出码非零: {:?}", command, status.code());
    }
    Ok(full_output)
}

// ── 报告上传 ──────────────────────────────────────────────────

pub fn upload_report(config: &Config, filename: &str, content: &str) -> Result<String> {
    match config.upload.method.as_str() {
        "http" => upload_http(&config.upload.http, filename, content),
        "smb" => upload_smb(&config.upload.smb, filename, content),
        other => anyhow::bail!("不支持的上传方式: {}", other),
    }
}

fn upload_http(cfg: &HttpUploadConfig, filename: &str, content: &str) -> Result<String> {
    if cfg.url.is_empty() {
        anyhow::bail!("HTTP 上传 URL 未配置");
    }
    let client = reqwest::blocking::Client::new();
    let part = reqwest::blocking::multipart::Part::text(content.to_string())
        .file_name(filename.to_string())
        .mime_str("text/markdown")?;
    let form = reqwest::blocking::multipart::Form::new().part("file", part);
    let mut req = client.post(&cfg.url).multipart(form);
    if !cfg.token.is_empty() {
        req = req.header("Authorization", format!("Bearer {}", cfg.token));
    }
    let resp = req.send().context("HTTP 上传请求失败")?;
    if !resp.status().is_success() {
        anyhow::bail!("HTTP 上传返回非成功状态码: {}", resp.status());
    }
    // 返回报告在 Nginx 上的推断 URL（将 upload 路径替换为 reports 路径）
    let base = cfg.url.strip_suffix("/upload").unwrap_or(&cfg.url).trim_end_matches('/');
    Ok(format!("{}/reports/{}", base, filename))
}

fn upload_smb(cfg: &SmbUploadConfig, filename: &str, content: &str) -> Result<String> {
    if cfg.path.is_empty() {
        anyhow::bail!("SMB 路径未配置");
    }
    let dest = PathBuf::from(&cfg.path).join(filename);
    std::fs::write(&dest, content)
        .with_context(|| format!("无法写入 SMB 路径: {}", dest.display()))?;
    Ok(dest.display().to_string())
}

// ── 配置加载辅助 ─────────────────────────────────────────────

fn load_config_or_exit() -> Result<Config> {
    match load_config() {
        Ok(cfg) => Ok(cfg),
        Err(e) => {
            if let Some(first_run) = e.downcast_ref::<FirstRunError>() {
                eprintln!("⚙️  已创建默认配置文件: {}", first_run.config_path.display());
                eprintln!("   请编辑配置后重新运行");
                std::process::exit(1);
            }
            Err(e)
        }
    }
}

// ── Commit Amend ─────────────────────────────────────────────

pub fn amend_commit_with_report(filename: &str, verdict: &Verdict, command: &str) -> Result<()> {
    let current_msg = run_git(&["log", "-1", "--format=%B"])?;
    let verdict_str = match verdict {
        Verdict::Approve => "建议合并",
        Verdict::Reject  => "不建议合并",
        Verdict::Unknown => "无法判断",
    };
    let report_line = format!("CR-Report: {}  [{}] [{}]", filename, verdict_str, command);

    // 若已有 CR-Report 行则替换，否则追加
    let new_msg = if current_msg.contains("CR-Report:") {
        current_msg
            .lines()
            .map(|l| if l.starts_with("CR-Report:") { report_line.as_str() } else { l })
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        format!("{}\n{}", current_msg.trim_end(), report_line)
    };
    let status = std::process::Command::new("git")
        .args(["commit", "--amend", "-m", &new_msg])
        .status()
        .context("无法执行 git commit --amend")?;
    if !status.success() {
        anyhow::bail!("git commit --amend 失败");
    }
    Ok(())
}

fn main() -> Result<()> {
    // ── 解析参数 ──────────────────────────────────────────────
    let raw_args: Vec<String> = std::env::args().skip(1).collect();

    let subcmd = raw_args.first().map(|s| s.as_str());

    // ── 子命令：upload-report <文件路径> ─────────────────────
    if subcmd == Some("upload-report") {
        let file_path = raw_args.get(1).map(|s| s.as_str()).unwrap_or("");
        if file_path.is_empty() {
            eprintln!("用法: cr upload-report <报告文件路径>");
            std::process::exit(1);
        }
        let path = std::path::Path::new(file_path);
        let filename = path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("report.md");
        let content = std::fs::read_to_string(path)
            .with_context(|| format!("无法读取文件: {}", file_path))?;
        let config = load_config_or_exit()?;
        match upload_report(&config, filename, &content) {
            Ok(url) => {
                println!("☁️  报告已上传: {}", url);
                return Ok(());
            }
            Err(e) => {
                eprintln!("❌ 上传失败: {}", e);
                std::process::exit(1);
            }
        }
    }

    // 第一个参数必须是 "push"
    if subcmd != Some("push") {
        eprintln!("用法:");
        eprintln!("  cr push [-f] [git push 参数...]");
        eprintln!("  cr upload-report <报告文件路径>");
        std::process::exit(1);
    }

    // 从剩余参数中提取 -f 标志（不透传给 git）
    let rest: Vec<String> = raw_args.into_iter().skip(1).collect();
    let force_flag = rest.iter().any(|a| a == "-f");
    let git_args: Vec<&str> = rest.iter()
        .filter(|a| a.as_str() != "-f")
        .map(|s| s.as_str())
        .collect();

    // ── 加载配置 ──────────────────────────────────────────────
    let config = load_config_or_exit()?;

    // ── 获取 Git 信息 ─────────────────────────────────────────
    let info = get_git_info()?;
    let remote_branch = resolve_remote_branch(&info.branch, &git_args);
    let commit_msg = run_git(&["log", "-1", "--format=%s"]).unwrap_or_default();
    let issue = extract_issue_number(&commit_msg);
    let filename = report_filename(&info.project, &remote_branch, &info.short_hash, &info.author, issue.as_deref());
    let reports_dir = reports_dir(&config)?;
    let report_path = reports_dir.join(&filename);

    // ── -f 强制推送：检查已有报告 ─────────────────────────────
    if force_flag {
        if let Some(existing) = find_existing_report(&reports_dir, &filename) {
            println!("⚡ 检测到已有报告: {}，跳过 Review，强制推送...", filename);
            let mut push_cmd_args = vec!["push"];
            push_cmd_args.extend_from_slice(&git_args);
            push_cmd_args.push("--force");
            println!("🚀 正在执行 git push --force...");
            let status = std::process::Command::new("git")
                .args(&push_cmd_args)
                .status()
                .context("无法执行 git push")?;
            println!("📁 已有报告位置: {}", existing.display());
            std::process::exit(status.code().unwrap_or(1));
        }
        // 未找到已有报告，继续正常 Review 流程
    }

    // ── 检查是否已有本次 commit 的报告，有则复用 ─────────────
    let copilot_output = if let Some(existing) = find_existing_report(&reports_dir, &filename) {
        println!("📋 检测到已有报告: {}，跳过 Review，复用报告内容...", filename);
        std::fs::read_to_string(&existing)
            .with_context(|| format!("无法读取已有报告: {}", existing.display()))?
    } else {
        // ── 执行 AI Review ────────────────────────────────────
        println!("🔍 正在执行 {} Review...", config.copilot.command);
        println!("─────────────────────────────────────");
        let output = run_copilot(&config.copilot.command, &config.copilot.extra_args, &config.copilot.prompt)?;
        println!("─────────────────────────────────────");
        output
    };

    // ── 解析结论 ──────────────────────────────────────────────
    let verdict = parse_verdict(&copilot_output);
    let verdict_display = match &verdict {
        Verdict::Approve => "✅ 建议合并",
        Verdict::Reject  => "❌ 不建议合并",
        Verdict::Unknown => "⚠️ 无法判断（保守处理，跳过推送）",
    };
    if verdict == Verdict::Unknown {
        eprintln!("⚠️  警告: Copilot 输出中未检测到明确结论，请检查 copilot skill 配置");
    }
    println!("📋 结论: {}", verdict_display);

    let do_push = verdict == Verdict::Approve;

    // ── 生成并保存报告（先不含上传 URL）──────────────────────
    let report_content_tmp = generate_report(&info, &copilot_output, &verdict, None, do_push);
    std::fs::write(&report_path, &report_content_tmp)?;
    println!("📁 报告已保存: {}", report_path.display());

    // ── Amend commit，追加报告路径 ────────────────────────────
    if do_push {
        match amend_commit_with_report(&filename, &verdict, &config.copilot.command) {
            Ok(()) => println!("✏️  已将报告信息追加到 commit message"),
            Err(e) => eprintln!("⚠️  git commit --amend 失败（已跳过）: {}", e),
        }
    }

    // ── 上传报告（无论结论如何）──────────────────────────────
    let upload_url = match upload_report(&config, &filename, &report_content_tmp) {
        Ok(url) => {
            println!("☁️  报告已上传: {}", url);
            Some(url)
        }
        Err(e) => {
            eprintln!("⚠️  报告上传失败（已跳过）: {}", e);
            None
        }
    };

    // ── 更新报告（含上传 URL）────────────────────────────────
    let final_content = generate_report(&info, &copilot_output, &verdict, upload_url.as_deref(), do_push);
    std::fs::write(&report_path, &final_content)?;

    // ── 按结论决定是否 git push ───────────────────────────────
    if do_push {
        let mut push_args = vec!["push"];
        push_args.extend_from_slice(&git_args);
        println!("🚀 正在执行 git push...");
        let status = std::process::Command::new("git")
            .args(&push_args)
            .status()
            .context("无法执行 git push")?;
        if status.success() {
            println!("✅ Git Push 成功");
        } else {
            eprintln!("❌ Git Push 失败");
        }
        std::process::exit(status.code().unwrap_or(1));
    } else {
        println!("⏭️  Git Push 已跳过（请查看报告后手动处理）");
        std::process::exit(1);
    }
}
