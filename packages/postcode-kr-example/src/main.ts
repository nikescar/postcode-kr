import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { createApp } from "vue";
import ReactDemo from "./ReactDemo.js";
import VueDemo from "./VueDemo.vue";

// Mount React component
const reactEl = document.getElementById("react-root");
if (reactEl) {
  createRoot(reactEl).render(createElement(ReactDemo));
}

// Mount Vue component
const vueEl = document.getElementById("vue-root");
if (vueEl) {
  createApp(VueDemo).mount(vueEl);
}
