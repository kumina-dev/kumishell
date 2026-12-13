import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useMode, MODE_NAMES } from "./mode";

type NowPlaying = { title: string; artist: string; playing: boolean };

function useClock() {
  const [now, setNow] = useState(new Date());
  useEffect(() => {
    const t = setInterval(() => setNow(new Date()), 1000);
    return () => clearInterval(t);
  }, []);
  return now;
}

function useNowPlaying() {
  const [np, setNp] = useState<NowPlaying | null>(null);
  useEffect(() => {
    invoke<NowPlaying>("now_playing").then(setNp);
    const unlisten = listen<NowPlaying>("now-playing", (e) => setNp(e.payload));
    return () => {
      unlisten.then((f) => f());
    };
  }, []);
  return np;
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

function kumidoroText(k: Kumidoro) {
  if (k.paused) return "pysäytetty";
  if (k.phase === "break") return "○ tauko";
  return `● fokus${k.label ? ` · ${k.label}` : ""}`;
}

export function App() {
  const now = useClock();
  const np = useNowPlaying();
  const kd = useKumidoro();
  const mode = useMode();
  const time = now.toLocaleTimeString("fi-FI", { hour: "2-digit", minute: "2-digit" });
  const date = now.toLocaleDateString("fi-FI", { weekday: "short", day: "numeric", month: "numeric" });
  const media = (action: string) => invoke("media_action", { action });

  return (
    <div
      class="bar"
      onContextMenu={(e) => {
        e.preventDefault();
        if (e.ctrlKey) invoke("quit");
      }}
    >
      <div className="left">
        <span class="mode" onClick={() => invoke("mode_next")}>{MODE_NAMES[mode]}</span>
        {kd && kd.phase !== "idle" && <span className={`kd ${kd.phase}`}>{kumidoroText(kd)}</span>}
      </div>

      <div class="center">
        {date} <strong>{time}</strong>
      </div>

      <div className="right">
        {mode !== "fokus" && np?.title && (
          <div className="media">
            <span className="track">
              {np.title}
              <span className="artist"> · {np.artist}</span>
            </span>
            <button onClick={() => media("prev")}>⏮︎</button>
            <button onClick={() => media("toggle")}>{np.playing ? "⏸︎" : "▶︎"}</button>
            <button onClick={() => media("next")}>⏭︎</button>
          </div>
        )}
      </div>
    </div>
  );
}
