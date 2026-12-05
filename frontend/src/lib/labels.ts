import type { ActivityCategory, AssignmentKind, AttendanceSession, AttendanceStatus, CalendarEntry, CompletionSource, Recurrence, RecurrenceFreq, ReportLesson, ReportWork, ResourceKind, StudentAssignmentState, StudentReport, SubmissionStatus } from '@/types/api'
import { formatPlainDate } from './utils'

export const ASSIGNMENT_KIND_LABELS: Record<AssignmentKind, string> = {
  written: 'Written assignment',
  file_upload: 'File upload',
  code: 'Code submission',
  lab_report: 'Laboratory report',
  research: 'Research task',
  repository: 'Repository URL',
  mixed: 'Mixed submission',
}

export const STATE_LABELS: Record<StudentAssignmentState | 'missing', string> = {
  not_started: 'Not Started',
  draft: 'Draft',
  submitted: 'Submitted',
  late: 'Late',
  under_review: 'Under Review',
  graded: 'Graded',
  revision_requested: 'Revision Requested',
  missing: 'Missing',
}

export const SUBMISSION_STATUS_LABELS: Record<SubmissionStatus, string> = {
  not_started: 'Not Started',
  draft: 'Draft',
  submitted: 'Submitted',
  under_review: 'Under Review',
  graded: 'Graded',
  revision_requested: 'Revision Requested',
}

export const RESOURCE_KIND_LABELS: Record<ResourceKind, string> = {
  pdf: 'PDF',
  image: 'Image',
  markdown: 'Notes',
  code: 'Code example',
  link: 'External link',
  video: 'Video',
  datasheet: 'Datasheet',
  lab: 'Lab instructions',
}

export const LATE_POLICY_LABELS = {
  accept: 'Accept late submissions',
  penalty: 'Accept with penalty',
  reject: 'Do not accept late submissions',
} as const

export const CALENDAR_KIND_LABELS: Record<CalendarEntry['kind'], string> = {
  session: 'Session',
  lab: 'Laboratory',
  milestone: 'Milestone',
  other: 'Event',
  deadline: 'Deadline',
  course_start: 'Course start',
  course_end: 'Course end',
  week_start: 'Week start',
  class: 'Class',
}

export const LAB_REPORT_SECTIONS: { key: keyof import('@/types/api').LabReport; label: string; hint: string; required?: boolean; rows: number }[] = [
  { key: 'experiment_title', label: 'Experiment title', hint: 'A concise, descriptive title.', required: true, rows: 1 },
  { key: 'objective', label: 'Objective', hint: 'What the experiment sets out to determine or verify.', required: true, rows: 3 },
  { key: 'equipment', label: 'Equipment and components', hint: 'Instruments, components and values (e.g. 1 kΩ resistor, DMM).', rows: 4 },
  { key: 'setup', label: 'Circuit diagram or setup', hint: 'Describe the setup; attach schematics or photos below.', rows: 4 },
  { key: 'procedure', label: 'Experimental procedure', hint: 'Numbered steps someone else could reproduce.', required: true, rows: 6 },
  { key: 'measurements', label: 'Measurements', hint: 'Tables of measured values (Markdown tables work). Attach raw CSV files.', rows: 6 },
  { key: 'observations', label: 'Observations', hint: 'What you noticed during the experiment.', rows: 4 },
  { key: 'results', label: 'Results', hint: 'Processed data, calculated values and plots.', required: true, rows: 5 },
  { key: 'discussion', label: 'Discussion', hint: 'Interpretation, sources of error and comparison with theory.', rows: 5 },
  { key: 'conclusion', label: 'Conclusion', hint: 'The main takeaway in a few sentences.', required: true, rows: 3 },
]

export function emptyLabReport() {
  return Object.fromEntries(LAB_REPORT_SECTIONS.map((s) => [s.key, ''])) as unknown as import('@/types/api').LabReport
}

