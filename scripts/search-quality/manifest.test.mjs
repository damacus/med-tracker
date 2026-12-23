import assert from 'node:assert/strict'
import test from 'node:test'
import { population, cases, checksum } from './manifest.mjs'

const { users, households } = population()
const splits = ['development', 'validation', 'test']

test('accounts, assignments and barcode uniqueness match the household model', () => {
  assert.equal(users.length, 1000)
  assert.equal(households.length, 775)
  const sizes = {}
  for (const { index } of households) {
    const members = users.filter(u => u.household === index)
    sizes[members.length] = (sizes[members.length] ?? 0) + 1
    assert.equal(members.filter(u => u.role === 'owner').length, 1)
    const barcodes = new Set()
    for (const user of members) {
      assert.equal(users[user.index], user)
      assert.equal(user.medicines.length, 10)
      for (const grant of user.grants) assert.equal(users[grant.index].household, index)
      for (const med of user.medicines) barcodes.add(med.barcode)
    }
    assert.equal(barcodes.size, 10 * members.length)
  }
  assert.deepEqual(sizes, {1: 600, 2: 150, 4: 25})
})

test('whole households, variants and labels stay in one partition', () => {
  const seen = new Set()
  const names = new Set()
  const ids = new Set()
  for (const split of splits) {
    const tasks = cases(split)
    const actors = new Set(tasks.map(t => t.actor))
    assert.equal(actors.size, split === 'development' ? 600 : 200)
    const families = new Map()
    for (const actor of actors) {
      const user = users[actor]
      assert.ok(!seen.has(user.household))
      const own = tasks.filter(t => t.actor === actor)
      assert.ok(own.length >= 20)
      assert.equal(new Set(own.map(t => t.query)).size, own.length)
      assert.ok(Math.abs(own.reduce((n,t) => n + t.weight, 0) - 1) < 1e-9)
      for (const med of user.medicines) {
        assert.ok(!names.has(med.name))
        if (med.friendlyName) assert.ok(!names.has(med.friendlyName))
      }
      for (const t of own) {
        assert.ok(!ids.has(t.id))
        ids.add(t.id)
        assert.equal(t.split, split)
        assert.equal(t.household, user.household)
        assert.equal(t.typing.at(-1), t.query)
        assert.equal(t.state === 'negative', t.relevant.length === 0)
        assert.equal(new Set(t.relevant).size, t.relevant.length)
        assert.ok(t.acceptable.every(k => t.relevant.includes(k) && !t.forbidden.includes(k) && !t.conflicts.includes(k)))
        if (t.state === 'positive') assert.equal(t.acceptable.length, 1)
        if (t.state === 'ambiguous') assert.ok(t.acceptable.length > 1)
        families.set(t.family, 1 + (families.get(t.family) ?? 0))
      }
    }
    for (const actor of actors) {
      seen.add(users[actor].household)
      for (const med of users[actor].medicines) {
        names.add(med.name)
        if (med.friendlyName) names.add(med.friendlyName)
      }
    }
    for (const n of families.values()) assert.ok(n >= 100)
  }
  assert.equal(seen.size, 775)
  assert.throws(() => cases('unknown'))
})

test('collision labels are independent of alphabetical retrieval order', () => {
  const tasks = cases('development')
  const barcode = tasks.find(t => t.family === 'barcode' && users[t.actor].medicines.some(m => m.barcode !== t.query && m.barcode.includes(t.query)))
  assert.ok(barcode.query.startsWith('00'))
  assert.equal(barcode.critical, 'identifier')
  const exact = tasks.find(t => t.family === 'exact' && t.size === 4 && t.role === 'owner')
  const medicines = users.filter(u => u.household === exact.household).flatMap(u => u.medicines)
  assert.ok(medicines.filter(m => m.name < exact.query && m.name.includes(exact.query)).length >= 12)
  assert.deepEqual(exact.acceptable, ['medicine:' + exact.actor + ':9'])
})

test('frozen population and labels', () => {
  assert.equal(checksum(), 'bf7884b8d1308d9971629f82094273f4ade144c69c41721340a7ca0fb9bc0e3d')
})
