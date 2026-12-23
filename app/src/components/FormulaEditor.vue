<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from 'vue'
import { ask } from '@tauri-apps/plugin-dialog'
import { api, errorText, type ExplorerFormula, type FormulaProblem } from '../api'
import { t } from '../i18n'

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
    const confirmed = await ask(t('formulaHasErrors'), {
      title: `@${props.formula.name}`,
      kind: 'warning',
      okLabel: t('applyAnyway'),
      cancelLabel: t('back'),
    })
    if (!confirmed) return
  }
  emit('apply', text.value)
}

/** True when the editor may close: nothing unapplied, or the user agreed to discard it. */
async function confirmLeave(): Promise<boolean> {
  if (props.readOnly || text.value === props.formula.text) return true
  return ask(t('discardFormulaEdits', { name: props.formula.name }), {
    title: `@${props.formula.name}`,
    kind: 'warning',
    okLabel: t('discard'),
    cancelLabel: t('cancel'),
  })
}

defineExpose({ confirmLeave })
</script>

<template>
  <aside class="formula-editor">
    <h3>{{ t('formulaTitle', { name: formula.name, syntax: formula.syntax }) }}</h3>
    <textarea
      v-model="text"
      class="textarea"
      :readonly="readOnly"
      spellcheck="false"
      :aria-label="t('formulaText')"
      @keydown.esc="emit('cancel')"
    ></textarea>
    <ul v-if="problems.length || checkError" class="problems">
      <li v-if="checkError" class="error">{{ checkError }}</li>
      <li v-for="(problem, index) in problems" :key="index" :class="{ error: problem.isError }">
        {{
          t(problem.isError ? 'problemError' : 'problemWarning', {
            line: problem.line,
            column: problem.column,
            message: problem.message,
          })
        }}
      </li>
    </ul>
    <div class="actions">
      <button class="btn" data-variant="outline" data-size="sm" @click="emit('cancel')">{{ readOnly ? t('close') : t('cancel') }}</button>
      <button v-if="!readOnly" class="btn" data-size="sm" :disabled="text === formula.text" @click="apply">{{ t('apply') }}</button>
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
  color: var(--destructive);
}
.actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
</style>
