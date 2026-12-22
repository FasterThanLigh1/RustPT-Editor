<script setup lang="ts">
import type { Explorer, ExplorerFormula } from '../api'

defineProps<{ explorer: Explorer; openFormula: string | null }>()
const emit = defineEmits<{ openFormula: [formula: ExplorerFormula] }>()
</script>

<template>
  <aside class="explorer">
    <details open>
      <summary>Database fields</summary>
      <details v-for="table in explorer.tables" :key="table.name" class="nested">
        <summary>{{ table.name }}</summary>
        <ul>
          <li v-for="field in table.fields" :key="field">{{ field }}</li>
        </ul>
      </details>
    </details>
    <details open>
      <summary>Formula fields</summary>
      <ul>
        <li v-for="formula in explorer.formulas" :key="formula.name">
          <button
            class="link"
            :aria-pressed="openFormula === formula.name"
            @click="emit('openFormula', formula)"
          >
            @{{ formula.name }}
          </button>
        </li>
      </ul>
    </details>
    <details open>
      <summary>Parameter fields</summary>
      <ul>
        <li v-for="name in explorer.parameters" :key="name">?{{ name }}</li>
      </ul>
    </details>
    <details>
      <summary>Running total fields</summary>
      <ul>
        <li v-for="name in explorer.runningTotals" :key="name">#{{ name }}</li>
      </ul>
    </details>
    <details>
      <summary>Groups</summary>
      <ul>
        <li v-for="name in explorer.groups" :key="name">{{ name }}</li>
      </ul>
    </details>
  </aside>
</template>

<style scoped>
.explorer {
  width: 240px;
  flex: none;
  overflow: auto;
  border-right: 1px solid var(--line);
  background: var(--panel);
  font-size: 12px;
  padding: 6px;
}
summary {
  cursor: default;
  padding: 2px 0;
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
}
.link {
  border: none;
  background: none;
  padding: 0;
  font: inherit;
  color: inherit;
  text-align: left;
}
.link[aria-pressed='true'] {
  font-weight: 600;
}
</style>
