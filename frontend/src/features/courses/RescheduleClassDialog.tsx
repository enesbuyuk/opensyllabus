import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Ban, RotateCcw } from 'lucide-react'
import * as React from 'react'
import { Link } from 'react-router'
import { toast } from 'sonner'
import { coursesApi } from '@/api/endpoints'
import { Field } from '@/components/form'
import { ErrorState } from '@/components/page'
import { ConfirmDialog } from '@/components/ui/alert-dialog'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Skeleton } from '@/components/ui/misc'
import { errorMessage } from '@/lib/errors'
import { formatPlainDate } from '@/lib/utils'
import type { ClassDetail } from '@/types/api'

export interface ClassTarget {
  courseId: string
  week: number
  day: number
  lessonLink?: string | null
}

function Form({ target, detail, onDone }: { target: ClassTarget; detail: ClassDetail; onDone: () => void }) {
  const qc = useQueryClient()
  const { current, scheduled } = detail
  const [form, setForm] = React.useState({
    date: current.date ?? '',
    start_time: current.start_time,
    end_time: current.end_time ?? '',
    location: current.location,
    meeting_url: current.meeting_url ?? '',
    note: detail.note,
    cancelled: detail.cancelled,
  })
  const [confirming, setConfirming] = React.useState(false)
  const set = (k: Exclude<keyof typeof form, 'cancelled'>) => (e: React.ChangeEvent<HTMLInputElement>) => setForm((f) => ({ ...f, [k]: e.target.value }))
  const save = useMutation({
    mutationFn: (action: 'save' | 'cancel' | 'reset') =>
      action === 'reset'
        ? coursesApi.resetClass(target.courseId, target.week, target.day)
        : coursesApi.rescheduleClass(target.courseId, target.week, target.day, action === 'cancel' ? { ...form, cancelled: true } : form),
    onSuccess: (_, action) => {
      for (const key of ['attendance', 'calendar', 'lesson', 'meeting-notes', 'report', 'dashboard']) qc.invalidateQueries({ queryKey: [key] })
      toast.success(action === 'reset' ? 'Back on the weekly schedule' : action === 'cancel' ? 'Class cancelled' : 'Class updated')
      onDone()
    },
    onError: (e) => {
      setConfirming(false)
      toast.error(errorMessage(e))
    },
  })
  const usual = [
    scheduled.date ? formatPlainDate(scheduled.date, { weekday: 'short' }) : null,
    `${scheduled.start_time}${scheduled.end_time ? `–${scheduled.end_time}` : ''}`,
    scheduled.location || null,
  ]
    .filter(Boolean)
    .join(' · ')

  return (
    <form
      className="grid gap-4"
      onSubmit={(e) => {
        e.preventDefault()
        save.mutate('save')
      }}
    >
      {detail.cancelled && (
        <div className="rounded-lg border border-destructive/30 bg-destructive/10 px-3 py-2 text-[13px]">This class is cancelled. Restoring it puts it back on the weekly schedule.</div>
      )}
      <p className="text-[13px] text-muted-foreground">
        Weekly schedule: {usual}. Times are in {detail.timezone}.
      </p>
      <div className="grid gap-4 sm:grid-cols-3">
        <Field label="Date" htmlFor="cls-date">
          <Input id="cls-date" type="date" value={form.date} onChange={set('date')} />
        </Field>
        <Field label="Starts" htmlFor="cls-start">
          <Input id="cls-start" type="time" required value={form.start_time} onChange={set('start_time')} />
        </Field>
        <Field label="Ends" htmlFor="cls-end">
          <Input id="cls-end" type="time" value={form.end_time} onChange={set('end_time')} />
        </Field>
      </div>
      <Field label="Location" htmlFor="cls-location">
        <Input id="cls-location" maxLength={200} value={form.location} onChange={set('location')} />
      </Field>
      <Field label="Class link" htmlFor="cls-url" hint="Leave as is to keep the usual link.">
        <Input id="cls-url" type="url" inputMode="url" placeholder="https://" value={form.meeting_url} onChange={set('meeting_url')} />
      </Field>
      <Field label="Note for students" htmlFor="cls-note">
        <Input id="cls-note" maxLength={500} placeholder="For example: moved because of the holiday" value={form.note} onChange={set('note')} />
      </Field>
      <DialogFooter className="sm:justify-between">
        <div className="flex flex-col gap-2 sm:flex-row">
          {!detail.cancelled && (
            <Button type="button" variant="ghost" className="text-destructive" onClick={() => setConfirming(true)} disabled={save.isPending}>
              <Ban /> Cancel this class
            </Button>
          )}
          {(detail.rescheduled || detail.cancelled) && (
            <Button type="button" variant="ghost" onClick={() => save.mutate('reset')} disabled={save.isPending}>
              <RotateCcw /> {detail.cancelled ? 'Restore class' : 'Reset to weekly schedule'}
            </Button>
          )}
        </div>
        <Button type="submit" loading={save.isPending}>
          {detail.cancelled ? 'Save note' : 'Save this class'}
        </Button>
      </DialogFooter>
      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        title="Cancel this class?"
        description={form.note ? `Students see it as cancelled, with your note: “${form.note}”` : 'Students see it as cancelled. To tell them why, close this and fill in “Note for students” first.'}
        confirmLabel="Cancel class"
        destructive
        loading={save.isPending}
        onConfirm={() => save.mutate('cancel')}
      />
    </form>
  )
}

function Body({ target, onDone }: { target: ClassTarget; onDone: () => void }) {
  const q = useQuery({
    queryKey: ['class', target.courseId, target.week, target.day],
    queryFn: () => coursesApi.classDetail(target.courseId, target.week, target.day),
    refetchOnWindowFocus: false,
    gcTime: 0,
  })
  if (q.isLoading) return <Skeleton className="h-60 rounded-xl" />
  if (q.error || !q.data) return <ErrorState error={q.error} onRetry={() => q.refetch()} />
  return <Form target={target} detail={q.data} onDone={onDone} />
}

/** Moves, retimes, relocates or cancels a single class without changing the weekly schedule. */
export function RescheduleClassDialog({ target, onClose }: { target: ClassTarget | null; onClose: () => void }) {
  return (
    <Dialog open={!!target} onOpenChange={(o) => !o && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Change this class{target ? ` (week ${target.week}, day ${target.day})` : ''}</DialogTitle>
          <DialogDescription>
            Only this week's class changes.
            {target?.lessonLink && (
              <>
                {' '}
                <Link to={target.lessonLink} className="underline hover:text-foreground">
                  Open lesson
                </Link>
              </>
            )}
          </DialogDescription>
        </DialogHeader>
        {target && <Body target={target} onDone={onClose} />}
      </DialogContent>
    </Dialog>
  )
}
