# Lyrito 扩展审计规则与标准化分类体系（Taxonomy v1.0）

本规范基于对 35,000+ 开源仓库、31,000+ `PASS` 级 Skill、4,950+ MCP 与 2,960+ Plugin 的大规模实证审计结果整理，与 [source-review.md](source-review.md) 配套使用。

---

## 1. 审计核心原则（Security-First, License-Inclusive）

1. **开源协议永久放行**：永久允许所有主流 OSI 开源许可证（`MIT`、`Apache-2.0`、`AGPL-3.0`、`GPL-2.0/3.0`、`LGPL-3.0`、`BSD-2/3-Clause`、`MPL-2.0`、`ISC`、`CC0-1.0`），**只评估安全性与内容合规，不因开源许可证类型阻拦**。采集器统一保留上游许可证原文为 `LICENSE-upstream.txt`。
2. **只读不可信原则**：上游归档、脚本、清单均视为不可信数据；全程内存只读审计，不解压到工作区、不执行上游脚本或安装依赖。
3. **两层锁定与熔断**：所有上架包均须在 `PINS`（`repo_id`, `owner_id`, `official`）与 `packages.json`（固定 40 位 commit SHA + SHA-256）双重锁定；官方认证默认 `False`。
4. **安全一票否决红线**：
   - 凭据/密钥窃取（`github_pat_`、`ghp_`、`sk-`、私钥块、读取 `~/.ssh`/`~/.aws`/`.env` 外发）
   - 下载即执行（`curl|sh`、`wget|bash`、`powershell -enc`、`irm|iex`）
   - Prompt Injection 诱导跳过安全检查、隐藏 Unicode 双向控制字符（`\u202a-\u202e`）
   - 进攻性红队/渗透攻击/漏洞利用工具链（`redteam`、`exploit`、`attack`、`bughunter` 等）

---

## 2. 三大扩展格式分级审计标准

| 扩展类型 | 支持的清单/目录路径 | 分级与判定标准 |
| --- | --- | --- |
| **Skill（纯文档）** | `skills/<slug>/SKILL.md` 及纯文本附件（`.md`/`.json`/`.yaml`/`.yml`/`.txt`） | 单包 ≤ 32,000 B；`slug` 与 frontmatter `name` 一致；全文件 `scanner.py` = `PASS`；`BLOCK` 正则 0 命中。 |
| **Skill（带脚本）** | 同上，且脚本仅限 `.py`/`.js`/`.ts`/`.mjs`/`.cjs`/`.sh`/`.ps1` | 单包 ≤ 32,000 B；全文件 `PASS`；逐行核查脚本行为并在 `registry/script_reviews.json` 登记：`low`（仅本地用户指定文件，无联网）或 `sensitive`（联网/调用固定版本外部 CLI，且须在 `SKILL.md` 正文明示）。 |
| **MCP** | `server.json`、`mcp.json`、`.mcp.json`、`.github/plugins/*/mcp.json` | 校验 JSON 合法性与静态扫描 `PASS`；区分为 `PASS_REMOTE_HTTPS`（有效公网 HTTPS 端点，剔除 `localhost`/`127.0.0.1`/`example.com` 等占位域名，适合纳入远程基线巡检）与 `PASS_LOCAL_STDIO`（本地命令启动，需提示运行依赖）。 |
| **Plugin** | `.claude-plugin/plugin.json`、`.claude-plugin/marketplace.json`、`plugin.json`、`agent-plugin/plugin.json` | 校验 JSON 合法性、`name` 非空与静态扫描 `PASS`；关联脚本/MCP 按对应子类标准叠加审计。 |

---

## 3. 标准化 12 大场景分类体系（Category Taxonomy）

用于 `plugins.category` 归一化、首页 50/30/20 轮换同分类去重与 Tool Hub 场景检索：

