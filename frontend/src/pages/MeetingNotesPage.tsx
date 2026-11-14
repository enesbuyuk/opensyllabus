import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { BookOpen, CalendarDays, MapPin, NotebookPen, Pencil, Plus, Repeat, Trash2, Users } from 'lucide-react'
import * as React from 'react'
import { Link, useSearchParams } from 'react-router'
import { toast } from 'sonner'
import { meetingNotesApi } from '@/api/endpoints'
import { AttachmentList, FileDropzone } from '@/components/files'
import { MarkdownEditor } from '@/components/markdown-editor'
import { Markdown } from '@/components/markdown'
import { EmptyState, ErrorState, PageHeader, PageSkeleton } from '@/components/page'
import { ConfirmDialog } from '@/components/ui/alert-dialog'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardFooter, CardHeader, CardTitle } from '@/components/ui/card'
import { Input, NativeSelect } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { useCourses } from '@/hooks/queries'
import { useAuth } from '@/lib/auth'
import { useBreadcrumbs } from '@/lib/breadcrumbs'
import { errorMessage } from '@/lib/errors'
import { describeRecurrence } from '@/lib/labels'
import { cn, formatDateTime, formatPlainDate, formatTime, relativeTime, todayIn } from '@/lib/utils'
import type { EventNote, EventNotes, FileMeta, MeetingNotesSubject, NoteSubject } from '@/types/api'

function schedule(e: MeetingNotesSubject, tz: string) {
  if (e.subject === 'lesson') return [`Week ${e.week_number}`, e.starts_at && formatDateTime(e.starts_at, tz)].filter(Boolean).join(' · ')
  if (e.recurrence && e.starts_at) return `${describeRecurrence(e.recurrence)} · ${formatTime(e.starts_at, e.timezone)}`
  return formatDateTime(e.starts_at, tz)
}

/** Heading for a group of notes; a lesson without a class date has an empty date. */
function meetingLabel(date: string, opts: Intl.DateTimeFormatOptions = { weekday: 'long' }) {
  return date ? formatPlainDate(date, opts) : 'Class session'
}

const keyOf = (s: { subject: NoteSubject; id: string }) => `${s.subject}:${s.id}`

