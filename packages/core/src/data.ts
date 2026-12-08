import pako from "pako";
import type { Manifest, PostcodeRecord, V2File } from "./types.js";

const CDN = "https://cdn.jsdelivr.net/gh";

export function expandV2(data: V2File): PostcodeRecord[] {
  const { sido, sigungu, meta, rows } = data;
  return rows.map(row => ({
    z:  meta.z[row.z],
    s:  sido,
    g:  sigungu ?? meta.g?.[row.g ?? 0] ?? "",
    e:  meta.e[row.e ?? 0],
    r:  meta.r[row.r],
    u:  String(row.u ?? 0),
    b:  String(row.b),
    bs: String(row.bs ?? 0),
    n:  row.n ?? "",
    d:  meta.d[row.d],
    ri: meta.ri[row.ri ?? 0],
    h:  meta.h[row.h],
    m:  String(row.m ?? 0),
    l:  String(row.l),
    ls: String(row.ls ?? 0),
  }));
}

export async function fetchManifest(repo: string): Promise<Manifest> {
  const res = await fetch(`${CDN}/${repo}@release/manifest.json`);
  if (!res.ok) throw new Error(`${res.status}`);
  return res.json() as Promise<Manifest>;
}

export async function fetchSigungu(
  repo: string,
  sido: string,
  sigungu: string,
): Promise<PostcodeRecord[]> {
  const url = `${CDN}/${repo}@release/${sido}_${encodeURIComponent(sigungu)}.json.gz`;
  const res = await fetch(url);
  if (!res.ok) throw new Error(`HTTP ${res.status} — ${url}`);
  const buf  = await res.arrayBuffer();
  const text = pako.inflate(new Uint8Array(buf), { to: "string" });
  const data = JSON.parse(text) as V2File;
  return expandV2(data);
}