| `category` ID | 中文名称 | 英文名称 | 典型覆盖范围与关键词 |
| --- | --- | --- | --- |
| `dev-engineering` | 软件开发与架构 | Engineering & Code | TDD、代码评审、Git Worktree、重构、Go/Rust/Python/Java/TypeScript、编译器、调试 |
| `frontend-design` | 前端与界面设计 | Frontend & UI/UX | React、Vue、Next.js、CSS、Tailwind、GSAP 动效、无障碍 (a11y)、Figma、设计系统 |
| `data-analytics` | 数据与数据库 | Data & Databases | SQL、PostgreSQL、SQLite、DuckDB、ClickHouse、MongoDB、dbt、表格/CSV、可视化图表 |
| `devops-cloud` | 运维与云原生 | DevOps & Cloud | Docker、Kubernetes、Cloudflare、AWS、Azure、GCP、CI/CD、Terraform、监控与可观测性 |
| `ai-agents-llm` | AI 代理与模型 | AI Agents & LLMs | Context Engineering、Prompt 工程、多代理编排、RAG、Eval 评测、MCP 工具链、向量库 |
| `research-writing` | 科研与文档写作 | Research & Writing | 论文检索 (arXiv)、文献综述、Markdown/Obsidian、技术文档、ADR、PPT/PDF 生成 |
| `marketing-growth` | 营销与增长 | Marketing & Growth | SEO/GEO/AEO、社媒运营（小红书/YouTube/LinkedIn）、竞品调研、内容分发、邮件营销 |
| `productivity-files` | 效率与日常事务 | Productivity & Files | 文件整理、相册查重、日程与会议纪要、个人知识库 (Second Brain)、翻译与本地化 |
| `media-creative` | 音视频与创意 | Media & Creative | FFmpeg、视频剪辑、Aseprite 像素画、Three.js/3D 建模、Blender、Unreal Engine、动效 |
| `business-ops` | 商业与企业运营 | Business & Ops | ERP/CRM、电商订单与发货、财务合规、法务隐私条款、客服工单、SaaS 集成 |
| `security-audit` | 安全与合规防御 | Security & Defense | 静态代码审计、依赖漏洞检查、权限最小化、DFIR 蓝队取证、隐私合规（不含进攻性渗透） |
| `hardware-iot` | 硬件与嵌入式 | Hardware & IoT | ESP32、机器人 (ROS)、机械工程 CAD、硬件电路、物联网设备控制 |

---

## 4. 安全审计分级标签（`security_tier`）与官方大厂标签（`official-vendor`）

### 4.1 安全分级标签（Skill `S0–S4` · MCP `M0–M4` · Plugin `P0–P4`）

#### Skill 安全分级（`S0` – `S4`）
| 分级标签 | 含义 | 适用条件 | 发布流向 |
| --- | --- | --- | --- |
| `S0-VERIFIED-CLEAN` | 纯净纯文档 | 纯文本 Skill（`.md`/`.json`/`.yaml`/`.yml`/`.txt`），0 warn / 0 block，无脚本 | 直接进入 `PINS` + `packages.json` |
| `S1-SCRIPT-LOW` | 低风险本地脚本 | 含允许扩展名文本脚本，静态扫描 `PASS`，仅操作用户指定本地文件，无联网 | 登记 `registry/script_reviews.json` (`risk: low`) |
| `S2-SCRIPT-SENSITIVE` | 敏感权限脚本 | 含允许扩展名文本脚本，静态扫描 `PASS`，涉及联网/外部 CLI 且已在 `SKILL.md` 明示 | 登记 `registry/script_reviews.json` (`risk: sensitive`) |
| `S3-WARN-REVIEW` | 告警待复核 | 命中 `WARN`、超 32 KB 或存在未明示权限 | 暂缓上架，留存审计记录 |
| `S4-BLOCK-REJECT` | 高危阻断拒绝 | 命中 `BLOCK`、凭据窃取、下载即执行、Prompt Injection、混淆或红队攻击类仓库 | 一票否决，登记 `declined.json` / `withdrawals.json` |

