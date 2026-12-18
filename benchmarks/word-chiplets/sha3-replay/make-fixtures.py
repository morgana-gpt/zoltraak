#!/usr/bin/env python3
"""Independent byte-oriented Keccak-256 fixtures; never SHA3-256 padding."""
import argparse
import json
from pathlib import Path

MASK=(1<<64)-1
ROT=((0,36,3,41,18),(1,44,10,45,2),(62,6,43,15,61),(28,55,25,21,56),(27,20,39,8,14))
RC=(0x0000000000000001,0x0000000000008082,0x800000000000808a,0x8000000080008000,
    0x000000000000808b,0x0000000080000001,0x8000000080008081,0x8000000000008009,
    0x000000000000008a,0x0000000000000088,0x0000000080008009,0x000000008000000a,
    0x000000008000808b,0x800000000000008b,0x8000000000008089,0x8000000000008003,
    0x8000000000008002,0x8000000000000080,0x000000000000800a,0x800000008000000a,
    0x8000000080008081,0x8000000000008080,0x0000000080000001,0x8000000080008008)

def rol(value,amount):
    return ((value<<amount)|(value>>(64-amount)))&MASK if amount else value

def permute(state):
    a=state.copy()
    for constant in RC:
        c=[a[x]^a[x+5]^a[x+10]^a[x+15]^a[x+20] for x in range(5)]
        d=[c[(x-1)%5]^rol(c[(x+1)%5],1) for x in range(5)]
        a=[value^d[i%5] for i,value in enumerate(a)]
        b=[0]*25
        for x in range(5):
            for y in range(5): b[y+5*((2*x+3*y)%5)]=rol(a[x+5*y],ROT[x][y])
        a=[b[x+5*y]^((~b[(x+1)%5+5*y])&b[(x+2)%5+5*y]) for y in range(5) for x in range(5)]
        a[0]^=constant
    return a

def keccak(data):
    padded=bytearray(data)
    padded.append(1)
    padded.extend(bytes((-len(padded))%136))
    padded[-1]^=0x80
    state=[0]*25
    for offset in range(0,len(padded),136):
        block=padded[offset:offset+136]
        for lane in range(17): state[lane]^=int.from_bytes(block[8*lane:8*lane+8],'little')
        state=permute(state)
    return b''.join(lane.to_bytes(8,'little') for lane in state[:4])

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output',type=Path)
    args=parser.parse_args()
    assert keccak(b'').hex()=='c5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470'
    assert keccak(b'abc').hex()=='4e03657aea45a94fc7d47ba826c8d667c0d1e6e33a64a036ec44f58fa12d6c45'
    specs=[('empty',0,0),('within',0,1),('within',7,7),('within',8,8),('within',15,31),
        ('within',16,32),('within',23,33),('within',24,63),('within',31,64),('within',0,65),
        ('within',8,127),('within',16,128),('within',24,135),('within',25,135),('within',31,135),
        ('within',0,136),('within',24,136),('within',25,136),('within',31,137),('within',7,272),
        ('within',23,273),('within',24,32),('within',0,33),('within',8,64),('grow',31,137),('pessimistic_completed',25,135),('pessimistic_completed',0,0),('pessimistic_completed_grow',31,137),('pessimistic_source_fault',0,0)]
    cases=[]
    for index,(mode,address,length) in enumerate(specs):
        extent=(address+length+31)//32 if length else 0
        ram=bytes(extent*32) if mode.endswith('grow') else bytes((17*i+53*index+3)%256 for i in range(extent*32))
        digest=keccak(ram[address:address+length])
        cases.append(dict(mode=mode,address=address,length=length,extent=extent,gas=100000,
            bytes=list(ram),digest=[int.from_bytes(digest[24-8*i:32-8*i],'big') for i in range(4)]))
    for failure,gas,address,length,quoted_extent in [
        ('base_gas',29,0,1,0),('price',30,0,1,0),('memory',36,0,1,1),
        ('geometry',100000,1<<26,1,1)]:
        digest=keccak(b'')
        cases.append(dict(mode='pessimistic_source_fault',failure=failure,gas=gas,
            address=address,length=length,extent=0,quoted_extent=quoted_extent,bytes=[],
            digest=[int.from_bytes(digest[24-8*i:32-8*i],'big') for i in range(4)]))
    upper=cases[-1].copy()
    upper.update(address=0,raw_length=[1,1,0,0])
    cases.append(upper)
    args.output.write_text(json.dumps(cases,separators=(',',':'))+'\n')

if __name__=='__main__': main()
