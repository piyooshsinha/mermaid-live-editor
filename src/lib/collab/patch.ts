/**
 * Turning a whole-document string into the smallest edit that produces it.
 *
 * The editor hands us the complete new text, but writing that straight into a
 * `Y.Text` as delete-all-then-insert would destroy the very thing a CRDT is
 * for: two people typing in different parts of the same diagram would clobber
 * each other on every keystroke, and every remote cursor would jump to the
 * start. Narrowing the write to the span that actually changed keeps
 * concurrent edits in disjoint ranges, which is what lets them merge.
 */

export interface TextPatch {
  /** Offset at which the change begins. */
  index: number;
  /** How many characters to remove at `index`. */
  remove: number;
  /** Text to insert there. */
  insert: string;
}

/**
 * The single replacement that turns `before` into `after`.
 *
 * Found by trimming the common prefix and suffix, which is the same shape of
 * diff a text editor produces for ordinary typing, pasting and deleting — the
 * cases that matter here. A `remove` and `insert` that are both empty means
 * the strings already match.
 */
export const diffText = (before: string, after: string): TextPatch => {
  if (before === after) {
    return { index: 0, insert: '', remove: 0 };
  }

  let prefix = 0;
  const shortest = Math.min(before.length, after.length);
  while (prefix < shortest && before[prefix] === after[prefix]) {
    prefix += 1;
  }

  // Suffix scan stops at the prefix so the two never overlap on a string that
  // repeats, e.g. "aa" -> "aaa", where a naive scan would count the same
  // characters twice and produce a negative-length removal.
  let suffix = 0;
  while (
    suffix < shortest - prefix &&
    before[before.length - 1 - suffix] === after[after.length - 1 - suffix]
  ) {
    suffix += 1;
  }

  return {
    index: prefix,
    insert: after.slice(prefix, after.length - suffix),
    remove: before.length - prefix - suffix
  };
};
