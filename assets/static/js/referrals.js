(() => {
  const form = document.querySelector('[data-referral-form]');
  if (!form) return;
  const { status, closure } = form.elements;
  function showClosure() {
    closure.hidden = closure.disabled = status.value !== 'closed';
  }
  status.addEventListener('change', showClosure);
  showClosure();

  const fresh = form.action + '&form=true';
  window.addEventListener('pagehide', () => form.closest('section').replaceChildren());
  window.addEventListener('pageshow', event => {
    if (event.persisted) location.replace(fresh);
  });
})();
