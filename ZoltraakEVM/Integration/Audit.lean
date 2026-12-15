import ZkEvm.Circuit.Relation
import ZkEvm.Circuit.Journal
import Integration.Fixed
import ZkEvm.EVM.Scalar.Accelerators
import ZkEvm.IR.Schedule
import Integration.Roots
import ZkEvm.EVM.Scalar.Loops
import Integration.Scalar
import Integration.Backend
import ZkEvm.EVM.Lowering.Resources
import ZkEvm.EVM.Lowering.FaultDispatch
import ZkEvm.EVM.Lowering.Packed
import ZkEvm.EVM.Lowering.Add
import ZkEvm.EVM.Endpoints
import ZkEvm.EVM
import ZkEvm.Lowering.Dispatch
import Integration.Lowering
import ZkEvm.Lowering.Manager
import ZkEvm.IR.Cost
import Integration.Hierarchy
import Integration.Application
import Integration.Evm
#print axioms ZkEvm.Integration.Presentation.flatten
#print axioms ZkEvm.Integration.Projection.project
#print axioms ZkEvm.Integration.fromReference
#print axioms ZkEvm.Integration.fromGas
#print axioms ZkEvm.Integration.message
#print axioms ZkEvm.History.amortized
#print axioms ZkEvm.Evm.StackRam.cost
#print axioms ZkEvm.Evm.Memory.cost
#print axioms ZkEvm.Evm.Objects.cost
#print axioms ZkEvm.Context.cost
#print axioms ZkEvm.Journal.cost
#print axioms ZkEvm.Evm.Machine.budgeted_agrees
#print axioms ZkEvm.Integration.lowerIR
#print axioms ZkEvm.IR.resolve_iff
#print axioms ZkEvm.IR.lower43_iff
#print axioms ZkEvm.IR.lower32_iff
#print axioms ZkEvm.IR.lower21_iff
#print axioms ZkEvm.IR.lower10_iff
#print axioms ZkEvm.IR.Program.correct
#print axioms ZkEvm.Integration.boundedIR
#print axioms ZkEvm.Integration.linked_iff_fused
#print axioms ZkEvm.Integration.hierarchy_iff
#print axioms ZkEvm.IR.generate_iff
#print axioms ZkEvm.IR.Log.correct
#print axioms ZkEvm.IR.Stack.correct
#print axioms ZkEvm.IR.Stack.cost
#print axioms ZkEvm.IR.Log.cost

