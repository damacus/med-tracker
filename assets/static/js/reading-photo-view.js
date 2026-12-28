for (const details of document.querySelectorAll('[data-reading-photo-view]')) {
  const image = details.querySelector('img');
  const clear = () => {
    image.hidden = true;
    image.removeAttribute('src');
  };
  details.addEventListener('toggle', () => {
    if (details.open) image.src = details.querySelector('a').href;
    else clear();
  });
  image.addEventListener('load', () => { image.hidden = !details.open; });
  window.addEventListener('pagehide', () => {
    details.open = false;
    clear();
  });
}
