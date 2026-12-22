<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import type { ParameterForm, ParameterPrompt } from '../api'

const props = defineProps<{ form: ParameterForm; error: string | null }>()
const emit = defineEmits<{ submit: [values: Record<string, string[]>]; cancel: [] }>()

const dialog = ref<HTMLDialogElement | null>(null)
const texts = reactive<Record<string, string[]>>({})
const invalid = reactive<Record<string, boolean>>({})

for (const prompt of props.form.prompts) {
  const remembered = props.form.remembered[prompt.name]
  const start = remembered ?? (prompt.defaults.length ? [prompt.defaults[0]] : [])
  texts[prompt.name] = prompt.range ? [start[0] ?? '', start[1] ?? ''] : prompt.multiple ? [start.join('\n')] : [start[0] ?? '']
}

onMounted(() => dialog.value?.showModal())

const INPUT_TYPES: Record<string, string> = { Date: 'date', Time: 'time', DateTime: 'datetime-local' }

function inputType(prompt: ParameterPrompt): string {
  return INPUT_TYPES[prompt.valueType] ?? 'text'
}

function isValid(prompt: ParameterPrompt, text: string): boolean {
  const value = text.trim()
  if (!value) return prompt.allowNull || prompt.valueType === 'String' || prompt.range || prompt.multiple
  if (prompt.valueType === 'Number' || prompt.valueType === 'Currency') return Number.isFinite(Number(value))
  if (prompt.valueType === 'Boolean') return ['true', 'false', 'yes', 'no'].includes(value.toLowerCase())
  return true
}

function values(prompt: ParameterPrompt): string[] {
  const entered = texts[prompt.name]
  return prompt.multiple && !prompt.range ? entered[0].split('\n').filter((line) => line.trim()) : entered
}

function submit() {
  let allValid = true
  for (const prompt of props.form.prompts) {
    const valid = values(prompt).every((text) => isValid(prompt, text)) && (values(prompt).length > 0 || prompt.allowNull)
    invalid[prompt.name] = !valid
    allValid &&= valid
  }
  if (!allValid) return
  emit('submit', Object.fromEntries(props.form.prompts.map((prompt) => [prompt.name, values(prompt)])))
}
</script>

<template>
  <dialog ref="dialog" class="parameters" @cancel.prevent="emit('cancel')">
    <form method="dialog" @submit.prevent="submit">
      <h2>Parameters</h2>
      <div v-for="prompt in form.prompts" :key="prompt.name" class="field" :class="{ invalid: invalid[prompt.name] }">
        <label :for="`parameter-${prompt.name}`">{{ prompt.prompt }}</label>
        <template v-if="prompt.range">
          <div class="range">
            <input :id="`parameter-${prompt.name}`" v-model="texts[prompt.name][0]" :type="inputType(prompt)" aria-label="From" />
            <span>to</span>
            <input v-model="texts[prompt.name][1]" :type="inputType(prompt)" aria-label="To" />
          </div>
        </template>
        <textarea v-else-if="prompt.multiple" :id="`parameter-${prompt.name}`" v-model="texts[prompt.name][0]" rows="3"></textarea>
        <select v-else-if="prompt.valueType === 'Boolean'" :id="`parameter-${prompt.name}`" v-model="texts[prompt.name][0]">
          <option value="true">True</option>
          <option value="false">False</option>
        </select>
        <input
          v-else
          :id="`parameter-${prompt.name}`"
          v-model="texts[prompt.name][0]"
          :type="inputType(prompt)"
          :step="prompt.valueType === 'Time' || prompt.valueType === 'DateTime' ? 1 : undefined"
        />
        <span v-if="invalid[prompt.name]" class="message">Enter a valid {{ prompt.valueType.toLowerCase() }}</span>
      </div>
      <p v-if="error" class="message">{{ error }}</p>
      <div class="actions">
        <button type="button" @click="emit('cancel')">Cancel</button>
        <button type="submit" class="primary">OK</button>
      </div>
    </form>
  </dialog>
</template>

<style scoped>
.parameters {
  border: 1px solid var(--line);
  border-radius: 6px;
  padding: 16px;
  min-width: 360px;
  max-height: 80vh;
}
h2 {
  margin: 0 0 12px;
  font-size: 15px;
}
.field {
  display: flex;
  flex-direction: column;
  gap: 4px;
  margin-bottom: 10px;
}
.range {
  display: flex;
  align-items: center;
  gap: 6px;
}
.invalid input,
.invalid textarea,
.invalid select {
  border-color: var(--error);
}
.message {
  color: var(--error);
  font-size: 12px;
}
.actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 12px;
}
</style>
