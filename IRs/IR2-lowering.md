# IR2 → IR1. Lower Stacklets

[IR2 commands](IR2.md) · [IR1 target](IR1.md) · [Implementation](../ZoltraakEVM/ZkEvm/IR/Levels.lean#L50-L57) · [Equivalence proof](../ZoltraakEVM/ZkEvm/IR/Levels.lean#L74-L86)

## Representation

Number a [Stacklet](IR2.md#stacklet)'s cells from the bottom, starting at zero. A list of height h is represented by h and a [RAMlet](IR1.md#ramlet) if the value at each depth i from the top equals the cell at address h − 1 − i for every i < h. Cells at addresses ≥ h are unrestricted. Lean defines this invariant recursively in [Stored and rep](../ZoltraakEVM/ZkEvm/IR/Stack.lean#L47-L52).

**Theorem (lower21_iff).** A [Stacklet history](IR2.md#stacklet-history) accepts exactly when there is a valid [height and access history](../ZoltraakEVM/ZkEvm/IR/Stack.lean#L26-L42) whose RAMlet reads agree with previous writes. Other leaves carry through unchanged.

| Command at height h | RAMlet work | Next height |
|---|---|---|
| Replace m items by n, m ≤ h | m reads then n writes | h − m + n |
| Peek i, i < h | Read address h − 1 − i | h |
| Check height n | Require h = n, no access | h |
| Reset | No access | 0 |

The RAMlet starts with `none` everywhere. Live entries hold `some v`, so payload types need no distinguished default.

## Cost

Each Stacklet starts empty. Maintain height h and the live prefix of a bottom-indexed RAMlet. For a replacement of x by y, check the top |x| cells in descending order, then write y bottom first beginning at h − |x|. Check underflow before subtraction. An application can impose a height limit separately. A peek reads one cell and a height check uses none. Stale words above the height are unobservable.

[Stack.correct](../ZoltraakEVM/ZkEvm/IR/Stack.lean) handles arbitrary payload types, including saved contexts, key-value pairs and marker heights. [Stack.cost](../ZoltraakEVM/ZkEvm/IR/Cost.lean) counts exactly |x| + |y| data accesses per replacement. Reset sets height to zero without an access. The height chain is checked locally by the emitted history. Encoding this chain in fixed-size physical components is a separate cost.

[All levels](README.md)
