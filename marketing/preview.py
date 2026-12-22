"""Build a self-contained, offline edition of the tool storefront."""
from base64 import b64encode
from pathlib import Path

ROOT = Path(__file__).resolve().parent
WEB = ROOT.parent / "web"


def build(destination, *, legacy=False):
    html = (WEB / "index.html").read_text(encoding="utf8")
    icon = b64encode((WEB / "icon.svg").read_bytes()).decode("ascii")
    html = html.replace("./icon.svg", "data:image/svg+xml;base64," + icon)
    html = html.replace('<script src="upstream.js"></script>', '')
    for script in ("storefront.js", "daybook.js"):
        tag = f'<script src="{script}"></script>'
        code = (WEB / script).read_text(encoding="utf8")
        if script == "storefront.js" and not legacy:
            import json, sys
            sys.path.insert(0, str(ROOT.parent))
            from registry.catalog import cards
            data = json.dumps(list(cards()),ensure_ascii=False).replace("<", "\\u003c")
            code += "\nStorefront.upstream.push(..." + data + ");"
        if tag not in html or "</script" in code.lower():
            raise ValueError(f"Cannot inline {script}")
        html = html.replace(tag, f"<script>\n{code}\n</script>")
    # Keep this edition offline even if someone serves it over HTTP.
    html = html.replace('<html ', '<html data-offline ' if legacy else '<html data-preview ')
    html = html.replace('<head>', '''<head>
  <meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; script-src 'unsafe-inline'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">''')
    if "data-offline" not in html or "Content-Security-Policy" not in html:
        raise ValueError("Expected HTML shell missing")
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_text(html, encoding="utf8")


if __name__ == "__main__":
    build(ROOT / "成品" / "Lyrito.html")
