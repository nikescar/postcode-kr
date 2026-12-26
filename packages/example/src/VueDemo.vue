<template>
  <div>
    <PostcodeSearch :on-select="onSelect" />
    <div v-if="selected"
         style="margin-top:0.75rem;padding:0.6rem 0.75rem;background:#fafafa;border:1px solid #eee;border-radius:6px;font-size:0.82rem">
      <strong>{{ selected.z }}</strong> — {{ selected.s }} {{ selected.g }}
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref } from "vue";
import { PostcodeSearch } from "@nikescar/postcode-kr-vue";
import type { PostcodeRecord } from "@nikescar/postcode-kr-core";

const selected = ref<PostcodeRecord | null>(null);
function onSelect(r: PostcodeRecord) { selected.value = r; }
</script>
