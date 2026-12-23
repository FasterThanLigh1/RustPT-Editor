<script setup lang="ts">
import { onMounted, ref } from 'vue'
import type { Geometry, RulerUnit, SaveSummary } from '../api'
import { formatLength } from '../geometry'
import { t } from '../i18n'

const props = defineProps<{
  summary: SaveSummary
  unit: RulerUnit
  /** A section's label at a place in its area, when the dialog can know it. */
  sectionLabelAt: (part: string, name: string, place: number) => string | null
}>()
const emit = defineEmits<{ close: [] }>()
const dialog = ref<HTMLDialogElement | null>(null)

onMounted(() => dialog.value?.showModal())

const pair = (x: number, y: number) => `${formatLength(x, props.unit)}, ${formatLength(y, props.unit)} ${props.unit}`

type SectionChange = SaveSummary['parts'][number]['sections'][number]

function sectionLines(part: string, change: SectionChange): string[] {
  const lines: string[] = []
  if (change.before.height !== change.after.height) {
    const [before, after] = [formatLength(change.before.height, props.unit), formatLength(change.after.height, props.unit)]
    lines.push(`${t('height')} ${before} → ${after} ${props.unit}`)
  }
  if (change.before.place !== change.after.place) {
    const label = (place: number) => props.sectionLabelAt(part, change.name, place) ?? `#${place + 1}`
    lines.push(t('sectionPlace', { before: label(change.before.place), after: label(change.after.place) }))
  }
  return lines
}

type ObjectChange = SaveSummary['parts'][number]['objects'][number]

function lineChanges(change: ObjectChange): string[] {
  const lines: string[] = []
  if (change.linesBefore !== change.linesAfter) lines.push(t('linesChanged', { before: change.linesBefore, after: change.linesAfter }))
  if (change.spacingBefore !== change.spacingAfter) {
    lines.push(t('spacingChanged', { before: change.spacingBefore ?? '–', after: change.spacingAfter ?? '–' }))
  }
  return lines
}

function geometryLines(before: Geometry, after: Geometry): string[] {
  const lines: string[] = []
  if (before.left !== after.left || before.top !== after.top) {
    lines.push(`${t('position')} ${pair(before.left, before.top)} → ${pair(after.left, after.top)}`)
  }
  if (before.width !== after.width || before.height !== after.height) {
    lines.push(`${t('size')} ${pair(before.width, before.height)} → ${pair(after.width, after.height)}`)
  }
  return lines
}
</script>

<template>
  <dialog ref="dialog" class="dialog" @cancel.prevent="emit('close')">
    <div class="summary sm:max-w-xl">
      <header>
        <h2>{{ t('savedTitle', { name: summary.path.split(/[\\/]/).pop() ?? summary.path }) }}</h2>
        <p>{{ t('savedCheck', { count: summary.checkedRecords }) }}</p>
      </header>
      <section>
        <p v-if="!summary.parts.length">{{ t('noChanges') }}</p>
        <div v-for="part in summary.parts" :key="part.part">
          <h3>{{ part.part === 'main' ? t('mainReport') : part.part }}</h3>
          <ul>
            <li v-for="object in part.objects" :key="object.name">
              <strong>{{ object.name }}</strong>
              <div v-for="line in [...geometryLines(object.before, object.after), ...lineChanges(object)]" :key="line">{{ line }}</div>
              <div v-for="run in object.runs" :key="run.index">“{{ run.before }}” → “{{ run.after }}”</div>
            </li>
            <li v-for="section in part.sections" :key="`section-${section.name}`">
              <strong>{{ sectionLabelAt(part.part, section.name, section.after.place) ?? section.name }}</strong>
              <div v-for="line in sectionLines(part.part, section)" :key="line">{{ line }}</div>
            </li>
            <li v-for="formula in part.formulas" :key="formula.name">
              <strong>@{{ formula.name }}</strong>
              <div class="diff-label">{{ t('before') }}</div>
              <pre>{{ formula.before }}</pre>
              <div class="diff-label">{{ t('after') }}</div>
              <pre class="after">{{ formula.after }}</pre>
            </li>
          </ul>
        </div>
      </section>
      <footer>
        <button class="btn" @click="emit('close')">{{ t('ok') }}</button>
      </footer>
    </div>
  </dialog>
</template>

<style scoped>
.summary > section {
  max-height: 55vh;
  overflow: auto;
}
h3 {
  margin: 12px 0 4px;
  font-weight: 600;
}
ul {
  margin: 0;
  padding-left: 16px;
  list-style: disc;
}
li {
  margin-bottom: 8px;
}
pre {
  margin: 2px 0;
  padding: 6px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--muted);
  white-space: pre-wrap;
  font-family: var(--font-mono);
  font-size: 12px;
}
.diff-label {
  margin-top: 6px;
  color: var(--muted-foreground);
  font-size: 12px;
}
pre.after {
  border-color: var(--canvas-accent);
}
</style>
