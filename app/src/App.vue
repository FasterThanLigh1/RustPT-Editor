<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { ask, open, save } from '@tauri-apps/plugin-dialog'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { getCurrentWindow } from '@tauri-apps/api/window'
import {
  api,
  errorText,
  type DesignModel,
  type EditResult,
  type ExplorerFormula,
  type Geometry,
  type ObjectPosition,
  type OpenedReport,
  type ParameterForm,
  type PreviewInfo,
  type RulerUnit,
  type SaveSummary,
} from './api'
import { aligned, dragOffset, gridStep, offsetPositions, placed, type AlignEdge } from './geometry'
import DesignView from './components/DesignView.vue'
import FieldExplorer from './components/FieldExplorer.vue'
import FormulaEditor from './components/FormulaEditor.vue'
import ParameterDialog from './components/ParameterDialog.vue'
import PreviewView from './components/PreviewView.vue'
import PropertiesPanel from './components/PropertiesPanel.vue'
import SaveSummaryDialog from './components/SaveSummaryDialog.vue'

type Tab = 'design' | 'preview'

const ZOOM_STEPS = [0.25, 0.33, 0.5, 0.67, 0.75, 1, 1.25, 1.5, 2, 3, 4]
const DESIGN_EXTRA_WIDTH_PX = 200 + 18
const PREVIEW_EXTRA_WIDTH_PX = 40
const NUDGE_TWIPS = 15
const ALIGN_EDGES: { edge: AlignEdge; label: string }[] = [
  { edge: 'lefts', label: 'Lefts' },
  { edge: 'centres', label: 'Centres' },
  { edge: 'rights', label: 'Rights' },
  { edge: 'tops', label: 'Tops' },
  { edge: 'middles', label: 'Middles' },
  { edge: 'bottoms', label: 'Bottoms' },
]
const ARROWS: Record<string, [number, number]> = {
  arrowleft: [-1, 0],
  arrowright: [1, 0],
  arrowup: [0, -1],
  arrowdown: [0, 1],
}
const NO_HISTORY = { canUndo: false, canRedo: false, dirty: false }

const recentFiles = ref<string[]>([])
const rulerUnit = ref<RulerUnit>('cm')
const report = ref<OpenedReport | null>(null)
const part = ref(0)
const tab = ref<Tab>('design')
const designModel = ref<DesignModel | null>(null)
const previewInfo = ref<PreviewInfo | null>(null)
const parameterForm = ref<ParameterForm | null>(null)
const parameterError = ref<string | null>(null)
const zoom = ref<Record<Tab, number>>({ design: 1, preview: 1 })
const previewPageWidth = ref(11906)
const errorMessage = ref<string | null>(null)
const busy = ref(false)
const viewArea = ref<HTMLElement | null>(null)
const snap = ref(true)
const selection = ref<string[]>([])
const history = ref({ ...NO_HISTORY })
const openFormula = ref<ExplorerFormula | null>(null)
const saveSummary = ref<SaveSummary | null>(null)
const properties = ref<InstanceType<typeof PropertiesPanel> | null>(null)

const currentZoom = computed(() => zoom.value[tab.value])
const xmlFileName = computed(() => report.value?.xmlPath?.split(/[\\/]/).pop() ?? null)
const selectedItems = computed(() => (designModel.value ? placed(designModel.value, selection.value) : []))
const movableItems = computed(() => selectedItems.value.filter((item) => item.object.movable))
const referenceItem = computed(() => selectedItems.value.find((item) => item.object.name === selection.value.at(-1)))
const singleObject = computed(() => (selectedItems.value.length === 1 ? selectedItems.value[0].object : null))

onMounted(async () => {
  const settings = await api.loadSettings()
  recentFiles.value = settings.recentFiles
  rulerUnit.value = settings.rulerUnit
  snap.value = settings.snap
  errorMessage.value = settings.warning
  window.addEventListener('keydown', onKey)
  await getCurrentWindow().onCloseRequested(async (event) => {
    if (!(await confirmDiscard())) event.preventDefault()
  })
  await getCurrentWebview().onDragDropEvent((event) => {
    if (event.payload.type !== 'drop') return
    const reportPath = event.payload.paths.find((path) => path.toLowerCase().endsWith('.rpt'))
    if (reportPath) openPath(reportPath)
    else errorMessage.value = 'Only .rpt files can be opened.'
  })
})