export const WEEKDAYS = [
  { n: 1, short: 'Mon', long: 'Monday', letter: 'M' },
  { n: 2, short: 'Tue', long: 'Tuesday', letter: 'T' },
  { n: 3, short: 'Wed', long: 'Wednesday', letter: 'W' },
  { n: 4, short: 'Thu', long: 'Thursday', letter: 'T' },
  { n: 5, short: 'Fri', long: 'Friday', letter: 'F' },
  { n: 6, short: 'Sat', long: 'Saturday', letter: 'S' },
  { n: 7, short: 'Sun', long: 'Sunday', letter: 'S' },
]

export const FREQ_UNIT: Record<RecurrenceFreq, [string, string]> = { daily: ['day', 'days'], weekly: ['week', 'weeks'], monthly: ['month', 'months'] }

/** "Every 2 weeks on Mon, Wed, 4 times" */
export function describeRecurrence(r: Recurrence) {
  const [one, many] = FREQ_UNIT[r.freq]
  let text = r.interval === 1 ? `Every ${one}` : `Every ${r.interval} ${many}`
  if (r.freq === 'weekly' && r.weekdays.length) text += ` on ${r.weekdays.map((d) => WEEKDAYS[d - 1].short).join(', ')}`
  if (r.until) text += `, until ${formatPlainDate(r.until)}`
  if (r.count) text += `, ${r.count} ${r.count === 1 ? 'time' : 'times'}`
  return text
}

export const ATTENDANCE_LABELS: Record<AttendanceStatus, string> = {
  present: 'Present',
  late: 'Late',
  absent: 'Absent',
  excused: 'Excused',
}

export const ATTENDANCE_STYLE: Record<AttendanceStatus, string> = {
  present: 'border-success/40 bg-success/15 text-success',
  late: 'border-warning/40 bg-warning/15 text-warning',
  absent: 'border-destructive/40 bg-destructive/15 text-destructive',
  excused: 'border-info/40 bg-info/15 text-info',
}

export function attendanceSessionLabel(s: AttendanceSession) {
  const when = s.date ? formatPlainDate(s.date, { weekday: 'short' }) : `Day ${s.day_number}`
  return s.kind === 'event' ? `${s.title} · ${when}` : `Week ${s.week_number} · ${when}`
}

/** Short column heading for a session in attendance grids. */
export function attendanceSessionShort(s: AttendanceSession) {
  if (s.kind === 'event') return s.title && s.title.length > 10 ? `${s.title.slice(0, 9)}…` : (s.title ?? 'Event')
  return `W${s.week_number}`
}

/** Activity log filters: an action prefix per area. */
export const AUDIT_CATEGORIES: { value: string; label: string }[] = [
  { value: '', label: 'All activity' },
  { value: 'auth', label: 'Sign-ins and passwords' },
  { value: 'attendance', label: 'Attendance' },
  { value: 'calendar', label: 'Calendar events' },
  { value: 'meeting_note', label: 'Meeting notes' },
  { value: 'course', label: 'Courses and enrollment' },
  { value: 'week', label: 'Weeks' },
  { value: 'lesson', label: 'Lessons' },
  { value: 'assignment', label: 'Assignments' },
  { value: 'submission', label: 'Submissions' },
  { value: 'group', label: 'Groups' },
  { value: 'resource', label: 'Resources' },
  { value: 'announcement', label: 'Announcements' },
  { value: 'user', label: 'Users' },
  { value: 'settings', label: 'Settings' },
]

/** "attendance.mark" -> "Attendance · mark" */
export function auditActionLabel(action: string) {
  const [area, ...rest] = action.split('.')
  const name = AUDIT_CATEGORIES.find((c) => c.value === area)?.label ?? area
  return rest.length ? `${name} · ${rest.join('.').replaceAll('_', ' ')}` : name
}

