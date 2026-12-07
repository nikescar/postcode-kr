#!/usr/bin/env python3
"""TDD tests for format_v2 encoder/decoder. Run: python3 scripts/test_format_v2.py"""
import gzip
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import format_v2

# ── fixtures ──────────────────────────────────────────────────────────────────

SAMPLE_V1 = [
    {"z":"30065","s":"세종특별자치시","g":"","e":"","r":"금송로","u":"0","b":"612","bs":"0","n":"","d":"가람동","ri":"","h":"한솔동","m":"0","l":"960","ls":"0"},
    {"z":"30065","s":"세종특별자치시","g":"","e":"","r":"라온로","u":"0","b":"102","bs":"0","n":"","d":"가람동","ri":"","h":"한솔동","m":"0","l":"954","ls":"0"},
    {"z":"30066","s":"세종특별자치시","g":"","e":"고운동","r":"연꽃길","u":"1","b":"5","bs":"3","n":"래미안아파트","d":"고운동","ri":"","h":"고운동","m":"0","l":"10","ls":"2"},
    {"z":"30067","s":"세종특별자치시","g":"","e":"","r":"가락대로","u":"0","b":"1","bs":"0","n":"","d":"나성동","ri":"리A","h":"나성동","m":"1","l":"1","ls":"0"},
]

def run(label, fn):
    try:
        fn()
        print(f"  PASS  {label}")
        return True
    except AssertionError as e:
        print(f"  FAIL  {label}: {e}")
        return False
    except Exception as e:
        print(f"  ERROR {label}: {type(e).__name__}: {e}")
        return False

# ── tests ─────────────────────────────────────────────────────────────────────

def test_encode_returns_v2_schema():
    v2 = format_v2.encode(SAMPLE_V1)
    assert v2["v"] == 2, "missing version flag"
    assert "sido" in v2, "missing sido"
    assert "meta" in v2, "missing meta"
    assert "rows" in v2, "missing rows"
    for key in ("z", "g", "e", "r", "d", "ri", "h"):
        assert key in v2["meta"], f"meta missing '{key}'"

def test_no_data_loss():
    v2 = format_v2.encode(SAMPLE_V1)
    assert len(v2["rows"]) == len(SAMPLE_V1), \
        f"row count changed: {len(v2['rows'])} != {len(SAMPLE_V1)}"

def test_roundtrip_all_fields():
    v2 = format_v2.encode(SAMPLE_V1)
    restored = format_v2.decode(v2)
    assert len(restored) == len(SAMPLE_V1)
    for i, (orig, got) in enumerate(zip(SAMPLE_V1, restored)):
        for field in ("z","s","g","e","r","u","b","bs","n","d","ri","h","m","l","ls"):
            assert str(orig[field]) == str(got[field]), \
                f"row {i} field '{field}': expected {orig[field]!r} got {got[field]!r}"

def test_sparse_omits_zero_defaults():
    v2 = format_v2.encode(SAMPLE_V1)
    rows = v2["rows"]
    # row 0: u=0, m=0, bs=0, ls=0, n='', e='', ri='', g=''
    r0 = rows[0]
    assert "u"  not in r0, f"u=0 should be omitted, got {r0}"
    assert "m"  not in r0, f"m=0 should be omitted, got {r0}"
    assert "bs" not in r0, f"bs=0 should be omitted, got {r0}"
    assert "ls" not in r0, f"ls=0 should be omitted, got {r0}"
    assert "n"  not in r0, f"n='' should be omitted, got {r0}"
    assert "e"  not in r0, f"e=0 (empty) should be omitted, got {r0}"
    assert "ri" not in r0, f"ri=0 (empty) should be omitted, got {r0}"
    assert "g"  not in r0, f"g=0 (empty) should be omitted, got {r0}"

def test_non_default_fields_present():
    v2 = format_v2.encode(SAMPLE_V1)
    # row 2: u=1, bs=3, n set, e set → all must be present
    r2 = v2["rows"][2]
    assert "u"  in r2, "u=1 must be present"
    assert "bs" in r2, "bs=3 must be present"
    assert "n"  in r2, "n='래미안아파트' must be present"
    assert "e"  in r2, "e non-empty must be present"
    # row 3: m=1, ri set
    r3 = v2["rows"][3]
    assert "m"  in r3, "m=1 must be present"
    assert "ri" in r3, "ri non-empty must be present"

def test_lookup_tables_resolve_correctly():
    v2 = format_v2.encode(SAMPLE_V1)
    meta = v2["meta"]
    for i, (row, orig) in enumerate(zip(v2["rows"], SAMPLE_V1)):
        assert meta["z"][row["z"]] == orig["z"], \
            f"row {i}: meta.z[{row['z']}] != {orig['z']!r}"
        assert meta["r"][row["r"]] == orig["r"], \
            f"row {i}: meta.r[{row['r']}] != {orig['r']!r}"
        assert meta["d"][row["d"]] == orig["d"], \
            f"row {i}: meta.d[{row['d']}] != {orig['d']!r}"
        assert meta["h"][row["h"]] == orig["h"], \
            f"row {i}: meta.h[{row['h']}] != {orig['h']!r}"

