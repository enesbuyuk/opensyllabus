import { useQuery } from '@tanstack/react-query'
import { FolderOpen } from 'lucide-react'
import * as React from 'react'
import { Link, useParams } from 'react-router'
import { ApiError } from '@/api/client'
import { resourcesApi } from '@/api/endpoints'
import { Markdown } from '@/components/markdown'
import { EmptyState, ErrorState, PageHeader, PageSkeleton } from '@/components/page'
import { ResourceActions, ResourceViewers } from '@/components/resource-list'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { VideoEmbed } from '@/components/video-embed'
import { useAuth } from '@/lib/auth'
import { useBreadcrumbs } from '@/lib/breadcrumbs'
import { RESOURCE_KIND_LABELS } from '@/lib/labels'
import { formatBytes, formatDate } from '@/lib/utils'
import type { FileMeta } from '@/types/api'

/** A single resource, the target of shared links. */
export function ResourcePage() {
  const { id = '' } = useParams()
  const { timezone } = useAuth()
  const query = useQuery({ queryKey: ['resources', 'detail', id], queryFn: () => resourcesApi.get(id) })
  const [preview, setPreview] = React.useState<FileMeta | null>(null)
  const r = query.data
  useBreadcrumbs([{ label: 'Resources', to: '/resources' }, { label: r?.title ?? 'Resource' }])

  if (query.isLoading) return <PageSkeleton rows={1} />
  if (!r) {
    if (query.error instanceof ApiError && query.error.status === 404) {
      return (
        <EmptyState
          icon={FolderOpen}
          title="Resource not available"
          description="It may have been removed, belong to a course you are not enrolled in, or not be open yet."
          action={
            <Button asChild variant="outline" size="sm">
              <Link to="/resources">All resources</Link>
            </Button>
          }
        />
      )
    }
    return <ErrorState error={query.error} onRetry={() => query.refetch()} />
  }

  return (
    <>
      <PageHeader eyebrow={r.course_title} title={r.title} description={r.description || undefined} actions={<ResourceActions r={r} onPreview={setPreview} />} />
      <div className="mb-4 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted-foreground">
        <Badge variant="outline">{RESOURCE_KIND_LABELS[r.kind]}</Badge>
        {r.visibility === 'instructor' && <Badge variant="warning">Instructor only</Badge>}
        <span>{r.course_title}</span>
        {r.week_number != null && <span>Week {r.week_number}</span>}
        {r.lesson_title && <span>{r.lesson_title}</span>}
        {r.file_name && <span>{r.file_name}</span>}
        {r.file_size != null && <span>{formatBytes(r.file_size)}</span>}
        <span>Added {formatDate(r.created_at, timezone)}</span>
      </div>
      <div className="space-y-4">
        {r.kind === 'video' && r.url && <VideoEmbed url={r.url} title={r.title} />}
        {r.url && r.kind !== 'video' && (
          <a href={r.url} target="_blank" rel="noopener noreferrer" className="block truncate text-sm font-medium text-primary hover:underline">
            {r.url}
          </a>
        )}
        {r.content_md && (
          <Card>
            <CardContent className="pt-5">
              <Markdown>{r.content_md}</Markdown>
            </CardContent>
          </Card>
        )}
      </div>
      <ResourceViewers preview={preview} setPreview={setPreview} reading={null} setReading={() => {}} />
    </>
  )
}
