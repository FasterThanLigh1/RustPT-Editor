<script setup lang="ts">
import { onBeforeUnmount, ref } from 'vue'
import { twipsToPx, type DesignModel, type DesignObject, type Geometry, type ObjectPosition, type RulerUnit } from '../api'
import { dragOffset, offsetPositions, placed, resized, type Handle, type Placed } from '../geometry'
import RulerBar from './RulerBar.vue'

const props = defineProps<{
  model: DesignModel
  zoom: number
  unit: RulerUnit
  snap: boolean
}>()
const selection = defineModel<string[]>('selection', { required: true })
const emit = defineEmits<{
  move: [positions: ObjectPosition[]]
  resize: [name: string, geometry: Geometry]
  editText: [name: string]
}>()

const HANDLES: Handle[] = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w']
const DRAG_THRESHOLD_PX = 3
const MIN_HIT_PX = 6

type Drag =
  | { kind: 'move'; clicked: string; grabbed: DesignObject; items: Placed[]; startX: number; startY: number; dx: number; dy: number; moved: boolean }
  | { kind: 'resize'; item: Placed; handle: Handle; startX: number; startY: number; geometry: Geometry | null }
  | { kind: 'band'; startX: number; startY: number; x: number; y: number }

const drag = ref<Drag | null>(null)
const root = ref<HTMLElement | null>(null)

const px = (twips: number) => `${twipsToPx(twips, props.zoom)}px`
const reference = () => selection.value[selection.value.length - 1]
const snapUnit = () => (props.snap ? props.unit : null)

/** Where an object is drawn: its stored geometry, or where the current drag puts it. */
function shown(object: DesignObject): Geometry {
  const current = drag.value
  if (current?.kind === 'move' && current.moved && current.items.some((item) => item.object.name === object.name)) {
    return { ...object, left: object.left + current.dx, top: object.top + current.dy }
  }
  if (current?.kind === 'resize' && current.geometry && current.item.object.name === object.name) return current.geometry
  return object
}

function boxStyle(geometry: Geometry, minPx = 0): Record<string, string> {
  return {
    left: px(geometry.left),
    top: px(geometry.top),
    width: `${Math.max(twipsToPx(geometry.width, props.zoom), minPx)}px`,
    height: `${Math.max(twipsToPx(geometry.height, props.zoom), minPx)}px`,
  }
}

function objectStyle(object: DesignObject): Record<string, string> {
  const style = boxStyle(shown(object))
  if (object.font) {
    style.fontFamily = `"${object.font.face}", sans-serif`
    style.fontSize = `${object.font.sizePt * props.zoom}pt`
    style.fontWeight = object.font.bold ? '700' : '400'
    style.fontStyle = object.font.italic ? 'italic' : 'normal'
    style.color = object.font.color
    const decorations = [object.font.underline && 'underline', object.font.strikethrough && 'line-through']
    style.textDecoration = decorations.filter(Boolean).join(' ') || 'none'
  }
  style.textAlign = { RightAlign: 'right', HorizontalCenterAlign: 'center', Justified: 'justify' }[object.align] ?? 'left'
  if (!object.line) {
    const color = object.border.color ?? '#000'
    style.borderTop = `${object.border.top === 'none' ? 0 : 1}px ${object.border.top} ${color}`
    style.borderBottom = `${object.border.bottom === 'none' ? 0 : 1}px ${object.border.bottom} ${color}`
    style.borderLeft = `${object.border.left === 'none' ? 0 : 1}px ${object.border.left} ${color}`
    style.borderRight = `${object.border.right === 'none' ? 0 : 1}px ${object.border.right} ${color}`
    if (object.border.background) style.background = object.border.background
  }
  return style
}

function dashArray(style: string, thickness: number): string | undefined {
  const width = Math.max(thickness, 15)
  if (style === 'dashed') return `${width * 4} ${width * 2}`
  if (style === 'dotted') return `${width} ${width * 2}`
  return undefined
}

function startDrag(next: Drag) {
  drag.value = next
  window.addEventListener('pointermove', onPointerMove)
  window.addEventListener('pointerup', onPointerUp)
}

