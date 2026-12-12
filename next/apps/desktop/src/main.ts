import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";
import { disableBrowserMenu } from "./lib/nativeMenu";

disableBrowserMenu(window);

const target = document.getElementById("app");
if (!target) throw new Error("Falta el elemento #app");

export default mount(App, { target });
