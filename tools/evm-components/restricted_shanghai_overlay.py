#!/usr/bin/env python3
"""Append explicit Boolean zero guards to the pinned cached Lean netlists.

This is a fixed fail-closed Shanghai overlap domain, not general fork support.
No logical input, existing wire/output/port/call or component ID is remapped.
Compile the separately exported native worker AFTER the historical Rust tail.
"""
import argparse
import copy
import hashlib
import json
from pathlib import Path

BASE_SHA = '7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd'
REVIEWED_BASE_SHAS = frozenset((BASE_SHA,
    '1ed5e6798b71f44ac33b26407b9e7b4b51f9782daa0573b944c54edbfd1ba421'))
FORBIDDEN_OPCODES = (0x1e,0x49,0x4a,0x5c,0x5d,0x5e,0xf0,0xf5,0xff)
ROOT_STAGES = (0,2,7,8,10)  # direct CALL resolve/effects/frame/launch/catalogue
EXCLUDED_LOW_TARGETS = (*range(10,18),256)
NO_VISIT_MARKERS = ('CREATE_0xF0','CREATE2_0xF5','SELFDESTRUCT_0xFF')
NO_VISIT_PREFIXES = ('creation_','root_creation_','root_create_','call_resolve_delegate','root_call_resolve_delegate','root_frame_create')

def sha(data):return hashlib.sha256(data).hexdigest()
def canonical(value):return json.dumps(value,sort_keys=True,separators=(',',':')).encode()

