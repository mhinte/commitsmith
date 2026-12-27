// Sets the theme before the first paint. Classic script (not a module): the
// server's CSP allows only 'self' scripts, so this file replaces an inline one.
(function () {
  var mode = "system";
  try {
    var stored = localStorage.getItem("commitsmith.theme");
    if (stored === "light" || stored === "dark" || stored === "system") {
      mode = stored;
    }
  } catch (e) {
    // Storage blocked (private mode): fall through to the system preference.
  }
  var dark =
    mode === "dark" ||
    (mode === "system" &&
      typeof window.matchMedia === "function" &&
      window.matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.setAttribute("data-theme", dark ? "dark" : "light");
  var meta = document.querySelector('meta[name="theme-color"]');
  if (meta) {
    meta.setAttribute("content", dark ? "#11131a" : "#f4f5f9");
  }
})();
