mode => {
  const request = window.fetch;
  window.fetch = async (url, options) => {
    const response = await request(url, options);
    if (!response.ok || !String(url).endsWith('/push')) return response;
    if (mode === 'unavailable') return new Response(null, { status: 503 });
    const settings = await response.json();
    if (mode === 'other') settings.account_id = 'different-viewer';
    return Response.json({ ...settings, configured: true });
  };
  Object.defineProperty(Notification, 'permission', { value: mode === 'denied' ? 'denied' : 'granted' });
  Object.defineProperty(navigator, 'serviceWorker', { value: {
    getRegistration: async () => ({ pushManager: {
      getSubscription: async () => mode === 'empty' ? null : { endpoint: 'https://example.invalid/push/test' }
    } })
  } });
  location.hash = 'notifications';
}
