// A README click opens a standalone page, even with JavaScript disabled.
export function renderFilm({ en, portrait, name }) {
  const t = (zh, english) => en ? english : zh;
  const home = portrait ? '../../' : '../';
  const root = home + (en ? '../' : '');
  const other = root + (en ? '' : 'en/') + (portrait ? 'watch/portrait/' : 'watch/');
  const landscapeLabel = t('横屏', 'Landscape');
  const portraitLabel = t('竖屏', 'Portrait');
  const title = t('Jotiva 产品演示', 'Jotiva product film') + ' · ' + (portrait ? portraitLabel : landscapeLabel);
  return `<!doctype html>
<html lang="${t('zh-CN', 'en')}">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>${title}</title>
  <link rel="icon" href="${root}assets/jot.svg">
  <link rel="stylesheet" href="${root}watch.css">
</head>
<body>
  <header>
    <a class="home" href="${home}" aria-label="${t('返回 Jotiva 官网', 'Jotiva home')}"><img src="${root}assets/jot.svg" alt="" width="38" height="38">Jotiva</a>
    <nav aria-label="${t('画面方向', 'Video orientation')}">
      <a href="${home}watch/"${portrait ? '' : ' aria-current="page"'}>${landscapeLabel}</a>
      <a href="${home}watch/portrait/"${portrait ? ' aria-current="page"' : ''}>${portraitLabel}</a>
    </nav>
    <a class="language" href="${other}" lang="${t('en', 'zh-CN')}">${t('English', '中文')}</a>
  </header>
  <main>
    <div class="frame${portrait ? ' portrait' : ''}">
      <video controls playsinline preload="metadata" poster="${root}assets/lake.webp" src="${root}assets/${name}" aria-label="${title}"></video>
      <button hidden type="button">${t('打开声音', 'Turn on sound')}</button>
    </div>
  </main>
  <script>
    const film = document.querySelector('video');
    const sound = document.querySelector('button');
    sound.onclick = () => { film.muted = false; film.focus(); };
    film.onvolumechange = () => { if (!film.muted) sound.hidden = true; };
    film.onpause = () => { sound.hidden = true; };
    if (!matchMedia('(prefers-reduced-motion: reduce)').matches && !navigator.connection?.saveData) {
      film.play().catch(error => {
        if (error.name !== 'NotAllowedError') return;
        film.muted = true;
        film.play().then(() => { sound.hidden = !film.muted; })
          .catch(() => { film.muted = false; });
      });
    }
  </script>
</body>
</html>
`;
}
