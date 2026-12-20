import {
  Activity,
  FolderTree,
  LayoutDashboard,
  Settings,
  Sparkles,
  type LucideIcon,
} from 'lucide-react';

export type PageId = 'overview' | 'explorer' | 'cleanup' | 'activity' | 'settings';

export interface PageEntry {
  id: PageId;
  label: string;
  icon: LucideIcon;
  /** Cleanup becomes available once the registry reports a module. */
  available: boolean;
}

export const PAGES: readonly PageEntry[] = [
  { id: 'overview', label: 'Overview', icon: LayoutDashboard, available: true },
  { id: 'explorer', label: 'Explorer', icon: FolderTree, available: true },
  { id: 'cleanup', label: 'Cleanup', icon: Sparkles, available: false },
  { id: 'activity', label: 'Activity', icon: Activity, available: true },
  { id: 'settings', label: 'Settings', icon: Settings, available: true },
];

export const DEFAULT_PAGE: PageId = 'overview';
