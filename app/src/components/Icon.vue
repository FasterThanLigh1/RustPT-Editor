<script setup lang="ts">
/** A 16px stroke icon; all icons share one stroke width so the toolbar reads as one set. */
const PATHS = {
  first: 'M4 3v10M12 3 7 8l5 5',
  previous: 'M10 3 5 8l5 5',
  next: 'M6 3l5 5-5 5',
  last: 'M12 3v10M4 3l5 5-5 5',
  plus: 'M8 3v10M3 8h10',
  minus: 'M3 8h10',
  close: 'M4 4l8 8M12 4l-8 8',
  undo: 'M5 4 2 7l3 3M2 7h7a4 4 0 0 1 0 8H7',
  redo: 'M11 4l3 3-3 3M14 7H7a4 4 0 0 0 0 8h2',
  chevron: 'M5 6l3 3 3-3',
} as const

defineProps<{ name: keyof typeof PATHS }>()
</script>

<template>
  <svg class="icon" viewBox="0 0 16 16" aria-hidden="true">
    <path :d="PATHS[name]" />
  </svg>
</template>

<style scoped>
.icon {
  width: 16px;
  height: 16px;
  flex: none;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.5;
  stroke-linecap: round;
  stroke-linejoin: round;
  vertical-align: middle;
}
</style>
