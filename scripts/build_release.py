#!/usr/bin/env python3
"""Build release.zip and inject version into web/index.html."""
import json
import re
import zipfile
from datetime import date
from pathlib import Path

ROOT = Path(__file__).parent.parent
DATA_DIR = ROOT / "data"
WEB_DIR = ROOT / "web"
REPO = "nikescar/postcode-kr"

def inject_version(html: str, version: str) -> str:
    version_file = ROOT / ".last_version"
    v = version_file.read_text().strip() if version_file.exists() else date.today().strftime("%Y%m%d")
    return re.sub(r'const DB_VERSION = "[^"]*"', f'const DB_VERSION = "{v}"', html)

def build_release_zip():
    out = ROOT / "release.zip"
    files = list(DATA_DIR.glob("*.json.gz"))
    with zipfile.ZipFile(out, "w", zipfile.ZIP_STORED) as zf:
        for f in sorted(files):
            zf.write(f, f"data/{f.name}")
        html = (WEB_DIR / "index.html").read_text(encoding="utf-8")
        zf.writestr("index.html", html)
    total = sum(f.stat().st_size for f in files)
    print(f"release.zip: {len(files)} data files, {total // 1024 // 1024}MB total data")
    print(f"Output: {out}")

def update_web_html():
    html_path = WEB_DIR / "index.html"
    if not html_path.exists():
        print("web/index.html not found, skipping version inject")
        return
    html = html_path.read_text(encoding="utf-8")
    updated = inject_version(html, "")
    html_path.write_text(updated, encoding="utf-8")
    print(f"Updated web/index.html with version")

def main():
    update_web_html()
    build_release_zip()

if __name__ == "__main__":
    main()
