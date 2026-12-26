import { useState, useEffect, useRef, useCallback } from "react";
import {
  fetchManifest, fetchSigungu, SearchIndex,
  type Manifest, type PostcodeRecord,
} from "@nikescar/postcode-kr-core";

interface State {
  manifest: Manifest | null;
  selectedSido: string;
  records: PostcodeRecord[];
  results: PostcodeRecord[];
  status: string;
  searchDisabled: boolean;
}

export interface UsePostcodeSearchReturn {
  manifest: Manifest | null;
  sigunguList: string[];
  records: PostcodeRecord[];
  results: PostcodeRecord[];
  status: string;
  searchDisabled: boolean;
  sigunguDisabled: boolean;
  selectSido: (sido: string) => void;
  selectSigungu: (sido: string, sigungu: string) => void;
  search: (query: string) => void;
}

export function usePostcodeSearch(repo: string): UsePostcodeSearchReturn {
  const [state, setState] = useState<State>({
    manifest: null,
    selectedSido: "",
    records: [],
    results: [],
    status: "시/도 → 시/군/구를 선택하세요.",
    searchDisabled: true,
  });
  const idxRef = useRef<SearchIndex | null>(null);
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    fetchManifest(repo)
      .then(m => setState(s => ({ ...s, manifest: m })))
      .catch(() => setState(s => ({ ...s, status: "매니페스트 로드 실패." })));
  }, [repo]);

  const selectSido = useCallback((sido: string) => {
    setState(s => ({
      ...s,
      selectedSido: sido,
      records: [],
      results: [],
      searchDisabled: true,
      status: sido ? "시/군/구를 선택하세요." : "시/도 → 시/군/구를 선택하세요.",
    }));
    idxRef.current = null;
  }, []);

  const selectSigungu = useCallback(async (sido: string, sigungu: string) => {
    setState(s => ({ ...s, status: `${sigungu} 데이터 로딩 중…`, searchDisabled: true, results: [] }));
    idxRef.current = null;
    try {
      const recs = await fetchSigungu(repo, sido, sigungu);
      idxRef.current = new SearchIndex(recs);
      setState(s => ({
        ...s,
        records: recs,
        status: `${recs.length.toLocaleString()}개 주소 로드 완료. 검색어를 입력하세요.`,
        searchDisabled: false,
      }));
    } catch (e) {
      setState(s => ({ ...s, status: `오류: ${(e as Error).message}` }));
    }
  }, [repo]);

  const search = useCallback((query: string) => {
    if (timerRef.current) clearTimeout(timerRef.current);
    timerRef.current = setTimeout(() => {
      const q = query.trim();
      if (!q || !idxRef.current) {
        setState(s => ({ ...s, results: [] }));
        return;
      }
      const hits = idxRef.current.search(q, { limit: 300 });
      setState(s => ({
        ...s,
        results: hits.slice(0, 100),
        status: hits.length
          ? `${hits.length.toLocaleString()}개 결과${hits.length > 100 ? " (상위 100개 표시)" : ""}.`
          : "결과 없음.",
      }));
    }, 180);
  }, []);

  const sigunguList = state.manifest && state.selectedSido
    ? (state.manifest[state.selectedSido] ?? [])
    : [];

  return {
    manifest: state.manifest,
    sigunguList,
    records: state.records,
    results: state.results,
    status: state.status,
    searchDisabled: state.searchDisabled,
    sigunguDisabled: !state.selectedSido,
    selectSido,
    selectSigungu,
    search,
  };
}
