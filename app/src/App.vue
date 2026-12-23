<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { message, open, save } from '@tauri-apps/plugin-dialog'
import { getVersion } from '@tauri-apps/api/app'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { getCurrentWindow } from '@tauri-apps/api/window'
import {
  api,
  errorText,
  type DesignModel,
  type DesignObject,
  type DesignSection,
  type EditResult,
  type ExplorerFormula,
  type Geometry,
  type Language,
  type MenuState,
  type ObjectPosition,
  type OpenedReport,
  type ParameterForm,
  type PreviewInfo,
  type RulerUnit,
  type SaveSummary,
} from './api'
import { aligned, dragOffset, gridStep, offsetPositions, placed, type AlignEdge } from './geometry'
import { neighbourPlace, shiftOffset, wholeSection } from './sections'
import { locale, t } from './i18n'
import type { MessageKey } from './messages'
import { formulaOfSource, groupNotes } from './notes'
import DesignView from './components/DesignView.vue'
import FieldExplorer from './components/FieldExplorer.vue'
import FormulaEditor from './components/FormulaEditor.vue'
import Icon from './components/Icon.vue'
import ParameterDialog from './components/ParameterDialog.vue'
import PreviewView from './components/PreviewView.vue'
import PropertiesPanel from './components/PropertiesPanel.vue'
import SaveSummaryDialog from './components/SaveSummaryDialog.vue'

type Tab = 'design' | 'preview'
type ContextMenu = { x: number; y: number; object: DesignObject | null; section: DesignSection | null }

const ZOOM_STEPS = [0.25, 0.33, 0.5, 0.67, 0.75, 1, 1.25, 1.5, 2, 3, 4]
const RULER_PX = 20
const DESIGN_EXTRA_WIDTH_PX = 200 + RULER_PX
const PREVIEW_EXTRA_WIDTH_PX = 40
const NUDGE_TWIPS = 15
/** The menu and the webview can both see one shortcut; the second copy is dropped. */
const DUPLICATE_COMMAND_MS = 100
const MOD = navigator.userAgent.includes('Mac') ? '⌘' : 'Ctrl+'
const ALIGN_EDGES: { edge: AlignEdge; label: MessageKey }[] = [
  { edge: 'lefts', label: 'alignLefts' },
  { edge: 'centres', label: 'alignCentres' },
  { edge: 'rights', label: 'alignRights' },
  { edge: 'tops', label: 'alignTops' },
  { edge: 'middles', label: 'alignMiddles' },
  { edge: 'bottoms', label: 'alignBottoms' },
]
const ARROWS: Record<string, [number, number]> = {
  arrowleft: [-1, 0],
  arrowright: [1, 0],
  arrowup: [0, -1],
  arrowdown: [0, 1],
}
const SHORTCUTS: Record<string, string> = {
  o: 'open',
  e: 'export-pdf',
  z: 'undo',
  y: 'redo',
  a: 'select-all',
  '1': 'show-design',
  '2': 'show-preview',
  '=': 'zoom-in',
  '-': 'zoom-out',
  '0': 'zoom-actual',
}
const SHIFT_SHORTCUTS: Record<string, string> = { s: 'save-as', z: 'redo', '+': 'zoom-in' }
const NO_HISTORY = { canUndo: false, canRedo: false, dirty: false }

const recentFiles = ref<string[]>([])
const missingRecentFiles = ref<string[]>([])
const showAllRecent = ref(false)
/** What a file dragged over the window would do: open a report, or be refused. */
const dragOver = ref<'report' | 'other' | null>(null)
const RECENT_SHOWN = 5
const shownRecentFiles = computed(() => (showAllRecent.value ? recentFiles.value : recentFiles.value.slice(0, RECENT_SHOWN)))
const rulerUnit = ref<RulerUnit>('cm')
const report = ref<OpenedReport | null>(null)
const part = ref(0)
const tab = ref<Tab>('design')
const designModel = ref<DesignModel | null>(null)
const previewInfo = ref<PreviewInfo | null>(null)
const parameterForm = ref<ParameterForm | null>(null)
const parameterError = ref<string | null>(null)
const hasPrompts = ref(false)
const zoom = ref<Record<Tab, number>>({ design: 1, preview: 1 })
const previewPageWidth = ref(11906)
const errorMessage = ref<string | null>(null)
const statusMessage = ref<string | null>(null)
const busyLabel = ref<MessageKey | null>(null)
const viewArea = ref<HTMLElement | null>(null)
const snap = ref(true)
const selection = ref<string[]>([])
/** The selected section's stored name; selecting a section clears the object selection and back. */
const selectedSection = ref<string | null>(null)
const history = ref({ ...NO_HISTORY })
const openFormula = ref<ExplorerFormula | null>(null)
const saveSummary = ref<SaveSummary | null>(null)
const properties = ref<InstanceType<typeof PropertiesPanel> | null>(null)
const formulaEditor = ref<InstanceType<typeof FormulaEditor> | null>(null)
const showExplorer = ref(true)
const showProperties = ref(true)
const notesOpen = ref(false)
const fontsDismissed = ref(false)
const appVersion = ref('')
const contextMenu = ref<ContextMenu | null>(null)
const contextMenuElement = ref<HTMLElement | null>(null)
let lastCommand = { id: '', at: 0 }
const stopListening: (() => void)[] = []