/** Key/value pairs of an audit entry's JSON details, skipping empty values. */
export function auditDetails(details: string): [string, string][] {
  let parsed: unknown
  try {
    parsed = JSON.parse(details)
  } catch {
    return details ? [['details', details]] : []
  }
  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return parsed == null ? [] : [['details', JSON.stringify(parsed)]]
  return Object.entries(parsed as Record<string, unknown>)
    .filter(([, v]) => v !== null && v !== undefined && v !== '')
    .map(([k, v]) => [k.replaceAll('_', ' '), typeof v === 'object' ? JSON.stringify(v) : String(v)])
}

/** Limits behind the "needs attention" flags on student reports. */
export const REPORT_LIMITS = { attendance: 70, grade: 50, inactiveDays: 14 }

/** Why a student needs the instructor's attention; empty when nothing stands out. */
export function reportFlags(s: StudentReport, now = Date.now()): string[] {
  if (!s.is_active) return []
  const flags: string[] = []
  if (s.assignments_missing > 0) flags.push(`${s.assignments_missing} missing`)
  if (s.attendance.rate_percent != null && s.attendance.rate_percent < REPORT_LIMITS.attendance) flags.push('Low attendance')
  if (s.average_grade_percent != null && s.average_grade_percent < REPORT_LIMITS.grade) flags.push('Low grades')
  if (!s.last_login_at) flags.push('Never signed in')
  else if (now - new Date(s.last_login_at).getTime() > REPORT_LIMITS.inactiveDays * 864e5) flags.push('Not seen lately')
  return flags
}

/** Lessons of a report grouped by course week, in week order. */
export function lessonsByWeek(lessons: ReportLesson[]): [number, ReportLesson[]][] {
  const weeks = new Map<number, ReportLesson[]>()
  for (const l of lessons) weeks.set(l.week_number, [...(weeks.get(l.week_number) ?? []), l])
  return [...weeks.entries()].sort((a, b) => a[0] - b[0])
}

/** How a completion was recorded, when it was not the student's own doing. */
export const COMPLETION_NOTES: Record<CompletionSource, string> = {
  student: '',
  instructor: 'by instructor',
  attendance: 'from attendance',
}

export const ACTIVITY_LABELS: Record<ActivityCategory, string> = {
  dashboard: 'Dashboard',
  courses: 'Courses',
  curriculum: 'Curriculum and weeks',
  lessons: 'Lessons',
  assignments: 'Assignments',
  calendar: 'Calendar',
  meeting_notes: 'Meeting notes',
  resources: 'Resources',
  announcements: 'Announcements',
  progress: 'Progress',
  settings: 'Settings',
}

/** Time on pages, rounded; always shown as approximate. */
export function formatActiveTime(seconds: number) {
  if (!seconds) return '0 min'
  if (seconds < 60) return '<1 min'
  const minutes = Math.round(seconds / 60)
  return minutes < 60 ? `≈ ${minutes} min` : `≈ ${Math.floor(minutes / 60)} h ${minutes % 60} min`
}

const byDate = (a: ReportLesson, b: ReportLesson) => (a.starts_at ?? '').localeCompare(b.starts_at ?? '') || a.week_number - b.week_number || a.day_number - b.day_number

/**
 * Lessons whose class date has come (cancelled ones included, marked as such) and how many are still
 * ahead. Without any class dates every lesson is listed.
 */
export function taughtLessons(lessons: ReportLesson[], now = new Date().toISOString()) {
  const dated = lessons.some((l) => l.starts_at)
  const taught = dated ? lessons.filter((l) => l.starts_at && l.starts_at <= now).sort(byDate) : lessons
  const upcoming = dated ? lessons.filter((l) => l.starts_at && l.starts_at > now && !l.cancelled).length : 0
  const unscheduled = dated ? lessons.filter((l) => !l.starts_at).length : 0
  const notes = [
    upcoming && `${upcoming} more ${upcoming === 1 ? 'lesson' : 'lessons'} still ahead`,
    unscheduled && `${unscheduled} without a class day in the schedule`,
  ].filter(Boolean)
  return { dated, taught, note: notes.join(' · ') }
}

/** Whether the student has handed the assignment in. */
export const handedIn = (w: ReportWork) => !['not_started', 'draft', 'missing'].includes(w.state)
