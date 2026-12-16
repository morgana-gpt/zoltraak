# Inactive interaction: source failure

## Definition 1. Inactive history pair

A code-memory record is R(K,q,τ,W) =
(1,5,K,q,τ,w₀,w₁,w₂,w₃), using the [memory-history definition](Concrete-resources.md#memory-history).
An **inactive history pair** sends and receives exactly the same record.
Its two contributions cancel from the complete permutation equation. This
neither initializes a cell nor authenticates its value or timestamp.

An active read instead receives R(K,q,τ,W), requires τ<t and sends
R(K,q,t,W). Its matching declaration and other visits authenticate W.
Only the outgoing timestamp needs selection when the value is unchanged;
masking every field of the record would be redundant.

## Definition 2. Performed operation

For the pessimistic ADD component, **performed** is one exactly when gas≥3
and 2≤stackHeight≤1024. The component accepts either a genuine source failure
(performed=0) or a completed addition followed by an undefined opcode
(performed=1). Both emit the existing shared fault tag 65536. The former
leaves operand histories unchanged; the latter completes their actual
updates before the exceptional halt.

The code read is active exactly when performed=1. Its next dispatch byte is
performed·β(W,PC mod32), where β extracts a big-endian byte. A source failure
therefore cannot use an arbitrary private code word as an authenticated
successor. A completed operation reads the real execution word and checks
that its successor is undefined before using this pessimistic component.

## Definition 3. Concrete source-failure visit

Take run=1, frame=7, codeHandle=42, clock=10, PC=32, gas=0,
stackHeight=2, semantic codeSize=32 and paidWords=0. Let the unused private
code word have all four limbs 2⁶⁴−1 and its timestamp be 999. The actual code
ports are identical:

```text
receive: (1,5,42,1,999,M,M,M,M)
send:    (1,5,42,1,999,M,M,M,M),  M=2⁶⁴−1
```

They need no declaration and impose no 999<10 guard because the source
operation cannot pay ADD's fee. The operand ports likewise cancel unchanged.
The outgoing control record has fault65536, clock11, PC32, gas0 and height2.
The shared fault component consumes that control and emits status2 with empty
return data. Fixed physical ports remain present even though their messages
cancel.

This result follows from the source-failure condition, independently of EOF.
For the same state with gas100, the operation is performed and cannot use
the dummy record: it requires previousTimestamp<10 and an authenticated
execution word. After code preparation, word1 exists as zero padding. ADD
reads it, advances its timestamp, emits STOP, writes the actual sum and
charges three gas.

## Definition 4. Padding and conditional accesses

Ordinary EOF handling now uses the [zero-padded execution view](Concrete-execution-padding.md),
not an inactive fetch. The earlier implementation compared PC<N and cancelled
the code pair after EOF; that historical construction has been removed from
sequential fetch. PUSH similarly reads real zero-padded immediate bytes.

Inactive pairs remain useful for genuine source failures, unused second words,
conditional storage/manifest accesses and the optional extra zero declaration
when the final original code word is partial. Complete boundary equality is
S⊎{R}=T⊎{R} exactly when S=T. This identity allows cancellation but cannot
make dummy data a valid semantic input. Every consumer must still gate its
result or bind the active data through genuine resource matching.
