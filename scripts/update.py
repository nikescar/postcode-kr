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
import format_v2

sys.path.insert(0, str(Path(__file__).parent))

ROOT = Path(__file__).parent.parent
DATA_DIR = ROOT / "data"
HASH_FILE = ROOT / ".last_hash"   # SHA256 of downloaded zip
HEAD_FILE = ROOT / ".last_head"   # SHA256 of bulletin board page content
VERSION_FILE = ROOT / ".last_version"

DOWNLOAD_URL = "https://www.epost.go.kr/search/areacd/zipcode_DB.zip"
DETECT_URL = "https://www.koreapost.go.kr/user/bbs/kpost/92/277/bbsDataList.do?pSiteIdx=154"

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

SIDO_SLUG = {
    "강원특별자치도":    "gangwon",
    "경기도":           "gyeonggi",
    "경상남도":         "gyeongnam",
    "경상북도":         "gyeongbuk",
    "대구광역시":       "daegu",
    "대전광역시":       "daejeon",
    "부산광역시":       "busan",
    "서울특별시":       "seoul",
    "세종특별자치시":   "sejong",
    "울산광역시":       "ulsan",
    "인천광역시":       "incheon",
    "전남광주통합특별시": "jeonnam-gwangju",
    "전북특별자치도":   "jeonbuk",
    "제주특별자치도":   "jeju",
    "충청남도":         "chungnam",
    "충청북도":         "chungbuk",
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

def detect_change_via_page() -> tuple[str | None, bool]:
    """Fetch the bulletin board page, extract stable post list (dates + titles),
    and hash only that. Ignores session tokens, ads, and other dynamic content.
    Returns (sig, changed). Falls back to (None, True) on error."""
    import re
    try:
        r = requests.get(DETECT_URL, headers=HEADERS, timeout=20)
        r.raise_for_status()
        html = r.text
        # Extract post dates (YYYY-MM-DD) and 고시 notice numbers — both are stable
        dates  = re.findall(r'\d{4}-\d{2}-\d{2}', html)
        titles = re.findall(r'우정사업본부고시[^<"\']{0,60}', html)
        stable = "\n".join(dates + titles)
        if not stable:
            # Fallback: hash full page if nothing found
            stable = html
        sig = hashlib.sha256(stable.encode()).hexdigest()
        stored = HEAD_FILE.read_text().strip() if HEAD_FILE.exists() else ""
        return sig, sig != stored
    except Exception as e:
        print(f"Page check failed ({e}), assuming changed.")
        return None, True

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
    v2 = format_v2.encode(records)
    with gzip.open(out_path, "wt", encoding="utf-8") as f:
        json.dump(v2, f, ensure_ascii=False, separators=(",", ":"))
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
            # Zip was likely created on Windows with CP949 filenames;
            # Python's zipfile decodes them as CP437 when UTF-8 flag is unset.
            try:
                stem = stem.encode("cp437").decode("cp949")
            except (UnicodeEncodeError, UnicodeDecodeError):
                pass  # already valid UTF-8 name
            slug = SIDO_SLUG.get(stem, stem)
            out = DATA_DIR / f"{slug}.json.gz"
            with zf.open(name) as src:
                tmp = DATA_DIR / f"_tmp_{slug}.txt"
                tmp.write_bytes(src.read())
            convert_txt_to_json_gz(tmp, out)
            tmp.unlink()

def main():
    force = os.environ.get("FORCE", "false").lower() == "true"
    old_hash = stored_hash()
    page_sig = None

    # Cheap check first (page hash, no download)
    if not force and old_hash:
        page_sig, head_changed = detect_change_via_page()
        if not head_changed:
            print("No change detected on bulletin board page.")
            set_output("changed", "false")
            return

    # Full download + SHA256 verification
    raw = download_zip()
    new_hash = sha256(raw)

    # Fetch page sig now if we skipped the cheap check (force=True or no old_hash)
    if page_sig is None:
        page_sig, _ = detect_change_via_page()

    if not force and new_hash == old_hash:
        print("File hash unchanged — no update needed.")
        # Save page sig so next run skips the download
        if page_sig:
            HEAD_FILE.write_text(page_sig)
        set_output("changed", "false")
        return

    print(f"Change detected (hash: {new_hash[:12]}...)")
    process_zip(raw)

    from datetime import date
    version = date.today().strftime("%Y%m%d")
    HASH_FILE.write_text(new_hash)
    VERSION_FILE.write_text(version)
    if page_sig:
        HEAD_FILE.write_text(page_sig)

    set_output("changed", "true")
    print(f"Done. Version: {version}")

if __name__ == "__main__":
    main()
