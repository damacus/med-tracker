(expectedOrigin) => {
    if (location.origin !== expectedOrigin || location.origin === 'null') return null;
    const width = Math.min(innerWidth, 1920);
    const height = Math.min(innerHeight, 1440);
    const boxes = [];
    const controls = 'button, a, [role="button"]';
    const fields = 'input, select, textarea';
    for (const node of document.querySelectorAll(`main, nav, dialog, h1, h2, [role="alert"], ${controls}, ${fields}`)) {
        if (!node.checkVisibility({ opacityProperty: true, visibilityProperty: true })) continue;
        const rect = node.getBoundingClientRect();
        const x = Math.max(0, Math.round(rect.left));
        const y = Math.max(0, Math.round(rect.top));
        const w = Math.min(width, Math.round(rect.right)) - x;
        const h = Math.min(height, Math.round(rect.bottom)) - y;
        if (!(w > 0 && h > 0)) continue;
        const role = node === document.activeElement ? 3 : node.matches(controls) ? 2 : node.matches(fields) ? 1 : 0;
        boxes.push([role, x, y, w, h]);
        if (boxes.length === 200) break;
    }
    return { width, height, boxes };
}
