import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** Segoe Fluent Icons code points. The control center (E9E9) comes back in 0.3.0. */
const ICON = { settings: "\uE713", focus: "\uE916", rest: "\uEC32", paused: "\uE769" };

function useClock() {
  const [now, setNow] = useState(new Date());
  useEffect(() => {
    const t = setInterval(() => setNow(new Date()), 1000);
    return () => clearInterval(t);
  }, []);
  return now;
}

type Kumidoro = { phase: "idle" | "focus" | "break"; label: string | null; paused: boolean };

function useKumidoro() {
  const [state, setState] = useState<Kumidoro | null>(null);
  useEffect(() => {
    invoke<Kumidoro>("kumidoro_status").then(setState);
    const unlisten = listen<Kumidoro>("kumidoro", (e) => setState(e.payload));
    return () => {
      unlisten.then((f) => f());
    };
  }, []);
  return state;
}

function kumidoroParts(k: Kumidoro): [string, string] {
  if (k.paused) return [ICON.paused, "pysäytetty"];
  if (k.phase === "break") return [ICON.rest, "tauko"];
  return [ICON.focus, `fokus${k.label ? ` · ${k.label}` : ""}`];
}

export function App() {
  const now = useClock();
  const kd = useKumidoro();
  const time = now.toLocaleTimeString("fi-FI", { hour: "2-digit", minute: "2-digit" });
  const date = now.toLocaleDateString("fi-FI", { weekday: "short", day: "numeric", month: "numeric" });

  return (
    <div
      class="bar"
      onContextMenu={(e) => {
        e.preventDefault();
        if (e.ctrlKey) invoke("quit");
      }}
    >
      <div className="left">
        {kd && kd.phase !== "idle" && (
          <span className={`kd ${kd.phase}`}>
            <span class="glyph">{kumidoroParts(kd)[0]}</span>
            {kumidoroParts(kd)[1]}
          </span>
        )}
      </div>

      <div class="center" />

      <div className="right">
        <button class="icon" title="Asetukset" onClick={() => invoke("open_settings")}>
          {ICON.settings}
        </button>
        <span class="clock">
          {date} <strong>{time}</strong>
        </span>
      </div>
    </div>
  );
}
