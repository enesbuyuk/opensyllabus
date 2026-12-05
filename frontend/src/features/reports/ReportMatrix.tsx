import { ClipboardList } from 'lucide-react'
import type * as React from 'react'
import { Link } from 'react-router'
import { EmptyState } from '@/components/page'
import { Tooltip } from '@/components/ui/tooltip'
import { ATTENDANCE_LABELS, ATTENDANCE_STYLE, attendanceSessionLabel, attendanceSessionShort, lessonsByWeek, STATE_LABELS } from '@/lib/labels'
import { cn, formatScore } from '@/lib/utils'
import type { CourseReport, ReportWork, StudentDetail } from '@/types/api'

export type MatrixKind = 'assignments' | 'lessons' | 'attendance'

interface Column {
  key: string
  label: string
  title: string
  cell: (s: StudentDetail) => { text: React.ReactNode; hint: string; className?: string }
}

function workText(w: ReportWork) {
  if (w.score != null && (w.state === 'graded' || !w.released)) return <span className={cn(!w.released && 'italic opacity-70')}>{formatScore(w.score)}</span>
  return w.state === 'not_started' ? '—' : STATE_LABELS[w.state]
}

function columnsFor(report: CourseReport, kind: MatrixKind): Column[] {
  if (kind === 'assignments')
    return report.assignments.map((a) => ({
      key: a.id,
      label: a.week_number ? `W${a.week_number} · ${a.title}` : a.title,
      title: `${a.title} (out of ${a.max_grade})`,
      cell: (s) => {
        const w = s.work[a.id]
        return {
          text: workText(w),
          hint: `${STATE_LABELS[w.state]}${w.is_late ? ' · late' : ''}${w.score != null && !w.released ? ' · not returned' : ''}`,
          className: w.state === 'missing' ? 'bg-destructive/10 text-destructive' : w.is_late ? 'text-warning' : undefined,
        }
      },
    }))
  if (kind === 'lessons')
    return lessonsByWeek(report.lessons).map(([n, lessons]) => ({
      key: String(n),
      label: `W${n}`,
      title: `Week ${n}`,
      cell: (s) => {
        const open = lessons.filter((l) => !s.completed_lessons[l.id])
        return {
          text: `${lessons.length - open.length}/${lessons.length}`,
          hint: open.length ? `Not completed: ${open.map((l) => l.title).join(', ')}` : 'All lessons completed',
          className: open.length ? undefined : 'bg-success/10 text-success',
        }
      },
    }))
  return report.sessions.map((x) => ({
    key: x.key,
    label: `${attendanceSessionShort(x)}${x.date ? ` · ${x.date.slice(8, 10)}.${x.date.slice(5, 7)}` : ''}`,
    title: attendanceSessionLabel(x),
    cell: (s) => {
      const v = s.marks[x.key]
      return { text: v ? ATTENDANCE_LABELS[v][0] : '·', hint: v ? ATTENDANCE_LABELS[v] : 'Not marked', className: v ? cn('font-semibold', ATTENDANCE_STYLE[v]) : 'text-muted-foreground' }
    },
  }))
}

const EMPTY: Record<MatrixKind, string> = { assignments: 'No published assignments', lessons: 'No published lessons', attendance: 'No classes yet' }

/** Every student against every assignment, lesson week or class. */
export function ReportMatrix({ report, kind, students, studentLink }: { report: CourseReport; kind: MatrixKind; students: StudentDetail[]; studentLink: (id: string) => string }) {
  const columns = columnsFor(report, kind)
  if (!columns.length) return <EmptyState icon={ClipboardList} title={EMPTY[kind]} />
  return (
    <div className="overflow-x-auto rounded-xl border bg-card">
      <table className="w-full border-separate border-spacing-0 text-sm">
        <thead>
          <tr>
            <th className="sticky left-0 z-10 min-w-44 border-b bg-card px-4 py-2 text-left align-bottom text-xs font-medium text-muted-foreground">Student</th>
            {columns.map((c) => (
              <th key={c.key} title={c.title} className={cn('border-b border-l px-2 py-2 text-center align-bottom text-xs font-medium text-muted-foreground', kind === 'assignments' ? 'min-w-28' : 'min-w-14')}>
                <span className="line-clamp-2">{c.label}</span>
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {students.map((s) => (
            <tr key={s.student.id} className="hover:bg-muted/30">
              <td className="sticky left-0 z-10 border-b bg-card px-4 py-2">
                <Link to={studentLink(s.student.id)} className="font-medium hover:underline">
                  {s.student.name}
                </Link>
              </td>
              {columns.map((c) => {
                const cell = c.cell(s)
                return (
                  <td key={c.key} className="border-b border-l p-0 text-center text-xs tabular-nums">
                    <Tooltip content={cell.hint}>
                      <div tabIndex={0} aria-label={`${s.student.name}, ${c.title}: ${cell.hint}`} className={cn('px-2 py-2', cell.className)}>
                        {cell.text}
                      </div>
                    </Tooltip>
                  </td>
                )
              })}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}
