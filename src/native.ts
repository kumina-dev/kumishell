/**
 * Make every window behave like a native one rather than a web page. Tauri's config already turns
 * off browser shortcuts (F5, Ctrl+R, …) and zoom; this covers the rest.
 */
export function feelNative() {
  const editable = (t: EventTarget | null) => t instanceof HTMLInputElement || t instanceof HTMLTextAreaElement;
  document.addEventListener("contextmenu", (e) => e.preventDefault());
  document.addEventListener("selectstart", (e) => !editable(e.target) && e.preventDefault());
  document.addEventListener("dragstart", (e) => e.preventDefault());
}
