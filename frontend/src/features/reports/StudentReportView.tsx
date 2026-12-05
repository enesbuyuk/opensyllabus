import { useMutation, useQueryClient } from '@tanstack/react-query'
import { BookOpen, CalendarCheck, Star, TrendingUp } from 'lucide-react'
import type * as React from 'react'
import { Link } from 'react-router'
import { toast } from 'sonner'
import { curriculumApi } from '@/api/endpoints'
import { StatCard } from '@/components/page'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { errorMessage } from '@/lib/errors'
import { ATTENDANCE_LABELS, ATTENDANCE_STYLE, attendanceSessionLabel, COMPLETION_NOTES, lessonsByWeek, reportFlags, STATE_LABELS } from '@/lib/labels'
import { cn, formatDate, formatDateTime, formatPlainDate, formatScore } from '@/lib/utils'
import type { CourseReport, StudentDetail } from '@/types/api'

const pct = (v: number | null) => (v != null ? `${v}%` : '—')

function Block({ title, description, empty, children }: { title: string; description: string; empty?: string; children: React.ReactNode }) {
  return (
    <Card>
      <CardHeader>
        <CardTitle>{title}</CardTitle>
        <CardDescription>{description}</CardDescription>
      </CardHeader>
      <CardContent className="px-0">{empty ? <p className="px-5 text-sm text-muted-foreground">{empty}</p> : children}</CardContent>
    </Card>
  )
}

