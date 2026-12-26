<h1 align="center">postcode-kr</h1>

<p align="center">
  <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/License-MIT-green?style=for-the-badge" alt="License: MIT"></a>
  <a href="scripts/update.py"><img src="https://img.shields.io/badge/python-%233670A0.svg?style=for-the-badge&logo=python&logoColor=ffdd54" alt="Python"></a>
  <a href="web/index.html"><img src="https://img.shields.io/badge/javascript-%23323330.svg?style=for-the-badge&logo=javascript&logoColor=%23F7DF1E" alt="JavaScript"></a>
  <a href="packages/react"><img src="https://img.shields.io/badge/react-%2320232a.svg?style=for-the-badge&logo=react&logoColor=%2361DAFB" alt="React"></a>
  <a href="packages/vue"><img src="https://img.shields.io/badge/vuejs-%2335495e.svg?style=for-the-badge&logo=vuedotjs&logoColor=%234FC08D" alt="Vue.js"></a>
  <a href=".github/workflows/update.yml"><img src="https://img.shields.io/badge/github%20actions-%232671E5.svg?style=for-the-badge&logo=githubactions&logoColor=white" alt="GitHub Actions"></a>
  <a href="https://cdn.jsdelivr.net/gh/nikescar/postcode-kr@release/manifest.json"><img src="https://img.shields.io/badge/jsDelivr-%23FF5627.svg?style=for-the-badge&logo=jsdelivr&logoColor=white" alt="jsDelivr"></a>
</p>

**한국 우정사업본부 도로명·지번주소 우편번호 데이터를 브라우저에서 바로 검색하는 경량 오프라인 도구. 별도 서버 없이 `index.html` 하나로 동작하며, 매주 자동 갱신됩니다.**

<table>
<tr><td><b>서버 불필요</b></td><td>모든 검색은 브라우저 안에서 처리됩니다. <code>index.html</code>을 열면 끝입니다.</td></tr>
<tr><td><b>시/군/구 단위 분할 로딩</b></td><td>전국을 한 번에 받지 않고 선택한 시/군/구 데이터만 다운로드합니다. 파일 하나당 수십 KB 수준입니다.</td></tr>
<tr><td><b>매주 자동 갱신</b></td><td>GitHub Actions가 매주 월요일 우정사업본부 고시를 감지하고, 변경 시 데이터를 자동으로 재생성·배포합니다.</td></tr>
<tr><td><b>압축 포맷 v2</b></td><td>lookup table + sparse rows 구조로 원본 CSV 대비 90% 이상 압축됩니다. <code>sigungu</code>가 헤더로 승격되어 각 행의 중복 필드를 제거합니다.</td></tr>
<tr><td><b>우편번호 복사</b></td><td>결과 항목을 클릭하면 우편번호가 클립보드에 복사됩니다.</td></tr>
<tr><td><b>React / Vue 패키지</b></td><td><code>@nikescar/postcode-kr-react</code>, <code>@nikescar/postcode-kr-vue</code> 패키지로 기존 프로젝트에 쉽게 통합합니다.</td></tr>
</table>

---

## 원본 데이터

