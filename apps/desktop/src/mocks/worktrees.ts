import type { Item, FactValue, Presentation } from '../lib/ipc';

export const WORKTREES = 'git-worktrees';
export const layout: Presentation = {
  groupBy: 'repository',
  columns: ['pr', 'commitDate'],
  sections: ['worktree', 'prunable', 'orphaned'],
};

export function worktrees(lookup: boolean, days: number): Item[] {
  const checkout = (
    repository: string,
    branch: string,
    age: number,
    bytes: number,
    pr: number | null,
    dirty = false,
  ): Item => {
    const repo = '/Users/demo/src/' + repository;
    const path = '/Users/demo/.codex/worktrees/' + branch;
    const date = new Date(Date.UTC(2026, 8, 18 - age)).toISOString();
    const merged = lookup && pr !== null;
    const contained = branch === 'fix/sidebar';
    const level = dirty ? 'keep' : merged || contained ? 'safe' : age >= days ? 'review' : 'keep';
    const link: FactValue = merged
      ? {
          type: 'link',
          value: {
            label: '#' + pr + ' MERGED',
            url: 'https://github.com/demo/' + repository + '/pull/' + pr,
          },
        }
      : { type: 'text', value: 'Unknown' };
    const text = dirty
      ? '2 changed, 1 untracked'
      : merged
        ? 'Pull request merged at this commit'
        : contained
          ? 'Commit is in the default branch'
          : level === 'review'
            ? 'Last commit at least ' + days + ' days ago'
            : 'No confirmed merge and no evidence of inactivity';
    return {
      id: WORKTREES + ':' + path,
      module: WORKTREES,
      kind: 'worktree',
      title: branch,
      subtitle: path,
      path,
      size: { bytes, estimated: false },
      lastUsed: date,
      verdict: { level, reasons: [{ code: level, text }] },
      facts: [
        { key: 'repository', label: 'Repository', value: { type: 'path', value: repo } },
        { key: 'branch', label: 'Branch', value: { type: 'text', value: branch } },
        { key: 'commitDate', label: 'Last commit', value: { type: 'date', value: date } },
        { key: 'modified', label: 'Modified', value: { type: 'count', value: dirty ? 2 : 0 } },
        { key: 'untracked', label: 'Untracked', value: { type: 'count', value: dirty ? 1 : 0 } },
        { key: 'ahead', label: 'Ahead', value: { type: 'count', value: 0 } },
        { key: 'behind', label: 'Behind', value: { type: 'count', value: 2 } },
        { key: 'contained', label: 'In default branch', value: { type: 'flag', value: contained } },
        { key: 'pr', label: 'Pull request', value: link },
      ],
      actions:
        level === 'keep'
          ? []
          : [
              {
                id: 'remove',
                label: 'Remove worktree',
                estimatedFree: bytes,
                options: [
                  {
                    id: 'deleteBranch',
                    label: 'Also delete the local branch permanently',
                    default: false,
                    force: false,
                  },
                ],
              },
            ],
    };
  };
  return [
    checkout('atlas', 'feature/search', 48, 4_530_000_000, 42),
    checkout('studio', 'fix/sidebar', 11, 2_120_000_000, 28),
    checkout('atlas', 'feature/editor', 2, 1_660_000_000, null, true),
    checkout('studio', 'refactor/icons', 54, 845_000_000, null),
  ];
}