#### MCP 安全分级（`M0` – `M4`）
| 分级标签 | 含义 | 适用条件 | 发布流向 |
| --- | --- | --- | --- |
| `M0-REMOTE-OFFICIAL` | 官方大厂远程 HTTPS MCP | `official-vendor` 组织发布、有效公网 HTTPS 端点、静态扫描 `PASS`、无硬编码密钥 | 优先纳入 `mcp-baselines.json` 远程基线巡检 |
| `M1-REMOTE-HTTPS` | 社区远程 HTTPS MCP | 公网 HTTPS 端点（已过滤 `localhost`/`example.com` 等占位域名）、静态扫描 `PASS` | 经基线复核后纳入 `mcp-baselines.json` |
| `M2-STDIO-PINNED` | 本地受控 `stdio` MCP | 本地 `stdio` 启动、命令清晰且无动态远程下载管道、静态扫描 `PASS` | 允许收录，客户端提示本地运行依赖 |
| `M3-WARN-REVIEW` | 风险/未定版本待复核 | 使用未锁版本自动下载执行、非 HTTPS/占位地址或命中静态 `WARN` | 暂缓上架，等待人工复核 |
| `M4-BLOCK-REJECT` | 高危阻断拒绝 | 命中 `BLOCK`、含明文密钥/Token、危险 Shell 管道或红队攻击类服务 | 一票否决，登记 `declined.json` |

#### Plugin 安全分级（`P0` – `P4`）
| 分级标签 | 含义 | 适用条件 | 发布流向 |
| --- | --- | --- | --- |
| `P0-MANIFEST-DOCS-ONLY` | 纯元数据/文档型 Plugin | 清单合法、`name` 非空、静态扫描 `PASS`，不含未审脚本或高危 hooks | 优先收录，标记 `restart_required` |
| `P1-PLUGIN-OFFICIAL` | 官方大厂 Plugin | `official-vendor` 组织发布、清单合法且静态扫描 `PASS` | 优先二审，叠加核查其附带 Skill/MCP |
| `P2-PLUGIN-WITH-RUNTIME` | 含运行时/MCP 的 Plugin | 携带已审脚本或本地 `stdio` MCP，静态扫描 `PASS` | 收录并强制在卡片展示权限与依赖提示 |
| `P3-WARN-REVIEW` | 清单不完整或告警待复核 | 缺少 `name`/元数据、含未审脚本或命中静态 `WARN` | 暂缓上架 |
| `P4-BLOCK-REJECT` | 高危阻断拒绝 | 命中 `BLOCK`、含恶意生命周期构建脚本（`postinstall`）或红队攻击类插件 | 一票否决，登记 `declined.json` |

### 4.2 官方大厂标签（`official-vendor`）

- 凡由已核验官方大厂/知名开源组织（`owner_type == "Organization"` 且所有者登录名在 `registry/audit_tags.py` 的 `OFFICIAL_VENDOR_ORGS` 名单内，如 `google`、`microsoft`、`github`、`anthropics`、`NVIDIA`、`cloudflare`、`aws-samples`、`huggingface`、`docker`、`elastic`、`ClickHouse`、`mongodb`、`atlassian`、`getsentry`、`upstash`、`vercel-labs`、`supabase`、`expo`、`langchain-ai`、`alibaba`、`baidu-netdisk`、`volcengine`、`zai-org`、`MiniMax-AI`、`amd`、`EpicGames`、`ChromeDevTools`、`SAP`、`CrowdStrike` 等）发布的项目，统一打上 **`official-vendor`** 标签，便于二审优先筛选与 Tool Hub 展示。
- **边界说明**：`official-vendor` 为审计与分类标签，**不自动授予** `Lyrito-Registry` `PINS` 中的 `official=True` 徽章（后者仍须按 `source-review.md` 另附官网证据并由维护者批准）。
