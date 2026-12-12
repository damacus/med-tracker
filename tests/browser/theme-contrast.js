themes => {
  const context = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
  const probe = document.body.appendChild(document.createElement('span'));
  const root = document.documentElement;
  const originalTheme = root.getAttribute('data-theme');
  const controller = document.querySelector('.theme-controller');
  const originalValue = controller.value;
  const failures = [];

  function luminance(token) {
    probe.style.color = 'var(--' + token + ')';
    context.fillStyle = getComputedStyle(probe).color;
    context.fillRect(0, 0, 1, 1);
    const rgb = context.getImageData(0, 0, 1, 1).data.slice(0, 3);
    const [r, g, b] = Array.from(rgb, byte => {
      const value = byte / 255;
      return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  }

  try {
    root.removeAttribute('data-theme');
    for (const theme of themes) {
      controller.value = theme;
      const appearance = theme.endsWith('-dark') ? 'dark' : 'light';
      if (getComputedStyle(root).colorScheme !== appearance) {
        failures.push(theme + ' did not apply through the theme controller');
      }
      const pairs = [
        ['primary', 'surface', 4.5],
        ['ring', 'surface', 3],
        ['on-surface-variant', 'surface-container-highest', 4.5],
        ...['primary', 'secondary', 'tertiary', 'success', 'warning', 'destructive']
          .map(token => [token + '-foreground', token, 4.5]),
      ];
      for (const [foreground, background, minimum] of pairs) {
        const [dark, light] = [luminance(foreground), luminance(background)].sort((a, b) => a - b);
        const ratio = (light + 0.05) / (dark + 0.05);
        if (ratio < minimum) failures.push(theme + ' ' + foreground + '/' + background + ' ' + ratio.toFixed(2));
      }
    }
  } finally {
    probe.remove();
    controller.value = originalValue;
    if (originalTheme === null) root.removeAttribute('data-theme');
    else root.setAttribute('data-theme', originalTheme);
  }
  return failures;
}
