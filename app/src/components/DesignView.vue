<script setup lang="ts">
import { onBeforeUnmount, ref } from 'vue'
import { twipsToPx, type DesignModel, type DesignObject, type DesignSection, type Geometry, type ObjectPosition, type RulerUnit } from '../api'
import { dragOffset, formatLength, gridStep, offsetPositions, placed, resized, type Handle, type Placed } from '../geometry'
import { clampHeight, dropPlace, shiftOffset, wholeSection, type DropPlace, type SectionRow } from '../sections'
import { t } from '../i18n'
import RulerBar from './RulerBar.vue'

const props = defineProps<{
  model: DesignModel
  zoom: number
  unit: RulerUnit
  snap: boolean
  selectedSection: string | null
}>()
const selection = defineModel<string[]>('selection', { required: true })
const emit = defineEmits<{
  move: [positions: ObjectPosition[]]
  resize: [name: string, geometry: Geometry]
  activate: [object: DesignObject]
  contextMenu: [object: DesignObject, x: number, y: number]
  selectSection: [name: string]
  sectionContextMenu: [section: DesignSection, x: number, y: number]
  resizeSection: [name: string, height: number]
  moveSection: [name: string, target: string, after: boolean]
  shiftSection: [name: string, dy: number]
}>()

const HANDLES: Handle[] = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w']
const DRAG_THRESHOLD_PX = 3
const MIN_HIT_PX = 6
/** Below this spacing the snap grid is noise rather than a guide. */
const MIN_GRID_PX = 5

type Drag =
  | { kind: 'move'; clicked: string; grabbed: DesignObject; items: Placed[]; startX: number; startY: number; dx: number; dy: number; moved: boolean }
  | { kind: 'resize'; item: Placed; handle: Handle; startX: number; startY: number; geometry: Geometry | null }
  | { kind: 'band'; startX: number; startY: number; x: number; y: number }
  | { kind: 'height'; section: DesignSection; startX: number; startY: number; height: number }
  | { kind: 'reorder'; section: DesignSection; startX: number; startY: number; moved: boolean; drop: DropPlace | null; lineTop: number }
  | { kind: 'shift'; section: DesignSection; clicked: string; grabbed: DesignObject; startX: number; startY: number; dy: number; moved: boolean }

const drag = ref<Drag | null>(null)
const root = ref<HTMLElement | null>(null)

const px = (twips: number) => `${twipsToPx(twips, props.zoom)}px`
const reference = () => selection.value[selection.value.length - 1]
const snapUnit = () => (props.snap ? props.unit : null)

/** How far a whole-section shift currently moves `object`. */
function shiftOf(object: DesignObject): number {
  const current = drag.value
  return current?.kind === 'shift' && current.moved && current.section.objects.includes(object) ? current.dy : 0
}

function heightOf(section: DesignSection): number {
  const current = drag.value
  return current?.kind === 'height' && current.section.name === section.name ? current.height : section.height
}

/** Where an object is drawn: its stored geometry, or where the current drag puts it. */
function shown(object: DesignObject): Geometry {
  const current = drag.value
  if (shiftOf(object)) return { ...object, top: object.top + shiftOf(object) }
  if (current?.kind === 'move' && current.moved && current.items.some((item) => item.object.name === object.name)) {
    return { ...object, left: object.left + current.dx, top: object.top + current.dy }
  }
  if (current?.kind === 'resize' && current.geometry && current.item.object.name === object.name) return current.geometry
  return object
}

function gridStyle(): Record<string, string> {
  const spacing = twipsToPx(gridStep(props.unit), props.zoom)
  if (!props.snap || spacing < MIN_GRID_PX) return {}
  return { '--grid': `${spacing}px` }
}

function objectLabel(object: DesignObject): string {
  return `${object.kind}: ${object.label || object.name}`
}

function selectOnly(name: string) {
  selection.value = [name]
}

