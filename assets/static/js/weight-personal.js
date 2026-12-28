(() => {
  const source = new URL('echarts.min.js', document.currentScript.src);
  let library;
  function load() {
    if (!library) {
      library = new Promise((resolve, reject) => {
        const script = document.createElement('script');
        script.src = source.href;
        script.onload = () => resolve(window.echarts);
        script.onerror = () => { library = undefined; reject(new Error('Chart unavailable')); };
        document.head.append(script);
      });
    }
    return library;
  }

  function colour(element, token) {
    const probe = document.createElement('span');
    probe.style.color = 'var(--color-' + token + ')';
    element.append(probe);
    const canvas = document.createElement('canvas').getContext('2d');
    canvas.fillStyle = getComputedStyle(probe).color;
    probe.remove();
    canvas.fillRect(0, 0, 1, 1);
    const [r, g, b] = canvas.getImageData(0, 0, 1, 1).data;
    return 'rgb(' + [r, g, b].join(',') + ')';
  }

  function weightScale(points) {
    const values = points.flatMap(p => p.mass ? [Number(p.mass), p.mean] : [p.mean]);
    const low = Math.min(...values);
    const high = Math.max(...values);
    const padding = Math.max(1, (high - low) * 0.12);
    const step = [1, 2, 5, 10, 20, 50, 100].find(n => (high - low) / n <= 4) || 200;
    return {
      min: Math.max(0, Math.floor((low - padding) / step) * step),
      max: Math.ceil((high + padding) / step) * step,
      interval: step
    };
  }

  async function mount(card, signal) {
    const plot = card.querySelector('[data-weight-plot]');
    if (!plot) return;
    const ec = await load();
    if (signal.aborted || !card.isConnected) return;
    const points = Array.from(card.querySelectorAll('li[data-at]'), row => ({
      time: Number(row.dataset.at), mean: Number(row.dataset.mean),
      mass: row.dataset.mass, date: row.querySelector('time').textContent
    }));
    points.sort((a, b) => a.time - b.time);
    const first = points[0].time;
    const last = points.at(-1).time;
    if (first === last) return;
    const controls = card.querySelector('[data-weight-zoom]');
    const start = controls.querySelector('[data-start]');
    const end = controls.querySelector('[data-end]');
    const recorded = card.querySelector('[data-recorded-label]')?.textContent;
    const average = card.querySelector('[data-average-label]').textContent;
    const locale = document.documentElement.lang || 'en';
    const date = new Intl.DateTimeFormat(locale, { day: 'numeric', month: 'short', timeZone: 'UTC' });
    const month = new Intl.DateTimeFormat(locale, { month: 'short', year: '2-digit', timeZone: 'UTC' });
    const clock = new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit', hourCycle: 'h23', timeZone: 'UTC' });
    const number = new Intl.NumberFormat(locale, { maximumFractionDigits: 2 });
    const day = value => new Date(value).toISOString().slice(0, 10);
    let span = last - first;
    const axis = value => {
      if (span <= 86400000) return clock.format(value);
      return span > 15552000000 ? month.format(value) : date.format(value);
    };
    plot.hidden = false;
    const chart = ec.init(plot, null, { renderer: 'svg' });
    const observer = new ResizeObserver(() => chart.resize());
    const theme = new MutationObserver(draw);
    signal.addEventListener('abort', () => {
      observer.disconnect();
      theme.disconnect();
      chart.dispose();
    }, { once: true });
    function draw() {
      const primary = colour(card, 'primary');
      const fg = colour(card, 'base-content');
      const bg = colour(card, 'base-100');
      const grid = colour(card, 'base-300');
      const line = { type: 'line', showSymbol: false, symbol: 'none', itemStyle: { color: primary }, emphasis: { disabled: true } };
      const series = [];
      if (recorded) series.push({ ...line, name: recorded, data: points.map(p => [p.time, Number(p.mass)]),
        lineStyle: { width: 1.5, color: primary, opacity: 0.5 } });
      series.push({ ...line, name: average, data: points.map(p => [p.time, p.mean]), smooth: 0.28, smoothMonotone: 'x',
        lineStyle: { width: 3, color: primary, cap: 'round', join: 'round' },
        areaStyle: { color: new ec.graphic.LinearGradient(0, 0, 0, 1, [
          { offset: 0, color: ec.color.modifyAlpha(primary, 0.22) }, { offset: 1, color: ec.color.modifyAlpha(primary, 0) }
        ]) } });
      chart.setOption({
        animation: false, useUTC: true, grid: { left: 8, right: 30, top: 16, bottom: 58, containLabel: true },
        xAxis: { type: 'time', min: first, max: last, splitNumber: 4, axisLabel: { formatter: axis, color: fg, hideOverlap: true, fontSize: 11 } },
        yAxis: { type: 'value', ...weightScale(points), axisLabel: { color: fg, formatter: '{value} kg' }, splitLine: { lineStyle: { color: grid } } },
        tooltip: { trigger: 'axis', confine: true, renderMode: 'richText', backgroundColor: bg, textStyle: { color: fg },
          axisPointer: { snap: true }, formatter(items) {
            return [points[items[0].dataIndex].date, ...items.map(item =>
              item.seriesName + '  ' + number.format(item.value[1]) + ' kg')].join('\n');
          } },
        dataZoom: [{ type: 'slider', filterMode: 'none', bottom: 9, height: 30, brushSelect: false,
          showDetail: false, minValueSpan: Math.min(last - first, 3600000), borderColor: grid,
          fillerColor: ec.color.modifyAlpha(primary, 0.13), handleStyle: { color: bg, borderColor: fg },
          selectedDataBackground: { lineStyle: { color: primary }, areaStyle: { color: grid } } }],
        series
      });
    }
    draw();
    observer.observe(plot);
    theme.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme', 'class'] });
    function sync() {
      const { startValue, endValue } = chart.getOption().dataZoom[0];
      const previous = span;
      span = endValue - startValue;
      if ([86400000, 15552000000].some(limit => (span > limit) !== (previous > limit))) {
        chart.setOption({ xAxis: { axisLabel: { formatter: axis } } });
      }
      start.min = day(first);
      end.max = day(last);
      start.value = end.min = day(startValue);
      end.value = start.max = day(endValue);
      controls.querySelector('button').hidden = startValue === first && endValue === last;
    }
    chart.on('datazoom', sync);
    sync();
    controls.hidden = false;
    controls.addEventListener('change', () => {
      if (!start.value || !end.value || !start.checkValidity() || !end.checkValidity()) return sync();
      chart.dispatchAction({ type: 'dataZoom', startValue: Math.max(first, start.valueAsNumber),
        endValue: Math.min(last, end.valueAsNumber + 86400000 - 1) });
    }, { signal });
    controls.querySelector('button').addEventListener('click', () => {
      chart.dispatchAction({ type: 'dataZoom', start: 0, end: 100 });
    }, { signal });
  }
  window.mountPersonalWeight = (card, signal) => {
    mount(card, signal).catch(() => {
      card.querySelector('[data-weight-plot]').hidden = true;
      card.querySelector('details').open = true;
    });
  };
})();
