<script setup lang="ts">
import { cssColor, twipsToPx, type DrawOp, type Fill, type PageView, type Stroke } from '../api'

const props = defineProps<{ view: PageView; zoom: number }>()

function fillColor(fill: Fill | null): string {
  if (!fill) return 'none'
  if ('Solid' in fill) return cssColor(fill.Solid)
  // shortcut: gradients draw in their first stop colour, hatches in their background; draw the real pattern if charts need it
  if ('LinearGradient' in fill) return fill.LinearGradient.stops[0] ? cssColor(fill.LinearGradient.stops[0][1]) : 'none'
  return cssColor(fill.Hatch.bg)
}

function strokeAttributes(stroke: Stroke | null) {
  if (!stroke) return { stroke: 'none' }
  const width = Math.max(stroke.width, 10)
  const dashes = { Dashed: `${width * 4} ${width * 2}`, Dotted: `${width} ${width * 2}` } as Record<string, string>
  return {
    stroke: cssColor(stroke.color),
    'stroke-width': width,
    'stroke-dasharray': dashes[stroke.style],
  }
}

type TextOp = Extract<DrawOp, { op: 'Text' }>

function textX(op: TextOp): number {
  if (op.align === 'Center') return op.bounds.left + op.bounds.width / 2
  if (op.align === 'Right') return op.bounds.left + op.bounds.width
  return op.bounds.left
}

function textAnchor(op: TextOp): string {
  return { Center: 'middle', Right: 'end' }[op.align as string] ?? 'start'
}

function textBaseline(op: TextOp): number {
  return op.bounds.top + (op.metrics?.ascent ?? op.font.size_pt * 20 * 0.8)
}

function textDecoration(op: TextOp): string | undefined {
  const parts = [op.font.underline && 'underline', op.font.strikethrough && 'line-through'].filter(Boolean)
  return parts.length ? parts.join(' ') : undefined
}

function rotation(op: TextOp): string | undefined {
  if (!op.rotation) return undefined
  const centerX = op.bounds.left + op.bounds.width / 2
  const centerY = op.bounds.top + op.bounds.height / 2
  return `rotate(${-op.rotation} ${centerX} ${centerY})`
}

const width = () => twipsToPx(props.view.page.size.width, props.zoom)
const height = () => twipsToPx(props.view.page.size.height, props.zoom)
</script>

<template>
  <svg
    class="page"
    :width="width()"
    :height="height()"
    :viewBox="`0 0 ${view.page.size.width} ${view.page.size.height}`"
    role="img"
    :aria-label="`Page ${view.page.number}`"
  >
    <rect :width="view.page.size.width" :height="view.page.size.height" fill="#fff" />
    <g :transform="`translate(${view.page.origin.x} ${view.page.origin.y})`">
      <template v-for="(op, index) in view.page.ops" :key="index">
        <text
          v-if="op.op === 'Text'"
          :x="textX(op)"
          :y="textBaseline(op)"
          :text-anchor="textAnchor(op)"
          :font-family="`'${op.font.family}', sans-serif`"
          :font-size="op.font.size_pt * 20"
          :font-weight="op.font.bold ? 700 : 400"
          :font-style="op.font.italic ? 'italic' : 'normal'"
          :text-decoration="textDecoration(op)"
          :fill="cssColor(op.color)"
          :transform="rotation(op)"
          xml:space="preserve"
        >{{ op.text }}</text>
        <rect
          v-else-if="op.op === 'Rect'"
          :x="op.bounds.left"
          :y="op.bounds.top"
          :width="op.bounds.width"
          :height="op.bounds.height"
          :rx="op.corner_radius"
          :fill="fillColor(op.fill)"
          v-bind="strokeAttributes(op.stroke)"
        />
        <ellipse
          v-else-if="op.op === 'Ellipse'"
          :cx="op.bounds.left + op.bounds.width / 2"
          :cy="op.bounds.top + op.bounds.height / 2"
          :rx="op.bounds.width / 2"
          :ry="op.bounds.height / 2"
          :fill="fillColor(op.fill)"
          v-bind="strokeAttributes(op.stroke)"
        />
        <line
          v-else-if="op.op === 'Line'"
          :x1="op.from.x"
          :y1="op.from.y"
          :x2="op.to.x"
          :y2="op.to.y"
          v-bind="strokeAttributes(op.stroke)"
        />
        <polygon
          v-else-if="op.op === 'Polygon' && op.closed"
          :points="op.points.map((p) => `${p.x},${p.y}`).join(' ')"
          :fill="fillColor(op.fill)"
          v-bind="strokeAttributes(op.stroke)"
        />
        <polyline
          v-else-if="op.op === 'Polygon'"
          :points="op.points.map((p) => `${p.x},${p.y}`).join(' ')"
          fill="none"
          v-bind="strokeAttributes(op.stroke)"
        />
        <image
          v-else-if="op.op === 'Image' && view.images[op.image_id]"
          :href="view.images[op.image_id]"
          :x="op.bounds.left"
          :y="op.bounds.top"
          :width="op.bounds.width"
          :height="op.bounds.height"
          :preserveAspectRatio="op.fit === 'Contain' ? 'xMidYMid meet' : 'none'"
        />
      </template>
    </g>
  </svg>
</template>

<style scoped>
.page {
  display: block;
  margin: 16px auto;
  border: 1px solid var(--border);
}
</style>
