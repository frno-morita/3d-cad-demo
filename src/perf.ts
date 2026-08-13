import { mount } from "svelte";

import "./app.css";
import PerfPage from "$lib/components/PerfPage.svelte";

const target = document.getElementById("app");
if (!target) {
  throw new Error("Aurora /perf: #app mount point not found");
}

export default mount(PerfPage, { target });
