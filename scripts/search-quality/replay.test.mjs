import test from 'node:test'
import assert from 'node:assert/strict'
import { windows, inputEvents, decodeHtml, resolve } from './replay.mjs'

test('scheduled starts are staggered with deterministic rates and browser samples', () => {
  const plans = windows()
  assert.deepEqual(plans, windows())
  assert.deepEqual(plans.map(w => w.starts.length), [400, 17, 17, 16, 334, 333, 333, ...Array(10).fill(10)])
  for (const {starts, seconds} of plans) {
    assert.ok(starts.every(({at},i) => at < seconds * 1000 && (!i || at > starts[i-1].at)))
    if (seconds === 5) assert.equal(new Set(starts.map(s => s.actor)).size, 10)
  }
  for (const surface of ['desktop','mobile']) {
    assert.ok(plans[0].starts.filter(s => s.surface === surface && !s.abandon).length >= 100)
  }
  assert.equal(plans[0].starts.filter(s=>s.abandon).length,40)
})

test('typing models debounce, correction and paste', () => {
  const task = {typing:['a','ab','abc'], query:'abc'}
  assert.deepEqual(inputEvents(task,'paste'), [{value:'abc',delay:0}])
  assert.ok(inputEvents(task,'fast').every(e=>e.delay<150))
  assert.ok(inputEvents(task,'pause').some(e=>e.delay>150))
  assert.deepEqual(inputEvents(task,'correct').map(e=>e.value), ['a','ab','abx','ab','abc'])
})

test('links, including fragments, determine identity and malformed HTML fails closed', () => {
  const items = decodeHtml('<input id="search_q"></form><a href="&#x2F;x?a=1&amp;b=2#3"><strong>same</strong><span>one</span></a></section>')
  assert.deepEqual(resolve(items,new Map([['/x?a=1&b=2#3','a']])).results,['a'])
  assert.deepEqual(resolve(items,new Map()).results,['unknown'])
  assert.throws(()=>decodeHtml('<form></form>'))
  assert.throws(()=>decodeHtml('<input id="search_q"></form><a>bad</a></section>'))
})

test('ambiguity needs multiple different relevant alternatives with distinguishable labels', () => {
  const keys = new Map([['/1','a'],['/2','b'],['/3','c']])
  const items = [{path:'/1',title:'x'},{path:'/2',title:'y'},{path:'/3',title:'y'}]
  assert.equal(resolve([],keys,['a','b']).distinguishable,false)
  assert.equal(resolve(items.slice(0,1),keys,['a','b']).distinguishable,false)
  assert.equal(resolve(items,keys,['a','b']).distinguishable,true)
  assert.equal(resolve(items,keys,['b','c']).distinguishable,false)
})
