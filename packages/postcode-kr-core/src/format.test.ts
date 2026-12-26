import { describe, it, expect } from "vitest";
import { roadAddr, lotAddr } from "./format.js";
import type { PostcodeRecord } from "./types.js";

const base: PostcodeRecord = {
  z: "06000", s: "서울특별시", g: "강남구", e: "역삼동",
  r: "테헤란로", u: "0", b: "123", bs: "0",
  n: "삼성빌딩", d: "역삼동", ri: "", h: "역삼1동",
  m: "0", l: "45", ls: "0",
};

describe("roadAddr", () => {
  it("formats basic road address", () => {
    expect(roadAddr(base)).toBe("서울특별시 강남구 역삼동 테헤란로 123");
  });

  it("appends sub-number when bs is non-zero", () => {
    expect(roadAddr({ ...base, bs: "7" })).toBe("서울특별시 강남구 역삼동 테헤란로 123-7");
  });

  it("prefixes 지하 when underground", () => {
    expect(roadAddr({ ...base, u: "1" })).toBe("서울특별시 강남구 역삼동 테헤란로 지하 123");
  });

  it("omits eupmyeon when empty", () => {
    expect(roadAddr({ ...base, e: "" })).toBe("서울특별시 강남구 테헤란로 123");
  });
});

describe("lotAddr", () => {
  it("formats basic lot address", () => {
    expect(lotAddr(base)).toBe("서울특별시 강남구 역삼동 역삼동 45");
  });

  it("appends sub-number when ls is non-zero", () => {
    expect(lotAddr({ ...base, ls: "3" })).toBe("서울특별시 강남구 역삼동 역삼동 45-3");
  });

  it("prefixes 산 when mountain", () => {
    expect(lotAddr({ ...base, m: "1" })).toBe("서울특별시 강남구 역삼동 역삼동 산45");
  });

  it("omits ri when empty", () => {
    expect(lotAddr({ ...base, ri: "" })).toBe("서울특별시 강남구 역삼동 역삼동 45");
  });

  it("includes ri when present", () => {
    expect(lotAddr({ ...base, ri: "신리" })).toBe("서울특별시 강남구 역삼동 역삼동 신리 45");
  });
});
