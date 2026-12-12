// Prefer browser platform hints. A touch device can still have a keyboard.
export function detectPlatform(nav) {
  if (
    /Android|iPhone|iPod|iPad|CrOS/i.test(nav.userAgent) ||
    /Android|iOS|Chrome OS/i.test(nav.userAgentData?.platform)
  )
    return null;
  for (const hint of [nav.userAgentData?.platform, nav.platform, nav.userAgent]) {
    if (!hint) continue;
    if (/^win|windows/i.test(hint)) return 'win';
    if (/mac/i.test(hint)) return 'mac';
    if (/linux/i.test(hint)) return 'linux';
  }
  return null;
}

// Same order as the keyboard tour. See docs/en/shortcuts.md.
export function chords(os) {
  const mac = os === 'mac',
    mod = mac ? 'Meta' : 'Control';
  return [
    ['Alt', 'Shift', 'Space'],
    [mod, 'Alt', 'Enter'],
    [mod, 'Slash'],
    mac ? [mod, 'Shift', 'KeyI'] : [mod, 'Alt', 'Shift', 'KeyI'],
    [mod, 'KeyK'],
  ];
}

export function matchShortcut(e, os) {
  if (e.repeat || e.defaultPrevented || e.isComposing || e.getModifierState?.('AltGraph')) return -1;
  const code = { ' ': 'Space', '/': 'Slash', k: 'KeyK', i: 'KeyI' }[e.key.toLowerCase()] || e.code || e.key;
  const pressed = { Meta: e.metaKey, Control: e.ctrlKey, Alt: e.altKey, Shift: e.shiftKey };
  return chords(os).findIndex(
    (keys) =>
      keys.at(-1) === code && Object.entries(pressed).every(([key, down]) => !!down === keys.includes(key)),
  );
}
