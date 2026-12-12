import { detectPlatform, chords, matchShortcut } from './shortcuts.js';

const $ = (selector) => document.querySelector(selector);
const all = (selector) => [...document.querySelectorAll(selector)];
const en = document.documentElement.lang === 'en';
const t = (zh, english) => (en ? english : zh);
const reduced = matchMedia('(prefers-reduced-motion: reduce)');

function navigation() {
  const menu = $('#toggle'),
    nav = $('#nav'),
    player = $('#player'),
    video = $('video');
  function setMenu(open) {
    nav.classList.toggle('open', open);
    menu.setAttribute('aria-expanded', String(open));
  }
  menu.setAttribute('aria-controls', 'nav');
  setMenu(false);
  menu.onclick = () => setMenu(!nav.classList.contains('open'));
  document.addEventListener('click', (e) => {
    if (!menu.contains(e.target)) setMenu(false);
  });
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && nav.classList.contains('open')) {
      setMenu(false);
      menu.focus();
    }
  });
  $('#theme').onclick = () => {
    const night = document.body.classList.toggle('night');
    $('#theme').setAttribute('aria-pressed', String(night));
    $('#theme use').setAttribute('href', night ? '#sun' : '#moon');
  };
  all('.play').forEach(
    (b) =>
      (b.onclick = (e) => {
        if (!player.showModal || e.ctrlKey || e.metaKey || e.shiftKey) return;
        e.preventDefault();
        if (!video.src) video.src = video.dataset.file;
        player.showModal();
        video.play().catch(() => {}); // Native controls remain available if autoplay is blocked.
      }),
  );
  $('#close-player').onclick = () => player.close();
  player.onclick = (e) => {
    if (e.target === player) player.close();
  };
  player.onclose = () => video.pause();
}

