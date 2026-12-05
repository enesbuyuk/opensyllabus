// Student report PDF export, loaded on demand.
// A single student's report may be handed to that student, so it carries no unreturned scores
// and none of the instructor's attention flags.
import type { jsPDF } from 'jspdf'
import { ATTENDANCE_LABELS, attendanceSessionLabel, COMPLETION_NOTES, handedIn, lessonsByWeek, reportFlags, STATE_LABELS, taughtLessons } from '@/lib/labels'
import { createPdf } from '@/lib/pdf'
import { banner, bar, box, COLORS, contentWidth, ensure, fit, heading, MARGIN, pageHeight, pageWidth, stackedBar, table, text, tiles, timeline, weekColumns, type Rgb } from '@/lib/pdf-charts'
import { formatDate, formatDateTime, formatPlainDate, formatScore } from '@/lib/utils'
import type { AttendanceStatus, CourseReport, ReportAssignment, StudentDetail } from '@/types/api'

export interface ReportPdfOptions {
  report: CourseReport
  timezone: string
  platformName: string
  filename: string
}

const ATTENDANCE_COLORS: Record<AttendanceStatus, Rgb> = { present: COLORS.success, late: COLORS.amber, absent: COLORS.danger, excused: COLORS.neutral }

const pct = (v: number | null) => (v != null ? `${v}%` : '—')

const mean = (xs: (number | null)[]) => {
  const known = xs.filter((x): x is number => x != null)
  return known.length ? Math.round((known.reduce((a, b) => a + b, 0) / known.length) * 10) / 10 : null
}

/** A grid of weeks with one square per lesson, filled when completed. */
function lessonMap(doc: jsPDF, y: number, s: StudentDetail, report: CourseReport) {
  const weeks = lessonsByWeek(report.lessons)
  const most = Math.max(...weeks.map(([, lessons]) => lessons.length))
  const columns = most > 9 ? 2 : 4
  const width = contentWidth(doc) / columns
  const size = Math.min(10, (width - 44) / most - 2)
  let top = y
  for (let i = 0; i < weeks.length; i += columns) {
    top = ensure(doc, top, 16)
    weeks.slice(i, i + columns).forEach(([week, lessons], column) => {
      const x = MARGIN + column * width
      text(doc, `W${week}`, x, top + size - 1.5, { size: 7.5, color: COLORS.muted })
      lessons.forEach((l, n) => box(doc, x + 28 + n * (size + 2), top, size, size, s.completed_lessons[l.id] ? COLORS.bright : COLORS.track, 2))
    })
    top += 16
  }
  top = ensure(doc, top + 4, 12)
  box(doc, MARGIN, top, 8, 8, COLORS.bright, 2)
  text(doc, 'Completed', MARGIN + 13, top + 7, { size: 8, color: COLORS.muted })
  box(doc, MARGIN + 80, top, 8, 8, COLORS.track, 2)
  text(doc, 'Not completed', MARGIN + 93, top + 7, { size: 8, color: COLORS.muted })
  return top + 30
}

/** One bar per assignment; only returned scores are drawn. */
function scoreBars(doc: jsPDF, y: number, s: StudentDetail, assignments: ReportAssignment[]) {
  const width = contentWidth(doc)
  let top = y
  for (const a of assignments) {
    top = ensure(doc, top, 18)
    const w = s.work[a.id]
    const scored = w.released && w.score != null
    text(doc, fit(doc, `${a.week_number ? `W${a.week_number} · ` : ''}${a.title}`, 200, 8), MARGIN, top + 8, { size: 8 })
    bar(doc, MARGIN + 210, top + 1, width - 300, 9, scored ? (w.score! / a.max_grade) * 100 : null)
    text(doc, scored ? formatScore(w.score, a.max_grade) : STATE_LABELS[w.state], MARGIN + width, top + 8, {
      size: 8,
      bold: scored,
      color: scored ? COLORS.ink : w.state === 'missing' ? COLORS.danger : COLORS.muted,
      align: 'right',
    })
    top += 18
  }
  return top + 14
}

/**
 * One student's report, starting at the top of the current page. Inside the class report it carries
 * the attention flags and leaves the long lesson and class lists to the charts.
 */
