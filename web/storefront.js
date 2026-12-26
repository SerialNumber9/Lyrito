/* Pure storefront ranking shared by the web and desktop views. */
globalThis.Storefront = (() => {
  // Pinned display metadata. Never assign upstream credit to a different build.
  const upstream = [];
  const origin = item => {
    const pinned = upstream.find(t => t.repo_url === item.repo_url && t.version_digest === item.version_digest);
    if (pinned) return pinned;
    const match = /^https:\/\/github\.com\/([\w-]+)\/[\w.-]+\/tree\/[a-f0-9]{40}\/.+$/.exec(item.repo_url);
    return match ? {publisher:match[1]} : undefined;
  };

  // Only jointly reviewed repositories can receive the official label.
  function sourceLevel(item) {
    const p = item.provenance;
    const match = /^https:\/\/github\.com\/([\w-]+\/[\w.-]+)\/tree\/[a-f0-9]{40}\/[\w./-]+$/.exec(item.repo_url);
    const pin = match && p?.approved;
    if (!pin || !p || p.url !== item.repo_url || p.url.includes("..") ||
        p.repository_id !== pin[0] || p.owner_id !== pin[1] ||
        p.sha256 !== item.version_digest || !/^[a-f0-9]{64}$/.test(p.sha256)) return "unknown";
    return pin[2] && p.official === true ? "official" : "verified";
  }

  const topics = {
    photos: /照片|相册|图片|\b(photo[s]?|image[s]?|exif)\b/i,
    files: /文件夹|文件整理|\b(filesystem|folders?|downloads?)\b/i,
    meetings: /会议|时区|日程|\b(meetings?|calendar|transcript|timezone)\b/i,
    business: /订单|发货|快递|\b(orders?|shipping|inventory)\b/i,
    ship: /\b(git|github|commit|release|changelog|makefile|ci|devops|build|deploy)\b|发布|构建/i,
    analyze: /\b(data|sql|sqlite|postgres|database|analytics|csv|excel)\b|数据|表格/i,
    design: /\b(frontend|ui|ux|react|css|figma|design|tailwind)\b|设计|前端/i,
    automate: /\b(automation|automate|workflow|browser|playwright|scrape)\b|自动化|工作流/i,
    write: /\b(writing|docs|markdown|slides|ppt|pdf|research|paper)\b|文档|写作|论文/i,
    inspect: /\b(security|debug|lint|audit|test|review|regex)\b|安全|调试|测试/i
  };
  function matches(item, topic) {
    return topics[topic].test([item.category,item.name,item.description].join(" "));
  }
  function hash(key) {
    let h = 2166136261;
    for (const c of key) h = Math.imul(h ^ c.charCodeAt(0), 16777619);
    return (h >>> 0) / 4294967296;
  }
  function rank(items, {saved, formats, slots, seed, shuffle}) {
    const groups = new Map();
    const reasons = new Map();
    const current = new Map(items.map(i => [i.slug,i]));
    const eligible = i => recommendable(i) &&
      (!formats || formats.includes(i.format_type));

    for (const key of ["hidden_gem","trending","fresh_verified"]) {
      const group = [];
      for (const entry of slots?.[key] || []) {
        const i = current.get(entry.slug);
        if (!i || !eligible(i) || i.version_digest !== entry.version_digest || reasons.has(i.slug)) continue;
        reasons.set(i.slug,key);
        group.push(i);
      }
      groups.set(key,group);
    }
    return {...order(items.filter(eligible), {saved,seed,shuffle,reasons}),groups,reasons};
  }
  function order(items, {saved,seed,shuffle,reasons = new Map()}) {
    const interests = new Set(items.filter(i => saved.has(i.slug)).map(i => i.category));
    const score = i => {
      const noise = hash(seed + ":" + i.slug);
      if (shuffle) return noise;
      const interest = interests.has(i.category) && !saved.has(i.slug);
      const confidence = rating(i).offset;
      return noise * .4 + confidence + (interest ? .55 : 0) +
        (reasons.has(i.slug) ? .18 : 0) - (saved.has(i.slug) ? .4 : 0);
    };
    const ranked = items.map(item => ({item, value:score(item)}))
      .sort((a,b) => b.value - a.value).map(x => x.item);
    // Prefer two different editorial slots and categories above the fold.
    const picks = [];
    if (!shuffle) {
      const external = ranked.filter(i => origin(i));
      const pool = external.length >= 2 ? external : ranked.filter(i => reasons.has(i.slug));
      const first = pool[0] || ranked[0];
      if (first) {
        picks.push(first);
        const other = pool.filter(i => reasons.get(i.slug) !== reasons.get(first.slug));
        const differentPublisher = external.find(i => origin(i).publisher !== origin(first)?.publisher);
        const next = (origin(first) && differentPublisher) || other.find(i => i.category !== first.category) || other[0] ||
          pool[1] || ranked.find(i => i !== first && i.category !== first.category) || ranked.find(i => i !== first);
        if (next) picks.push(next);
      }
    }
    const rest = ranked.filter(i => !picks.includes(i));
    // Avoid a block of near-identical results at the start of the feed.
    if (!shuffle) {
      for (let n = 1; n < Math.min(12, rest.length); n++) {
        if (rest[n].category !== rest[n-1].category) continue;
        const j = rest.findIndex((i,k) => k > n && i.category !== rest[n-1].category);
        if (j > n) rest.splice(n,0,rest.splice(j,1)[0]);
      }
    }
    return {picks,rest,interests};
  }
  const localize = item => item;
  const aliases = {
    photos:"照片 相册 图片 查重 照片查重 重复照片 photo",
    files:"文件整理 整理文件 下载目录 文件夹",
    meetings:"开会 会议 日程 安排时间",
    business:"开店 物流 发货 查订单 电商 漏发",
    analyze:"表格 数据分析 统计 Excel CSV",
    write:"写作 文档 阅读 PDF",
    automate:"自动化 批处理",
    design:"设计 界面",
    ship:"发布 开发",
    inspect:"排错 测试"
  };
  function search(items, query) {
    const q = query.trim().toLowerCase();
    if (!q) return items;
    const related = Object.keys(aliases).filter(k => aliases[k].toLowerCase().includes(q));
    const direct = [], extra = [];
    for (const i of items) {
      const en = localize(i,true);
      if ([i.name,i.description,i.slug,i.category,i.format_type,origin(i)?.author,origin(i)?.publisher,en.name,en.description].join(" ").toLowerCase().includes(q)) direct.push(i);
      else if (related.some(k=>matches(i,k))) extra.push(i);
    }
    return direct.concat(extra);
  }
  function isDemo(i) {
    return /^https:\/\/github\.com\/(?:example-org\/(?:git-commit-pro|postgres-schema-mcp|tailwind-audit-plugin|pytest-flaky-hunter|openapi-diff-guard)|indie-dev\/(?:sqlite-explain-skill|changelog-craft-mcp|a11y-focus-trap-check|makefile-doctor)|dsh-external\/dsh-session-search|new-author\/(?:regex-explainer-skill|docker-size-trim)|random-fork\/git-commit-pro|ops-tools\/sys-tune-skill|bad-actor\/free-tokens-helper)$/.test(i.repo_url);
  }
  // Same neutral prior as discovery, before personalization and daily rotation.
  let ratings = {};
  function setRatings(data) {
    ratings = data || {};
  }
  function rating(i) {
    if (i.slug || i.version_digest) {
      const r = ratings[i.slug + ":" + i.version_digest];
      if (!r || !Number.isSafeInteger(r.count) || r.count < 1 ||
          !Number.isFinite(r.weight) || r.weight <= 0 || r.weight > r.count ||
          !Number.isFinite(r.score) || r.score < 1 || r.score > 5)
        return {offset:0, score:null, count:0, comments:[]};
      const comments = Array.isArray(r.comments) ? r.comments.slice(-10).filter(c =>
        c && typeof c.login === "string" && typeof c.text === "string" && c.text.length <= 560 &&
        Number.isInteger(c.stars) && c.stars >= 1 && c.stars <= 5) : [];
      return {offset:(r.score-3)/4*r.weight/(r.weight+5), score:r.score.toFixed(1),
              count:r.count, weight:r.weight, comments};
    }
    const n = i.feedback_events, rate = i.pass_rate;
    if (!Number.isSafeInteger(n) || n < 1 || !Number.isFinite(rate) || rate < 0 || rate > 1)
      return {offset:0, score:null, count:0};
    const offset = (rate - .5) * n / (n + 5);
    return {offset, score:((.5 + offset) * 5).toFixed(1), count:n};
  }
  function attribution(i) {
    if (origin(i)?.author) return {author:origin(i).author};
    const name = typeof i.author === "string" ? i.author : i.author?.name;
    if (typeof name === "string" && name.trim()) return {author:name.trim()};
    const match = /^https:\/\/github\.com\/([\w-]+)\/[\w.-]+(?:\/tree\/[a-f0-9]{40}\/.+|\/?)$/i.exec(i.repo_url);
    return {owner:match?.[1]};
  }
  function reshuffle(items, seen) {
    const mix = list => {
      for (let i = list.length - 1; i > 0; --i) {
        const j = Math.floor(Math.random() * (i + 1));
        [list[i], list[j]] = [list[j], list[i]];
      }
      return list;
    };
    const split = Math.max(0, seen);
    const next = mix(items.slice(split)).concat(mix(items.slice(0, split)));
    if (next.length > 1 && next[0] === items[0]) next.push(next.shift());
    return next;
  }
  const tierLabels = {
    "M0-REMOTE-HTTPS": ["远程 HTTPS", "Remote HTTPS"],
    "M1-STDIO-PINNED": ["本地运行 · 已锁版", "Pinned stdio"],
    "M2-STDIO-UNPINNED": ["本地运行 · 未锁版", "Unpinned stdio"],
    "M3-WARN-REVIEW": ["待复核", "Review required"],
    "M4-BLOCK-REJECT": ["已阻止", "Blocked"],
    "P0-MANIFEST-DOCS-ONLY": ["仅清单和文档", "Manifest and docs"],
    "P1-PLUGIN-LOW-RUNTIME": ["低风险运行时", "Low-risk runtime"],
    "P2-PLUGIN-SENSITIVE-RUNTIME": ["敏感运行时", "Sensitive runtime"],
    "P3-WARN-REVIEW": ["待复核", "Review required"],
    "P4-BLOCK-REJECT": ["已阻止", "Blocked"],
    "S0-VERIFIED-CLEAN": ["纯文档", "Docs only"],
    "S1-SCRIPT-LOW": ["已审核 · 低风险脚本", "Reviewed low-risk scripts"],
    "S2-SCRIPT-SENSITIVE": ["已审核 · 敏感权限", "Reviewed sensitive access"],
    "S3-WARN-REVIEW": ["待复核", "Review required"],
    "S4-BLOCK-REJECT": ["已阻止", "Blocked"],
  };
  function tierBadge(item,audit,en=false) {
    const family = {skill_md:"S",agent_plugin_v1:"P",mcp_json:"M"}[item.format_type];
    if (!family) return {code:"WARN",label:en?"Unknown format":"未知格式"};
    let tier = item.security_tier;
    const risk = item.script_review?.risk;
    if (audit?.denied || audit?.revoked || item.security_status === "BLOCK")
      tier = family+"4-BLOCK-REJECT";
    else if (tier !== family+"4-BLOCK-REJECT" && (
      item.needs_reverify || item.security_status !== "PASS" ||
      !Object.hasOwn(tierLabels,tier) || tier[0] !== family ||
      (family === "S" && (tier[1] === "1" ? risk !== "low" :
        tier[1] === "2" ? risk !== "sensitive" : !!item.script_review))))
      tier = family+"3-WARN-REVIEW";
    return {tier,code:tier[1]==="4"?"BLOCK":tier[1]>="2"?"WARN":"PASS",
      label:tier.slice(0,2)+" · "+tierLabels[tier][en?1:0]};
  }
  function recommendable(item,audit) {
    return item.security_status === "PASS" && !item.needs_reverify && !audit?.denied && !audit?.revoked &&
      (item.format_type === "dsh_bundle" || /^[SMP][012]-/.test(tierBadge(item,audit).tier));
  }
  // The indexed commit is not necessarily the upstream HEAD.
  function insights(item, agents=[], en=false, now=Date.now()) {
    const say=(zh,us)=>en?us:zh;
    const unknown=say("未知","Unknown");
    function day(value) {
      if (typeof value!=="string" || !/^\d{4}-\d{2}-\d{2}(T|$)/.test(value)) return null;
      const ms=Date.parse(value);
      if (!Number.isFinite(ms) || ms>now) return null;
      const date=value.slice(0,10);
      return new Date(date+"T00:00:00Z").toISOString().slice(0,10)===date ? {date,ms} : null;
    }
    const commit=day(item.last_commit_at);
    const old=commit && now-commit.ms>=180*86400000;
    const stamp=commit ? (old?say("收录版本已满 180 天","Indexed version ≥180 days old"):say("收录版本","Indexed revision"))+" · "+commit.date : say("提交日期未知","Commit date unknown");
    const checks=item.manifest_checks;
    const check=!Array.isArray(checks)?say("未检查","Not checked"):checks.length?say("请核对 ","Check ")+checks.join(", "):say("基础字段通过","Basic fields passed");
    const targets=agents.filter(a=>a.supported_formats?.includes(item.format_type)).map(a=>a.name);
    return {stamp,check, facts:[
      [say("维护线索","Maintenance"),stamp],
      [say("本地静态扫描","Local static scan"),day(item.scanned_at)?.date||unknown],
      [say("版本复核","Revision review"),item.needs_reverify?say("需要重新审查","Recheck required"):say("仅限收录版本，未核对上游最新版本","Indexed revision only. Upstream HEAD not checked.")],
      [say("清单规范","Manifest checks"),check],
      [say("支持安装此格式","Format install targets"),targets.join(", ")||unknown],
      [say("运行兼容性","Runtime compatibility"),say("未实测，字段检查不代表完整兼容","Untested. Field checks do not establish full compatibility.")]
    ]};
  }
  return {insights,recommendable,tierBadge,setRatings, sourceLevel, reshuffle, upstream, origin, rating, attribution, order, rank, matches, search, localize, isDemo, topics:Object.keys(topics)};
})();
