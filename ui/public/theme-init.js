(function () {
  try {
    var saved = localStorage.getItem('bitchord-theme');
    var theme =
      saved === 'light' || saved === 'dark'
        ? saved
        : saved === 'system'
          ? window.matchMedia('(prefers-color-scheme: dark)').matches
            ? 'dark'
            : 'light'
          : 'dark';
    document.documentElement.setAttribute('data-theme', theme);
    if (window.location.search.indexOf('window=miniplayer') !== -1) {
      document.documentElement.setAttribute('data-window', 'miniplayer');
    }
  } catch (e) {}
})();