/** Lets the instructor record or remove a completion. Attendance completions follow the attendance page. */
function CompletionToggle({ courseId, studentId, lessonId, title, done }: { courseId: string; studentId: string; lessonId: string; title: string; done: boolean }) {
  const qc = useQueryClient()
  const save = useMutation({
    mutationFn: async () => {
      if (done) await curriculumApi.uncompleteForStudent(courseId, studentId, lessonId)
      else await curriculumApi.completeForStudent(courseId, studentId, lessonId)
    },
    onSuccess: async () => {
      for (const key of ['progress', 'gradebook', 'analytics', 'dashboard']) qc.invalidateQueries({ queryKey: [key] })
      await qc.invalidateQueries({ queryKey: ['report', courseId] })
      toast.success(done ? 'Completion removed' : 'Marked as completed')
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
  return (
    <Button variant={done ? 'ghost' : 'outline'} size="sm" onClick={() => save.mutate()} loading={save.isPending} aria-label={`${done ? 'Remove completion' : 'Mark completed'}: ${title}`}>
      {done ? 'Undo' : 'Mark completed'}
    </Button>
  )
}

/** Everything recorded about one student in a course. */
export function StudentReportView({ report, student: s, timezone }: { report: CourseReport; student: StudentDetail; timezone: string }) {
  const a = s.attendance
  const flags = reportFlags(s)
  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
        <span>{s.student.email}</span>
        <span>· Last sign-in: {s.last_login_at ? formatDateTime(s.last_login_at, timezone) : 'never'}</span>
        {!s.is_active && <Badge variant="secondary">Deactivated</Badge>}
        {flags.map((f) => (
          <Badge key={f} variant="warning">
            {f}
          </Badge>
        ))}
      </div>
      <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
        <StatCard label="Completion" value={pct(s.completion_percent)} icon={TrendingUp} hint={`${s.assignments_completed}/${s.assignments_total} assignments graded`} />
        <StatCard label="Lessons" value={`${s.lessons_completed}/${s.lessons_total}`} icon={BookOpen} hint={`${pct(s.lesson_percent)} completed`} />
        <StatCard label="Average grade" value={pct(s.average_grade_percent)} icon={Star} hint={`${s.assignments_missing} missing · ${s.assignments_late} late`} />
        <StatCard label="Attendance" value={pct(a.rate_percent)} icon={CalendarCheck} hint={`${a.present} present · ${a.late} late · ${a.absent} absent · ${a.excused} excused`} />
      </div>

      <Block title="Assignments" description="Status, score and returned feedback" empty={report.assignments.length ? undefined : 'No published assignments.'}>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead className="pl-5">Assignment</TableHead>
              <TableHead>Given</TableHead>
              <TableHead>Due</TableHead>
              <TableHead>Status</TableHead>
              <TableHead className="pr-5 text-right">Score</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {report.assignments.map((x) => {
              const w = s.work[x.id]
              return (
                <TableRow key={x.id}>
                  <TableCell className="pl-5">
                    <Link to={`/assignments/${x.id}`} className="font-medium hover:underline">
                      {x.week_number ? <span className="text-muted-foreground">W{x.week_number} · </span> : null}
                      {x.title}
                    </Link>
                    {w.feedback.map((f, i) => (
                      <p key={i} className="mt-1 max-w-xl text-xs whitespace-pre-wrap text-muted-foreground">
                        {f}
                      </p>
                    ))}
                  </TableCell>
                  <TableCell className="whitespace-nowrap text-muted-foreground">{formatDate(x.given_at, timezone)}</TableCell>
                  <TableCell className="whitespace-nowrap text-muted-foreground">{x.due_at ? formatDate(x.due_at, timezone) : '—'}</TableCell>
                  <TableCell>
                    <span className="flex flex-wrap gap-1">
                      <Badge variant={w.state === 'missing' ? 'destructive' : w.state === 'graded' ? 'success' : 'secondary'}>{STATE_LABELS[w.state]}</Badge>
                      {w.is_late && w.state !== 'late' && <Badge variant="warning">Late</Badge>}
                    </span>
                    {w.submitted_at && <div className="mt-1 text-xs whitespace-nowrap text-muted-foreground">Submitted {formatDateTime(w.submitted_at, timezone)}</div>}
                  </TableCell>
                  <TableCell className="pr-5 text-right whitespace-nowrap tabular-nums">
                    {formatScore(w.score, w.score != null ? x.max_grade : undefined)}
                    {w.score != null && !w.released && <div className="text-xs text-muted-foreground">not returned</div>}
                  </TableCell>
                </TableRow>
              )
            })}
          </TableBody>
        </Table>
      </Block>

      <Block title="Lessons" description="Completion of every published lesson, by week. You can mark lessons completed for this student." empty={report.lessons.length ? undefined : 'No published lessons.'}>
        <div className="divide-y">
          {lessonsByWeek(report.lessons).map(([week, lessons]) => (
            <div key={week} className="grid gap-2 px-5 py-3 sm:grid-cols-[7rem_1fr]">
              <div className="text-sm font-medium">
                Week {week}
                <span className="block text-xs font-normal text-muted-foreground">
                  {lessons.filter((l) => s.completed_lessons[l.id]).length}/{lessons.length} completed
                </span>
              </div>
              <ul className="space-y-1">
                {lessons.map((l) => {
                  const done = s.completed_lessons[l.id]
                  return (
                    <li key={l.id} className="flex min-h-8 flex-wrap items-center justify-between gap-x-3 gap-y-1 text-sm">
                      <Link to={`/lessons/${l.id}`} className="min-w-0 flex-1 truncate hover:underline">
                        {l.title}
                        {l.date && <span className="text-xs text-muted-foreground"> · {formatPlainDate(l.date)}{l.cancelled ? ' (class cancelled)' : ''}</span>}
                      </Link>
                      <span className={cn('text-xs', done ? 'text-success' : 'text-muted-foreground')}>
                        {done ? `Completed ${formatDate(done.at, timezone)} ${COMPLETION_NOTES[done.source]}` : 'Not completed'}
                      </span>
                      <span className="flex w-32 justify-end">
                        {done?.source !== 'attendance' && <CompletionToggle courseId={report.course_id} studentId={s.student.id} lessonId={l.id} title={l.title} done={!!done} />}
                      </span>
                    </li>
                  )
                })}
              </ul>
            </div>
          ))}
        </div>
      </Block>

      <Block title="Attendance" description="Classes and events so far" empty={report.sessions.length ? undefined : 'No classes yet.'}>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead className="pl-5">Class or event</TableHead>
              <TableHead>Place</TableHead>
              <TableHead className="pr-5 text-right">Status</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {report.sessions.map((x) => {
              const v = s.marks[x.key]
              return (
                <TableRow key={x.key}>
                  <TableCell className="pl-5">{attendanceSessionLabel(x)}</TableCell>
                  <TableCell className="text-muted-foreground">{x.location || '—'}</TableCell>
                  <TableCell className="pr-5 text-right">
                    {v ? <span className={cn('rounded border px-2 py-0.5 text-xs font-medium', ATTENDANCE_STYLE[v])}>{ATTENDANCE_LABELS[v]}</span> : <span className="text-xs text-muted-foreground">Not marked</span>}
                  </TableCell>
                </TableRow>
              )
            })}
          </TableBody>
        </Table>
      </Block>
    </div>
  )
}