function stopListening() {
  window.removeEventListener('pointermove', onPointerMove)
  window.removeEventListener('pointerup', onPointerUp)
}

onBeforeUnmount(stopListening)

function pressObject(event: PointerEvent, object: DesignObject) {
  if (event.button !== 0) return
  const name = object.name
  if (event.shiftKey || event.metaKey || event.ctrlKey) {
    selection.value = selection.value.includes(name)
      ? selection.value.filter((selected) => selected !== name)
      : [...selection.value, name]
    return
  }
  // The model value updates only after the parent re-renders, so keep the new selection locally.
  const selected = selection.value.includes(name) ? [...selection.value.filter((other) => other !== name), name] : [name]
  selection.value = selected
  const items = placed(props.model, selected).filter((item) => item.object.movable)
  const grabbed = object.movable ? object : (items[0]?.object ?? object)
  startDrag({ kind: 'move', clicked: name, grabbed, items, startX: event.clientX, startY: event.clientY, dx: 0, dy: 0, moved: false })
}

function pressHandle(event: PointerEvent, object: DesignObject, handle: Handle) {
  const item = placed(props.model, [object.name])[0]
  if (event.button !== 0 || !item) return
  startDrag({ kind: 'resize', item, handle, startX: event.clientX, startY: event.clientY, geometry: null })
}

function pressCanvas(event: PointerEvent) {
  if (event.button !== 0) return
  startDrag({ kind: 'band', startX: event.clientX, startY: event.clientY, x: event.clientX, y: event.clientY })
}

function onPointerMove(event: PointerEvent) {
  const current = drag.value
  if (!current) return
  const toTwips = (pixels: number) => (pixels * 15) / props.zoom
  const [dxPx, dyPx] = [event.clientX - current.startX, event.clientY - current.startY]
  if (current.kind === 'move') {
    if (!current.moved && Math.hypot(dxPx, dyPx) < DRAG_THRESHOLD_PX) return
    current.moved = true
    ;[current.dx, current.dy] = dragOffset(current.items, current.grabbed, props.model.pageWidth, toTwips(dxPx), toTwips(dyPx), snapUnit())
  } else if (current.kind === 'resize') {
    current.geometry = resized(current.item, props.model.pageWidth, current.handle, toTwips(dxPx), toTwips(dyPx), snapUnit())
  } else {
    current.x = event.clientX
    current.y = event.clientY
  }
}

function onPointerUp() {
  const finished = drag.value
  drag.value = null
  stopListening()
  if (finished?.kind === 'move' && !finished.moved) {
    selection.value = [finished.clicked]
  } else if (finished?.kind === 'move' && finished.items.length && (finished.dx || finished.dy)) {
    emit('move', offsetPositions(finished.items, finished.dx, finished.dy))
  } else if (finished?.kind === 'resize' && finished.geometry) {
    const before = finished.item.object
    const after = finished.geometry
    const changed = after.left !== before.left || after.top !== before.top || after.width !== before.width || after.height !== before.height
    if (changed) emit('resize', before.name, after)
  } else if (finished?.kind === 'band') {
    selectInBand(finished)
  }
}

function bandRect(band: { startX: number; startY: number; x: number; y: number }) {
  return {
    left: Math.min(band.startX, band.x),
    top: Math.min(band.startY, band.y),
    right: Math.max(band.startX, band.x),
    bottom: Math.max(band.startY, band.y),
  }
}

function selectInBand(band: { startX: number; startY: number; x: number; y: number }) {
  const rect = bandRect(band)
  if (rect.right - rect.left < DRAG_THRESHOLD_PX && rect.bottom - rect.top < DRAG_THRESHOLD_PX) {
    selection.value = []
    return
  }
  const touched: string[] = []
  for (const element of root.value?.querySelectorAll<HTMLElement>('[data-name]') ?? []) {
    const box = element.getBoundingClientRect()
    const overlaps = box.left <= rect.right && box.right >= rect.left && box.top <= rect.bottom && box.bottom >= rect.top
    if (overlaps && element.dataset.name) touched.push(element.dataset.name)
  }
  selection.value = touched
}

