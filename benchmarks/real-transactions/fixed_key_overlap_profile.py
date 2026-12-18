"""Additional public-count predicates for one historical guarded message key.

This module does not verify a proof or infer counts from an execution trace.
Its caller must conjoin these predicates with final Verifier::verify on the
EXACT reconstructed statement and typed claims passed here. No report flag,
per-message count decomposition, witness or host trace is acceptance authority.
The predicates are not wired into the existing verifier-only drivers yet.
"""

SOURCE_SHA256 = "b97ccaaf7919986f81a8808a50f5c40df53d86291fb5ca93d2bd71ecb70b7322"
WORKER_SHA256 = "c56dc2f691db74c406133ccf0dc8a92bf71b1d5b081e48cc0e3e53a625dce7ff"
PROGRAM_ID = "Digest([177, 114, 169, 47, 4, 205, 143, 182, 68, 234, 231, 107, 82, 72, 192, 123, 186, 43, 219, 75, 99, 88, 108, 40, 206, 187, 13, 151, 27, 199, 217, 245])"
SOURCE_COMPONENTS = 898
BRIDGE_COMPONENTS = 912
ECRECOVER_COMPONENT = 897

# Deliberately stronger than necessary: retain only the appended ECRECOVER
# native protocol. Keep root_halt_adapter 485, integer products/division and
# Keccak/trie hashing. These ranges are tied to SOURCE_SHA256 and PROGRAM_ID.
NON_ECRECOVER_NATIVE = frozenset(
    (*range(378, 382), *range(400, 485), 486, 487, 789,
     *range(869, 881), *range(890, 897))
)
BLOCKHASH = frozenset((218, 219))
FAILURE_OR_REVERT = frozenset((196, *range(263, 267), 284, 285, 304, 760, 761))
ZERO_COMPONENTS = NON_ECRECOVER_NATIVE | BLOCKHASH | FAILURE_OR_REVERT


def _require(condition, reason):
    if not condition:
        raise ValueError(reason)


def check_statement_counts(*, source_sha256, worker_sha256, program_id,
                           statement_counts):
    """Check a predicate on the actual fixed-key Statement.counts (912 items).

    Checking a supplied vector without verifying that very statement proves
    nothing. Only aggregate counts are authenticated by the message batch;
    nonnegative per-message tables have no separately proved decomposition.
    Native receipt shape/recovery and outer admission/state checks are separate.
    """
    _require((source_sha256, worker_sha256, program_id) ==
             (SOURCE_SHA256, WORKER_SHA256, PROGRAM_ID), "fixed key identity")
    _require(isinstance(statement_counts, (list, tuple)) and
             len(statement_counts) == BRIDGE_COMPONENTS, "statement count width")
    _require(all(type(n) is int and 0 <= n <= 0xffffffff
                 for n in statement_counts), "statement u32 counts")
    _require(statement_counts[SOURCE_COMPONENTS] == 1, "one actual bridge entry")
    nonzero = [(i, statement_counts[i]) for i in sorted(ZERO_COMPONENTS)
               if statement_counts[i] != 0]
    _require(not nonzero, f"outside bounded overlap count domain: {nonzero}")


def check_full_historical_target(*, source_sha256, worker_sha256, program_id,
                                 statement_counts, claims):
    """Additional all-success/EC-receipt predicate for the ORDERED 30 claims.

    These must be the exact typed MessageClaims used to reconstruct the verified
    statement, independently ordered/bound to the signed block by the outer
    verifier. This check neither establishes that binding nor checks recovery.
    Prefix proofs may use check_statement_counts without this target predicate.
    """
    check_statement_counts(source_sha256=source_sha256,
                           worker_sha256=worker_sha256, program_id=program_id,
                           statement_counts=statement_counts)
    _require(isinstance(claims, (list, tuple)) and len(claims) == 30,
             "exact ordered historical target claims")
    _require(statement_counts[ECRECOVER_COMPONENT] == 2,
             "two actual ECRECOVER worker visits")
    for index, claim in enumerate(claims):
        _require(isinstance(claim, dict), "typed claim object")
        expected = claim.get("expected")
        _require(isinstance(expected, dict), "typed public claims object")
        summary = expected.get("summary")
        _require(isinstance(summary, dict), "typed public summary object")
        _require(type(summary.get("status")) is int and summary["status"] == 0,
                 f"successful public summary at transaction {index}")
        receipts = claim.get("native_receipts", [])
        _require(isinstance(receipts, list) and
                 len(receipts) == (1 if index in (16, 22) else 0),
                 f"public native receipt placement at transaction {index}")
    # MessageClaim::check_native_receipts/statement_many check shape, run,
    # clock, owner interval and duplicate identities. The mandatory independent
    # checker must additionally verify recovery on THESE exact public rows.
