import {
  IconActivity,
  IconAdjustmentsHorizontal,
  IconAlertTriangle,
  IconCheck,
  IconChevronDown,
  IconChevronLeft,
  IconChevronRight,
  IconCopy,
  IconDownload,
  IconExternalLink,
  IconFilePlus,
  IconFocus2,
  IconFolder,
  IconFolderPlus,
  IconHistory,
  IconInfoCircle,
  IconKeyboard,
  IconLayoutSidebarRightCollapse,
  IconLayoutSidebarRightExpand,
  IconLogout,
  IconMenu2,
  IconPalette,
  IconPencil,
  IconPlus,
  IconRefresh,
  IconRotate2,
  IconSearch,
  IconTrash,
  IconUpload,
  IconUser,
  IconX,
} from '@tabler/icons-react'

export interface IconProps {
  size?: number
  className?: string
}

const DEFAULT_SIZE = 15
const DEFAULT_STROKE = 1.75

export function RefreshIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconRefresh size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function SlidersIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconAdjustmentsHorizontal size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function CrosshairIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconFocus2 size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function CloseIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconX size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function MenuIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconMenu2 size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function ExternalLinkIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconExternalLink size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function SearchIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconSearch size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function PaletteIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconPalette size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function PanelRightOpenIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconLayoutSidebarRightExpand size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function PanelRightCloseIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconLayoutSidebarRightCollapse size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function TrashIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconTrash size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function EditIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconPencil size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function HistoryIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconHistory size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function RotateResetIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconRotate2 size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function FolderIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconFolder size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function FolderPlusIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconFolderPlus size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function FilePlusIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconFilePlus size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function PlusIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconPlus size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function ChevronLeftIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconChevronLeft size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function ChevronRightIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconChevronRight size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function ChevronDownIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconChevronDown size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function CheckIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconCheck size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function DownloadIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconDownload size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function UploadIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconUpload size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function LogoutIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconLogout size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function AlertIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconAlertTriangle size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function UserIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconUser size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function InfoIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconInfoCircle size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function KeyboardIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconKeyboard size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function ActivityIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconActivity size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}

export function CopyIcon({ size = DEFAULT_SIZE, className }: IconProps) {
  return <IconCopy size={size} stroke={DEFAULT_STROKE} className={className} aria-hidden="true" />
}
