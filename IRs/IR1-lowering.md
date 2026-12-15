# IR1 → IR0. One tagged permutation

[IR1 commands](IR1.md) · [IR0 target](IR0.md) · [Implementation](../ZoltraakEVM/ZkEvm/IR/Levels.lean#L59-L65) · [Equivalence proof](../ZoltraakEVM/ZkEvm/IR/Levels.lean#L88-L100)

## Construction

For each key, imagine a chain of versions of its value. Each access takes the last version and issues the next. A version is represented by a [cell token](IR0.md#cell-token) containing the key, time and value. Different resources receive disjoint tags. Balance pairs each version with its unique consumer, and increasing times exclude cycles.

**Theorem (lower10_iff).** An IR1 [resource program](IR1.md#resource-program) holds exactly when its IR0 [channel](IR0.md#channel) admits a balanced pair of message lists. Each `both` combines the two channels with disjoint tags. Each `choose` keeps the private witness and its predicate in the local check.

| Operation | Consumed value | Issued value |
|---|---|---|
| Read key reply | reply | reply |
| Write key value | Previous value supplied by the witness | value |
| Exchange key expected replacement | expected | replacement |

Each touched key starts at time zero. Its final token closes the chain.

## Representation and cost

A [RAMlet](IR1.md#ramlet) starts at a default value and hides its final contents. Ordinary KV binds both [stores](IR1.md#store), preserves untouched keys and requires no ordering on keys. For each touched key supply a unique initial and final token. In Lean the support is computed by equality and deduplication. A circuit still has to justify support uniqueness and boundary authentication.

Each access consumes (namespace, key, previous time, old value) and produces (namespace, key, current time, new value). The previous time must be earlier. Reads require equal values. Each projected history fixes the access order. The namespace includes the resource kind and instance, with the frame ID for local resources. The choice of read, write or exchange is a local operation flag. Including that flag in token identity would prevent a read from consuming a write.

For each channel i let Sᵢ contain initial and issued tokens and Tᵢ contain consumed and final tokens. The central theorem is

    ⊎ᵢ tagᵢ(Sᵢ) = ⊎ᵢ tagᵢ(Tᵢ)   ⇔   ∀ i, Sᵢ = Tᵢ

where equality is multiset equality. Projecting a balanced union recovers each balance, including multiplicities. Conversely the independent witnesses concatenate. [Tagged.combine_iff](../ZoltraakEVM/ZkEvm/Tagged.lean) proves the binary rule, which can be nested. [Tagged.resources_iff](../ZoltraakEVM/ZkEvm/ResourceChannels.lean) instantiates it for KV, RAMlet and Stacklet together, with different key and value types allowed. The sum constructors are trusted tags in Lean. A physical encoding must enforce disjoint tags, canonical payloads and valid padding.

For Aᵢ accesses and Dᵢ distinct touched cells per channel, each side has Σᵢ(Aᵢ + Dᵢ) tokens. Sharing removes separate balance obligations. It does not reduce that token count. Compare field widths, padding and metadata traffic before choosing one physical table over several. A RAMlet request transfers one typed cell. Cell and continuation widths depend on the application.

## Joining control and resources

[Control tickets](IR0.md#control-ticket) connect [visits](Conformations.md#visit). Each visit advances the clock and numbers its [commands](IR4.md#command). This binds the resource projections to execution order even when rows are grouped by component.

[Program.target_iff](../ZoltraakEVM/ZkEvm/IR/Program.lean) splits the single balance into tickets, ordered packets and the compiled resource channel. The proof uses the same numbered packet list for the component output and resource input. [Program.correct](../ZoltraakEVM/ZkEvm/IR/Program.lean) then connects this target to the top-level program.

The [upstream adapter](../ZoltraakEVM/Integration/Hierarchy.lean) provides three results.

* `boundedIR` gives soundness for any control capacity. Completeness follows when the selected visits fit.
* `linked_iff_fused` proves that the linked upstream predicate at a given capacity is equivalent to a single tagged balance with the same visit bounds.
* `hierarchy_iff` gives exact equivalence with existence of some finite control capacity. One successful source execution is enough.

The upstream program bounds visits per control component, including boot. The resource channel is checked at the private service boundary. It has no physical helper-row limit here. Encoding all auxiliary histories as bounded components, authenticating external state and implementing a concrete instruction set remain separate work.

[All levels](README.md)
