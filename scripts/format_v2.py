"""
Format v2 encoder/decoder for Korean postcode data.

v1: list of flat dicts with 15 string fields (all present, all strings)
v2: {v, sido, [sigungu], meta:{z,[g],e,r,d,ri,h}, rows:[sparse dicts with int lookups]}

When sigungu is provided (sigungu-sharded files), g is hoisted to the header
and omitted from meta/rows entirely.

Omitted-when-default fields:
  g, e, ri  → omit when index == 0  (meta[key][0] == "")
  u, m      → omit when "0"
  bs, ls    → omit when "0"
  n         → omit when ""
  s         → never stored (use header 'sido')

b, l, bs, ls stored as int (not string).
z stored as int lookup index into meta.z (meta.z entries are 5-char strings).
"""
from __future__ import annotations


def encode(records: list[dict], sigungu: str | None = None) -> dict:
    if not records:
        meta: dict = {"z": [], "e": [""], "r": [], "d": [], "ri": [""], "h": []}
        if sigungu is None:
            meta["g"] = [""]
        out: dict = {"v": 2, "sido": "", "meta": meta, "rows": []}
        if sigungu is not None:
            out["sigungu"] = sigungu
        return out

    sido = records[0]["s"]

    # Build lookup tables: index 0 is always "" (the default for nullable fields)
    def _lookup(field: str) -> tuple[list[str], dict[str, int]]:
        values = sorted(set(r[field] for r in records))
        # ensure "" is at index 0
        if "" in values:
            values.remove("")
        values = [""] + values
        return values, {v: i for i, v in enumerate(values)}

    e_list,  e_map  = _lookup("e")
    ri_list, ri_map = _lookup("ri")

    # Non-nullable lookups: sort normally, no forced "" at 0
    def _lookup_nn(field: str) -> tuple[list[str], dict[str, int]]:
        values = sorted(set(r[field] for r in records))
        return values, {v: i for i, v in enumerate(values)}

    z_list, z_map = _lookup_nn("z")
    r_list, r_map = _lookup_nn("r")
    d_list, d_map = _lookup_nn("d")
    h_list, h_map = _lookup_nn("h")

    if sigungu is None:
        g_list, g_map = _lookup("g")

    rows = []
    for rec in records:
        row: dict = {
            "z": z_map[rec["z"]],
            "r": r_map[rec["r"]],
            "b": int(rec["b"]),
            "d": d_map[rec["d"]],
            "h": h_map[rec["h"]],
            "l": int(rec["l"]),
        }
        if sigungu is None:
            gi = g_map[rec["g"]]
            if gi:
                row["g"] = gi
        ei = e_map[rec["e"]]
        if ei:
            row["e"] = ei
        rii = ri_map[rec["ri"]]
        if rii:
            row["ri"] = rii
        if rec["u"] != "0":
            row["u"] = 1
        if rec["m"] != "0":
            row["m"] = 1
        if rec["bs"] != "0":
            row["bs"] = int(rec["bs"])
        if rec["ls"] != "0":
            row["ls"] = int(rec["ls"])
        if rec["n"]:
            row["n"] = rec["n"]
        rows.append(row)

    meta = {
        "z":  z_list,
        "e":  e_list,
        "r":  r_list,
        "d":  d_list,
        "ri": ri_list,
        "h":  h_list,
    }
    if sigungu is None:
        meta["g"] = g_list
    out = {"v": 2, "sido": sido, "meta": meta, "rows": rows}
    if sigungu is not None:
        out["sigungu"] = sigungu
    return out


def decode(v2: dict) -> list[dict]:
    sido    = v2["sido"]
    sigungu = v2.get("sigungu")
    meta    = v2["meta"]
    z_list  = meta.get("z")   # absent in old v2 files; row["z"] is a raw string there
    g_list  = meta.get("g")
    e_list  = meta["e"]
    r_list  = meta["r"]
    d_list  = meta["d"]
    ri_list = meta["ri"]
    h_list  = meta["h"]

    result = []
    for row in v2["rows"]:
        result.append({
            "z":  z_list[row["z"]] if z_list else row["z"],
            "s":  sido,
            "g":  sigungu if sigungu is not None else (g_list[row.get("g", 0)] if g_list else ""),
            "e":  e_list[row.get("e", 0)],
            "r":  r_list[row["r"]],
            "u":  str(row.get("u", 0)),
            "b":  str(row["b"]),
            "bs": str(row.get("bs", 0)),
            "n":  row.get("n", ""),
            "d":  d_list[row["d"]],
            "ri": ri_list[row.get("ri", 0)],
            "h":  h_list[row["h"]],
            "m":  str(row.get("m", 0)),
            "l":  str(row["l"]),
            "ls": str(row.get("ls", 0)),
        })
    return result