**출처**: [우정사업본부](https://www.epost.go.kr/) — `zipcode_DB.zip` (CSV, `|` 구분자, 행당 24컬럼)

원본 ZIP에서 아래 변환이 적용됩니다.

| 처리 | 내용 |
|------|------|
| **컬럼 축소** | 24개 컬럼 중 15개만 보존 (우편번호·도로명·지번·건물명·행정동 등) |
| **포맷 변환** | CSV → format v2 JSON.gz (lookup table + sparse int rows) |
| **시/도별 분할** | 시/도(sido) 단위로 파싱 후 시/군/구(sigungu)별로 재분할 |
| **파일명** | `{sido_slug}_{sigungu}.json.gz` (예: `seoul_강남구.json.gz`) |
| **매니페스트** | `manifest.json` — 전체 sido → sigungu 목록 |

> 원본 CSV 파일 자체는 이 저장소에 포함되지 않습니다. 라이선스 조건은 우정사업본부 이용약관을 따릅니다.

---

## 스크린샷

![스크린샷](https://raw.githubusercontent.com/nikescar/postcode-kr/main/web/screenshot.png)

---

## 사용

### 로컬 서비스

별도 설치 없이 `release.zip` 하나로 오프라인 사용이 가능합니다.

1. 아래 링크에서 `release.zip`을 다운로드합니다.

   **[⬇ release.zip 다운로드](https://github.com/nikescar/postcode-kr/archive/refs/heads/release.zip)**

2. 압축을 해제합니다.

   ```bash
   unzip release.zip
   ```

3. `index.html`을 브라우저로 엽니다.

   ```bash
   open index.html        # macOS
   xdg-open index.html    # Linux
   # Windows: 탐색기에서 index.html 더블클릭
   ```

4. 시/도 → 시/군/구를 선택하고 주소를 검색합니다.

> `release.zip`에는 `index.html`, FlexSearch, pako, 전국 `data/*.json.gz`, `data/manifest.json`이 포함되어 있습니다. 인터넷 연결 없이도 완전히 동작합니다.

### 소스에서 직접 실행

```bash
git clone https://github.com/nikescar/postcode-kr.git
cd postcode-kr

# 데이터 갱신 (우정사업본부에서 다운로드, 약 150MB)
pip install requests
python3 scripts/update.py

# 브라우저로 열기
open web/index.html
```

---

## 패키지 (GitHub Packages)

React 19 또는 Vue 3 프로젝트에서 `@nikescar/postcode-kr-*` 패키지를 사용하면 jsDelivr CDN을 통해 우편번호를 검색하는 컴포넌트를 쉽게 통합할 수 있습니다.

### 설치

`.npmrc`에 GitHub Packages 레지스트리를 설정합니다.

```ini
@nikescar:registry=https://npm.pkg.github.com
```

```bash
# React
npm install @nikescar/postcode-kr-react @nikescar/postcode-kr-core

# Vue
npm install @nikescar/postcode-kr-vue @nikescar/postcode-kr-core
```

### React 19

```tsx
import { PostcodeSearch } from "@nikescar/postcode-kr-react";
import type { PostcodeRecord } from "@nikescar/postcode-kr-core";

function App() {
  const handleSelect = (record: PostcodeRecord) => {
    console.log(record.z, record.s, record.g);
  };

  return <PostcodeSearch onSelect={handleSelect} />;
}
```

### Vue 3

```vue
<template>
  <PostcodeSearch :on-select="handleSelect" />
</template>

<script setup lang="ts">
import { PostcodeSearch } from "@nikescar/postcode-kr-vue";
import type { PostcodeRecord } from "@nikescar/postcode-kr-core";

function handleSelect(record: PostcodeRecord) {
  console.log(record.z, record.s, record.g);
}
</script>
```

### Props

| Prop | 타입 | 기본값 | 설명 |
|------|------|--------|------|
| `repo` | `string` | `"nikescar/postcode-kr"` | jsDelivr CDN 소스 저장소 |
| `onSelect` | `(record: PostcodeRecord) => void` | — | 항목 클릭 시 호출되는 콜백 |
| `className` | `string` | — | 컨테이너 CSS 클래스 (React only) |

### 패키지 구조

```
packages/
├── postcode-kr-core/     # @nikescar/postcode-kr-core  — 타입, 데이터 fetch, format v2 디코더, FlexSearch 래퍼
├── postcode-kr-react/    # @nikescar/postcode-kr-react — React 19 컴포넌트 + usePostcodeSearch 훅
├── postcode-kr-vue/      # @nikescar/postcode-kr-vue   — Vue 3 SFC + usePostcodeSearch 컴포저블
└── postcode-kr-example/  # 양쪽을 나란히 보여주는 Vite 데모 앱
```

---

## 데이터 포맷

각 `{sido}_{sigungu}.json.gz` 파일은 format v2 구조입니다.

```json
{
  "v": 2,
  "sido": "서울특별시",
  "sigungu": "강남구",
  "meta": {
    "z":  ["06000", "06001", ...],
    "e":  ["", "역삼동", ...],
    "r":  ["강남대로", ...],
    "d":  ["역삼동", ...],
    "ri": ["", ...],
    "h":  ["역삼1동", ...],
    "l":  [...]
  },
  "rows": [
    {"z": 0, "r": 0, "b": 10, "d": 0, "h": 0, "l": 5},
    ...
  ]
}
```

`sigungu`가 헤더에 있으므로 각 행에서 `g` 필드가 생략됩니다. `meta` 배열의 인덱스로 문자열을 복원합니다.

---

## 라이선스

[MIT License](LICENSE-MIT) — 코드 및 변환 스크립트에 적용됩니다.  
우편번호 데이터 원본의 저작권 및 이용 조건은 [우정사업본부](https://www.epost.go.kr/) 이용약관을 따릅니다.
