// Shared jsPDF setup. Only imported by on-demand export modules, so jsPDF and the font stay out of the main bundle.
import regularUrl from 'dejavu-fonts-ttf/ttf/DejaVuSansCondensed.ttf?url'
import boldUrl from 'dejavu-fonts-ttf/ttf/DejaVuSansCondensed-Bold.ttf?url'
import { jsPDF } from 'jspdf'

async function fontBase64(url: string) {
  const bytes = new Uint8Array(await (await fetch(url)).arrayBuffer())
  let binary = ''
  for (let i = 0; i < bytes.length; i += 0x8000) binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000))
  return btoa(binary)
}

/** An A4 document using DejaVu, which covers Turkish and other letters the built-in PDF fonts lack. */
export async function createPdf(orientation: 'portrait' | 'landscape') {
  const doc = new jsPDF({ orientation, unit: 'pt', format: 'a4' })
  const [regular, bold] = await Promise.all([fontBase64(regularUrl), fontBase64(boldUrl)])
  doc.addFileToVFS('DejaVuSansCondensed.ttf', regular)
  doc.addFont('DejaVuSansCondensed.ttf', 'DejaVu', 'normal')
  doc.addFileToVFS('DejaVuSansCondensed-Bold.ttf', bold)
  doc.addFont('DejaVuSansCondensed-Bold.ttf', 'DejaVu', 'bold')
  return doc
}
