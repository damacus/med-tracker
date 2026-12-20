function navigationSection(pathname, choices) {
  if (pathname.startsWith("/profile/care-history/") && pathname.split("/")[4] === "referrals") return "health";
  if (/^\/households\/[^/]+\/people\/[^/]+\/(health|health_events|measurements|conditions)(\/|$)/.test(pathname)) return "health";
  const current = choices.filter(item => pathname === item.href || pathname.startsWith(`${item.href}/`))
    .sort((left, right) => right.href.length - left.href.length)[0];
  if (current) return current.id;
  const inventory = choices.find(item => item.id === "inventory");
  if (!inventory?.href.endsWith("/medications")) return undefined;
  const household = inventory.href.slice(0, -"/medications".length);
  return ["add-medication", "dose-occurrences"].some(section => {
    const path = `${household}/${section}`;
    return pathname === path || pathname.startsWith(`${path}/`);
  }) ? "inventory" : undefined;
}

async function refreshMobileShortcuts() {
  const match = location.pathname.match(/^\/households\/([^/]+)\//);
  const slug = match?.[1] || document.body?.dataset.navigationHousehold;
  if (!slug) return;
  try {
    const headers = { Accept: "application/json" };
    if (document.documentElement.lang) headers["Accept-Language"] = document.documentElement.lang;
    const response = await fetch(`/profile/households/${encodeURIComponent(slug)}/navigation`, { headers, cache: 'no-store' });
    if (!response.ok || !response.headers.get('content-type')?.includes('application/json')) {
      document.body?.setAttribute('data-navigation-failed', 'true');
      return;
    }
    const data = await response.json();
    if (!Array.isArray(data.links) || data.links.length > 3 || !data.shell?.labels) {
      document.body?.setAttribute('data-navigation-failed', 'true');
      return;
    }
    const selectedSection = navigationSection(location.pathname, data.shell?.choices || []);
    const navigation = document.querySelector('[data-mobile-shortcuts]') || document.createElement('nav');
    navigation.dataset.mobileShortcuts = '';
    navigation.className = 'dock lg:hidden';
    navigation.setAttribute('aria-label', data.label);
    navigation.replaceChildren(...data.links.flatMap(link => {
      const url = new URL(link.href, location.origin);
      if (url.origin !== location.origin) return [];
      const accountLink = (link.id === 'profile' && url.pathname === '/profile')
        || (link.id === 'administration' && url.pathname === '/administration');
      if (!accountLink && !url.pathname.startsWith(`/households/${slug}/`)) return [];
      const anchor = document.createElement('a');
      anchor.href = url.pathname + url.search;
      anchor.setAttribute('aria-label', link.label);
      const icon = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
      icon.setAttribute('width', '24');
      icon.setAttribute('height', '24');
      icon.setAttribute('aria-hidden', 'true');
      const use = document.createElementNS('http://www.w3.org/2000/svg', 'use');
      if (!/^[a-z_]+$/.test(link.id)) return [];
      use.setAttribute('href', `/static/profile-icons.svg#${link.id}`);
      icon.append(use);
      const label = document.createElement('span');
      label.className = 'dock-label';
      label.textContent = link.label;
      anchor.append(icon, label);
      if (selectedSection === link.id) anchor.setAttribute('aria-current', 'page');
      return [anchor];
    }));
    if (!navigation.isConnected) document.body.append(navigation);
    document.body.classList.add('pb-[calc(4rem+env(safe-area-inset-bottom))]', 'lg:pb-0');
  } catch { document.body?.setAttribute('data-navigation-failed', 'true'); }
}
document.addEventListener('profile-saved', refreshMobileShortcuts);
