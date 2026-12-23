<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { ask } from '@tauri-apps/plugin-dialog'
import type { BorderStyle, DesignModel, DesignObject, DesignRun, DesignSection, Geometry, RulerUnit } from '../api'
import Icon from './Icon.vue'
import { formatLength, parseLength, type AlignEdge } from '../geometry'
import { t } from '../i18n'
import { messages, type MessageKey } from '../messages'

const props = defineProps<{
  model: DesignModel
  partName: string
  object: DesignObject | null
  section: DesignSection | null
  wholeSectionLabel: string | null
  selectedCount: number
  referenceName: string | null
  unit: RulerUnit
}>()
const emit = defineEmits<{
  geometry: [name: string, geometry: Geometry]
  text: [name: string, run: number, text: string]
  addLine: [name: string, after: number, text: string]
  deleteLine: [name: string, line: number]
  lineSpacing: [name: string, multiple: number]
  align: [edge: AlignEdge]
  sectionHeight: [name: string, height: number]
  refuse: [message: string]
}>()

const GEOMETRY_FIELDS: { key: keyof Geometry; label: string | MessageKey }[] = [
  { key: 'left', label: 'X' },
  { key: 'top', label: 'Y' },
  { key: 'width', label: 'width' },
  { key: 'height', label: 'height' },
]
const ALIGN_EDGES: { edge: AlignEdge; label: MessageKey }[] = [
  { edge: 'lefts', label: 'alignLefts' },
  { edge: 'centres', label: 'alignCentres' },
  { edge: 'rights', label: 'alignRights' },
  { edge: 'tops', label: 'alignTops' },
  { edge: 'middles', label: 'alignMiddles' },
  { edge: 'bottoms', label: 'alignBottoms' },
]
const SIDES: { key: 'top' | 'right' | 'bottom' | 'left'; label: MessageKey }[] = [
  { key: 'top', label: 'sideTop' },
  { key: 'right', label: 'sideRight' },
  { key: 'bottom', label: 'sideBottom' },
  { key: 'left', label: 'sideLeft' },
]

const runList = ref<HTMLElement | null>(null)
const geometryError = ref<keyof Geometry | null>(null)
const sectionError = ref<string | null>(null)
/** The refused text, kept in the field until the user fixes it. */
const refusedHeight = ref<string | null>(null)

/** The line new lines go after: the last one focused, else the last line. */
const selectedLine = ref<number | null>(null)
const newLineAfter = ref<number | null>(null)
const newLineInput = ref<HTMLInputElement[]>([])
const spacingError = ref(false)

interface LineGroup {
  line: number
  runs: DesignRun[]
}

const lineGroups = computed<LineGroup[]>(() => {
  const groups: LineGroup[] = []
  for (const run of props.object?.runs ?? []) {
    const last = groups[groups.length - 1]
    if (last?.line === run.line) last.runs.push(run)
    else groups.push({ line: run.line, runs: [run] })
  }
  return groups
})
const targetLine = computed(() => {
  const lastLine = lineGroups.value.length - 1
  return selectedLine.value !== null && selectedLine.value <= lastLine ? selectedLine.value : lastLine
})

const objectCount = computed(() => props.model.sections.reduce((count, section) => count + section.objects.length, 0))

watch(
  () => props.object?.name,
  () => {
    geometryError.value = null
    selectedLine.value = null
    newLineAfter.value = null
    spacingError.value = false
  },
)
watch(
  () => [props.section?.name, props.section?.height],
  () => {
    sectionError.value = null
    refusedHeight.value = null
  },
)

/** Refused heights keep the typed text and name the limit. */
function applySectionHeight(event: Event, section: DesignSection) {
  const text = (event.target as HTMLInputElement).value
  const typed = parseLength(text, props.unit)
  const limit = (twips: number) => ({ value: formatLength(twips, props.unit), unit: props.unit })
  if (typed === null) sectionError.value = t('invalidLength', { unit: props.unit })
  else if (typed < section.lowestHeight) sectionError.value = t('sectionHeightTooLow', limit(section.lowestHeight))
  else if (section.highestHeight !== null && typed > section.highestHeight) sectionError.value = t('sectionHeightTooHigh', limit(section.highestHeight))
  else {
    sectionError.value = null
    refusedHeight.value = null
    if (typed !== section.height) emit('sectionHeight', section.name, typed)
    return
  }
  refusedHeight.value = text
}