function bandStyle(band: { startX: number; startY: number; x: number; y: number }): Record<string, string> {
  const rect = bandRect(band)
  return { left: `${rect.left}px`, top: `${rect.top}px`, width: `${rect.right - rect.left}px`, height: `${rect.bottom - rect.top}px` }
}
</script>

<template>
  <div ref="root" class="design" :class="{ editable: model.editable }" :style="{ '--page-width': px(model.pageWidth) }">
    <div class="ruler-row">
      <div class="gutter corner"></div>
      <div class="vruler-space"></div>
      <RulerBar :length-twips="model.pageWidth" :zoom="zoom" :unit="unit" />
    </div>
    <div v-for="(section, index) in model.sections" :key="index" class="section-row">
      <div
        class="gutter"
        :class="{ suppressed: section.suppressed }"
        :style="{ height: px(section.height) }"
        :title="section.label"
      >
        {{ section.label }}
      </div>
      <RulerBar :length-twips="section.height" :zoom="zoom" :unit="unit" vertical />
      <div
        class="section"
        :class="{ suppressed: section.suppressed }"
        :style="{ height: px(section.height), background: section.background ?? undefined }"
        @pointerdown="pressCanvas"
      >
        <svg class="shapes" :viewBox="`0 0 ${model.pageWidth} ${Math.max(section.height, 1)}`" preserveAspectRatio="none">
          <template v-for="object in section.objects" :key="object.name">
            <rect
              v-if="object.line?.isBox"
              :x="object.line.x1"
              :y="object.line.y1"
              :width="Math.max(object.line.x2 - object.line.x1, 0)"
              :height="Math.max(object.line.y2 - object.line.y1, 0)"
              :fill="object.line.fill ?? 'none'"
              :stroke="object.line.style === 'none' ? 'none' : object.line.color"
              :stroke-width="Math.max(object.line.thickness, 15)"
              :stroke-dasharray="dashArray(object.line.style, object.line.thickness)"
            />
            <line
              v-else-if="object.line"
              :x1="object.line.x1"
              :y1="object.line.y1"
              :x2="object.line.x2"
              :y2="object.line.y2"
              :stroke="object.line.color"
              :stroke-width="Math.max(object.line.thickness, 15)"
              :stroke-dasharray="dashArray(object.line.style, object.line.thickness)"
            />
          </template>
        </svg>
        <template v-for="object in section.objects" :key="`hit-${object.name}`">
          <div
            v-if="object.line"
            class="line-hit"
            :data-name="object.name"
            :style="boxStyle(object, MIN_HIT_PX)"
            :title="object.name"
            @pointerdown.stop="pressObject($event, object)"
          ></div>
        </template>
        <template v-for="object in section.objects" :key="object.name">
          <div
            v-if="!object.line"
            class="object"
            :class="{
              unsupported: object.unsupported,
              frame: !object.font && !object.image,
              field: object.kind === 'Field',
              movable: object.movable,
            }"
            :data-name="object.name"
            :style="objectStyle(object)"
            :title="object.name"
            @pointerdown.stop="pressObject($event, object)"
            @dblclick="object.runs.length && emit('editText', object.name)"
          >
            <img v-if="object.image" :src="object.image" :alt="object.name" />
            <template v-else-if="object.unsupported">
              <svg class="lock" viewBox="0 0 16 16" aria-label="Locked">
                <rect x="3" y="7" width="10" height="8" rx="1" />
                <path d="M5 7V5a3 3 0 0 1 6 0v2" fill="none" />
              </svg>
              <span>{{ object.label }}</span>
            </template>
            <template v-else>{{ object.label }}</template>
          </div>
        </template>
        <template v-for="object in section.objects" :key="`selected-${object.name}`">
          <div
            v-if="selection.includes(object.name)"
            class="selected"
            :class="{ reference: reference() === object.name }"
            :style="boxStyle(shown(object), object.line ? MIN_HIT_PX : 0)"
          >
            <template v-if="object.movable">
              <span
                v-for="handle in HANDLES"
                :key="handle"
                class="handle"
                :class="[handle, { active: selection.length === 1 }]"
                @pointerdown.stop="selection.length === 1 && pressHandle($event, object, handle)"
              ></span>
            </template>
            <svg v-else class="lock badge" viewBox="0 0 16 16" aria-label="Locked">
              <rect x="3" y="7" width="10" height="8" rx="1" />
              <path d="M5 7V5a3 3 0 0 1 6 0v2" fill="none" />
            </svg>
          </div>
        </template>
      </div>
    </div>
    <div v-if="drag?.kind === 'band'" class="band" :style="bandStyle(drag)"></div>
  </div>
