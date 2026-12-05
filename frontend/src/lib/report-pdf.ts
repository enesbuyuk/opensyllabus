// Student report PDF export, loaded on demand.
// A single student's report may be handed to that student, so it carries no unreturned scores
// and none of the instructor's attention flags.
import type { jsPDF } from 'jspdf'
import { autoTable, type UserOptions } from 'jspdf-autotable'
import { ATTENDANCE_LABELS, attendanceSessionLabel, lessonsByWeek, reportFlags, STATE_LABELS } from '@/lib/labels'
import { createPdf } from '@/lib/pdf'
import { formatDate, formatDateTime, formatScore } from '@/lib/utils'
import type { CourseReport, StudentDetail } from '@/types/api'

export interface ReportPdfOptions {
  report: CourseReport
  timezone: string
  platformName: string
  filename: string
}

const MARGIN = 36

const pct = (v: number | null) => (v != null ? `${v}%` : '—')

function finalY(doc: jsPDF) {
  return (doc as jsPDF & { lastAutoTable?: { finalY: number } }).lastAutoTable?.finalY ?? MARGIN
}

function title(doc: jsPDF, text: string, lines: string[]) {
  const width = doc.internal.pageSize.getWidth() - MARGIN * 2
  doc.setFont('DejaVu', 'bold')
  doc.setFontSize(16)
  doc.setTextColor(20)
  doc.text(text, MARGIN, MARGIN + 6)
  doc.setFont('DejaVu', 'normal')
  doc.setFontSize(9)
  doc.setTextColor(100)
  const wrapped: string[] = lines.flatMap((l) => doc.splitTextToSize(l, width) as string[])
  doc.text(wrapped, MARGIN, MARGIN + 22)
  return MARGIN + 22 + wrapped.length * 12 + 4
}

function table(doc: jsPDF, startY: number, options: UserOptions) {
  autoTable(doc, {
    startY,
    margin: { left: MARGIN, right: MARGIN, bottom: MARGIN },
    styles: { font: 'DejaVu', fontSize: 8, cellPadding: 4, overflow: 'linebreak', valign: 'top' },
    headStyles: { font: 'DejaVu', fontStyle: 'bold', fillColor: [37, 37, 45], textColor: 255 },
    alternateRowStyles: { fillColor: [246, 246, 248] },
    ...options,
  })
}

function section(doc: jsPDF, heading: string, options: UserOptions) {
  let y = finalY(doc) + 24
  if (y > doc.internal.pageSize.getHeight() - 90) {
    doc.addPage()
    y = MARGIN + 6
  }
  doc.setFont('DejaVu', 'bold')
  doc.setFontSize(11)
  doc.setTextColor(20)
  doc.text(heading, MARGIN, y)
  table(doc, y + 8, options)
}

/** One student's full report, starting at the top of the current page. */
function renderStudent(doc: jsPDF, s: StudentDetail, { report, timezone, platformName }: ReportPdfOptions, withFlags: boolean) {
  const flags = withFlags ? reportFlags(s) : []
  const y = title(doc, s.student.name, [
    `${platformName} · ${report.course_title}`,
    `${s.student.email} · Last sign-in: ${s.last_login_at ? formatDateTime(s.last_login_at, timezone) : 'never'}`,
    `Generated ${formatDateTime(new Date().toISOString(), timezone)} (${timezone})`,
    ...(flags.length ? [`Needs attention: ${flags.join(', ')}`] : []),
  ])
  const a = s.attendance
  table(doc, y, {
    head: [['Completion', 'Lessons', 'Assignments graded', 'Missing', 'Late', 'Average grade', 'Attendance']],
    body: [
      [
        pct(s.completion_percent),
        `${s.lessons_completed}/${s.lessons_total}`,
        `${s.assignments_completed}/${s.assignments_total}`,
        s.assignments_missing,
        s.assignments_late,
        pct(s.average_grade_percent),
        `${pct(a.rate_percent)}\n${a.present} present, ${a.late} late, ${a.absent} absent, ${a.excused} excused`,
      ],
    ],
  })
  section(doc, 'Assignments', {
    head: [['Week', 'Assignment', 'Due', 'Status', 'Score', 'Feedback']],
    body: report.assignments.length
      ? report.assignments.map((x) => {
          const w = s.work[x.id]
          return [
            x.week_number ?? '',
            x.title,
            x.due_at ? formatDate(x.due_at, timezone) : '',
            `${STATE_LABELS[w.state]}${w.is_late && w.state !== 'late' ? ' (late)' : ''}`,
            w.released ? formatScore(w.score, x.max_grade) : '—',
            w.feedback.join('\n\n'),
          ]
        })
      : [[{ content: 'No published assignments', colSpan: 6 }]],
    columnStyles: { 0: { cellWidth: 36 }, 1: { cellWidth: 120 }, 2: { cellWidth: 62 }, 3: { cellWidth: 62 }, 4: { cellWidth: 52 } },
  })
  section(doc, 'Lessons', {
    head: [['Week', 'Day', 'Lesson', 'Completed']],
    body: report.lessons.length
      ? report.lessons.map((l) => [l.week_number, l.day_number, l.title, s.completed_lessons[l.id] ? formatDate(s.completed_lessons[l.id], timezone) : 'Not completed'])
      : [[{ content: 'No published lessons', colSpan: 4 }]],
    columnStyles: { 0: { cellWidth: 40 }, 1: { cellWidth: 34 }, 3: { cellWidth: 90 } },
  })
  section(doc, 'Attendance', {
    head: [['Class or event', 'Place', 'Status']],
    body: report.sessions.length
      ? report.sessions.map((x) => [attendanceSessionLabel(x), x.location, s.marks[x.key] ? ATTENDANCE_LABELS[s.marks[x.key]] : 'Not marked'])
      : [[{ content: 'No classes yet', colSpan: 3 }]],
    columnStyles: { 2: { cellWidth: 80 } },
  })
}

