import { readFileSync, writeFileSync, appendFileSync, existsSync } from 'node:fs'
import { join, isAbsolute } from 'node:path'
import { json } from 'node:stream/consumers'
import { cases, population, checksum } from './manifest.mjs'
import { decodeHtml, resolve, sample, authorized } from './replay.mjs'
import { score, checkCoverage } from './score.mjs'
import { openBrowser, signedIn, observe } from './browser.mjs'

function requireValid(condition) {
  if (!condition) throw Error('invalid evaluation')
}

async function fetchResults(user, query, surface) {
  const html = surface==='html'
  const response = await fetch(user.base+(html?'':'.json')+'?q='+encodeURIComponent(query),{
    redirect:'error',headers:{cookie:user.cookie,'accept-language':user.locale},signal:AbortSignal.timeout(15000),
  })
  requireValid(response.status===200 && response.headers.get('cache-control')?.includes('no-store'))
  return html ? decodeHtml(await response.text()) : (await response.json()).results
}


async function parallel(items,count,work) {
  const iterator = items.values()
  await Promise.all(Array.from({length:count},async()=>{
    for (const item of iterator) await work(item)
  }))
}

async function evaluate({tasks, users, browser, path, surfaces, smoke}) {
  const rows = []
  const save = (task,observation)=>{
    const row = score(task,observation)
    appendFileSync(path,JSON.stringify(row)+'\n')
    rows.push(row)
    requireValid(!row.disclosure && !row.stale && !row.overflow)
  }
  const selected = smoke ? tasks.slice(0,23) : tasks
  for (const surface of surfaces) {
    const http = ['json','html'].includes(surface)
    const batch = http ? selected : sample(selected)
    console.log('Evaluating',surface,batch.length)
    if (http) {
      await parallel(batch,4,async task=>{
        const user = users[task.actor]
        let observation
        try {
          observation = {status:'ok', ...resolve(await fetchResults(user,task.query,surface),user.keys,task.relevant)}
        } catch {
          observation = {status:'error',results:[]}
        }
        save(task,{surface,...observation})
      })
    } else {
      const grouped = Map.groupBy(batch,task=>task.actor)
      await parallel([...grouped],3,async ([actor,group])=>{
        const user = users[actor]
        const session = await signedIn(browser,user,surface)
        try {
          const cache = new Map()
          for (const task of group) {
            let firstPrefix = null
            for (const [index,value] of task.typing.entries()) {
              if (!task.acceptable.length) break
              if (!cache.has(value)) cache.set(value,authorized(resolve(await fetchResults(user,value,'json'),user.keys).results,task.forbidden))
              if (cache.get(value).some(key=>task.acceptable.includes(key))) {
                firstPrefix=index+1
                break
              }
            }
            const observation = await observe(session,task,user.keys)
            save(task,{surface,...observation,firstPrefix,keystrokes:task.typing.length})
          }
        } finally { await session.close() }
      })
    }
    checkCoverage(batch,rows,surface)
    requireValid(!rows.some(r=>r.error))
  }
}

async function run() {
  const dir = process.env.SEARCH_QUALITY_DIR ?? JSON.parse(readFileSync(new URL('./local.json',import.meta.url))).dir
  requireValid(isAbsolute(dir))
  const options = JSON.parse(readFileSync(join(dir,'run.json')))
  requireValid(options.checksum===checksum())
  const {origin,users,destinations} = await json(process.stdin)
  requireValid(/^http:\/\/127\.0\.0\.1:\d+$/.test(origin) && users.length===1000)
  const fixtures = population()
  const maps = fixtures.households.map(()=>new Map())
  for (const [key,path] of Object.entries(destinations)) {
    const [type,id] = key.split(':')
    const household = ['location','command'].includes(type) ? +id : fixtures.users[id].household
    requireValid(!maps[household].has(path))
    maps[household].set(path,key)
  }
  users.sort((a,b)=>a.index-b.index)
  for (const [i,user] of users.entries()) {
    const {locale,household} = fixtures.users[i]
    requireValid(i===user.index && user.cookie && /^[a-zA-Z0-9_-]+$/.test(user.slug))
    Object.assign(user,{forbidden:fixtures.users[i].role==='member' ? [`command:${household}:add_person`] : [],origin,locale,keys:maps[household],base:origin+'/households/'+user.slug+'/search'})
  }
  const browser = await openBrowser(options)
  try {
    console.log('Chromium',browser.version())
    for (const split of options.splits) {
      requireValid(split!=='test' || options.frozenCandidate)
      const tasks = cases(split)
      const path = join(dir,split+'.jsonl')
      requireValid(!existsSync(path))
      writeFileSync(path,'',{flag:'wx',mode:0o600})
      await evaluate({tasks,users,browser,path,surfaces:options.surfaces,smoke:options.smoke})
    }
    if (options.workload) {
      const { workload } = await import('./workload.mjs')
      await workload({users,browser,dir,options})
    }
  } finally { await browser.close() }
}

run().catch(error=>{
  // Framework error messages can include private URLs, headers and result text.
  const frames = String(error.stack).match(/(?:browser|workload|run|replay|score)\.mjs:\d+:\d+/g)
  console.error('Search evaluation failed',frames?.slice(0,5))
  process.exitCode=1
})
