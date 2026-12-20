import { useQuery } from '@tanstack/react-query';
import { settingsGet } from '../lib/ipc';

export function useSettings() {
  return useQuery({ queryKey: ['settings'], queryFn: settingsGet, staleTime: Infinity });
}
