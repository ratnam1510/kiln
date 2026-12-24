// Runs before the first paint, so the page never flashes the wrong theme.
let saved = null;
try { saved = localStorage.getItem("kiln-theme"); } catch {}
document.documentElement.dataset.theme = saved || (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light");
