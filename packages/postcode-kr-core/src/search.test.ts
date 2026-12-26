import { describe, it, expect, vi } from "vitest";
import { SearchIndex } from "./search.js";
import type { PostcodeRecord } from "./types.js";

const rec = (z: string, r: string, d: string): PostcodeRecord => ({
  z, s: "서울특별시", g: "강남구", e: "", r,
  u: "0", b: "1", bs: "0", n: "", d, ri: "",
  h: "역삼1동", m: "0", l: "1", ls: "0",
});

const records: PostcodeRecord[] = [
  rec("06000", "테헤란로", "역삼동"),
  rec("06001", "강남대로", "도곡동"),
  rec("06002", "논현로", "논현동"),
];

describe("SearchIndex", () => {
  it("returns matching records for a known road name", () => {
    const idx = new SearchIndex(records);
    const hits = idx.search("테헤란");
    expect(hits.length).toBeGreaterThan(0);
    expect(hits[0].z).toBe("06000");
  });

  it("returns empty array for no match", () => {
    const idx = new SearchIndex(records);
    expect(idx.search("존재하지않는도로")).toHaveLength(0);
  });

  it("respects the limit option", () => {
    const many = Array.from({ length: 50 }, (_, i) =>
      rec(`0${i}000`, `테헤란로${i}`, "역삼동")
    );
    const idx = new SearchIndex(many);
    expect(idx.search("테헤란", { limit: 5 })).toHaveLength(5);
  });

  it("searches by dong", () => {
    const idx = new SearchIndex(records);
    const hits = idx.search("도곡");
    expect(hits.some(r => r.d === "도곡동")).toBe(true);
  });
});