class Guards:
    def __init__(self,record):
        self.r=record;self.n=record['circuit']['inputBits'];self.g=record['circuit']['gates']
        self.old_outputs=list(record['circuit']['outputs']);self.cache={};self.constants={}
        self.literal={self.n+i:g['constant']['value'] for i,g in enumerate(self.g) if 'constant' in g}
        self.original_zero_inputs=set(record.get('zeroInputs',[]));self.affine={}
        self.port_cache={};self.entries=[];self.asserted={}
        self.old_gate_count=len(self.g);self.old_output_count=len(self.old_outputs)
    def wire(self,x):
        if type(x) is int:return x
        if x not in self.constants:
            self.constants[x]=self.n+len(self.g);self.g.append({'constant':{'value':x}})
        return self.constants[x]
    def literal_wire(self,x):
        # Existing gates can express a fixed bit through affine cancellation,
        # e.g. a 76/86 mux has bits2 and6 equal1 even without a literal output.
        # Opaque nonlinear AND nodes remain independent symbols. Therefore an
        # empty affine support proves a constant; no guessed SAT fact is used.
        if x in self.literal:return self.literal[x]
        stack=[x]
        zero=(frozenset(),False);one=(frozenset(),True)
        while stack:
            at=stack[-1]
            if at in self.affine:stack.pop();continue
            if at<self.n:
                self.affine[at]=zero if at in self.original_zero_inputs else (frozenset((at,)),False)
                stack.pop();continue
            assert at-self.n<self.old_gate_count
            gate=self.g[at-self.n]
            if 'constant' in gate:
                self.affine[at]=one if gate['constant']['value'] else zero;stack.pop();continue
            op,args=next(iter(gate.items()));left,right=args['left'],args['right']
            if left not in self.affine:stack.append(left);continue
            if right not in self.affine:stack.append(right);continue
            a,b=self.affine[left],self.affine[right]
            if op=='xor':value=(a[0]^b[0],a[1]^b[1])
            elif a==zero or b==zero:value=zero
            elif a==one:value=b
            elif b==one or a==b:value=a
            elif a[0]==b[0] and a[1]!=b[1]:value=zero
            else:value=(frozenset((at,)),False)
            self.affine[at]=value;stack.pop()
        terms,constant=self.affine[x]
        if not terms:self.literal[x]=constant;return constant
        return x
    def binary(self,op,a,b):
        if type(a) is bool and type(b) is bool:return a and b if op=='and' else a!=b
        if op=='and':
            if a is False or b is False:return False
            if a is True:return b
            if b is True:return a
        else:
            if a is False:return b
            if b is False:return a
        if type(a) is int and type(b) is int and a==b:return a if op=='and' else False
        a,b=sorted((self.wire(a),self.wire(b)));key=(op,a,b)
        if key not in self.cache:
            self.cache[key]=self.n+len(self.g);self.g.append({op:{'left':a,'right':b}})
        return self.cache[key]
    def neg(self,x):return self.binary('xor',x,True)
    def all(self,values):
        result=True
        for x in values:result=self.binary('and',result,x)
        return result
    def any(self,values):return self.neg(self.all(self.neg(x) for x in values))
    def bit(self,port,index):
        key=(json.dumps(port,sort_keys=True),index)
        if key in self.port_cache:return self.port_cache[key]
        tag,args=next(iter(port.items()))
        if tag=='constant':result=bool((args['word']>>index)&1)
        elif tag=='input':
            result=64*args['word']+index;assert result<self.n
            if result in self.original_zero_inputs:result=False
        elif tag=='output':result=self.literal_wire(self.old_outputs[64*args['word']+index])
        elif tag=='select':
            selector=self.literal_wire(self.old_outputs[64*args['selector']])
            yes,no=self.bit(args['yes'],index),self.bit(args['no'],index)
            result=self.binary('xor',no,self.binary('and',selector,self.binary('xor',yes,no)))
        else:raise ValueError(f'unknown port word {tag}')
        self.port_cache[key]=result;return result
    def eq(self,port,value,width=64):
        return self.all(self.bit(port,i) if (value>>i)&1 else self.neg(self.bit(port,i)) for i in range(width))
    def nonzero(self,port):return self.any(self.bit(port,i) for i in range(64))
    def member(self,port,values):
        # Sharing the canonical high-zero check avoids 64-bit equality per byte.
        width=max(1,max(values).bit_length())
        high=self.all(self.neg(self.bit(port,i)) for i in range(width,64))
        return self.binary('and',high,self.any(self.eq(port,v,width) for v in values))
    def guard(self,predicate,kind,location,ports):
        if predicate is False:return
        key=(type(predicate).__name__,predicate)
        if key not in self.asserted:
            outputs=self.r['circuit']['outputs'];at=len(outputs)
            outputs.extend([self.wire(predicate)]+[self.wire(False)]*63)
            self.r.setdefault('zeroOutputs',[]).append(at)
            self.asserted[key]=at//64
        self.entries.append({'kind':kind,'location':location,'guard_output_word':self.asserted[key],
            'constant_rejection':predicate is True,'ports':ports})
    def address_member(self,ports,values):
        return self.all([self.member(ports[0],values),self.eq(ports[1],0),self.eq(ports[2],0)])
    def prune_new_gates(self):
        """Keep only new gates needed by new guard outputs; never prune old gates.

        The old wire namespace is immutable. New gates are already a DAG in
        index order, so retaining that order and remapping only new references
        preserves every guard function by induction on the kept gate index.
        Output positions (including zeroOutputs bit positions) do not move.
        """
        first_new=self.n+self.old_gate_count
        reachable=set()
        pending=[wire for wire in self.r['circuit']['outputs'][self.old_output_count:] if wire>=first_new]
        while pending:
            wire=pending.pop()
            if wire in reachable:continue
            assert first_new<=wire<self.n+len(self.g)
            reachable.add(wire)
            gate=self.g[wire-self.n]
            if 'constant' not in gate:
                op,args=next(iter(gate.items()));assert op in ('and','xor')
                pending.extend(child for child in (args['left'],args['right']) if child>=first_new)
        ordered=sorted(reachable)
        remap={wire:first_new+index for index,wire in enumerate(ordered)}
        def reference(wire):return remap[wire] if wire>=first_new else wire
        kept=[]
        for index,wire in enumerate(ordered):
            gate=self.g[wire-self.n]
            if 'constant' in gate:kept.append(gate)
            else:
                op,args=next(iter(gate.items()))
                left,right=reference(args['left']),reference(args['right'])
                assert left<first_new+index and right<first_new+index
                kept.append({op:{'left':left,'right':right}})
        before=len(self.g)-self.old_gate_count
        self.g[self.old_gate_count:]=kept
        outputs=self.r['circuit']['outputs']
        outputs[self.old_output_count:]=[reference(wire) for wire in outputs[self.old_output_count:]]
        assert outputs[:self.old_output_count]==self.old_outputs
        return {'constructed_new_gates':before,'kept_new_gates':len(kept),'pruned_new_gates':before-len(kept)}
    def process_port(self,port,location):
        if not port:return
        def get(i):return port[i] if i<len(port) else {'constant':{'word':0}}
        first=get(0)
        tag=self.eq(first,2)
        if tag is not False:
            assert len(port)==11,('legacy control2 contract',location,len(port))
            byte=self.all(self.neg(self.bit(get(1),i)) for i in range(8,64))
            canonical=self.any([byte,self.eq(get(1),65536)])
            self.guard(self.binary('and',tag,self.neg(canonical)),
                'control_dispatch_canonical_byte_or_fault65536',location,[first,get(1)])
            low_forbidden=self.any(self.eq(get(1),op,8) for op in FORBIDDEN_OPCODES)
            self.guard(self.binary('and',tag,low_forbidden),
                'no_post_shanghai_create_selfdestruct_dispatch',location,[first,get(1)])
        self.guard(self.eq(first,31),'no_child_delegation_packet',location,[first])
        tag=self.eq(first,30)
        if tag is not False:
            assert len(port)==11,('native30 contract',location,len(port))
            words=[get(i) for i in (4,5,6)]
            self.guard(self.binary('and',tag,self.neg(self.address_member(words,tuple(range(1,10))))),
                'native_control_address_1_through_9',location,[first]+words)
        tag=self.eq(first,28)
        if tag is not False:
            assert len(port)==33,('prepared28 contract',location,len(port))
            words=[get(i) for i in (17,18,19)]
            self.guard(self.binary('and',tag,self.address_member(words,EXCLUDED_LOW_TARGETS)),
                'prepared_call_excludes_ordinary_low_10_through_17_and_256',location,[first]+words)
        tag=self.eq(first,89)
        if tag is not False:
            assert len(port)==19,('authorization89 contract',location,len(port))
            self.guard(self.binary('and',tag,self.nonzero(get(4))),
                'admitted_root_kind_call_only',location,[first,get(4)])
        tag=self.eq(first,91)
        if tag is not False:
            assert len(port)==28,('root91 contract',location,len(port))
            self.guard(self.binary('and',tag,self.nonzero(get(6))),
                'root_packet_kind_call_only',location,[first,get(6)])
            self.guard(self.binary('and',tag,self.nonzero(get(26))),
                'root_packet_original_native_zero',location,[first,get(26)])
            self.guard(self.binary('and',tag,self.neg(self.member(get(1),ROOT_STAGES))),
                'root_packet_direct_call_stages_only',location,[first,get(1)])
            words=[get(i) for i in (10,11,12)]
            self.guard(self.binary('and',tag,self.address_member(words,EXCLUDED_LOW_TARGETS)),
                'root_call_excludes_ordinary_low_10_through_17_and_256',location,[first]+words)
        tag=self.eq(first,1)
        if tag is not False:
            namespace=self.eq(get(1),22)
            if namespace is not False:
                # KV layout: [1,kind,owner3,scope,key4,time,value4].
                key=self.all([self.member(get(6),(0,1))]+[self.eq(get(i),0) for i in (7,8,9)])
                value=self.any(self.nonzero(get(i)) for i in (11,12,13,14))
                self.guard(self.all([tag,namespace,key,value]),
                    'lifecycle_created_destroyed_zero',location,[get(i) for i in range(min(len(port),15))])

