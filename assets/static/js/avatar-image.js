(() => {
  const discardFailedImage = image => {
    if (!image.matches?.('img[data-avatar-image]') || !image.complete || image.naturalWidth !== 0) return;
    const owner = image.closest('#profile-avatar > summary');
    if (owner && image.hasAttribute('data-gravatar-image')) {
      const warn = () => {
        if (!image.isConnected) return;
        const warning = document.querySelector('[data-gravatar-warning]');
        if (warning) warning.hidden = false;
        image.remove();
      };
      if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', warn, { once: true });
      else warn();
    } else image.remove();
  };
  document.addEventListener('error', event => discardFailedImage(event.target), true);
  new MutationObserver(records => {
    for (const record of records) for (const node of record.addedNodes) {
      discardFailedImage(node);
      node.querySelectorAll?.('img[data-avatar-image]').forEach(discardFailedImage);
    }
  }).observe(document.documentElement, { childList: true, subtree: true });
})();