onBeforeUnmount(() => window.removeEventListener('keydown', onKey))

/** Runs a task, showing its error; returns whether it succeeded. */
async function run(task: () => Promise<void>): Promise<boolean> {
  busy.value = true
  try {
    await task()
    return true
  } catch (error) {
    errorMessage.value = errorText(error)
    return false
  } finally {
    busy.value = false
  }
}

async function confirmDiscard(): Promise<boolean> {
  if (!history.value.dirty) return true
  return ask('Discard the unsaved changes?', {
    title: report.value?.fileName,
    kind: 'warning',
    okLabel: 'Discard',
    cancelLabel: 'Cancel',
  })
}

async function updateTitle() {
  if (report.value) await getCurrentWindow().setTitle(`${history.value.dirty ? '• ' : ''}${report.value.fileName} — RPT Viewer`)
}

async function openPath(path: string) {
  if (!(await confirmDiscard())) return
  await run(async () => {
    try {
      const opened = await api.openReport(path)
      report.value = opened
      recentFiles.value = opened.recentFiles
      part.value = 0
      tab.value = 'design'
      previewInfo.value = null
      errorMessage.value = null
      selection.value = []
      openFormula.value = null
      history.value = { ...NO_HISTORY }
      designModel.value = await api.designModel(0)
      await updateTitle()
    } catch (error) {
      recentFiles.value = (await api.loadSettings()).recentFiles
      throw error
    }
  })
}

async function chooseReport() {
  const path = await open({ multiple: false, filters: [{ name: 'Crystal Reports', extensions: ['rpt'] }] })
  if (typeof path === 'string') openPath(path)
}

function openRecent(event: Event) {
  const select = event.target as HTMLSelectElement
  if (select.value) openPath(select.value)
  select.value = ''
}

async function switchPart() {
  selection.value = []
  openFormula.value = null
  await run(async () => {
    designModel.value = await api.designModel(part.value)
    previewInfo.value = null
    if (tab.value === 'preview') await startPreview()
  })
}

async function showTab(next: Tab) {
  tab.value = next
  if (next === 'preview' && !previewInfo.value) await run(startPreview)
}

async function startPreview() {
  const form = await api.parameterForm(part.value)
  if (form.prompts.length) {
    parameterError.value = null
    parameterForm.value = form
  } else {
    previewInfo.value = await api.renderPreview(part.value, {})
  }
}

async function submitParameters(values: Record<string, string[]>) {
  busy.value = true
  try {
    previewInfo.value = await api.renderPreview(part.value, values)
    parameterForm.value = null
  } catch (error) {
    parameterError.value = errorText(error)
  } finally {
    busy.value = false
  }
}

async function chooseXml() {
  const path = await open({ multiple: false, filters: [{ name: 'DataSet XML', extensions: ['xml'] }] })
  if (typeof path !== 'string' || !report.value) return
  await run(async () => {
    await api.setXmlPath(path)
    report.value!.xmlPath = path
    await startPreview()
  })
}

async function clearXml() {
  if (!report.value) return
  await run(async () => {
    await api.setXmlPath(null)
    report.value!.xmlPath = null
    await startPreview()
  })
}

async function exportPdf() {
  const stem = report.value?.fileName.replace(/\.rpt$/i, '') ?? 'report'
  const path = await save({ defaultPath: `${stem}.pdf`, filters: [{ name: 'PDF', extensions: ['pdf'] }] })
  if (path) await run(() => api.exportPdf(path))
}

