import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

test("desktop startup, filtering, reset and settings persistence", async () => {
  const html = readFileSync(new URL("../web/index.html", import.meta.url), "utf8");
  const elements = {};
  for (const [, id] of html.matchAll(/\bid="([^"]+)"/g)) {
    elements[id] = {
      value: "", style: {}, options: [],
      addEventListener(name, fn) { this[name] = fn; }
    };
  }
  elements.security.value = "PASS";
  let finishOld;
  let rejectSave = true;
  const invoke = async (name, args) => {
    if (name === "cmd_save_config" && rejectSave) throw new Error("read-only");
    if (name === "cmd_inventory") return [
      {kind:"Skill", name:"<test>", agent:"A", path:"/a"},
      {kind:"Plugin", name:"<test>", agent:"B", path:"/b", cached:true}
    ];
    if (name === "cmd_get_profile_lock") return {profile:"default", entries:{demo:{source_mode:"local_unmanaged"}}};
    if (name === "cmd_list_profiles") return {default: "default"};
    if (name === "cmd_search_plugins") {
      if (args.q === "slow") return new Promise(resolve => { finishOld = resolve; });
      return { items: args.security === "BLOCK" ? [{security_status: "BLOCK"}] : [] };
    }
    return {};
  };
  const context = vm.createContext({
    setTimeout: () => 1, clearTimeout: () => {},
    navigator: { language: "zh-CN" },
    document: { documentElement: {}, querySelectorAll: () => [], getElementById: id => elements[id] },
    window: { __TAURI__: { core: { invoke } }, addEventListener() {} }
  });
  // WebView2 already has this global when the page scripts run.
  vm.runInContext("var isTauri = true", context);
  for (const [, script] of html.matchAll(/<script>([\s\S]*?)<\/script>/g)) {
    vm.runInContext(script, context);
  }
  await new Promise(resolve => setImmediate(resolve));
  assert.match(elements.agentSummary.innerHTML, /已找到 0\/0 个 Agent/);
  assert.equal(elements.profileSelect, undefined);
  assert.equal(context.currentProfile(), "default");
  assert.equal(elements.settingProfile.innerHTML, '<option value="default">默认空间</option>');
  assert.ok(elements.deleteSpace.disabled && elements.renameSpace.disabled);
  elements.q.value = "slow";
  const pending = elements.searchBtn.click();
  elements.q.value = "";
  elements.security.value = "BLOCK";
  await elements.security.change();
  finishOld({items: []});
  await pending;
  assert.equal(elements.featuredSection.hidden, true);
  assert.match(elements.catalogGrid.innerHTML, /disabled/);
  assert.match(elements.catalogGrid.innerHTML, /已拦截/);
  assert.match(elements.catalogGrid.innerHTML, /不可用/);
  assert.equal(context.t("scanLocalBtn"), "扫描本地插件");
  assert.equal(context.t("pruneCacheBtn"), "清理无用缓存");
  vm.runInContext("lastSync = {not_modified_304: true}", context);
  await elements.resetBtn.click();
  assert.equal(elements.security.value, "PASS");
  assert.equal(elements.featuredSection.hidden, false);
  assert.match(elements.catalogGrid.innerHTML, /没有找到匹配的插件/);
  await elements.settingsBtn.click();
  elements.settingLang.value = "en";
  await elements.settingsSaveBtn.click();
  assert.equal(elements.settingsModal.style.display, "flex");
  assert.match(elements.toastMsg.textContent, /设置保存失败.*read-only/);
  assert.equal(context.document.documentElement.lang, "zh-CN");
  rejectSave = false;
  await elements.settingsSaveBtn.click();
  assert.equal(elements.settingsModal.style.display, "none");
  assert.equal(context.document.documentElement.lang, "en");
  assert.match(elements.catalogGrid.innerHTML, /No matching plugins/);
  assert.equal(elements.syncStatus.textContent, "The catalog is up to date.");
  assert.equal(context.t("scanLocalBtn"), "Scan local plugins");
  assert.equal(context.t("pruneCacheBtn"), "Clear unused cache");
  await elements.navLibrary.click();
  assert.equal(elements.pageMarket.hidden, true);
  assert.match(elements.libraryCount.textContent, /2 items/);
  assert.match(elements.libraryList.innerHTML, /&lt;test&gt;/);
  elements.libraryKind.value = "Plugin";
  elements.libraryKind.input();
  assert.match(elements.libraryList.innerHTML, /Cached/);
  assert.doesNotMatch(elements.libraryList.innerHTML, /Skill/);
  await elements.navLocks.click();
  assert.match(elements.lockTableWrap.innerHTML, /data-forget="demo"/);
  assert.doesNotMatch(elements.lockTableWrap.innerHTML, /uninstallEntry/);
  const dict = vm.runInContext("I18N", context);
  const zh = dict["zh-CN"];
  assert.deepEqual(Object.keys(zh).sort(), Object.keys(dict.en).sort());
  const params = text => (text.match(/\{\w+\}/g) || []).sort();
  for (const key of Object.keys(zh)) {
    assert.deepEqual(params(zh[key]), params(dict.en[key]), key);
  }
  for (const [, key] of html.matchAll(/data-(?:i18n|title|aria-label)="([^"]+)"/g)) {
    assert.ok(zh[key], key);
  }
});
