function previewAvatar(radio) {
  const artwork = radio.closest('label').querySelector('.person-avatar-artwork');
  radio.form.querySelector('[data-avatar-preview]').replaceChildren(artwork.cloneNode(true));
  const inlineStatus = radio.form.querySelector('[data-avatar-inline-status]');
  if (inlineStatus) inlineStatus.textContent = '';
  const avatarStatus = document.querySelector('[data-avatar-save-status]');
  if (avatarStatus) avatarStatus.textContent = '';
}

document.addEventListener('change', event => {
  if (event.target.matches('[data-avatar-picker] input[name="key"]')) previewAvatar(event.target);
});

document.addEventListener('reset', event => {
  const picker = event.target.closest('[data-avatar-picker]');
  if (!picker) return;
  const saved = picker.querySelector('input[name="key"][checked]');
  if (saved) previewAvatar(saved);
  const library = picker.closest('details');
  library.open = false;
  library.querySelector('summary').focus();
});

const managedAvatarFeedback = document.querySelector('[data-managed-avatar-feedback]');
if (managedAvatarFeedback) {
  managedAvatarFeedback.scrollIntoView({ block: 'center' });
  managedAvatarFeedback.focus({ preventScroll: true });
}
