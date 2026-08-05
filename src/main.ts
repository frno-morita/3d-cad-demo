import { mount } from "svelte";

import "./app.css";
import AppShell from "$lib/components/AppShell.svelte";

const target = document.getElementById("app");
if (!target) {
  throw new Error("Aurora: #app mount point not found");
}

export default mount(AppShell, { target });
