import { describe, it, expect, vi, beforeEach } from "vitest";
import { expandV2, fetchManifest, fetchSigungu } from "./data.js";
import type { V2File } from "./types.js";

// --- expandV2 ---
const v2fixture: V2File = {
  v: 2,
  sido: "서울특별시",
  sigungu: "강남구",
  meta: {
    z: ["06000", "06001"],
    e: ["", "역삼동"],
    r: ["테헤란로"],
    d: ["역삼동"],
    ri: [""],
    h: ["역삼1동"],
  },
  rows: [
    { z: 0, r: 0, b: 123, d: 0, h: 0, l: 45 },
    { z: 1, r: 0, b: 7,   d: 0, h: 0, l: 10, e: 1, bs: 2, u: 1, m: 1, ls: 3, n: "빌딩" },
  ],
};

describe("expandV2", () => {
  it("expands rows into PostcodeRecord array", () => {
    const recs = expandV2(v2fixture);
    expect(recs).toHaveLength(2);
  });

  it("resolves zip via meta.z", () => {
    const [r] = expandV2(v2fixture);
    expect(r.z).toBe("06000");
  });

  it("uses sigungu header when present", () => {
    const [r] = expandV2(v2fixture);
    expect(r.g).toBe("강남구");
  });

  it("falls back to meta.g when no sigungu header", () => {
    const noSg: V2File = {
      ...v2fixture,
      sigungu: undefined,
      meta: { ...v2fixture.meta, g: ["", "강남구"] },
      rows: [{ ...v2fixture.rows[0], g: 1 }],
    };
    const [r] = expandV2(noSg);
    expect(r.g).toBe("강남구");
  });

  it("defaults optional fields to '0' or ''", () => {
    const [r] = expandV2(v2fixture);
    expect(r.u).toBe("0");
    expect(r.bs).toBe("0");
    expect(r.n).toBe("");
    expect(r.m).toBe("0");
    expect(r.ls).toBe("0");
  });

  it("uses non-default optional fields from row", () => {
    const [, r] = expandV2(v2fixture);
    expect(r.u).toBe("1");
    expect(r.bs).toBe("2");
    expect(r.n).toBe("빌딩");
    expect(r.m).toBe("1");
    expect(r.ls).toBe("3");
    expect(r.e).toBe("역삼동");
  });
});

// --- fetchManifest / fetchSigungu with mocked fetch+pako ---
vi.mock("pako", () => ({
  default: { inflate: (_buf: Uint8Array, opts: { to: string }) => opts.to === "string" ? '{"v":2,"sido":"s","sigungu":"g","meta":{"z":[],"e":[""],"r":[],"d":[],"ri":[""],"h":[]},"rows":[]}' : new Uint8Array() },
  inflate: (_buf: Uint8Array, opts: { to: string }) => opts.to === "string" ? '{"v":2,"sido":"s","sigungu":"g","meta":{"z":[],"e":[""],"r":[],"d":[],"ri":[""],"h":[]},"rows":[]}' : new Uint8Array(),
}));

const mockFetch = (body: unknown, ok = true) => {
  vi.stubGlobal("fetch", vi.fn().mockResolvedValue({
    ok,
    status: ok ? 200 : 404,
    json: () => Promise.resolve(body),
    arrayBuffer: () => Promise.resolve(new ArrayBuffer(4)),
  }));
};

beforeEach(() => { vi.unstubAllGlobals(); });

describe("fetchManifest", () => {
  it("returns parsed manifest", async () => {
    mockFetch({ seoul: ["강남구"] });
    const { fetchManifest } = await import("./data.js");
    const m = await fetchManifest("nikescar/postcode-kr");
    expect(m).toEqual({ seoul: ["강남구"] });
  });

  it("throws on non-ok response", async () => {
    mockFetch(null, false);
    const { fetchManifest } = await import("./data.js");
    await expect(fetchManifest("nikescar/postcode-kr")).rejects.toThrow("404");
  });
});

describe("fetchSigungu", () => {
  it("fetches and expands sigungu data", async () => {
    mockFetch(null);
    const { fetchSigungu } = await import("./data.js");
    const recs = await fetchSigungu("nikescar/postcode-kr", "seoul", "강남구");
    expect(Array.isArray(recs)).toBe(true);
  });
});