/** A message by key when one exists, otherwise the text itself (X, Y, unknown object kinds). */
function label(keyOrText: string): string {
  return keyOrText in messages.en ? t(keyOrText as MessageKey) : keyOrText
}

function kindLabel(kind: string): string {
  const key = `kind_${kind}`
  return key in messages.en ? t(key as MessageKey) : kind
}

function applyGeometry(event: Event, key: keyof Geometry) {
  const input = event.target as HTMLInputElement
  const object = props.object
  if (!object) return
  const twips = parseLength(input.value, props.unit)
  if (twips === null) {
    geometryError.value = key
    return
  }
  geometryError.value = null
  if (twips === object[key]) {
    input.value = formatLength(object[key], props.unit)
    return
  }
  const { left, top, width, height } = object
  emit('geometry', object.name, { left, top, width, height, [key]: twips })
}

function refusal(text: string): string | null {
  if (/[\r\n]/.test(text)) return t('lineBreakRefused')
  if (text.includes('\0')) return t('nulRefused')
  return null
}

function checkPaste(event: ClipboardEvent) {
  const message = refusal(event.clipboardData?.getData('text/plain') ?? '')
  if (message) {
    event.preventDefault()
    emit('refuse', message)
  }
}

function applyRun(event: Event, run: number, before: string) {
  const input = event.target as HTMLInputElement
  if (!props.object || input.value === before) return
  const message = refusal(input.value)
  if (message) {
    input.value = before
    emit('refuse', message)
    return
  }
  emit('text', props.object.name, run, input.value)
}

function revertRun(event: KeyboardEvent, before: string) {
  const input = event.target as HTMLInputElement
  input.value = before
  input.blur()
}

async function startNewLine() {
  newLineAfter.value = targetLine.value
  await nextTick()
  newLineInput.value[0]?.focus()
}

/** Adds the typed line; an empty one is dropped. Enter and the blur that follows commit once. */
function commitNewLine(event: Event) {
  const after = newLineAfter.value
  const text = (event.target as HTMLInputElement).value
  newLineAfter.value = null
  if (!props.object || after === null || text === '') return
  const message = refusal(text)
  if (message) {
    emit('refuse', message)
    return
  }
  selectedLine.value = after + 1
  emit('addLine', props.object.name, after, text)
}

/** Deleting a line that holds a field asks first, since the field goes with it. */
async function deleteLine(group: LineGroup) {
  const object = props.object
  if (!object) return
  const field = group.runs.find((run) => run.index === null)
  if (field) {
    const confirmed = await ask(t('deleteFieldLine', { number: group.line + 1, field: field.text }), {
      title: object.name,
      kind: 'warning',
      okLabel: t('delete'),
      cancelLabel: t('cancel'),
    })
    if (!confirmed) return
  }
  selectedLine.value = null
  emit('deleteLine', object.name, group.line)
}

function applySpacing(event: Event) {
  const input = event.target as HTMLInputElement
  const object = props.object
  const multiple = Number(input.value.trim().replace(',', '.'))
  if (!object) return
  spacingError.value = !(input.value.trim() !== '' && Number.isFinite(multiple) && multiple > 0)
  if (!spacingError.value && multiple !== object.lineSpacing) emit('lineSpacing', object.name, multiple)
}

/** Plain words for a border, e.g. "Top, Bottom: dashed". */
function borderText(border: BorderStyle): string {
  const styled = SIDES.filter((side) => border[side.key] !== 'none')
  if (!styled.length) return t('noBorder')
  const styles = [...new Set(styled.map((side) => border[side.key]))]
  if (styled.length === 4 && styles.length === 1) return t('allSides', { style: styles[0] })
  return styles
    .map((style) => {
      const sides = styled.filter((side) => border[side.key] === style).map((side) => t(side.label))
      return `${sides.join(', ')}: ${style}`
    })
    .join('; ')
}

