"""Optional browser checks. Run with Playwright and Chrome or bundled Chromium."""
import os
from pathlib import Path
import tempfile
import threading
import unittest

from registry.api import create_server
from registry.db import init_db
from registry.ingestion import ingest_payload
from registry.rotator import rotate_daily_featured
from registry.sample_data import build_sample_payloads

try:
    from playwright.sync_api import sync_playwright
except ImportError:
    sync_playwright = None


@unittest.skipUnless(sync_playwright, "Install playwright for browser tests")
class StoreUI(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        tmp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(tmp.cleanup)
        from marketing.preview import build
        legacy = Path(tmp.name) / "legacy.html"
        build(legacy, legacy=True)
        cls.legacy_uri = legacy.as_uri()
        cls.legacy_html = legacy.read_text(encoding="utf8")
        path = Path(tmp.name) / "test.db"
        db = init_db(path)
        try:
            for item in build_sample_payloads():
                ingest_payload(db, item)
            rotate_daily_featured(db)
            db.commit()
        finally:
            db.close()
        server = create_server(path, port=0)
        cls.addClassCleanup(server.server_close)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        cls.addClassCleanup(server.shutdown)
        cls.url = f"http://127.0.0.1:{server.server_port}"
        pw = sync_playwright().start()
        cls.addClassCleanup(pw.stop)
        chrome = os.environ.get("LYRITO_CHROME", "C:/Program Files/Google/Chrome/Application/chrome.exe")
        if Path(chrome).is_file():
            cls.browser = pw.chromium.launch(executable_path=chrome)
        elif Path(pw.chromium.executable_path).is_file():
            cls.browser = pw.chromium.launch()
        else:
            raise unittest.SkipTest("Set LYRITO_CHROME or install Chromium")
        cls.addClassCleanup(cls.browser.close)

    def setUp(self):
        context = self.browser.new_context(locale="zh-CN", viewport={"width": 900, "height": 640})
        self.addCleanup(context.close)
        page = context.new_page()
        self.page = page
        self.errors = []
        page.on("pageerror", lambda error: self.errors.append(str(error)))
        page.set_default_timeout(4000)
        page.add_init_script("""Object.defineProperty(navigator,'clipboard',{
            value:{writeText:async text=>{window.lastCopy=text}}
        })""")
        store = self._testMethodName.startswith(('test_store_', 'test_space_', 'test_review_', 'test_recorded_', 'test_removal_', 'test_settings_and_', 'test_install_', 'test_command_', 'test_topic_'))
        if not store:
            context.route(self.url + '/', self.legacy_route)
        if store:
            from registry.catalog import cards
            import json
            page.add_init_script("window.testCards = " + json.dumps(list(cards())))
        page.goto(self.url)
        page.wait_for_selector(".card" if store else ".task")

    def legacy_route(self, route):
        route.fulfill(content_type="text/html; charset=utf-8", body=self.legacy_html)


    def test_larger_text_preview_save_and_cancel(self):
        p = self.page
        def size():
            return p.locator(".task .desc").first.evaluate("el=>parseFloat(getComputedStyle(el).fontSize)")
        p.click('#moreItems')
        count = p.locator('.task').count()
        original = size()
        p.click('#settingsBtn')
        p.check('#largeText')
        self.assertGreater(size(), original)
        p.keyboard.press('Escape')
        self.assertEqual(size(), original)
        p.click('#settingsBtn')
        self.assertFalse(p.is_checked('#largeText'))
        p.check('#largeText')
        p.click('#settingsSaveBtn')
        self.assertEqual(count, p.locator('.task').count())
        p.reload()
        self.assertGreater(size(), original)
        p.click('#settingsBtn')
        p.uncheck('#largeText')
        p.click('#settingsSaveBtn')
        self.assertEqual(size(), original)

    def test_keyboard_scene_and_pagination(self):
        p = self.page
        p.fill("#q", "晚餐")
        p.press("#scenes [data-mode=office]", "Enter")
        self.assertEqual(p.evaluate("document.activeElement.dataset.mode"), "office")
        self.assertFalse(p.input_value("#q"))
        p.click("#scenes [data-mode=discover]")
        count = p.locator("#catalogGrid .task").count()
        p.press("#moreItems", "Enter")
        card = p.locator("#catalogGrid .task").nth(count)
        self.assertEqual(card.locator("button:focus").count(), 1)
        self.assertGreaterEqual(card.bounding_box()["y"], 50)
        p.click("#nextPicks")
        self.assertTrue(p.is_visible("#prevPicks"))


    def test_back_top_keeps_loaded_items(self):
        p = self.page
        self.assertFalse(p.is_visible('#backTop'))
        p.click('#moreItems')
        for width in (320, 900):
            p.set_viewport_size(dict(width=width, height=600))
            p.evaluate("scrollTo(0,document.body.scrollHeight)")
            p.wait_for_selector('#backTop')
            button = p.locator('#backTop')
            box = button.bounding_box()
            self.assertGreaterEqual(box['x'], width - 72)
            self.assertGreaterEqual(box['y'], 600 - 72)
            self.assertTrue(button.locator('svg').is_visible())
            self.assertEqual(button.get_attribute('title'), button.text_content().strip())
            self.assertEqual(p.evaluate("document.documentElement.scrollWidth"), width)
            p.click('#backTop')
            p.wait_for_selector('#backTop', state='hidden')
            self.assertEqual(p.evaluate("window.scrollY"), 0)
            self.assertTrue(p.locator("main:focus").count())
            self.assertFalse(p.is_visible('#moreItems'))

    def test_next_picks_keeps_the_full_catalog(self):
        p = self.page
        p.click('#moreItems')
        seen = set()
        total = p.evaluate("Daybook.catalog().length")
        for n in range((total+1)//2):
            slugs = p.locator('[data-task]').evaluate_all('(els)=>els.map(e=>e.dataset.task)')
            self.assertEqual(len(set(slugs)), total)
            self.assertEqual(len(slugs), total)
            seen.update(slugs[:2])
            self.assertEqual(len(seen), min(total, (n+1)*2))
            p.click('#nextPicks')
        p.fill('#q', '周报')
        self.assertFalse(p.is_visible('#nextPicks'))

    def test_back_to_previous_picks_after_search(self):
        p = self.page
        p.set_viewport_size({"width":320, "height":568})
        def picks():
            return p.locator("#featuredSlots [data-task]").evaluate_all("els=>els.map(e=>e.dataset.task)")
        first = picks()
        self.assertFalse(p.is_visible("#prevPicks"))
        p.click("#nextPicks")
        second = picks()
        self.assertNotEqual(first, second)
        p.fill("#q", "周报")
        p.click("#resetBtn")
        self.assertEqual(second, picks())
        p.click("#prevPicks")
        self.assertEqual(first, picks())
        self.assertTrue(p.evaluate("document.activeElement.id === 'nextPicks'"))
        p.keyboard.press("Enter")
        self.assertEqual(second, picks())
        self.assertEqual(p.locator("#prevPicks").get_attribute("aria-label"),"上一组")

    def test_discover_refreshes_after_a_new_save(self):
        p = self.page
        p.fill("#q","周报")
        p.click("#catalogGrid [data-save]")
        p.click("#scenes [data-mode=discover]")
        first = p.locator("#featuredSlots .task").first
        self.assertNotEqual(first.get_attribute("data-task"), "weekly")
        self.assertIn("根据收藏推荐", first.inner_text())
        self.assertEqual(p.evaluate("Daybook.catalog().find(i=>i.slug===document.querySelector('#featuredSlots .task').dataset.task).category"), "office")

    def tearDown(self):
        self.assertEqual(self.errors, [])
        self.assertTrue(self.page.evaluate("document.body.scrollWidth <= innerWidth"))

    def mock_desktop(self):
        p = self.page
        p.add_init_script("""localStorage.setItem('lyrito_professional', '1')
        window.calls = []
        window.lock = {profile:'default', entries:{
          example:{source_mode:'remote',format_type:'skill',enabled:true},
          unmanaged:{source_mode:'local_unmanaged',format_type:'skill',enabled:true}
        }}
        window.__TAURI__ = {core:{invoke:async (key,args)=>{
          window.calls.push([key,args])
          if(key==='cmd_detect_local_agents') return {agents:[
            {id:'agent_a', name:'Example Agent', detected:true},
            {id:'agent_b', name:'Other Agent', detected:true}
          ]}
          if(key==='cmd_get_profile_lock') return window.lock
          return {items:[]}
        }}}""")
        p.reload()
        p.click("#navLocks")
        p.wait_for_selector("[data-uninstall]")
        return p

    def test_settings_navigation(self):
        p = self.mock_desktop()
        p.click('#settingsBtn')
        self.assertTrue(p.is_visible('main > #pageSettings'))
        self.assertFalse(p.is_visible('#pageMarket'))
        p.select_option('#settingLang', 'en')
        p.click('#settingsNav [data-category=Sync]')
        self.assertTrue(p.is_visible('#prefsSync'))
        self.assertFalse(p.is_visible('#prefsGeneral'))
        p.click('#settingsNav [data-category=General]')
        self.assertEqual('en', p.input_value('#settingLang'))
        p.click('#navLibrary')
        self.assertFalse(p.is_visible('#pageSettings'))
        self.assertTrue(p.is_visible('#pageLibrary'))

    def test_settings_and_safety(self):
        p = self.mock_desktop()
        p.evaluate("""() => {
            const original = window.__TAURI__.core.invoke;
            window.__TAURI__.core.invoke = async (k,a) => k === 'cmd_health'
                ? [{item:{name:'Demo',agent:'Test',kind:'Skill'},
                    report:{blocked:true,hidden:true,network:true}}] : original(k,a);
        }""")
        p.click('#settingsBtn')
        p.click('#settingsNav [data-category=Help]')
        p.click('#safetyOpen')
        p.click('#healthRun')
        p.locator('#healthList').get_by_text('建议停用', exact=False).first.wait_for(timeout=3000)
        self.assertIn('联网', p.inner_text('#healthList'))
        p.click('#safetyClose')

    def test_space_editor_and_pending_save(self):
        p = self.mock_desktop()
        p.click('#settingsBtn')
        p.click('#settingsNav [data-category=Spaces]')
        p.click('#createSpace')
        self.assertTrue(p.is_disabled('#settingsSaveBtn'))
        self.assertTrue(p.is_visible('#confirmSpace svg'))
        p.keyboard.press('Escape')
        self.assertTrue(p.is_visible('#pageSettings'))
        self.assertEqual(p.evaluate('document.activeElement.id'), 'createSpace')
        p.click('#createSpace')
        p.click('#cancelSpace')
        self.assertTrue(p.is_hidden('#spaceEditor'))
        self.assertTrue(p.is_enabled('#settingsSaveBtn'))
        p.check('#proMode')
        p.evaluate("""() => {
          const invoke = __TAURI__.core.invoke;
          __TAURI__.core.invoke = (key, args) => {
            if (key === 'cmd_save_config' || key === 'cmd_manage_profile') {
              window.calls.push([key, args]);
              return new Promise(resolve => window.finishSettings = resolve);
            }
            return invoke(key, args);
          }
        }""")
        p.click('#createSpace')
        p.fill('#spaceName','工作')
        p.keyboard.press('Enter')
        p.keyboard.press('Escape')
        self.assertTrue(p.is_disabled('#settingsCancelBtn'))
        p.evaluate("finishSettings('work')")
        p.wait_for_selector('#settingProfile')
        self.assertEqual(p.input_value('#settingProfile'), 'work')
        p.click('#settingsSaveBtn')
        p.keyboard.press('Escape')
        self.assertTrue(p.is_visible('#pageSettings'))
        self.assertTrue(p.is_disabled('#settingsSaveBtn'))
        self.assertEqual(p.evaluate("calls.filter(([key]) => key === 'cmd_save_config').length"), 1)
        p.evaluate('finishSettings()')
        p.wait_for_selector('#pageSettings', state='hidden')

    def test_review_version_record(self):
        p = self.mock_desktop()
        p.evaluate("""async () => {
          Object.assign(lock.entries.example, {needs_reverify:true, security_status_at_pin:'BLOCK'})
          await loadProfileLock()
        }""")
        p.click('[data-diff]')
        self.assertTrue(p.is_disabled('#diffConfirmBtn'))
        self.assertTrue(p.evaluate("document.activeElement.id==='diffCancelBtn'"))
        p.keyboard.press('Escape')
        self.assertTrue(p.is_hidden('#diffModal'))
        p.evaluate("""async () => {
          Object.assign(lock.entries.example, {remote_security_status:'PASS'})
          await loadProfileLock()
        }""")
        p.click('[data-diff]')
        self.assertTrue(p.is_disabled('#diffConfirmBtn'))
        p.click('#diffCancelBtn')
        p.evaluate("""async () => {
          lock.entries.example.remote_latest_digest='new'
          await loadProfileLock()
        }""")
        p.click('[data-diff]')
        self.assertIn('重新安装', p.inner_text('#diffHelp'))
        p.click('#diffConfirmBtn')
        self.assertTrue(p.is_hidden('#diffModal'))
        self.assertEqual(1, p.evaluate("calls.filter(([key])=>key==='cmd_upgrade_lock_entry').length"))

    def test_recorded_install_target(self):
        p = self.mock_desktop()
        p.evaluate("""async () => {
          lock.entries.example.format_type='mcp_json'
          lock.entries.example.install_target={agent_id:'agent_b',scope:'project',installed_dir:'demo/sk/example'}
          await loadProfileLock()
        }""")
        p.click("[data-uninstall]")
        self.assertIn("Other Agent", p.inner_text("#removalBody"))
        self.assertEqual("demo/sk/example", p.inner_text("#removalLocation"))
        self.assertIn("MCP", p.inner_text("#removalNote"))
        p.click("#removeConfirm")
        p.wait_for_function("calls.some(([key])=>key==='cmd_uninstall_plugin')")
        args = p.evaluate("calls.find(([key])=>key==='cmd_uninstall_plugin')[1]")
        self.assertEqual(args["agentId"], "agent_b")
        self.assertEqual(args["scope"], "project")

    def test_removal_confirmation(self):
        p = self.mock_desktop()
        self.assertEqual(p.input_value("#targetAgent"), "")
        p.select_option("#targetAgent", "agent_a")
        calls = "calls.filter(([key])=>['cmd_uninstall_plugin','cmd_forget_local'].includes(key))"
        p.click("[data-uninstall]")
        self.assertIn("Example Agent", p.inner_text("#removalBody"))
        self.assertIn("example", p.inner_text("#removalBody"))
        self.assertEqual(p.evaluate("document.activeElement.value"), "cancel")
        p.keyboard.press("Enter")
        p.wait_for_selector("#removalDialog", state="hidden")
        self.assertFalse(p.evaluate(calls))
        p.click("[data-forget]")
        self.assertIn("本地文件会保留", p.inner_text("#removalBody"))
        p.click("#removeConfirm")
        p.wait_for_function(calls+".length===1")
        self.assertEqual(p.evaluate(calls)[0], ["cmd_forget_local", {"slug":"unmanaged","profile":"default"}])
        p.click("[data-uninstall]")
        p.keyboard.press("Escape")
        p.wait_for_selector("#removalDialog", state="hidden")
        p.click("[data-uninstall]")
        p.click("#removeConfirm")
        p.wait_for_function(calls+".length===2")
        self.assertEqual(p.evaluate(calls)[1][1]["agentId"], "agent_a")

    def test_blocked_storage_still_allows_browsing(self):
        p = self.page
        p.add_init_script("""Object.defineProperty(window, 'localStorage', {
            get(){ throw new DOMException('Blocked', 'SecurityError'); }
        })""")
        p.reload()
        p.wait_for_selector('.task')
        p.locator('[data-save]').first.click()
        p.wait_for_selector('#toast')
        p.fill('#q', '周报')
        self.assertIn('周报', p.locator('.task').first.inner_text())

    def test_restricted_offline_settings(self):
        p = self.page
        p.add_init_script("""Object.defineProperty(window, 'localStorage', {
            get(){ throw new DOMException('Blocked', 'SecurityError'); }
        })""")
        p.goto(self.legacy_uri)
        p.wait_for_selector('.task')
        p.click('#settingsBtn')
        p.check('#largeText')
        p.select_option('#settingLang', 'en')
        p.click('#settingsSaveBtn')
        self.assertFalse(p.is_visible('#pageSettings'))
        self.assertIn('storage is restricted', p.inner_text('#toast'))
        p.click('#settingsBtn')
        self.assertTrue(p.is_checked('#largeText'))
        self.assertEqual('en', p.input_value('#settingLang'))

    def test_single_file_without_network(self):
        from marketing.preview import build

        p = self.page
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        html = Path(folder.name) / "Lyrito.html"
        build(html, legacy=True)
        requests = []
        p.on('request', lambda req: requests.append(req.url))
        p.context.set_offline(True)
        p.goto(html.as_uri())
        p.fill('#q', '周报')
        p.click('[data-task="weekly"]')
        p.click('#fillExample')
        self.assertIn('这周做了什么', p.inner_text('#taskQuestion'))
        example = p.input_value('#taskInput')
        self.assertTrue(example)
        p.click('#taskCopy')
        self.assertIn(example, p.evaluate('window.lastCopy'))
        p.click('#taskClose')
        p.click('#settingsBtn')
        self.assertFalse(p.is_visible('#proMode'))
        self.assertEqual(requests, [html.as_uri()])

    def test_offline_preview(self):
        p = self.page
        p.add_init_script("localStorage.setItem('lyrito_professional','1')")
        p.goto(self.legacy_uri)
        p.wait_for_selector('.task')
        p.click('#settingsBtn')
        self.assertFalse(p.is_visible('#proMode'))
        p.click('#settingsSaveBtn')
        self.assertIsNone(p.evaluate("localStorage.getItem('lyrito_manifest_url')"))

    def test_bookmark_template_inside_draft(self):
        p = self.page
        p.fill('#q', '周报')
        p.click('[data-task="weekly"]')
        p.fill('#taskInput', '不应保存在收藏里的私人草稿')
        p.click('#taskBookmark button')
        self.assertEqual(p.get_attribute('#taskBookmark button', 'aria-pressed'), 'true')
        self.assertEqual(p.evaluate('localStorage.lyrito_tasks'), '["weekly"]')
        self.assertEqual(p.input_value('#taskInput'), '不应保存在收藏里的私人草稿')
        p.click('#taskCopy')
        p.click('#taskClose')
        p.click('#scenes [data-mode=savedItems]')
        p.click('[data-task="weekly"]')
        self.assertEqual(p.input_value('#taskInput'), '')
        p.click('#taskBookmark button')
        self.assertEqual(p.get_attribute('#taskBookmark button', 'aria-pressed'), 'false')
        p.click('#taskClose')
        self.assertEqual(p.locator('.task').count(), 0)
        self.assertTrue(p.is_visible('#catalogGrid button'))

    def test_settings_picker_keyboard(self):
        p = self.page
        if not p.evaluate("CSS.supports('appearance:base-select')"):
            self.skipTest("Native picker")
        p.click('#settingsBtn')
        p.click('#settingLang')
        self.assertTrue(p.is_visible('#settingLang:open'))
        p.keyboard.press('Escape')
        self.assertFalse(p.is_visible('#settingLang:open'))
        self.assertTrue(p.is_visible('#pageSettings'))
        p.click('#settingLang')
        p.keyboard.press('End')
        p.keyboard.press('Enter')
        self.assertEqual('en', p.input_value('#settingLang'))
        p.keyboard.press('Escape')
        self.assertFalse(p.is_visible('#pageSettings'))
        p.click('#settingsBtn')
        self.assertEqual('system', p.input_value('#settingLang'))
        for selector in ('#settingsSaveBtn', '#settingsCancelBtn', '#settingsNav [aria-current=page]'):
            self.assertTrue(p.is_visible(selector + ' svg'))

    def test_settings_and_favorites(self):
        p = self.page
        p.locator('[data-save]').first.click()
        p.click('#settingsBtn')
        p.check('#proMode')
        p.click('#settingsSaveBtn')
        p.reload()
        p.click('#browseModes [data-mode=savedItems]')
        self.assertEqual(p.locator('.card').count(), 1)
        p.click('#settingsBtn')
        self.assertTrue(p.is_checked('#proMode'))

    def test_bookmark_undo_across_windows(self):
        p = self.page
        other = p.context.new_page()
        self.addCleanup(other.close)
        other.set_default_timeout(4000)
        other.goto(self.url)
        for page in (p, other):
            page.click('#scenes [data-mode=office]')
        first, second, third = p.locator('.task [data-save]').all()[:3]
        a, b, c = [button.get_attribute('data-save') for button in (first, second, third)]
        first.click()
        second.click()
        other.wait_for_selector(f'[data-save="{b}"][aria-pressed=true]')
        first.click()
        other.wait_for_selector(f'[data-save="{a}"][aria-pressed=false]')
        other.click(f'[data-save="{b}"]')
        other.click(f'[data-save="{c}"]')
        p.wait_for_selector(f'[data-save="{c}"][aria-pressed=true]')
        p.click('#toastUndo')
        other.wait_for_selector(f'[data-save="{a}"][aria-pressed=true]')
        self.assertEqual(p.evaluate('JSON.parse(localStorage.lyrito_tasks)'), [a, c])

    def test_bookmark_undo(self):
        p = self.page
        p.click('#scenes [data-mode=office]')
        buttons = p.locator('[data-save]')
        order = buttons.evaluate_all("els=>els.slice(0,2).map(el=>el.dataset.save)")
        for idx in range(2):
            buttons.nth(idx).click()
        p.click('#scenes [data-mode=savedItems]')
        def visible_order():
            return buttons.evaluate_all("els=>els.map(el=>el.dataset.save)")
        self.assertEqual(visible_order(), order[::-1])
        buttons.first.click()
        self.assertEqual(visible_order(), order[:1])
        p.click('#toastUndo svg')
        self.assertEqual(visible_order(), order[::-1])
        buttons.last.click()
        buttons.first.click()
        self.assertEqual(visible_order(), [])
        p.click('#toastUndo')
        self.assertEqual(visible_order(), order[1:])
        p.reload()
        p.click('#scenes [data-mode=savedItems]')
        self.assertEqual(visible_order(), order[1:])
        p.evaluate("() => {Storage.prototype.setItem=()=>{throw Error('quota')}}")
        buttons.first.click()
        self.assertIn('无法保存收藏', p.inner_text('#toastMsg'))
        self.assertFalse(p.is_visible('#toastUndo'))
        self.assertEqual(visible_order(), order[1:])

    def test_small_screen_instructions_visible(self):
        p = self.page
        p.set_viewport_size(dict(width=320, height=568))
        p.click('#settingsBtn')
        p.check('#largeText')
        p.click('#settingsSaveBtn')
        p.fill('#q', '家长群')
        p.locator('.task').first.click()
        self.assertTrue(p.locator('#taskInstruction').evaluate('el=>el.scrollHeight <= el.clientHeight'))
        p.locator('#taskInput').evaluate("el=>el.style.height='500px'")
        p.click('#taskClose')
        p.locator('.task').first.click()
        self.assertLessEqual(p.locator('#taskInput').bounding_box()['height'], 250)

    def test_task_header_stays_put(self):
        p = self.page
        for width, height in [(375, 667), (900, 640), (1220, 820), (1920, 1080)]:
            p.set_viewport_size(dict(width=width, height=height))
            p.locator('.task').first.click()
            y = p.locator('#taskClose').bounding_box()['y']
            for selector in ['#fillExample', '#adjustReply', '#replyList', '#taskCopy', '#chatToggle', '#followToggle']:
                p.click(selector)
                self.assertAlmostEqual(p.locator('#taskClose').bounding_box()['y'], y, delta=1)
            p.click('#taskClose')

    def test_chat_shortcuts(self):
        p = self.page
        p.locator('.task').first.click()
        self.assertTrue(p.is_hidden('#openChat'))
        p.fill('#taskInput', '只留在剪贴板的测试文字')
        p.click('#taskCopy')
        p.click('#chatToggle')
        # Capture the outgoing request and serve an empty page locally.
        requests = []
        def capture(route):
            requests.append((route.request.url, route.request.headers.get("referer")))
            route.fulfill(status=200, content_type="text/html", body="<title>ok</title>")
        p.context.route("https://**", capture)
        for button, url in [("doubao","https://www.doubao.com/chat/"),
                            ("deepseek","https://chat.deepseek.com/"),
                            ("yuanbao","https://yuanbao.tencent.com/")]:
            with p.expect_popup() as popup:
                p.click("#" + button)
            self.assertEqual((url, None), requests[-1])
            self.assertTrue(popup.value.evaluate("window.opener === null"))
            popup.value.close()
        self.assertEqual(3, len(requests))
        p.click('#followToggle')
        p.click('#followCopy')
        self.assertTrue(p.is_hidden('#openChat'))
        self.assertIn('刚才', p.inner_text('#taskHint'))
        p.fill('#taskInput', '改过了')
        self.assertTrue(p.is_hidden('#openChat'))

    def test_store_repository_labels(self):
        p = self.page
        p.evaluate("""() => {
          const repo_url = 'https://github.com/github/github-mcp-server/tree/'+'a'.repeat(40)+'/agent-plugin';
          const version_digest = 'b'.repeat(64);
          items = [{...testCards[0],repo_url,version_digest,provenance:{
            url:repo_url,sha256:version_digest,owner_id:9919,approved:[942771284,9919,true],repository_id:942771284,official:true}}];
          renderStore();
        }""")
        card = p.locator('[data-plugin]').first
        self.assertIn('官方仓库', card.inner_text())
        card.locator('.desc').click()
        self.assertIn('未验证个人作者身份', p.inner_text('#pluginFacts'))

    def test_store_github_review(self):
        p = self.page
        p.evaluate("""async () => {
          window.calls = [];
          window.__TAURI__ = {core:{invoke:async (name,args)=>{
            calls.push([name,args]);
            if(name==='github_begin') return {id:1,code:'ABCD',interval:0.01,expires:10};
            if(name==='github_poll') return {login:'ada'};
          }}};
          await shop('ghAuth').onclick();
          items=[testCards[0]];
          renderStore();
        }""")
        self.assertEqual(p.evaluate("calls.map(c=>c[0])"), ['github_begin','github_open','github_poll'])
        p.locator('[data-plugin]').first.locator('.desc').click()
        p.locator('#ghStars button').nth(3).click()
        p.fill('#ghText','good')
        p.click('#ghSend')
        self.assertEqual(p.evaluate("calls.at(-1)"), ['github_review', p.evaluate(
            "({slug:items[0].slug,digest:items[0].version_digest,stars:4,text:'good'})")])
        p.evaluate("shop('ghAuth').onclick()")
        self.assertEqual(p.evaluate("calls.at(-1)[0]"), 'github_logout')

    def test_store_plugin_details(self):
        p = self.page
        p.evaluate("""() => {
          items = [{...testCards[0],author:'Ada',version_digest:'abc',
            repo_url:'https://github.com/team/tool',feedback_events:20,pass_rate:1}];
          Storefront.setRatings({[items[0].slug+':abc']:{score:4.5,weight:20,count:20,comments:[{login:'alice',text:'<b>ok</b>',stars:5}]}});
          renderStore();
        }""")
        card = p.locator('[data-plugin]').first
        self.assertTrue(card.locator('.credit').is_visible())
        self.assertIn('Ada',card.inner_text())
        self.assertIn('来源未核实',card.inner_text())
        self.assertIn('4.5 / 5',card.inner_text())
        card.locator('.desc').click()
        self.assertIn('github.com/team/tool',p.inner_text('#pluginFacts'))
        self.assertFalse(p.locator('#ghForm').is_visible())
        self.assertTrue(p.locator('#ghComments').is_visible())
        self.assertIn('<b>ok</b>',p.inner_text('#ghComments'))
        self.assertIn('20 人评分',p.inner_text('#pluginFacts'))
        links = p.locator('#pluginDialog .supportLinks a').evaluate_all('(els) => els.map(a => a.href)')
        self.assertEqual(links, ['https://github.com/SerialNumber9/Lyrito-Registry/issues/new?template=tool.yml', 'https://github.com/SerialNumber9/Lyrito-Registry/security/advisories/new', 'https://serialnumber9.github.io/Lyrito-Registry/'])
        self.assertTrue(p.locator('#pluginDialog .supportLinks a').first.inner_text())
        self.assertEqual(p.locator('#pageSettings [data-i18n="appIssue"]').get_attribute('href'),
                         'https://github.com/SerialNumber9/Lyrito/issues/new/choose')
        p.keyboard.press('Escape')
        card.locator('.pluginTitle').press('Enter')
        p.click('#pluginClose')
        card.locator('[data-save]').click()
        self.assertFalse(p.is_visible('#pluginDialog'))

    def test_store_offline(self):
        from marketing.preview import build
        with tempfile.TemporaryDirectory() as d:
            html = Path(d) / "Lyrito.html"
            build(html)
            p = self.page
            p.context.set_offline(True)
            p.goto(html.as_uri())
            p.wait_for_selector('.card')
            self.assertGreater(p.locator('.card').count(), 8)
            self.assertNotIn('Lyrito', p.locator('.credit').first.inner_text())
            card = p.locator('[data-plugin]').first
            self.assertTrue(card.locator('.credit').inner_text())
            card.locator('.desc').click()
            self.assertIn('github.com/', p.inner_text('#pluginDialog'))
            p.click('#pluginClose')
            self.assertIn('暂无评分', p.locator('.rating').first.inner_text())
            self.assertEqual(p.locator('[data-install]:enabled').count(), 0)

    def test_store_desktop_install(self):
        p = self.page
        p.add_init_script("""window.calls = []
        window.__TAURI__ = {core:{invoke:async(key,args)=>{
          if(key==='cmd_detect_local_agents') return {agents:[{id:'claude_code',
            name:'Claude Code',detected:true,supported_formats:['skill_md','agent_plugin_v1','mcp_json']}]}
          if(key==='cmd_search_plugins') return {items:testCards.filter(t=>t.format_type==="mcp_json").map(t=>({...t,version_digest:'abc'}))}
          if(key==='cmd_install_plugin_for_agent'){
            calls.push(args)
            return {...args,agent_name:'Claude Code',merged_mcp_config:'config'}
          }
          return {items:[],entries:{}}
        }}}""")
        p.reload()
        self.assertEqual(p.input_value("#targetAgent"), "")
        p.select_option("#targetAgent", "claude_code")
        card = p.locator('[data-plugin="azure-cost"]').first
        card.locator('.desc').click()
        self.assertTrue(p.is_visible('#pluginDialog'))
        p.click('#pluginClose')
        install = card.locator('[data-install]')
        install.hover()
        before = install.bounding_box()
        card.locator('[data-command]').click()
        self.assertFalse(p.is_visible('#pluginDialog'))
        self.assertEqual(before, install.bounding_box())
        self.assertIn('lyrito install azure-cost',card.locator('.cmd').inner_text())
        self.assertGreaterEqual(card.locator('.cmd').bounding_box()['y'],before['y'] + before['height'])
        card.locator('[data-command]').click()
        p.click('[data-install="azure-cost"]')
        p.click('#remoteCancel')
        self.assertEqual(p.evaluate('calls'), [])
        p.click('[data-install="azure-cost"]')
        p.click('#remoteInstall')
        p.wait_for_selector('#postInstallMsg:visible')
        self.assertIn('重启 Claude Code', p.inner_text('#postInstallMsg'))
        call, = p.evaluate('calls')
        self.assertEqual((call['slug'],call['agentId'],call['digest']),('azure-cost','claude_code','abc'))
        self.assertFalse(call['allowBlocked'])

    def test_store_default(self):
        p = self.page
        p.wait_for_selector('[data-plugin]')
        self.assertGreater(p.locator('[data-plugin]').count(), 8)
        self.assertFalse(p.locator('.task').count())
        p.fill('#q', 'issue-backlog-triage')
        p.press('#q','Enter')
        credit = p.locator('[data-plugin="issue-backlog-triage"] .credit').first
        self.assertIn('github', credit.inner_text().lower())

    def test_private_copy(self):
        p = self.page
        p.locator('.task').first.click()
        self.assertFalse(p.is_visible('#protectRow'))
        p.fill('#taskInput', '手机 138 0000 0000')
        p.fill('#taskInstruction', '发给 a@example.org')
        self.assertTrue(p.is_checked('#protectCopy'))
        self.assertIn('2', p.inner_text('#protectLabel'))
        p.click('#maskedToggle')
        masked = p.inner_text('#maskedText')
        self.assertIn('[邮箱]', masked)
        self.assertNotIn('138', masked)
        p.click('#taskCopy')
        self.assertEqual(p.evaluate('window.lastCopy'), '发给 [邮箱]\n\n我的材料：手机 [手机号]')
        self.assertIn('138', p.input_value('#taskInput'))
        self.assertEqual(masked, p.evaluate('window.lastCopy'))
        p.uncheck('#protectCopy')
        self.assertTrue(p.is_hidden('#maskedPreview'))
        self.assertEqual('', p.text_content('#maskedText'))
        self.assertIn('取消隐藏', p.inner_text('#taskHint'))
        p.keyboard.press('Control+Enter')
        self.assertIn('138', p.evaluate('window.lastCopy'))
        p.fill('#taskInput', '手机 13800000000')
        self.assertTrue(p.is_checked('#protectCopy'))
        p.evaluate("() => {navigator.clipboard.writeText=async()=>{throw Error('denied')}}")
        p.click('#taskCopy')
        self.assertNotIn('138', p.input_value('#manualText'))
        self.assertNotIn('@', p.input_value('#manualText'))
        self.assertTrue(p.is_visible('#followUp'))
        p.click('#followToggle')
        p.click('#followCopy')
        self.assertTrue(p.is_visible('#followStatus'))
        self.assertTrue(p.is_hidden('#manualText'))
        self.assertIn('追问', p.inner_text('#taskHint'))
        self.assertEqual(p.inner_text('#followText'), p.evaluate('window.getSelection().toString()'))
        p.click('#taskCopy')
        self.assertTrue(p.is_hidden('#followStatus'))
        self.assertTrue(p.is_visible('#manualText'))
        self.assertTrue(p.locator('#manualText').evaluate('e=>e.selectionStart===0 && e.selectionEnd===e.value.length'))
        p.fill('#taskInput', '新内容')
        self.assertTrue(p.is_hidden('#followUp'))
        self.assertEqual(p.input_value('#manualText'), '')

    def test_reply_styles_insert_visible_editable_lines(self):
        p = self.page
        p.fill("#q", "晚餐")
        p.click("[data-task=food]")
        self.assertFalse(p.is_visible("#replyOptions"))
        initial = p.input_value("#taskInstruction")
        p.click("#adjustReply")
        self.assertEqual(p.locator("#replyOptions button svg").count(), 4)
        p.click("#replyBrief")
        p.click("#replyList")
        self.assertIn("请分条", p.input_value("#taskInstruction"))
        p.click("#replyList")
        p.click("#replyBrief")
        self.assertEqual(p.input_value("#taskInstruction"), initial)
        p.fill("#taskInstruction", "")
        p.click("#replyAsk")
        phrase = p.get_attribute("#replyAsk", "title")
        self.assertEqual(p.input_value("#taskInstruction"), phrase)
        p.fill("#taskInstruction", phrase + " 只问一个问题。")
        self.assertEqual(p.get_attribute("#replyAsk", "aria-pressed"), "false")
        p.click("#replyPlain")
        p.click("#adjustReply")
        p.click("#fillExample")
        self.assertFalse(p.is_visible("#sampleResult"))
        p.click("#taskCopy")
        self.assertTrue(p.evaluate("lastCopy").startswith(phrase + " 只问一个问题。"))
        self.assertIn("日常用语", p.evaluate("lastCopy"))
        p.click("#taskClose")
        p.click("[data-task=food]")
        self.assertEqual(p.input_value("#taskInstruction"), initial)
        self.assertFalse(p.is_visible("#replyOptions"))
        self.assertEqual(p.locator('#replyOptions [aria-pressed=true]').count(), 0)

    def test_copy_hint_matches_actual_material(self):
        p = self.page
        p.fill("#q","家长群")
        p.locator(".task").first.click()
        placeholder = p.get_attribute("#taskInput", "placeholder")
        self.assertTrue(placeholder.startswith("例如："))
        self.assertIn("只会复制要求", p.inner_text("#taskHint"))
        p.click("#taskCopy")
        self.assertEqual(p.evaluate("lastCopy"), p.input_value("#taskInstruction"))
        p.click("#fillExample")
        self.assertIn("要求和示例", p.inner_text("#taskHint"))
        p.click("#taskCopy")
        self.assertIn("+V", p.inner_text("#taskHint"))
        self.assertTrue(p.evaluate("lastCopy").endswith("我的材料：" + placeholder[3:]))
        p.fill("#taskInstruction","")
        self.assertIn("只会复制你填的材料", p.inner_text("#taskHint"))
        p.click("#taskCopy")
        self.assertEqual(p.evaluate("lastCopy"), placeholder[3:])
        p.fill("#taskInput","")
        self.assertTrue(p.is_disabled("#taskCopy"))

    def test_copy_and_edit(self):
        p = self.page
        p.fill('#q', '小红书')
        p.locator('.task').first.click()
        self.assertEqual(p.evaluate("document.activeElement.id"), 'taskInput')
        p.fill('#taskInput', '测试材料')
        p.keyboard.press('Control+Enter')
        self.assertIn('我的材料：测试材料', p.evaluate("window.lastCopy"))
        p.fill('#taskInput', '修改后')
        p.keyboard.press('Escape')
        p.click('#keepEditing')
        self.assertEqual(p.input_value('#taskInput'), '修改后')
        p.click('#taskClose')
        p.click('#discard')
        p.locator('.task').first.click()
        self.assertEqual(p.input_value('#taskInput'), '')

    def test_touch_example_and_follow_up(self):
        p = self.browser.new_page(locale="zh-CN", has_touch=True, is_mobile=True,
                                  viewport={"width": 360, "height": 540})
        self.addCleanup(p.close)
        p.add_init_script("Object.defineProperty(navigator,'clipboard',{value:{writeText:async()=>{}}})")
        p.set_default_timeout(4000)
        p.route(self.url + '/', self.legacy_route)
        p.goto(self.url)
        p.fill('#q', '家长群')
        p.locator('.task').first.tap()
        self.assertEqual(p.evaluate('document.activeElement.id'), 'taskClose')
        p.tap('#fillExample')
        self.assertNotEqual(p.evaluate('document.activeElement.id'), 'taskInput')
        for toggle, content in [('#sampleToggle', '#previewText'), ('#followToggle', '#followCopy')]:
            p.tap(toggle)
            p.wait_for_function("""selector=>{
              const e=document.querySelector(selector), r=e.getBoundingClientRect();
              return r.width && document.elementFromPoint(r.left+8,r.bottom-3)?.closest(selector);
            }""", arg=content)
            self.assertLess(p.locator('#taskClose').bounding_box()['y'], 96)
            if toggle == '#sampleToggle':
                p.tap('#taskCopy')
                self.assertIn('长按', p.inner_text('#taskHint'))
        p.tap('#taskClose')
        p.locator('.task').first.tap()
        self.assertEqual(p.eval_on_selector('#taskDialog .modal','el=>el.scrollTop'), 0)

    def test_sample_only_for_original_example(self):
        p = self.page
        p.locator('.task').first.click()
        self.assertTrue(p.is_hidden('#sampleResult'))
        p.click('#fillExample')
        p.click('#sampleResult summary')
        self.assertTrue(p.inner_text('#previewText'))
        p.fill('#taskInput', '自己的内容')
        self.assertTrue(p.is_hidden('#sampleResult'))
        p.fill('#taskInput', '')
        p.fill('#taskInstruction', '改写要求')
        p.click('#fillExample')
        self.assertTrue(p.is_hidden('#sampleResult'))

    def test_follow_up(self):
        p = self.page
        p.locator('.task').first.click()
        self.assertTrue(p.is_hidden('#followUp'))
        p.click('#fillExample')
        p.click('#taskCopy')
        original = p.evaluate("lastCopy")
        p.click('#followUp summary')
        self.assertEqual(original, p.evaluate("lastCopy"))
        p.click('#followCopy')
        self.assertEqual(p.inner_text('#followText'), p.evaluate("lastCopy"))
        p.click('#taskCopy')
        self.assertEqual(original, p.evaluate("lastCopy"))
        p.evaluate("() => {navigator.clipboard.writeText=async()=>{throw Error('denied')}}")
        p.click('#followUp summary')
        p.click('#followCopy')
        self.assertEqual(p.inner_text('#followText'), p.evaluate("getSelection().toString()"))
        p.fill('#taskInput', '新内容')
        self.assertTrue(p.is_hidden('#followUp'))
        p.click('#taskClose')
        p.click('#discard')
        p.locator('.task').first.click()
        self.assertTrue(p.is_hidden('#followUp'))

    def test_starters_do_not_count_as_results(self):
        p = self.page
        p.fill('#q', '这里没有匹配项')
        self.assertEqual(p.locator('#catalogGrid .task').count(), 0)
        self.assertEqual(p.locator('#relatedList [data-task]').count(), 3)
        p.click('#relatedList [data-task=weekly]')
        p.keyboard.press('Escape')
        self.assertEqual(p.input_value('#q'), '这里没有匹配项')
        p.click('#scenes [data-mode=savedItems]')
        p.click('#relatedList [data-task=group]')
        p.click('#taskBookmark [data-save]')
        p.keyboard.press('Escape')
        self.assertTrue(p.is_visible('#catalogGrid [data-task=group]'))
        self.assertTrue(p.is_hidden('#relatedTasks'))
        p.click('#catalogGrid [data-task=group]')
        p.click('#taskBookmark [data-save]')
        p.keyboard.press('Escape')
        self.assertTrue(p.is_visible('#relatedTasks'))
        self.assertTrue(p.is_hidden('#catalogGrid .task'))

    def test_related_actions(self):
        p = self.page
        p.fill('#q', '周报')
        p.click('#relatedList [data-task="slides"]')
        self.assertIn('PPT', p.inner_text('#taskTitle'))
        p.keyboard.press('Escape')
        self.assertEqual(p.input_value('#q'), '周报')
        self.assertEqual(p.evaluate("document.activeElement.dataset.task"), 'slides')
        p.click('#resetBtn')
        self.assertTrue(p.is_hidden('#relatedTasks'))

    def test_exit_guard(self):
        p = self.page
        def protected():
            return p.evaluate("""() => !window.dispatchEvent(
                new Event("beforeunload", {cancelable:true}))""")
        p.locator('.task').first.click()
        self.assertFalse(protected())
        p.click('#fillExample')
        self.assertFalse(protected())
        p.fill('#taskInput', '需要保留的材料')
        self.assertTrue(protected())
        p.click('#taskCopy')
        self.assertFalse(protected())
        p.fill('#taskInput', '继续修改')
        self.assertTrue(protected())
        p.click('#taskClose')
        p.keyboard.press('Escape')
        self.assertEqual(p.input_value('#taskInput'), '继续修改')
        self.assertTrue(protected())
        p.click('#taskClose')
        p.click('#discard')
        self.assertFalse(protected())

    def test_manual_copy(self):
        p = self.page
        p.evaluate("() => {navigator.clipboard.writeText=async()=>{throw Error('denied')}}")
        p.locator('.task').first.click()
        p.click('#fillExample')
        self.assertIn('清除示例', p.inner_text('#fillExample'))
        p.click('#fillExample')
        self.assertEqual(p.input_value('#taskInput'), '')
        p.click('#fillExample')
        p.fill('#taskInput', p.input_value('#taskInput') + ' 编辑')
        edited = p.input_value('#taskInput')
        p.click('#fillExample')
        self.assertTrue(p.is_visible('#exampleReference'))
        self.assertEqual(edited, p.input_value('#taskInput'))
        p.fill('#taskInput', '自己的材料')
        self.assertTrue(p.is_visible('#exampleReference'))
        p.click('#fillExample')
        self.assertTrue(p.is_hidden('#exampleReference'))
        p.click('#taskCopy')
        self.assertTrue(p.is_visible('#manualText'))
        self.assertIn(p.input_value('#taskInput'), p.input_value('#manualText'))
        self.assertNotIn(edited[:-3], p.input_value('#manualText'))
        p.click('#taskClose')
        p.click('#discard')
        p.locator('.task').last.click()
        self.assertEqual(p.input_value('#manualText'), '')

    def test_store_shuffle_again(self):
        p = self.page
        self.assertFalse(p.is_visible('#reshuffle'))
        p.click('#browseModes [data-mode=shuffle]')
        def slugs():
            return p.locator('#catalogGrid .card').evaluate_all("cards => cards.map(c => c.dataset.plugin)")
        before = slugs()
        self.assertEqual(len(before), 12)
        p.click('#reshuffle')
        self.assertTrue(set(before).isdisjoint(slugs()))
        p.click('#moreItems')
        self.assertEqual(len(set(slugs())), 24)
        p.click('#browseModes [data-mode=catalogTitle]')
        self.assertFalse(p.is_visible('#reshuffle'))

    def test_install_and_feedback_in_flight(self):
        p = self.page
        p.click('#settingsBtn')
        p.check('#proMode')
        p.click('#settingsSaveBtn')
        self.assertEqual(p.input_value("#targetAgent"), "")
        p.select_option("#targetAgent", index=1)
        p.click('#browseModes [data-mode=catalogTitle]')
        p.evaluate("""() => {
          window.installs = []
          backendInstall = args => new Promise(resolve => {
            installs.push(args)
            window.finish = () => resolve({...args,agent_name:'Demo',installed_dir:'test'})
          })
          backendFeedback = () => new Promise((resolve,reject) => {
            window.failVote = () => reject(new Error('offline'))
            window.finishVote = () => resolve({weight:1})
          })
        }""")
        button = p.locator('[data-install]:enabled').first
        slug = button.get_attribute('data-install')
        install = p.locator(f'[data-install="{slug}"]').first
        button.click()
        self.assertTrue(install.is_disabled())
        self.assertIn('安装中', install.inner_text())
        p.evaluate('renderStore()')
        self.assertTrue(install.is_disabled())
        p.evaluate('() => {oneClickInstall(installs[0].slug,installs[0].digest); finish()}')
        self.assertEqual(1, p.evaluate('installs.length'))
        self.assertTrue(install.is_enabled())
        p.click('#quickPassBtn')
        self.assertTrue(p.is_disabled('#quickFailBtn'))
        p.evaluate('failVote()')
        self.assertTrue(p.is_visible('#quickFailBtn'))
        p.click('#quickFailBtn')
        p.evaluate('finishVote()')
        p.wait_for_selector('#postInstallFeedback', state='hidden')

    def test_notifications_leave_controls_clear(self):
        p = self.page
        p.evaluate("""() => {
            document.documentElement.classList.add("large-text");
            document.querySelector('#backTop').hidden = false;
            document.querySelector('#winControls').style.display = 'flex';
            showToast('设置已保存');
        }""")
        self.assertEqual(p.locator('#toast').evaluate("el=>getComputedStyle(el).pointerEvents"), "none")
        p.evaluate("showToast('已从收藏中移除',()=>{})")
        notice = p.locator('#toast').bounding_box()
        header = p.locator('.topbar').bounding_box()
        self.assertLessEqual(notice['y'] + notice['height'], header['height'])
        self.assertLess(notice['x'] + notice['width'], p.locator('#backTop').bounding_box()['x'])
        p.click('#toastUndo')

    def test_store_action_alignment(self):
        p = self.page
        for lang in ("zh-CN", "en"):
            p.click("#settingsBtn")
            p.check("#proMode")
            p.select_option("#settingLang", lang)
            p.click("#settingsSaveBtn")
            p.wait_for_selector("#featuredSlots .actions")
            for large in (True, False):
                p.evaluate("large => document.documentElement.classList.toggle('large-text',large)", large)
                for width in (900, 961, 1024, 1220, 1320, 1440, 1920):
                    p.set_viewport_size(dict(width=width,height=640))
                    errors = p.locator(".actions").evaluate_all("""rows => rows.flatMap(row => {
                        const centers = Array.from(row.children, b => b.offsetTop + b.offsetHeight/2);
                        return Math.max(...centers)-Math.min(...centers) > 2 ? [row.clientWidth] : [];
                    })""")
                    self.assertFalse(errors, (lang,large,width,errors))
                self.assertTrue(p.locator("[data-feedback]").first.get_attribute("aria-label"))

    def test_command_controls(self):
        p = self.page
        p.click('#settingsBtn')
        p.check('#proMode')
        p.click('#settingsSaveBtn')
        self.assertEqual(p.input_value("#targetAgent"), "")
        p.select_option("#targetAgent", index=1)
        p.click('#browseModes [data-mode=catalogTitle] svg')
        card = p.locator('.card:has([data-command]:enabled)').first
        install = card.locator('[data-install]')
        for width in (900, 1220):
            p.set_viewport_size({"width": width, "height": 820})
            # The catalog can replace the card while loading. Retry through the locator.
            install.hover()
            install.wait_for(state="visible")
            before = install.bounding_box()
            card.locator('[data-command] svg').click()
            self.assertEqual(before, install.bounding_box())
            code = card.locator('.cmd code')
            self.assertTrue(code.is_visible())
            self.assertGreaterEqual(code.bounding_box()['y'], before['y'] + before['height'])
            card.locator('[data-copy-command] svg').click()
            self.assertEqual(p.evaluate('window.lastCopy'), code.inner_text())
            self.assertIn('lyrito install ', code.inner_text())
            self.assertIn(' --digest ' + install.get_attribute('data-digest') + ' ', code.inner_text())
            card.locator('[data-command]').click()
            self.assertFalse(code.is_visible())
        p.evaluate("() => {navigator.clipboard.writeText=async()=>{throw Error('denied')}}")
        card.locator('[data-command]').click()
        card.locator('[data-copy-command]').click()
        self.assertEqual(p.evaluate('window.getSelection().toString()'), code.inner_text())

    def test_topic_icons_and_keyboard(self):
        p = self.page
        p.set_viewport_size(dict(width=900, height=640))
        p.click('#settingsBtn')
        p.check('#proMode')
        p.click('#settingsSaveBtn')
        p.wait_for_selector('#topics svg')
        self.assertRegex(p.locator('#featuredSlots').inner_text(), r'[SPM][012] · ')
        self.assertEqual(p.locator('#browseModes button').evaluate_all(
            'els=>new Set(els.map(el=>el.offsetTop)).size'), 1)
        for button in p.locator('#topics button').all():
            button.locator('svg').click()
            self.assertEqual(button.get_attribute('aria-pressed'), 'true')
            self.assertTrue(button.evaluate('el=>document.activeElement===el'))
            p.keyboard.press('Enter')
            self.assertEqual(button.get_attribute('aria-pressed'), 'false')
        p.click('#browseModes [data-mode=savedItems] svg')
        self.assertEqual(p.evaluate('document.activeElement.dataset.mode'), 'savedItems')

    def test_late_clipboard_response(self):
        p = self.page
        p.evaluate("() => {navigator.clipboard.writeText=()=>new Promise((_,reject)=>window.rejectCopy=reject)}")
        p.locator('.task').first.click()
        p.fill('#taskInput', '第一份材料')
        p.click('#taskCopy')
        p.click('#taskClose')
        p.click('#discard')
        p.locator('.task').last.click()
        p.evaluate('window.rejectCopy()')
        self.assertFalse(p.is_visible('#manualText'))
        self.assertEqual(p.input_value('#manualText'), '')
        self.assertTrue(p.is_enabled('#taskCopy'))

    def test_search_result_keyboard(self):
        p = self.page
        p.fill('#q', '周报')
        self.assertIn('1 个模板', p.inner_text('#feedNote'))
        p.dispatch_event('#q', 'keydown', dict(key='Enter', isComposing=True))
        self.assertFalse(p.is_visible('#taskDialog'))
        p.press('#q', 'Enter')
        self.assertIn('周报', p.inner_text('#taskTitle'))
        p.keyboard.press('Escape')
        self.assertEqual('q', p.evaluate('document.activeElement.id'))
        p.fill('#q', '办公')
        self.assertGreater(p.locator('.task').count(), 1)
        p.press('#q', 'Enter')
        self.assertTrue(p.locator('.task footer button').first.evaluate('el=>el===document.activeElement'))
        p.keyboard.press('Enter')
        self.assertTrue(p.is_visible('#taskDialog'))

    def test_search_composition_and_navigation(self):
        p = self.page
        p.click('#scenes [data-mode=office]')
        self.assertEqual(p.locator('.task').count(), 6)
        p.keyboard.press('Control+k')
        self.assertEqual(p.evaluate('document.activeElement.id'), 'q')
        p.eval_on_selector('#q', """el => {
            el.value='lvyou';
            el.dispatchEvent(new InputEvent('input',{isComposing:true}));
        }""")
        self.assertEqual(p.locator('.task').count(), 6)
        p.eval_on_selector('#q', """el => {
            el.value='我要去杭州旅游';
            el.dispatchEvent(new CompositionEvent('compositionend'));
        }""")
        self.assertEqual(p.locator('.task').count(), 1)
        p.locator('.task').first.click()
        p.keyboard.press('Control+k')
        self.assertEqual(p.evaluate('document.activeElement.id'), 'taskInput')
        p.keyboard.press('Escape')
        p.click('#resetBtn')
        self.assertEqual(p.evaluate('document.activeElement.id'), 'q')
        self.assertEqual(p.get_attribute('#scenes [data-mode=office]', 'aria-pressed'), 'true')
        self.assertEqual(p.locator('.task').count(), 6)
        p.fill('#q', '不存在的模板')
        self.assertFalse(p.is_visible('.task'))
        p.keyboard.press('Escape')
        self.assertEqual(p.locator('.task').count(), 6)
        p.click('#scenes [data-mode=discover]')
        for _ in range(6):
            if not p.is_visible('#moreItems'):
                break
            p.click('#moreItems')
        self.assertEqual(p.locator('.task').count(), 30)
        self.assertFalse(p.is_visible('#moreItems'))

    def test_narrow_layout(self):
        p = self.page
        for width in (320, 390, 768, 800):
            p.set_viewport_size(dict(width=width, height=568))
            p.click('#scenes [data-mode=shop]')
            active = p.locator('#scenes [aria-pressed=true]').bounding_box()
            settings = p.locator('#settingsBtn').bounding_box()
            shuffle = p.locator('#scenes [data-mode=shuffle]').bounding_box()
            self.assertLessEqual(shuffle['x'] + shuffle['width'], settings['x'])
            self.assertGreaterEqual(active['y'], settings['y'] + settings['height'])
            self.assertLessEqual(active['x'] + active['width'], width)
            self.assertEqual(p.locator('#scenes button').evaluate_all(
                'els=>new Set(els.map(el=>el.offsetTop)).size'), 2)
            self.assertLess(active['y'], p.locator('#q').bounding_box()['y'])
            self.assertLess(abs(p.locator('#q').bounding_box()['y'] - p.locator('#searchBtn').bounding_box()['y']), 6)
            p.locator('.task').first.click()
            p.fill('#taskInput', '今天的材料')
            p.click('#taskClose')
            self.assertGreater(p.locator('#discardRow p').bounding_box()['width'], 140)
            self.assertTrue(p.evaluate("document.querySelector('#taskDialog .modal').scrollWidth <= document.querySelector('#taskDialog .modal').clientWidth"))
            p.click('#discard')
            self.assertTrue(p.evaluate('document.body.scrollWidth <= innerWidth'))
