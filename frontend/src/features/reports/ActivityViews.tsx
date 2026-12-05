import { useQuery } from '@tanstack/react-query'
import { CalendarDays, Clock, LogIn, MousePointerClick } from 'lucide-react'
import * as React from 'react'
import { Link } from 'react-router'
import { coursesApi } from '@/api/endpoints'
import { ErrorState, StatCard } from '@/components/page'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { NativeSelect } from '@/components/ui/input'
import { Progress, Skeleton } from '@/components/ui/misc'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { ACTIVITY_LABELS, formatActiveTime } from '@/lib/labels'
import { formatDateTime, formatPlainDate, relativeTime } from '@/lib/utils'
import type { StudentActivity, StudentDetail } from '@/types/api'

const HISTORY_LABELS: Record<StudentActivity['history'][number]['kind'], string> = {
  sign_in: 'Signed in',
  lesson: 'Completed lesson',
  submission: 'Submitted',
}

function useActivity(courseId: string) {
  const [days, setDays] = React.useState(30)
  const query = useQuery({ queryKey: ['activity', courseId, days], queryFn: () => coursesApi.activity(courseId, days) })
  const picker = (
    <NativeSelect value={days} onChange={(e) => setDays(Number(e.target.value))} className="w-40" aria-label="Period">
      <option value={7}>Last 7 days</option>
      <option value={30}>Last 30 days</option>
      <option value={0}>All time</option>
    </NativeSelect>
  )
  return { query, picker }
}

function Note({ since, timezone }: { since: string | null; timezone: string }) {
  return (
    <p className="text-xs text-muted-foreground">
      {since ? `Page visits are recorded since ${formatDateTime(since, timezone)}.` : 'No page visits recorded yet.'} Time is approximate: it counts while a page is visible and in use.
    </p>
  )
}

