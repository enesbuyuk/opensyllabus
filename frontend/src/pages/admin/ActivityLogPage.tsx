import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { ChevronLeft, ChevronRight, ChevronsLeft, ChevronsRight, FileDown, RotateCcw, ScrollText, Search } from 'lucide-react'
import * as React from 'react'
import { useSearchParams } from 'react-router'
import { toast } from 'sonner'
import { miscApi, type AuditSearch } from '@/api/endpoints'
import { EmptyState, ErrorState, PageHeader, PageSkeleton } from '@/components/page'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardFooter } from '@/components/ui/card'
import { Input, NativeSelect } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { useDebounced, usePlatformSettings } from '@/hooks/queries'
import { useAuth } from '@/lib/auth'
import { useBreadcrumbs } from '@/lib/breadcrumbs'
import { errorMessage } from '@/lib/errors'
import { AUDIT_CATEGORIES, auditActionLabel, auditDetails } from '@/lib/labels'
import { formatDateTime, formatPlainDate, relativeTime, todayIn, wallTimeToIso } from '@/lib/utils'
import type { AuditLog } from '@/types/api'

const PAGE_SIZES = [25, 50, 100, 200]
/** The PDF holds at most this many entries (newest first). */
const PDF_LIMIT = 5000

function nextDay(date: string) {
  const [y, m, d] = date.split('-').map(Number)
  return new Date(Date.UTC(y, m - 1, d + 1)).toISOString().slice(0, 10)
}

