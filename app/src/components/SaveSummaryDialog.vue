<script setup lang="ts">
import { onMounted, ref } from 'vue'
import type { Geometry, RulerUnit, SaveSummary } from '../api'
import { formatLength } from '../geometry'

const props = defineProps<{ summary: SaveSummary; unit: RulerUnit }>()
const emit = defineEmits<{ close: [] }>()
const dialog = ref<HTMLDialogElement | null>(null)

onMounted(() => dialog.value?.showModal())

const pair = (x: number, y: number) => `${formatLength(x, props.unit)}, ${formatLength(y, props.unit)} ${props.unit}`

function geometryLines(before: Geometry, after: Geometry): string[] {
  const lines: string[] = []
  if (before.left !== after.left || before.top !== after.top) {
    lines.push(`Position ${pair(before.left, before.top)} → ${pair(after.left, after.top)}`)
  }
  if (before.width !== after.width || before.height !== after.height) {
    lines.push(`Size ${pair(before.width, before.height)} → ${pair(after.width, after.height)}`)
  }
  return lines
}
</script>

<template>
  <dialog ref="dialog" class="summary" @cancel.prevent="emit('close')">
    <h2>Saved {{ summary.path.split(/[\\/]/).pop() }}</h2>
    <p>Re-opened and checked: only the edited records changed ({{ summary.checkedRecords }}).</p>
    <p v-if="!summary.parts.length">No changes.</p>
    <section v-for="part in summary.parts" :key="part.part">
      <h3>{{ part.part === 'main' ? 'Main report' : part.part }}</h3>
      <ul>
        <li v-for="object in part.objects" :key="object.name">
          <strong>{{ object.name }}</strong>
          <div v-for="line in geometryLines(object.before, object.after)" :key="line">{{ line }}</div>
          <div v-for="run in object.runs" :key="run.index">“{{ run.before }}” → “{{ run.after }}”</div>
        </li>
        <li v-for="formula in part.formulas" :key="formula.name">
          <strong>@{{ formula.name }}</strong>
          <pre>{{ formula.before }}</pre>
          <pre>{{ formula.after }}</pre>
        </li>
      </ul>
    </section>
    <div class="actions">
      <button class="primary" @click="emit('close')">OK</button>
    </div>
  </dialog>
</template>

<style scoped>
.summary {
  border: 1px solid var(--line);
  border-radius: 6px;
  padding: 16px;
  min-width: 420px;
  max-width: 640px;
  max-height: 80vh;
  font-size: 13px;
}
h2 {
  margin: 0 0 8px;
  font-size: 15px;
}
h3 {
  margin: 12px 0 4px;
  font-size: 13px;
}
p {
  margin: 0 0 6px;
}
ul {
  margin: 0;
  padding-left: 16px;
}
li {
  margin-bottom: 6px;
}
pre {
  margin: 2px 0;
  padding: 4px 6px;
  border: 1px solid var(--line);
  background: #fff;
  white-space: pre-wrap;
  font-size: 12px;
  user-select: text;
}
pre + pre {
  border-color: var(--accent);
}
.actions {
  display: flex;
  justify-content: flex-end;
  margin-top: 12px;
}
</style>