/** Focuses the first editable text run; used when a text object is double-clicked. */
async function focusFirstRun() {
  await nextTick()
  runList.value?.querySelector<HTMLInputElement>('input:not([readonly])')?.focus()
}

defineExpose({ focusFirstRun })
</script>

<template>
  <aside class="properties">
    <template v-if="selectedCount > 1">
      <h3>{{ wholeSectionLabel ? t('allObjectsIn', { section: wholeSectionLabel }) : t('objectsSelected', { count: selectedCount }) }}</h3>
      <template v-if="referenceName">
        <p class="muted">{{ t('alignTo', { name: referenceName }) }}</p>
        <div class="align-buttons">
          <button
            v-for="choice in ALIGN_EDGES"
            :key="choice.edge"
            class="btn"
            data-variant="outline"
            data-size="sm"
            @click="emit('align', choice.edge)">
            {{ t(choice.label) }}
          </button>
        </div>
        <p class="muted">{{ t('alignHint') }}</p>
      </template>
    </template>

    <template v-else-if="object">
      <h3>{{ object.name }}</h3>
      <p class="muted">{{ kindLabel(object.kind) }}</p>
      <p v-if="!object.movable" class="note">{{ t('locked') }}</p>
      <div class="geometry-grid">
        <label v-for="field in GEOMETRY_FIELDS" :key="field.key">
          <span>{{ label(field.label) }} ({{ unit }})</span>
          <input
            :key="`${object.name}-${field.key}-${object[field.key]}-${unit}`"
            :value="formatLength(object[field.key], unit)"
            :readonly="!object.movable"
            class="input h-8"
            :aria-invalid="geometryError === field.key"
            inputmode="decimal"
            @keydown.enter="($event.target as HTMLInputElement).blur()"
            @change="applyGeometry($event, field.key)"
          />
        </label>
      </div>
      <p v-if="geometryError" class="error" role="alert">{{ t('invalidLength', { unit }) }}</p>

      <div v-if="object.runs.length" ref="runList" class="runs">
        <h4>{{ t('text') }}</h4>
        <template v-for="group in lineGroups" :key="`${object.name}-${group.line}`">
          <div
            class="line"
            :class="{ selected: object.linesEditable && group.line === targetLine }"
            @focusin="selectedLine = group.line">
            <div v-if="object.linesEditable || lineGroups.length > 1" class="line-head">
              <span>{{ t('line', { number: group.line + 1 }) }}</span>
              <button
                v-if="object.linesEditable && lineGroups.length > 1"
                class="btn" data-variant="ghost" data-size="icon-sm"
                :aria-label="t('deleteLine', { number: group.line + 1 })"
                :title="t('deleteLine', { number: group.line + 1 })"
                @click="deleteLine(group)">
                <Icon name="close" />
              </button>
            </div>
            <input
              v-for="(run, position) in group.runs"
              :key="`${position}-${run.text}`"
              :value="run.text"
              :readonly="!run.editable || run.index === null"
              :title="run.index === null ? t('embeddedField') : undefined"
              class="input h-8"
              :class="{ embedded: run.index === null }"
              @paste="checkPaste"
              @keydown.enter="($event.target as HTMLInputElement).blur()"
              @keydown.esc.stop="revertRun($event, run.text)"
              @change="run.index !== null && applyRun($event, run.index, run.text)"
            />
          </div>
          <input
            v-if="newLineAfter === group.line"
            ref="newLineInput"
            class="input h-8"
            :placeholder="t('newLine')"
            @paste="checkPaste"
            @keydown.enter="($event.target as HTMLInputElement).blur()"
            @keydown.esc.stop="newLineAfter = null"
            @blur="commitNewLine"
          />
        </template>
        <template v-if="object.linesEditable">
          <button class="btn" data-variant="outline" data-size="sm" @click="startNewLine">
            <Icon name="plus" />{{ t('addLine') }}
          </button>
          <label>
            <span>{{ t('lineSpacing') }}</span>
            <input
              :key="`${object.name}-spacing-${object.lineSpacing}`"
              :value="object.lineSpacing ?? ''"
              class="input h-8"
              :aria-invalid="spacingError"
              inputmode="decimal"
              @keydown.enter="($event.target as HTMLInputElement).blur()"
              @change="applySpacing"
            />
          </label>
          <p v-if="spacingError" class="error" role="alert">{{ t('invalidSpacing') }}</p>
        </template>
      </div>

      <dl>
        <template v-if="object.font">
          <dt>{{ t('font') }}</dt>
          <dd>
            {{ object.font.face }}, {{ object.font.sizePt }} pt{{ object.font.bold ? `, ${t('bold')}` : ''
            }}{{ object.font.italic ? `, ${t('italic')}` : '' }}
          </dd>
          <dt>{{ t('colour') }}</dt>
          <dd><span class="swatch" :style="{ background: object.font.color }"></span>{{ object.font.color }}</dd>
        </template>
        <dt>{{ t('border') }}</dt>
        <dd>{{ borderText(object.border) }}</dd>
      </dl>
    </template>

    <template v-else-if="section">
      <h3>{{ section.label }}</h3>
      <p class="muted">{{ section.name }}</p>
      <label>
        <span>{{ t('height') }} ({{ unit }})</span>
        <input
          :key="`${section.name}-${section.height}-${unit}`"
          :value="refusedHeight ?? formatLength(section.height, unit)"
          :readonly="!model.editable"
          class="input h-8"
          :aria-invalid="sectionError !== null"
          inputmode="decimal"
          @keydown.enter="($event.target as HTMLInputElement).blur()"
          @change="applySectionHeight($event, section)"
        />
      </label>
      <p v-if="sectionError" class="error" role="alert">{{ sectionError }}</p>
    </template>

    <template v-else>
      <h3>{{ partName }}</h3>
      <p class="muted">{{ t('partInfo', { sections: model.sections.length, objects: objectCount }) }}</p>
      <dl>
        <dt>{{ t('pageWidth') }}</dt>
        <dd>{{ formatLength(model.pageWidth, unit) }} {{ unit }}</dd>
      </dl>
    </template>
  </aside>
