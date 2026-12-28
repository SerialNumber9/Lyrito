<div align="center">

<img src="web/icon.svg" width="56" alt="">

# Lyrito

### 一个可以随手逛逛的开源 AI 工具广场

**简体中文** · [English](README.en.md)

从每日精选和小众推荐里，发现用得上的 Skill、Plugin 和 MCP 服务。Lyrito 收录时核验来源，安装前在本机复查内容。

第三方应用可以将 [Lyrito Registry](#接入-lyrito-registry) 用作自己的插件目录，展示 Lyrito 对具体版本的安全审计结果。

**[↓ 下载 Windows 免安装版](https://github.com/SerialNumber9/Lyrito/releases/latest/download/Lyrito.exe)** · [开发者自荐](https://github.com/SerialNumber9/Lyrito-Registry/issues/new?template=tool.yml&title=%5BDeveloper%20submission%5D%20) · [推荐好工具](https://github.com/SerialNumber9/Lyrito-Registry/issues/new?template=tool.yml&title=%5BCommunity%20recommendation%5D%20) · [快速开始](#快速开始) · [安全审查](#安全检查) · [支持的客户端](#支持格式与本地-agent) · [从源码构建](#从源码构建)

![Tauri 2](https://img.shields.io/badge/Tauri%202-24C8DB?logo=tauri&logoColor=black&style=flat) ![Rust](https://img.shields.io/badge/Rust-242428?logo=rust&logoColor=white&style=flat) ![JavaScript](https://img.shields.io/badge/JavaScript-F7DF1E?logo=javascript&logoColor=black&style=flat) ![SQLite](https://img.shields.io/badge/SQLite-07405E?logo=sqlite&logoColor=white&style=flat) ![Python](https://img.shields.io/badge/Python-3776AB?logo=python&logoColor=white&style=flat)

<img src="docs/storefront.gif" width="900" alt="工具广场离线预览：浏览每日精选，搜索 expo-overview，查看来源和安全检查结果">

<sub>工具广场预览 · 浏览精选 → 搜索扩展 → 核对来源与安全检查结果</sub>

</div>

## 快速开始

1. [直接下载最新版 Lyrito.exe](https://github.com/SerialNumber9/Lyrito/releases/latest/download/Lyrito.exe)，也可以在 [GitHub Releases](https://github.com/SerialNumber9/Lyrito/releases/latest) 查看更新说明。
2. 将 `Lyrito.exe` 放到固定文件夹，双击运行。系统需要 WebView2，无需配置开发环境。
3. 打开「今日精选」随便逛逛，或在设置中查看已检测到的 AI 客户端。
4. 在扩展列表中选好目标 Agent，优先点击卡片上的**官方安装**。未标记为官方的仓库显示**上游安装**。

**官方安装或上游安装**会从收录版本对应的 README 提取命令，优先展示适合当前 Agent 的步骤。扩展目录里找不到安装命令时，Lyrito 会查找仓库根目录的 README，其中的说明可能适用于整个工具集。你可以打开原文或复制命令，Lyrito 不会自动执行。

**Lyrito 一键安装**适合想直接使用已审查版本的用户。上游命令可能下载其他版本，执行前请核对下载内容。[查看各 Agent 的支持情况](#各-agent-的原生支持情况)。

使用 MCP 时，请在原位置替换程序进行更新，保持文件路径不变。

安装会写入本地文件。插件可能需要启用，MCP 服务可能需要重启客户端或补充配置。

## 提交扩展

[开发者自荐](https://github.com/SerialNumber9/Lyrito-Registry/issues/new?template=tool.yml&title=%5BDeveloper%20submission%5D%20) · [推荐好工具](https://github.com/SerialNumber9/Lyrito-Registry/issues/new?template=tool.yml&title=%5BCommunity%20recommendation%5D%20)

可以直接在 GitHub 提交 Skill、Plugin 或 MCP。请在预填的标题后补上项目名，第一栏填写公开仓库地址，第二栏说明它能解决什么问题。如果仓库包含多个扩展，请注明对应目录。提交内容公开，收录前由 Agent 逐版本审核。

做了一个小众工具？每日推荐有 30% 的位置留给冷门宝藏。只有 5 颗 Star 的项目也有机会入选，提交不保证收录或上首页。

## 接入 Lyrito Registry

如果你正在开发 AI 客户端、IDE 或 Agent 平台，可以直接用 [Lyrito Registry](https://github.com/SerialNumber9/Lyrito-Registry) 搭建应用内的扩展中心。用户无需安装 Lyrito，就能在你的界面里搜索 Skill、Plugin 和 MCP 服务，查看来源、版本指纹和静态安全审计结果。

在 Python 3.10+ 虚拟环境中安装 [Python SDK](https://pypi.org/project/lyrito-registry/)。Node.js 20+ 后端还需安装 [npm 适配器](https://www.npmjs.com/package/@lyrito/registry)。适配器会调用 Python 核验器，运行时请保持虚拟环境激活，或通过 `python` 选项指定解释器路径。

在线查询使用已登录的 GitHub CLI，每批只需核验一次签名目录、撤回公告与隔离列表。

```sh
python -m pip install lyrito-registry
# 仅 Node.js 后端需要
npm install @lyrito/registry

lyrito-lookup --search github --format agent_plugin_v1 --state ../lyrito-state.json
```

```python
from pathlib import Path
from registry.sdk import search, lookup

state = Path("../lyrito-state.json")
rows = search("github", state=state)
if rows:
    print(rows[0]["security_tier"])
```

核验指定版本时，给 `lookup(items, state=state)` 传入对象列表，每项包含固定到提交的 `repo_url`、`version_digest` 与 `format_type`。结果顺序与请求一致。遇到 `None` 清除旧标记，遇到异常按核验失败处理。用 `lyrito-snapshot ../snapshot --signed-catalog` 下载快照，再给任一函数传入 `snapshot=Path("../snapshot")` 即可离线核验。

请在快照外的私有可写目录持久保存检查点。SDK 仅返回元数据。如有 `script_review`，展示脚本权限与风险。不能仅凭未签名的预览或审查等级批准安装，仍需核对实际文件并限制运行权限。[更多接入示例](https://github.com/SerialNumber9/Lyrito-Registry/tree/main/Integrations)

审计结论仅适用于收录时核验的文件。上游新版本需重新审查，远程 MCP 服务的运行行为也可能变化。

## 核心特性

- **单核心双壳架构 + Portable 优先存储**
  - **`lyrito-ui.exe`**（Tauri v2 桌面端）：浏览每日精选、切换 Profile、审核 `needs_reverify` Diff 弹窗、一键安装/启停/卸载；内置柔和浅/深色主题与**原生多语言（跟随系统 / 简体中文 / English）**，在 `⚙ 设置` 中实时切换。
  - **`lyrito.exe`**（无头 Agent CLI）：面向自动化调用，默认输出 `--json`，严格执行退出码与安全闸门，**不提供 `--force` 绕过安全拦截**。
  - 两者共享 Rust 核心 `lyrito_lib` 与 `StorageRoot` 解析器（`--data-dir` > `LYRITO_DATA_DIR` > `<exe_dir>/data/` 便携模式 > `%LOCALAPPDATA%\Lyrito\`），共用 `registry/index.sqlite`、`config/settings.json`、`profiles/<name>/skill-lock.json`、跨进程 `locks/` 和持久化熔断状态 `logs/circuit-breaker.json`。
- **静态安全扫描与防 Rug Pull 熔断**
  - `OnceLock` 预编译正则引擎，覆盖危险 Shell（含 Windows PowerShell `iex`/`irm`）、外发隧道域名、密钥文件读取和 Prompt Injection 模式，输出 `PASS` / `WARN` / `BLOCK`。
  - 桌面端和 CLI 仅安装审核状态为 `PASS` 且无需复核的版本。写入前逐个检查包内文件、验证路径并重新计算 SHA-256。安装命令建议指定 `--digest` 锁定已查看的版本。
  - `PASS` 仅代表未命中当前静态规则。摘要用于比对内容，无法验证发布者身份，也不覆盖运行时下载的依赖。榜单排名和安装量不作为安全凭证。
  - 规则更新不会自动清理已安装的工具。遇到可疑版本时，先停用相关工具，保留来源、版本摘要及安装时间，检查关联脚本和 Agent 配置，再决定是否移除。
  - 检测 `package.json` 中的 `preinstall`/`install`/`postinstall`/`allowBuilds` 与 `pnpm.onlyBuiltDependencies`，**永不自动执行构建脚本**并显式预警。
  - 远端同步绝不自动覆盖本地 `pinned_digest`；风险升级自动置 `needs_reverify = true` 并暂停启用。
- **GitHub 静态分片 + 本地 6h TTL / ETag 同步**
  - 首页固定只拉 `today.json`，索引按分类合并并带内容哈希（`immutable` 长缓存），不让客户端直打 GitHub Search API。
  - 支持 6 小时本地 TTL 短路、`If-None-Match` / `304`、同源分片校验、SHA-256 校验、逐条容错解析、孤儿分片清理和离线只读回退。
- **更可靠的评价与推荐**
  - 使用 GitHub 账号登录后即可评分。同一账号对同一版本只计最后一次有效评分。
  - 每个版本独立统计评分，避免旧版本的好评掩盖新版本的问题。
  - 注册不足 30 天的 GitHub 账号，评分权重为正常值的 25%，减少批量注册刷评的影响。
  - 详情页根据加权后的评分人数展示评分置信度，帮助你判断评分的参考价值。
  - 首页每天轮换推荐，让更多优质冷门工具获得曝光。

在客户端内评论、评分和提交扩展需要登录。在设置中通过 GitHub 设备码登录后，可在详情页给当前版本打分并附短评。评价公开发布到 [GitHub Discussions](https://github.com/SerialNumber9/Lyrito-Registry/discussions/1)，汇总文件保留 Git 历史。每人每版只计最后一次有效评分。登录令牌仅保存在内存中。GitHub App 请求讨论和加星读写权限，只有主动点击 Star 才会给 Lyrito 加星。

## 架构一览

```text
Agent 逐包审核 → 已批准版本（packages.json）
  └─ 每日构建 → candidates/（未发布）
       └─ 隔离签名 → sources.json + upstream.json + cards.json
            └─ GitHub → Lyrito 桌面端 / CLI / 第三方应用

本机共享 StorageRoot (--data-dir > LYRITO_DATA_DIR > <exe_dir>/data/ > 系统目录)
  ├─ core.meta.json · config/settings.json · profiles/<name>/skill-lock.json
  ├─ registry/{shards/, index.sqlite, installed/} · cache/http/ · locks/ · logs/
  ├─ lyrito_lib  (Rust Core: storage · agents · sync · scanner · feedback · rotator · db)
  ├─ lyrito-ui.exe    (Tauri v2 桌面端, web/index.html, 原生多语言)
  └─ lyrito.exe    (无头 CLI, 供人或 Agent 调用)
```

## 支持格式与本地 Agent

| `format_type` | 清单文件 | 安装/卸载行为 |
| --- | --- | --- |
| `skill_md` | `SKILL.md` | 写入目标 Agent 的 `skills/<slug>/` |
| `mcp_json` | `mcp.json` | 将服务写入 Agent 的用户级配置 |
| `agent_plugin_v1` | `plugin.json` | 注册本地插件市场，或写入 Agent 原生插件目录 |
| `dsh_bundle` | `package.json` + `cordis.patch.yml` | 写入 `$DSH_HOME/plugins/<slug>/` 并注册到 `$DSH_HOME/profiles/<profile>/package.json`（卸载自动摘除并备份 `.bak`） |

### 各 Agent 的原生支持情况

桌面端和 Rust CLI 可检测以下 Agent，全部支持 Skill 安装。下表列出 MCP 默认配置路径和已审查插件的安装方式。「—」表示 Lyrito 暂未适配该格式。

| Agent | MCP 配置文件 | 原生插件安装方式 |
| --- | --- | --- |
| Claude Code | `~/.claude.json` | 通过 `claude` 注册本地市场并安装 |
| Cursor | `~/.cursor/mcp.json` | `~/.cursor/plugins/local/<slug>/` |
| OpenAI Codex CLI | `~/.codex/config.toml` | 通过 `codex` 注册本地市场并安装 |
| Gemini CLI | `~/.gemini/settings.json` | `~/.gemini/extensions/<slug>/` |
| GitHub Copilot | `~/.copilot/mcp-config.json` | — |
| Windsurf | `~/.codeium/windsurf/mcp_config.json` | — |
| Antigravity | `~/.gemini/config/mcp_config.json` | — |
| Qoder CN | `~/.qoder-cn/settings.json` | — |
| Kiro | `~/.kiro/settings/mcp.json` | — |
| Oh My Pi | `~/.omp/agent/mcp.json` | — |
| DeepSeek Harness (DSH) | 所选配置档的 `cordis.patch.yml` | DSH 专用包 |
| Grok Build | — | — |
| Devin Desktop | — | — |
| OpenCode | — | `~/.config/opencode/plugins/<slug>/index.js` |
| Hermes | — | — |

**在 OpenCode 中使用 GitHub 插件**　打开 Lyrito 工具广场，选择 OpenCode 和用户范围，找到 GitHub **Plugin**，点击安装并确认远程连接。重启 OpenCode 后按提示授权。已在 OpenCode 2.6.7 验证插件加载。Lyrito 不改写 `opencode.json`，同名服务沿用已有配置。卸载后重启生效。

目前支持通过 Streamable HTTP 提供 MCP 服务的已审核 Plugin，暂不支持独立 MCP 配置、本地命令或任意 npm 插件。自定义配置目录优先使用 `OPENCODE_CONFIG_DIR`，其次为 `$XDG_CONFIG_HOME/opencode`。

**在 DeepSeek Harness 中管理 MCP**　先启动一次目标配置档。桌面端选择 DeepSeek Harness，安装已审核的 MCP 时选择配置档。Rust CLI 可用 `lyrito install <slug> --agent deepseek_harness --dsh-profile web`，卸载用 `lyrito uninstall <slug> --agent deepseek_harness --dsh-profile web`。重启 DSH 后生效。

Lyrito 使用 `@deepseek-ai/dsh-mcp-client`，在 `$DSH_HOME/profiles/<profile>/cordis.patch.yml` 中添加配置并备份原文件。检测到同名服务或托管条目被手改时会停止。已用 DSH 0.2.1-rc.2 的配置加载器验证 Streamable HTTP 和 stdio 的添加与移除，未连接真实服务。安装仍受目录审查和本机策略限制。

**安装前比较**　桌面端显示收录版本的提交日期、本地静态扫描时间和清单基础字段检查结果。点击「用 GitHub CLI 核对上游」可通过已登录的 gh 比较扩展目录与默认分支，并查看仓库最近提交日期。收录版本超过 180 天不代表项目停止维护，字段通过也不保证运行兼容。

在「本地扩展」勾选「仅看同名副本」，可对照路径、链接目标及 Skill 和插件的清单差异。缓存和指向同一文件的链接不重复计数。MCP 只比较名称和位置。Lyrito 不推断加载顺序，也不会自动删除副本。

MCP 和 `agent_plugin_v1` 仅支持用户级安装。使用 Codex 或 Claude Code 注册插件前，请确保能在终端运行对应的 CLI。两者均已在隔离目录实测插件安装、注册和卸载。Cursor 和 Gemini CLI 已测试生成的插件文件，仍待验证客户端实际加载效果。

### 仅在 Paseo 中使用 Skill

在运行 Paseo 的主机上安装 OpenCode。在 Lyrito 中选择 **Paseo · OpenCode (Lyrito)**，安装 Skill 后运行 `paseo reload`，再在 Paseo 里选择 **OpenCode (Lyrito)** 新建会话。卸载后也请重新加载。若使用自定义主目录，请让 Lyrito 的 `PASEO_HOME` 指向同一绝对路径，默认是 `~/.paseo`。

Lyrito 将每份 Skill 放在 `$PASEO_HOME/lyrito/skills/<slug>/`，只在 `config.json` 的独立提供方 `lyrito-opencode` 中指定这些路径。卸载最后一份时会移除此提供方。普通 OpenCode 和其他 Agent 不会因此自动发现这些 Skill。已由 Paseo 同步到全局的副本仍需在原安装入口单独处理。此功能仅隔离自动发现范围，不限制文件访问。暂不支持外部 OpenCode 服务或已有自定义 `OPENCODE_CONFIG_CONTENT` 的基础提供方。

想手动试用 Paseo 内置的 `paseo-help`，请先取消它的全局安装，把 [Skill 文件夹](https://github.com/getpaseo/paseo/tree/main/skills/paseo-help) 放在共享发现路径之外。将下面的条目合并到 Paseo 的 `config.json` 的 `agents.providers` 中，把示例路径改成包含 `SKILL.md` 的目录绝对路径。运行 `paseo reload` 后选择 **Private OpenCode**。此手动入口与 Lyrito 管理的入口相互独立。

```json
{
  "paseo-private": {
    "extends": "opencode",
    "label": "Private OpenCode",
    "env": {
      "OPENCODE_CONFIG_CONTENT": "{\"skills\":{\"paths\":[\"/home/me/.paseo/skills/paseo-help\"]}}"
    }
  }
}
```

## 安全检查

### 扩展更新后，原来的审核结果还有效吗？

**审核结论只对已检查的版本有效。** 例如，一个已通过审核的 Skill 新增了脚本，新提交就要[重新审核](docs/source-review.md)。官方仓库也一样。

1. **逐包审核。** Agent 在没有签名密钥的环境中核对来源、许可、权限和完整变更，不运行上游脚本。`packages.json` 记录提交、包路径以及正文和每个附件的 SHA-256 摘要。
2. **隔离签名。** 常规更新由 Agent 在独立环境中签名并发布。如果用户举报扩展涉嫌恶意行为，发布流程会暂停，等待人工裁定。
3. **上架后复查。** Registry 每小时扫描全部条目，并随机抽取一个固定版本与上游比对。抓取失败记为未完成。已停用的版本不会自动恢复，修复版须以新摘要重新审核、签名。

### skills.sh 热榜投毒事件之后，装 Skill 前该看什么？

[JFrog 对 LeaderboardCoup 的调查](https://research.jfrog.com/post/leaderboardcoup-skills-sh-campaign-windows-infostealer/)发现，攻击者伪造热度，把恶意 Skill 推上了 skills.sh 热榜。下载量再高，也不能告诉你安装包里带了哪些文件、说明里让 AI 执行什么命令。

**同名 Skill 可能来自不同仓库。安装前，先核对仓库和版本，再看随包文件和权限。** 即使来自官方仓库，Lyrito 也会按相同规则检查内容。

### Skill、Plugin 和 MCP 分别查什么？

| 类型 | 审核重点 | 使用前看什么 |
| --- | --- | --- |
| Skill | 对照 `SKILL.md`、附件和脚本行为，检查是否诱导读取凭据、外发数据或绕过安全检查。 | 脚本能读哪些文件？数据会发到哪里？ |
| Plugin | 核对插件清单、启动钩子和所需权限。随附脚本和 MCP 连接分别按对应规则检查。 | 插件启动时会自动执行什么？ |
| MCP | 远程 HTTPS 服务检查地址、请求头和工具权限。本地 stdio 服务检查启动命令、参数和依赖版本。 | 「配置已检查」只覆盖连接配置，远端服务的行为仍可能变化。 |

**带脚本的 Skill 可以通过[逐版本审核](docs/source-review.md#skill-脚本审核)。** 卡片会提示「含脚本，谨慎使用」，列出脚本及用途。仅在本地处理你选定文件的脚本，经审核可标为「已审核 · 低风险」。涉及联网外发或访问私有数据时，必须在 `SKILL.md` 正文明示，并核对必要性、数据范围、去向和用户授权方式，通过后标为「已审核 · 敏感权限」。未披露的敏感访问不予通过，压缩包附件仍不支持。

收录和通过 Lyrito 安装时都会核对来源、提交、整包摘要和脚本清单。直接执行上游命令可能下载其他版本。审核不会授予运行权限，也无法保证运行时安全。详见 [Skills 分发风险与防护边界](docs/skills-sh-audit.md) 和 [MCP 安全说明](docs/mcp-security.md)。

### 远程 MCP 服务归属

**安装前，先看哪个地址会收到你的请求。** 从 [v0.1.17](https://github.com/SerialNumber9/Lyrito/releases/tag/v0.1.17) 起，工具广场卡片会显示 [MCPOrigin](https://mcporigin.dev/) 提供的服务归属摘要。打开扩展详情或安装确认窗口，可以核对完整 URL 和可用的观测日期。即使域名相同，路径不同也不会沿用原地址的归属标签。

- **第一方服务**表示 MCPOrigin 找到了该地址与对应组织之间的关联证据。**MCPOrigin 暂无记录**表示没有查到该地址，不能据此判断风险。
- **配置审查**由 Lyrito 按版本独立完成。桌面端按包摘要、服务名和完整 URL 匹配[公开归属数据](https://serialnumber9.github.io/Lyrito-Registry/mcp-origin.json)。这份数据未签名，仅供参考，不影响安装权限，也无法保证远程服务的运行行为。

桌面端下载公开数据后在本地匹配，不向 MCPOrigin 发送你的自定义地址、请求头或凭据。

### 来源核验

- **来源已核对** 表示采集时核对了 GitHub 仓库和所有者的数字 ID。目录记录具体提交、目录路径和文件指纹。仓库转移或同名重建会暂停本次发布，等待复核。
- **官方仓库** 还需 Lyrito 人工确认组织归属，并在 Registry 中逐仓库批准。目前包括 [GitHub MCP Server](https://github.com/github/github-mcp-server)、[Anthropic Skills](https://github.com/anthropics/skills) 和 [Microsoft Skills](https://github.com/microsoft/skills)。
- **来源未核实** 表示核验信息缺失或不匹配。来源标记依赖 Lyrito 目录，不能证明个人作者身份或保证运行安全。发布者签名、版本撤回和安全扫描独立生效。

### 如何看懂审计分级？

[审计索引](docs/audits/SUMMARY_INDEX.md) 按扩展类型和风险记录仓库，也包含待复核和已拦截的条目。`official-vendor` 只表示官方来源已核实，不影响[安全分级](docs/audit-taxonomy.md)。

| 类型 | 0 级 | 1 级 | 2 级 | 3 级 | 4 级 |
| --- | --- | --- | --- | --- | --- |
| Skill | S0 · 纯文档，无告警 | S1 · 低风险脚本已审 | S2 · 敏感权限脚本已审 | S3 · 待复核 | S4 · 拦截 |
| Plugin | P0 · 仅清单和文档 | P1 · 运行时低风险 | P2 · 运行时涉及敏感权限 | P3 · 待复核 | P4 · 拦截 |
| MCP | M0 · 远程 HTTPS，无告警 | M1 · 本地 stdio 已锁版本 | M2 · 本地 stdio 未锁版本 | M3 · 待复核 | M4 · 拦截 |

**能否安装取决于具体版本。** 通过 Lyrito 安装需满足 `PASS`、无需复核且未被撤回。桌面端和 CLI 会在写入前校验路径并重新计算文件摘要。CLI 可用 `--digest` 锁定你核对过的版本。静态扫描无法覆盖运行时另行下载的依赖。

- **开源许可策略**：收录与审计全面兼容主流 OSI 开源协议（MIT、Apache-2.0、AGPL/GPL/LGPL、BSD、MPL-2.0、ISC、CC0），仅以安全性与内容合规作为准入标准。

### 问题反馈与漏洞报告

- **Skill、Plugin、MCP 和目录**（使用异常、信息纠错、收录建议）请到 [Lyrito-Registry 反馈](https://github.com/SerialNumber9/Lyrito-Registry/issues/new/choose)。怀疑存在漏洞时，请[私密报告](https://github.com/SerialNumber9/Lyrito-Registry/security/advisories/new)。[查看插件漏洞通告](https://github.com/SerialNumber9/Lyrito-Registry/security/advisories) · [撤回名单](https://serialnumber9.github.io/Lyrito-Registry/)
- **应用本身**（桌面端、CLI）请到 [Lyrito 反馈](https://github.com/SerialNumber9/Lyrito/issues/new/choose)或[私密报告应用漏洞](https://github.com/SerialNumber9/Lyrito/security/advisories/new)。

点击工具卡片即可查看来源、版本指纹和反馈入口。公开反馈请勿附带个人文件、密钥或漏洞细节。

桌面端启动时和运行期间每 6 小时自动检查一次撤回名单。Lyrito 用内置公钥验证公告签名，并拒绝比本机已验证期号更早的公告。更新失败时会保留本机已有的名单。你也可以在「设置 → 安全检查」中手动更新并查看期号。

收到撤回通知后，Lyrito 会拦截对应版本的新安装，并提醒已安装该版本的用户。已经运行的工具不会自动停止。更新名单时无需上传本机工具清单。

在桌面端打开「设置 → 安全检查 → 检查本机工具」。检查只读取本地文件。看到「建议停用」时，请先在对应的 Agent 中停用该工具，再核实来源。MCP 只检查连接配置，无法判断远端服务实际做了什么。权限提示根据文件内容推断，不限制程序实际行为。

## 从源码构建

### 1. 启动桌面应用

以下命令适用于 Windows PowerShell。请先安装 Git、Python 3.10+、Node.js 22 或更高版本、Rust 稳定版，以及 [Tauri 2 所需的 Windows 构建工具和 WebView2](https://v2.tauri.app/start/prerequisites/)。

```powershell
git clone https://github.com/SerialNumber9/Lyrito.git
Set-Location Lyrito
npm install
npm run tauri:dev
```

首次启动后，在设置中查看已检测到的 Agent，再到本地管理页面查看已有的技能、插件和 MCP 服务。展开扩展卡片的 CLI 可查看对应安装命令。

在项目根目录运行 `npm run tauri:build`，即可生成 Windows 单文件版 `dist/Lyrito.exe`。

### 2. 测试并构建 CLI

```powershell
Set-Location (git rev-parse --show-toplevel)
python -m pip install cryptography
python -m registry.catalog
cargo test --manifest-path src-tauri/Cargo.toml
cargo build --release --manifest-path src-tauri/Cargo.toml --bin lyrito
$env:Path = "$(Resolve-Path .\src-tauri\target\release);$env:Path"
lyrito agents --only-detected --json
```

每次打包都会从独立仓库下载最新离线目录。下载失败时停止打包，避免沿用旧缓存。

### 3. 工具目录自动更新

[Lyrito-Registry](https://github.com/SerialNumber9/Lyrito-Registry) 每天 22:00 UTC 根据已批准的版本生成候选目录。定时任务没有发布权限。签名时，发布端将正式目录的摘要写入 `sources.json`，签名后将它与 `upstream.json`、`cards.json` 一起提交，再按本次提交的 SHA 下载三个文件并复验。

客户端用内置公钥验证 `sources.json` 的 Ed25519 签名，检查有效期、仓库与所有者 ID 及目录摘要，并拒绝版本回退。桌面端启动时在后台检查更新，成功后 6 小时内不重复请求，离线时沿用本地目录。

```powershell
python -m pip install cryptography
python -m registry.catalog  # Lyrito-Registry → data/signed-catalog.json
```

### 4. Python 参考 MVP（Python 3.10+，发布者验签需安装 cryptography）

```powershell
Set-Location (git rev-parse --show-toplevel)
python -m registry.cli init
python -m registry.cli ingest
python -m registry.cli rotate
python -m registry.cli serve          # 默认 127.0.0.1:8080
```

### 日常版测试与打包

运行以下命令需要 Node.js、Python 和 Chrome。没有安装 Playwright 时，Python 测试会跳过浏览器用例。布局检查会遍历全部模板，覆盖中英文、浅色和深色。加上 `--touch` 可测试触屏操作，`--manual` 会模拟浏览器拒绝写入剪贴板。

```powershell
python -m pip install playwright
python -X utf8 -m unittest discover -s tests -v
npm ci
node --test tests/desktop.test.mjs tests/storefront.test.mjs
python -X utf8 tests/check_layout.py --engine chrome --large
python -X utf8 marketing/preview.py
```

工具广场离线预览页输出到 `marketing/成品/Lyrito.html`。安装工具需使用桌面版。

## `lyrito` CLI 与退出码

```powershell
lyrito storage --json                          # 查看当前 StorageRoot 模式与路径
lyrito breaker status --json                   # 查看上游熔断器状态（或 breaker reset）
lyrito agents --only-detected --json
lyrito config set --manifest-url <MANIFEST_URL> --default-profile work --language zh-CN --json
lyrito search "sqlite" --security PASS --json
lyrito install sqlite-explain-skill --profile work --agent claude_code --dry-run --json
lyrito install sqlite-explain-skill --profile work --agent claude_code --json --non-interactive
lyrito sync --profile work --json              # 6h TTL + ETag 增量同步（--force-refresh 仅跳过 TTL）
lyrito scan-local --profile work --json        # 盘点本机 skills/ 与 DSH plugins/
lyrito enable sqlite-explain-skill --off --json
lyrito upgrade sqlite-explain-skill --accept-diff --json
lyrito uninstall sqlite-explain-skill --profile work --agent claude_code --json
lyrito cache status --json
lyrito cache prune --json
lyrito report --digest <VERSION_DIGEST> --runtime claude_code --outcome pass --json
```

卸载前请确认当前空间和安装记录一致。`uninstall` 只处理由 Lyrito 安装的包。旧记录缺少目标时需要明确指定 `--agent` 和实际安装范围（`--scope user` 或 `--scope project`）。项目级安装请在原项目目录运行。卸载会保留已合并到其他配置中的 MCP 服务条目。

稳定退出码：
- `0`：成功（含命中本地缓存的增量同步）
- `2`：参数或 Profile 校验错误（不计入熔断）
- `10`：命中 `BLOCK` 安全熔断或 分片 SHA-256 校验失败（**硬拦截**）
- `11`：命中 `WARN` 或 `needs_reverify`（暂停安装，需重新审核通过）
- `20`：锁冲突或存储目录不可写（提示占用方 PID/锁名，不计入网络熔断）
- `30`：上游限流/超时，熔断器已打开（`OPEN`），冷却窗口结束前快速失败

更多 Agent 调用规范见 [skills/lyrito/SKILL.md](skills/lyrito/SKILL.md)。

## 项目结构

```text
Lyrito/
├── schema.sql                            # PostgreSQL / SQLite 通用表结构
├── scripts/
│   ├── ingest.mjs                        # Node 22+ 采集与分片生成器
│   └── gen-icons.mjs                     # 从 web/icon.svg 生成 PNG 和 ICO
├── src-tauri/                            # Rust 核心 (lyrito_lib) + lyrito-ui + lyrito
├── web/index.html                        # 桌面端与回退 Web UI
├── web/daybook.js                        # 日常场景、模板、搜索与推荐
├── web/storefront.js                     # 工具广场排序与筛选
├── marketing/preview.py                  # 生成工具广场离线预览页
├── skills/lyrito/SKILL.md              # 供 Agent 调用 lyrito 的技能说明
├── registry/                             # Python 3.10+ 零依赖参考 MVP
└── tests/                                # 单元测试与浏览器回归测试
```

## 相关文档

- [skills/lyrito/SKILL.md](skills/lyrito/SKILL.md) — Agent 安全调用 `lyrito` 指南

## 安全策略配置

安全设置保存在数据目录的 `config/security.json`。要让桌面端与 Python 服务共享策略，请将两者的 `LYRITO_DATA_DIR` 设为同一目录。Python 验签需要安装 `cryptography`，缺少时无法安装要求验签的包。

- `publishers` 将完整仓库 URL 映射到独立核实过的 Ed25519 公钥。已配置仓库必须通过验签。`require_signed` 默认为 false，开启后仅接受已验证来源。
- `signatures` 以版本摘要为键。签名原文为 UTF-8 编码的 `lyrito-v1\n{repo_url}\n{slug}\n{format_type}\n{version_digest}`，其中 `\n` 为换行，末尾无换行。公钥和签名分别使用 32、64 字节的十六进制表示。
- `revoked` 是已撤回版本的 SHA-256 摘要数组，使用 64 位小写十六进制，不带前缀。撤回会累积，不能通过设置页删去旧记录。
- 桌面端只从 Lyrito-Registry 获取公告，公告地址和验签公钥内置于客户端。公告包含字符串 `payload` 和 `signature`。前者是含正整数 `version`、数组 `revoked` 和可选 `signatures` 的 JSON，后者是对 `lyrito-feed-v1\n` 后接原始 payload 字符串的 UTF-8 字节签名。参见[公告仓库](https://github.com/SerialNumber9/Lyrito-Registry)。

## 许可证

Lyrito 采用 [GNU Affero 通用公共许可证第 3 版](LICENSE)（`AGPL-3.0-only`）。第三方依赖和工具广场收录的工具遵循各自的许可证。
