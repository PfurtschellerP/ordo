// Runs before the app (index.html): the service worker, and the chosen colour theme before
// the first paint (no flash of the wrong theme). A file, not inline, for the Content
// Security Policy.
// [impl->dsn~offline-app-shell~3]
// A registration that fails (no network at the first load, a server restarting) is tried
// again every 30 seconds and when the network returns, so the app shell still gets kept.
if ("serviceWorker" in navigator) {
  const register = () =>
    navigator.serviceWorker.register("/sw.js").catch(() => {
      setTimeout(register, 30000);
    });
  register();
  addEventListener("online", register);
}
// Apply the chosen colour theme before the first paint (no flash of the wrong theme).
try { const t = localStorage.getItem("ordo.theme"); if (t) document.documentElement.dataset.theme = t; } catch (e) {}
