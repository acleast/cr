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
cr push [-f] [git参数...]
        │
        ▼
1. 获取当前 项目名、分支名、commit hash（前7位）
   构造报告文件名：
   cr-report-{project}-{branch}-{short-hash}.md
        │
        ▼
2. 检查 -f 参数
   ├─ 有 -f：在本地报告目录搜索同名报告
   │         ├─ 找到 → 跳过 Review，直接强制 git push（追加 --force）
   │         └─ 未找到 → 继续正常 Review 流程
   └─ 无 -f：继续正常 Review 流程
        │
        ▼
3. 调用 copilot -p "<prompt>"
   实时流式打印输出到终端
   同时捕获完整输出到内存
        │
        ▼
4. 关键词解析 → APPROVE / REJECT / UNKNOWN
        │
   ┌────┴────┐
REJECT/UNKNOWN  APPROVE
   │                │
   ▼                ▼
生成报告          生成报告
保存本地          保存本地
打印结论          用 git commit --amend 将报告路径追加到 commit message
跳过 git push     上传报告到 Nginx（HTTP POST）
                  执行 git push [透传所有参数]
                  打印结论
```

### -f 强制推送逻辑说明

- `-f` 是 `cr push` 自身的标志位，不透传给 `git push`
- 检测到已有报告时，工具自行在透传参数末尾追加 `--force`
- 报告文件名匹配规则：精确匹配 `cr-report-{project}-{branch}-{short-hash}.md`，确保是同一个 commit 的报告
- 找到已有报告时，终端提示：`⚡ 检测到已有报告，跳过 Review，强制推送...`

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

文件命名：`cr-report-{project}-{branch}-{short-hash}.md`

示例：`cr-report-myapp-feature-login-abc1234.md`

- `{project}`：当前 git 仓库目录名（`git rev-parse --show-toplevel` 取最后一段）
- `{branch}`：当前分支名（`git rev-parse --abbrev-ref HEAD`），特殊字符替换为 `-`
- `{short-hash}`：当前 commit 的前 7 位 hash

```markdown
# CR Review Report

- **时间**: 2026-05-19 14:30:00
- **项目**: myapp
- **分支**: feature-login
- **Git Commit**: abc1234
- **结论**: ❌ 不建议合并 / ✅ 建议合并 / ⚠️ 无法判断

---

## Copilot Review 输出

（copilot -p 的完整原始输出）

---

## 执行结果

- 报告已上传: http://your-nginx-server/reports/cr-report-myapp-feature-login-abc1234.md
- Git Push: ✅ 已执行 / ⏭️ 已跳过
```

---

## Commit Message 追加报告路径

APPROVE 后、执行 `git push` 之前，用 `git commit --amend --no-edit` 将报告路径追加到最新 commit message 末尾：

```
原始 commit message 内容

CR-Report: ~/.local/share/cr/reports/cr-report-myapp-feature-login-abc1234.md
```

- 使用 `--no-edit` 不弹出编辑器，静默追加
- 追加后 commit hash 会变化（amend 行为），这是预期的
- 若 amend 失败（如仓库处于 rebase 状态），打印警告但不阻止推送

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
📁 报告已保存: ~/.local/share/cr/reports/cr-report-myapp-feature-login-abc1234.md
✏️  已将报告路径追加到 commit message
☁️  报告已上传: http://your-nginx-server/reports/cr-report-myapp-feature-login-abc1234.md
🚀 正在执行 git push...
✅ Git Push 成功
```

```
🔍 正在执行 Copilot Review...
─────────────────────────────────────
（copilot 输出实时流式打印）
─────────────────────────────────────
📋 结论: ❌ 不建议合并
📁 报告已保存: ~/.local/share/cr/reports/cr-report-myapp-feature-login-abc1234.md
⏭️  Git Push 已跳过（请查看报告后手动处理）
```

```
# -f 且已有报告的情况
⚡ 检测到已有报告: cr-report-myapp-feature-login-abc1234.md，跳过 Review，强制推送...
🚀 正在执行 git push --force...
✅ Git Push 成功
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
- `git commit --amend` 失败（rebase/merge 状态）：打印警告，不阻止推送
- `git push` 失败：透传原始错误输出和退出码
