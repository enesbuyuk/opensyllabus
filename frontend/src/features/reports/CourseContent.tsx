import { Link } from 'react-router'
import { Badge } from '@/components/ui/badge'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { handedIn, taughtLessons } from '@/lib/labels'
import { formatDate, formatPlainDate } from '@/lib/utils'
import type { CourseReport } from '@/types/api'

/** What was taught and given out in the course, by name and date, newest first. */
export function CourseContent({ report, timezone }: { report: CourseReport; timezone: string }) {
  const { dated, taught, note } = taughtLessons(report.lessons)
  return (
    <div className="grid gap-4 lg:grid-cols-2">
      <Card>
        <CardHeader>
          <CardTitle>{dated ? 'Lessons taught' : 'Lessons'}</CardTitle>
          <CardDescription>
            {taught.filter((l) => !l.cancelled).length} lessons{note && ` · ${note}`}
          </CardDescription>
        </CardHeader>
        <CardContent>
          {taught.length ? (
            <ul className="max-h-72 divide-y overflow-y-auto">
              {[...taught].reverse().map((l) => (
                <li key={l.id} className="flex items-baseline justify-between gap-3 py-2 text-sm">
                  <Link to={`/lessons/${l.id}`} className="min-w-0 truncate hover:underline">
                    <span className="text-muted-foreground">W{l.week_number} · </span>
                    {l.title}
                  </Link>
                  <span className="flex shrink-0 items-center gap-2 text-xs text-muted-foreground">
                    {l.cancelled && <Badge variant="destructive">Cancelled</Badge>}
                    {l.date ? formatPlainDate(l.date, { weekday: 'short' }) : 'No date'}
                  </span>
                </li>
              ))}
            </ul>
          ) : (
            <p className="text-sm text-muted-foreground">No class has taken place yet.</p>
          )}
        </CardContent>
      </Card>
      <Card>
        <CardHeader>
          <CardTitle>Assignments given</CardTitle>
          <CardDescription>{report.assignments.length} published</CardDescription>
        </CardHeader>
        <CardContent>
          {report.assignments.length ? (
            <ul className="max-h-72 divide-y overflow-y-auto">
              {[...report.assignments]
                .sort((a, b) => b.given_at.localeCompare(a.given_at))
                .map((a) => (
                  <li key={a.id} className="flex items-baseline justify-between gap-3 py-2 text-sm">
                    <div className="min-w-0">
                      <Link to={`/assignments/${a.id}`} className="block truncate hover:underline">
                        {a.title}
                      </Link>
                      <div className="text-xs text-muted-foreground">
                        Given {formatDate(a.given_at, timezone)} · {a.due_at ? `due ${formatDate(a.due_at, timezone)}` : 'no due date'}
                      </div>
                    </div>
                    <span className="shrink-0 text-xs text-muted-foreground tabular-nums">
                      {report.students.filter((s) => handedIn(s.work[a.id])).length}/{report.students.length} handed in
                    </span>
                  </li>
                ))}
            </ul>
          ) : (
            <p className="text-sm text-muted-foreground">No published assignments.</p>
          )}
        </CardContent>
      </Card>
    </div>
  )
}
