import { render } from "preact";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { App } from "./App";
import { Dock } from "./Dock";
import { Desktop } from "./Desktop";
import { SettingsView } from "./Settings";
import "./App.css";

const VIEWS = { dock: Dock, desktop: Desktop, settings: SettingsView };
const View = VIEWS[getCurrentWindow().label as keyof typeof VIEWS] ?? App;
render(<View />, document.getElementById("app")!);
