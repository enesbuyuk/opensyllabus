// Drawing helpers for the report PDFs, in the platform's light orange theme.
import type { jsPDF } from 'jspdf'
import { autoTable, type UserOptions } from 'jspdf-autotable'

export type Rgb = [number, number, number]

export const COLORS = {
  primary: [196, 88, 12] as Rgb,
  bright: [242, 122, 26] as Rgb,
  soft: [253, 238, 223] as Rgb,
  tint: [255, 248, 241] as Rgb,
  ink: [17, 17, 19] as Rgb,
  muted: [99, 99, 107] as Rgb,
  track: [236, 236, 239] as Rgb,
  white: [255, 255, 255] as Rgb,
  success: [31, 143, 71] as Rgb,
  warning: [183, 116, 15] as Rgb,
  amber: [237, 161, 0] as Rgb,
  danger: [166, 27, 41] as Rgb,
  neutral: [154, 154, 162] as Rgb,
}

export const MARGIN = 36

export const pageWidth = (doc: jsPDF) => doc.internal.pageSize.getWidth()
export const pageHeight = (doc: jsPDF) => doc.internal.pageSize.getHeight()
export const contentWidth = (doc: jsPDF) => pageWidth(doc) - MARGIN * 2

interface TextStyle {
  size?: number
  bold?: boolean
  color?: Rgb
  align?: 'left' | 'center' | 'right'
}

export function text(doc: jsPDF, value: string, x: number, y: number, { size = 9, bold = false, color = COLORS.ink, align = 'left' }: TextStyle = {}) {
  doc.setFont('DejaVu', bold ? 'bold' : 'normal')
  doc.setFontSize(size)
  doc.setTextColor(...color)
  doc.text(value, x, y, { align })
}

/** Shortens text with an ellipsis until it fits the width at the given size. */
export function fit(doc: jsPDF, value: string, width: number, size = 9, bold = false) {
  doc.setFont('DejaVu', bold ? 'bold' : 'normal')
  doc.setFontSize(size)
  if (doc.getTextWidth(value) <= width) return value
  let cut = value
  while (cut && doc.getTextWidth(`${cut}…`) > width) cut = cut.slice(0, -1)
  return `${cut.trimEnd()}…`
}

export function box(doc: jsPDF, x: number, y: number, width: number, height: number, color: Rgb, radius = 3) {
  if (width <= 0 || height <= 0) return
  const r = Math.min(radius, width / 2, height / 2)
  doc.setFillColor(...color)
  doc.roundedRect(x, y, width, height, r, r, 'F')
}

export function bar(doc: jsPDF, x: number, y: number, width: number, height: number, percent: number | null, color: Rgb = COLORS.bright) {
  box(doc, x, y, width, height, COLORS.track, height / 2)
  if (percent) box(doc, x, y, Math.max(height, (width * Math.min(percent, 100)) / 100), height, color, height / 2)
}

/** Returns where to draw a block of the given height, starting a new page when it does not fit. */
export function ensure(doc: jsPDF, y: number, height: number) {
  if (y + height <= pageHeight(doc) - MARGIN) return y
  doc.addPage()
  return MARGIN
}

export function heading(doc: jsPDF, y: number, title: string, room = 60) {
  const top = ensure(doc, y, room + 24)
  box(doc, MARGIN, top, 4, 14, COLORS.bright, 2)
  text(doc, title, MARGIN + 11, top + 11.5, { size: 12, bold: true })
  return top + 24
}

export function banner(doc: jsPDF, title: string, lines: string[]) {
  const width = pageWidth(doc)
  doc.setFillColor(...COLORS.primary)
  doc.rect(0, 0, width, 108, 'F')
  doc.setFillColor(...COLORS.bright)
  doc.rect(0, 108, width, 5, 'F')
  // Long names shrink before they are cut.
  let size = 22
  doc.setFont('DejaVu', 'bold')
  while (size > 14 && doc.setFontSize(size).getTextWidth(title) > width - MARGIN * 2) size--
  text(doc, fit(doc, title, width - MARGIN * 2, size, true), MARGIN, 46, { size, bold: true, color: COLORS.white })
  lines.forEach((line, i) => text(doc, fit(doc, line, width - MARGIN * 2), MARGIN, 66 + i * 14, { color: COLORS.soft }))
  return 130
}

export interface Tile {
  label: string
  value: string
  note: string
  /** Fills the bar under the figure; omit for plain counts. */
  percent?: number | null
}

