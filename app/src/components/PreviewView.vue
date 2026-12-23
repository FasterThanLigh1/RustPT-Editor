<script setup lang="ts">
import { ref, watch } from 'vue'
import { api, errorText, type PageView, type PreviewInfo } from '../api'
import { t } from '../i18n'
import Icon from './Icon.vue'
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
    <div v-if="info.pageCount" class="pager">
      <button class="btn" data-variant="ghost" data-size="icon-sm" :disabled="pageIndex === 0" :aria-label="t('firstPage')" :title="t('firstPage')" @click="goTo(0)">
        <Icon name="first" />
      </button>
      <button
        class="btn" data-variant="ghost" data-size="icon-sm"
        :disabled="pageIndex === 0"
        :aria-label="t('previousPage')"
        :title="t('previousPage')"
        @click="goTo(pageIndex - 1)"
      >
        <Icon name="previous" />
      </button>
      <input
        v-model="goToText"
        class="input page-number h-8"
        inputmode="numeric"
        :aria-label="t('pageNumber')"
        @keydown.enter="goTo(Number(goToText) - 1)"
        @blur="goTo(Number(goToText) - 1)"
      />
      <span>{{ t('pageOf', { count: info.pageCount }) }}</span>
      <button
        class="btn" data-variant="ghost" data-size="icon-sm"
        :disabled="pageIndex >= info.pageCount - 1"
        :aria-label="t('nextPage')"
        :title="t('nextPage')"
        @click="goTo(pageIndex + 1)"
      >
        <Icon name="next" />
      </button>
      <button
        class="btn" data-variant="ghost" data-size="icon-sm"
        :disabled="pageIndex >= info.pageCount - 1"
        :aria-label="t('lastPage')"
        :title="t('lastPage')"
        @click="goTo(info.pageCount - 1)"
      >
        <Icon name="last" />
      </button>
    </div>
    <p v-else class="no-pages">{{ t('noPages') }}</p>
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
  border-bottom: 1px solid var(--border);
  background: var(--panel);
}
.page-number {
  width: 48px;
  text-align: center;
}
.no-pages {
  margin: 0;
  padding: 24px;
  text-align: center;
  color: var(--muted-foreground);
}
.pages {
  flex: 1;
  overflow: auto;
  background: var(--canvas);
}
</style>
