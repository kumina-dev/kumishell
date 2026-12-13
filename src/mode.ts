import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Mode = "koodaus" | "fokus" | "vapaa";

export const MODE_NAMES: Record<Mode, string> = {
  koodaus: "Koodaus",
  fokus: "Fokus",
  vapaa: "Vapaa",
};

export function useMode() {
  const [mode, setMode] = useState<Mode>("vapaa");
  useEffect(() => {
    invoke<Mode>("mode_get").then(setMode);
    const unlisten = listen<Mode>("mode", (e) => setMode(e.payload));
    return () => {
      unlisten.then((f) => f());
    };
  }, []);
  return mode;
}