const busy = computed(() => busyLabel.value !== null)
const currentZoom = computed(() => zoom.value[tab.value])
const zoomPercent = computed(() => Math.round(currentZoom.value * 100))
const xmlFileName = computed(() => report.value?.xmlPath?.split(/[\\/]/).pop() ?? null)
const selectedItems = computed(() => (designModel.value ? placed(designModel.value, selection.value) : []))
const movableItems = computed(() => selectedItems.value.filter((item) => item.object.movable))
const referenceItem = computed(() => selectedItems.value.find((item) => item.object.name === selection.value.at(-1)))
const currentSection = computed(() => designModel.value?.sections.find((section) => section.name === selectedSection.value) ?? null)
const selectionSection = computed(() => (designModel.value ? wholeSection(designModel.value, selection.value) : null))
const canMoveSection = (direction: -1 | 1) =>
  Boolean(designModel.value?.editable && selectedSection.value && neighbourPlace(designModel.value, selectedSection.value, direction))
const singleObject = computed(() => (selectedItems.value.length === 1 ? selectedItems.value[0].object : null))
const partNames = computed(() => report.value?.parts.map((name, index) => (index === 0 ? t('mainReport') : name)) ?? [])
const noteGroups = computed(() => groupNotes(previewInfo.value?.notes ?? []))
const formulaNames = computed(() => designModel.value?.explorer.formulas.map((formula) => formula.name) ?? [])
const menuState = computed<MenuState>(() => ({
  language: locale.value,
  recentFiles: recentFiles.value,
  rulerUnit: rulerUnit.value,
  snap: snap.value,
  showExplorer: showExplorer.value,
  showProperties: showProperties.value,
  reportOpen: report.value !== null,
  sectionMoveUp: canMoveSection(-1),
  sectionMoveDown: canMoveSection(1),
}))

watch(menuState, (state) => api.setMenu(state).catch((error) => (errorMessage.value = errorText(error))))
watch(selection, (names) => {
  if (names.length) selectedSection.value = null
})
watch(locale, (language) => (document.documentElement.lang = language), { immediate: true })

onMounted(async () => {
  const settings = await api.loadSettings()
  locale.value = settings.language
  recentFiles.value = settings.recentFiles
  missingRecentFiles.value = settings.missingRecentFiles
  rulerUnit.value = settings.rulerUnit
  snap.value = settings.snap
  errorMessage.value = settings.warning
  appVersion.value = await getVersion()
  window.addEventListener('keydown', onKey)
  window.addEventListener('pointerdown', closeContextMenu)
  stopListening.push(await listen<string>('menu', (event) => perform(event.payload)))
  stopListening.push(
    await getCurrentWindow().onCloseRequested(async (event) => {
      if (!(await confirmDiscard())) event.preventDefault()
    }),
  )
  stopListening.push(
    await getCurrentWebview().onDragDropEvent((event) => {
      const { payload } = event
      const reportPath = (paths: string[]) => paths.find((path) => path.toLowerCase().endsWith('.rpt'))
      if (payload.type === 'enter') dragOver.value = reportPath(payload.paths) ? 'report' : 'other'
      if (payload.type === 'leave') dragOver.value = null
      if (payload.type !== 'drop') return
      dragOver.value = null
      const path = reportPath(payload.paths)
      if (path) openPath(path)
      else errorMessage.value = t('onlyRptFiles')
    }),
  )
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKey)
  window.removeEventListener('pointerdown', closeContextMenu)
  stopListening.forEach((stop) => stop())
})

/** Runs a task with its label in the status bar, showing its error; returns whether it succeeded. */
async function run(task: () => Promise<void>, label: MessageKey = 'working'): Promise<boolean> {
  busyLabel.value = label
  statusMessage.value = null
  try {
    await task()
    return true
  } catch (error) {
    errorMessage.value = errorText(error)
    return false
  } finally {
    busyLabel.value = null
  }
}

/** One entry point for the menu, keyboard shortcuts and buttons. */
function perform(id: string) {
  const now = performance.now()
  if (id === lastCommand.id && now - lastCommand.at < DUPLICATE_COMMAND_MS) return
  lastCommand = { id, at: now }
  if (id.startsWith('recent:')) {
    const path = recentFiles.value[Number(id.slice('recent:'.length))]
    if (path) openPath(path)
    return
  }
  COMMANDS[id]?.()
}

const COMMANDS: Record<string, () => unknown> = {
  open: chooseReport,
  'save-as': saveAs,
  'export-pdf': exportPdf,
  quit,
  undo: () => (focusedField() ? document.execCommand('undo') : undo()),
  redo: () => (focusedField() ? document.execCommand('redo') : redo()),
  'select-all': selectAll,
  'deselect-all': () => (selection.value = []),
  'show-design': () => showTab('design'),
  'show-preview': () => showTab('preview'),
  'zoom-in': zoomIn,
  'zoom-out': zoomOut,
  'zoom-actual': () => setZoom(1),
  'zoom-fit': fitWidth,
  'unit-cm': () => changeUnit('cm'),
  'unit-in': () => changeUnit('in'),
  snap: () => changeSnap(!snap.value),
  'toggle-explorer': () => (showExplorer.value = !showExplorer.value),
  'toggle-properties': () => (showProperties.value = !showProperties.value),
  'language-en': () => changeLanguage('en'),
  'language-vi': () => changeLanguage('vi'),
  'edit-text': () => singleObject.value && activate(singleObject.value),
  'section-move-up': () => moveSectionBy(-1),
  'section-move-down': () => moveSectionBy(1),
  ...Object.fromEntries(ALIGN_EDGES.map(({ edge }) => [`align-${edge}`, () => alignSelection(edge)])),
}

