<script setup lang="ts">
import { computed } from 'vue'
import { twipsToPx, type RulerUnit } from '../api'
import { TWIPS_PER_UNIT } from '../geometry'

const props = defineProps<{
  lengthTwips: number
  zoom: number
  unit: RulerUnit
  vertical?: boolean
}>()

const THICKNESS = 20
const STEPS_PER_UNIT = { cm: 4, in: 8 }

const lengthPx = computed(() => twipsToPx(props.lengthTwips, props.zoom))

const ticks = computed(() => {
  const unitTwips = TWIPS_PER_UNIT[props.unit]
  const steps = STEPS_PER_UNIT[props.unit]
  const result: { at: number; size: number; label: string | null }[] = []
  for (let step = 0; (step * unitTwips) / steps <= props.lengthTwips; step++) {
    const at = twipsToPx((step * unitTwips) / steps, props.zoom)
    const isWhole = step % steps === 0
    const isHalf = step % (steps / 2) === 0
    result.push({
      at,
      size: isWhole ? THICKNESS * 0.6 : isHalf ? THICKNESS * 0.4 : THICKNESS * 0.2,
      label: isWhole && step > 0 ? String(step / steps) : null,
    })
  }
  return result
})
</script>

<template>
  <svg
    class="ruler"
    :width="vertical ? THICKNESS : lengthPx"
    :height="vertical ? lengthPx : THICKNESS"
    aria-hidden="true"
  >
    <template v-for="tick in ticks" :key="tick.at">
      <line
        v-if="vertical"
        :x1="THICKNESS - tick.size"
        :x2="THICKNESS"
        :y1="tick.at + 0.5"
        :y2="tick.at + 0.5"
      />
      <line v-else :x1="tick.at + 0.5" :x2="tick.at + 0.5" :y1="THICKNESS - tick.size" :y2="THICKNESS" />
      <text v-if="tick.label && !vertical" :x="tick.at + 2" y="11">{{ tick.label }}</text>
      <text v-if="tick.label && vertical" x="1" :y="tick.at + 12">{{ tick.label }}</text>
    </template>
  </svg>
</template>

<style scoped>
.ruler {
  display: block;
  background: var(--ruler-bg);
  flex: none;
}
.ruler line {
  stroke: var(--muted-foreground);
  stroke-width: 1;
}
.ruler text {
  font-size: 11px;
  fill: var(--muted-foreground);
}
</style>
