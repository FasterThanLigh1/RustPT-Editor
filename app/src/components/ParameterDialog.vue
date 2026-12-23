<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import type { ParameterForm, ParameterPrompt } from '../api'
import { t } from '../i18n'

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
  <dialog ref="dialog" class="dialog" @cancel.prevent="emit('cancel')">
    <form method="dialog" class="parameters" @submit.prevent="submit">
      <header>
        <h2>{{ t('parametersTitle') }}</h2>
      </header>
      <section>
        <div v-for="prompt in form.prompts" :key="prompt.name" class="field">
          <label class="label" :for="`parameter-${prompt.name}`">{{ prompt.prompt }}</label>
          <div v-if="prompt.range" class="range">
            <input
              :id="`parameter-${prompt.name}`"
              v-model="texts[prompt.name][0]"
              class="input"
              :type="inputType(prompt)"
              :aria-label="t('rangeFrom')"
              :aria-invalid="invalid[prompt.name]"
            />
            <span>{{ t('rangeTo') }}</span>
            <input
              v-model="texts[prompt.name][1]"
              class="input"
              :type="inputType(prompt)"
              :aria-label="t('rangeEnd')"
              :aria-invalid="invalid[prompt.name]"
            />
          </div>
          <textarea
            v-else-if="prompt.multiple"
            :id="`parameter-${prompt.name}`"
            v-model="texts[prompt.name][0]"
            rows="3"
            :aria-invalid="invalid[prompt.name]"
          ></textarea>
          <select
            v-else-if="prompt.valueType === 'Boolean'"
            :id="`parameter-${prompt.name}`"
            v-model="texts[prompt.name][0]"
            :aria-invalid="invalid[prompt.name]"
          >
            <option value="true">{{ t('yes') }}</option>
            <option value="false">{{ t('no') }}</option>
          </select>
          <input
            v-else
            :id="`parameter-${prompt.name}`"
            v-model="texts[prompt.name][0]"
            :type="inputType(prompt)"
            :step="prompt.valueType === 'Time' || prompt.valueType === 'DateTime' ? 1 : undefined"
            :aria-invalid="invalid[prompt.name]"
          />
          <p v-if="invalid[prompt.name]" role="alert">{{ t('invalidValue', { type: prompt.valueType }) }}</p>
        </div>
        <p v-if="error" class="error-message" role="alert">{{ error }}</p>
      </section>
      <footer>
        <button type="button" class="btn" data-variant="outline" @click="emit('cancel')">{{ t('cancel') }}</button>
        <button type="submit" class="btn">{{ t('ok') }}</button>
      </footer>
    </form>
  </dialog>
</template>

<style scoped>
.parameters > section {
  display: flex;
  flex-direction: column;
  gap: 16px;
  max-height: 60vh;
  overflow: auto;
}
.range {
  display: flex;
  align-items: center;
  gap: 8px;
}
.error-message {
  color: var(--destructive);
}
</style>
