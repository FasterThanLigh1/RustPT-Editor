import type { PreviewNote } from './api'

export interface NoteGroup {
  source: string | null
  messages: { text: string; count: number }[]
  total: number
}

/** Groups notes by where they came from, counting repeats, so one broken formula reads as one entry. */
export function groupNotes(notes: PreviewNote[]): NoteGroup[] {
  const groups = new Map<string | null, NoteGroup>()
  for (const note of notes) {
    const group = groups.get(note.source) ?? { source: note.source, messages: [], total: 0 }
    groups.set(note.source, group)
    group.total++
    const same = group.messages.find((message) => message.text === note.message)
    if (same) same.count++
    else group.messages.push({ text: note.message, count: 1 })
  }
  return [...groups.values()].sort((a, b) => b.total - a.total)
}

/** The formula a note source names, written either as `@name` or `name`. */
export function formulaOfSource(source: string | null, formulaNames: string[]): string | null {
  if (!source) return null
  const name = source.replace(/^@/, '')
  return formulaNames.find((formula) => formula.toLowerCase() === name.toLowerCase()) ?? null
}