/** Visits and time per student. */
export function ActivityOverview({ courseId, students, studentLink, timezone }: { courseId: string; students: StudentDetail[]; studentLink: (id: string) => string; timezone: string }) {
  const { query, picker } = useActivity(courseId)
  if (query.isLoading) return <Skeleton className="h-48 rounded-xl" />
  if (query.error || !query.data) return <ErrorState error={query.error} onRetry={() => query.refetch()} />
  const byId = new Map(query.data.students.map((s) => [s.student_id, s]))
  const rows = students.flatMap((s) => (byId.has(s.student.id) ? [{ student: s.student, a: byId.get(s.student.id)! }] : []))
  rows.sort((x, y) => y.a.seconds - x.a.seconds || y.a.visits - x.a.visits)
  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <Note since={query.data.tracking_since} timezone={timezone} />
        {picker}
      </div>
      <div className="rounded-xl border bg-card">
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead className="pl-5">Student</TableHead>
              <TableHead>Last seen</TableHead>
              <TableHead className="text-right">Active days</TableHead>
              <TableHead className="text-right">Visits</TableHead>
              <TableHead className="text-right">Time</TableHead>
              <TableHead className="text-right">Sign-ins</TableHead>
              <TableHead className="pr-5">Mostly on</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {rows.map(({ student, a }) => (
              <TableRow key={student.id}>
                <TableCell className="pl-5">
                  <Link to={studentLink(student.id)} className="font-medium hover:underline">
                    {student.name}
                  </Link>
                </TableCell>
                <TableCell className="whitespace-nowrap text-muted-foreground">{a.last_seen_at ? relativeTime(a.last_seen_at) : '—'}</TableCell>
                <TableCell className="text-right tabular-nums">{a.active_days}</TableCell>
                <TableCell className="text-right tabular-nums">{a.visits}</TableCell>
                <TableCell className="text-right whitespace-nowrap tabular-nums">{formatActiveTime(a.seconds)}</TableCell>
                <TableCell className="text-right tabular-nums">{a.sign_ins}</TableCell>
                <TableCell className="pr-5 text-muted-foreground">
                  {a.categories
                    .slice(0, 2)
                    .map((c) => ACTIVITY_LABELS[c.category])
                    .join(', ') || '—'}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </div>
    </div>
  )
}

function Block({ title, description, empty, children }: { title: string; description?: string; empty?: string; children: React.ReactNode }) {
  return (
    <Card>
      <CardHeader>
        <CardTitle>{title}</CardTitle>
        {description && <CardDescription>{description}</CardDescription>}
      </CardHeader>
      <CardContent>{empty ? <p className="text-sm text-muted-foreground">{empty}</p> : children}</CardContent>
    </Card>
  )
}

/** Where one student spends their time, by kind of page, page and day. */
export function StudentActivityView({ courseId, studentId, timezone }: { courseId: string; studentId: string; timezone: string }) {
  const { query, picker } = useActivity(courseId)
  const a = query.data?.students.find((s) => s.student_id === studentId)
  // Bars compare time; before any time is counted they compare visits.
  const measure = (c: { visits: number; seconds: number }) => (a?.seconds ? c.seconds : c.visits)
  const most = Math.max(1, ...(a?.categories.map(measure) ?? []))
  const busiest = Math.max(1, ...(a?.daily.map((d) => d.visits) ?? []))
  return (
    <section className="space-y-4" aria-label="Activity">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h2 className="text-base font-semibold">Activity</h2>
          {query.data && <Note since={query.data.tracking_since} timezone={timezone} />}
        </div>
        {picker}
      </div>
      {query.isLoading ? (
        <Skeleton className="h-48 rounded-xl" />
      ) : query.error || !a ? (
        <ErrorState error={query.error} onRetry={() => query.refetch()} />
      ) : (
        <>
          <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
            <StatCard label="Visits" value={a.visits} icon={MousePointerClick} hint={a.last_seen_at ? `Last seen ${relativeTime(a.last_seen_at)}` : 'Not seen in this period'} />
            <StatCard label="Time on pages" value={formatActiveTime(a.seconds)} icon={Clock} />
            <StatCard label="Active days" value={a.active_days} icon={CalendarDays} />
            <StatCard label="Sign-ins" value={a.sign_ins} icon={LogIn} />
          </div>
          <div className="grid gap-4 lg:grid-cols-2">
            <Block title="By category" empty={a.categories.length ? undefined : 'No page visits in this period.'}>
              <ul className="space-y-3">
                {a.categories.map((c) => (
                  <li key={c.category} className="space-y-1">
                    <div className="flex justify-between gap-3 text-sm">
                      <span>{ACTIVITY_LABELS[c.category]}</span>
                      <span className="text-muted-foreground tabular-nums">
                        {c.visits} {c.visits === 1 ? 'visit' : 'visits'} · {formatActiveTime(c.seconds)}
                      </span>
                    </div>
                    <Progress value={(measure(c) / most) * 100} />
                  </li>
                ))}
              </ul>
            </Block>
            <Block title="Most used pages" empty={a.pages.length ? undefined : 'No page visits in this period.'}>
              <ul className="divide-y">
                {a.pages.map((p) => (
                  <li key={p.path} className="flex items-baseline justify-between gap-3 py-2 text-sm">
                    <Link to={p.path} className="min-w-0 truncate hover:underline">
                      {p.title || ACTIVITY_LABELS[p.category]}
                      {p.title && <span className="text-xs text-muted-foreground"> · {ACTIVITY_LABELS[p.category]}</span>}
                    </Link>
                    <span className="shrink-0 text-xs text-muted-foreground tabular-nums">
                      {p.visits}× · {formatActiveTime(p.seconds)}
                    </span>
                  </li>
                ))}
              </ul>
            </Block>
            <Block title="By day" description="Visits on each active day" empty={a.daily.length ? undefined : 'No active days in this period.'}>
              <ul className="max-h-72 space-y-1.5 overflow-y-auto">
                {[...a.daily].reverse().map((d) => (
                  <li key={d.date} className="grid grid-cols-[6.5rem_1fr_7rem] items-center gap-3 text-xs">
                    <span className="text-muted-foreground">{formatPlainDate(d.date, { weekday: 'short', year: undefined })}</span>
                    <Progress value={(d.visits / busiest) * 100} />
                    <span className="text-right text-muted-foreground tabular-nums">
                      {d.visits} · {formatActiveTime(d.seconds)}
                    </span>
                  </li>
                ))}
              </ul>
            </Block>
            <Block title="Recent actions" description="Sign-ins, completed lessons and submissions" empty={a.history.length ? undefined : 'Nothing in this period.'}>
              <ul className="max-h-72 divide-y overflow-y-auto">
                {a.history.map((h, i) => (
                  <li key={i} className="flex items-baseline justify-between gap-3 py-2 text-sm">
                    <span className="min-w-0 truncate">
                      {HISTORY_LABELS[h.kind]}
                      {h.title && <span className="text-muted-foreground"> · {h.title}</span>}
                    </span>
                    <span className="shrink-0 text-xs text-muted-foreground">{formatDateTime(h.at, timezone)}</span>
                  </li>
                ))}
              </ul>
            </Block>
          </div>
        </>
      )}
    </section>
  )
}