/** Writes a new note or edits an existing one. */
function NoteEditor({ data, note, onDone }: { data: EventNotes; note?: EventNote; onDone: () => void }) {
  const qc = useQueryClient()
  const { timezone } = useAuth()
  const { subject, id } = data.subject
  // Default to the latest meeting that has started.
  const today = todayIn(data.subject.timezone || timezone)
  const [date, setDate] = React.useState(note?.occurrence_date ?? data.occurrences.find((d) => d <= today) ?? data.occurrences.at(-1) ?? '')
  const [title, setTitle] = React.useState(note?.title ?? '')
  const [body, setBody] = React.useState(note?.body ?? '')
  const [files, setFiles] = React.useState<FileMeta[]>(note?.files ?? [])
  const [uploading, setUploading] = React.useState(false)
  // A note keeps its date even when that occurrence is no longer listed (e.g. skipped later).
  const dates = note && !data.occurrences.includes(note.occurrence_date) ? [note.occurrence_date, ...data.occurrences] : data.occurrences

  const upload = async (list: File[]) => {
    setUploading(true)
    try {
      for (const f of list) {
        const meta = await meetingNotesApi.upload(subject, id, f)
        setFiles((cur) => [...cur, meta])
      }
    } catch (e) {
      toast.error(errorMessage(e))
    } finally {
      setUploading(false)
    }
  }
  const save = useMutation({
    mutationFn: () => {
      const body_ = { occurrence_date: date, title, body, file_ids: files.map((f) => f.id) }
      return note ? meetingNotesApi.update(note.id, body_) : meetingNotesApi.create(subject, id, body_)
    },
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['meeting-notes'] })
      toast.success(note ? 'Note updated' : 'Note added')
      onDone()
    },
    onError: (e) => toast.error(errorMessage(e)),
  })

  return (
    <Card className="border-primary/40">
      <CardHeader>
        <CardTitle>{note ? 'Edit note' : 'New meeting note'}</CardTitle>
      </CardHeader>
      <CardContent className="space-y-4">
        <div className={cn('grid gap-4', subject === 'event' && 'sm:grid-cols-[14rem_1fr]')}>
          {subject === 'event' && (
            <div className="space-y-1.5">
              <Label htmlFor="mn-date">Meeting</Label>
              <NativeSelect id="mn-date" value={date} onChange={(e) => setDate(e.target.value)}>
                {dates.map((d) => (
                  <option key={d} value={d}>
                    {formatPlainDate(d, { weekday: 'short' })}
                    {d > today ? ' (upcoming)' : ''}
                  </option>
                ))}
              </NativeSelect>
            </div>
          )}
          <div className="space-y-1.5">
            <Label htmlFor="mn-title">Title</Label>
            <Input id="mn-title" value={title} maxLength={200} onChange={(e) => setTitle(e.target.value)} placeholder="e.g. Agenda and decisions" />
          </div>
        </div>
        <div className="space-y-1.5">
          <Label htmlFor="mn-body">Notes</Label>
          <MarkdownEditor id="mn-body" value={body} onChange={setBody} minRows={10} placeholder="What was discussed, decisions, action items..." />
        </div>
        <div className="space-y-2">
          <Label>Files</Label>
          <AttachmentList files={files} onRemove={(f) => setFiles((cur) => cur.filter((x) => x.id !== f.id))} />
          {files.length < 10 && <FileDropzone onFiles={upload} uploading={uploading} hint="Slides, photos of the whiteboard, documents. Up to 10 files." />}
        </div>
      </CardContent>
      <CardFooter className="justify-end gap-2 border-t pt-4">
        <Button variant="outline" onClick={onDone}>
          Cancel
        </Button>
        <Button onClick={() => save.mutate()} loading={save.isPending} disabled={uploading || (subject === 'event' && !date) || (!title.trim() && !body.trim())}>
          Save note
        </Button>
      </CardFooter>
    </Card>
  )
}

function NoteCard({ note, onEdit, onDelete }: { note: EventNote; onEdit: () => void; onDelete: () => void }) {
  const { timezone } = useAuth()
  const edited = note.updated_at !== note.created_at
  return (
    <Card>
      <CardHeader className="flex-row items-start justify-between gap-3">
        <div className="min-w-0 space-y-0.5">
          {note.title && <CardTitle className="text-base">{note.title}</CardTitle>}
          <p className="text-xs text-muted-foreground" title={formatDateTime(note.updated_at, timezone)}>
            {note.author_name ?? 'Deleted user'} · {relativeTime(note.created_at)}
            {edited && ` · edited ${relativeTime(note.updated_at)}`}
          </p>
        </div>
        {note.can_edit && (
          <div className="flex shrink-0 gap-1">
            <Button variant="ghost" size="icon-sm" onClick={onEdit} aria-label="Edit note">
              <Pencil />
            </Button>
            <Button variant="ghost" size="icon-sm" className="text-destructive" onClick={onDelete} aria-label="Delete note">
              <Trash2 />
            </Button>
          </div>
        )}
      </CardHeader>
      {(note.body || note.files.length > 0) && (
        <CardContent className="space-y-3">
          {note.body && <Markdown>{note.body}</Markdown>}
          <AttachmentList files={note.files} />
        </CardContent>
      )}
    </Card>
  )
}