function showContextMenu(event: MouseEvent, object: DesignObject) {
  if (!selection.value.includes(object.name)) selection.value = [object.name]
  emit('contextMenu', object, event.clientX, event.clientY)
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
  const whole = props.model.editable ? wholeSection(props.model, selection.value) : null
  if (whole?.objects.includes(object)) {
    startDrag({ kind: 'shift', section: whole, clicked: name, grabbed: object, startX: event.clientX, startY: event.clientY, dy: 0, moved: false })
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

function pressLabel(event: PointerEvent, section: DesignSection) {
  if (event.button !== 0) return
  if (!props.model.editable) {
    emit('selectSection', section.name)
    return
  }
  startDrag({ kind: 'reorder', section, startX: event.clientX, startY: event.clientY, moved: false, drop: null, lineTop: 0 })
}

function pressEdge(event: PointerEvent, section: DesignSection) {
  if (event.button !== 0 || !props.model.editable) return
  startDrag({ kind: 'height', section, startX: event.clientX, startY: event.clientY, height: section.height })
}

function sectionRows(): SectionRow[] {
  return [...(root.value?.querySelectorAll<HTMLElement>('.section-block') ?? [])].map((element) => {
    const box = element.getBoundingClientRect()
    return { name: element.dataset.section ?? '', area: Number(element.dataset.area), top: box.top, bottom: box.bottom }
  })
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
  } else if (current.kind === 'shift') {
    if (!current.moved && Math.hypot(dxPx, dyPx) < DRAG_THRESHOLD_PX) return
    current.moved = true
    current.dy = shiftOffset(current.section, current.grabbed, toTwips(dyPx), snapUnit())
  } else if (current.kind === 'height') {
    current.height = clampHeight(current.section, current.section.height + toTwips(dyPx), snapUnit())
  } else if (current.kind === 'reorder') {
    if (!current.moved && Math.abs(dyPx) < DRAG_THRESHOLD_PX) return
    current.moved = true
    current.drop = dropPlace(sectionRows(), current.section.name, event.clientY)
    current.lineTop = (current.drop?.lineY ?? 0) - (root.value?.getBoundingClientRect().top ?? 0)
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
  } else if (finished?.kind === 'shift') {
    if (!finished.moved) selection.value = [finished.clicked]
    else if (finished.dy) emit('shiftSection', finished.section.name, finished.dy)
  } else if (finished?.kind === 'height' && finished.height !== finished.section.height) {
    emit('resizeSection', finished.section.name, finished.height)
  } else if (finished?.kind === 'reorder') {
    if (!finished.moved) emit('selectSection', finished.section.name)
    else if (finished.drop?.changes) emit('moveSection', finished.section.name, finished.drop.target, finished.drop.after)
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
  <div
    ref="root"
    class="design"
    :class="{ editable: model.editable, reordering: drag?.kind === 'reorder' && drag.moved, 'no-drop': drag?.kind === 'reorder' && drag.moved && !drag.drop }"
    :style="{ '--page-width': px(model.pageWidth) }"
  >
    <div class="ruler-row">
      <div class="gutter corner"></div>
      <div class="vruler-space"></div>
      <RulerBar :length-twips="model.pageWidth" :zoom="zoom" :unit="unit" />
    </div>
    <div v-for="section in model.sections" :key="section.name" class="section-block" :data-section="section.name" :data-area="section.area">
    <div class="section-row">
      <div
        class="gutter"
        :class="{ suppressed: section.suppressed, 'selected-section': selectedSection === section.name }"
        :style="{ height: px(heightOf(section)) }"
        :title="section.label"
        role="button"
        tabindex="0"
        :aria-pressed="selectedSection === section.name"
        @pointerdown="pressLabel($event, section)"
        @contextmenu.prevent="emit('sectionContextMenu', section, $event.clientX, $event.clientY)"
        @keydown.enter.space.prevent="emit('selectSection', section.name)"
      >
        {{ section.label }}
      </div>
      <RulerBar :length-twips="heightOf(section)" :zoom="zoom" :unit="unit" vertical />
      <div
        class="section"
        :class="{ suppressed: section.suppressed, 'snap-grid': '--grid' in gridStyle() }"
        :style="{ height: px(heightOf(section)), backgroundColor: section.background ?? undefined, ...gridStyle() }"
        @pointerdown="pressCanvas"
      >
        <svg class="shapes" :viewBox="`0 0 ${model.pageWidth} ${Math.max(heightOf(section), 1)}`" preserveAspectRatio="none">
          <template v-for="object in section.objects" :key="object.name">
            <rect
              v-if="object.line?.isBox"
              :transform="shiftOf(object) ? `translate(0 ${shiftOf(object)})` : undefined"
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
              :transform="shiftOf(object) ? `translate(0 ${shiftOf(object)})` : undefined"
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
            :style="boxStyle(shown(object), MIN_HIT_PX)"
            :title="object.name"
            tabindex="0"
            :aria-label="objectLabel(object)"
            @pointerdown.stop="pressObject($event, object)"
            @contextmenu.prevent="showContextMenu($event, object)"
            @keydown.enter.space.prevent="selectOnly(object.name)"
          ></div>
        </template>
        <template v-for="object in section.objects" :key="object.name">
          <div
            v-if="!object.line"
            class="object"
            :class="{
              unsupported: object.unsupported,
              frame: !object.font && !object.image,
              'field-object': object.kind === 'Field',
              movable: object.movable,
            }"
            :data-name="object.name"
            :style="objectStyle(object)"
            :title="object.name"
            tabindex="0"
            :aria-label="objectLabel(object)"
            @pointerdown.stop="pressObject($event, object)"
            @dblclick="emit('activate', object)"
            @contextmenu.prevent="showContextMenu($event, object)"
            @keydown.enter.space.prevent="selectOnly(object.name)"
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
            <svg v-else class="lock lock-badge" viewBox="0 0 16 16" role="img" :aria-label="t('locked')">
              <title>{{ t('locked') }}</title>
              <rect x="3" y="7" width="10" height="8" rx="1" />
              <path d="M5 7V5a3 3 0 0 1 6 0v2" fill="none" />
            </svg>
          </div>
        </template>
      </div>
    </div>
    <div
      class="section-edge"
      :class="{ resizable: model.editable, active: drag?.kind === 'height' && drag.section.name === section.name }"
      role="separator"
      aria-orientation="horizontal"
      :aria-label="t('resizeSection', { section: section.label })"
      @pointerdown="pressEdge($event, section)"
    >
      <span v-if="drag?.kind === 'height' && drag.section.name === section.name" class="height-tag">
        {{ formatLength(drag.height, unit) }} {{ unit }}
      </span>
    </div>
    </div>
    <div v-if="drag?.kind === 'reorder' && drag.drop" class="drop-line" :style="{ top: `${drag.lineTop}px` }"></div>
    <div v-if="drag?.kind === 'band'" class="band" :style="bandStyle(drag)"></div>
  </div>
</template>

<style scoped>
.design {
  --gutter-width: 200px;
  position: relative;
  display: inline-block;
  min-width: 100%;
}
.design.reordering,
.design.reordering * {
  cursor: grabbing !important;
}
.design.no-drop,
.design.no-drop * {
  cursor: not-allowed !important;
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
  font-size: 12px;
  line-height: 16px;
  /* A zero-height section still shows its label, so it can be selected and dragged. */
  min-height: 16px;
  background: var(--panel);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  user-select: none;
}
.editable .gutter {
  cursor: grab;
}
.gutter:focus-visible {
  outline: 2px solid var(--canvas-accent);
  outline-offset: -2px;
}
.gutter.selected-section {
  background: var(--accent);
  font-weight: 600;
}
.section-edge {
  position: relative;
  height: 5px;
  background: var(--muted);
  border-bottom: 1px solid var(--border);
}
.section-edge.resizable {
  cursor: row-resize;
}
.section-edge.resizable:hover,
.section-edge.active {
  background: var(--canvas-accent);
}
.height-tag {
  position: absolute;
  left: calc(var(--gutter-width) + 28px);
  top: 8px;
  z-index: 3;
  padding: 1px 6px;
  border-radius: 3px;
  background: var(--canvas-accent);
  color: #fff;
  font-size: 11px;
  white-space: nowrap;
  pointer-events: none;
}
.drop-line {
  position: absolute;
  left: 0;
  right: 0;
  height: 0;
  border-top: 2px solid var(--canvas-accent);
  z-index: 3;
  pointer-events: none;
}
.corner {
  height: 20px;
  border-bottom: none;
}
.vruler-space {
  width: 20px;
  flex: none;
}
.gutter.suppressed {
  color: var(--muted-foreground);
}
.section {
  position: relative;
  box-sizing: border-box;
  flex: none;
  width: var(--page-width);
  background: #fff;
  overflow: hidden;
}
.section.suppressed {
  background-color: #e9e9e9;
}
.section.snap-grid {
  background-image: radial-gradient(circle, var(--grid-dot) 0.75px, transparent 1px);
  background-size: var(--grid) var(--grid);
  background-position: calc(var(--grid) / -2) calc(var(--grid) / -2);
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
  outline: 1px solid var(--object-frame);
  outline-offset: -1px;
}
.object:hover,
.line-hit:hover {
  outline: 1px solid var(--canvas-accent);
  outline-offset: -1px;
}
.object:focus-visible,
.line-hit:focus-visible {
  outline: 2px solid var(--canvas-accent);
  outline-offset: 1px;
}
.object.field-object {
  white-space: pre;
}
.object.frame {
  font-size: 11px;
  color: var(--muted-foreground);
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
  border: 1px dashed var(--muted-foreground) !important;
  background: #f6f6f6;
  color: var(--muted-foreground);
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
  outline: 1px solid var(--canvas-accent);
  pointer-events: none;
}
.handle {
  position: absolute;
  width: 7px;
  height: 7px;
  margin: -4px 0 0 -4px;
  box-sizing: border-box;
  border: 1px solid var(--canvas-accent);
  background: #fff;
}
.reference .handle {
  background: var(--canvas-accent);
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
.lock-badge {
  position: absolute;
  top: -6px;
  right: -6px;
  padding: 1px;
  background: #fff;
  color: var(--canvas-accent);
}
.band {
  position: fixed;
  border: 1px dashed var(--canvas-accent);
  background: rgba(47, 93, 155, 0.08);
  pointer-events: none;
  z-index: 3;
}
</style>