function renderStudent(doc: jsPDF, s: StudentDetail, { report, timezone, platformName }: ReportPdfOptions, inClassReport: boolean) {
  const flags = inClassReport ? reportFlags(s) : []
  const a = s.attendance
  let y = banner(doc, s.student.name, [
    `${platformName} · ${report.course_title}`,
    `${s.student.email} · Last sign-in: ${s.last_login_at ? formatDateTime(s.last_login_at, timezone) : 'never'}`,
    `Generated ${formatDateTime(new Date().toISOString(), timezone)} (${timezone})`,
  ])
  if (flags.length) {
    box(doc, MARGIN, y, contentWidth(doc), 22, COLORS.soft, 6)
    text(doc, fit(doc, `Needs attention: ${flags.join(', ')}`, contentWidth(doc) - 20, 9, true), MARGIN + 10, y + 14.5, { bold: true, color: COLORS.primary })
    y += 32
  }
  y = tiles(doc, y, [
    { label: 'Completion', value: pct(s.completion_percent), note: 'Lessons and assignments', percent: s.completion_percent },
    { label: 'Lessons', value: `${s.lessons_completed}/${s.lessons_total}`, note: `${pct(s.lesson_percent)} completed`, percent: s.lesson_percent },
    { label: 'Average grade', value: pct(s.average_grade_percent), note: `${s.assignments_completed}/${s.assignments_total} graded · ${s.assignments_missing} missing`, percent: s.average_grade_percent },
    { label: 'Attendance', value: pct(a.rate_percent), note: `${a.present + a.late} attended · ${a.absent} absent`, percent: a.rate_percent },
  ])

  y = heading(doc, y, 'Attendance', 55)
  y = stackedBar(
    doc,
    y,
    (['present', 'late', 'absent', 'excused'] as const).map((k) => ({ label: ATTENDANCE_LABELS[k], count: a[k], color: ATTENDANCE_COLORS[k] })),
  )
  if (report.sessions.length) {
    y = timeline(
      doc,
      y,
      report.sessions.map((x) => {
        const status = s.marks[x.key]
        return {
          letter: status ? ATTENDANCE_LABELS[status][0] : '·',
          caption: x.date ? `${x.date.slice(8, 10)}.${x.date.slice(5, 7)}` : `W${x.week_number}`,
          color: status ? ATTENDANCE_COLORS[status] : COLORS.track,
        }
      }),
    )
  }

  const weeks = lessonsByWeek(report.lessons)
  if (weeks.length) {
    y = heading(doc, y, 'Lesson completion by week', 110)
    y = weekColumns(
      doc,
      y,
      weeks.map(([week, lessons]) => ({ week, percent: (lessons.filter((l) => s.completed_lessons[l.id]).length / lessons.length) * 100 })),
    )
    y = heading(doc, y, 'Lesson map', 50)
    y = lessonMap(doc, y, s, report)
  }
  if (report.assignments.length) {
    y = heading(doc, y, 'Assignment scores', 40)
    y = scoreBars(doc, y, s, report.assignments)
    y = heading(doc, y, 'Assignment details')
    y = table(doc, y, {
      head: [['Week', 'Assignment', 'Given', 'Due', 'Status', 'Score', 'Feedback']],
      body: report.assignments.map((x) => {
        const w = s.work[x.id]
        return [
          x.week_number ?? '',
          x.title,
          formatDate(x.given_at, timezone),
          x.due_at ? formatDate(x.due_at, timezone) : '',
          `${STATE_LABELS[w.state]}${w.is_late && w.state !== 'late' ? ' (late)' : ''}`,
          w.released ? formatScore(w.score, x.max_grade) : '—',
          w.feedback.join('\n\n'),
        ]
      }),
      columnStyles: { 0: { cellWidth: 34 }, 1: { cellWidth: 100 }, 2: { cellWidth: 58 }, 3: { cellWidth: 58 }, 4: { cellWidth: 58 }, 5: { cellWidth: 48 } },
    })
  }
  if (inClassReport) return
  if (report.lessons.length) {
    y = heading(doc, y, 'Lessons')
    y = table(doc, y, {
      head: [['Week', 'Day', 'Class date', 'Lesson', 'Completed']],
      body: report.lessons.map((l) => {
        const done = s.completed_lessons[l.id]
        return [l.week_number, l.day_number, l.date ? `${formatPlainDate(l.date)}${l.cancelled ? ' (cancelled)' : ''}` : '—', l.title, done ? `${formatDate(done.at, timezone)} ${COMPLETION_NOTES[done.source]}`.trim() : 'Not completed']
      }),
      columnStyles: { 0: { cellWidth: 36 }, 1: { cellWidth: 30 }, 2: { cellWidth: 72 }, 4: { cellWidth: 132 } },
      didParseCell: (d) => {
        if (d.section === 'body' && d.column.index === 4) d.cell.styles.textColor = d.cell.raw === 'Not completed' ? COLORS.muted : COLORS.primary
      },
    })
  }
  if (report.sessions.length) {
    y = heading(doc, y, 'Classes and events')
    table(doc, y, {
      head: [['Class or event', 'Place', 'Status']],
      body: report.sessions.map((x) => [attendanceSessionLabel(x), x.location, s.marks[x.key] ? ATTENDANCE_LABELS[s.marks[x.key]] : 'Not marked']),
      columnStyles: { 2: { cellWidth: 80 } },
      didParseCell: (d) => {
        if (d.section !== 'body' || d.column.index !== 2) return
        const status = s.marks[report.sessions[d.row.index].key]
        // Amber is too light for text, so late uses the darker warning tone.
        d.cell.styles.textColor = !status ? COLORS.muted : status === 'late' ? COLORS.warning : ATTENDANCE_COLORS[status]
        if (status) d.cell.styles.fontStyle = 'bold'
      },
    })
  }
}

