<script setup lang="ts">
import { ref, watch } from 'vue'
import { api, errorText, type PageView, type PreviewInfo } from '../api'
import PageSvg from './PageSvg.vue'

const props = defineProps<{ info: PreviewInfo; zoom: number }>()
const emit = defineEmits<{ error: [message: string]; pageWidth: [twips: number] }>()

const pageIndex = ref(0)
const goToText = ref('1')
const view = ref<PageView | null>(null)

async function loadPage(index: number) {
  try {
    view.value = await api.previewPage(index)
    emit('pageWidth', view.value.page.size.width)
  } catch (error) {
    emit('error', errorText(error))
  }
}

watch(
  () => props.info,
  () => {
    pageIndex.value = 0
    view.value = null
    if (props.info.pageCount > 0) loadPage(0)
  },
  { immediate: true },
)

watch(pageIndex, (index) => {
  goToText.value = String(index + 1)
  loadPage(index)
})

function goTo(index: number) {
  pageIndex.value = Math.min(Math.max(index, 0), Math.max(props.info.pageCount - 1, 0))
  goToText.value = String(pageIndex.value + 1)
}
</script>

<template>
  <div class="preview">
    <div class="pager">
      <button :disabled="pageIndex === 0" aria-label="First page" @click="goTo(0)">⏮</button>
      <button :disabled="pageIndex === 0" aria-label="Previous page" @click="goTo(pageIndex - 1)">◀</button>
      <input
        v-model="goToText"
        class="page-number"
        aria-label="Page number"
        @keydown.enter="goTo(Number(goToText) - 1)"
        @blur="goTo(Number(goToText) - 1)"
      />
      <span>of {{ info.pageCount }}</span>
      <button :disabled="pageIndex >= info.pageCount - 1" aria-label="Next page" @click="goTo(pageIndex + 1)">▶</button>
      <button :disabled="pageIndex >= info.pageCount - 1" aria-label="Last page" @click="goTo(info.pageCount - 1)">⏭</button>
    </div>
    <details v-if="info.notes.length" class="notes">
      <summary>Rendering notes ({{ info.notes.length }})</summary>
      <ul>
        <li v-for="(note, index) in info.notes" :key="index">{{ note }}</li>
      </ul>
    </details>
    <div class="pages">
      <PageSvg v-if="view" :view="view" :zoom="zoom" />
    </div>
  </div>
</template>

<style scoped>
.preview {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}
.pager {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 4px 8px;
  border-bottom: 1px solid var(--line);
  background: var(--panel);
}
.page-number {
  width: 48px;
  text-align: center;
}
.notes {
  padding: 4px 8px;
  border-bottom: 1px solid var(--line);
  font-size: 12px;
  max-height: 30vh;
  overflow: auto;
}
.notes ul {
  margin: 4px 0;
  padding-left: 18px;
}
.pages {
  flex: 1;
  overflow: auto;
  background: var(--canvas);
}
</style>
