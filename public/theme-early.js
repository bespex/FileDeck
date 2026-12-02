// Runs before the app: puts the colour theme, style and language last used on the page, so that the
// first picture is already right (src/theme.ts and src/i18n.ts keep them in localStorage and check
// them against the settings once they run). A file of its own: the content security policy allows no
// inline script.
try {
  var saved = JSON.parse(localStorage.getItem("filedeck.theme") || "null");
  // Nothing stored yet (first start): the default of src/theme.ts, DEFAULT_APPEARANCE (D33)
  if (!saved) saved = { "data-sx-theme": "graphite", "data-sx-shape": "soft", "data-sx-structure": "surfaces", "data-sx-chrome": "flat", "data-sx-emphasis": "strong", "data-sx-density": "normal", "data-sx-color": "tinted", "data-sx-effects": "rich" };
  for (var name in saved) if (name.indexOf("data-sx-") === 0) document.documentElement.setAttribute(name, saved[name]);
  var lang = localStorage.getItem("filedeck.lang");
  if (lang) document.documentElement.lang = lang;
} catch (e) {}
