import assert from 'node:assert/strict'
import { test } from 'node:test'
import type { DesignObject } from '../src/api.ts'
import { aligned, dragOffset, parseLength, resized, snap, type Placed } from '../src/geometry.ts'

function item(name: string, left: number, top: number, width: number, height: number, sectionHeight = 1000): Placed {
  const object = { name, left, top, width, height, movable: true } as DesignObject
  return { object, sectionHeight }
}

test('snaps to 1/8 in and 0.25 cm', () => {
  assert.equal(snap(1872, 'in'), 1800)
  assert.equal(snap(150, 'cm'), 142)
})

test('typed lengths convert to twips', () => {
  assert.equal(parseLength('3', 'cm'), 1701)
  assert.equal(parseLength('1,5', 'in'), 2160)
  assert.equal(parseLength('abc', 'cm'), null)
  assert.equal(parseLength(' ', 'cm'), null)
})

test('a drag moves everything by one offset, clamped to the tightest section', () => {
  const a = item('a', 100, 100, 200, 200)
  const b = item('b', 500, 700, 200, 200)
  assert.deepEqual(dragOffset([a, b], a.object, 10000, 600, 0, null), [600, 0])
  assert.deepEqual(dragOffset([a, b], a.object, 10000, 0, 5000, null), [0, 100])
  assert.deepEqual(dragOffset([a, b], a.object, 10000, -5000, 0, null), [-100, 0])
})

test('resizing from the top-left corner keeps the bottom-right corner', () => {
  const box = item('a', 360, 360, 720, 360)
  assert.deepEqual(resized(box, 10000, 'nw', -180, -180, 'in'), { left: 180, top: 180, width: 900, height: 540 })
  assert.deepEqual(resized(box, 10000, 'se', -5000, 0, null), { left: 360, top: 360, width: 15, height: 360 })
  assert.deepEqual(resized(box, 10000, 's', 0, 5000, null), { left: 360, top: 360, width: 720, height: 640 })
})

test('align lefts moves the others to the reference and skips locked objects', () => {
  const reference = item('ref', 1440, 0, 100, 100)
  const other = item('b', 200, 300, 100, 100)
  const locked = { ...item('line', 50, 50, 100, 100), object: { ...item('line', 50, 50, 100, 100).object, movable: false } }
  assert.deepEqual(aligned([reference, other, locked], reference.object, 'lefts', 10000), [{ name: 'b', left: 1440, top: 300 }])
  assert.deepEqual(aligned([reference, other], reference.object, 'rights', 1500), [{ name: 'b', left: 1400, top: 300 }])
})