def main():
    p=argparse.ArgumentParser()
    p.add_argument('pinned_base_json',type=Path);p.add_argument('fresh_output_json',type=Path);p.add_argument('fresh_manifest',type=Path)
    args=p.parse_args()
    assert not args.fresh_output_json.exists() and not args.fresh_manifest.exists()
    raw=args.pinned_base_json.read_bytes();base_sha=sha(raw);assert base_sha in REVIEWED_BASE_SHAS
    records=json.loads(raw);assert len(records)==855
    metadata=[];total_guards=0
    for index,record in enumerate(records):
        before=sha(canonical(record));interface={k:copy.deepcopy(record.get(k)) for k in ('name','sends','receives','calls','returns')}
        old_prefix=list(record['circuit']['outputs']);old_input_bits=record['circuit']['inputBits']
        builder=Guards(record)
        name=record['name']
        if any(mark in name for mark in NO_VISIT_MARKERS) or name.startswith(NO_VISIT_PREFIXES):
            builder.guard(True,'fixed_no_visit_creation_selfdestruct_delegate','component',[])
        for side in ('receives','sends'):
            for port_index,port in enumerate(record.get(side,[])):
                try:builder.process_port(port,f'{side}[{port_index}]')
                except AssertionError as error:
                    raise AssertionError((index,name,side,port_index,*error.args)) from error
        added=len(record['circuit']['outputs'])-len(old_prefix)
        if added and not record.get('sends') and not record.get('receives') and record.get('returns') is None:
            record['returns']=len(old_prefix)//64  # Keep the historical pure return prefix.
        pruning=builder.prune_new_gates()
        assert record['circuit']['inputBits']==old_input_bits and record['circuit']['outputs'][:len(old_prefix)]==old_prefix
        assert all(record.get(k)==interface[k] for k in ('name','sends','receives','calls'))
        after=sha(canonical(record))
        if not added:assert after==before,('unguarded source must remain byte-identical',index,name)
        added_gates=record['circuit']['gates'][builder.old_gate_count:]
        kinds={kind:sum(kind in gate for gate in added_gates) for kind in ('constant','xor','and')}
        total_guards+=added//64
        metadata.append({'original_lean_index':index,'name':name,'before_record_sha256':before,
            'after_record_sha256':after,'input_bits':old_input_bits,'old_outputs_bits':len(old_prefix),
            'added_guard_words':added//64,'added_gate_counts':kinds,'new_gate_pruning':pruning,'guards':builder.entries,
            'explicit_original_return_prefix':record.get('returns') if interface['returns']!=record.get('returns') else None})
    output=json.dumps(records,sort_keys=True,separators=(',',':')).encode()+b'\n'
    args.fresh_output_json.parent.mkdir(parents=True,exist_ok=True);args.fresh_output_json.write_bytes(output)
    manifest={'schema_version':1,'profile':'restricted Shanghai overlap v1; not general Shanghai',
        'original_json_sha256':base_sha,'restricted_json_sha256':sha(output),'original_lean_definitions':855,
        'historical_linked_definitions':897,'appended_worker_index':897,'appended_worker_name':'native_ecrecover_success_aligned128_v1',
        'requires_compiler_entrypoint':'circuit::compile_with_appended_workers','original_ids_ports_calls_return_arities_preserved':True,
        'forbidden_dispatch_bytes':list(FORBIDDEN_OPCODES),'root_call_stages':list(ROOT_STAGES),'excluded_ordinary_low_addresses':list(EXCLUDED_LOW_TARGETS),
        'added_guard_words':total_guards,'added_gate_counts':{k:sum(m['added_gate_counts'][k] for m in metadata) for k in ('constant','xor','and')},
        'new_gate_pruning':{k:sum(m['new_gate_pruning'][k] for m in metadata) for k in ('constructed_new_gates','kept_new_gates','pruned_new_gates')},
        'pruning_policy':'Only new gates unreachable from new guard outputs are removed; every original gate, wire, port and output position is preserved',
        'unguarded_original_records_canonical_byte_identical':True,
        'compiled_boolean_row_delta':None,'compiled_row_delta_status':'must measure after source compilation; gate counts are not RCS row counts',
        'rust_tail_audit_status':'must check unchanged42 Rust components have no affected control/root/lifecycle path before key acceptance',
        'limitations':['Later-opcode encounters reject rather than prove Shanghai undefined-opcode faults',
            'Ordinary low addresses10..17/256 are excluded, not reclassified',
            'No CREATE/CREATE2/SELFDESTRUCT/delegation/native-gap completion',
            'Remaining opcode/gas and fixed-key acceptance audit is explicit; no host fork flag establishes it'],
        'components':metadata}
    args.fresh_manifest.parent.mkdir(parents=True,exist_ok=True);args.fresh_manifest.write_text(json.dumps(manifest,indent=2)+'\n')
    print(json.dumps({k:manifest[k] for k in ('profile','restricted_json_sha256','added_guard_words','added_gate_counts')}))

if __name__=='__main__':main()
