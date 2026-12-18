import ZkEvm.WordDsl.StorageContext

/-! A successful storage write appends one undo record at its owned logical
head. All three old journal cells are literal zero at one actual timestamp.
The common timestamp is used in the messages, rather than inferred from a
generic declaration provider. This fragment has no execution component ID.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.StorageJournal
open StackStep

def inputs : Array NamedWord := #[
  named "journal_top" "Owned next undo-record index",
  named "journal_frontier" "Timestamp carried by the owned journal head",
  named "journal_time" "Common previous timestamp of the zero header/key/value cells"]

def instructions : Array Instruction := #[
  instruction "journal_frontier_difference" "Owned head frontier is no later than this opcode"
    (.sub64 (word "clock") (word "journal_frontier") (some false)),
  instruction "journal_time_difference" "Zero journal triple timestamp is strictly earlier than this opcode"
    (.sub64 (word "journal_time") (word "clock") (some true)),
  instruction "journal_top_next" "Next owned undo-record index; overflow forbidden"
    (.add64 (word "journal_top") (literal 1) (some false))]

def receives : Array (Array Expr) :=
  #[JournalProtocol.head (word "run") (word "journal_frontier") (word "journal_top")] ++
    JournalProtocol.triple (word "run") (word "journal_top") (word "journal_time")
      Word256.zero Word256.zero Word256.zero

def sends (kind : Nat) (key previous : Word256) : Array (Array Expr) :=
  #[JournalProtocol.head (word "run") (word "clock") (word "journal_top_next")] ++
    JournalProtocol.triple (word "run") (word "journal_top") (word "clock")
      (JournalProtocol.header StorageContext.owner (literal kind) StorageContext.generation) key previous

end ZkEvm.WordDsl.StorageJournal
