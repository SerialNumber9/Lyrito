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
      if (name === "cmd_save_config" && window.rejectSave) throw new Error("read-only");
      if (name === "cmd_inventory") return [
        {kind:"Skill", name:"<test>", agent:"A", path:"/a"},
        {kind:"Plugin", name:"<test>", agent:"B", path:"/b", cached:true}
      ];
      if (name === "cmd_get_profile_lock") return {profile:"default", entries:{demo:{source_mode:"local_unmanaged"}}};
      if (name === "cmd_list_profiles") return {default: "default"};
      if (name === "cmd_detect_local_agents") return {agents:[]};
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
  await page.evaluate(() => {
    window.delayNext = true;
    window.pending = loadCatalog();
  });
  await page.waitForFunction(() => typeof window.finishOld === "function");
  await page.selectOption("#security", "BLOCK");
  await page.waitForFunction(() => document.querySelector("#catalogGrid").textContent === t("noMatches"));
  await page.evaluate(() => { window.finishOld(); return window.pending; });
  assert.equal(await page.isVisible("#featuredSection"), false);
  assert.equal(await text("catalogGrid"), await page.evaluate(() => t("noMatches")));
  await page.click("#resetBtn");
  assert.equal(await page.inputValue("#security"), "PASS");
  assert.equal(await text("catalogGrid"), await page.evaluate(() => t("noCompatible")));
  await page.evaluate(() => { lastSync = {not_modified_304: true}; });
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
  assert.doesNotMatch(await text("libraryList"), /Skill/);
  await page.click("#navLocks");
  await page.waitForSelector('[data-forget="demo"]');
  assert.equal(await page.locator("#lockTableWrap [data-uninstall]").count(), 0);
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
