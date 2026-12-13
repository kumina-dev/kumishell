import { render } from "preact";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { App } from "./App";
import { Dock } from "./Dock";
import { Desktop } from "./Desktop";
import "./App.css";

const label = getCurrentWindow().label;
const View = label === "dock" ? Dock : label === "desktop" ? Desktop : App;
render(<View />, document.getElementById("app")!);