function tour() {
  const stage = $('#stage'),
    practice = $('#practice'),
    caps = $('#caps'),
    prev = $('#prev'),
    next = $('#next'),
    replay = $('#replay');
  const pages = all('.reel article'),
    stops = all('[data-step]');
  const steps = $('.steps');
  const sticky = matchMedia('(min-width: 821px) and (min-height: 630px)');
  const resultDuration = 1600;
  stage.style.setProperty('--result-duration', resultDuration + 'ms');
  const names = { mac: 'macOS', win: 'Windows', linux: 'Linux' };
  const detected = detectPlatform(navigator);
  let previousStop = -1,
    revealTimer,
    advanceTimer,
    scrollTimer,
    lastY = scrollY;
  let os = detected || 'mac',
    step = 0,
    active = false,
    manual = false;
  const results = [
    t('便签已贴到日历窗口', 'A note is attached to Calendar'),
    t('待办已勾选', 'Task complete'),
    t('已切到 Markdown 源码', 'Markdown source is visible'),
    t('已给出建议，等待确认', 'Folder suggested. You decide.'),
    t('找到了这张书签', 'Bookmark found'),
  ];
  function coach(done = false) {
    stage.classList.toggle('done', done);
    caps.setAttribute('aria-pressed', String(done));
    $('#coach').textContent = done
      ? results[step]
      : active
        ? t('按上面的组合键，或点击键帽', 'Press the shortcut or tap the keys')
        : t('点键帽试试，也可以开启按键体验', 'Tap the keys or enable shortcuts');
  }
  function cancelAdvance() {
    clearTimeout(advanceTimer);
    advanceTimer = undefined;
    stage.classList.remove('advancing');
  }
  function setActive(on) {
    cancelAdvance();
    active = on;
    stage.classList.toggle('listening', on);
    practice.setAttribute('aria-pressed', String(on));
    practice.textContent = on ? t('退出体验 · Esc', 'Exit · Esc') : t('开启按键体验', 'Try shortcuts');
    if (on) {
      lastY = scrollY;
      stage.focus({ preventScroll: true });
      draw(step);
    } else if (!stage.classList.contains('done')) coach();
  }
  function draw(i, done = false) {
    clearTimeout(revealTimer);
    cancelAdvance();
    step = i;
    pages.forEach((page, j) => (page.hidden = i !== j));
    stops.forEach((b, j) => b.setAttribute('aria-current', String(j === i)));
    $('#action-title').textContent = stops[i].textContent;
    $('#step-id').textContent = '0' + (i + 1) + ' / 0' + stops.length;
    // Disabling a focused button blurs the whole region and ends practice.
    const focused = document.activeElement;
    if (focused === replay || (focused === prev && i === 0) || (focused === next && i === stops.length - 1))
      (active ? stage : caps).focus({ preventScroll: true });
    prev.disabled = i === 0;
    next.disabled = i === stops.length - 1;
    next.hidden = false;
    replay.hidden = true;
    const labels = {
      Meta: '⌘ Cmd',
      Control: 'Ctrl',
      Alt: os === 'mac' ? '⌥ Opt' : 'Alt',
      Shift: os === 'mac' ? '⇧ Shift' : 'Shift',
      Slash: '/',
      KeyI: 'I',
      KeyK: 'K',
    };
    const keys = chords(os)[i];
    caps.replaceChildren(
      ...keys.map((key) => {
        const k = document.createElement('kbd');
        k.textContent = labels[key] || key;
        return k;
      }),
    );
    caps.setAttribute(
      'aria-label',
      stops[i].textContent + ' · ' + keys.map((k) => labels[k] || k).join(' + '),
    );
    coach(done);
  }
  // Keep the sticky demo and its description in sync without treating our own
  // smooth scroll as a request to exit keyboard practice.
  function endScroll() {
    clearTimeout(scrollTimer);
    scrollTimer = undefined;
    lastY = scrollY;
  }
  function moveTo(i, preview = false) {
    draw(i, preview);
    if (!sticky.matches) return;
    previousStop = i;
    clearTimeout(scrollTimer);
    scrollTimer = setTimeout(endScroll, 180);
    stops[i].parentElement.scrollIntoView({ block: 'center' });
  }
  function useOS(next) {
    os = next;
    $('#os-label').textContent = names[os];
    $('#os-note').textContent =
      (!detected && !manual
        ? t('默认展示 Mac 按键，可切换系统。', 'Showing Mac shortcuts by default. ')
        : '') +
      {
        mac: t('Mac 关联窗口需授权辅助功能。', 'On Mac, allow Accessibility access to attach a note.'),
        win: t(
          'Windows 部分组合键可能已被输入法或系统占用。',
          'Windows or an input method may reserve some shortcuts.',
        ),
        linux: t(
          '关联窗口需要兼容 EWMH 的 X11 会话。Wayland 可用独立便签。',
          'Attachment requires EWMH-compatible X11. Use standalone notes on Wayland.',
        ),
      }[os];
    all('[data-os]').forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.os === os)));
    all('[data-platform]').forEach((p) => (p.hidden = p.dataset.platform !== os));
    draw(step);
  }
  function leave() {
    if (active || advanceTimer) setActive(false);
  }
  window.addEventListener('blur', leave);
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) leave();
  });
  all('[data-os],[data-pick]').forEach(
    (b) =>
      (b.onclick = () => {
        manual = true;
        useOS(b.dataset.os || b.dataset.pick);
      }),
  );
  practice.onclick = () => setActive(!active);
  // Clicking the controls should preserve keyboard focus, including in Safari.
  stage.addEventListener('mousedown', (e) => {
    if (active && e.button === 0 && e.target.closest('button')) e.preventDefault();
  });
  stage.addEventListener('focusout', (e) => {
    if (!stage.contains(e.relatedTarget)) leave();
  });
  function trigger(i) {
    if (step === i && (advanceTimer || !replay.hidden)) return;
    if (step !== i) moveTo(i);
    clearTimeout(revealTimer);
    // A scroll preview may already be showing the result. Replay it on tap.
    if (stage.classList.contains('done')) {
      coach(false);
      pages[i].getAnimations({ subtree: true }).forEach((animation) => animation.finish());
    }
    coach(true);
    if (i === stops.length - 1) {
      next.hidden = true;
      replay.hidden = false;
      $('#coach').textContent = results[i] + t(' · 体验完成', ' · Tour complete');
      return;
    }
    lastY = scrollY;
    stage.classList.add('advancing');
    advanceTimer = setTimeout(() => moveTo(i + 1), resultDuration);
  }
  stage.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && (active || advanceTimer)) {
      leave();
      practice.focus({ preventScroll: true });
      return;
    }
    if (!active || !stage.contains(document.activeElement)) return;
    if (
      !e.ctrlKey &&
      !e.altKey &&
      !e.metaKey &&
      !e.shiftKey &&
      !e.isComposing &&
      (e.key === 'ArrowLeft' || e.key === 'ArrowRight')
    ) {
      const target = step + (e.key === 'ArrowLeft' ? -1 : 1);
      if (pages[target]) {
        e.preventDefault();
        moveTo(target);
      }
      return;
    }
    const i = matchShortcut(e, os);
    if (i < 0) return;
    e.preventDefault();
    trigger(i);
  });
  caps.onclick = () => {
    if (!active) caps.focus({ preventScroll: true });
    trigger(step);
  };
  prev.onclick = () => moveTo(step - 1);
  next.onclick = () => moveTo(step + 1);
  replay.onclick = () => {
    (active ? stage : caps).focus({ preventScroll: true });
    moveTo(0);
  };
  stops.forEach(
    (button, i) =>
      (button.onclick = () => {
        moveTo(i, true);
        if (!sticky.matches) stage.scrollIntoView({ block: 'center' });
      }),
  );
  let scheduled = false;
  function interrupt() {
    if (scrollTimer) endScroll();
    if (advanceTimer) cancelAdvance();
  }
  window.addEventListener('wheel', interrupt, { passive: true });
  window.addEventListener('touchmove', interrupt, { passive: true });
  function followScroll() {
    scheduled = false;
    if (scrollTimer) {
      clearTimeout(scrollTimer);
      scrollTimer = setTimeout(endScroll, 120);
      return;
    }
    const rect = steps.getBoundingClientRect();
    if (rect.bottom <= 0 || rect.top >= innerHeight) {
      previousStop = -1;
      clearTimeout(revealTimer);
      leave();
      return;
    }
    if (Math.abs(scrollY - lastY) > 40) leave();
    if (!active && !advanceTimer) lastY = scrollY;
    if (
      !sticky.matches ||
      active ||
      advanceTimer ||
      rect.top > innerHeight * 0.55 ||
      rect.bottom < innerHeight * 0.45
    )
      return;
    let nearest = 0,
      distance = Infinity;
    stops.forEach((el, i) => {
      const r = el.parentElement.getBoundingClientRect();
      const d = Math.abs(r.top + r.height / 2 - innerHeight / 2);
      if (d < distance) {
        distance = d;
        nearest = i;
      }
    });
    if (nearest === previousStop && nearest === step) return;
    previousStop = nearest;
    draw(nearest, reduced.matches);
    if (!reduced.matches) revealTimer = setTimeout(() => coach(true), 340);
  }
  window.addEventListener(
    'scroll',
    () => {
      if (!scheduled) requestAnimationFrame(followScroll);
      scheduled = true;
    },
    { passive: true },
  );
  setActive(false);
  useOS(os);
}

