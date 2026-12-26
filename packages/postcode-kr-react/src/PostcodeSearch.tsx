import { useState } from "react";
import { roadAddr, lotAddr, type PostcodeRecord } from "@nikescar/postcode-kr-core";
import { usePostcodeSearch } from "./usePostcodeSearch.js";

const SIDO_OPTIONS = [
  ["gangwon",          "강원특별자치도"],
  ["gyeonggi",         "경기도"],
  ["gyeongnam",        "경상남도"],
  ["gyeongbuk",        "경상북도"],
  ["daegu",            "대구광역시"],
  ["daejeon",          "대전광역시"],
  ["busan",            "부산광역시"],
  ["seoul",            "서울특별시"],
  ["sejong",           "세종특별자치시"],
  ["ulsan",            "울산광역시"],
  ["incheon",          "인천광역시"],
  ["jeonnam-gwangju",  "전남광주통합특별시"],
  ["jeonbuk",          "전북특별자치도"],
  ["jeju",             "제주특별자치도"],
  ["chungnam",         "충청남도"],
  ["chungbuk",         "충청북도"],
] as const;

export interface PostcodeSearchProps {
  /** GitHub repo in "owner/repo" form, e.g. "nikescar/postcode-kr" */
  repo?: string;
  onSelect: (record: PostcodeRecord) => void;
  className?: string;
}

export function PostcodeSearch({
  repo = "nikescar/postcode-kr",
  onSelect,
  className,
}: PostcodeSearchProps) {
  const [sido, setSido] = useState("");
  const {
    sigunguList, results, status,
    searchDisabled, sigunguDisabled,
    selectSido, selectSigungu, search,
  } = usePostcodeSearch(repo);

  return (
    <div className={className} style={{ fontFamily: "inherit" }}>
      <div style={{ display: "flex", gap: "0.5rem", flexWrap: "wrap", marginBottom: "0.5rem" }}>
        <label htmlFor="pkr-sido" style={{ display: "none" }}>시도</label>
        <select
          id="pkr-sido"
          aria-label="시도"
          value={sido}
          onChange={e => { setSido(e.target.value); selectSido(e.target.value); }}
        >
          <option value="">시/도 선택</option>
          {SIDO_OPTIONS.map(([v, label]) => <option key={v} value={v}>{label}</option>)}
        </select>

        <label htmlFor="pkr-sigungu" style={{ display: "none" }}>시군구</label>
        <select
          id="pkr-sigungu"
          aria-label="시군구"
          disabled={sigunguDisabled}
          onChange={e => { if (sido && e.target.value) selectSigungu(sido, e.target.value); }}
        >
          <option value="">시/군/구 선택</option>
          {sigunguList.map(sg => <option key={sg} value={sg}>{sg}</option>)}
        </select>

        <input
          type="search"
          aria-label="주소 검색"
          placeholder="도로명, 동명, 건물명, 우편번호 입력..."
          disabled={searchDisabled}
          onChange={e => search(e.target.value)}
          style={{ flex: "1 1 220px" }}
        />
      </div>

      <div style={{ fontSize: "0.78rem", color: "#888", marginBottom: "0.5rem" }}>{status}</div>

      <ul style={{ listStyle: "none", padding: 0, margin: 0 }}>
        {results.map((r, i) => (
          <ResultItem key={i} record={r} onSelect={onSelect} />
        ))}
      </ul>
    </div>
  );
}

function ResultItem({ record, onSelect }: { record: PostcodeRecord; onSelect: (r: PostcodeRecord) => void }) {
  const [copied, setCopied] = useState(false);

  const handleClick = () => {
    onSelect(record);
    navigator.clipboard?.writeText(record.z).then(() => {
      setCopied(true);
      setTimeout(() => setCopied(false), 1200);
    }).catch(() => {});
  };

  return (
    <li
      onClick={handleClick}
      style={{ cursor: "pointer", padding: "0.75rem", marginBottom: "0.4rem",
               background: "#fff", borderRadius: "6px", boxShadow: "0 1px 3px rgba(0,0,0,.08)" }}
    >
      <div style={{ fontWeight: 800, fontSize: "1.2rem", color: "#c0392b" }}>
        {record.z} {copied && <span style={{ fontSize: "0.65rem", color: "#27ae60" }}>복사됨!</span>}
      </div>
      <div style={{ fontSize: "0.88rem" }}>{roadAddr(record)}</div>
      <div style={{ fontSize: "0.78rem", color: "#888" }}>{lotAddr(record)}</div>
      {record.n && <div style={{ fontSize: "0.78rem", color: "#2980b9" }}>{record.n}</div>}
    </li>
  );
}