</template>

<style scoped>
.properties {
  width: 240px;
  flex: none;
  overflow: auto;
  border-left: 1px solid var(--border);
  background: var(--panel);
  font-size: 12px;
  padding: 8px;
}
h3 {
  margin: 0;
  font-size: 13px;
  overflow-wrap: anywhere;
}
h4 {
  margin: 14px 0 4px;
  font-size: 12px;
}
.muted {
  margin: 2px 0 8px;
  color: var(--muted-foreground);
}
.note {
  margin: 0 0 8px;
  padding: 4px 6px;
  border: 1px solid var(--border);
  border-radius: 4px;
  background: #fff;
}
.error {
  margin: 6px 0 0;
  color: var(--destructive);
}
.geometry-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 6px;
}
label {
  display: flex;
  flex-direction: column;
  gap: 2px;
}
input {
  width: 100%;
  min-width: 0;
  box-sizing: border-box;
}
input[readonly] {
  background: transparent;
  color: var(--muted-foreground);
}
.runs {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.runs label span,
.line-head span {
  color: var(--muted-foreground);
}
.line {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding-left: 6px;
  border-left: 2px solid transparent;
}
.line.selected {
  border-left-color: var(--canvas-accent);
}
.line-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  min-height: 24px;
}
.runs input.embedded {
  font-style: italic;
}
.align-buttons {
  display: grid;
  grid-template-columns: 1fr 1fr 1fr;
  gap: 4px;
}
dl {
  display: grid;
  grid-template-columns: auto 1fr;
  gap: 4px 8px;
  margin: 14px 0 0;
}
dt {
  color: var(--muted-foreground);
}
dd {
  margin: 0;
  overflow-wrap: anywhere;
}
.swatch {
  display: inline-block;
  width: 10px;
  height: 10px;
  margin-right: 4px;
  border: 1px solid var(--border);
  vertical-align: -1px;
}
</style>
