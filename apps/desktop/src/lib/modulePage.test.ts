import { describe, it, expect } from 'vitest';
import { groupItems } from './modulePage';
import { worktrees } from '../mocks/worktrees';

describe('declarative module page', () => {
  it('groups facts, keeps sections ordered and retains items with missing metadata', () => {
    const items = worktrees(true, 30);
    const groups = groupItems(
      [...items, { ...items[0], id: 'unknown', facts: [], kind: 'extra' }],
      { columns: ['pr'], groupBy: 'repository', sections: ['worktree', 'prunable'] },
    );
    expect(groups.map((g) => g.title)).toContain('/Users/demo/src/atlas');
    expect(groups.flatMap((g) => g.items)).toHaveLength(items.length + 1);
    expect(groups[groups.length - 1]?.title).toBe('Other');
  });
});
