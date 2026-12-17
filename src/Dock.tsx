import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import "./Dock.css";

type Item = { id: string; name: string; icon: string | null; pinned: boolean; running: boolean };

export function Dock() {
  const [items, setItems] = useState<Item[]>([]);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const load = () => invoke<Item[]>("dock_items").then(setItems);
    load();
    const t = setInterval(load, 1000);
    return () => clearInterval(t);
  }, []);

  useLayoutEffect(() => {
    if (ref.current) invoke("dock_resize", { width: ref.current.offsetWidth + 16 });
  }, [items.length]);

  const pinned = items.filter((i) => i.pinned);
  const others = items.filter((i) => !i.pinned);

  const tile = (i: Item) => (
    <button
      key={i.id}
      class="item"
      title={i.name}
      onClick={() => invoke("dock_activate", { id: i.id })}
      onContextMenu={(e) => {
        e.preventDefault();
        invoke("dock_menu", { id: i.id, pinned: i.pinned });
      }}
    >
      {i.icon ? <img src={convertFileSrc(i.icon)} alt="" /> : <span class="letter">{i.name[0]}</span>}
      {i.running && <span class="dot" />}
    </button>
  );

  return (
    <div className="dock-wrap">
      <div className="dock" ref={ref}>
        {pinned.map(tile)}
        {others.length > 0 && <span class="sep" />}
        {others.map(tile)}
      </div>
    </div>
  );
}
