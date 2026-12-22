// Lengths, snapping and bounds for editing; the bounds match the Rust session's checks.

import type { DesignModel, DesignObject, Geometry, ObjectPosition, RulerUnit } from './api'

export const TWIPS_PER_UNIT: Record<RulerUnit, number> = { cm: 1440 / 2.54, in: 1440 }
export const MIN_SIZE_TWIPS = 15

export type Handle = 'nw' | 'n' | 'ne' | 'e' | 'se' | 's' | 'sw' | 'w'
export type AlignEdge = 'lefts' | 'centres' | 'rights' | 'tops' | 'middles' | 'bottoms'

/** An object with the height of its section, which bounds its bottom edge. */
export interface Placed {
  object: DesignObject
  sectionHeight: number
}

/** A length in the ruler unit, as shown in the properties panel and the save summary. */
export function formatLength(twips: number, unit: RulerUnit): string {
  return (twips / TWIPS_PER_UNIT[unit]).toFixed(unit === 'cm' ? 2 : 3)
}

/** Parses a typed length in the ruler unit; null when it is not a number. */
export function parseLength(text: string, unit: RulerUnit): number | null {
  const value = Number(text.trim().replace(',', '.'))
  return text.trim() === '' || !Number.isFinite(value) ? null : Math.round(value * TWIPS_PER_UNIT[unit])
}

/** 0.25 cm or 1/8 in. */
export function gridStep(unit: RulerUnit): number {
  return unit === 'cm' ? TWIPS_PER_UNIT.cm / 4 : TWIPS_PER_UNIT.in / 8
}

export function snap(twips: number, unit: RulerUnit): number {
  const step = gridStep(unit)
  return Math.round(Math.round(twips / step) * step)
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max)
}

export function placed(model: DesignModel, names: string[]): Placed[] {
  const found: Placed[] = []
  for (const section of model.sections) {
    for (const object of section.objects) {
      if (names.includes(object.name)) found.push({ object, sectionHeight: section.height })
    }
  }
  return found
}

/** Limits one offset shared by all objects so each stays inside its own section. */
export function clampOffset(items: Placed[], pageWidth: number, dx: number, dy: number): [number, number] {
  let [minX, maxX, minY, maxY] = [-Infinity, Infinity, -Infinity, Infinity]
  for (const { object, sectionHeight } of items) {
    minX = Math.max(minX, -object.left)
    maxX = Math.min(maxX, pageWidth - object.left - object.width)
    minY = Math.max(minY, -object.top)
    maxY = Math.min(maxY, sectionHeight - object.top - object.height)
  }
  return [clamp(dx, minX, maxX), clamp(dy, minY, maxY)]
}

/** The offset for a drag: the grabbed object's edges land on the grid when snapping. */
export function dragOffset(
  items: Placed[],
  grabbed: DesignObject,
  pageWidth: number,
  dx: number,
  dy: number,
  snapUnit: RulerUnit | null,
): [number, number] {
  const snappedX = snapUnit ? snap(grabbed.left + dx, snapUnit) - grabbed.left : Math.round(dx)
  const snappedY = snapUnit ? snap(grabbed.top + dy, snapUnit) - grabbed.top : Math.round(dy)
  return clampOffset(items, pageWidth, snappedX, snappedY)
}

export function offsetPositions(items: Placed[], dx: number, dy: number): ObjectPosition[] {
  return items.map(({ object }) => ({ name: object.name, left: object.left + dx, top: object.top + dy }))
}

/** Moves the edges `handle` names, keeping the opposite edges fixed. */
export function resized(
  item: Placed,
  pageWidth: number,
  handle: Handle,
  dx: number,
  dy: number,
  snapUnit: RulerUnit | null,
): Geometry {
  const object = item.object
  const fit = (twips: number) => (snapUnit ? snap(twips, snapUnit) : Math.round(twips))
  let [left, top] = [object.left, object.top]
  let [right, bottom] = [object.left + object.width, object.top + object.height]
  if (handle.includes('w')) left = clamp(fit(left + dx), 0, right - MIN_SIZE_TWIPS)
  if (handle.includes('e')) right = clamp(fit(right + dx), left + MIN_SIZE_TWIPS, pageWidth)
  if (handle.includes('n')) top = clamp(fit(top + dy), 0, bottom - MIN_SIZE_TWIPS)
  if (handle.includes('s')) bottom = clamp(fit(bottom + dy), top + MIN_SIZE_TWIPS, item.sectionHeight)
  return { left, top, width: right - left, height: bottom - top }
}

/** New positions of the other movable objects, aligned to `reference` and kept in their sections. */
export function aligned(items: Placed[], reference: DesignObject, edge: AlignEdge, pageWidth: number): ObjectPosition[] {
  const positions: ObjectPosition[] = []
  for (const { object, sectionHeight } of items) {
    if (!object.movable || object.name === reference.name) continue
    let { left, top } = object
    if (edge === 'lefts') left = reference.left
    if (edge === 'centres') left = Math.round(reference.left + (reference.width - object.width) / 2)
    if (edge === 'rights') left = reference.left + reference.width - object.width
    if (edge === 'tops') top = reference.top
    if (edge === 'middles') top = Math.round(reference.top + (reference.height - object.height) / 2)
    if (edge === 'bottoms') top = reference.top + reference.height - object.height
    left = clamp(left, 0, pageWidth - object.width)
    top = clamp(top, 0, sectionHeight - object.height)
    if (left !== object.left || top !== object.top) positions.push({ name: object.name, left, top })
  }
  return positions
}
