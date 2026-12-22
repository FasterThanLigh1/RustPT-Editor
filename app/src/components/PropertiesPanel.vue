<script setup lang="ts">
import { nextTick, ref } from 'vue'
import type { DesignObject, Geometry, RulerUnit } from '../api'
import { formatLength, parseLength } from '../geometry'

const props = defineProps<{
  object: DesignObject | null
  selectedCount: number
  unit: RulerUnit
}>()
const emit = defineEmits<{
  geometry: [name: string, geometry: Geometry]
  text: [name: string, run: number, text: string]
  refuse: [message: string]
}>()

const LINE_BREAK_MESSAGE = 'Line breaks cannot be stored in a text run.'
const NUL_MESSAGE = 'The text contains a NUL character, which a report cannot store.'
const GEOMETRY_FIELDS: { key: keyof Geometry; label: string }[] = [
  { key: 'left', label: 'X' },
  { key: 'top', label: 'Y' },
  { key: 'width', label: 'Width' },
  { key: 'height', label: 'Height' },
]

const runList = ref<HTMLElement | null>(null)

function applyGeometry(event: Event, key: keyof Geometry) {
  const input = event.target as HTMLInputElement
  const object = props.object
  if (!object) return
  const twips = parseLength(input.value, props.unit)
  if (twips === null || twips === object[key]) {
    input.value = formatLength(object[key], props.unit)
    return
  }
  const { left, top, width, height } = object
  emit('geometry', object.name, { left, top, width, height, [key]: twips })
}

function refusal(text: string): string | null {
  if (/[\r\n]/.test(text)) return LINE_BREAK_MESSAGE
  if (text.includes('\0')) return NUL_MESSAGE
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

/** Focuses the first editable text run; used when a text object is double-clicked. */
async function focusFirstRun() {
  await nextTick()
  runList.value?.querySelector<HTMLInputElement>('input:not([readonly])')?.focus()
}

defineExpose({ focusFirstRun })
</script>

<template>
  <aside class="properties">
    <p v-if="selectedCount > 1" class="muted">{{ selectedCount }} objects selected</p>
    <template v-else-if="object">
      <h3>{{ object.name }}</h3>
      <p class="muted">{{ object.kind }}</p>
      <div class="grid">
        <label v-for="field in GEOMETRY_FIELDS" :key="field.key">
          <span>{{ field.label }} ({{ unit }})</span>
          <input
            :key="`${object.name}-${field.key}-${object[field.key]}-${unit}`"
            :value="formatLength(object[field.key], unit)"
            :readonly="!object.movable"
            inputmode="decimal"
            @keydown.enter="($event.target as HTMLInputElement).blur()"
            @change="applyGeometry($event, field.key)"
          />
        </label>
      </div>

      <div v-if="object.runs.length" ref="runList" class="runs">
        <h4>Text</h4>
        <input
          v-for="(run, position) in object.runs"
          :key="`${object.name}-${position}-${run.text}`"
          :value="run.text"
          :readonly="!run.editable || run.index === null"
          :class="{ embedded: run.index === null }"
          @paste="checkPaste"
          @keydown.enter="($event.target as HTMLInputElement).blur()"
          @change="run.index !== null && applyRun($event, run.index, run.text)"
        />
      </div>

      <dl v-if="object.font">
        <dt>Font</dt>
        <dd>
          {{ object.font.face }}, {{ object.font.sizePt }} pt{{ object.font.bold ? ', bold' : ''
          }}{{ object.font.italic ? ', italic' : '' }}
        </dd>
        <dt>Colour</dt>
        <dd><span class="swatch" :style="{ background: object.font.color }"></span>{{ object.font.color }}</dd>
      </dl>
      <dl>
        <dt>Border</dt>
        <dd>
          {{
            [object.border.top, object.border.right, object.border.bottom, object.border.left].every((side) => side === 'none')
              ? 'none'
              : `${object.border.top} ${object.border.right} ${object.border.bottom} ${object.border.left}`
          }}
        </dd>
      </dl>
    </template>
  </aside>
</template>

<style scoped>
.properties {
  width: 240px;
  flex: none;
  overflow: auto;
  border-left: 1px solid var(--line);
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
  margin: 12px 0 4px;
  font-size: 12px;
}
.muted {
  margin: 2px 0 8px;
  color: var(--muted);
}
.grid {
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
  color: var(--muted);
}
.runs {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.runs input.embedded {
  font-style: italic;
}
dl {
  display: grid;
  grid-template-columns: auto 1fr;
  gap: 4px 8px;
  margin: 12px 0 0;
}
dt {
  color: var(--muted);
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
  border: 1px solid var(--line);
  vertical-align: -1px;
}
</style>
