export interface PostcodeRecord {
  z: string;   // zipcode
  s: string;   // sido
  g: string;   // sigungu
  e: string;   // eupmyeon
  r: string;   // road
  u: string;   // underground ("0"|"1")
  b: string;   // bldmain
  bs: string;  // bldsub
  n: string;   // bldname
  d: string;   // dong
  ri: string;  // ri
  h: string;   // haengjeong
  m: string;   // mountain ("0"|"1")
  l: string;   // lotmain
  ls: string;  // lotsub
}

export interface V2Meta {
  z: string[];
  e: string[];
  r: string[];
  d: string[];
  ri: string[];
  h: string[];
  g?: string[];
}

export interface V2Row {
  z: number;
  r: number;
  b: number;
  d: number;
  h: number;
  l: number;
  e?: number;
  ri?: number;
  g?: number;
  u?: number;
  bs?: number;
  n?: string;
  m?: number;
  ls?: number;
}

export interface V2File {
  v: 2;
  sido: string;
  sigungu?: string;
  meta: V2Meta;
  rows: V2Row[];
}

/** manifest.json: sido_slug → sigungu name list */
export type Manifest = Record<string, string[]>;
