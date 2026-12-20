import { useQuery } from '@tanstack/react-query';
import { useMemo, useState } from 'react';
import AppShell from './components/AppShell';
import { getAppInfo, modulesList, type NodeId } from './lib/ipc';
import { DEFAULT_PAGE, PAGES, type PageId } from './lib/pages';
import ActivityPage from './pages/ActivityPage';
import CleanupPage from './pages/CleanupPage';
import ExplorerPage from './pages/ExplorerPage';
import SettingsPage from './pages/SettingsPage';
import OverviewPage from './pages/OverviewPage';

interface Route {
  page: PageId;
  node?: NodeId;
  module?: string;
}

export default function App() {
  const [route, navigate] = useState<Route>({ page: DEFAULT_PAGE });
  const { page } = route;
  const info = useQuery({ queryKey: ['appInfo'], queryFn: getAppInfo, staleTime: Infinity });
  // The sidebar and both module screens share the same registry query.
  const modules = useQuery({ queryKey: ['modules'], queryFn: modulesList, staleTime: 0 });
  const hasModules = (modules.data?.length ?? 0) > 0;
  const pages = useMemo(
    () =>
      PAGES.map((entry) => (entry.id === 'cleanup' ? { ...entry, available: hasModules } : entry)),
    [hasModules],
  );
  const versionLabel =
    info.data !== undefined
      ? `v${info.data.version}`
      : info.error !== null
        ? String(info.error)
        : '…';

  return (
    <AppShell
      page={page}
      pages={pages}
      onNavigate={(page) => navigate({ page })}
      versionLabel={versionLabel}
    >
      {/* One page at a time, which is what lets the Activity screen re-read the record on
          every open rather than being told to: leaving the Explorer unmounts it. */}
      {page === 'explorer' ? (
        <ExplorerPage initialNode={route.node} />
      ) : page === 'activity' ? (
        <ActivityPage />
      ) : page === 'cleanup' ? (
        <CleanupPage initialModule={route.module} />
      ) : page === 'settings' ? (
        <SettingsPage hasDemo={modules.data?.some((module) => module.id === 'demo') ?? false} />
      ) : (
        <OverviewPage
          onExplore={(node) =>
            navigate((current) =>
              current.page === 'overview' ? { page: 'explorer', node } : current,
            )
          }
          onCleanup={(module) => navigate({ page: 'cleanup', module })}
        />
      )}
    </AppShell>
  );
}
