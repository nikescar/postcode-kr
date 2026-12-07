#!/usr/bin/env python3
"""
Check Korea Post for updated zipcode data, download if changed, convert to json.gz.
Outputs CHANGED=true/false to $GITHUB_OUTPUT (or stdout if not in CI).
"""
import csv
import gzip
import hashlib
import json
import os
import sys
import zipfile
from io import BytesIO
from pathlib import Path

import requests

ROOT = Path(__file__).parent.parent
DATA_DIR = ROOT / "data"
HASH_FILE = ROOT / ".last_hash"   # SHA256 of downloaded zip
HEAD_FILE = ROOT / ".last_head"   # ETag|CL|LM from HEAD response
VERSION_FILE = ROOT / ".last_version"

DOWNLOAD_URL = "https://www.epost.go.kr/search/areacd/zipcode_DB.zip"
DETECT_URL = "https://www.koreapost.go.kr/kpost/index.do"

# Keep cols (0-based): zip, sido, sigungu, eupmyeon, road, underground,
#   bldmain, bldsub, bldname, dong, ri, haengjeong, mountain, lotmain, lotsub
KEEP = [(0,'z'),(1,'s'),(3,'g'),(5,'e'),(8,'r'),(10,'u'),
        (11,'b'),(12,'bs'),(15,'n'),(17,'d'),(18,'ri'),
        (19,'h'),(20,'m'),(21,'l'),(23,'ls')]
IDXS = [c[0] for c in KEEP]
KEYS = [c[1] for c in KEEP]

HEADERS = {
    "User-Agent": "Mozilla/5.0 (compatible; postcode-kr/1.0)",
    "Referer": "https://www.epost.go.kr/",
}

def set_output(key: str, value: str):
    gho = os.environ.get("GITHUB_OUTPUT")
    if gho:
        with open(gho, "a") as f:
            f.write(f"{key}={value}\n")
    else:
        print(f"OUTPUT: {key}={value}")

def stored_hash() -> str:
    if HASH_FILE.exists():
        return HASH_FILE.read_text().strip()
    return ""

def detect_change_via_head() -> tuple[str | None, bool]:
    """Return (signature, changed). Compares against .last_head file."""
    try:
        r = requests.head(DOWNLOAD_URL, headers=HEADERS, timeout=15, allow_redirects=True)
        etag = r.headers.get("ETag", "")
        cl = r.headers.get("Content-Length", "")
        lm = r.headers.get("Last-Modified", "")
        sig = f"{etag}|{cl}|{lm}".strip("|")
        if not sig:
            return None, True  # can't tell — assume changed
        stored = HEAD_FILE.read_text().strip() if HEAD_FILE.exists() else ""
        return sig, sig != stored
    except Exception:
        return None, True  # network error — assume changed

def download_zip() -> bytes:
    print(f"Downloading {DOWNLOAD_URL} ...")
    r = requests.get(DOWNLOAD_URL, headers=HEADERS, timeout=120, stream=True)
    r.raise_for_status()
    buf = BytesIO()
    total = 0
    for chunk in r.iter_content(65536):
        buf.write(chunk)
        total += len(chunk)
        if total % (5 * 1024 * 1024) == 0:
            print(f"  {total // 1024 // 1024} MB downloaded...")
    print(f"  Done: {total // 1024 // 1024} MB")
    return buf.getvalue()

def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()

def convert_txt_to_json_gz(txt_path: Path, out_path: Path):
    records = []
    with open(txt_path, encoding="utf-8-sig") as f:
        reader = csv.reader(f, delimiter="|")
        next(reader)  # skip header
        for row in reader:
            if len(row) < 24:
                continue
            records.append({k: row[i] for i, k in zip(IDXS, KEYS)})
    with gzip.open(out_path, "wt", encoding="utf-8") as f:
        json.dump(records, f, ensure_ascii=False, separators=(",", ":"))
    raw = txt_path.stat().st_size
    gz = out_path.stat().st_size
    print(f"  {txt_path.name}: {raw // 1024 // 1024}MB → {gz // 1024}KB ({gz * 100 // raw}%)")

def process_zip(data: bytes):
    DATA_DIR.mkdir(exist_ok=True)
    with zipfile.ZipFile(BytesIO(data)) as zf:
        txt_names = [n for n in zf.namelist() if n.endswith(".txt")]
        print(f"Found {len(txt_names)} province files")
        for name in txt_names:
            stem = Path(name).stem
            out = DATA_DIR / f"{stem}.json.gz"
            with zf.open(name) as src:
                tmp = ROOT / "data" / f"_tmp_{stem}.txt"
                tmp.write_bytes(src.read())
            convert_txt_to_json_gz(tmp, out)
            tmp.unlink()

def main():
    force = os.environ.get("FORCE", "false").lower() == "true"
    old_hash = stored_hash()

    # Cheap check first (HEAD request, no download)
    if not force and old_hash:
        head_sig, head_changed = detect_change_via_head()
        if not head_changed:
            print("No change detected via HEAD request.")
            set_output("changed", "false")
            return

    # Full download + SHA256 verification
    raw = download_zip()
    new_hash = sha256(raw)

    if not force and new_hash == old_hash:
        print("File hash unchanged — no update needed.")
        set_output("changed", "false")
        return

    print(f"Change detected (hash: {new_hash[:12]}...)")
    process_zip(raw)

    from datetime import date
    version = date.today().strftime("%Y%m%d")
    HASH_FILE.write_text(new_hash)
    VERSION_FILE.write_text(version)
    head_sig, _ = detect_change_via_head()
    if head_sig:
        HEAD_FILE.write_text(head_sig)

    set_output("changed", "true")
    print(f"Done. Version: {version}")

if __name__ == "__main__":
    main()