/** Sends one change to the session; a refused change redraws from the session's model. */
async function edit(command: () => Promise<EditResult>): Promise<boolean> {
  return run(async () => {
    let result: EditResult
    try {
      result = await command()
    } catch (error) {
      designModel.value = await api.designModel(part.value)
      throw error
    }
    designModel.value = result.model
    history.value = { canUndo: result.canUndo, canRedo: result.canRedo, dirty: result.dirty }
    previewInfo.value = null
    errorMessage.value = null
    const names = new Set(result.model.sections.flatMap((section) => section.objects.map((object) => object.name)))
    selection.value = selection.value.filter((name) => names.has(name))
    await updateTitle()
  })
}

function moveObjects(positions: ObjectPosition[]) {
  if (positions.length) edit(() => api.moveObjects(part.value, positions))
}

function resizeObject(name: string, geometry: Geometry) {
  edit(() => api.resizeObject(part.value, name, geometry))
}

function applyGeometry(name: string, geometry: Geometry) {
  const object = singleObject.value
  if (object && object.width === geometry.width && object.height === geometry.height) {
    moveObjects([{ name, left: geometry.left, top: geometry.top }])
  } else {
    resizeObject(name, geometry)
  }
}

function setTextRun(name: string, run: number, text: string) {
  edit(() => api.setTextRun(part.value, name, run, text))
}

async function applyFormula(text: string) {
  const formula = openFormula.value
  if (formula && (await edit(() => api.setFormula(part.value, formula.name, text)))) openFormula.value = null
}

function undo() {
  if (history.value.canUndo) edit(() => api.undo(part.value))
}

function redo() {
  if (history.value.canRedo) edit(() => api.redo(part.value))
}

function align(event: Event) {
  const select = event.target as HTMLSelectElement
  const edge = select.value as AlignEdge
  select.value = ''
  if (designModel.value && edge && referenceItem.value) {
    moveObjects(aligned(selectedItems.value, referenceItem.value.object, edge, designModel.value.pageWidth))
  }
}

function nudge(xSteps: number, ySteps: number) {
  const items = movableItems.value
  if (!designModel.value || !items.length) return
  const anchor = referenceItem.value?.object.movable ? referenceItem.value.object : items[0].object
  const step = snap.value ? gridStep(rulerUnit.value) : NUDGE_TWIPS
  const snapUnit = snap.value ? rulerUnit.value : null
  const [dx, dy] = dragOffset(items, anchor, designModel.value.pageWidth, xSteps * step, ySteps * step, snapUnit)
  if (dx || dy) moveObjects(offsetPositions(items, dx, dy))
}

async function editText(name: string) {
  selection.value = [name]
  await nextTick()
  await properties.value?.focusFirstRun()
}

async function saveAs() {
  const current = report.value
  if (!current) return
  const folder = current.path.slice(0, current.path.length - current.fileName.length)
  const stem = current.fileName.replace(/\.rpt$/i, '')
  const path = await save({
    defaultPath: `${folder}${stem}-edited.rpt`,
    filters: [{ name: 'Crystal Reports', extensions: ['rpt'] }],
  })
  if (!path) return
  if (path === current.path) {
    errorMessage.value = 'Save As cannot replace the open report. Choose another name.'
    return
  }
  await run(async () => {
    const summary = await api.saveAs(path)
    const fileName = path.split(/[\\/]/).pop() ?? path
    recentFiles.value = [path, ...recentFiles.value.filter((file) => file !== path)].slice(0, 10)
    report.value = { ...current, path, fileName, recentFiles: recentFiles.value }
    history.value = { ...NO_HISTORY }
    designModel.value = await api.designModel(part.value)
    saveSummary.value = summary
    await updateTitle()
  })
}

function onKey(event: KeyboardEvent) {
  const target = event.target as HTMLElement | null
  if (!report.value || target?.closest('input, textarea, select') || document.querySelector('dialog[open]')) return
  const key = event.key.toLowerCase()
  const command = event.metaKey || event.ctrlKey
  if (command && event.shiftKey && key === 's') {
    event.preventDefault()
    saveAs()
  }
  if (tab.value !== 'design') return
  if (command && key === 'z') {
    event.preventDefault()
    if (event.shiftKey) redo()
    else undo()
  } else if (command && key === 'y') {
    event.preventDefault()
    redo()
  } else if (key === 'escape') {
    if (openFormula.value) openFormula.value = null
    else selection.value = []
  } else if (ARROWS[key] && !command && selection.value.length) {
    event.preventDefault()
    nudge(...ARROWS[key])
  }
}

