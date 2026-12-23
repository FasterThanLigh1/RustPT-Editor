// Section editing: height limits, drop places for a reorder, and whole-section selections.
// The limits match the Rust checks in `sections.rs`, so a drag stops where the backend would refuse.

import type { DesignModel, DesignObject, DesignSection, RulerUnit } from './api'
import { snap } from './geometry.ts'

/** A section row as laid out on screen, in client pixels. */
export interface SectionRow {
  name: string
  area: number
  top: number
  bottom: number
}

/** Where a dragged section lands, and the y of the drop line. */
export interface DropPlace {
  target: string
  after: boolean
  lineY: number
  /** False when the section would land where it already is. */
  changes: boolean
}

export function clampHeight(section: DesignSection, height: number, snapUnit: RulerUnit | null): number {
  const fitted = snapUnit ? snap(height, snapUnit) : Math.round(height)
  return Math.min(Math.max(fitted, section.lowestHeight, 0), section.highestHeight ?? Infinity)
}

/** The drop place for `moving` at pointer y, or null when y is outside its area's rows. */
export function dropPlace(rows: SectionRow[], moving: string, y: number): DropPlace | null {
  const own = rows.find((row) => row.name === moving)
  if (!own) return null
  const area = rows.filter((row) => row.area === own.area)
  if (y < area[0].top || y > area[area.length - 1].bottom) return null
  const others = area.filter((row) => row.name !== moving)
  if (!others.length) return null
  const index = others.filter((row) => (row.top + row.bottom) / 2 < y).length
  const after = index === others.length
  const target = after ? others[others.length - 1] : others[index]
  const changes = index !== area.findIndex((row) => row.name === moving)
  return { target: target.name, after, lineY: after ? target.bottom : target.top, changes }
}

/** The neighbour a section swaps with when moved one place up or down in its area. */
export function neighbourPlace(model: DesignModel, name: string, direction: -1 | 1): { target: string; after: boolean } | null {
  const section = model.sections.find((candidate) => candidate.name === name)
  if (!section) return null
  const area = model.sections.filter((candidate) => candidate.area === section.area)
  const neighbour = area[area.indexOf(section) + direction]
  return neighbour ? { target: neighbour.name, after: direction === 1 } : null
}

/** The section whose objects are exactly the selection, if any. */
export function wholeSection(model: DesignModel, selection: string[]): DesignSection | null {
  if (!selection.length) return null
  const chosen = new Set(selection)
  const section = model.sections.find((candidate) => candidate.objects.some((object) => chosen.has(object.name)))
  const exact = section && section.objects.length === chosen.size && section.objects.every((object) => chosen.has(object.name))
  return exact ? section : null
}

function bottomOf(object: DesignObject): number {
  return Math.max(object.top + object.height, object.line?.y2 ?? 0)
}

/** The vertical offset for shifting a whole section: snapped on `anchor`, kept inside the section. */
export function shiftOffset(section: DesignSection, anchor: DesignObject, dy: number, snapUnit: RulerUnit | null): number {
  const snapped = snapUnit ? snap(anchor.top + dy, snapUnit) - anchor.top : Math.round(dy)
  const highestTop = Math.min(...section.objects.map((object) => object.top))
  const lowestBottom = Math.max(...section.objects.map(bottomOf))
  return Math.min(Math.max(snapped, -highestTop), section.height - lowestBottom)
}