function numberPages(doc: jsPDF) {
  const total = doc.getNumberOfPages()
  for (let page = 1; page <= total; page++) {
    doc.setPage(page)
    text(doc, `Page ${page} of ${total}`, pageWidth(doc) - MARGIN, pageHeight(doc) - 16, { size: 8, color: COLORS.muted, align: 'right' })
  }
}

export async function downloadStudentReportPdf(student: StudentDetail, options: ReportPdfOptions) {
  const doc = await createPdf('portrait')
  renderStudent(doc, student, options, false)
  numberPages(doc)
  doc.save(options.filename)
}

/** Completion and attendance side by side for every student, best completion first. */
function studentBars(doc: jsPDF, y: number, students: StudentDetail[]) {
  const half = (contentWidth(doc) - 130) / 2
  const columns = [MARGIN + 130, MARGIN + 130 + half]
  const labels = (top: number) => ['Completion', 'Attendance'].forEach((label, i) => text(doc, label, columns[i], top, { size: 7.5, bold: true, color: COLORS.muted }))
  labels(y)
  let top = y + 8
  for (const s of [...students].sort((a, b) => b.completion_percent - a.completion_percent)) {
    const next = ensure(doc, top, 18)
    if (next !== top) {
      labels(next + 6)
      top = next + 14
    }
    text(doc, fit(doc, s.student.name, 120, 8), MARGIN, top + 8, { size: 8 })
    ;[s.completion_percent, s.attendance.rate_percent].forEach((value, i) => {
      bar(doc, columns[i], top + 1, half - 52, 9, value, i ? COLORS.primary : COLORS.bright)
      text(doc, pct(value), columns[i] + half - 12, top + 8, { size: 8, align: 'right' })
    })
    top += 18
  }
  return top + 16
}

/** What the instructor taught and gave out, by name and date. */
function courseContent(doc: jsPDF, y: number, { report, timezone }: ReportPdfOptions) {
  const { dated, taught, note } = taughtLessons(report.lessons)
  let top = y
  if (report.lessons.length) {
    top = heading(doc, top, dated ? 'Lessons taught' : 'Lessons')
    top = table(doc, top, {
      head: [['Date', 'Week · day', 'Lesson']],
      body: taught.length
        ? taught.map((l) => [l.date ? formatPlainDate(l.date, { weekday: 'short' }) : '—', `W${l.week_number} · D${l.day_number}`, l.cancelled ? `${l.title} (class cancelled)` : l.title])
        : [[{ content: 'No class has taken place yet', colSpan: 3 }]],
      styles: { fontSize: 7.5, cellPadding: 3 },
      columnStyles: { 0: { cellWidth: 100 }, 1: { cellWidth: 60 } },
      didParseCell: (d) => {
        if (d.section === 'body' && taught[d.row.index]?.cancelled) d.cell.styles.textColor = COLORS.muted
      },
    })
    if (note) {
      text(doc, `${note}.`, MARGIN, top - 10, { size: 8, color: COLORS.muted })
      top += 8
    }
  }
  if (report.assignments.length) {
    top = heading(doc, top, 'Assignments given')
    top = table(doc, top, {
      head: [['Assignment', 'Week', 'Given', 'Due', 'Handed in', 'Graded']],
      body: report.assignments.map((a) => [
        a.title,
        a.week_number ?? '',
        formatDate(a.given_at, timezone),
        a.due_at ? formatDate(a.due_at, timezone) : 'No due date',
        `${report.students.filter((s) => handedIn(s.work[a.id])).length}/${report.students.length}`,
        `${report.students.filter((s) => s.work[a.id].state === 'graded').length}/${report.students.length}`,
      ]),
      styles: { fontSize: 7.5, cellPadding: 3 },
      columnStyles: { 1: { cellWidth: 34 }, 2: { cellWidth: 66 }, 3: { cellWidth: 66 }, 4: { cellWidth: 56 }, 5: { cellWidth: 44 } },
    })
  }
  return top
}

