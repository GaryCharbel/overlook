// Sets the theme before the first paint so a light-theme user never sees a
// dark frame on start. Loaded from <head>; kept external for the CSP.
(function () {
  var choice = null;
  try {
    choice = localStorage.getItem("overlook.theme");
  } catch (e) {
    choice = null;
  }
  var light =
    choice === "light" ||
    (choice !== "dark" &&
      window.matchMedia &&
      window.matchMedia("(prefers-color-scheme: light)").matches);
  document.documentElement.dataset.theme = light ? "light" : "dark";
})();
