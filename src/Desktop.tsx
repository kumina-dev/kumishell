import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./Desktop.css";

type NowPlaying = { title: string; artist: string; playing: boolean; art: string | null };
type Disk = { name: string; free: number; total: number };
type Stats = {
  cpu: number;
  gpu: number;
  ram_used: number;
  ram_total: number;
  disks: Disk[];
  down: number;
  up: number;
};
type Issue = { id: string; title: string; state: string };
type CalEvent = { title: string; start: string; allDay: boolean };
type Agenda = { issues: Issue[]; events: CalEvent[] };

const DAYS: [string, number][] = [["Tänään", 0], ["Huomenna", 1]];

function onDay(events: CalEvent[], offset: number) {
  const d = new Date();
  d.setDate(d.getDate() + offset);
  return events.filter((e) => new Date(e.start).toDateString() === d.toDateString());
}

function useEvent<T>(name: string, initial?: () => Promise<T>) {
  const [value, setValue] = useState<T | null>(null);
  useEffect(() => {
    initial?.().then(setValue);
    const unlisten = listen<T>(name, (e) => setValue(e.payload));
    return () => {
      unlisten.then((f) => f());
    };
  }, []);
  return value;
}

const size = (b: number) => (b >= 1e12 ? `${(b / 1e12).toFixed(1)} TB` : `${Math.round(b / 1e9)} GB`);
const rate = (b: number) => (b >= 1e6 ? `${(b / 1e6).toFixed(1)} MB/s` : `${Math.round(b / 1e3)} KB/s`);
const hm = (iso: string) => new Date(iso).toLocaleTimeString("fi-FI", { hour: "2-digit", minute: "2-digit" });

export function Desktop() {
  const [now, setNow] = useState(new Date());
  const [projects, setProjects] = useState<string[]>([]);
  const np = useEvent<NowPlaying>("now-playing", () => invoke("now_playing"));
  const stats = useEvent<Stats>("system");
  const agenda = useEvent<Agenda>("agenda", () => invoke("agenda"));

  useEffect(() => {
    invoke<string[]>("projects").then(setProjects);
    const unlisten = listen<{ projects: string[] }>("settings", (e) => setProjects(e.payload.projects));
    const t = setInterval(() => setNow(new Date()), 1000);
    return () => {
      clearInterval(t);
      unlisten.then((f) => f());
    };
  }, []);

  const time = now.toLocaleTimeString("fi-FI", { hour: "2-digit", minute: "2-digit" });
  const date = `${now.toLocaleDateString("fi-FI", { weekday: "long" })} ${now.getDate()}.${now.getMonth() + 1}.`;

  return (
    <div className="desk">
      <section className="corner tl">
        <div className="time">{time}</div>
        <div className="date">{date}</div>
      </section>

      <section class="corner tr">
        {agenda &&
          DAYS.map(([label, offset]) => {
            const events = onDay(agenda.events, offset);
            return (
              <div class="day" key={label}>
                <h2>{label}</h2>
                {events.length ? (
                  events.map((e) => (
                    <div class="event" key={e.start + e.title}>
                      <span class="ev-time">{e.allDay ? "koko päivä" : hm(e.start)}</span>
                      {e.title}
                    </div>
                  ))
                ) : (
                  <div class="empty">ei mitään</div>
                )}
              </div>
            );
          })}
      </section>

      <section className="corner bl">
        <h2>Projektit</h2>
        <ul class="projects">
          {projects.map((p) => (
            <li key={p}>
              <button onClick={() => invoke("open_project", { name: p })}>{p}</button>
            </li>
          ))}
        </ul>
        {np?.title && (
          <div class="np">
            {np.art && <img src={np.art} alt="" />}
            <div>
              <div class="np-title">{np.title}</div>
              <div class="np-artist">{np.artist}</div>
            </div>
          </div>
        )}
      </section>

      <section class="corner br">
        {agenda && agenda.issues.length > 0 && (
          <div class="issues">
            <h2>Linear</h2>
            {agenda.issues.map((i) => (
              <div class="issue" key={i.id}>
                <span class="issue-id">{i.id}</span>
                {i.title}
              </div>
            ))}
          </div>
        )}
        {stats && (
          <div class="stats">
            <div>
              CPU {Math.round(stats.cpu)}% · GPU {Math.round(stats.gpu)}% · RAM{" "}
              {Math.round((stats.ram_used / stats.ram_total) * 100)}%
            </div>
            <div>{stats.disks.map((d) => `${d.name} ${size(d.free)}`).join(" · ")} vapaana</div>
            <div>
              <span class="glyph">{"\uE74B"}</span> {rate(stats.down)} · <span class="glyph">{"\uE74A"}</span>{" "}
              {rate(stats.up)}
            </div>
          </div>
        )}
      </section>
    </div>
  );
}
