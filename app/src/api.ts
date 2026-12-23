import { invoke } from '@tauri-apps/api/core'

export type RulerUnit = 'cm' | 'in'

export type Language = 'en' | 'vi'

export interface SettingsView {
  language: Language
  recentFiles: string[]
  /** Recent files that no longer exist on disk. */
  missingRecentFiles: string[]
  rulerUnit: RulerUnit
  snap: boolean
  warning: string | null
}

export interface FontUse {
  part: string
  object: string
}

export interface MissingFont {
  font: string
  uses: FontUse[]
}

export interface OpenedReport {
  path: string
  fileName: string
  parts: string[]
  missingFonts: MissingFont[]
  xmlPath: string | null
  recentFiles: string[]
}

export interface FontStyle {
  face: string
  sizePt: number
  bold: boolean
  italic: boolean
  underline: boolean
  strikethrough: boolean
  color: string
}

export interface BorderStyle {
  top: string
  bottom: string
  left: string
  right: string
  color: string | null
  background: string | null
}

export interface LineGeometry {
  x1: number
  y1: number
  x2: number
  y2: number
  thickness: number
  style: string
  color: string
  isBox: boolean
  fill: string | null
}

export interface DesignObject {
  name: string
  kind: string
  left: number
  top: number
  width: number
  height: number
  label: string
  font: FontStyle | null
  align: string
  border: BorderStyle
  line: LineGeometry | null
  image: string | null
  unsupported: boolean
  movable: boolean
  runs: DesignRun[]
  linesEditable: boolean
  /** The first line's spacing as a multiple of the line height; null for an exact spacing. */
  lineSpacing: number | null
}

/** `index` numbers the literal runs; embedded fields have none. `line` counts from 0. */
export interface DesignRun {
  line: number
  index: number | null
  text: string
  editable: boolean
}

export interface DesignSection {
  label: string
  /** The name stored in the report, which section commands address. */
  name: string
  area: number
  height: number
  lowestHeight: number
  highestHeight: number | null
  suppressed: boolean
  background: string | null
  objects: DesignObject[]
}

export interface ExplorerFormula {
  name: string
  text: string
  syntax: string
}

export interface Explorer {
  tables: { name: string; fields: string[] }[]
  formulas: ExplorerFormula[]
  parameters: string[]
  runningTotals: string[]
  groups: string[]
}

export interface DesignModel {
  pageWidth: number
  editable: boolean
  readOnlyReason: string | null
  sections: DesignSection[]
  explorer: Explorer
}

export interface ParameterPrompt {
  name: string
  prompt: string
  valueType: string
  defaults: string[]
  multiple: boolean
  range: boolean
  allowNull: boolean
}

export interface ParameterForm {
  prompts: ParameterPrompt[]
  remembered: Record<string, string[]>
}

export interface PreviewNote {
  source: string | null
  message: string
}

export interface PreviewInfo {
  pageCount: number
  notes: PreviewNote[]
}

/** What the native menu shows besides its fixed items. */
export interface MenuState {
  language: Language
  recentFiles: string[]
  rulerUnit: RulerUnit
  snap: boolean
  showExplorer: boolean
  showProperties: boolean
  reportOpen: boolean
  sectionMoveUp: boolean
  sectionMoveDown: boolean
}

/** Page IR from rpt-pages, in twips. */
export interface Color { a: number; r: number; g: number; b: number }
export interface Rect { left: number; top: number; width: number; height: number }
export interface Point { x: number; y: number }
export interface Stroke { color: Color; width: number; style: 'Single' | 'Double' | 'Dashed' | 'Dotted' }
export type Fill =
  | { Solid: Color }
  | { LinearGradient: { stops: [number, Color][]; angle_deg: number } }
  | { Hatch: { fg: Color; bg: Color; pattern: string } }

export type DrawOp =
  | {
      op: 'Text'
      bounds: Rect
      text: string
      font: { family: string; size_pt: number; bold: boolean; italic: boolean; underline: boolean; strikethrough: boolean }
      color: Color
      align: 'Left' | 'Center' | 'Right' | 'Justified'
      rotation: number
      metrics: { advance: number; ascent: number; line_height: number } | null
    }
  | { op: 'Rect'; bounds: Rect; fill: Fill | null; stroke: Stroke | null; corner_radius: number }
  | { op: 'Ellipse'; bounds: Rect; fill: Fill | null; stroke: Stroke | null }
  | { op: 'Line'; from: Point; to: Point; stroke: Stroke }
  | { op: 'Polygon'; points: Point[]; closed: boolean; fill: Fill | null; stroke: Stroke | null }
  | { op: 'Image'; bounds: Rect; image_id: string; fit: 'Fill' | 'Contain' }

