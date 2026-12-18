# Empty-code property lookup source correction

The child resolver previously attempted to read an immutable delegation
property for ordinary empty code under handle 0. Its once-only empty anchor
needs a separate authorization that the complete message boundary does not
supply. Creating a private packet or an initial property row would bypass
that ownership obligation.

The Lean resolver now disables the property read when authenticated code size
is zero. Its existing inactive read/write pair cancels exactly. Positive-size
and native behavior keep their prior selection. The root resolver already
restricts the corresponding lookup to 23-byte code. No new boundary authority,
resource primitive or code handle is introduced.

The source export freshly compiles all 56 project modules in the resolver's
import closure with Lean 4.36.0, then exports the two resolver definitions.
The checked overlay changes only raw component 301, `call_resolve_target`.
All 855 names/IDs, inputs, outputs, zero constraints and call/port interfaces
are preserved; the delegated resolver and other 854 records remain unchanged.
The large public JSON remains on HDD, hash
`1ed5e6798b71f44ac33b26407b9e7b4b51f9782daa0573b944c54edbfd1ba421`.

All 57 attached compile/export commands exited 0; maximum child RSS was
1,647,636 KiB. [Manifest](manifest.json) and [summary](summary.json) record exact
sources, commands and hashes. No old project olean cache was imported.
Full-message replays and the newly enabled empty-transfer path still require
their execution gates; this source-export result is not that semantic proof.

Reproduce with [export_call_resolution.py](../export_call_resolution.py),
the pinned original source and a fresh external HDD output. The overlay copies
unchanged records verbatim and accepts exactly one implementation change with
the same ABI.
