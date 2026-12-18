import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import "./Dock.css";

type Item = { id: string; name: string; icon: string | null; pinned: boolean; running: boolean };
/** `order` is the pinned ids in their live, dragged order. */
type Drag = { id: string; startX: number; moved: boolean; order: string[] };

/** How far the pointer has to move before a press becomes a drag. */
const DRAG_THRESHOLD = 5;

export function Dock() {
  const [items, setItems] = useState<Item[]>([]);
  const ref = useRef<HTMLDivElement>(null);
  const drag = useRef<Drag | null>(null);
  const [dragging, setDragging] = useState<string | null>(null);
  // While a drag or its save is in progress, polled results would undo the new order.
  const busy = useRef(false);
  const suppressClick = useRef(false);

  const load = () =>
    invoke<Item[]>("dock_items").then((next) => {
      if (!busy.current) setItems(next);
    });

  useEffect(() => {
    load();
    const t = setInterval(load, 1000);
    return () => clearInterval(t);
  }, []);

  useLayoutEffect(() => {
    if (ref.current) invoke("dock_resize", { width: ref.current.offsetWidth + 16 });
  }, [items.length]);

  const pinned = items.filter((i) => i.pinned);
  const others = items.filter((i) => !i.pinned);

  const onPointerMove = (e: PointerEvent) => {
    const d = drag.current;
    if (!d) return;
    if (!d.moved) {
      if (Math.abs(e.clientX - d.startX) < DRAG_THRESHOLD) return;
      d.moved = true;
      busy.current = true;
      setDragging(d.id);
    }
    // The new slot is the number of other pinned tiles whose centre is left of the pointer.
    const tiles = [...(ref.current?.querySelectorAll<HTMLElement>("[data-pin]") ?? [])];
    const index = tiles.filter((t) => {
      if (t.dataset.pin === d.id) return false;
      const r = t.getBoundingClientRect();
      return r.left + r.width / 2 < e.clientX;
    }).length;
    const from = d.order.indexOf(d.id);
    if (from === index) return;
    const order = d.order.filter((id) => id !== d.id);
    order.splice(index, 0, d.id);
    d.order = order;
    setItems((cur) => {
      const pins = order.map((id) => cur.find((i) => i.id === id)).filter((i): i is Item => !!i);
      return [...pins, ...cur.filter((i) => !i.pinned)];
    });
  };

  const onPointerUp = () => {
    const d = drag.current;
    drag.current = null;
    if (!d?.moved) return;
    suppressClick.current = true;
    setDragging(null);
    invoke("dock_reorder", { ids: d.order }).finally(() => {
      busy.current = false;
      load();
    });
  };

  const tile = (i: Item) => (
    <button
      key={i.id}
      class={`item${dragging === i.id ? " dragging" : ""}`}
      title={i.name}
      data-pin={i.pinned ? i.id : undefined}
      onPointerDown={(e) => {
        if (!i.pinned || e.button !== 0) return;
        drag.current = { id: i.id, startX: e.clientX, moved: false, order: pinned.map((p) => p.id) };
        e.currentTarget.setPointerCapture(e.pointerId);
      }}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={onPointerUp}
      onClick={() => {
        if (suppressClick.current) {
          suppressClick.current = false;
          return;
        }
        invoke("dock_activate", { id: i.id });
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        invoke("dock_menu", { id: i.id, pinned: i.pinned });
      }}
    >
      {i.icon ? <img src={convertFileSrc(i.icon)} alt="" draggable={false} /> : <span class="letter">{i.name[0]}</span>}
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