async function changeSnap() {
  await run(() => api.setSnap(snap.value))
}

async function changeUnit() {
  await run(() => api.setRulerUnit(rulerUnit.value))
}

function setZoom(value: number) {
  zoom.value[tab.value] = Math.min(4, Math.max(0.25, value))
}

function zoomIn() {
  setZoom(ZOOM_STEPS.find((step) => step > currentZoom.value + 0.001) ?? 4)
}

function zoomOut() {
  setZoom([...ZOOM_STEPS].reverse().find((step) => step < currentZoom.value - 0.001) ?? 0.25)
}

function fitWidth() {
  const available = viewArea.value?.clientWidth ?? 0
  const contentTwips = tab.value === 'design' ? (designModel.value?.pageWidth ?? 0) : previewPageWidth.value
  const extra = tab.value === 'design' ? DESIGN_EXTRA_WIDTH_PX : PREVIEW_EXTRA_WIDTH_PX
  if (contentTwips > 0) setZoom((available - extra) / (contentTwips / 15))
}

function wheelZoom(event: WheelEvent) {
  if (!event.ctrlKey && !event.metaKey) return
  event.preventDefault()
  if (event.deltaY < 0) zoomIn()
  else zoomOut()
}
</script>

<template>
  <div class="app" :class="{ busy }">
    <header class="toolbar">
      <button @click="chooseReport">Open…</button>
      <select aria-label="Recent files" :disabled="!recentFiles.length" @change="openRecent">
        <option value="">Recent files</option>
        <option v-for="file in recentFiles" :key="file" :value="file">{{ file }}</option>
      </select>
      <template v-if="report">
        <span class="separator"></span>
        <select v-model.number="part" aria-label="Report" @change="switchPart">
          <option v-for="(label, index) in report.parts" :key="index" :value="index">{{ label }}</option>
        </select>
        <div class="tabs" role="tablist">
          <button role="tab" :aria-selected="tab === 'design'" @click="showTab('design')">Design</button>
          <button role="tab" :aria-selected="tab === 'preview'" @click="showTab('preview')">Preview</button>
        </div>
        <span class="separator"></span>
        <button aria-label="Zoom out" @click="zoomOut">−</button>
        <span class="zoom">{{ Math.round(currentZoom * 100) }}%</span>
        <button aria-label="Zoom in" @click="zoomIn">+</button>
        <button @click="setZoom(1)">100%</button>
        <button @click="fitWidth">Fit width</button>
        <template v-if="tab === 'design'">
          <span class="separator"></span>
          <select v-model="rulerUnit" aria-label="Ruler unit" @change="changeUnit">
            <option value="cm">cm</option>
            <option value="in">in</option>
          </select>
          <label class="toggle"><input v-model="snap" type="checkbox" @change="changeSnap" />Snap</label>
          <select aria-label="Align" :disabled="movableItems.length < 2" @change="align">
            <option value="">Align</option>
            <option v-for="choice in ALIGN_EDGES" :key="choice.edge" :value="choice.edge">{{ choice.label }}</option>
          </select>
          <span class="separator"></span>
          <button :disabled="!history.canUndo" @click="undo">Undo</button>
          <button :disabled="!history.canRedo" @click="redo">Redo</button>
        </template>
        <template v-else>
          <span class="separator"></span>
          <button @click="chooseXml">{{ xmlFileName ?? 'Choose XML…' }}</button>
          <button v-if="xmlFileName" aria-label="Clear XML file" @click="clearXml">×</button>
          <button @click="run(startPreview)">Parameters…</button>
          <button :disabled="!previewInfo" @click="exportPdf">Export PDF…</button>
        </template>
        <span class="separator"></span>
        <button @click="saveAs">Save As…</button>
      </template>
    </header>

    <div v-if="errorMessage" class="bar error" role="alert">
      <span>{{ errorMessage }}</span>
      <button aria-label="Dismiss" @click="errorMessage = null">×</button>
    </div>
    <div v-if="tab === 'design' && designModel?.readOnlyReason" class="bar warning" role="status">
      {{ designModel.readOnlyReason }}
    </div>
    <div v-if="report?.missingFonts.length" class="bar warning" role="status">
      <div v-for="missing in report.missingFonts" :key="missing.font">
        Font “{{ missing.font }}” is not installed:
        {{ missing.uses.map((use) => `${use.part} › ${use.object}`).join(', ') }}
      </div>
    </div>

    <main class="main">
      <template v-if="report && tab === 'design' && designModel">
        <FieldExplorer
          :explorer="designModel.explorer"
          :open-formula="openFormula?.name ?? null"
          @open-formula="openFormula = $event"
        />
        <div ref="viewArea" class="view" @wheel="wheelZoom">
          <DesignView
            v-model:selection="selection"
            :model="designModel"
            :zoom="zoom.design"
            :unit="rulerUnit"
            :snap="snap"
            @move="moveObjects"
            @resize="resizeObject"
            @edit-text="editText"
          />
        </div>
        <FormulaEditor
          v-if="openFormula"
          :key="`${part}-${openFormula.name}`"
          :formula="openFormula"
          :part="part"
          :read-only="!designModel.editable"
          @apply="applyFormula"
          @cancel="openFormula = null"
        />
        <PropertiesPanel
          v-else
          ref="properties"
          :object="singleObject"
          :selected-count="selection.length"
          :unit="rulerUnit"
          @geometry="applyGeometry"
          @text="setTextRun"
          @refuse="errorMessage = $event"
        />
      </template>
      <div v-else-if="report && tab === 'preview'" ref="viewArea" class="view no-scroll" @wheel="wheelZoom">
        <PreviewView
          v-if="previewInfo"
          :info="previewInfo"
          :zoom="zoom.preview"
          @error="errorMessage = $event"
          @page-width="previewPageWidth = $event"
        />
      </div>
      <div v-else class="empty">Open a .rpt file or drop one here.</div>
    </main>

    <ParameterDialog
      v-if="parameterForm"
      :form="parameterForm"
      :error="parameterError"
      @submit="submitParameters"
      @cancel="parameterForm = null"
    />
    <SaveSummaryDialog v-if="saveSummary" :summary="saveSummary" :unit="rulerUnit" @close="saveSummary = null" />
  </div>
