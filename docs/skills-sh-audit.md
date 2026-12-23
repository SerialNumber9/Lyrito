# Skills 分发风险与防护边界

## 为什么三枚徽章仍会漏报

[skills.sh API 文档](https://www.skills.sh/docs/api)说明，首次安装后才会触发异步审计，结果可能延迟数分钟。缺少结果时，不能据此判定安全。

[JFrog 的 LeaderboardCoup 调查](https://research.jfrog.com/post/leaderboardcoup-skills-sh-campaign-windows-infostealer/)记录了三种独立风险。

- 覆盖缺口。研究人员抽查的六个 surge.sh 来源条目都没有审计记录。该抽样不足以证明所有同类条目均未扫描。
- 拦截缺口。已有服务标为恶意的条目仍能出现在榜单。排名、安装次数和安全结论应分开处理。
- 共同漏报。调查中的 azure-upgrade 样本获得 Gen Agent Trust Hub、Socket 和 Snyk 三个安全结果。文档引导执行、入口脚本、辅助文件和压缩内容分散了风险信号。公开证据无法还原各服务内部的具体漏报原因。

## Lyrito 的处理

采集和安装两端都核对 Skill 的文件清单。普通文档、LICENSE 和 agents/openai.yaml 可按原规则检查。带脚本的版本还须通过[Agent 审核](source-review.md#skill-脚本审核)，敏感权限必须明确说明用途。推荐卡片始终提示含脚本。未审核、内容变化或含压缩包等不支持附件的版本整包拒绝，保留上游文件的完整性。

静态规则拦截部分动态执行、解压解码调用、强制初始化命令与隐藏控制字符。目录标记通过、仓库身份认证和内容摘要一致均不能豁免检查。更新时先部署主仓库的共享扫描器，再更新 Registry，重新生成目录并发布新版客户端。

这些检查无法覆盖所有自然语言诱导、运行时下载或远程服务行为。附件限制仅适用于 Skill。发现漏报时应撤回受影响版本，并提醒已安装用户停用和复查。
