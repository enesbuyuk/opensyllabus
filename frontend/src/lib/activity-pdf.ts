// Activity log PDF export. Loaded on demand: jsPDF and the embedded font only download when someone exports.
import regularUrl from 'dejavu-fonts-ttf/ttf/DejaVuSansCondensed.ttf?url'
import boldUrl from 'dejavu-fonts-ttf/ttf/DejaVuSansCondensed-Bold.ttf?url'
import { jsPDF } from 'jspdf'
import { autoTable } from 'jspdf-autotable'
import { auditActionLabel, auditDetails } from '@/lib/labels'
import { formatDateTime } from '@/lib/utils'
import type { AuditLog } from '@/types/api'

async function fontBase64(url: string) {
  const bytes = new Uint8Array(await (await fetch(url)).arrayBuffer())
  let binary = ''
  for (let i = 0; i < bytes.length; i += 0x8000) binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000))
  return btoa(binary)
}

export interface ActivityPdfOptions {
  entries: AuditLog[]
  timezone: string
  platformName: string
  /** Applied filters, shown under the title ("User: Ada", ...). */
  filters: string[]
  /** Set when there were more matching entries than were exported. */
  total: number
  filename: string
}

export async function downloadActivityPdf({ entries, timezone, platformName, filters, total, filename }: ActivityPdfOptions) {
  const doc = new jsPDF({ orientation: 'landscape', unit: 'pt', format: 'a4' })
  // DejaVu covers Turkish and other non-Latin-1 letters that the built-in PDF fonts lack.
  const [regular, bold] = await Promise.all([fontBase64(regularUrl), fontBase64(boldUrl)])
  doc.addFileToVFS('DejaVuSansCondensed.ttf', regular)
  doc.addFont('DejaVuSansCondensed.ttf', 'DejaVu', 'normal')
  doc.addFileToVFS('DejaVuSansCondensed-Bold.ttf', bold)
  doc.addFont('DejaVuSansCondensed-Bold.ttf', 'DejaVu', 'bold')

  const margin = 36
  const pageWidth = doc.internal.pageSize.getWidth()
  doc.setFont('DejaVu', 'bold')
  doc.setFontSize(16)
  doc.text(`${platformName} · Activity Log`, margin, margin + 6)
  doc.setFont('DejaVu', 'normal')
  doc.setFontSize(9)
  doc.setTextColor(100)
  const generated = `Generated ${formatDateTime(new Date().toISOString(), timezone)} (${timezone})`
  const count = entries.length < total ? `${entries.length} of ${total} entries (newest first)` : `${total} ${total === 1 ? 'entry' : 'entries'}`
  const meta = [generated, count, filters.length ? filters.join(' · ') : 'No filters']
  doc.text(doc.splitTextToSize(meta.join('   |   '), pageWidth - margin * 2), margin, margin + 22)

  autoTable(doc, {
    startY: margin + 44,
    margin: { left: margin, right: margin, bottom: margin },
    head: [['When', 'User', 'Action', 'Details', 'IP']],
    body: entries.map((l) => [
      formatDateTime(l.created_at, timezone),
      l.actor_name ?? 'System',
      `${auditActionLabel(l.action)}\n${l.action}`,
      auditDetails(l.details)
        .map(([k, v]) => `${k}: ${v}`)
        .join('\n'),
      l.ip_address ?? '',
    ]),
    styles: { font: 'DejaVu', fontSize: 8, cellPadding: 4, overflow: 'linebreak', valign: 'top' },
    headStyles: { font: 'DejaVu', fontStyle: 'bold', fillColor: [37, 37, 45], textColor: 255 },
    alternateRowStyles: { fillColor: [246, 246, 248] },
    columnStyles: { 0: { cellWidth: 92 }, 1: { cellWidth: 100 }, 2: { cellWidth: 140 }, 4: { cellWidth: 80 } },
    didDrawPage: () => {
      const page = doc.getCurrentPageInfo().pageNumber
      doc.setFont('DejaVu', 'normal')
      doc.setFontSize(8)
      doc.setTextColor(130)
      doc.text(`Page ${page}`, pageWidth - margin, doc.internal.pageSize.getHeight() - 16, { align: 'right' })
    },
  })
  doc.save(filename)
}
