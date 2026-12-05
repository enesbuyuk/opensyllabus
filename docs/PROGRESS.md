# Progress, completion and grading rules

These rules are implemented in `backend/src/services/progress.rs` and used consistently by the
dashboard, curriculum timeline, progress page, gradebook and analytics.

## What counts

| Item | Counts toward a student's progress when… |
|------|------------------------------------------|
| Lesson | the lesson is **published**, its week is **published**, and the week's optional *available from* date has been reached (platform timezone). |
| Assignment | the assignment is **published** and its *publication date* (if any) has passed. Archived and draft assignments never count. |

## What "complete" means

- A **lesson** is complete when one of these recorded it:
  - the **student** marked it complete (only possible once its published prerequisites are complete);
    students can undo their own mark;
  - the **instructor** marked it for the student (from the student report; prerequisites do not apply);
  - **attendance**, for lessons with *Complete automatically from attendance* switched on (per lesson,
    or for all current lessons of a course at once): the student was marked present or late at the class
    of the same course week and day. Marking the student absent or excused, clearing the record or
    switching the setting off removes the completion again. Calendar event attendance does not count.
    New lessons start with the setting off.
- An **assignment** is complete only when the instructor has **returned the review with a grade**
  (status *Graded*). Saving a draft, uploading a file or submitting is **not** completion; a revision
  request re-opens the assignment and it stops counting until it is graded again.

## Percentages

```
course completion % = (completed lessons + completed assignments) / (countable lessons + countable assignments)
lesson %            = completed lessons / countable lessons
assignment %        = completed assignments / countable assignments
week completion %   = same formula restricted to the week's lessons and assignments
```

All percentages are rounded to one decimal; an empty denominator yields 0 %. Publishing new content
increases the denominator, so a student's percentage can go down when new work becomes available.
This is intentional: it reflects how much of the *available* work is done.

## Grades (separate from completion)

- Grades become visible to the student only when the review is **returned**. Draft reviews,
  unreleased scores and unreleased feedback are never sent to students.
- **Average grade %** is the mean of `score / max score` over returned grades.
- The instructor can grade a student who submitted nothing. The grade is stored on an unsubmitted
  (attempt 0) row, so no late penalty applies; on group work it goes to the group leader's row.
- **Late penalty:** if the submission was late and the assignment's policy is *Accept with penalty*,
  the stored score is `raw × (1 − penalty%)`; the deducted amount is stored and shown.
- With a rubric, the score is the sum of the criterion scores, each bounded by its maximum. Rubric
  maxima must add up to the assignment's maximum grade.

## Student reports

The instructor's report lists every enrolled student with the figures above. **Missing** there means a
countable assignment past its due date with nothing handed in, a saved draft included (the gradebook
shows such a draft as *Draft*). A student is flagged as needing attention when work is missing,
attendance is below 70 %, the average grade is below 50 %, or they never signed in or have not for 14 days.
Deactivated accounts are listed but never flagged. Lessons and assignments are the countable ones;
attendance lists classes and events that have started or already have records. PDF exports contain
only returned scores and feedback. A single student's PDF also leaves out the attention flags, so it can
be handed to that student, and lists every lesson and class. The class PDF is for the instructor and
shows each student's lessons and classes as charts only.

The report overview and the first page of the class PDF list the **lessons taught** (countable lessons
whose class time has passed, with the class date including moves; cancelled ones are marked) and the
**assignments given** (with the publication date, else when the assignment was published or created).

## Student activity

The browser reports which application page a student has open; instructors are not tracked, and no
address or browser details are stored. A **visit** is one opening of a page (reopening it within two
minutes is the same visit). **Active time** is approximate: while the page is visible and the student
used the mouse or keyboard in the last five minutes, a signal is sent every 30 seconds and the server
adds the time between signals (gaps over 90 seconds add nothing). Watching a video without touching
anything therefore stops counting after five minutes. The report shows a course's own pages plus the
pages that span courses (dashboard, calendar and so on). Tracking starts with the version that
introduced it; sign-ins, completions and submissions have earlier history.

## Week states on the timeline

| State | Rule |
|-------|------|
| Locked | week is a draft, or its *available from* date is in the future |
| Completed | open, has at least one countable item, and every countable item is complete |
| Current | open and equal to the current week |
| Available | any other open week |

**Current week:** if the course has a start date, `floor((today − start) / 7) + 1` capped to the
course duration (none before the start date). Without a start date, the first open week that is
not completed.

## Assignment states shown to students

| State | Meaning |
|-------|---------|
| Not Started | no saved work |
| Draft | work saved but not submitted |
| Submitted | submitted on time, waiting for review |
| Late | submitted after the due date, waiting for review |
| Under Review | the instructor opened or drafted a review |
| Graded | review returned with a grade |
| Revision Requested | feedback returned; the student may edit and resubmit (even after the deadline) |

The gradebook additionally shows **Missing** for published assignments past their due date with no
submission.
