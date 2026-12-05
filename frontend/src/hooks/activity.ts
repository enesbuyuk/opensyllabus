import * as React from 'react'
import { useLocation } from 'react-router'
import { activityApi } from '@/api/endpoints'
import { useUser } from '@/lib/auth'

const PING_MS = 30_000
const IDLE_MS = 5 * 60_000
const INPUT_EVENTS = ['pointerdown', 'pointermove', 'keydown', 'wheel', 'touchstart'] as const

/** Tells the server which page a student has open and that they are still using it, for the instructor's reports. */
export function useActivityTracking() {
  const { pathname } = useLocation()
  const { isAdmin } = useUser()

  React.useEffect(() => {
    if (isAdmin) return
    let lastInput = Date.now()
    let idle = false
    // Tracking must never get in the student's way, so failures are ignored.
    const send = (kind: 'view' | 'ping' | 'resume') => void activityApi.track(pathname, kind).catch(() => {})
    const onInput = () => {
      lastInput = Date.now()
      if (idle) {
        idle = false
        send('resume')
      }
    }
    const onVisibility = () => {
      if (document.visibilityState === 'hidden') {
        if (!idle) send('ping')
      } else {
        lastInput = Date.now()
        idle = false
        send('resume')
      }
    }
    send('view')
    const timer = window.setInterval(() => {
      if (document.visibilityState !== 'visible') return
      idle = Date.now() - lastInput > IDLE_MS
      if (!idle) send('ping')
    }, PING_MS)
    INPUT_EVENTS.forEach((e) => window.addEventListener(e, onInput, { passive: true, capture: true }))
    document.addEventListener('visibilitychange', onVisibility)
    return () => {
      window.clearInterval(timer)
      INPUT_EVENTS.forEach((e) => window.removeEventListener(e, onInput, { capture: true }))
      document.removeEventListener('visibilitychange', onVisibility)
      // Count the time since the last signal before leaving the page.
      if (!idle && document.visibilityState === 'visible') send('ping')
    }
  }, [pathname, isAdmin])
}
