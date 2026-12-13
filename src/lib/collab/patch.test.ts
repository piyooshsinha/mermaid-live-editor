import { describe, expect, it } from 'vitest';
import { diffText } from './patch';

/** Applies a patch the way `Y.Text` would, so the diff can be checked end to end. */
const apply = (before: string, after: string): string => {
  const { index, insert, remove } = diffText(before, after);
  return before.slice(0, index) + insert + before.slice(index + remove);
};

describe('diffText', () => {
  it('reports no change for identical text', () => {
    expect(diffText('graph TD', 'graph TD')).toEqual({ index: 0, insert: '', remove: 0 });
  });

  it('narrows an append to the appended text', () => {
    expect(diffText('graph TD', 'graph TD\n  A-->B')).toEqual({
      index: 8,
      insert: '\n  A-->B',
      remove: 0
    });
  });

  it('narrows an edit in the middle to that span', () => {
    // Only the node label changed; the surrounding lines must be left alone so
    // a collaborator editing them is not overwritten.
    const before = 'graph TD\n  A[Start]-->B\n  B-->C';
    const after = 'graph TD\n  A[Begin]-->B\n  B-->C';
    const patch = diffText(before, after);
    expect(patch.insert).toBe('Begin');
    expect(patch.remove).toBe(5);
    expect(apply(before, after)).toBe(after);
  });

  it('handles deletion', () => {
    expect(apply('graph TD\n  A-->B', 'graph TD')).toBe('graph TD');
    expect(diffText('graph TD\n  A-->B', 'graph TD')).toEqual({
      index: 8,
      insert: '',
      remove: 8
    });
  });

  it('does not double-count repeated characters at the boundary', () => {
    // "aa" -> "aaa": prefix and suffix scans would overlap on the same
    // characters, which previously yielded a negative removal length.
    const patch = diffText('aa', 'aaa');
    expect(patch.remove).toBeGreaterThanOrEqual(0);
    expect(apply('aa', 'aaa')).toBe('aaa');
    expect(apply('aaa', 'aa')).toBe('aa');
  });

  it('round-trips a replacement of the whole document', () => {
    expect(apply('graph TD\n A-->B', 'sequenceDiagram\n Alice->>Bob: hi')).toBe(
      'sequenceDiagram\n Alice->>Bob: hi'
    );
  });

  it('round-trips arbitrary edits', () => {
    const samples = ['', 'a', 'abc', 'graph TD', 'graph LR\n  X-->Y', 'aaaa', 'abcabc'];
    for (const before of samples) {
      for (const after of samples) {
        expect(apply(before, after)).toBe(after);
      }
    }
  });
});
