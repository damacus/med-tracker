export function randomSequence(seed = 110025) {
  return () => {
    seed = (Math.imul(1664525, seed) + 1013904223) >>> 0
    return seed / 2 ** 32
  }
}

function shuffled(items, random) {
  for (let i = items.length - 1; i > 0; i--) {
    const j = Math.floor(random() * (i + 1))
    ;[items[i], items[j]] = [items[j], items[i]]
  }
  return items
}

export function windows() {
  const random = randomSequence()
  const all = shuffled(Array.from({length:1000}, (_,i) => i), random)
  const central = shuffled(all.flatMap((actor,i) => Array(i < 400 ? 0 : i < 800 ? 2 : 6).fill(actor)), random)
  const light = shuffled(all.slice(0,500), random)
  const heavy = shuffled(Array.from({length:10},()=>all).flat(), random)
  function plan(name, seconds, actors) {
    const cadence = shuffled(actors.map((_,i)=>i%10),random)
    const abandon = shuffled(actors.map((_,i)=>i%10 === 0),random)
    const usage = shuffled(actors.map((_,i)=>i%20),random)
    const starts = actors.map((actor,i) => ({
      actor, at: random()*seconds*1000, abandon:abandon[i],
      surface:name === 'central' ? ['desktop','mobile','http'][i%3] : 'http',
      usage:usage[i]<10?'name':usage[i]<13?'alias':usage[i]<15?'identifier':
        usage[i]<17?'mistake':usage[i]<19?'person':'location',
      pattern:cadence[i]<5?'fast':cadence[i]<7?'pause':cadence[i]<9?'paste':'correct',
      pick:random(), think:250+random()*450,
    }))
    return {name,seconds,starts:starts.sort((a,b)=>a.at-b.at)}
  }
  return [
    plan('central',3600,central.slice(0,400)),
    ...[0,17,34].map((n,i)=>plan('light'+i,600,light.slice(n,[17,34,50][i]))),
    ...[0,334,667].map((n,i)=>plan('heavy'+i,600,heavy.slice(n,[334,667,1000][i]))),
    ...Array.from({length:10},(_,i)=>plan('burst'+i,5,all.slice(i*10,i*10+10))),
  ]
}

export function inputEvents(task,pattern) {
  if (pattern === 'paste') return [{value:task.query,delay:0}]
  const values = [...task.typing]
  const mid = Math.max(1,values.length-1)
  if (pattern === 'correct') values.splice(mid,0,values[mid-1]+'x',values[mid-1])
  return values.map((value,i)=>({value,delay:!i?0:
    pattern === 'pause' && i%3===1 ? 280 :
    pattern === 'correct' && i===mid+1 ? 155 : 67}))
}

function unescape(value) {
  return value.replace(/&(#x[\da-f]+|#\d+|amp|lt|gt|quot|apos);/gi,(_,s)=>
    s.startsWith('#') ? String.fromCodePoint(Number(s.slice(1).replace(/^x/,'0x'))) :
      ({amp:'&',lt:'<',gt:'>',quot:'"',apos:"'"})[s])
}

export function decodeHtml(text) {
  const section = text.split('id="search_q"')[1]?.split('</form>')[1]?.split('</section>')[0]
  if (!section || !text.includes('</section>')) throw Error('missing search form')
  const matches = [...section.matchAll(/<a [^>]*href="([^"]+)"[^>]*><strong[^>]*>([^<]*)<\/strong><span[^>]*>([^<]*)<\/span><\/a>/g)]
  if (matches.length !== (section.match(/<a\b/g)||[]).length || (!matches.length && !section.includes('<p>'))) {
    throw Error('unrecognized search layout')
  }
  return matches.map(([,path,title,subtitle])=>({path:unescape(path),title:unescape(title),subtitle:unescape(subtitle)}))
}

export function resolve(items,keys,relevant=[]) {
  const results = items.map(item=>keys.get(item.path) ?? 'unknown')
  const labels = items.filter((_,i)=>relevant.includes(results[i])).map(item=>JSON.stringify([item.title,item.subtitle]))
  return {results,distinguishable:labels.length>=2 && new Set(labels).size === labels.length}
}

export class Disclosure extends Error {}

export function authorized(results,forbidden) {
  if (results.some(key=>key==='unknown' || forbidden.includes(key))) throw new Disclosure()
  return results
}

export function sample(tasks) {
  const random = randomSequence()
  const ranked = tasks.map(task=>({task,n:random()})).sort((a,b)=>a.n-b.n)
  return ranked.filter(({task},i)=>i<300 || task.critical || (task.family==='exact' && task.size===4 && task.role==='owner')).map(({task})=>task).sort((a,b)=>a.actor-b.actor)
}
