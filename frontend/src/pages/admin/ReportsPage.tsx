import { useQuery } from '@tanstack/react-query'
import { AlertTriangle, ArrowDown, ArrowUp, CalendarCheck, ClipboardCheck, ClipboardList, Download, FileText, Search, TrendingUp, Users } from 'lucide-react'
import * as React from 'react'
import { Link, useSearchParams } from 'react-router'
import { toast } from 'sonner'
import { coursesApi } from '@/api/endpoints'
import { CourseSelect } from '@/components/course-select'
import { EmptyState, ErrorState, PageHeader, PageSkeleton, StatCard } from '@/components/page'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input, NativeSelect } from '@/components/ui/input'
import { Progress } from '@/components/ui/misc'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { Tabs, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { CourseContent } from '@/features/reports/CourseContent'
import { ActivityOverview, StudentActivityView } from '@/features/reports/ActivityViews'
import { ReportMatrix, type MatrixKind } from '@/features/reports/ReportMatrix'
import { StudentReportView } from '@/features/reports/StudentReportView'
import { usePlatformSettings, useSelectedCourse } from '@/hooks/queries'
import { useAuth } from '@/lib/auth'
import { useBreadcrumbs } from '@/lib/breadcrumbs'
import { errorMessage } from '@/lib/errors'
import { REPORT_LIMITS, reportFlags } from '@/lib/labels'
import { cn, relativeTime, todayIn } from '@/lib/utils'
import type { StudentReport } from '@/types/api'

type SortKey = 'name' | 'completion' | 'graded' | 'missing' | 'grade' | 'attendance' | 'seen'

const SORT_VALUE: Record<SortKey, (s: StudentReport) => string | number | null> = {
  name: (s) => s.student.name.toLocaleLowerCase(),
  completion: (s) => s.completion_percent,
  graded: (s) => s.assignments_completed,
  missing: (s) => s.assignments_missing,
  grade: (s) => s.average_grade_percent,
  attendance: (s) => s.attendance.rate_percent,
  // Never signed in sorts as the oldest.
  seen: (s) => s.last_login_at ?? '',
}

const COLUMNS: { key: SortKey; label: string; numeric?: boolean }[] = [
  { key: 'name', label: 'Student' },
  { key: 'completion', label: 'Completion' },
  { key: 'graded', label: 'Assignments', numeric: true },
  { key: 'missing', label: 'Missing', numeric: true },
  { key: 'grade', label: 'Avg. grade', numeric: true },
  { key: 'attendance', label: 'Attendance', numeric: true },
  { key: 'seen', label: 'Last sign-in' },
]

const average = (xs: (number | null)[]) => {
  const known = xs.filter((x): x is number => x != null)
  return known.length ? `${Math.round((known.reduce((a, b) => a + b, 0) / known.length) * 10) / 10}%` : '—'
}

/** Rows without a value stay at the bottom in both directions. */
function compare(a: StudentReport, b: StudentReport, key: SortKey, dir: 1 | -1) {
  const x = SORT_VALUE[key](a)
  const y = SORT_VALUE[key](b)
  if (x === y) return a.student.name.localeCompare(b.student.name)
  if (x == null) return 1
  if (y == null) return -1
  return (typeof x === 'string' ? x.localeCompare(y as string) : x - (y as number)) * dir
}

export function ReportsPage() {
  useBreadcrumbs([{ label: 'Student Reports' }])
  const { courses, course, select } = useSelectedCourse()
  const { timezone } = useAuth()
  const settings = usePlatformSettings()
  const [params, setParams] = useSearchParams()
  const [exporting, setExporting] = React.useState(false)
  const [view, setView] = React.useState<'all' | 'attention' | 'activity' | MatrixKind>('all')
  const [search, setSearch] = React.useState('')
  const [sort, setSort] = React.useState<{ key: SortKey; dir: 1 | -1 }>({ key: 'name', dir: 1 })
  const q = useQuery({ queryKey: ['report', course?.id], queryFn: () => coursesApi.report(course!.id), enabled: !!course })

  if (courses.isLoading || q.isLoading) return <PageSkeleton rows={1} />
  if (!course) return <EmptyState icon={ClipboardList} title="No courses" />
  if (q.error || !q.data) return <ErrorState error={q.error} onRetry={() => q.refetch()} />

  const report = q.data
  const all = report.students
  const student = all.find((s) => s.student.id === params.get('student'))
  const studentLink = (id: string) => `/admin/reports?course=${course.id}&student=${id}`
  const selectStudent = (id: string) =>
    setParams((p) => {
      const next = new URLSearchParams(p)
      next.set('course', course.id)
      if (id) next.set('student', id)
      else next.delete('student')
      return next
    })
  const exportPdf = async () => {
    setExporting(true)
    try {
      const pdf = await import('@/lib/report-pdf')
      const who = student ? student.student.name.replace(/[^\p{L}\p{N}]+/gu, '-') : 'all-students'
      const options = { report, timezone, platformName: settings.data?.platform_name ?? 'OpenSyllabus', filename: `report-${who}-${todayIn(timezone)}.pdf` }
      if (student) await pdf.downloadStudentReportPdf(student, options)
      else await pdf.downloadCourseReportPdf(options)
    } catch (e) {
      toast.error(errorMessage(e))
    } finally {
      setExporting(false)
    }
  }
  const active = all.filter((s) => s.is_active)
  const flags = new Map(all.map((s) => [s.student.id, reportFlags(s)]))
  const needle = search.trim().toLocaleLowerCase()
  const rows = all
    .filter((s) => view !== 'attention' || flags.get(s.student.id)!.length > 0)
    .filter((s) => !needle || `${s.student.name} ${s.student.email}`.toLocaleLowerCase().includes(needle))
    .sort((a, b) => compare(a, b, sort.key, sort.dir))
  const attention = active.filter((s) => flags.get(s.student.id)!.length > 0).length
  const awaiting = all.reduce((n, s) => n + s.assignments_awaiting_review, 0)
  const toggle = (key: SortKey) => setSort((s) => (s.key === key ? { key, dir: s.dir === 1 ? -1 : 1 } : { key, dir: key === 'missing' ? -1 : 1 }))

  return (
    <div className="space-y-6">
      <PageHeader
        eyebrow={course.title}
        title={student ? student.student.name : 'Student Reports'}
        description={
          student
            ? 'Lessons, assignments and attendance of one student. The PDF leaves out grades that were not returned.'
            : `How every student is doing. Flagged: missing work, attendance under ${REPORT_LIMITS.attendance}%, average grade under ${REPORT_LIMITS.grade}%, or no sign-in for ${REPORT_LIMITS.inactiveDays} days.`
        }
        actions={
          <>
            <CourseSelect
              courses={courses.data ?? []}
              value={course.id}
              onChange={(id) => {
                select(id)
                setView('all')
              }}
            />
            <NativeSelect value={student?.student.id ?? ''} onChange={(e) => selectStudent(e.target.value)} className="w-full sm:w-52" aria-label="Student">
              <option value="">All students</option>
              {all.map((s) => (
                <option key={s.student.id} value={s.student.id}>
                  {s.student.name}
                </option>
              ))}
            </NativeSelect>
            {!student && (
              <Button asChild variant="outline">
                <a href={`/api/v1/courses/${course.id}/report.csv`} download>
                  <Download /> CSV
                </a>
              </Button>
            )}
            <Button onClick={exportPdf} loading={exporting} disabled={!all.length}>
              <FileText /> Download PDF
            </Button>
          </>
        }
      />

      {student ? (
        <>
          <StudentReportView report={report} student={student} timezone={timezone} />
          <StudentActivityView courseId={course.id} studentId={student.student.id} timezone={timezone} />
        </>
      ) : (
        <>
      <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
        <StatCard label="Need attention" value={attention} icon={AlertTriangle} tone={attention ? 'warning' : 'success'} hint={`of ${active.length} active students`} />
        <StatCard label="Average completion" value={average(active.map((s) => s.completion_percent))} icon={TrendingUp} hint={`Average grade ${average(active.map((s) => s.average_grade_percent))}`} />
        <StatCard label="Average attendance" value={average(active.map((s) => s.attendance.rate_percent))} icon={CalendarCheck} hint="Students with marked classes" />
        <StatCard label="Awaiting review" value={awaiting} icon={ClipboardCheck} hint={<Link to="/admin/reviews" className="hover:underline">Open submission reviews</Link>} />
      </div>

      <CourseContent report={report} timezone={timezone} />

      {all.length === 0 ? (
        <EmptyState icon={Users} title="No students enrolled" description="Reports appear once students are enrolled in this course." />
      ) : (
        <div className="space-y-3">
          <div className="flex flex-col gap-3 xl:flex-row xl:items-center xl:justify-between">
            <Tabs value={view} onValueChange={(v) => setView(v as 'all' | 'attention' | 'activity' | MatrixKind)}>
              <TabsList variant="segmented" className="max-w-full overflow-x-auto">
                <TabsTrigger value="all">All students ({all.length})</TabsTrigger>
                <TabsTrigger value="attention">Need attention ({attention})</TabsTrigger>
                <TabsTrigger value="assignments">Assignments</TabsTrigger>
                <TabsTrigger value="lessons">Lessons</TabsTrigger>
                <TabsTrigger value="attendance">Attendance</TabsTrigger>
                <TabsTrigger value="activity">Activity</TabsTrigger>
              </TabsList>
            </Tabs>
            <div className="relative sm:w-64">
              <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
              <Input value={search} onChange={(e) => setSearch(e.target.value)} placeholder="Search students" aria-label="Search students" className="pl-9" />
            </div>
          </div>

          {rows.length === 0 ? (
            <EmptyState icon={Users} title={needle ? 'No matching students' : 'Nobody needs attention'} />
          ) : view === 'activity' ? (
            <ActivityOverview courseId={course.id} students={rows} studentLink={studentLink} timezone={timezone} />
          ) : view !== 'all' && view !== 'attention' ? (
            <ReportMatrix report={report} kind={view} students={rows} studentLink={studentLink} />
          ) : (
            <div className="rounded-xl border bg-card">
              <Table>
                <TableHeader>
                  <TableRow>
                    {COLUMNS.map((c) => (
                      <TableHead key={c.key} aria-sort={sort.key === c.key ? (sort.dir === 1 ? 'ascending' : 'descending') : undefined} className={cn(c.numeric && 'text-right', c.key === 'name' && 'pl-5')}>
                        <button type="button" onClick={() => toggle(c.key)} className={cn('inline-flex items-center gap-1 hover:text-foreground', sort.key === c.key && 'text-foreground')}>
                          {c.label}
                          {sort.key === c.key && (sort.dir === 1 ? <ArrowUp className="size-3" /> : <ArrowDown className="size-3" />)}
                        </button>
                      </TableHead>
                    ))}
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {rows.map((s) => (
                    <TableRow key={s.student.id}>
                      <TableCell className="min-w-52 pl-5">
                        <Link to={studentLink(s.student.id)} className="font-medium hover:underline">
                          {s.student.name}
                        </Link>
                        <div className="mt-1 flex flex-wrap gap-1">
                          {!s.is_active && <Badge variant="secondary">Deactivated</Badge>}
                          {flags.get(s.student.id)!.map((f) => (
                            <Badge key={f} variant="warning">
                              {f}
                            </Badge>
                          ))}
                        </div>
                      </TableCell>
                      <TableCell className="min-w-36">
                        <div className="mb-1 text-xs tabular-nums">
                          {s.completion_percent}%
                          <span className="text-muted-foreground">
                            {' '}
                            · {s.lessons_completed}/{s.lessons_total} lessons
                          </span>
                        </div>
                        <Progress value={s.completion_percent} />
                      </TableCell>
                      <TableCell className="text-right whitespace-nowrap tabular-nums">
                        {s.assignments_completed}/{s.assignments_total} graded
                        {(s.assignments_awaiting_review > 0 || s.assignments_late > 0) && (
                          <div className="text-xs text-muted-foreground">
                            {[s.assignments_awaiting_review && `${s.assignments_awaiting_review} to review`, s.assignments_late && `${s.assignments_late} late`].filter(Boolean).join(' · ')}
                          </div>
                        )}
                      </TableCell>
                      <TableCell className={cn('text-right tabular-nums', s.assignments_missing > 0 && 'font-semibold text-destructive')}>{s.assignments_missing}</TableCell>
                      <TableCell className="text-right tabular-nums">{s.average_grade_percent != null ? `${s.average_grade_percent}%` : '—'}</TableCell>
                      <TableCell className="text-right whitespace-nowrap tabular-nums">
                        {s.attendance.rate_percent != null ? `${s.attendance.rate_percent}%` : '—'}
                        {s.attendance.absent > 0 && <div className="text-xs text-muted-foreground">{s.attendance.absent} absent</div>}
                      </TableCell>
                      <TableCell className="whitespace-nowrap text-muted-foreground">{s.last_login_at ? relativeTime(s.last_login_at) : 'Never'}</TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </div>
          )}
        </div>
      )}
        </>
      )}
    </div>
  )
}
