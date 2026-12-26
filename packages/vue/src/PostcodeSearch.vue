<template>
  <div>
    <div style="display:flex;gap:0.5rem;flex-wrap:wrap;margin-bottom:0.5rem">
      <label for="pkr-sido" style="display:none">시도</label>
      <select id="pkr-sido" aria-label="시도" :value="sido" @change="onSidoChange">
        <option value="">시/도 선택</option>
        <option v-for="[v, label] in SIDO_OPTIONS" :key="v" :value="v">{{ label }}</option>
      </select>

      <label for="pkr-sigungu" style="display:none">시군구</label>
      <select id="pkr-sigungu" aria-label="시군구" :disabled="sigunguDisabled" @change="onSigunguChange">
        <option value="">시/군/구 선택</option>
        <option v-for="sg in sigunguList" :key="sg" :value="sg">{{ sg }}</option>
      </select>

      <input
        type="search"
        aria-label="주소 검색"
        placeholder="도로명, 동명, 건물명, 우편번호 입력..."
        :disabled="searchDisabled"
        style="flex:1 1 220px"
        @input="onInput"
      />
    </div>

    <div style="font-size:0.78rem;color:#888;margin-bottom:0.5rem">{{ status }}</div>

    <ul style="list-style:none;padding:0;margin:0">
      <li
        v-for="(r, i) in results"
        :key="i"
        style="cursor:pointer;padding:0.75rem;margin-bottom:0.4rem;background:#fff;border-radius:6px;box-shadow:0 1px 3px rgba(0,0,0,.08)"
        @click="handleSelect(r)"
      >
        <div style="font-weight:800;font-size:1.2rem;color:#c0392b">{{ r.z }}</div>
        <div style="font-size:0.88rem">{{ roadAddr(r) }}</div>
        <div style="font-size:0.78rem;color:#888">{{ lotAddr(r) }}</div>
        <div v-if="r.n" style="font-size:0.78rem;color:#2980b9">{{ r.n }}</div>
      </li>
    </ul>
  </div>
</template>

<script setup lang="ts">
import { ref } from "vue";
import { roadAddr, lotAddr, type PostcodeRecord } from "@nikescar/postcode-kr-core";
import { usePostcodeSearch } from "./usePostcodeSearch.js";

const props = withDefaults(defineProps<{
  repo?: string;
  onSelect: (record: PostcodeRecord) => void;
}>(), { repo: "nikescar/postcode-kr" });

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

const sido = ref("");

const { sigunguList, sigunguDisabled, results, status, searchDisabled, selectSido, selectSigungu, search } =
  usePostcodeSearch(props.repo);

function onSidoChange(e: Event) {
  const val = (e.target as HTMLSelectElement).value;
  sido.value = val;
  selectSido(val);
}

function onSigunguChange(e: Event) {
  const val = (e.target as HTMLSelectElement).value;
  if (sido.value && val) selectSigungu(sido.value, val);
}

function onInput(e: Event) {
  search((e.target as HTMLInputElement).value);
}

function handleSelect(r: PostcodeRecord) {
  props.onSelect(r);
  navigator.clipboard?.writeText(r.z).catch(() => {});
}
</script>