open ZkEvm.Lowering
#print axioms Network.link_iff
#print axioms Network.link_budget
#print axioms Reduction.install
#print axioms IR4.link_iff
#print axioms FunctionWitness.lower_iff
#print axioms Choice.implement
#print axioms pure_iff
#print axioms PureChoice.implement
#print axioms parallel
#print axioms WithCalls.install
#print axioms Reference.implementation
#print axioms Manager.service
#print axioms Network.bounded_iff
#print axioms pure_rcs_iff
#print axioms compile_rcs_iff
#print axioms compile_rcs_deterministic
#print axioms compile_rcs_budget
#print axioms Layout.hole
#print axioms Ownership.link
#print axioms Ownership.placed_rcs_iff
#print axioms Dispatch.DispatchTable.connect
#print axioms Dispatch.DispatchTable.dispatch_iff
#print axioms ZkEvm.Lowering.Driver.table_iff
#print axioms ZkEvm.Lowering.Driver.program_iff
#print axioms ZkEvm.EVM.accepts_iff
#print axioms ZkEvm.EVM.deterministic
#print axioms ZkEvm.EVM.split_iff
#print axioms ZkEvm.EVM.LoadedCode.instruction_iff
#print axioms ZkEvm.EVM.LoadedCode.jumpdest_iff
#print axioms ZkEvm.EVM.LoadedCode.size_eq
#print axioms ZkEvm.EVM.LoadedCode.slice_get
#print axioms ZkEvm.EVM.fetch_jumpdest_iff
#print axioms ZkEvm.EVM.jump_lookup
#print axioms ZkEvm.EVM.View.frozen_window
#print axioms ZkEvm.EVM.Store.enter_calldata
#print axioms ZkEvm.EVM.Store.leave_output
#print axioms ZkEvm.EVM.rewind_count
#print axioms ZkEvm.EVM.rewind_push
#print axioms ZkEvm.EVM.CodeBook.init_valid
#print axioms ZkEvm.EVM.CodeBook.intern_valid
#print axioms ZkEvm.EVM.Endpoints.accepts_iff
#print axioms ZkEvm.EVM.Endpoints.collision_or_determinism
#print axioms ZkEvm.EVM.Opcode.Add.circuit_eq
#print axioms ZkEvm.EVM.Opcode.Add.valid
#print axioms ZkEvm.EVM.Opcode.Add.witness
#print axioms ZkEvm.EVM.Opcode.Add.one_visit
#print axioms ZkEvm.EVM.Ports.dispatch_ports
#print axioms ZkEvm.EVM.Ports.valid
#print axioms ZkEvm.EVM.Ports.witness
#print axioms ZkEvm.EVM.Ports.one_visit
#print axioms ZkEvm.EVM.Ports.accepts_iff
#print axioms ZkEvm.EVM.Ports.fits_byte
#print axioms ZkEvm.EVM.Ports.unique_address
#print axioms ZkEvm.EVM.Ports.packed_iff
#print axioms ZkEvm.EVM.Fault.Plan.correct
#print axioms ZkEvm.EVM.Fault.Plan.optimistic_slots
#print axioms ZkEvm.EVM.Fault.absent
#print axioms ZkEvm.EVM.Fault.invoke_iff
#print axioms ZkEvm.EVM.Fault.accepts_iff
#print axioms ZkEvm.EVM.Fault.has_target
#print axioms ZkEvm.EVM.Fault.fits_byte
#print axioms ZkEvm.EVM.Fault.unique_address
#print axioms ZkEvm.EVM.Fault.disjoint
#print axioms ZkEvm.EVM.Fault.packed_iff
#print axioms ZkEvm.EVM.Fault.next_byte
#print axioms ZkEvm.Lowering.Declared.journal_eq
#print axioms ZkEvm.Lowering.Declared.protocol_eq
#print axioms ZkEvm.Lowering.Declared.journal_cost
#print axioms ZkEvm.EVM.Resources.link_iff
#print axioms ZkEvm.Lowering.Inline.realizes_iff
#print axioms ZkEvm.Lowering.Inline.compile_iff
#print axioms ZkEvm.Lowering.InlineMemory.correct
#print axioms ZkEvm.Lowering.Inline.rcs_iff
#print axioms ZkEvm.Lowering.InlineMemory.rcs_iff
#print axioms ZkEvm.Lowering.InlineMemory.fits
#print axioms ZkEvm.Lowering.Declared.scalar_eq
#print axioms ZkEvm.Lowering.ScalarClient.compile_iff
#print axioms ZkEvm.EVM.Backend.expand_eq
#print axioms ZkEvm.EVM.Backend.block_length
#print axioms ZkEvm.EVM.Backend.Cache.sound
#print axioms ZkEvm.EVM.Backend.Cache.complete
#print axioms ZkEvm.EVM.Backend.rcs_iff
#print axioms ZkEvm.EVM.Backend.authenticated_rcs_iff
#print axioms ZkEvm.EVM.Backend.collision_or_determinism
#print axioms ZkEvm.Lowering.PublicMemory.canonical_iff
#print axioms ZkEvm.Lowering.OpenClient.compile_iff
#print axioms ZkEvm.EVM.Scalar.transition_bound
#print axioms ZkEvm.EVM.Scalar.fixed_boundary_iff
#print axioms ZkEvm.EVM.Scalar.rcs_iff
#print axioms ZkEvm.EVM.Scalar.unique
#print axioms ZkEvm.EVM.Scalar.conforms
#print axioms ZkEvm.EVM.Scalar.opcode_rcs_iff
#print axioms ZkEvm.EVM.Scalar.decreases
#print axioms ZkEvm.EVM.Keccak.stream
#print axioms ZkEvm.EVM.Scalar.Precompiles.faithful
#print axioms ZkEvm.IR.Rollback.bounded
#print axioms ZkEvm.IR.Rollback.accounting
#print axioms ZkEvm.IR.Rollback.correct
#print axioms ZkEvm.MemoryBus.Pack.exact_width
#print axioms ZkEvm.MemoryBus.Pack.sound
#print axioms ZkEvm.MemoryBus.Pack.complete
#print axioms ZkEvm.EVM.Roots.authenticate
#print axioms ZkEvm.EVM.Roots.authenticate_complete
#print axioms ZkEvm.EVM.Roots.readOnly
#print axioms ZkEvm.EVM.Roots.conflict
#print axioms ZkEvm.EVM.Roots.Authenticated.proves
#print axioms ZkEvm.EVM.Roots.verify_sound
#print axioms ZkEvm.EVM.Roots.agreement
#print axioms ZkEvm.EVM.Roots.Links.rollback
#print axioms ZkEvm.EVM.Roots.accepts_iff
#print axioms ZkEvm.EVM.Roots.determinism_or_keccak_collision
#print axioms ZkEvm.Lowering.Chain.correct
#print axioms ZkEvm.EVM.Fixed.client_iff
#print axioms ZkEvm.EVM.Fixed.ports
#print axioms ZkEvm.EVM.Fixed.linked_iff
#print axioms ZkEvm.EVM.Fixed.agreement
#print axioms ZkEvm.EVM.Fixed.accepts_iff
#print axioms ZkEvm.EVM.Fixed.Proves.rollback
#print axioms ZkEvm.EVM.Fixed.determinism_or_keccak_collision
#print axioms ZkEvm.EVM.Fixed.message_iff
#print axioms ZkEvm.EVM.Fixed.Proves.sound
#print axioms ZkEvm.Circuit.build_correct
#print axioms ZkEvm.Circuit.implements_iff
#print axioms ZkEvm.Circuit.binary_value
#print axioms ZkEvm.Circuit.window_value
#print axioms ZkEvm.Circuit.maskedWrite_value
#print axioms ZkEvm.Circuit.charge_funded
#print axioms ZkEvm.Circuit.xor_rule
#print axioms ZkEvm.Circuit.mux_rule
