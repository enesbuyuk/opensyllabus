import { useMutation, useQueryClient } from '@tanstack/react-query'
import * as React from 'react'
import { toast } from 'sonner'
import { coursesApi } from '@/api/endpoints'
import { ConfirmDialog } from '@/components/ui/alert-dialog'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { errorMessage } from '@/lib/errors'

/** Switches completion from attendance for all lessons at once; each lesson keeps its own setting. */
export function AttendanceCompletionCard({ courseId }: { courseId: string }) {
  const qc = useQueryClient()
  const [pending, setPending] = React.useState<boolean | null>(null)
  const save = useMutation({
    mutationFn: (enabled: boolean) => coursesApi.setAttendanceCompletion(courseId, enabled),
    onSuccess: ({ count }, enabled) => {
      setPending(null)
      for (const key of ['lesson', 'week', 'curriculum', 'report', 'progress', 'gradebook', 'analytics', 'dashboard']) qc.invalidateQueries({ queryKey: [key] })
      toast.success(`Completion from attendance turned ${enabled ? 'on' : 'off'} for ${count} ${count === 1 ? 'lesson' : 'lessons'}`)
    },
    onError: (e) => {
      setPending(null)
      toast.error(errorMessage(e))
    },
  })
  return (
    <Card>
      <CardHeader>
        <CardTitle>Completion from attendance</CardTitle>
        <CardDescription>Students marked present or late complete that day&apos;s lessons automatically. Set it per lesson in the lesson editor, or for all current lessons here.</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-wrap gap-2">
        <Button size="sm" onClick={() => setPending(true)}>
          Turn on for all lessons
        </Button>
        <Button size="sm" variant="outline" onClick={() => setPending(false)}>
          Turn off for all lessons
        </Button>
      </CardContent>
      <ConfirmDialog
        open={pending !== null}
        onOpenChange={(o) => !o && setPending(null)}
        title={pending ? 'Turn on for all lessons?' : 'Turn off for all lessons?'}
        description={
          pending
            ? 'Attendance already taken counts too: students marked present or late get those lessons completed.'
            : 'Completions that came from attendance are removed. Those recorded by students or by you stay.'
        }
        confirmLabel={pending ? 'Turn on' : 'Turn off'}
        loading={save.isPending}
        onConfirm={() => save.mutate(pending!)}
      />
    </Card>
  )
}
