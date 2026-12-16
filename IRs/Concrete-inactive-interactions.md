# Inactive interaction: fetching beyond the code size

This example explains how the existing ADD component can fetch implicit STOP
after the last code byte without accessing a nonexistent code word. It uses
ordinary fixed permutation ports; no optional-port primitive is required.
The [opcode guide](Concrete-opcodes.md) defines components and visits.

This describes the current implementation. A
[deferred optimization](Concrete-optimization-backlog.md#opt-001-zero-padded-execution-code)
will move EOF handling into a zero-padded execution view during the next
optimization pass; it has not been applied here.

## Resource record

A code-memory record has nine 64-bit fields:

`R(K, q, τ, W) = (1, 5, K, q, τ, w₀, w₁, w₂, w₃)`.

Here channel flag 1 selects a resource history, namespace 5 selects raw code,
K is the code handle, q is the 32-byte word index, τ is its timestamp, and
W is the code word represented by four low-first scalar limbs. The byte
order inside W is EVM big-endian order. These numbers are not component IDs.
The [Lean record constructor](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/Components.lean#L46-L48)
defines this tuple.

An active read receives R(K, q, τ, W), requires τ < t for the current
component clock t, and sends R(K, q, t, W). The value is preserved and its
history timestamp advances. The surrounding declaration and other visits
authenticate W by matching those history endpoints.

## Fetch construction

Let p be the incoming execution-control PC and N the code size. Recall that
[this PC points immediately after the current opcode](Concrete-opcodes.md#opcode-step).
For an ordinary sequential opcode it is the next byte to fetch.

Define a = 1 when p < N, and a = 0 otherwise. Define q = floor(p / 32), and
let β(W, p mod 32) extract the byte at that position in W. The component has
the following fixed construction:

| Quantity | Constraint or port value |
|---|---|
| Fetch-active bit | a = [p < N], computed by the circuit |
| Next dispatch byte | b = a·β(W, p mod 32) |
| Code receive | R(K, q, τ, W) |
| Code send | R(K, q, select(a, t, τ), W) |
| Code timestamp guard | a·[τ ≥ t] = 0 |

`select(a, t, τ)` means t when a = 1, and τ when a = 0. The products here
denote Boolean gating. N and p come from owned execution control and its
code-binding invariant; the witness cannot independently choose a.

The implementation computes the
[active bit and masked byte](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/Components.lean#L54-L63),
uses them in the [ADD/binary circuit and timestamp guard](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/Components.lean#L69-L91),
and emits the [code ports with the selected timestamp](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/Components.lean#L99-L110).

When a = 1, this is an ordinary authenticated read. When a = 0, its send
and receive are identical, the timestamp guard imposes no condition, and
the dispatch byte is zero independently of W.

## Concrete ADD at the end of code

Suppose a valid prefix has already fetched ADD at byte 31 of a 32-byte code
sequence. Its next byte position is therefore p = N = 32. Assume the
incoming ADD state is:

| Field | Value |
|---|---:|
| Run | 1 |
| Frame | 7 |
| Code handle K | 42 |
| Component clock t | 10 |
| Fetch PC p | 32 |
| Code size N | 32 |
| Remaining gas | 100 |
| Stack height | 2 |
| Top stack value | 5, previous timestamp 2 |
| Lower stack value | 7, previous timestamp 1 |
| Paid memory extent | 0 |

Only code word q = 0 contains bytes of this code. Nevertheless, this ADD
component's fixed code-port index is q = floor(32 / 32) = 1. There is no
declared code word at that index.

For the unused private code input, choose W with every bit equal to one,
so β(W, 0) = 255. Choose its unused timestamp τ = 999. These choices are
deliberately inconsistent with a real read at clock 10: no read is intended.
Let M = 2⁶⁴ − 1. The actual code tuples are:

```text
receive: (1, 5, 42, 1, 999, M, M, M, M)
send:    (1, 5, 42, 1, 999, M, M, M, M)
```

Both equalities follow from a = [32 < 32] = 0. In particular, the send
uses τ = 999 rather than t = 10. The timestamp guard is
0·[999 ≥ 10] = 0, so it does not require 999 < 10. The next dispatch is
0·255 = 0: STOP, irrespective of the dummy word's contents.

ADD's two stack interactions are still active. The top slot at key 1 retains
5 and advances from timestamp 2 to 10. The lower slot at key 0 changes from
7 to 12 and advances from timestamp 1 to 10. The stack height becomes 1,
gas becomes 97, and the control clock and PC become 11 and 33 respectively.

Using the execution-control order
`(2, dispatch, run, clock, frame, code, PC, gas, height, codeSize, paidWords)`,
the control transition is:

```text
receive: (2, 0x01, 1, 10, 7, 42, 32, 100, 2, 32, 0)
send:    (2, 0x00, 1, 11, 7, 42, 33,  97, 1, 32, 0)
```

The [STOP component](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/Fault.lean#L208-L219)
consumes that actual outgoing control record and emits a successful frame halt
with 97 gas and empty return data. It does not fetch byte 33. ADD was already
authenticated by its predecessor; this visit's code ports concern its successor,
not its own opcode byte.

## Why the dummy record needs no declaration

Write S for all sent messages and T for all received messages. The PermCS
condition is equality of these multisets, including the enclosing boundary.
If one visit adds the same record R to both sides, then
S ⊎ {R} = T ⊎ {R} exactly when S = T. This holds for any R, including one
that names a nonexistent memory key.

The pair contributes zero net multiplicity for every possible tuple. It
cannot supply an unmatched real read or consume an unmatched real write
elsewhere. It does not authenticate W, create a memory cell, or claim a
valid timestamp. One can remove all such equal pairs before interpreting
the remaining active messages as strictly advancing resource histories.

The local circuit must also prevent dummy data from affecting the opcode
result. Here b is forced to zero when a = 0, and ADD's arithmetic depends
on its authenticated stack inputs, not on W or τ. Cancellation alone would
not justify using an arbitrary dummy word as a real opcode byte.

## Bounds, partial words and physical cost

For p < N, a is forced to 1. The component must then satisfy τ < t and emit
the updated timestamp t, so its read cannot cancel internally. W must match
the actual code history; a false declaration or an arbitrary byte is not
authorized by this construction.

The same rule handles EOF inside a partially filled final word. For example,
p = N = 17 still forces b = 0 even though q = 0 is an existing code word.
The bytes beyond N are irrelevant. More generally, every p ≥ N yields STOP;
the ADD circuit retains its ordinary PC/clock overflow checks.

ADD still has four receive and four send ports: execution control, two stack
histories and one code history. The inactive pair therefore retains its fixed
port/witness cost. It avoids an unnecessary authenticated resource access;
it does not remove those physical slots. Only the code timestamp needs a
conditional port selection: namespace, owner, index and all four value limbs
are the same on both sides in either branch.