function SubjectNotesView({ subject, id }: { subject: NoteSubject; id: string }) {
  const { timezone } = useAuth()
  const qc = useQueryClient()
  const q = useQuery({ queryKey: ['meeting-notes', subject, id], queryFn: () => meetingNotesApi.notes(subject, id) })
  const [editing, setEditing] = React.useState<EventNote | 'new' | null>(null)
  const [deleting, setDeleting] = React.useState<EventNote | null>(null)
  const [meeting, setMeeting] = React.useState('')
  const del = useMutation({
    mutationFn: (id: string) => meetingNotesApi.remove(id),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['meeting-notes'] })
      toast.success('Note deleted')
      setDeleting(null)
    },
    onError: (e) => toast.error(errorMessage(e)),
  })

  if (q.isLoading) return <PageSkeleton rows={1} />
  if (q.error || !q.data) return <ErrorState error={q.error} onRetry={() => q.refetch()} />
  const { subject: event, notes } = q.data
  const dates = [...new Set(notes.map((n) => n.occurrence_date))]
  const shown = meeting ? dates.filter((d) => d === meeting) : dates

  return (
    <div className="min-w-0 space-y-4">
      <Card>
        <CardContent className="space-y-3 pt-5">
          <div className="flex flex-wrap items-start justify-between gap-3">
            <div className="min-w-0 space-y-1">
              <h2 className="text-lg font-semibold">{event.title}</h2>
              <div className="flex flex-wrap gap-x-4 gap-y-1 text-[13px] text-muted-foreground">
                <span>{event.course_title}</span>
                <span className="flex items-center gap-1.5">
                  {event.subject === 'lesson' ? <BookOpen className="size-3.5" /> : event.recurrence ? <Repeat className="size-3.5" /> : <CalendarDays className="size-3.5" />}
                  {schedule(event, timezone)}
                </span>
                {event.subject === 'lesson' && (
                  <Link to={`/lessons/${event.id}`} className="text-primary hover:underline">
                    Open lesson
                  </Link>
                )}
                {event.location && (
                  <span className="flex items-center gap-1.5">
                    <MapPin className="size-3.5" /> {event.location}
                  </span>
                )}
              </div>
            </div>
            {event.can_write && editing === null && (
              <Button onClick={() => setEditing('new')} disabled={!q.data.occurrences.length}>
                <Plus /> Add note
              </Button>
            )}
          </div>
          <div className="flex flex-wrap items-center gap-1.5 text-xs">
            <Users className="size-3.5 text-muted-foreground" />
            <span className="text-muted-foreground">Note takers:</span>
            {event.note_takers.length ? (
              event.note_takers.map((u) => (
                <Badge key={u.id} variant="secondary">
                  {u.name}
                </Badge>
              ))
            ) : (
              <span className="text-muted-foreground">admins only</span>
            )}
          </div>
        </CardContent>
      </Card>

      {editing !== null && <NoteEditor key={editing === 'new' ? 'new' : editing.id} data={q.data} note={editing === 'new' ? undefined : editing} onDone={() => setEditing(null)} />}

      {notes.length === 0 ? (
        editing === null && (
          <EmptyState
            icon={NotebookPen}
            title="No notes yet"
            description={event.can_write ? `Add the first note for ${event.subject === 'lesson' ? 'this lesson' : 'a meeting of this event'}.` : 'Notes appear here once a note taker adds them.'}
          />
        )
      ) : (
        <>
          {dates.length > 1 && (
            <NativeSelect value={meeting} onChange={(e) => setMeeting(e.target.value)} className="w-full sm:w-64" aria-label="Filter by meeting">
              <option value="">All meetings ({dates.length})</option>
              {dates.map((d) => (
                <option key={d} value={d}>
                  {meetingLabel(d, { weekday: 'short' })}
                </option>
              ))}
            </NativeSelect>
          )}
          {shown.map((d) => (
            <section key={d} className="space-y-3" aria-label={meetingLabel(d)}>
              <h3 className="flex items-center gap-2 text-sm font-semibold">
                <CalendarDays className="size-4 text-primary" />
                {meetingLabel(d)}
              </h3>
              {notes
                .filter((n) => n.occurrence_date === d)
                .map((n) =>
                  editing !== null && editing !== 'new' && editing.id === n.id ? null : (
                    <NoteCard key={n.id} note={n} onEdit={() => setEditing(n)} onDelete={() => setDeleting(n)} />
                  ),
                )}
            </section>
          ))}
        </>
      )}
      <ConfirmDialog
        open={!!deleting}
        onOpenChange={(o) => !o && setDeleting(null)}
        title="Delete this note?"
        description="Its files are deleted too. This cannot be undone."
        destructive
        confirmLabel="Delete"
        loading={del.isPending}
        onConfirm={() => deleting && del.mutate(deleting.id)}
      />
    </div>
  )
}

