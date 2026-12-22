import { setTimeout as wait } from 'node:timers/promises'
import { inputEvents, resolve, authorized, Disclosure } from './replay.mjs'

export async function openBrowser(options) {
  const { chromium } = await import(options.playwright ?? 'playwright-core')
  return chromium.launch({headless:true, executablePath:options.executablePath})
}

export async function signedIn(browser, user, surface) {
  const mobile = surface === 'mobile'
  const context = await browser.newContext({
    viewport:mobile ? {width:390,height:844} : {width:1440,height:900},
    isMobile:mobile, hasTouch:mobile, locale:user.locale, serviceWorkers:'block',
  })
  try {
    await context.addCookies(user.cookie.split('; ').map(pair=>{
      const cut = pair.indexOf('=')
      return {name:pair.slice(0,cut),value:pair.slice(cut+1),url:user.origin}
    }))
    const page = await context.newPage()
    page.setDefaultTimeout(15000)
    await page.route('**/*',route=>new URL(route.request().url()).origin===user.origin
      ? route.continue() : route.abort())
    const stats = {requests:0, cancelled:0, labels:0}
    const search = request=>new URL(request.url()).pathname.endsWith('/search.json')
    const checks = []
    page.on('response',response=>{
      if (search(response.request()) && response.ok()) {
        checks.push((async()=>{
          try {
            const body = await response.json()
            authorized(resolve(body.results,user.keys).results,user.forbidden)
            return true
          } catch (error) {
            return !(error instanceof Disclosure) && Boolean(response.request().failure())
          }
        })())
      }
    })
    page.on('request',request=>{
      if (search(request)) stats.requests++
      if (new URL(request.url()).pathname.endsWith('/search/labels.json')) stats.labels++
    })
    page.on('requestfailed',request=>{if (search(request)) stats.cancelled++})
    await page.goto(user.base,{waitUntil:'load'})
    await page.waitForSelector('[data-global-search-trigger]',{state:'attached'})
    await page.evaluate(()=>{
      document.addEventListener('input',event=>{
        if (event.target.id==='global_search_query') window.lastInput=performance.now()
      },true)
      // Capture the browser's navigation decision without opening a clinical destination.
      navigation.addEventListener('navigate',event=>{
        if (event.cancelable) {
          event.preventDefault()
          const target = new URL(event.destination.url)
          window.chosen = target.origin===location.origin ? target.pathname+target.search+target.hash : null
        }
      })
    })
    return {page,stats,close:async()=>{
      await context.close()
      if (!(await Promise.all(checks)).every(Boolean)) throw Error('unverified search response')
    }}
  } catch(error) {
    await context.close()
    throw error
  }
}

async function selection(page, keys, key) {
  await page.evaluate(()=>{window.chosen=null})
  await page.keyboard.press(key)
  return keys.get(await page.evaluate(()=>window.chosen)) ?? 'unknown'
}

export async function observe(session,task,keys,plan) {
  const {page,stats} = session
  const start = {...stats}
  const counts = ()=>({requests:stats.requests-start.requests,cancelled:stats.cancelled-start.cancelled})
  await page.keyboard.press('Control+k')
  await page.waitForSelector('[data-global-search-result]')
  const input = page.locator('#global_search_query')
  const events = inputEvents(task, plan?.pattern ?? 'paste')
  for (const [i,{delay,value}] of events.entries()) {
    if (delay) await wait(delay)
    await input.fill(value)
    if (plan?.abandon && i+1>=events.length/2) {
      await page.keyboard.press('Escape')
      return {...counts(),outcome:'abandoned'}
    }
  }
  const {items,elapsed} = await page.evaluate(()=>new Promise((done,fail)=>{
    function check() {
      const panel = document.querySelector('[data-global-search-results]')
      const rows = [...panel.querySelectorAll('[data-global-search-result]')]
      const elapsed = performance.now()-window.lastInput
      if (elapsed>=15000 || panel.querySelector('button')) return fail(new Error('unavailable'))
      if (panel.textContent.trim() && panel.getClientRects().length && (!rows.length || rows[0].getClientRects().length)) {
        done({elapsed,items:rows.map(row=>({
          path:row.getAttribute('href'),title:row.querySelector('strong').textContent,
          subtitle:row.querySelector('span').textContent,
        }))})
      } else requestAnimationFrame(check)
    }
    requestAnimationFrame(check)
  }))
  const result = {...resolve(items,keys,task.relevant),elapsed,...counts(),status:'ok'}
  if (plan) await wait(plan.think)
  if (items.length) {
    result.enter = await selection(page,keys,'Enter')
    if (!plan) {
      result.focusCorrect = true
      const target = Math.max(0,result.results.findIndex(key=>task.acceptable.includes(key)))
      for (let i=0;i<=target;i++) {
        await page.keyboard.press('ArrowDown')
        const path = await page.locator('[data-global-search-active="true"]').getAttribute('href')
        if (path!==items[i].path) result.focusCorrect=false
      }
      result.selected = await selection(page,keys,'Enter')
    }
  }
  await page.keyboard.press('Escape')
  return result
}
