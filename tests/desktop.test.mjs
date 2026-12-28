import test from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { chromium } from "playwright-core";

test("desktop startup, filtering, reset and settings persistence", async ctx => {
  const url = new URL("../web/index.html", import.meta.url);
  const html = readFileSync(url, "utf8");
  const executablePath = process.env.LYRITO_CHROME;
  const browser = await chromium.launch(executablePath || existsSync(chromium.executablePath())
    ? { executablePath } : { channel: "chrome" });
  ctx.after(() => browser.close());
  const page = await browser.newPage({ locale: "zh-CN" });
  page.setDefaultTimeout(10000);
  const errors = [];
  page.on("pageerror", err => errors.push(err.message));
  await page.addInitScript(() => {
    localStorage.setItem("lyrito_professional", "1");
    window.isTauri = true;
    window.rejectSave = true;
    const invoke = async (name, args) => {
      if (name === "cmd_security") return new Promise(resolve => { window.finishSafety = resolve; });
      if (name === "github_recommend") {
        if (args.url.endsWith("/private")) throw "unavailable";
        window.recommended = args.url;
        window.selfSubmission = args.selfSubmission;
        return;
      }
      if (name === "github_begin") return {code:"TEST",expires:60,interval:0.01};
      if (name === "github_poll") return {login:"test-user"};
      if (name === "cmd_save_config" && window.rejectSave) throw new Error("read-only");
      if (name === "cmd_inventory") return [
        {kind:"Skill", name:"<test>", agent:"A", path:"/a", copies:2, comparison:"different", linked_to:"/demo/<unsafe>"},
        {kind:"Plugin", name:"<test>", agent:"B", path:"/b", cached:true}
      ];
      if (name === "cmd_get_profile_lock") return {profile:"default", entries:{demo:{source_mode:"local_unmanaged"}}};
      if (name === "cmd_list_profiles") return {default: "default"};
      if (name === "cmd_detect_local_agents") return {agents:window.testAgents || []};
      if (name === "cmd_search_plugins") {
        if (window.delayNext) {
          window.delayNext = false;
          await new Promise(resolve => { window.finishOld = resolve; });
        }
        return {items: args.security === "BLOCK"
          ? [{slug:"blocked", name:"Blocked fixture", format_type:"skill_md", security_status:"BLOCK"}] : []};
      }
      return {};
    };
    window.__TAURI__ = {core:{invoke}};
  });
  await page.goto(url.href);
  const text = id => page.textContent("#" + id);
  await page.waitForFunction(() => document.querySelector("#agentSummary").textContent.includes("0/0"));
  assert.equal(await page.locator("#profileSelect").count(), 0);
  assert.equal(await page.evaluate(() => currentProfile()), "default");
  const scriptCards = await page.evaluate(() => {
    const el = document.createElement("div");
    const item = {slug:"demo", format_type:"skill_md", name:"Demo", description:"demo",
      version_digest:"a".repeat(64), security_status:"PASS",
      script_review:{risk:"low", scripts:["photo.py"], permissions:"选中的照片 <img>"}};
    el.innerHTML = renderCard(item);
    const missing = el.querySelector(".badge").textContent;
    item.security_tier = "S1-SCRIPT-LOW";
    el.innerHTML = renderCard(item);
    const low = el.querySelector(".badge").textContent;
    item.script_review.risk = "sensitive";
    const mismatch = cardBadge(item, {}).label;
    item.security_tier = "S2-SCRIPT-SENSITIVE";
    el.innerHTML = renderCard(item);
    return {missing, mismatch, low, sensitive:el.querySelector(".badge").textContent,
      notice:el.querySelector(".scriptNotice").textContent, revoked:cardBadge(item,{revoked:true}).code,
      pending:cardBadge({...item,needs_reverify:true}).label};
  });
  assert.equal(scriptCards.missing, "S3 · 待复核");
  assert.equal(scriptCards.mismatch, "S3 · 待复核");
  assert.equal(scriptCards.low, "S1 · 已审核 · 低风险脚本");
  assert.equal(scriptCards.sensitive, "S2 · 已审核 · 敏感权限");
  assert.match(scriptCards.notice, /含脚本，谨慎使用.*photo.py.*选中的照片 <img>/);
  assert.equal(scriptCards.revoked, "BLOCK");
  assert.doesNotMatch(scriptCards.pending, /已审核/);
  await page.evaluate(async () => {
    window.testAgents = [{id:"codex", name:"Codex", detected:true, skills_dir:"/test"}];
    await loadLocalAgents();
  });
  assert.equal(await page.inputValue("#targetAgent"), "");
  await page.evaluate(() => { window.choice = chooseAgent("demo"); });
  await page.selectOption("#agentChoice select", "codex");
  await page.click("#agentChoice .btn-primary");
  assert.equal(await page.evaluate(() => window.choice), "codex");
  assert.equal(await page.inputValue("#targetAgent"), "");
  await page.selectOption("#targetAgent", "codex");
  await page.evaluate(() => loadLocalAgents());
  assert.equal(await page.inputValue("#targetAgent"), "codex");
  await page.evaluate(async () => {
    window.testAgents.push({id:"paseo", name:"Paseo", detected:true, skills_dir:"/private/lyrito/skills"});
    await loadLocalAgents();
    document.getElementById("targetAgent").value = "paseo";
    window.choice = confirmPaseo();
  });
  assert.equal(await page.locator("dialog[open] code").textContent(), "/private/lyrito/skills");
  assert.equal(await page.evaluate(() => installSource({security_status:"PASS", repo_url:"https://github.com/a/b/tree/"+"a".repeat(40)+"/example"})), null);
  await page.click("dialog[open] button[type=button]");
  assert.equal(await page.evaluate(() => window.choice), false);
  await page.evaluate(() => { window.choice = confirmPaseo(); });
  await page.click("dialog[open] .btn-primary");
  assert.equal(await page.evaluate(() => window.choice), true);
  await page.selectOption("#targetAgent", "");
  await page.evaluate(() => { window.testAgents = []; return loadLocalAgents(); });
  await page.evaluate(() => {
    window.delayNext = true;
    window.pending = loadCatalog();
  });
  await page.waitForFunction(() => typeof window.finishOld === "function");
  assert.ok(await page.isHidden("#safetyAlert"));
  assert.equal(await page.locator("#catalogGrid .loading-card").count(), 4);
  const statuses = await page.evaluate(() =>
    ["login","pending","changed","stable","expired","unavailable"].map(status => remoteStatus({status})));
  assert.equal(new Set(statuses).size, 6);
  assert.match(statuses[0], /需要授权/);
  assert.match(statuses[2], /暂停安装/);
  await page.evaluate(() => window.finishSafety({reports:{}, alerts:[], offline:true}));
  await page.waitForFunction(() => document.querySelector("#safetyAlert").textContent.length > 0);
  assert.ok(await page.isHidden("#safetyAlert"));
  assert.equal(await page.locator("#catalogGrid .loading-card").count(), 4);
  await page.selectOption("#security", "BLOCK");
  await page.waitForFunction(() => document.querySelector("#catalogGrid").textContent === t("noMatches"));
  await page.evaluate(() => { window.finishOld(); return window.pending; });
  assert.equal(await page.locator(".loading-card").count(), 0);
  assert.equal(await page.isVisible("#featuredSection"), false);
  assert.equal(await text("catalogGrid"), await page.evaluate(() => t("noMatches")));
  await page.click("#resetBtn");
  assert.equal(await page.inputValue("#security"), "PASS");
  assert.equal(await text("catalogGrid"), await page.evaluate(() => t("noCompatible")));
  await page.evaluate(() => { lastSync = {not_modified_304: true}; });
  assert.equal(await text("accountName"), "未登录");
  await page.route("https://avatars.githubusercontent.com/**", route => route.abort());
  await page.click("#recommendBtn");
  assert.ok(await page.isHidden("#recommendUrl"));
  assert.equal(await text("recommendSend"), "登录 GitHub");
  await page.click("#recommendClose");
  await page.click(".account-avatar");
  await page.waitForFunction(() => document.querySelector("#accountName").textContent === "test-user");
  assert.ok(await page.isVisible("#prefsGeneral"));
  await page.click('[data-category="Help"]');
  assert.ok(await page.isVisible("#notices"));
  await page.evaluate(() => renderNotices({version:1,offline:true,config:'{"revoked":[]}'}));
  assert.match(await text("newsStatus"), /第 1 期.*暂无撤回/);
  await page.evaluate(() => {
    const hash="a".repeat(64);
    renderNotices({version:2,reports:{["example:"+hash]:{}},config:JSON.stringify({revoked:[hash]})});
  });
  await page.click("#newsList summary");
  assert.match(await text("newsList"), /example.*a{64}/s);
  await page.evaluate(() => {
    const d="b".repeat(64);
    renderNotices({version:7,affected:{[d]:["default / demo"]},config:JSON.stringify({revoked:[],quarantine:{[d]:"remote"}})});
  });
  assert.match(await text("newsList"), /暂停安装.*在线服务.*default \/ demo/s);
  assert.ok(await page.isVisible("#newsList details[open] p"));
  await page.click('[data-category="General"]');
  assert.ok(await page.isHidden("#notices"));
  assert.match(await page.getAttribute("#accountAvatar","src"), /test-user/);
  await page.click("#accountBtn");
  assert.ok(await page.isHidden("#accountAvatar"));
  assert.equal(await text("accountName"), "test-user");
  await page.click("#recommendBtn");
  await page.fill("#recommendUrl","https://github.com/org/private");
  await page.click("#recommendSend");
  await page.waitForFunction(() => document.querySelector("#recommendStatus").textContent.includes("公开"));
  await page.fill("#recommendUrl","https://github.com/org/repo");
  await page.click("#recommendSend");
  await page.waitForSelector("#recommendSend",{state:"hidden"});
  assert.equal(await page.evaluate(()=>window.recommended),"https://github.com/org/repo");
  assert.equal(await page.evaluate(()=>window.selfSubmission),false);
  await page.click("#recommendClose");
  await page.click("#recommendBtn");
  await page.check('#submissionKind [value="developer"]');
  assert.match(await text("submissionInfo"),/30%/);
  assert.equal(await text("recommendSend"),"公开自荐");
  await page.fill("#recommendUrl","https://github.com/org/mine");
  await page.click("#recommendSend");
  await page.waitForSelector("#recommendSend",{state:"hidden"});
  assert.equal(await page.evaluate(()=>window.selfSubmission),true);
  await page.click("#recommendClose");
  await page.click("#ghAuth");
  assert.equal(await text("accountName"), "未登录");
  assert.equal(await page.getAttribute("#accountAvatar","src"), null);
  await page.click("#settingsCancelBtn");
  await page.click("#settingsBtn");
  assert.equal(await page.inputValue("#settingProfile"), "default");
  assert.ok(await page.isDisabled("#deleteSpace") && await page.isDisabled("#renameSpace"));
  await page.selectOption("#settingLang", "en");
  await page.click("#settingsSaveBtn");
  assert.ok(await page.isVisible("#pageSettings"));
  assert.match(await text("toastMsg"), /read-only/);
  assert.equal(await page.getAttribute("html","lang"), "zh-CN");
  await page.evaluate(() => { window.rejectSave = false; });
  await page.click("#settingsSaveBtn");
  await page.waitForSelector("#pageSettings", {state:"hidden"});
  assert.equal(await page.getAttribute("html","lang"), "en");
  assert.equal(await text("catalogGrid"), await page.evaluate(() => t("noCompatible")));
  assert.equal(await text("syncStatus"), "The catalog is up to date.");
  await page.click("#navLibrary");
  assert.equal(await page.isVisible("#pageMarket"), false);
  assert.match(await text("libraryCount"), /2 items/);
  assert.match(await page.innerHTML("#libraryList"), /&lt;test&gt;/);
  await page.selectOption("#libraryKind", "Plugin");
  assert.match(await text("libraryList"), /Cached/);
  await page.selectOption("#libraryKind","");
  await page.check("#onlyCopies");
  assert.match(await text("libraryList"), /Manifests differ/);
  assert.doesNotMatch(await text("libraryList"), /Cached/);
  assert.match(await page.innerHTML("#libraryList"), /&lt;unsafe&gt;/);
  await page.uncheck("#onlyCopies");
  await page.selectOption("#libraryKind","Plugin");
  assert.doesNotMatch(await text("libraryList"), /Skill/);
  await page.click("#navLocks");
  await page.waitForSelector('[data-forget="demo"]');
  assert.equal(await page.locator("#lockTableWrap [data-uninstall]").count(), 0);
  await page.evaluate(() => {
    const repo_url = "https://github.com/demo/tool/tree/"+"a".repeat(40)+"/skill";
    const version_digest = "b".repeat(64);
    const item = {slug:"sample",name:"Sample",description:"Demo",format_type:"skill_md",
      repo_url,version_digest,security_status:"PASS",feedback_events:0,
      provenance:{url:repo_url,sha256:version_digest,approved:[1,2,true],repository_id:1,owner_id:2,official:true}};
    items = [item];
    window.__TAURI__.core.invoke = async (name,args) => {
      if(name==="check_revision") return {changed:true,last_commit:"2026-12-24T00:00:00Z"};
      if(name==="upstream_readme" && args.root) return "# Install\n~~~sh\nnpx skills add demo/tool\n~~~";
      throw Error("No local README");
    };
    document.body.insertAdjacentHTML("afterbegin",renderCard(item)+renderCard({...item,needs_reverify:true}));
  });
  const official = page.locator('[data-official]');
  assert.equal(await official.count(),1);
  assert.equal(await official.textContent(),"Official install");
  await official.click();
  await page.waitForSelector("#upstream pre");
  assert.equal(await page.textContent("#upstream pre"),"npx skills add demo/tool");
  await page.click("#revisionCheck button");
  assert.match(await text("revisionCheck"), /Directory changed.*2026-12-24/);
  assert.deepEqual(errors, []);
  const dict = await page.evaluate(() => I18N);
  const zh = dict["zh-CN"];
  assert.equal(zh.scanLocalBtn, "扫描本地插件");
  assert.equal(zh.pruneCacheBtn, "清理无用缓存");
  assert.equal(dict.en.scanLocalBtn, "Scan local plugins");
  assert.equal(dict.en.pruneCacheBtn, "Clear unused cache");
  assert.deepEqual(Object.keys(zh).sort(), Object.keys(dict.en).sort());
  const params = text => (text.match(/\{\w+\}/g) || []).sort();
  for (const key of Object.keys(zh)) {
    assert.deepEqual(params(zh[key]), params(dict.en[key]), key);
  }
  for (const [, key] of html.matchAll(/data-(?:i18n|title|aria-label)="([^"]+)"/g)) {
    assert.ok(zh[key], key);
  }
});
