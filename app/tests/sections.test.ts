import assert from 'node:assert/strict'
import { test } from 'node:test'
import type { DesignModel, DesignObject, DesignSection } from '../src/api.ts'
import { clampHeight, dropPlace, neighbourPlace, shiftOffset, wholeSection, type SectionRow } from '../src/sections.ts'

function object(name: string, top: number, height: number): DesignObject {
  return { name, left: 0, top, width: 100, height, line: null } as DesignObject
}

function section(name: string, area: number, height: number, objects: DesignObject[] = [], lowestHeight = 0): DesignSection {
  return { name, area, height, objects, lowestHeight, highestHeight: null } as unknown as DesignSection
}

const rows: SectionRow[] = [
  { name: 'header', area: 0, top: 0, bottom: 50 },
  { name: 'a', area: 1, top: 50, bottom: 150 },
  { name: 'b', area: 1, top: 150, bottom: 200 },
  { name: 'c', area: 1, top: 200, bottom: 300 },
  { name: 'footer', area: 2, top: 300, bottom: 400 },
]

test('drop place follows row midpoints within the area', () => {
  assert.deepEqual(dropPlace(rows, 'c', 60), { target: 'a', after: false, lineY: 50, changes: true })
  assert.deepEqual(dropPlace(rows, 'a', 290), { target: 'c', after: true, lineY: 300, changes: true })
  assert.equal(dropPlace(rows, 'b', 160)?.changes, false)
})

test('no drop place outside the area', () => {
  assert.equal(dropPlace(rows, 'b', 20), null)
  assert.equal(dropPlace(rows, 'b', 350), null)
  assert.equal(dropPlace(rows, 'header', 20), null, 'a lone section has nowhere to go')
})

test('height snaps and stops at the lowest object and the page budget', () => {
  const footer = { ...section('footer', 2, 750, [], 720), highestHeight: 1500 }
  assert.equal(clampHeight(footer, 500, null), 720)
  assert.equal(clampHeight(footer, 9000, null), 1500)
  assert.equal(clampHeight(footer, 1000, 'in'), 1080)
  assert.equal(clampHeight(section('empty', 0, 0), -40, null), 0)
})

test('whole-section selection is exactly one section', () => {
  const model = {
    sections: [section('a', 0, 500, [object('t1', 0, 100), object('t2', 200, 100)]), section('b', 0, 500, [object('t3', 0, 100)])],
  } as DesignModel
  assert.equal(wholeSection(model, ['t2', 't1'])?.name, 'a')
  assert.equal(wholeSection(model, ['t1']), null)
  assert.equal(wholeSection(model, ['t1', 't2', 't3']), null)
  assert.equal(wholeSection(model, []), null)
  assert.deepEqual(neighbourPlace(model, 'b', -1), { target: 'a', after: false })
  assert.equal(neighbourPlace(model, 'b', 1), null)
})

test('shift stays inside the section and counts line ends', () => {
  const line = { ...object('line', 300, 0), line: { y2: 320 } } as DesignObject
  const target = section('a', 0, 400, [object('t1', 60, 100), line])
  assert.equal(shiftOffset(target, target.objects[0], -100, null), -60)
  assert.equal(shiftOffset(target, target.objects[0], 500, null), 80)
  assert.equal(shiftOffset(target, target.objects[0], 20, 'in'), -60, 'the anchor top snaps to 0')
})
