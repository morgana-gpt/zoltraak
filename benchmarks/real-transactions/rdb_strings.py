"""Bounded reader for string-only Redis RDB caches, never a Redis server.

Supports length/string encodings and the metadata opcodes present in the
pinned rsp-tests cache. Unknown object/opcode classes fail explicitly.
"""
import struct

MAX_STRING=64*1024*1024

class Reader:
    def __init__(self,data):self.data=data;self.position=0
    def take(self,count):
        end=self.position+count
        if end>len(self.data):raise ValueError('truncated RDB')
        value=self.data[self.position:end];self.position=end;return value
    def byte(self):return self.take(1)[0]
    def length(self):
        first=self.byte();kind=first>>6
        if kind==0:return first&63,False
        if kind==1:return ((first&63)<<8)|self.byte(),False
        if kind==3:return first&63,True
        if first==0x80:return int.from_bytes(self.take(4),'big'),False
        if first==0x81:return int.from_bytes(self.take(8),'big'),False
        raise ValueError(f'unsupported RDB length {first:#x}')
    def plain_length(self):
        value,encoded=self.length()
        if encoded:raise ValueError('encoded integer where plain length required')
        return value
    def string(self):
        count,encoded=self.length()
        if not encoded:
            if count>MAX_STRING:raise ValueError('RDB string exceeds cap')
            return self.take(count)
        if count in [0,1,2]:
            width=[1,2,4][count]
            return str(int.from_bytes(self.take(width),'little',signed=True)).encode()
        if count!=3:raise ValueError(f'unknown RDB string encoding {count}')
        compressed=self.plain_length();uncompressed=self.plain_length()
        if max(compressed,uncompressed)>MAX_STRING:raise ValueError('LZF string exceeds cap')
        return lzf(self.take(compressed),uncompressed)

def lzf(data,expected):
    source=Reader(data);result=bytearray()
    while source.position<len(data):
        control=source.byte()
        if control<32:result.extend(source.take(control+1))
        else:
            length=control>>5;offset=(control&31)<<8
            if length==7:length+=source.byte()
            offset+=source.byte()+1;length+=2
            if offset>len(result):raise ValueError('invalid LZF reference')
            for _ in range(length):result.append(result[-offset])
        if len(result)>expected:raise ValueError('LZF output exceeded declared bound')
    if len(result)!=expected:raise ValueError('LZF output size differs')
    return bytes(result)

def strings(data):
    reader=Reader(data)
    header=reader.take(9)
    if header[:5]!=b'REDIS' or not header[5:].isdigit():raise ValueError('invalid RDB header')
    version=int(header[5:])
    if version!=12:raise ValueError(f'expected pinned RDB version12, got {version}')
    database=0
    while True:
        opcode=reader.byte()
        if opcode==0xff:
            reader.take(8)
            if reader.position!=len(data):raise ValueError('RDB trailing bytes')
            return
        if opcode==0xfa:reader.string();reader.string();continue
        if opcode==0xfe:database=reader.plain_length();continue
        if opcode==0xfb:reader.plain_length();reader.plain_length();continue
        if opcode==0xfc:reader.take(8);continue
        if opcode==0xfd:reader.take(4);continue
        if opcode==0xf8:reader.plain_length();continue
        if opcode==0xf9:reader.take(1);continue
        if opcode!=0:raise ValueError(f'unsupported non-string RDB opcode {opcode:#x} at {reader.position-1}')
        yield database,reader.string(),reader.string()
