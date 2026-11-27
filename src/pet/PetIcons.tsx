import type { ReactNode } from 'react'

interface IconProps { className?: string }

function Icon({ className, children }: IconProps & { children: ReactNode }) {
  return (
    <svg className={`pet-icon${className ? ` ${className}` : ''}`} viewBox="0 0 24 24" fill="none"
      stroke="currentColor" strokeWidth={1.7} strokeLinecap="round" strokeLinejoin="round"
      aria-hidden="true" focusable="false">
      {children}
    </svg>
  )
}

export function TodoIcon({ className }: IconProps) {
  return (
    <Icon className={className}>
      <path d="M4 6.5 5.6 8 8.4 5" /><path d="M11.5 6.5H20" />
      <path d="M4 12.5 5.6 14 8.4 11" /><path d="M11.5 12.5H20" />
      <path d="M4 18.5 5.6 20 8.4 17" /><path d="M11.5 18.5H20" />
    </Icon>
  )
}

export function CoachIcon({ className }: IconProps) {
  return (
    <Icon className={className}>
      <path d="M16 7h6v6" /><path d="m22 7-8.5 8.5-5-5L2 17" />
    </Icon>
  )
}

export function PluginIcon({ className }: IconProps) {
  return (
    <Icon className={className}>
      <path d="M9 3h6v4a3 3 0 0 0 3 3h3v6h-4a3 3 0 0 0-3 3v2H9v-2a3 3 0 0 0-3-3H3V9h3a3 3 0 0 0 3-3z" />
      <path d="M9 9h6v6H9z" />
    </Icon>
  )
}

export function StoreIcon({ className }: IconProps) {
  return (
    <Icon className={className}>
      <path d="M4 9h16l-1.4-5.2A2 2 0 0 0 16.7 2H7.3a2 2 0 0 0-1.9 1.8z" />
      <path d="M5 9v10a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V9" />
      <path d="M9 13h6" />
    </Icon>
  )
}

export function SettingsIcon({ className }: IconProps) {
  return (
    <Icon className={className}>
      <path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z" />
      <circle cx="12" cy="12" r="3" />
    </Icon>
  )
}

export function LockOpenIcon({ className }: IconProps) {
  return (
    <Icon className={className}>
      <rect x="5" y="10.5" width="14" height="10" rx="2.2" />
      <path d="M8.5 10.5V8a3.5 3.5 0 0 1 6.6-1.6" />
    </Icon>
  )
}

export function LockClosedIcon({ className }: IconProps) {
  return (
    <Icon className={className}>
      <rect x="5" y="10.5" width="14" height="10" rx="2.2" />
      <path d="M8.5 10.5V8a3.5 3.5 0 0 1 7 0v2.5" />
    </Icon>
  )
}

export function ChatIcon({ className }: IconProps) {
  return (
    <Icon className={className}>
      <path d="M20 15a3 3 0 0 1-3 3H8l-4 3v-3.6A3 3 0 0 1 3 15V6a3 3 0 0 1 3-3h11a3 3 0 0 1 3 3z" />
      <path d="M8 9.5h.01M12 9.5h.01M16 9.5h.01" />
    </Icon>
  )
}

export function SparkleIcon({ className }: IconProps) {
  return (
    <Icon className={className}>
      <path d="M12 3.2l1.55 5.25L18.8 10l-5.25 1.55L12 16.8l-1.55-5.25L5.2 10l5.25-1.55z" />
      <path d="M18.4 15.6l.55 1.85 1.85.55-1.85.55-.55 1.85-.55-1.85-1.85-.55 1.85-.55z" />
    </Icon>
  )
}

export function ChevronRightIcon({ className }: IconProps) {
  return (
    <Icon className={className}>
      <path d="m9 6 6 6-6 6" />
    </Icon>
  )
}

export function CloseIcon({ className }: IconProps) {
  return (
    <Icon className={className}>
      <path d="m6 6 12 12M18 6 6 18" />
    </Icon>
  )
}

export function ExitIcon({ className }: IconProps) {
  return (
    <Icon className={className}>
      <path d="M12 3v9" /><path d="M6.3 6.3a8 8 0 1 0 11.4 0" />
    </Icon>
  )
}
