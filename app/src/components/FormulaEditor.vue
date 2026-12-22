<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from 'vue'
import { ask } from '@tauri-apps/plugin-dialog'
import { api, errorText, type ExplorerFormula, type FormulaProblem } from '../api'

const props = defineProps<{
  formula: ExplorerFormula
  part: number
  readOnly: boolean
}>()
const emit = defineEmits<{
  apply: [text: string]
  cancel: []
}>()

const CHECK_DELAY_MS = 300

const text = ref(props.formula.text)
const problems = ref<FormulaProblem[]>([])
const checkError = ref<string | null>(null)
let timer: ReturnType<typeof setTimeout> | undefined
let latestCheck = 0

async function check() {
  const id = ++latestCheck
  try {
    const found = await api.checkFormula(props.part, props.formula.name, text.value)
    if (id !== latestCheck) return
    problems.value = found
    checkError.value = null
  } catch (error) {
    if (id === latestCheck) checkError.value = errorText(error)
  }
}

watch(
  text,
  () => {
    clearTimeout(timer)
    timer = setTimeout(check, CHECK_DELAY_MS)
  },
  { immediate: true },
)

onBeforeUnmount(() => clearTimeout(timer))

async function apply() {
  clearTimeout(timer)
  await check()
  if (problems.value.some((problem) => problem.isError)) {
    const confirmed = await ask('The check found errors in this formula. Apply it anyway?', {
      title: `@${props.formula.name}`,
      kind: 'warning',
      okLabel: 'Apply anyway',
      cancelLabel: 'Back',
    })
    if (!confirmed) return
  }
  emit('apply', text.value)
}
</script>

<template>
  <aside class="formula-editor">
    <h3>@{{ formula.name }} · {{ formula.syntax }} syntax</h3>
    <textarea v-model="text" :readonly="readOnly" spellcheck="false" aria-label="Formula text"></textarea>
    <ul v-if="problems.length || checkError" class="problems">
      <li v-if="checkError" class="error">{{ checkError }}</li>
      <li v-for="(problem, index) in problems" :key="index" :class="{ error: problem.isError }">
        {{ problem.isError ? 'Error' : 'Warning' }}, line {{ problem.line }}, column {{ problem.column }}: {{ problem.message }}
      </li>
    </ul>
    <div class="actions">
      <button @click="emit('cancel')">{{ readOnly ? 'Close' : 'Cancel' }}</button>
      <button v-if="!readOnly" class="primary" :disabled="text === formula.text" @click="apply">Apply</button>
    </div>
  </aside>
</template>

<style scoped>
.formula-editor {
  width: 360px;
  flex: none;
  display: flex;
  flex-direction: column;
  gap: 8px;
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
textarea {
  flex: 1;
  min-height: 160px;
  resize: none;
  font-family: ui-monospace, Menlo, Consolas, monospace;
  font-size: 12px;
  white-space: pre;
}
.problems {
  margin: 0;
  padding: 0;
  list-style: none;
  max-height: 30%;
  overflow: auto;
}
.problems li {
  padding: 2px 0;
  color: #8a5a00;
}
.problems li.error {
  color: var(--error);
}
.actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
</style>
