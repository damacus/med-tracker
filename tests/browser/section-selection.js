async navigation => {
  await document.fonts.ready;
  await Promise.all(navigation.getAnimations({subtree: true}).map(animation => animation.finished));
  const active = navigation.querySelector('[aria-selected=true], [aria-current=page]');
  const entries = [...navigation.querySelectorAll('a')];
  const selectedStyle = getComputedStyle(active);
  return entries.length > 1 && entries.every(entry => {
    const rect = entry.getBoundingClientRect();
    const style = getComputedStyle(entry);
    const range = document.createRange();
    range.selectNodeContents(entry);
    const text = range.getBoundingClientRect();
    return rect.height >= 44 && rect.left >= 0 && rect.right <= innerWidth &&
      text.left >= rect.left && text.right <= rect.right &&
      text.top >= rect.top && text.bottom <= rect.bottom &&
      (entry === active || style.backgroundColor !== selectedStyle.backgroundColor);
  });
}
