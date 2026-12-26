import type { PostcodeRecord } from "./types.js";

export function roadAddr(r: PostcodeRecord): string {
  const sub = r.bs && r.bs !== "0" ? `-${r.bs}` : "";
  const und = r.u === "1" ? "지하 " : "";
  return [r.s, r.g, r.e, r.r, `${und}${r.b}${sub}`].filter(Boolean).join(" ");
}

export function lotAddr(r: PostcodeRecord): string {
  const sub = r.ls && r.ls !== "0" ? `-${r.ls}` : "";
  const mt  = r.m === "1" ? "산" : "";
  return [r.s, r.g, r.e, r.d, r.ri, `${mt}${r.l}${sub}`].filter(Boolean).join(" ");
}
