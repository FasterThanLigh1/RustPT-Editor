<script setup lang="ts">
import { computed, ref } from 'vue'
import type { Explorer, ExplorerFormula } from '../api'
import { t } from '../i18n'

const props = defineProps<{ explorer: Explorer; openFormula: string | null }>()
const emit = defineEmits<{ openFormula: [formula: ExplorerFormula] }>()

const filter = ref('')

const query = computed(() => filter.value.trim().toLowerCase())
const matches = (name: string) => name.toLowerCase().includes(query.value)
const tables = computed(() =>
  props.explorer.tables
    .map((table) => ({ name: table.name, fields: table.fields.filter((field) => matches(field) || matches(table.name)) }))
    .filter((table) => table.fields.length),
)
const formulas = computed(() => props.explorer.formulas.filter((formula) => matches(formula.name)))
const parameters = computed(() => props.explorer.parameters.filter(matches))
const runningTotals = computed(() => props.explorer.runningTotals.filter(matches))
const groups = computed(() => props.explorer.groups.filter(matches))
/** While filtering every group is open, so a match is never hidden in a closed one. */
const forceOpen = computed(() => (query.value ? true : undefined))
</script>

<template>
  <aside class="explorer">
    <input v-model="filter" class="input filter h-8" type="search" :placeholder="t('filterFields')" :aria-label="t('filterFields')" />
    <details :open="forceOpen">
      <summary>{{ t('databaseFields') }}</summary>
      <details v-for="table in tables" :key="table.name" class="nested" :open="forceOpen">
        <summary>{{ table.name }}</summary>
        <ul>
          <li v-for="field in table.fields" :key="field">{{ field }}</li>
        </ul>
      </details>
    </details>
    <details :open="forceOpen ?? true">
      <summary>{{ t('formulaFields') }}</summary>
      <ul>
        <li v-for="formula in formulas" :key="formula.name">
          <button class="formula-item" :aria-pressed="openFormula === formula.name" @click="emit('openFormula', formula)">
            @{{ formula.name }}
          </button>
        </li>
      </ul>
    </details>
    <details :open="forceOpen ?? true">
      <summary>{{ t('parameterFields') }}</summary>
      <ul>
        <li v-for="name in parameters" :key="name">?{{ name }}</li>
      </ul>
    </details>
    <details :open="forceOpen">
      <summary>{{ t('runningTotalFields') }}</summary>
      <ul>
        <li v-for="name in runningTotals" :key="name">#{{ name }}</li>
      </ul>
    </details>
    <details :open="forceOpen">
      <summary>{{ t('groups') }}</summary>
      <ul>
        <li v-for="name in groups" :key="name">{{ name }}</li>
      </ul>
    </details>
  </aside>
</template>

<style scoped>
.explorer {
  width: 240px;
  flex: none;
  overflow: auto;
  border-right: 1px solid var(--border);
  background: var(--panel);
  font-size: 12px;
  padding: 6px;
}
.filter {
  width: 100%;
  box-sizing: border-box;
  margin-bottom: 6px;
}
summary {
  cursor: pointer;
  padding: 3px 0;
  font-weight: 600;
}
.nested summary {
  font-weight: 400;
}
details details {
  margin-left: 10px;
}
ul {
  list-style: none;
  margin: 0;
  padding-left: 14px;
}
li {
  padding: 1px 0;
  overflow-wrap: anywhere;
  user-select: text;
}
.formula-item {
  display: block;
  width: 100%;
  border: none;
  border-radius: 3px;
  background: none;
  padding: 1px 4px;
  margin-left: -4px;
  font: inherit;
  color: inherit;
  text-align: left;
  cursor: pointer;
}
.formula-item:hover {
  background: var(--muted);
}
.formula-item[aria-pressed='true'] {
  background: var(--accent);
  font-weight: 600;
}
</style>