</template>

<style scoped>
.app {
  display: flex;
  flex-direction: column;
  height: 100vh;
}
.app.busy {
  cursor: progress;
}
.toolbar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  padding: 6px 8px;
  border-bottom: 1px solid var(--line);
  background: var(--panel);
}
.separator {
  width: 1px;
  height: 20px;
  background: var(--line);
  margin: 0 4px;
}
.tabs {
  display: flex;
}
.tabs button {
  border-radius: 0;
}
.tabs button:first-child {
  border-radius: 4px 0 0 4px;
}
.tabs button:last-child {
  border-radius: 0 4px 4px 0;
  border-left: none;
}
.tabs button[aria-selected='true'] {
  background: var(--selected);
}
.toggle {
  display: flex;
  align-items: center;
  gap: 4px;
}
.zoom {
  min-width: 40px;
  text-align: center;
  font-variant-numeric: tabular-nums;
}
.bar {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 4px 8px;
  font-size: 13px;
  border-bottom: 1px solid var(--line);
}
.bar.error {
  flex-direction: row;
  justify-content: space-between;
  align-items: center;
  color: var(--error);
  background: #fdf0f0;
}
.bar.warning {
  background: #fff8e1;
}
.main {
  flex: 1;
  display: flex;
  min-height: 0;
}
.view {
  flex: 1;
  overflow: auto;
  background: var(--canvas);
}
.view.no-scroll {
  overflow: hidden;
}
.empty {
  flex: 1;
  display: grid;
  place-items: center;
  color: var(--muted);
}
</style>