// Distort only the lake reflection. The original image remains underneath.
function lake() {
  const canvas = $('#water'),
    ctx = canvas.getContext('2d'),
    image = new Image();
  if (!ctx) return;
  let visible = false,
    scheduled = 0,
    last = 0;
  function frame(now) {
    scheduled = 0;
    if (
      !visible ||
      reduced.matches ||
      document.hidden ||
      !image.naturalWidth ||
      !canvas.width ||
      !canvas.height
    )
      return;
    scheduled = requestAnimationFrame(frame);
    if (now - last < 48) return;
    last = now;
    const { width, height } = canvas;
    for (let row = 0; row < height; row += 2) {
      const depth = row / height,
        t = now * 0.0016;
      const wave = Math.sin(row * 0.2 + t) * Math.sin(row * 0.12 - t * 0.7) * depth;
      const y = (0.73 + 0.27 * depth) * image.height;
      ctx.drawImage(
        image,
        5 + wave * 4,
        y + wave * 2,
        image.width - 10,
        (image.height * 0.54) / height,
        0,
        row,
        width,
        2,
      );
    }
  }
  function run() {
    canvas.hidden = reduced.matches;
    if (!scheduled) scheduled = requestAnimationFrame(frame);
  }
  new ResizeObserver(() => {
    canvas.width = Math.min(canvas.clientWidth, 1650);
    canvas.height = Math.round(canvas.clientHeight);
    if (canvas.width && canvas.height) run();
  }).observe(canvas);
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    run();
  }).observe(canvas);
  image.onload = run;
  image.src = $('link[rel="preload"][as="image"]').href;
  document.addEventListener('visibilitychange', run);
  reduced.addEventListener('change', run);
  document.addEventListener(
    'pointerdown',
    (e) => {
      if (reduced.matches || e.button !== 0 || e.target.closest('#playground,dialog')) return;
      const ring = document.createElement('i');
      ring.className = 'ripple';
      ring.style.left = e.clientX + 'px';
      ring.style.top = e.clientY + 'px';
      document.body.append(ring);
      setTimeout(() => ring.remove(), 800);
    },
    { passive: true },
  );
}
navigation();
tour();
const playground = import('./editor.js')
  .then((m) => m.mountPlayground(en))
  .catch((error) => {
    console.error(error);
    $('#playground').dataset.error = 'true';
  });
// Keep the native fragment jump, history entry and modified-click behavior.
// The optional sample change must also work while the editor is still loading.
for (const [selector, sample] of [['#try-editor'], ['#flow-example', 2], ['#long-read', 4]]) {
  $(selector).addEventListener('click', (event) => {
    if (event.button !== 0 || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return;
    requestAnimationFrame(async () => {
      if (event.defaultPrevented) return;
      const edit = await playground;
      if (location.hash === '#playground') edit?.(sample);
    });
  });
}
if ('ResizeObserver' in window && 'IntersectionObserver' in window) lake();
