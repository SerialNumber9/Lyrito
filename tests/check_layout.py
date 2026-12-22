"""Manual release check of each prompt in both locales. Requires Playwright and the selected browser."""
import argparse
from pathlib import Path
from shutil import copytree
from tempfile import TemporaryDirectory
from playwright.sync_api import sync_playwright

SIZES = [(320,568),(375,667),(390,844),(520,740),(521,740),(667,375),
         (768,1024),(800,600),(801,600),(900,640),(1220,820),(1440,900)]
WEB = Path(__file__).resolve().parents[1] / "web"

def check(page):
    return page.evaluate("""() => {
        const errors = [];
        const root = document.documentElement;
        if (root.scrollWidth > root.clientWidth) errors.push('viewport');
        for (const el of document.querySelectorAll('dialog[open],dialog[open] .modal,button,.task,.task-row,.sec-head,.search-shell')) {
            if (!el.clientWidth) continue;
            if (el.scrollWidth > el.clientWidth + 2)
                errors.push((el.id || el.className) + ' +' + (el.scrollWidth-el.clientWidth));
        }
        return errors;
    }""")

def exercise(page, url, width, height, touch=False, manual=False):
    def selected():
        if not manual:
            return page.evaluate("lastCopy")
        return page.locator("#manualText").evaluate("""area => {
            if (area.hidden || document.activeElement !== area || area.selectionStart !== 0 ||
                area.selectionEnd !== area.value.length) throw Error('Incomplete manual selection');
            return area.value;
        }""")

    def activate(selector):
        target = page.locator(selector) if isinstance(selector, str) else selector
        target.tap() if touch else target.click()

    page.set_viewport_size(dict(width=width,height=height))
    page.goto(url)
    page.wait_for_selector(".task")
    activate("#moreItems")
    issues = set(check(page))
    tasks = page.locator(".task")
    assert tasks.count() == page.evaluate("Daybook.catalog(false).length")
    for task in tasks.all():
        slug = task.get_attribute("data-task")
        activate(task.locator("footer button"))
        if touch:
            assert page.evaluate("document.activeElement.id") != "taskInput", slug
        activate("#fillExample")
        sample = page.input_value("#taskInput")
        assert sample and page.get_attribute("#taskInput","placeholder").endswith(sample)
        activate("#sampleResult summary")
        assert page.inner_text("#previewText").strip(), slug
        issues.update(check(page))
        if slug in ("food", "inquiry", "weekly"):
            activate("#adjustReply")
            activate("#replyBrief")
            activate("#replyAsk")
            assert page.input_value("#taskInstruction").endswith(page.get_attribute("#replyAsk", "title"))
            issues.update(check(page))
        activate("#taskCopy")
        assert page.is_hidden("#sampleResult")
        assert selected().endswith(sample), slug
        if slug in ("food", "inquiry", "weekly"):
            activate("#chatToggle")
            assert page.is_visible("#doubao")
            issues.update(check(page))
        activate("#followUp summary")
        issues.update(check(page))
        activate("#followCopy")
        assert page.inner_text("#followText") == page.evaluate("getSelection().toString()" if manual else "lastCopy"), slug
        if manual:
            assert page.is_hidden("#manualText")
            assert page.is_visible("#followStatus")
            issues.update(check(page))
        if slug == "inquiry":
            page.fill("#taskInput", "a@example.org " * 30)
            activate("#fillExample")
            assert page.is_visible("#exampleReference")
            assert page.inner_text("#exampleReference").endswith(sample)
            assert page.input_value("#taskInput").startswith("a@example.org")
            issues.update(check(page))
            activate("#fillExample")
            activate("#maskedToggle")
            issues.update(check(page))
            activate("#taskCopy")
            assert "@" not in selected()
        activate("#taskClose")
        if manual and page.is_visible("#discard"):
            activate("#discard")
        assert not page.is_visible("#taskDialog"), slug
    return issues

if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", choices=["chrome","msedge","firefox","webkit"], default="chrome")
    parser.add_argument("--large", action="store_true")
    parser.add_argument("--touch", action="store_true", help="Tap through the standalone HTML in a touch-enabled context")
    parser.add_argument("--manual", action="store_true", help="Simulate denied clipboard access and verify manual selection")
    args = parser.parse_args()
    engine = args.engine
    failed = False
    with TemporaryDirectory() as temp, sync_playwright() as pw:
        if args.touch:
            import sys
            sys.path.insert(0, str(WEB.parent))
            from marketing.preview import build
            html = Path(temp) / "Lyrito.html"
            build(html)
            url = html.as_uri()
        else:
            url = (copytree(WEB, Path(temp) / "web") / "index.html").as_uri()
        if engine in ("chrome", "msedge"):
            browser = pw.chromium.launch(channel=engine)
        else:
            browser = getattr(pw,engine).launch()
        for locale in ["en-US","zh-CN"]:
            for theme in ["dark","light"]:
                p = browser.new_page(locale=locale, color_scheme=theme, has_touch=args.touch,
                                     is_mobile=args.touch and engine != "firefox")
                exceptions = []
                p.on("pageerror", lambda error: exceptions.append(str(error)))
                p.set_default_timeout(10000)
                writer = "throw Error('denied')" if args.manual else "window.lastCopy=text"
                p.add_init_script("Object.defineProperty(navigator,'clipboard',{value:{writeText:async text=>{" + writer + "}}})")
                if args.large:
                    p.add_init_script("localStorage.setItem('lyrito_large_text','1')")
                for size in SIZES:
                    if args.touch and size[0] > 900:
                        continue
                    errors = exercise(p, url, *size, touch=args.touch, manual=args.manual)
                    errors.update(exceptions)
                    exceptions.clear()
                    failed |= bool(errors)
                    print(locale,theme,size,sorted(errors) or "OK",flush=True)
                p.close()
        browser.close()
    raise SystemExit(int(failed))
