(() => {
  const content = document.querySelector('[data-referrals]');
  const template = document.querySelector('template[data-referrals-template]');
  const message = document.querySelector('#referrals-unavailable');
  let generation = 0;
  let restored = false;
  let discarded = false;

  function prepareForm() {
    const form = content.querySelector('form');
    if (!form) return;
    const { status, closure } = form.elements;
    function showClosure() {
      closure.hidden = closure.disabled = status.value !== 'closed';
    }
    status.addEventListener('change', showClosure);
    showClosure();
    content.querySelector('[role="alert"]')?.focus();
  }

  function hide() {
    generation++;
    content.hidden = true;
  }

  function discard() {
    hide();
    discarded = true;
    template.content.replaceChildren();
    content.replaceChildren();
  }

  async function reveal() {
    if (discarded || document.visibilityState !== 'visible') return;
    const current = ++generation;
    try {
      const response = await fetch(content.dataset.check, {
        cache: 'no-store', redirect: 'error',
        headers: { 'X-Referral-Viewer': content.dataset.viewer },
      });
      if (current !== generation || document.visibilityState !== 'visible') return;
      if (response.status === 204) {
        if (!restored) {
          content.replaceChildren(template.content);
          template.remove();
          restored = true;
          content.hidden = false;
          prepareForm();
        } else {
          content.hidden = false;
        }
        return;
      }
    } catch {
      if (current !== generation) return;
    }
    discard();
    message.hidden = false;
  }

  window.addEventListener('pagehide', discard);
  window.addEventListener('pageshow', event => {
    if (event.persisted) location.replace(content.dataset.fresh || location.href);
  });
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') reveal();
    else hide();
  });
  reveal();
})();
