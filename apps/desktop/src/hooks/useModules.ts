// Overview and Cleanup listen for module states. Cleanup also reads the items
// and starts any discoveries that have never run.

import { useQuery, useQueryClient, type UseQueryResult } from '@tanstack/react-query';
import { useCallback, useEffect, useRef } from 'react';
import {
  cleanupItems,
  modulesList,
  modulesRefresh,
  onModulesState,
  type ItemsPage,
  type ModuleView,
} from '../lib/ipc';

export interface ModulesController {
  modules: UseQueryResult<ModuleView[]>;
  items: UseQueryResult<ItemsPage>;
  /** Starts a discovery of `ids` (every module when there are none). */
  refresh: (ids?: string[]) => Promise<void>;
}

/**
 * Both queries have `staleTime: 0`, which is the Activity query's rule and not the tree's.
 * Discovery can finish while both pages are unmounted. Reread the registry
 * and items on each visit. Both commands are lookups in memory.
 */
export function useModuleList() {
  const client = useQueryClient();
  const modules = useQuery({ queryKey: ['modules'], queryFn: modulesList, staleTime: 0 });
  const reread = useCallback(() => {
    void client.invalidateQueries({ queryKey: ['modules'] });
    void client.invalidateQueries({ queryKey: ['cleanupItems'] });
  }, [client]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let gone = false;
    void onModulesState(reread)
      .then((stop) => {
        if (gone) stop();
        else {
          unlisten = stop;
          // A running discovery may have finished between mount and subscription.
          reread();
        }
      })
      .catch(() => undefined);
    return () => {
      gone = true;
      unlisten?.();
    };
  }, [reread]);

  const refresh = useCallback(
    async (ids?: string[]) => {
      await modulesRefresh(ids);
      reread();
    },
    [reread],
  );

  return { modules, refresh };
}

/** Cleanup discovers idle modules on entry. Overview waits for a user action. */
export function useModules(): ModulesController {
  const { modules, refresh } = useModuleList();
  const items = useQuery({
    queryKey: ['cleanupItems'],
    queryFn: () => cleanupItems(),
    staleTime: 0,
  });

  // A module nobody has asked yet is asked once, when the list first arrives. Once per
  // mount: a module that is idle again later is one the backend forgot, which it does not.
  const asked = useRef(false);
  useEffect(() => {
    if (asked.current || modules.data === undefined) return;
    const idle = modules.data.filter((module) => module.status === 'idle').map((m) => m.id);
    asked.current = true;
    if (idle.length > 0) void refresh(idle);
  }, [modules.data, refresh]);

  return { modules, items, refresh };
}