export function tiles(doc: jsPDF, y: number, items: Tile[]) {
  const gap = 9
  const width = (contentWidth(doc) - gap * (items.length - 1)) / items.length
  items.forEach((item, i) => {
    const x = MARGIN + i * (width + gap)
    box(doc, x, y, width, 82, COLORS.soft, 7)
    text(doc, item.label.toUpperCase(), x + 10, y + 17, { size: 7, bold: true, color: COLORS.primary })
    text(doc, item.value, x + 10, y + 43, { size: 21, bold: true })
    text(doc, fit(doc, item.note, width - 20, 7), x + 10, y + 57, { size: 7, color: COLORS.muted })
    if (item.percent !== undefined) {
      box(doc, x + 10, y + 66, width - 20, 6, COLORS.white, 3)
      if (item.percent) box(doc, x + 10, y + 66, Math.max(6, ((width - 20) * item.percent) / 100), 6, COLORS.bright, 3)
    }
  })
  return y + 98
}

/** One bar split into parts, with a legend that carries the counts. */
export function stackedBar(doc: jsPDF, y: number, parts: { label: string; count: number; color: Rgb }[]) {
  const total = parts.reduce((n, p) => n + p.count, 0)
  const width = contentWidth(doc)
  if (!total) box(doc, MARGIN, y, width, 16, COLORS.track, 4)
  else {
    let x = MARGIN
    for (const part of parts.filter((p) => p.count)) {
      const w = (width * part.count) / total
      box(doc, x, y, Math.max(w - 2, 1), 16, part.color, 3)
      x += w
    }
  }
  let x = MARGIN
  for (const part of parts) {
    box(doc, x, y + 25, 8, 8, part.color, 2)
    const label = `${part.label} ${part.count}`
    text(doc, label, x + 13, y + 32, { size: 8, color: COLORS.muted })
    x += doc.getTextWidth(label) + 34
  }
  return y + 52
}

/** Columns of percentages, one per week; thins the labels when there are many weeks. */
export function weekColumns(doc: jsPDF, y: number, weeks: { week: number; percent: number }[]) {
  const height = 70
  const slot = Math.min(contentWidth(doc) / weeks.length, 42)
  const width = Math.max(slot - Math.min(6, slot * 0.3), 2)
  const every = Math.ceil(weeks.length / 16)
  weeks.forEach((w, i) => {
    const x = MARGIN + i * slot
    box(doc, x, y + 12, width, height, COLORS.tint, 3)
    const filled = (height * w.percent) / 100
    if (filled) box(doc, x, y + 12 + height - filled, width, Math.max(filled, 2), COLORS.bright, 3)
    if (every === 1) text(doc, `${Math.round(w.percent)}%`, x + width / 2, y + 7, { size: 6.5, color: COLORS.muted, align: 'center' })
    if (i % every === 0) text(doc, `W${w.week}`, x + width / 2, y + height + 23, { size: 6.5, color: COLORS.muted, align: 'center' })
  })
  if (every > 1) text(doc, '0 to 100% of each week’s lessons', MARGIN + contentWidth(doc), y + 5, { size: 6.5, color: COLORS.muted, align: 'right' })
  return y + height + 40
}

/** One lettered square per class or event, wrapping over as many rows as needed. */
export function timeline(doc: jsPDF, y: number, items: { letter: string; caption: string; color: Rgb }[]) {
  const perRow = 16
  const slot = contentWidth(doc) / perRow
  let top = y
  for (let i = 0; i < items.length; i += perRow) {
    top = ensure(doc, top, 32)
    items.slice(i, i + perRow).forEach((item, n) => {
      const x = MARGIN + n * slot
      box(doc, x, top, slot - 4, 17, item.color, 3)
      text(doc, item.letter, x + (slot - 4) / 2, top + 12, { size: 8.5, bold: true, color: item.letter === '·' ? COLORS.muted : item.color === COLORS.amber ? COLORS.ink : COLORS.white, align: 'center' })
      text(doc, item.caption, x + (slot - 4) / 2, top + 26, { size: 6, color: COLORS.muted, align: 'center' })
    })
    top += 34
  }
  return top + 10
}

export function finalY(doc: jsPDF) {
  return (doc as jsPDF & { lastAutoTable?: { finalY: number } }).lastAutoTable?.finalY ?? MARGIN
}

/** A table in the report theme; returns where the next block can start. */
export function table(doc: jsPDF, startY: number, options: UserOptions) {
  autoTable(doc, {
    startY,
    margin: { left: MARGIN, right: MARGIN, top: MARGIN, bottom: MARGIN },
    theme: 'plain',
    headStyles: { font: 'DejaVu', fontStyle: 'bold', fillColor: COLORS.primary, textColor: COLORS.white },
    alternateRowStyles: { fillColor: COLORS.tint },
    ...options,
    styles: { font: 'DejaVu', fontSize: 8, cellPadding: 4, overflow: 'linebreak', valign: 'middle', textColor: COLORS.ink, lineColor: COLORS.soft, lineWidth: { bottom: 0.5 }, ...options.styles },
  })
  return finalY(doc) + 22
}
