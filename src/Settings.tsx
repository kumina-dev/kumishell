import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getVersion } from "@tauri-apps/api/app";
import "./Settings.css";

type Pin = { name: string; appId?: string; exe: string; icon?: string };
type Settings = {
  pins: Pin[];
  projects: string[];
  linearApiKey: string | null;
  calendarIcs: string | null;
  focusMinutes: number;
  breakMinutes: number;
};

const patch = (changes: Partial<Settings>) => invoke<Settings>("settings_patch", { patch: changes });

/** A text field that saves when it loses focus or Enter is pressed, not on every key. */
function Field(props: { value: string | null; type?: string; placeholder?: string; onSave: (v: string) => void }) {
  return (
    <input
      key={props.value ?? ""}
      type={props.type ?? "text"}
      defaultValue={props.value ?? ""}
      placeholder={props.placeholder}
      spellcheck={false}
      onChange={(e) => props.onSave(e.currentTarget.value)}
      onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
    />
  );
}

function Minutes(props: { label: string; value: number; onSave: (v: number) => void }) {
  return (
    <label class="row">
      <span>{props.label}</span>
      <span class="minutes">
        <input
          key={props.value}
          type="number"
          min={1}
          defaultValue={String(props.value)}
          onChange={(e) => props.onSave(Math.max(1, Math.round(Number(e.currentTarget.value) || 1)))}
          onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
        />
        min
      </span>
    </label>
  );
}

export function SettingsView() {
  const [s, setS] = useState<Settings | null>(null);
  const [version, setVersion] = useState("");
  const [newProject, setNewProject] = useState("");
  const [wallpaper, setWallpaper] = useState<string | null>(null);
  const [wallpaperError, setWallpaperError] = useState<string | null>(null);

  useEffect(() => {
    invoke<Settings>("settings_get").then(setS);
    getVersion().then(setVersion);
    invoke<string | null>("wallpaper_get").then(setWallpaper);
    const unlisten = listen<Settings>("settings", (e) => setS(e.payload));
    return () => {
      unlisten.then((f) => f());
    };
  }, []);

  if (!s) return null;

  const renamePin = (index: number, name: string) => {
    if (!name.trim()) return;
    patch({ pins: s.pins.map((p, i) => (i === index ? { ...p, name: name.trim() } : p)) });
  };
  const removePin = (index: number) => patch({ pins: s.pins.filter((_, i) => i !== index) });

  const pickWallpaper = () => {
    setWallpaperError(null);
    invoke<string | null>("wallpaper_pick")
      .then((path) => path && setWallpaper(path))
      .catch(() => setWallpaperError("Taustakuvan vaihtaminen epäonnistui."));
  };

  const addProject = () => {
    const name = newProject.trim();
    if (!name || s.projects.includes(name)) return;
    patch({ projects: [...s.projects, name] });
    setNewProject("");
  };

  return (
    <div class="settings">
      <h1>Asetukset</h1>

      <section>
        <h2>Taustakuva</h2>
        <div class="row">
          <div class="pin">
            <span>{wallpaper ? wallpaper.split("\\").pop() : "Ei taustakuvaa"}</span>
            {wallpaper && <span class="sub">{wallpaper}</span>}
          </div>
          <button onClick={pickWallpaper}>Selaa…</button>
        </div>
        {wallpaperError && <p class="hint">{wallpaperError}</p>}
      </section>

      <section>
        <h2>Pinnit</h2>
        <p class="hint">Järjestystä voi vaihtaa raahaamalla dockissa, ja appeja pinnataan oikealla klikillä.</p>
        {s.pins.length === 0 && <p class="empty">Ei pinnattuja appeja.</p>}
        {s.pins.map((p, i) => (
          <div class="row" key={p.exe}>
            <div class="pin">
              <Field value={p.name} onSave={(v) => renamePin(i, v)} />
              <span class="sub">{p.exe}</span>
            </div>
            <button onClick={() => removePin(i)}>Irrota</button>
          </div>
        ))}
      </section>

      <section>
        <h2>Projektit</h2>
        <p class="hint">Kansiot kohteesta %USERPROFILE%\Projects, avautuvat VS Codeen.</p>
        {s.projects.map((name) => (
          <div class="row" key={name}>
            <span>{name}</span>
            <button onClick={() => patch({ projects: s.projects.filter((x) => x !== name) })}>Poista</button>
          </div>
        ))}
        <div class="row">
          <input
            value={newProject}
            placeholder="Kansion nimi"
            spellcheck={false}
            onInput={(e) => setNewProject(e.currentTarget.value)}
            onKeyDown={(e) => e.key === "Enter" && addProject()}
          />
          <button onClick={addProject}>Lisää</button>
        </div>
      </section>

      <section>
        <h2>Linear</h2>
        <label class="row">
          <span>API-avain</span>
          <Field
            type="password"
            value={s.linearApiKey}
            placeholder="lin_api_…"
            onSave={(v) => patch({ linearApiKey: v })}
          />
        </label>
      </section>

      <section>
        <h2>Kalenteri</h2>
        <label class="row">
          <span>iCal-URL</span>
          <Field value={s.calendarIcs} placeholder="https://…/basic.ics" onSave={(v) => patch({ calendarIcs: v })} />
        </label>
      </section>

      <section>
        <h2>Kumidoro</h2>
        <Minutes label="Fokus" value={s.focusMinutes} onSave={(v) => patch({ focusMinutes: v })} />
        <Minutes label="Tauko" value={s.breakMinutes} onSave={(v) => patch({ breakMinutes: v })} />
      </section>

      <section>
        <h2>Tietoja</h2>
        <div class="row">
          <span>kumishell</span>
          <span class="sub">versio {version}</span>
        </div>
        <p class="hint">PolyForm Strict 1.0.0 -lisenssi.</p>
      </section>
    </div>
  );
}