function focusedField(): HTMLInputElement | HTMLTextAreaElement | null {
  const active = document.activeElement
  return active instanceof HTMLInputElement || active instanceof HTMLTextAreaElement ? active : null
}

function selectAll() {
  const field = focusedField()
  if (field) field.select()
  else if (tab.value === 'design' && designModel.value) {
    selection.value = designModel.value.sections.flatMap((section) => section.objects.map((object) => object.name))
  }
}

async function quit() {
  if (await confirmDiscard()) await getCurrentWindow().destroy()
}

/** Asks what to do with unsaved edits; true means it is safe to continue. */
async function confirmDiscard(): Promise<boolean> {
  if (!history.value.dirty || !report.value) return true
  const choice = await message(t('discardQuestion', { name: report.value.fileName }), {
    title: 'RPT Designer',
    kind: 'warning',
    buttons: { yes: t('saveAs'), no: t('discard'), cancel: t('cancel') },
  })
  if (choice === t('saveAs') || choice === 'Yes') return saveAs()
  return choice === t('discard') || choice === 'No'
}

async function updateTitle() {
  const title = report.value ? `${history.value.dirty ? '• ' : ''}${report.value.fileName} — RPT Designer` : 'RPT Designer'
  await getCurrentWindow().setTitle(title)
}

async function openPath(path: string) {
  if (!(await confirmDiscard()) || !(await closeFormula())) return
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
      selectedSection.value = null
      history.value = { ...NO_HISTORY }
      fontsDismissed.value = false
      notesOpen.value = false
      designModel.value = await api.designModel(0)
      await updateTitle()
    } catch (error) {
      const settings = await api.loadSettings()
      recentFiles.value = settings.recentFiles
      missingRecentFiles.value = settings.missingRecentFiles
      throw error
    }
  }, 'opening')
}

async function chooseReport() {
  const path = await open({ multiple: false, filters: [{ name: 'Crystal Reports', extensions: ['rpt'] }] })
  if (typeof path === 'string') openPath(path)
}

async function switchPart(index: number) {
  if (index === part.value || !(await closeFormula())) return
  part.value = index
  selection.value = []
  selectedSection.value = null
  await run(async () => {
    designModel.value = await api.designModel(index)
    previewInfo.value = null
    if (tab.value === 'preview') await startPreview()
  }, tab.value === 'preview' ? 'rendering' : 'opening')
}

function partTabKey(event: KeyboardEvent) {
  const count = report.value?.parts.length ?? 0
  const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key]
  if (!step || !count) return
  event.preventDefault()
  const next = (part.value + step + count) % count
  switchPart(next)
  nextTick(() => document.getElementById(`part-tab-${next}`)?.focus())
}

async function showTab(next: Tab) {
  if (!report.value) return
  tab.value = next
  contextMenu.value = null
  if (next === 'preview' && !previewInfo.value) await run(startPreview, 'rendering')
}

async function startPreview() {
  const form = await api.parameterForm(part.value)
  hasPrompts.value = form.prompts.length > 0
  if (hasPrompts.value) {
    parameterError.value = null
    parameterForm.value = form
  } else {
    previewInfo.value = await api.renderPreview(part.value, {})
  }
}

async function submitParameters(values: Record<string, string[]>) {
  busyLabel.value = 'rendering'
  try {
    previewInfo.value = await api.renderPreview(part.value, values)
    parameterForm.value = null
  } catch (error) {
    parameterError.value = errorText(error)
  } finally {
    busyLabel.value = null
  }
}

async function chooseXml() {
  const path = await open({ multiple: false, filters: [{ name: 'DataSet XML', extensions: ['xml'] }] })
  if (typeof path !== 'string' || !report.value) return
  await run(async () => {
    await api.setXmlPath(path)
    report.value!.xmlPath = path
    await startPreview()
  }, 'rendering')
}

async function clearXml() {
  if (!report.value) return
  await run(async () => {
    await api.setXmlPath(null)
    report.value!.xmlPath = null
    await startPreview()
  }, 'rendering')
}

