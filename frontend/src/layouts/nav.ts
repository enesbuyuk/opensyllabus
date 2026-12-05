import {
  BarChart3,
  BookOpen,
  CalendarCheck,
  CalendarDays,
  ClipboardList,
  ClipboardCheck,
  FolderOpen,
  GraduationCap,
  LayoutDashboard,
  ListChecks,
  Megaphone,
  NotebookPen,
  ScrollText,
  Settings,
  Sheet,
  TrendingUp,
  Users,
  type LucideIcon,
} from 'lucide-react'

export interface NavItem {
  label: string
  to: string
  icon: LucideIcon
  end?: boolean
}

export const MAIN_NAV: NavItem[] = [
  { label: 'Dashboard', to: '/', icon: LayoutDashboard, end: true },
  { label: 'My Courses', to: '/courses', icon: GraduationCap },
  { label: 'Curriculum', to: '/curriculum', icon: BookOpen },
  { label: 'Assignments', to: '/assignments', icon: ListChecks },
  { label: 'Calendar', to: '/calendar', icon: CalendarDays },
  { label: 'Meeting Notes', to: '/meeting-notes', icon: NotebookPen },
  { label: 'Resources', to: '/resources', icon: FolderOpen },
  { label: 'Announcements', to: '/announcements', icon: Megaphone },
  { label: 'Progress', to: '/progress', icon: TrendingUp },
  { label: 'Settings', to: '/settings', icon: Settings },
]

export const ADMIN_NAV: NavItem[] = [
  { label: 'Course Management', to: '/admin/courses', icon: GraduationCap },
  { label: 'Student Management', to: '/admin/students', icon: Users },
  { label: 'Submission Reviews', to: '/admin/reviews', icon: ClipboardCheck },
  { label: 'Gradebook', to: '/admin/gradebook', icon: Sheet },
  { label: 'Attendance', to: '/admin/attendance', icon: CalendarCheck },
  { label: 'Student Reports', to: '/admin/reports', icon: ClipboardList },
  { label: 'Analytics', to: '/admin/analytics', icon: BarChart3 },
  { label: 'Activity Log', to: '/admin/activity', icon: ScrollText },
]
