import assert from 'node:assert/strict'
import { test } from 'node:test'
import { formulaOfSource, groupNotes } from '../src/notes.ts'

test('notes group by source with repeats counted, largest group first', () => {
  const groups = groupNotes([
    { source: null, message: 'No data file' },
    { source: '@z', message: 'Bad syntax' },
    { source: '@z', message: 'Bad syntax' },
    { source: '@z', message: 'Unknown name' },
  ])
  assert.equal(groups[0].source, '@z')
  assert.equal(groups[0].total, 3)
  assert.deepEqual(groups[0].messages, [
    { text: 'Bad syntax', count: 2 },
    { text: 'Unknown name', count: 1 },
  ])
  assert.equal(groups[1].source, null)
})

test('a note source finds its formula with or without @', () => {
  assert.equal(formulaOfSource('@Total', ['total']), 'total')
  assert.equal(formulaOfSource('Total', ['total']), 'total')
  assert.equal(formulaOfSource('Details › Field1', ['total']), null)
  assert.equal(formulaOfSource(null, ['total']), null)
})
