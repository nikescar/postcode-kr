#!/usr/bin/env python3
"""Build release.zip and inject version into web/index.html."""
import re
import zipfile
from datetime import date
from pathlib import Path

import requests

ROOT = Path(__file__).parent.parent
DATA_DIR = ROOT / "data"
WEB_DIR = ROOT / "web"

FLEXSEARCH_URL = "https://cdn.jsdelivr.net/gh/nextapps-de/flexsearch@0.8.2/dist/flexsearch.bundle.min.js"
PAKO_URL       = "https://cdn.jsdelivr.net/npm/pako@2.1.0/dist/pako.min.js"


def fetch(url: str) -> bytes:
    r = requests.get(url, timeout=30)
    r.raise_for_status()
    print(f"  fetched {url.split('/')[-1]} ({len(r.content)//1024}KB)")
    return r.content


def inject_version(html: str) -> str:
    version_file = ROOT / ".last_version"
    v = version_file.read_text().strip() if version_file.exists() else date.today().strftime("%Y%m%d")
    return re.sub(r'const DB_VERSION = "[^"]*"', f'const DB_VERSION = "{v}"', html)


def localize_html(html: str) -> str:
    """Rewrite CDN and GitHub URLs to local relative paths for the zip bundle."""
    html = html.replace(FLEXSEARCH_URL, "./flexsearch.bundle.min.js")
    html = html.replace(PAKO_URL, "./pako.min.js")
    # Replace GitHub releases BASE with local data dir
    html = re.sub(
        r'const BASE\s*=\s*`[^`]+`',
        'const BASE = "./data"',
        html,
    )
    return html


def build_release_zip(flexsearch_js: bytes, pako_js: bytes):
    out = ROOT / "release.zip"
    files = sorted(DATA_DIR.glob("*.json.gz"))
    html = (WEB_DIR / "index.html").read_text(encoding="utf-8")
    local_html = localize_html(html)

    manifest = DATA_DIR / "manifest.json"
    with zipfile.ZipFile(out, "w", zipfile.ZIP_STORED) as zf:
        zf.writestr("index.html", local_html)
        zf.writestr("flexsearch.bundle.min.js", flexsearch_js)
        zf.writestr("pako.min.js", pako_js)
        if manifest.exists():
            zf.write(manifest, "data/manifest.json")
        for f in files:
            zf.write(f, f"data/{f.name}")

    total_data = sum(f.stat().st_size for f in files)
    print(f"release.zip: {len(files)} data files, {total_data // 1024 // 1024}MB data, {out.stat().st_size // 1024 // 1024}MB total")
    print(f"Output: {out}")


def update_web_html():
    html_path = WEB_DIR / "index.html"
    if not html_path.exists():
        print("web/index.html not found, skipping version inject")
        return
    html = html_path.read_text(encoding="utf-8")
    html_path.write_text(inject_version(html), encoding="utf-8")
    print("Updated web/index.html with version")


def main():
    update_web_html()
    flexsearch_js = fetch(FLEXSEARCH_URL)
    pako_js       = fetch(PAKO_URL)
    build_release_zip(flexsearch_js, pako_js)


if __name__ == "__main__":
    main()
