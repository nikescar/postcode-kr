import { ref, computed, onMounted } from "vue";
import {
  fetchManifest, fetchSigungu, SearchIndex,
  type Manifest, type PostcodeRecord,
} from "@nikescar/postcode-kr-core";

export function usePostcodeSearch(repo: string) {
  const manifest = ref<Manifest | null>(null);
  const selectedSido = ref("");
  const records = ref<PostcodeRecord[]>([]);
  const results = ref<PostcodeRecord[]>([]);
  const status = ref("시/도 → 시/군/구를 선택하세요.");
  const searchDisabled = ref(true);
  let idx: SearchIndex | null = null;
  let timer: ReturnType<typeof setTimeout> | null = null;

  onMounted(() => {
    fetchManifest(repo)
      .then(m => { manifest.value = m; })
      .catch(() => { status.value = "매니페스트 로드 실패."; });
  });

  const sigunguList = computed<string[]>(() =>
    manifest.value && selectedSido.value
      ? (manifest.value[selectedSido.value] ?? [])
      : []
  );

  const sigunguDisabled = computed(() => !selectedSido.value);

  function selectSido(sido: string) {
    selectedSido.value = sido;
    records.value = [];
    results.value = [];
    searchDisabled.value = true;
    status.value = sido ? "시/군/구를 선택하세요." : "시/도 → 시/군/구를 선택하세요.";
    idx = null;
  }

  async function selectSigungu(sido: string, sigungu: string) {
    status.value = `${sigungu} 데이터 로딩 중…`;
    searchDisabled.value = true;
    results.value = [];
    idx = null;
    try {
      const recs = await fetchSigungu(repo, sido, sigungu);
      idx = new SearchIndex(recs);
      records.value = recs;
      status.value = `${recs.length.toLocaleString()}개 주소 로드 완료. 검색어를 입력하세요.`;
      searchDisabled.value = false;
    } catch (e) {
      status.value = `오류: ${(e as Error).message}`;
    }
  }

  function search(query: string) {
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => {
      const q = query.trim();
      if (!q || !idx) { results.value = []; return; }
      const hits = idx.search(q, { limit: 300 });
      results.value = hits.slice(0, 100);
      status.value = hits.length
        ? `${hits.length.toLocaleString()}개 결과${hits.length > 100 ? " (상위 100개 표시)" : ""}.`
        : "결과 없음.";
    }, 180);
  }

  return {
    manifest, sigunguList, sigunguDisabled,
    records, results, status, searchDisabled,
    selectSido, selectSigungu, search,
  };
}