async function exportPdf() {
  if (!report.value) return
  if (!previewInfo.value) await showTab('preview')
  if (!previewInfo.value) return
  const stem = report.value.fileName.replace(/\.rpt$/i, '')
  const path = await save({ defaultPath: `${stem}.pdf`, filters: [{ name: 'PDF', extensions: ['pdf'] }] })
  if (!path) return
  const done = await run(() => api.exportPdf(path), 'exporting')
  if (done) statusMessage.value = t('exported', { name: path.split(/[\\/]/).pop() ?? path })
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
    if (!result.model.sections.some((section) => section.name === selectedSection.value)) selectedSection.value = null
    await updateTitle()
    if (tab.value === 'preview') await startPreview()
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

function selectSection(name: string) {
  selection.value = []
  selectedSection.value = name
}

function resizeSection(name: string, height: number) {
  edit(() => api.resizeSection(part.value, name, height))
}

function moveSection(name: string, target: string, after: boolean) {
  edit(() => api.moveSection(part.value, name, target, after))
}

function moveSectionBy(direction: -1 | 1) {
  const name = selectedSection.value
  const place = designModel.value && name && canMoveSection(direction) ? neighbourPlace(designModel.value, name, direction) : null
  if (name && place) moveSection(name, place.target, place.after)
}

function shiftSection(name: string, dy: number) {
  edit(() => api.shiftSection(part.value, name, dy))
}

function setTextRun(name: string, run: number, text: string) {
  edit(() => api.setTextRun(part.value, name, run, text))
}

function addLine(name: string, after: number, text: string) {
  edit(() => api.addLine(part.value, name, after, text))
}

function deleteLine(name: string, line: number) {
  edit(() => api.deleteLine(part.value, name, line))
}

function setLineSpacing(name: string, multiple: number) {
  edit(() => api.setLineSpacing(part.value, name, multiple))
}

async function applyFormula(text: string) {
  const formula = openFormula.value
  if (formula && (await edit(() => api.setFormula(part.value, formula.name, text)))) openFormula.value = null
}

/** Closes the formula editor, asking first when it holds edits that were not applied. */
async function closeFormula(): Promise<boolean> {
  if (openFormula.value && formulaEditor.value && !(await formulaEditor.value.confirmLeave())) return false
  openFormula.value = null
  return true
}

async function showFormula(formula: ExplorerFormula) {
  if (formula.name !== openFormula.value?.name && (await closeFormula())) openFormula.value = formula
}

async function showFormulaByName(name: string) {
  await showTab('design')
  const formula = designModel.value?.explorer.formulas.find((candidate) => candidate.name === name)
  if (formula) await showFormula(formula)
}

function undo() {
  if (history.value.canUndo) edit(() => api.undo(part.value))
}

function redo() {
  if (history.value.canRedo) edit(() => api.redo(part.value))
}

function alignSelection(edge: AlignEdge) {
  if (designModel.value && referenceItem.value && movableItems.value.length > 1) {
    moveObjects(aligned(selectedItems.value, referenceItem.value.object, edge, designModel.value.pageWidth))
  }
}

function alignFromSelect(event: Event) {
  const select = event.target as HTMLSelectElement
  const edge = select.value as AlignEdge
  select.value = ''
  select.blur()
  if (edge) alignSelection(edge)
}

function nudge(xSteps: number, ySteps: number) {
  const whole = selectionSection.value
  if (ySteps && whole && designModel.value?.editable) {
    const anchor = referenceItem.value?.object ?? whole.objects[0]
    const step = snap.value ? gridStep(rulerUnit.value) : NUDGE_TWIPS
    const dy = shiftOffset(whole, anchor, ySteps * step, snap.value ? rulerUnit.value : null)
    if (dy) shiftSection(whole.name, dy)
    return
  }
  const items = movableItems.value
  if (!designModel.value || !items.length) return
  const anchor = referenceItem.value?.object.movable ? referenceItem.value.object : items[0].object
  const step = snap.value ? gridStep(rulerUnit.value) : NUDGE_TWIPS
  const snapUnit = snap.value ? rulerUnit.value : null
  const [dx, dy] = dragOffset(items, anchor, designModel.value.pageWidth, xSteps * step, ySteps * step, snapUnit)
  if (dx || dy) moveObjects(offsetPositions(items, dx, dy))
}

async function editText(name: string) {
  showProperties.value = true
  selection.value = [name]
  await nextTick()
  await properties.value?.focusFirstRun()
}

function formulaOfObject(object: DesignObject): string | null {
  const match = object.kind === 'Field' ? /^\{@(.+)\}$/.exec(object.label) : null
  return match ? formulaOfSource(match[1], formulaNames.value) : null
}

function subreportPart(object: DesignObject): number {
  return object.kind === 'Subreport' ? (report.value?.parts.indexOf(object.label) ?? -1) : -1
}

/** Double-click: open what the object is made of, as Crystal does. */
function activate(object: DesignObject) {
  const formula = formulaOfObject(object)
  const subreport = subreportPart(object)
  if (formula) showFormulaByName(formula)
  else if (subreport > 0) switchPart(subreport)
  else if (object.runs.length) editText(object.name)
}

async function openContextMenu(object: DesignObject | null, x: number, y: number, section: DesignSection | null = null) {
  contextMenu.value = { object, section, x, y }
  await nextTick()
  contextMenuElement.value?.querySelector<HTMLButtonElement>('button')?.focus()
}

function closeContextMenu(event?: Event) {
  if (event && contextMenuElement.value?.contains(event.target as Node)) return
  contextMenu.value = null
}

function contextMenuKey(event: KeyboardEvent) {
  const items = [...(contextMenuElement.value?.querySelectorAll<HTMLButtonElement>('button') ?? [])]
  const index = items.indexOf(document.activeElement as HTMLButtonElement)
  if (event.key === 'Escape') contextMenu.value = null
  else if (event.key === 'ArrowDown') items[(index + 1) % items.length]?.focus()
  else if (event.key === 'ArrowUp') items[(index - 1 + items.length) % items.length]?.focus()
  else return
  event.preventDefault()
  event.stopPropagation()
}

function fromContextMenu(action: (object: DesignObject) => unknown) {
  const object = contextMenu.value?.object
  contextMenu.value = null
  if (object) action(object)
}

function selectAllInSection() {
  const section = contextMenu.value?.section
  contextMenu.value = null
  if (section) selection.value = section.objects.map((object) => object.name)
}

/** A section's label at a place in its area, for the save summary; null outside the current part. */
function sectionLabelAt(partKey: string, name: string, place: number): string | null {
  const currentKey = part.value === 0 ? 'main' : report.value?.parts[part.value]
  const model = designModel.value
  const section = model?.sections.find((candidate) => candidate.name === name)
  if (partKey !== currentKey || !model || !section) return null
  return model.sections.filter((candidate) => candidate.area === section.area)[place]?.label ?? null
}

async function saveAs(): Promise<boolean> {
  const current = report.value
  if (!current) return false
  const folder = current.path.slice(0, current.path.length - current.fileName.length)
  const stem = current.fileName.replace(/\.rpt$/i, '')
  const path = await save({
    defaultPath: `${folder}${stem}-edited.rpt`,
    filters: [{ name: 'Crystal Reports', extensions: ['rpt'] }],
  })
  if (!path) return false
  if (path === current.path) {
    errorMessage.value = t('saveAsSameFile')
    return false
  }
  const fileName = path.split(/[\\/]/).pop() ?? path
  const done = await run(async () => {
    const summary = await api.saveAs(path)
    recentFiles.value = [path, ...recentFiles.value.filter((file) => file !== path)].slice(0, 10)
    report.value = { ...current, path, fileName, recentFiles: recentFiles.value }
    history.value = { ...NO_HISTORY }
    designModel.value = await api.designModel(part.value)
    saveSummary.value = summary
    await updateTitle()
  }, 'saving')
  if (done) statusMessage.value = t('saved', { name: fileName })
  return done
}

function onKey(event: KeyboardEvent) {
  const target = event.target as HTMLElement | null
  if (document.querySelector('dialog[open]') || target?.closest('input, textarea, select')) return
  const key = event.key.toLowerCase()
  const command = event.metaKey || event.ctrlKey
  const shortcut = command ? (event.shiftKey ? SHIFT_SHORTCUTS : SHORTCUTS)[key] : undefined
  if (shortcut) {
    event.preventDefault()
    perform(shortcut)
    return
  }
  if (!report.value || tab.value !== 'design') return
  if (key === 'escape') {
    if (openFormula.value) closeFormula()
    else {
      selection.value = []
      selectedSection.value = null
    }
  } else if (event.altKey && (key === 'arrowup' || key === 'arrowdown') && selectedSection.value) {
    event.preventDefault()
    perform(key === 'arrowup' ? 'section-move-up' : 'section-move-down')
  } else if (ARROWS[key] && !command && selection.value.length) {
    event.preventDefault()
    nudge(...ARROWS[key])
  }
}

async function changeSnap(value: boolean) {
  snap.value = value
  await run(() => api.setSnap(value))
}

async function changeUnit(unit: RulerUnit) {
  rulerUnit.value = unit
  await run(() => api.setRulerUnit(unit))
}

async function changeLanguage(language: Language) {
  locale.value = language
  await run(() => api.setLanguage(language))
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

function zoomFromSelect(event: Event) {
  const select = event.target as HTMLSelectElement
  if (select.value === 'fit') fitWidth()
  else setZoom(Number(select.value))
  select.value = String(currentZoom.value)
  select.blur()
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

/** A recent file's name without `.rpt`, and its last two folders, e.g. `…/Shared/Reports`. */
function fileAndFolder(path: string): { name: string; folder: string } {
  const parts = path.split(/[\\/]/).filter(Boolean)
  const name = (parts.at(-1) ?? path).replace(/\.rpt$/i, '')
  const folders = parts.slice(0, -1)
  const shown = folders.slice(-2).join('/')
  return { name, folder: folders.length > 2 ? `…/${shown}` : shown }
}

async function removeRecent(path: string) {
  await run(async () => {
    recentFiles.value = await api.removeRecentFile(path)
    missingRecentFiles.value = missingRecentFiles.value.filter((file) => file !== path)
  })
}
</script>

<template>
  <div class="app" :class="{ busy }">
    <header v-if="report" class="toolbar">
      <fieldset class="tools" :disabled="busy">
        <button class="btn" data-variant="outline" data-size="sm" :title="`${t('open')} (${MOD}O)`" @click="chooseReport">{{ t('open') }}</button>
        <template v-if="report">
          <button class="btn" data-variant="outline" data-size="sm" :title="`${t('saveAs')} (${MOD}⇧S)`" @click="saveAs">
            {{ t('saveAs') }}<span v-if="history.dirty" class="dirty-mark" :aria-label="t('unsavedChanges')"></span>
          </button>
          <span class="separator"></span>
          <div class="tabs modes">
            <div role="tablist" class="h-8" :aria-label="t('mode')">
            <button
              role="tab"
              :aria-selected="tab === 'design'"
              :title="`${t('design')} (${MOD}1)`"
              @click="showTab('design')"
            >
              {{ t('design') }}
            </button>
            <button
              role="tab"
              :aria-selected="tab === 'preview'"
              :title="`${t('preview')} (${MOD}2)`"
              @click="showTab('preview')"
            >
              {{ t('preview') }}
            </button>
            </div>
          </div>
          <span class="separator"></span>
          <template v-if="tab === 'design'">
            <label class="toggle">
              <input class="input" type="checkbox" :checked="snap" @change="changeSnap(($event.target as HTMLInputElement).checked)" />
              {{ t('snap') }}
            </label>
            <select class="select" data-size="sm" :aria-label="t('align')" :disabled="movableItems.length < 2" @change="alignFromSelect">
              <option value="">{{ t('align') }}</option>
              <option v-for="choice in ALIGN_EDGES" :key="choice.edge" :value="choice.edge">{{ t(choice.label) }}</option>
            </select>
            <button
              class="btn" data-variant="ghost" data-size="icon-sm"
              :aria-label="t('undo')"
              :title="`${t('undo')} (${MOD}Z)`"
              :disabled="!history.canUndo"
              @click="undo"
            >
              <Icon name="undo" />
            </button>
            <button
              class="btn" data-variant="ghost" data-size="icon-sm"
              :aria-label="t('redo')"
              :title="`${t('redo')} (${MOD}⇧Z)`"
              :disabled="!history.canRedo"
              @click="redo"
            >
              <Icon name="redo" />
            </button>
          </template>
          <template v-else>
            <button class="btn" data-variant="outline" data-size="sm" :title="report.xmlPath ?? undefined" @click="chooseXml">
              {{ xmlFileName ? t('dataFile', { name: xmlFileName }) : t('chooseDataFile') }}
            </button>
            <button v-if="xmlFileName" class="btn" data-variant="ghost" data-size="icon-sm" :aria-label="t('clearDataFile')" :title="t('clearDataFile')" @click="clearXml">
              <Icon name="close" />
            </button>
            <button v-if="hasPrompts" class="btn" data-variant="outline" data-size="sm" @click="run(startPreview, 'rendering')">{{ t('parameters') }}</button>
            <button class="btn" data-variant="outline" data-size="sm" :title="`${t('exportPdf')} (${MOD}E)`" :disabled="!previewInfo?.pageCount" @click="exportPdf">
              {{ t('exportPdf') }}
            </button>
          </template>
          <span class="spacer"></span>
          <div class="button-group" role="group" :aria-label="t('zoom')">
            <button class="btn" data-variant="outline" data-size="icon-sm" :aria-label="t('zoomOut')" :title="`${t('zoomOut')} (${MOD}−)`" @click="zoomOut">
              <Icon name="minus" />
            </button>
            <select class="select zoom-select" data-size="sm" :aria-label="t('zoom')" :value="String(currentZoom)" @change="zoomFromSelect">
              <option v-if="!ZOOM_STEPS.includes(currentZoom)" :value="String(currentZoom)">{{ zoomPercent }}%</option>
              <option v-for="step in ZOOM_STEPS" :key="step" :value="String(step)">{{ Math.round(step * 100) }}%</option>
              <option value="fit">{{ t('fitWidth') }}</option>
            </select>
            <button class="btn" data-variant="outline" data-size="icon-sm" :aria-label="t('zoomIn')" :title="`${t('zoomIn')} (${MOD}+)`" @click="zoomIn">
              <Icon name="plus" />
            </button>
          </div>
        </template>
      </fieldset>
    </header>

    <div v-if="report && partNames.length > 1" class="tabs parts">
      <div role="tablist" data-variant="line" aria-orientation="horizontal" :aria-label="t('reportParts')" @keydown="partTabKey">
      <button
        v-for="(name, index) in partNames"
        :id="`part-tab-${index}`"
        :key="index"
        role="tab"
        :aria-selected="part === index"
        :tabindex="part === index ? 0 : -1"
        :disabled="busy"
        @click="switchPart(index)"
      >
        {{ name }}
      </button>
      </div>
    </div>

    <div v-if="errorMessage" class="bar error selectable" role="alert">
      <span>{{ errorMessage }}</span>
      <button class="btn" data-variant="ghost" data-size="icon-sm" :aria-label="t('dismiss')" @click="errorMessage = null"><Icon name="close" /></button>
    </div>
    <div v-if="tab === 'design' && designModel?.readOnlyReason" class="bar warning selectable" role="status">
      {{ designModel.readOnlyReason }}
    </div>
    <div v-if="report?.missingFonts.length && !fontsDismissed" class="bar warning selectable" role="status">
      <details>
        <summary>{{ t('missingFonts', { count: report.missingFonts.length }) }}</summary>
        <div v-for="missing in report.missingFonts" :key="missing.font">
          {{
            t('missingFontLine', {
              font: missing.font,
              uses: missing.uses.map((use) => `${use.part} › ${use.object}`).join(', '),
            })
          }}
        </div>
      </details>
      <button class="btn" data-variant="ghost" data-size="icon-sm" :aria-label="t('dismiss')" @click="fontsDismissed = true"><Icon name="close" /></button>
    </div>

    <main class="main">
      <template v-if="report && tab === 'design' && designModel">
        <FieldExplorer
          v-if="showExplorer"
          :explorer="designModel.explorer"
          :open-formula="openFormula?.name ?? null"
          @open-formula="showFormula"
        />
        <div ref="viewArea" class="view" @wheel="wheelZoom">
          <DesignView
            v-model:selection="selection"
            :model="designModel"
            :zoom="zoom.design"
            :unit="rulerUnit"
            :snap="snap"
            :selected-section="selectedSection"
            @move="moveObjects"
            @resize="resizeObject"
            @activate="activate"
            @context-menu="openContextMenu"
            @select-section="selectSection"
            @section-context-menu="(section, x, y) => openContextMenu(null, x, y, section)"
            @resize-section="resizeSection"
            @move-section="moveSection"
            @shift-section="shiftSection"
          />
        </div>
        <FormulaEditor
          v-if="openFormula"
          ref="formulaEditor"
          :key="`${part}-${openFormula.name}`"
          :formula="openFormula"
          :part="part"
          :read-only="!designModel.editable"
          @apply="applyFormula"
          @cancel="closeFormula"
        />
        <PropertiesPanel
          v-else-if="showProperties"
          ref="properties"
          :model="designModel"
          :part-name="partNames[part]"
          :object="singleObject"
          :section="currentSection"
          :whole-section-label="selectionSection?.label ?? null"
          :selected-count="selection.length"
          :reference-name="movableItems.length > 1 ? (referenceItem?.object.name ?? null) : null"
          :unit="rulerUnit"
          @geometry="applyGeometry"
          @text="setTextRun"
          @add-line="addLine"
          @delete-line="deleteLine"
          @line-spacing="setLineSpacing"
          @align="alignSelection"
          @section-height="resizeSection"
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
      <div v-else class="start-screen">
        <div class="start">
          <h1>{{ t('openReport') }}</h1>
          <p>{{ t('emptyTitle') }}</p>
          <div class="start-action">
            <button class="btn" :disabled="busy" @click="chooseReport">{{ t('open') }}</button>
            <kbd class="kbd">{{ MOD }}O</kbd>
          </div>
          <template v-if="recentFiles.length">
            <h2>{{ t('recentFiles') }}</h2>
            <ul>
              <li v-for="file in shownRecentFiles" :key="file" :class="{ missing: missingRecentFiles.includes(file) }">
                <button
                  class="recent"
                  :title="file"
                  :aria-label="`${fileAndFolder(file).name}, ${file}`"
                  :disabled="busy || missingRecentFiles.includes(file)"
                  @click="openPath(file)">
                  <span class="name">{{ fileAndFolder(file).name }}</span>
                  <span class="folder">{{ missingRecentFiles.includes(file) ? t('notFound') : fileAndFolder(file).folder }}</span>
                </button>
                <button
                  v-if="missingRecentFiles.includes(file)"
                  class="btn"
                  data-variant="ghost"
                  data-size="icon-sm"
                  :disabled="busy"
                  :aria-label="t('removeRecentFile', { name: fileAndFolder(file).name })"
                  :title="t('removeRecentFile', { name: fileAndFolder(file).name })"
                  @click="removeRecent(file)">
                  <Icon name="close" />
                </button>
              </li>
            </ul>
            <button
              v-if="recentFiles.length > RECENT_SHOWN && !showAllRecent"
              class="btn more"
              data-variant="link"
              data-size="sm"
              @click="showAllRecent = true">
              {{ t('moreRecentFiles') }}
            </button>
          </template>
        </div>
      </div>
    </main>

    <section v-if="notesOpen && tab === 'preview' && noteGroups.length" class="notes selectable">
      <div v-for="group in noteGroups" :key="group.source ?? ''" class="note-group">
        <h3>
          <button
            v-if="formulaOfSource(group.source, formulaNames)"
            class="btn underline"
            data-variant="link"
            data-size="xs"
            :title="t('openFormula')"
            @click="showFormulaByName(formulaOfSource(group.source, formulaNames)!)"
          >
            {{ group.source }}
          </button>
          <span v-else>{{ group.source ?? t('noteSourceGeneral') }}</span>
          <span class="badge" data-variant="secondary">{{ group.total }}</span>
        </h3>
        <ul>
          <li v-for="note in group.messages" :key="note.text">
            {{ note.text }}<span v-if="note.count > 1" class="count"> ×{{ note.count }}</span>
          </li>
        </ul>
      </div>
    </section>

    <div v-if="dragOver" class="drop-overlay" :class="{ refused: dragOver === 'other' }" aria-hidden="true">
      <span>{{ dragOver === 'report' ? t('dropToOpen') : t('onlyRptFiles') }}</span>
    </div>

    <footer class="status">
      <span aria-live="polite">{{ busyLabel ? t(busyLabel) : (statusMessage ?? t('ready')) }}</span>
      <span v-if="report && tab === 'preview' && !report.xmlPath">{{ t('noDataFile') }}</span>
      <button
        v-if="tab === 'preview' && previewInfo?.notes.length"
        class="btn underline"
        data-variant="link"
        data-size="xs"
        :aria-expanded="notesOpen"
        @click="notesOpen = !notesOpen"
      >
        {{ t('notesCount', { count: previewInfo.notes.length }) }}
      </button>
      <span class="spacer"></span>
      <span v-if="history.dirty">{{ t('unsavedChanges') }}</span>
      <span v-if="appVersion" class="selectable">v{{ appVersion }}</span>
    </footer>

    <div
      v-if="contextMenu"
      ref="contextMenuElement"
      class="context-menu"
      :style="{ position: 'fixed', left: `${contextMenu.x}px`, top: `${contextMenu.y}px` }"
      @keydown="contextMenuKey"
    >
      <div v-if="contextMenu.section" role="menu">
        <button role="menuitem" :disabled="!contextMenu.section.objects.length" @click="selectAllInSection">{{ t('selectAllInSection') }}</button>
      </div>
      <div v-else-if="contextMenu.object" role="menu">
      <button
        v-if="contextMenu.object.runs.some((run) => run.editable)"
        role="menuitem"
        @click="fromContextMenu((object) => editText(object.name))"
      >
        {{ t('editText') }}
      </button>
      <button
        v-if="formulaOfObject(contextMenu.object)"
        role="menuitem"
        @click="fromContextMenu((object) => showFormulaByName(formulaOfObject(object)!))"
      >
        {{ t('editFormula') }}
      </button>
      <button
        v-if="subreportPart(contextMenu.object) > 0"
        role="menuitem"
        @click="fromContextMenu((object) => switchPart(subreportPart(object)))"
      >
        {{ t('openSubreport') }}
      </button>
      <template v-if="movableItems.length > 1">
        <hr role="separator" />
        <button
          v-for="choice in ALIGN_EDGES"
          :key="choice.edge"
          role="menuitem"
          @click="fromContextMenu(() => alignSelection(choice.edge))"
        >
          {{ t('align') }}: {{ t(choice.label) }}
        </button>
      </template>
      <hr role="separator" />
      <button role="menuitem" @click="fromContextMenu(selectAll)">{{ t('selectAll') }}</button>
      </div>
    </div>

    <ParameterDialog
      v-if="parameterForm"
      :form="parameterForm"
      :error="parameterError"
      @submit="submitParameters"
      @cancel="parameterForm = null"
    />
    <SaveSummaryDialog v-if="saveSummary" :summary="saveSummary" :unit="rulerUnit" :section-label-at="sectionLabelAt" @close="saveSummary = null" />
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
  border-bottom: 1px solid var(--border);
  background: var(--panel);
}
.tools {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  min-width: 0;
  margin: 0;
  padding: 6px 8px;
  border: 0;
}
.separator {
  width: 1px;
  height: 20px;
  background: var(--border);
  margin: 0 4px;
}
.spacer {
  flex: 1;
}
.dirty-mark {
  display: inline-block;
  width: 6px;
  height: 6px;
  margin-left: 6px;
  border-radius: 50%;
  background: var(--canvas-accent);
  vertical-align: 2px;
}
.toggle {
  display: flex;
  align-items: center;
  gap: 4px;
}
.modes [role='tab'] {
  min-width: 76px;
}
.zoom-select {
  font-variant-numeric: tabular-nums;
}
.parts {
  padding: 4px 8px 5px;
  border-bottom: 1px solid var(--border);
  overflow-x: auto;
  overflow-y: hidden;
}
.parts [role='tab'] {
  flex: none;
  max-width: 220px;
}
.bar {
  display: flex;
  justify-content: space-between;
  align-items: flex-start;
  gap: 8px;
  padding: 4px 8px;
  font-size: 13px;
  border-bottom: 1px solid var(--border);
}
.bar.error {
  align-items: center;
  color: var(--destructive);
  background: var(--error-bg);
}
.bar.warning {
  background: var(--warning-bg);
}
.bar summary {
  cursor: pointer;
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
.start-screen {
  flex: 1;
  display: grid;
  place-items: center;
  /* Sits the group a little above the middle, where the eye expects it. */
  padding: 24px 24px clamp(24px, 20vh - 40px, 160px);
  overflow: auto;
  background: var(--canvas);
}
.start {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  width: min(440px, 100%);
  padding: 28px 28px 22px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--background);
  box-shadow: 0 1px 2px rgb(0 0 0 / 0.04), 0 4px 16px rgb(0 0 0 / 0.04);
}
.start h1 {
  margin: 0;
  font-size: 20px;
  line-height: 1.3;
  letter-spacing: -0.01em;
}
.start p {
  margin: 4px 0 0;
  color: var(--muted-foreground);
}
.start-action {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-top: 18px;
}
.start-action .kbd {
  color: var(--muted-foreground);
  font-size: 12px;
}
.start h2 {
  align-self: stretch;
  margin: 26px 0 6px;
  padding-top: 18px;
  border-top: 1px solid var(--border);
  font-size: 14px;
}
.start ul {
  align-self: stretch;
  margin: 0 -8px;
  padding: 0;
  list-style: none;
}
.start li {
  display: flex;
  align-items: center;
  gap: 2px;
}
.recent {
  display: flex;
  align-items: baseline;
  gap: 12px;
  flex: 1;
  min-width: 0;
  padding: 5px 8px;
  border: none;
  border-radius: var(--radius-md);
  background: none;
  text-align: left;
}
.recent:hover:not(:disabled) {
  background: color-mix(in oklab, var(--canvas-accent) 9%, var(--background));
}
.recent:focus-visible {
  outline: 2px solid var(--canvas-accent);
  outline-offset: -2px;
}
.recent .name {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.recent .folder {
  flex: none;
  max-width: 45%;
  color: var(--muted-foreground);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 13px;
}
.recent:hover:not(:disabled) .folder {
  color: color-mix(in oklab, var(--muted-foreground), var(--foreground) 40%);
}
.missing .recent {
  cursor: default;
}
.missing .recent .name {
  color: var(--muted-foreground);
}
.more {
  margin: 4px 0 0 -8px;
  padding-inline: 8px;
}
.drop-overlay {
  position: fixed;
  inset: 8px;
  z-index: 50;
  display: grid;
  place-items: center;
  border: 2px dashed var(--canvas-accent);
  border-radius: var(--radius-lg);
  /* Opaque enough that the content underneath recedes behind the message. */
  background: color-mix(in oklab, var(--canvas-accent) 8%, color-mix(in oklab, var(--background) 90%, transparent));
  pointer-events: none;
}
.drop-overlay span {
  color: var(--canvas-accent);
  font-size: 16px;
  font-weight: 600;
}
.drop-overlay.refused {
  border-color: var(--destructive);
  background: color-mix(in oklab, var(--destructive) 6%, color-mix(in oklab, var(--background) 90%, transparent));
}
.drop-overlay.refused span {
  color: var(--destructive);
}
.notes {
  max-height: 30vh;
  overflow: auto;
  padding: 6px 8px;
  border-top: 1px solid var(--border);
  background: var(--panel);
  font-size: 12px;
}
.note-group h3 {
  display: flex;
  gap: 8px;
  margin: 6px 0 2px;
  font-size: 12px;
}
.note-group ul {
  margin: 0;
  padding-left: 18px;
  list-style: disc;
}
.count {
  color: var(--muted-foreground);
  font-weight: 400;
  font-variant-numeric: tabular-nums;
}
.status {
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 3px 8px;
  border-top: 1px solid var(--border);
  background: var(--panel);
  font-size: 12px;
  color: var(--muted-foreground);
}
.context-menu [role='menuitem'] {
  display: flex;
  width: 100%;
  text-align: start;
}
.context-menu [role='menuitem']:hover {
  background: var(--accent);
}
.context-menu hr:first-child {
  display: none;
}
</style>
