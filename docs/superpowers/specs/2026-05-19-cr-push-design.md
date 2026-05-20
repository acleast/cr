# cr push 工具设计文档

**日期**: 2026-05-19  
**状态**: 已批准  
**语言**: Rust（单文件 `main.rs`）

---

## 概述

`cr push` 是一个替代 `git push` 的 CLI 工具。执行推送前，自动调用 `copilot -p` 对最近提交的代码进行 AI Review，根据结论决定是否执行真正的 `git push`，并将报告保存本地和上传到 Nginx 服务器。

---

## 整体流程

```
cr push [git参数...]
        │
        ▼
1. 调用 copilot -p "<prompt>"
   实时流式打印输出到终端
   同时捕获完整输出到内存
        │
        ▼
2. 关键词解析 → APPROVE / REJECT / UNKNOWN
        │
   ┌────┴────┐
REJECT/UNKNOWN  APPROVE
   │                │
   ▼                ▼
生成报告          生成报告
保存本地          保存本地
打印结论          上传报告到 Nginx（HTTP POST）
跳过 git push     执行 git push [透传所有参数]
                  打印结论
```

---

## 跨平台目录

使用 `dirs` crate，自动适配各平台：

| 平台 | 配置文件路径 | 报告保存路径 |
|------|------------|------------|
| Linux | `~/.config/cr/config.toml` | `~/.local/share/cr/reports/` |
| macOS | `~/Library/Application Support/cr/config.toml` | `~/Library/Application Support/cr/reports/` |
| Windows | `%APPDATA%\cr\config.toml` | `%APPDATA%\cr\reports\` |

- 路径操作全部使用 `std::path::PathBuf`，不硬编码分隔符
- 外部命令通过 `std::process::Command` 调用，跨平台一致

---

## 配置文件结构（config.toml）

```toml
[copilot]
prompt = "review最近提交的代码，最后总结是否建议合并"

[report]
# 留空则使用平台默认目录
local_dir = ""

[upload]
# "http" 或 "smb"
method = "http"

[upload.http]
url = "http://your-nginx-server/upload"
token = ""

[upload.smb]
path = ""
```

---

## 关键词解析逻辑

否定词优先匹配，避免误判：

```
包含 "不建议合并"              → REJECT
包含 "建议合并"（不含"不建议"） → APPROVE
两者都不包含                   → UNKNOWN（保守策略，等同于 REJECT）
```

UNKNOWN 时打印警告，提示用户检查 copilot skill 的输出格式。

---

## 报告格式（Markdown）

文件命名：`cr-report-{commit-hash}-{timestamp}.md`

```markdown
# CR Review Report

- **时间**: 2026-05-19 14:30:00
- **Git Commit**: abc1234
- **结论**: ❌ 不建议合并 / ✅ 建议合并 / ⚠️ 无法判断

---

## Copilot Review 输出

（copilot -p 的完整原始输出）

---

## 执行结果

- 报告已上传: http://your-nginx-server/reports/cr-report-abc1234-20260519.md
- Git Push: ✅ 已执行 / ⏭️ 已跳过
```

---

## HTTP 上传方式

使用 `reqwest`（blocking + multipart），POST 到 Nginx 上传接口：

```
POST {upload.http.url}
Content-Type: multipart/form-data

file=<报告内容>
filename=cr-report-{commit}-{timestamp}.md
```

SMB 方式备选：直接用 `std::fs::copy` 写入挂载路径。

---

## 终端输出效果

```
🔍 正在执行 Copilot Review...
─────────────────────────────────────
（copilot 输出实时流式打印）
─────────────────────────────────────
📋 结论: ✅ 建议合并
📁 报告已保存: ~/.local/share/cr/reports/cr-report-abc1234-20260519.md
☁️  报告已上传: http://your-nginx-server/reports/cr-report-abc1234-20260519.md
🚀 正在执行 git push...
✅ Git Push 成功
```

```
🔍 正在执行 Copilot Review...
─────────────────────────────────────
（copilot 输出实时流式打印）
─────────────────────────────────────
📋 结论: ❌ 不建议合并
📁 报告已保存: ~/.local/share/cr/reports/cr-report-abc1234-20260519.md
⏭️  Git Push 已跳过（请查看报告后手动处理）
```

---

## 依赖 Crates

| crate | 用途 |
|-------|------|
| `dirs` | 跨平台配置/数据目录 |
| `reqwest` | HTTP 上传（blocking + multipart） |
| `toml` | 配置文件解析 |
| `serde` + `serde_derive` | 结构体序列化 |
| `chrono` | 时间戳生成 |
| `anyhow` | 统一错误处理 |

---

## 项目结构

```
cr/
├── Cargo.toml
└── src/
    └── main.rs       # 所有逻辑在单一文件中
```

---

## 错误处理原则

- 配置文件不存在时：首次运行自动生成默认配置，提示用户编辑
- `copilot` 命令不存在：打印明确错误信息，退出码非零
- HTTP 上传失败：打印警告，报告仍保存本地，**不阻止** git push（APPROVE 情况下）
- SMB 写入失败：同上
- `git push` 失败：透传原始错误输出和退出码