/** The class at a glance, then a report for every student. */
export async function downloadCourseReportPdf(options: ReportPdfOptions) {
  const { report, timezone, platformName } = options
  const doc = await createPdf('portrait')
  const active = report.students.filter((s) => s.is_active)
  const attention = active.filter((s) => reportFlags(s).length).length
  const completion = mean(active.map((s) => s.completion_percent))
  const grade = mean(active.map((s) => s.average_grade_percent))
  const attendance = mean(active.map((s) => s.attendance.rate_percent))
  let y = banner(doc, report.course_title, [
    `${platformName} · Class report`,
    `${report.lessons.length} lessons · ${report.assignments.length} assignments · ${report.sessions.length} classes and events`,
    `Generated ${formatDateTime(new Date().toISOString(), timezone)} (${timezone})`,
  ])
  y = tiles(doc, y, [
    { label: 'Students', value: String(active.length), note: `${attention} need attention` },
    { label: 'Completion', value: pct(completion), note: 'Class average', percent: completion },
    { label: 'Average grade', value: pct(grade), note: 'Returned grades', percent: grade },
    { label: 'Attendance', value: pct(attendance), note: 'Class average', percent: attendance },
  ])
  y = courseContent(doc, y, options)
  if (report.students.length) {
    y = heading(doc, y, 'Students at a glance', 50)
    y = studentBars(doc, y, report.students)
    y = heading(doc, y, 'Overview')
    y = table(doc, y, {
      head: [['Student', 'Lessons', 'Graded', 'Missing', 'Late', 'Avg. grade', 'Needs attention']],
      body: report.students.map((s) => [
        s.is_active ? s.student.name : `${s.student.name} (deactivated)`,
        `${s.lessons_completed}/${s.lessons_total}`,
        `${s.assignments_completed}/${s.assignments_total}`,
        s.assignments_missing,
        s.assignments_late,
        pct(s.average_grade_percent),
        reportFlags(s).join(', '),
      ]),
      styles: { fontSize: 7.5 },
      columnStyles: { 0: { cellWidth: 110 }, 6: { cellWidth: 130 } },
    })
  }
  const weeks = lessonsByWeek(report.lessons)
  if (weeks.length && report.students.length) {
    y = heading(doc, y, 'Lessons completed by week')
    const shares = report.students.map((s) => weeks.map(([, lessons]) => lessons.filter((l) => s.completed_lessons[l.id]).length / lessons.length))
    table(doc, y, {
      head: [['Student', ...weeks.map(([n]) => `W${n}`)]],
      body: report.students.map((s) => [s.student.name, ...weeks.map(([, lessons]) => `${lessons.filter((l) => s.completed_lessons[l.id]).length}/${lessons.length}`)]),
      styles: { fontSize: 7, cellPadding: 3, lineColor: COLORS.white, lineWidth: 1 },
      alternateRowStyles: {},
      columnStyles: { 0: { cellWidth: 100 } },
      horizontalPageBreak: true,
      horizontalPageBreakRepeat: 0,
      // Darker orange means more of the week completed; the figures stay readable either way.
      didParseCell: (d) => {
        if (d.section !== 'body' || d.column.index === 0) return
        const share = shares[d.row.index][d.column.index - 1]
        const mix = (from: number, to: number) => Math.round(from + (to - from) * share)
        d.cell.styles.fillColor = [mix(253, 196), mix(238, 88), mix(223, 12)]
        d.cell.styles.textColor = share > 0.55 ? COLORS.white : COLORS.ink
        d.cell.styles.halign = 'center'
      },
    })
  }
  for (const s of report.students) {
    doc.addPage()
    renderStudent(doc, s, options, true)
  }
  numberPages(doc)
  doc.save(options.filename)
}
