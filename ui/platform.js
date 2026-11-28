// Loaded synchronously in <head> so platform styling applies before first paint.
(function () {
  const isMac = /Mac/i.test(navigator.platform || navigator.userAgent);
  if (!isMac) return;
  const root = document.documentElement;
  root.classList.add("platform-mac");
  window.LDM_PLATFORM = "macos";

  const PRODUCT = "Mac Download Manager";
  document.addEventListener("DOMContentLoaded", () => {
    if (document.title.includes("Linux Download Manager")) document.title = PRODUCT;
    for (const node of document.querySelectorAll("[data-product-name]")) node.textContent = PRODUCT;
    // macOS shows shortcuts with the Command key.
    for (const kbd of document.querySelectorAll("kbd")) {
      kbd.textContent = kbd.textContent.replace(/Ctrl\s*\+?\s*/g, "⌘").replace(/\s+/g, "");
    }
    // The main window has no native title bar: its header moves the window.
    for (const node of document.querySelectorAll("[data-mac-drag]")) {
      node.setAttribute("data-tauri-drag-region", "");
    }
  });
})();
