import assert from 'node:assert/strict'
import { test } from 'node:test'
import { format, messages } from '../src/messages.ts'

test('every message has both languages and the same placeholders', () => {
  const placeholders = (text: string) => [...text.matchAll(/\{(\w+)\}/g)].map((match) => match[1]).sort()
  assert.deepEqual(Object.keys(messages.vi).sort(), Object.keys(messages.en).sort())
  for (const key of Object.keys(messages.en) as (keyof typeof messages.en)[]) {
    assert.ok(messages.vi[key].trim(), key)
    assert.deepEqual(placeholders(messages.vi[key]), placeholders(messages.en[key]), key)
  }
})

test('format fills known values and leaves unknown ones', () => {
  assert.equal(format('{count} of {total}', { count: 2 }), '2 of {total}')
})
