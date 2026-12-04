import { useQuery } from '@tanstack/react-query'
import { assignmentsApi } from '@/api/endpoints'
import { ErrorState } from '@/components/page'
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Skeleton } from '@/components/ui/misc'
import { FeedbackPanel } from './FeedbackPanel'
import { ReviewPanel } from './ReviewPanel'
import { SubmissionContent } from './SubmissionContent'

export interface GradeTarget {
  assignmentId: string
  studentId: string
}

function Body({ target, onDone }: { target: GradeTarget; onDone: () => void }) {
  // No refetch on focus: it would reset a half-filled grading form.
  const q = useQuery({
    queryKey: ['grading', target.assignmentId, target.studentId],
    queryFn: () => assignmentsApi.studentSubmission(target.assignmentId, target.studentId),
    refetchOnWindowFocus: false,
    gcTime: 0,
  })
  if (q.isLoading) return <Skeleton className="h-60 rounded-xl" />
  if (q.error || !q.data) return <ErrorState error={q.error} onRetry={() => q.refetch()} />
  const d = q.data
  const hasDraft = !!(d.body_md.trim() || d.repository_url || d.lab_report || d.attachments.length)
  return (
    <>
      <DialogHeader>
        <DialogTitle>Grade {d.group ? d.group.name : d.student.name}</DialogTitle>
        <DialogDescription>
          {d.assignment.title}. {hasDraft ? 'Saved work that was never submitted is shown below.' : 'Nothing has been submitted; the grade is recorded without a submission.'}
          {d.group ? ' It applies to the whole group.' : ''}
        </DialogDescription>
      </DialogHeader>
      {hasDraft && (
        <div className="max-h-60 overflow-y-auto rounded-lg border p-4">
          <SubmissionContent body={d.body_md} labReport={d.lab_report} repositoryUrl={d.repository_url} attachments={d.attachments} />
        </div>
      )}
      <FeedbackPanel detail={d} />
      <ReviewPanel detail={d} onDone={onDone} />
    </>
  )
}

/** Grades a student who has not submitted the assignment. */
export function GradeStudentDialog({ target, onClose }: { target: GradeTarget | null; onClose: () => void }) {
  return (
    <Dialog open={!!target} onOpenChange={(o) => !o && onClose()}>
      <DialogContent wide>{target && <Body target={target} onDone={onClose} />}</DialogContent>
    </Dialog>
  )
}