export function MeetingNotesPage() {
  useBreadcrumbs([{ label: 'Meeting Notes' }])
  const { timezone } = useAuth()
  const courses = useCourses()
  const [params, setParams] = useSearchParams()
  const courseId = params.get('course') ?? ''
  const q = useQuery({ queryKey: ['meeting-notes', 'list', courseId], queryFn: () => meetingNotesApi.list(courseId || undefined) })
  const events = q.data ?? []
  // ?event=<id> or ?lesson=<id> (links from the calendar and the lesson editor).
  const wanted = params.get('event') ? `event:${params.get('event')}` : params.get('lesson') ? `lesson:${params.get('lesson')}` : ''
  const selected = events.find((e) => keyOf(e) === wanted) ?? events[0]
  const set = (k: string, v: string) =>
    setParams(
      (p) => {
        const next = new URLSearchParams(p)
        if (k === 'course' || k === 'event' || k === 'lesson') {
          next.delete('event')
          next.delete('lesson')
        }
        if (v) next.set(k, v)
        else next.delete(k)
        return next
      },
      { replace: true },
    )

  return (
    <>
      <PageHeader
        title="Meeting Notes"
        description="Notes and files from your meetings and lessons, grouped by date. Note takers are chosen per event in the calendar and per lesson in the lesson editor."
        actions={
          (courses.data?.length ?? 0) > 1 && (
            <NativeSelect value={courseId} onChange={(e) => set('course', e.target.value)} className="w-full sm:w-64" aria-label="Course">
              <option value="">All courses</option>
              {courses.data?.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.title}
                </option>
              ))}
            </NativeSelect>
          )
        }
      />
      {q.isLoading ? (
        <PageSkeleton rows={2} />
      ) : q.error ? (
        <ErrorState error={q.error} onRetry={() => q.refetch()} />
      ) : events.length === 0 ? (
        <EmptyState
          icon={NotebookPen}
          title="No meeting notes"
          description="Pick who can write notes under Meeting notes: in the calendar for an event, or in the lesson editor for a lesson. It then shows up here."
        />
      ) : (
        <div className="grid items-start gap-4 lg:grid-cols-[18rem_1fr]">
          <nav className="space-y-1.5 lg:sticky lg:top-4" aria-label="Events and lessons">
            {events.map((e) => (
              <button
                key={keyOf(e)}
                type="button"
                onClick={() => set(e.subject, e.id)}
                aria-current={selected && keyOf(e) === keyOf(selected) ? 'true' : undefined}
                className={cn(
                  'w-full rounded-lg border px-3 py-2.5 text-left transition-colors hover:bg-accent',
                  selected && keyOf(e) === keyOf(selected) ? 'border-primary bg-primary/5' : 'bg-card',
                )}
              >
                <div className="flex items-center gap-1.5">
                  {e.subject === 'lesson' && <BookOpen className="size-3.5 shrink-0 text-muted-foreground" aria-label="Lesson" />}
                  <span className="truncate text-sm font-medium">{e.title}</span>
                </div>
                <div className="truncate text-xs text-muted-foreground">{schedule(e, timezone)}</div>
                <div className="mt-1 flex items-center justify-between gap-2 text-xs text-muted-foreground">
                  <span className="truncate">{e.course_title}</span>
                  <span className="shrink-0 tabular-nums">
                    {e.note_count} {e.note_count === 1 ? 'note' : 'notes'}
                  </span>
                </div>
              </button>
            ))}
          </nav>
          {selected && <SubjectNotesView key={keyOf(selected)} subject={selected.subject} id={selected.id} />}
        </div>
      )}
    </>
  )
}