</template>

<style scoped>
.design {
  --gutter-width: 200px;
  display: inline-block;
  min-width: 100%;
}
.ruler-row,
.section-row {
  display: flex;
}
.ruler-row {
  position: sticky;
  top: 0;
  z-index: 2;
  background: var(--ruler-bg);
}
.gutter {
  position: sticky;
  left: 0;
  z-index: 1;
  flex: none;
  width: var(--gutter-width);
  box-sizing: border-box;
  padding: 0 6px;
  font-size: 11px;
  line-height: 14px;
  background: var(--panel);
  border-bottom: 1px solid var(--line);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.corner {
  height: 18px;
  border-bottom: none;
}
.vruler-space {
  width: 18px;
  flex: none;
}
.gutter.suppressed {
  color: var(--muted);
}
.section {
  position: relative;
  box-sizing: border-box;
  flex: none;
  width: var(--page-width);
  background: #fff;
  border-bottom: 1px solid var(--line);
  overflow: hidden;
}
.section.suppressed {
  background: #e9e9e9;
}
.shapes {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  pointer-events: none;
}
.object {
  position: absolute;
  box-sizing: border-box;
  overflow: hidden;
  white-space: pre-wrap;
  line-height: 1.15;
  color: #000;
}
.object.field {
  white-space: pre;
}
.object.frame {
  outline: 1px dotted #b0b0b0;
  font-size: 11px;
  color: var(--muted);
}
.object img {
  width: 100%;
  height: 100%;
  object-fit: contain;
}
.object.unsupported {
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 2px 4px;
  border: 1px dashed var(--muted) !important;
  background: #f6f6f6;
  color: var(--muted);
  font-size: 11px;
}
.lock {
  width: 12px;
  height: 12px;
  flex: none;
  stroke: currentColor;
  fill: none;
}
.editable .object.movable {
  cursor: move;
}
.line-hit {
  position: absolute;
}
.selected {
  position: absolute;
  box-sizing: border-box;
  outline: 1px solid var(--accent);
  pointer-events: none;
}
.handle {
  position: absolute;
  width: 7px;
  height: 7px;
  margin: -4px 0 0 -4px;
  box-sizing: border-box;
  border: 1px solid var(--accent);
  background: #fff;
}
.reference .handle {
  background: var(--accent);
}
.handle.active {
  pointer-events: auto;
}
.handle.nw { left: 0; top: 0; cursor: nwse-resize; }
.handle.n { left: 50%; top: 0; cursor: ns-resize; }
.handle.ne { left: 100%; top: 0; cursor: nesw-resize; }
.handle.e { left: 100%; top: 50%; cursor: ew-resize; }
.handle.se { left: 100%; top: 100%; cursor: nwse-resize; }
.handle.s { left: 50%; top: 100%; cursor: ns-resize; }
.handle.sw { left: 0; top: 100%; cursor: nesw-resize; }
.handle.w { left: 0; top: 50%; cursor: ew-resize; }
.badge {
  position: absolute;
  top: -6px;
  right: -6px;
  padding: 1px;
  background: #fff;
  color: var(--accent);
}
.band {
  position: fixed;
  border: 1px dashed var(--accent);
  background: rgba(47, 93, 155, 0.08);
  pointer-events: none;
  z-index: 3;
}
</style>