export function ActivityLogPage() {
  useBreadcrumbs([{ label: 'Activity Log' }])
  const { timezone } = useAuth()
  const settings = usePlatformSettings()
  const [params, setParams] = useSearchParams()
  const actor = params.get('user') ?? ''
  const area = params.get('area') ?? ''
  const fromDate = params.get('from') ?? ''
  const toDate = params.get('to') ?? ''
  const page = Math.max(1, Number(params.get('page')) || 1)
  const perPage = PAGE_SIZES.includes(Number(params.get('per_page'))) ? Number(params.get('per_page')) : 50
  const [search, setSearch] = React.useState(params.get('q') ?? '')
  const term = useDebounced(search.trim(), 300)

  // Filters live in the URL so a filtered view can be shared or reloaded. Changing one goes back to page 1.
  const setParam = React.useCallback(
    (changes: Record<string, string>, keepPage = false) =>
      setParams(
        (p) => {
          const next = new URLSearchParams(p)
          for (const [k, v] of Object.entries(changes)) {
            if (v) next.set(k, v)
            else next.delete(k)
          }
          if (!keepPage) next.delete('page')
          return next
        },
        { replace: true },
      ),
    [setParams],
  )
  const urlTerm = params.get('q') ?? ''
  React.useEffect(() => {
    if (term !== urlTerm) setParam({ q: term })
  }, [term, urlTerm, setParam])

  const rangeError = fromDate && toDate && fromDate > toDate ? 'The start date must be on or before the end date' : null
  const filter: AuditSearch = {
    actor_id: actor || undefined,
    action: area || undefined,
    // Whole days in the viewer's timezone: from 00:00 on the start date up to 00:00 after the end date.
    from: fromDate ? wallTimeToIso(`${fromDate}T00:00`, timezone) : undefined,
    to: toDate ? wallTimeToIso(`${nextDay(toDate)}T00:00`, timezone) : undefined,
    q: urlTerm || undefined,
  }
  const actors = useQuery({ queryKey: ['audit-actors'], queryFn: miscApi.auditActors })
  const q = useQuery({
    queryKey: ['activity-log', filter, page, perPage],
    queryFn: () => miscApi.searchAuditLogs({ ...filter, page, per_page: perPage }),
    enabled: !rangeError,
    placeholderData: keepPreviousData,
  })

  const total = q.data?.total ?? 0
  const pages = Math.max(1, Math.ceil(total / perPage))
  const goTo = (n: number) => setParam({ page: n > 1 ? String(Math.min(n, pages)) : '' }, true)
  const filtered = !!(actor || area || fromDate || toDate || urlTerm)

  const filterLabels = () => {
    const out: string[] = []
    const a = actors.data?.find((x) => x.id === actor)
    if (actor) out.push(`User: ${a ? `${a.name} (${a.email})` : actor}`)
    if (area) out.push(`Area: ${AUDIT_CATEGORIES.find((c) => c.value === area)?.label ?? area}`)
    if (fromDate || toDate) out.push(`Dates: ${fromDate ? formatPlainDate(fromDate) : 'start'} to ${toDate ? formatPlainDate(toDate) : 'today'}`)
    if (urlTerm) out.push(`Search: "${urlTerm}"`)
    return out
  }

  const [exporting, setExporting] = React.useState(false)
  const exportPdf = async () => {
    setExporting(true)
    try {
      // Every matching entry, not just this page.
      const entries: AuditLog[] = []
      let matching = 0
      for (let p = 1; entries.length < PDF_LIMIT; p++) {
        const res = await miscApi.searchAuditLogs({ ...filter, page: p, per_page: 500 })
        matching = res.total
        entries.push(...res.items)
        if (res.items.length < 500) break
      }
      const { downloadActivityPdf } = await import('@/lib/activity-pdf')
      const today = todayIn(timezone)
      await downloadActivityPdf({
        entries: entries.slice(0, PDF_LIMIT),
        total: matching,
        timezone,
        platformName: settings.data?.platform_name ?? 'OpenSyllabus',
        filters: filterLabels(),
        filename: `activity-log-${fromDate || toDate ? `${fromDate || 'start'}_${toDate || today}` : today}.pdf`,
      })
      if (matching > PDF_LIMIT) toast.info(`The PDF holds the newest ${PDF_LIMIT} of ${matching} entries. Narrow the filters for the rest.`)
    } catch (e) {
      toast.error(errorMessage(e))
    } finally {
      setExporting(false)
    }
  }

  const first = total ? (page - 1) * perPage + 1 : 0
  const last = Math.min(page * perPage, total)

  return (
    <>
      <PageHeader
        title="Activity Log"
        description="Who did what and when: sign-ins, attendance, calendar events, courses, assignments and other administrative actions."
        actions={
          <Button onClick={exportPdf} loading={exporting} disabled={!!rangeError || !total}>
            <FileDown /> Download PDF
          </Button>
        }
      />

      <Card className="mb-4">
        <CardContent className="grid gap-3 pt-5 sm:grid-cols-2 lg:grid-cols-[1.3fr_1fr_0.8fr_0.8fr_1.2fr_auto] lg:items-end">
          <div className="space-y-1.5">
            <Label htmlFor="al-user">User</Label>
            <NativeSelect id="al-user" value={actor} onChange={(e) => setParam({ user: e.target.value })}>
              <option value="">All users</option>
              {actors.data?.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.name} · {a.role} ({a.entries})
                </option>
              ))}
            </NativeSelect>
          </div>
          <div className="space-y-1.5">
            <Label htmlFor="al-area">Area</Label>
            <NativeSelect id="al-area" value={area} onChange={(e) => setParam({ area: e.target.value })}>
              {AUDIT_CATEGORIES.map((c) => (
                <option key={c.value} value={c.value}>
                  {c.label}
                </option>
              ))}
            </NativeSelect>
          </div>
          <div className="space-y-1.5">
            <Label htmlFor="al-from">From</Label>
            <Input id="al-from" type="date" value={fromDate} max={toDate || undefined} onChange={(e) => setParam({ from: e.target.value })} />
          </div>
          <div className="space-y-1.5">
            <Label htmlFor="al-to">To</Label>
            <Input id="al-to" type="date" value={toDate} min={fromDate || undefined} onChange={(e) => setParam({ to: e.target.value })} />
          </div>
          <div className="space-y-1.5">
            <Label htmlFor="al-search">Search</Label>
            <div className="relative">
              <Search className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
              <Input id="al-search" value={search} onChange={(e) => setSearch(e.target.value)} placeholder="Action, details, IP..." className="pl-8" />
            </div>
          </div>
          <Button
            variant="ghost"
            disabled={!filtered && search === ''}
            onClick={() => {
              setSearch('')
              setParams(new URLSearchParams(), { replace: true })
            }}
          >
            <RotateCcw /> Reset
          </Button>
          {rangeError && <p className="text-xs text-destructive sm:col-span-2 lg:col-span-6">{rangeError}</p>}
        </CardContent>
      </Card>

      {q.isLoading ? (
        <PageSkeleton rows={1} />
      ) : q.error ? (
        <ErrorState error={q.error} onRetry={() => q.refetch()} />
      ) : rangeError || !q.data || q.data.items.length === 0 ? (
        <EmptyState icon={ScrollText} title="No activity" description={filtered ? 'Nothing matches these filters.' : 'Nothing has been recorded yet.'} />
      ) : (
        <Card className={q.isPlaceholderData ? 'opacity-60 transition-opacity' : undefined}>
          <CardContent className="overflow-x-auto px-0">
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead className="pl-5">When</TableHead>
                  <TableHead>User</TableHead>
                  <TableHead>Action</TableHead>
                  <TableHead>Details</TableHead>
                  <TableHead className="pr-5">IP</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {q.data.items.map((l) => {
                  const details = auditDetails(l.details)
                  return (
                    <TableRow key={l.id}>
                      <TableCell className="pl-5 align-top whitespace-nowrap">
                        <div className="text-sm">{formatDateTime(l.created_at, timezone)}</div>
                        <div className="text-xs text-muted-foreground">{relativeTime(l.created_at)}</div>
                      </TableCell>
                      <TableCell className="align-top whitespace-nowrap">
                        {l.actor_id ? (
                          <button type="button" className="hover:underline" title="Show only this user" onClick={() => setParam({ user: l.actor_id! })}>
                            {l.actor_name ?? 'Deleted user'}
                          </button>
                        ) : (
                          <span className="text-muted-foreground">System</span>
                        )}
                      </TableCell>
                      <TableCell className="align-top">
                        <div className="text-sm font-medium whitespace-nowrap">{auditActionLabel(l.action)}</div>
                        <code className="font-mono text-[11px] text-muted-foreground">{l.action}</code>
                      </TableCell>
                      <TableCell className="max-w-md align-top text-xs text-muted-foreground">
                        {details.length ? (
                          <dl className="flex flex-wrap gap-x-3 gap-y-0.5">
                            {details.map(([k, v]) => (
                              <div key={k} className="min-w-0">
                                <dt className="inline">{k}: </dt>
                                <dd className="inline break-all text-foreground">{v.length > 80 ? `${v.slice(0, 79)}…` : v}</dd>
                              </div>
                            ))}
                          </dl>
                        ) : (
                          '·'
                        )}
                      </TableCell>
                      <TableCell className="pr-5 align-top font-mono text-xs whitespace-nowrap text-muted-foreground">{l.ip_address ?? '·'}</TableCell>
                    </TableRow>
                  )
                })}
              </TableBody>
            </Table>
          </CardContent>
          <CardFooter className="flex-wrap justify-between gap-3 border-t pt-4">
            <div className="flex items-center gap-3 text-xs text-muted-foreground">
              <span className="tabular-nums">
                {first}–{last} of {total}
              </span>
              <NativeSelect
                value={perPage}
                onChange={(e) => setParam({ per_page: e.target.value === '50' ? '' : e.target.value })}
                className="h-8 w-auto text-xs"
                aria-label="Entries per page"
              >
                {PAGE_SIZES.map((n) => (
                  <option key={n} value={n}>
                    {n} per page
                  </option>
                ))}
              </NativeSelect>
            </div>
            <nav className="flex items-center gap-1" aria-label="Pagination">
              <Button variant="outline" size="icon-sm" onClick={() => goTo(1)} disabled={page <= 1} aria-label="First page">
                <ChevronsLeft />
              </Button>
              <Button variant="outline" size="icon-sm" onClick={() => goTo(page - 1)} disabled={page <= 1} aria-label="Previous page">
                <ChevronLeft />
              </Button>
              <span className="px-2 text-xs text-muted-foreground tabular-nums">
                Page {Math.min(page, pages)} of {pages}
              </span>
              <Button variant="outline" size="icon-sm" onClick={() => goTo(page + 1)} disabled={page >= pages} aria-label="Next page">
                <ChevronRight />
              </Button>
              <Button variant="outline" size="icon-sm" onClick={() => goTo(pages)} disabled={page >= pages} aria-label="Last page">
                <ChevronsRight />
              </Button>
            </nav>
          </CardFooter>
        </Card>
      )}
    </>
  )
}