export interface Page {
  number: number
  size: { width: number; height: number }
  origin: Point
  ops: DrawOp[]
}

export interface PageView {
  page: Page
  images: Record<string, string>
}

export interface EditResult {
  model: DesignModel
  canUndo: boolean
  canRedo: boolean
  dirty: boolean
}

export interface ObjectPosition {
  name: string
  left: number
  top: number
}

export interface Geometry {
  left: number
  top: number
  width: number
  height: number
}

export interface FormulaProblem {
  isError: boolean
  message: string
  line: number
  column: number
}

/** A section's height and its place among its area's sections, counted from 0. */
export interface SectionState {
  height: number
  place: number
}

export interface SaveSummary {
  path: string
  checkedRecords: number
  parts: {
    part: string
    objects: {
      name: string
      before: Geometry
      after: Geometry
      runs: { index: number; before: string; after: string }[]
      linesBefore: number
      linesAfter: number
      spacingBefore: number | null
      spacingAfter: number | null
    }[]
    formulas: { name: string; before: string; after: string }[]
    sections: { name: string; kind: string; before: SectionState; after: SectionState }[]
  }[]
}

export const api = {
  loadSettings: () => invoke<SettingsView>('load_settings'),
  setRulerUnit: (unit: RulerUnit) => invoke<void>('set_ruler_unit', { unit }),
  openReport: (path: string) => invoke<OpenedReport>('open_report', { path }),
  designModel: (part: number) => invoke<DesignModel>('design_model', { part }),
  parameterForm: (part: number) => invoke<ParameterForm>('parameter_form', { part }),
  setXmlPath: (xmlPath: string | null) => invoke<void>('set_xml_path', { xmlPath }),
  renderPreview: (part: number, values: Record<string, string[]>) =>
    invoke<PreviewInfo>('render_preview', { part, values }),
  previewPage: (pageIndex: number) => invoke<PageView>('preview_page', { pageIndex }),
  exportPdf: (path: string) => invoke<void>('export_pdf', { path }),
  removeRecentFile: (path: string) => invoke<string[]>('remove_recent_file', { path }),
  setSnap: (snap: boolean) => invoke<void>('set_snap', { snap }),
  setLanguage: (language: Language) => invoke<void>('set_language', { language }),
  setMenu: (menuState: MenuState) => invoke<void>('set_menu', { menuState }),
  moveObjects: (part: number, objects: ObjectPosition[]) => invoke<EditResult>('move_objects', { part, objects }),
  resizeObject: (part: number, name: string, geometry: Geometry) =>
    invoke<EditResult>('resize_object', { part, name, ...geometry }),
  setTextRun: (part: number, name: string, run: number, text: string) =>
    invoke<EditResult>('set_text_run', { part, name, run, text }),
  addLine: (part: number, name: string, after: number, text: string) =>
    invoke<EditResult>('add_line', { part, name, after, text }),
  deleteLine: (part: number, name: string, line: number) => invoke<EditResult>('delete_line', { part, name, line }),
  setLineSpacing: (part: number, name: string, multiple: number) =>
    invoke<EditResult>('set_line_spacing', { part, name, multiple }),
  setFormula: (part: number, formula: string, text: string) => invoke<EditResult>('set_formula', { part, formula, text }),
  resizeSection: (part: number, section: string, height: number) =>
    invoke<EditResult>('resize_section', { part, section, height }),
  moveSection: (part: number, section: string, target: string, after: boolean) =>
    invoke<EditResult>('move_section', { part, section, target, after }),
  shiftSection: (part: number, section: string, dy: number) => invoke<EditResult>('shift_section', { part, section, dy }),
  undo: (part: number) => invoke<EditResult>('undo', { part }),
  redo: (part: number) => invoke<EditResult>('redo', { part }),
  checkFormula: (part: number, formula: string, text: string) =>
    invoke<FormulaProblem[]>('check_formula', { part, formula, text }),
  saveAs: (path: string) => invoke<SaveSummary>('save_as', { path }),
}

/** Twips to CSS pixels at a zoom factor (1440 twips = 1 inch = 96 px). */
export function twipsToPx(twips: number, zoom: number): number {
  return (twips / 15) * zoom
}

export function cssColor(color: Color): string {
  return color.a === 255
    ? `rgb(${color.r},${color.g},${color.b})`
    : `rgba(${color.r},${color.g},${color.b},${(color.a / 255).toFixed(3)})`
}

export function errorText(error: unknown): string {
  return typeof error === 'string' ? error : error instanceof Error ? error.message : String(error)
}
