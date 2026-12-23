import { createHash } from 'node:crypto'

export const seed = 110025
const partitions = ['development', 'validation', 'development', 'test', 'development']
const locales = ['en','es','en','cy','en','pt','en','ga','en','en']
const inventory = {en:'Inventory', es:'Inventario', cy:'Rhestr', ga:'Stórliosta', pt:'Inventário'}
const stems = {
  development: ['Zyvala','Zytena','Zyphora','Zyvidol','Zymerin'],
  validation: ['Zanivel','Zalora','Zacorin','Zanetha','Zabex'],
  test: ['Zorena','Zolivan','Zoryl','Zonitra','Zomiran'],
}
const splitOf = household => partitions[(household + seed) % 5]
const suffixes = ['al','en','is','or']
const people = ['Robin','Rowan','River','Rory']
const weights = {name:0.5,alias:0.15,identifier:0.1,mistake:0.1,person:0.1,location:0.05}

function medicines(household, position, stem) {
  const variant = suffixes[position]
  const product = stem + variant
  const doses = [5, 10, 15, 20]
  const dose = doses[position]
  const names = [
    'Alba ' + stem + ' ' + dose + ' mg tablet (home)',
    'Alba ' + stem + ' ' + dose + ' mcg capsule',
    'Alba ' + stem + ' ' + dose + ' mg tablet (travel)',
    'Alba ' + stem + ' 0.' + dose + ' mg liquid',
    product + ' gel 2%',
    product + ' oral drops',
    product + ' cream',
    product + ' XR',
    product + ' spray',
    position ? stem + ' ' + dose + ' mg' : stem,
  ]
  const aliases = [null,null,null,null,null,'Élan ' + product,'Night_' + product,'AM\\' + product,null,null]
  const digits = String(830000 + 100 * (household % 37) + 10 * position)
  return names.map((name, slot) => ({
    name, friendlyName:aliases[slot],
    barcode:slot === 0 && household % 4 === 0 ? '900' + digits + '91' : '00' + digits + slot + '1',
    dmdCode:'7' + digits + (slot === 2 ? 0 : slot) + '6',
    schedule:slot === 8 || (slot + position + household) % 3 === 0,
  }))
}

export function population() {
  const households = []
  const users = []
  for (let household = 0; household < 775; household++) {
    const size = household < 600 ? 1 : household < 750 ? 2 : 4
    const start = users.length
    const cohort = Math.floor(household / 5)
    const stem = stems[splitOf(household)][(cohort + seed + household % 5) % 5]
    households.push({index:household,location:'Cabinet ' + stem})
    for (let position = 0; position < size; position++) {
      const index = users.length
      const grants = [{index, level:'manage'}]
      if (!position && (size === 4 || (size === 2 && household % 2 === 0))) {
        grants.push({index:start + 1,level:'view'})
      }
      if (size === 4 && position === 1) grants.push({index:start,level:'record'})
      if (size === 4 && position === 2) grants.push({index:start + 1,level:'manage'})
      users.push({
        index, household, grants,
        role:position === 0 ? 'owner' : size === 4 && position === 1 ? 'admin' : 'member',
        person:people[position] + ' ' + stem,
        locale:locales[(cohort + position * 3 + household % 5) % 10],
        medicines:medicines(household,position,stem),
      })
    }
  }
  return {users,households}
}

function labels(user, members, location, split) {
  const {index:actor,household,role,locale,medicines:m} = user
  const med = slot => 'medicine:' + actor + ':' + slot
  const all = members.flatMap(u => u.medicines.map((_,i) => 'medicine:' + u.index + ':' + i))
  const stem = members[0].medicines[9].name
  const tasks = []
  function add(usage, family, query, acceptable, critical, conflicts = []) {
    const relevant = Array.isArray(acceptable) ? acceptable : [acceptable]
    const state = ['negative','positive','ambiguous'][Math.min(2,relevant.length)]
    const typing = Array.from(query, (_,i) => query.slice(0,i+1))
    const forbidden = role === 'member' ? ['command:' + household + ':add_person'] : []
    tasks.push({id:actor + '-' + family,actor,household,size:members.length,split,locale,role,
      usage,family,query,typing,acceptable:relevant,relevant,forbidden,conflicts,state,critical})
  }
  add('identifier','barcode',m[9].barcode,med(9),'identifier')
  add('identifier','dmd',m[4].dmdCode,med(4),'identifier')
  add('identifier','duplicate',m[0].dmdCode,[med(0),med(2)])
  add('identifier','near',m[9].barcode.slice(0,-1) + '2',[])
  add('name','exact',m[9].name,med(9))
  const related = members.flatMap(u => [0,1,2,3].flatMap(i => [
    'medicine:' + u.index + ':' + i,
    'assignment:' + u.index + ':' + i,
    ...(u.medicines[i].schedule ? ['schedule:' + u.index + ':' + i] : []),
  ]))
  const conflicts = slots => related.filter(k => !slots.some(i => k.endsWith(':' + actor + ':' + i)))
  add('name','strength',m[0].name,med(0),'strength',conflicts([0,2]))
  add('name','raw',m[5].name,med(5))
  add('name','prefix',m[8].name.slice(0,-2),med(8))
  add('name','infix',m[7].name.slice(1),med(7))
  add('name','short',stem.slice(0,2),all)
  add('name','broad','Alba ' + stem,members.flatMap(u => [0,1,2,3].map(i => 'medicine:' + u.index + ':' + i)))
  add('name','literal',m[4].name,med(4))
  add('alias','accent',m[5].friendlyName.toUpperCase(),med(5))
  add('alias','underscore',m[6].friendlyName,med(6))
  add('alias','escape',m[7].friendlyName,med(7))
  add('mistake','spacing',m[3].name.replace(' mg','mg'),med(3),'strength',conflicts([3]))
  const word = m[8].name
  const variants = ['x'+word,word.slice(1),'x'+word.slice(1),word[1]+word[0]+word.slice(2)]
  add('mistake','typo',variants[actor % 4],med(8))
  add('mistake','negative','Quxnil ' + stem,[])
  const otherPeople = members.filter(u => u !== user).flatMap(u => [
    'person:' + u.index,
    ...u.medicines.flatMap((medicine,i) => [
      'assignment:' + u.index + ':' + i,
      ...(medicine.schedule ? ['schedule:' + u.index + ':' + i] : []),
    ]),
  ])
  add('person','person',user.person,'person:' + actor,'person',otherPeople)
  add('person','assignment',m[1].name,'assignment:' + actor + ':1')
  add('person','schedule',word,'schedule:' + actor + ':8')
  add('location','location',location,'location:' + household)
  add('location','command',inventory[locale],'command:' + household + ':inventory')
  for (const task of tasks) {
    task.weight = weights[task.usage] / tasks.filter(t => t.usage === task.usage).length
  }
  return tasks
}

export function cases(split) {
  if (!partitions.includes(split)) throw new Error('Unknown partition')
  const {users,households} = population()
  return households.filter(h => splitOf(h.index) === split).flatMap(h => {
    const members = users.filter(u => u.household === h.index)
    return members.flatMap(user => labels(user,members,h.location,split))
  })
}

export function checksum() {
  const hash = createHash('sha256').update(JSON.stringify(population()))
  for (const split of new Set(partitions)) hash.update(JSON.stringify(cases(split)))
  return hash.digest('hex')
}

if (import.meta.main) {
  if (process.argv[2] === '--population') process.stdout.write(JSON.stringify(population()))
  else if (process.argv[2] === '--checksum') console.log(checksum())
  else throw new Error('Use --population or --checksum')
}
