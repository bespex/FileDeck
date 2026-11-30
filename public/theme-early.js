// Runs before the app: puts the colour theme, style and language last used on the page, so that the
// first picture is already right (src/theme.ts and src/i18n.ts keep them in localStorage and check
// them against the settings once they run). A file of its own: the content security policy allows no
// inline script.
try {
  var saved = JSON.parse(localStorage.getItem("quaideck.theme") || "null");
  if (saved) {
    for (var name in saved) if (name.indexOf("data-sx-") === 0) document.documentElement.setAttribute(name, saved[name]);
  }
  var lang = localStorage.getItem("quaideck.lang");
  if (lang) document.documentElement.lang = lang;
} catch (e) {}