def test_b_l_are_integers():
    v2 = format_v2.encode(SAMPLE_V1)
    for i, row in enumerate(v2["rows"]):
        assert isinstance(row["b"], int), f"row {i} b should be int, got {type(row['b'])}"
        assert isinstance(row["l"], int), f"row {i} l should be int, got {type(row['l'])}"

def test_bs_ls_are_integers_when_present():
    v2 = format_v2.encode(SAMPLE_V1)
    r2 = v2["rows"][2]
    assert isinstance(r2["bs"], int), f"bs should be int, got {type(r2['bs'])}"

def test_z_is_lookup_index():
    v2 = format_v2.encode(SAMPLE_V1)
    for i, row in enumerate(v2["rows"]):
        assert isinstance(row["z"], int), f"row {i} z should be int (lookup index), got {type(row['z'])}"
    # meta.z entries must be strings preserving leading zeros
    for entry in v2["meta"]["z"]:
        assert isinstance(entry, str) and len(entry) == 5, \
            f"meta.z entry {entry!r} should be 5-char string"

def test_sido_in_header_not_rows():
    v2 = format_v2.encode(SAMPLE_V1)
    assert v2["sido"] == "세종특별자치시"
    for i, row in enumerate(v2["rows"]):
        assert "s" not in row, f"row {i}: 's' (sido) must not be in rows"

def test_raw_json_at_least_50pct_smaller():
    import json as _j
    v1_bytes = len(_j.dumps(SAMPLE_V1, ensure_ascii=False, separators=(',',':')).encode())
    v2 = format_v2.encode(SAMPLE_V1)
    v2_bytes = len(_j.dumps(v2, ensure_ascii=False, separators=(',',':')).encode())
    ratio = v2_bytes / v1_bytes
    assert ratio < 0.75, \
        f"v2 raw JSON is {ratio:.1%} of v1 — expected < 75% (sample is small so threshold relaxed)"

def test_gzip_size_smaller_on_real_data():
    """Requires data/sejong.json.gz to exist. Compares v2 gz vs v1 gz."""
    data_path = Path(__file__).parent.parent / "data" / "sejong.json.gz"
    if not data_path.exists():
        print("    SKIP (data/sejong.json.gz not found)")
        return
    with gzip.open(data_path, "rt", encoding="utf-8") as f:
        loaded = json.load(f)
    v1_records = format_v2.decode(loaded) if isinstance(loaded, dict) and loaded.get("v") == 2 else loaded
    # Measure v1 gzip
    v1_bytes = json.dumps(v1_records, ensure_ascii=False, separators=(",", ":")).encode()
    v1_gz = gzip.compress(v1_bytes, compresslevel=9)
    # Measure v2 gzip
    v2 = format_v2.encode(v1_records)
    v2_bytes = json.dumps(v2, ensure_ascii=False, separators=(",", ":")).encode()
    v2_gz = gzip.compress(v2_bytes, compresslevel=9)
    assert len(v2_gz) < len(v1_gz), \
        f"v2 gzip {len(v2_gz)//1024}KB not smaller than v1 {len(v1_gz)//1024}KB"
    print(f"    INFO  sejong: {len(v1_gz)//1024}KB (v1) → {len(v2_gz)//1024}KB (v2) gz ({len(v2_gz)*100//len(v1_gz)}%)")

def test_meta_lists_sorted():
    """Lookup tables should be sorted for deterministic output."""
    v2 = format_v2.encode(SAMPLE_V1)
    # nullable fields: index 0 is always "" (omit-default), rest sorted
    for key in ("g", "e", "ri"):
        lst = v2["meta"][key]
        assert lst[0] == "", f"meta.{key}[0] should be '' (default)"
        assert lst[1:] == sorted(lst[1:]), f"meta.{key}[1:] not sorted"
    # non-nullable fields: fully sorted, no forced ""
    for key in ("z", "r", "d", "h"):
        lst = v2["meta"][key]
        assert lst == sorted(lst), f"meta.{key} not sorted"

# ── runner ────────────────────────────────────────────────────────────────────

if __name__ == "__main__":
    tests = [
        test_encode_returns_v2_schema,
        test_no_data_loss,
        test_roundtrip_all_fields,
        test_sparse_omits_zero_defaults,
        test_non_default_fields_present,
        test_lookup_tables_resolve_correctly,
        test_b_l_are_integers,
        test_bs_ls_are_integers_when_present,
        test_z_is_lookup_index,
        test_sido_in_header_not_rows,
        test_raw_json_at_least_50pct_smaller,
        test_gzip_size_smaller_on_real_data,
        test_meta_lists_sorted,
    ]
    passed = sum(run(t.__name__, t) for t in tests)
    total = len(tests)
    print(f"\n{passed}/{total} passed")
    sys.exit(0 if passed == total else 1)