function numberPages(doc: jsPDF) {
  const total = doc.getNumberOfPages()
  for (let page = 1; page <= total; page++) {
    doc.setPage(page)
    doc.setFont('DejaVu', 'normal')
    doc.setFontSize(8)
    doc.setTextColor(130)
    doc.text(`Page ${page} of ${total}`, doc.internal.pageSize.getWidth() - MARGIN, doc.internal.pageSize.getHeight() - 16, { align: 'right' })
  }
}

export async function downloadStudentReportPdf(student: StudentDetail, options: ReportPdfOptions) {
  const doc = await createPdf('portrait')
  renderStudent(doc, student, options, false)
  numberPages(doc)
  doc.save(options.filename)
}

/** The class overview, per-week lesson completion, and then every student's full report. */
export async function downloadCourseReportPdf(options: ReportPdfOptions) {
  const { report, timezone, platformName } = options
  const doc = await createPdf('portrait')
  const y = title(doc, `${report.course_title}: student report`, [
    platformName,
    `${report.students.length} students · ${report.lessons.length} lessons · ${report.assignments.length} assignments · ${report.sessions.length} classes and events`,
    `Generated ${formatDateTime(new Date().toISOString(), timezone)} (${timezone})`,
  ])
  table(doc, y, {
    head: [['Student', 'Completion', 'Lessons', 'Graded', 'Missing', 'Late', 'Avg. grade', 'Attendance', 'Needs attention']],
    body: report.students.map((s) => [
      s.is_active ? s.student.name : `${s.student.name} (deactivated)`,
      pct(s.completion_percent),
      `${s.lessons_completed}/${s.lessons_total}`,
      `${s.assignments_completed}/${s.assignments_total}`,
      s.assignments_missing,
      s.assignments_late,
      pct(s.average_grade_percent),
      pct(s.attendance.rate_percent),
      reportFlags(s).join(', '),
    ]),
    styles: { font: 'DejaVu', fontSize: 7, cellPadding: 3, overflow: 'linebreak', valign: 'top' },
    columnStyles: { 0: { cellWidth: 90 }, 8: { cellWidth: 90 } },
  })
  const weeks = lessonsByWeek(report.lessons)
  if (weeks.length && report.students.length) {
    section(doc, 'Lessons completed by week', {
      head: [['Student', ...weeks.map(([n]) => `W${n}`)]],
      body: report.students.map((s) => [s.student.name, ...weeks.map(([, ls]) => `${ls.filter((l) => s.completed_lessons[l.id]).length}/${ls.length}`)]),
      styles: { font: 'DejaVu', fontSize: 7, cellPadding: 3 },
      columnStyles: { 0: { cellWidth: 100 } },
      horizontalPageBreak: true,
      horizontalPageBreakRepeat: 0,
    })
  }
  for (const s of report.students) {
    doc.addPage()
    renderStudent(doc, s, options, true)
  }
  numberPages(doc)
  doc.save(options.filename)
}
