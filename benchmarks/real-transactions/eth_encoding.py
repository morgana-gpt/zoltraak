"""Canonical signed-envelope extraction, without sender/admission validation."""
import importlib.util
from pathlib import Path

_REFERENCE=Path(__file__).resolve().parents[1]/'word-chiplets'/'sha3-replay'/'make-fixtures.py'
_spec=importlib.util.spec_from_file_location('zoltraak_byte_keccak_reference',_REFERENCE)
_reference=importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_reference)
keccak=_reference.keccak

def number(value):
    if isinstance(value,int):return value
    if value is None:return 0
    return int(value,16) if value.startswith('0x') else int(value)

def integer_bytes(value):
    value=number(value)
    if value<0:raise ValueError('negative Ethereum integer')
    return value.to_bytes((value.bit_length()+7)//8,'big')

def hex_bytes(value,length=None):
    if value is None:return b''
    value=bytes.fromhex(value.removeprefix('0x'))
    if length is not None and len(value)!=length:raise ValueError(f'expected {length} bytes, got {len(value)}')
    return value

def rlp(value):
    if isinstance(value,list):
        payload=b''.join(rlp(item) for item in value)
        return length_prefix(len(payload),0xc0)+payload
    if isinstance(value,int):value=integer_bytes(value)
    if not isinstance(value,bytes):raise TypeError(type(value))
    if len(value)==1 and value[0]<128:return value
    return length_prefix(len(value),0x80)+value

def length_prefix(length,base):
    if length<56:return bytes([base+length])
    encoded=integer_bytes(length)
    return bytes([base+55+len(encoded)])+encoded

def signed_envelope(tx):
    kind=number(tx.get('type',0))
    destination=hex_bytes(tx['to'],20) if tx.get('to') else b''
    data=hex_bytes(tx.get('input',tx.get('data','0x')))
    signature=[number(tx.get('yParity',tx['v'])),number(tx['r']),number(tx['s'])]
    if kind==0:
        return rlp([number(tx['nonce']),number(tx['gasPrice']),number(tx['gas']),destination,
                    number(tx['value']),data,*signature])
    access=[[hex_bytes(item['address'],20),[hex_bytes(slot,32) for slot in item['storageKeys']]]
            for item in (tx.get('accessList') or [])]
    if kind==1:
        body=[number(tx['chainId']),number(tx['nonce']),number(tx['gasPrice']),number(tx['gas']),
              destination,number(tx['value']),data,access,*signature]
    elif kind==2:
        body=[number(tx['chainId']),number(tx['nonce']),number(tx['maxPriorityFeePerGas']),
              number(tx['maxFeePerGas']),number(tx['gas']),destination,number(tx['value']),data,
              access,*signature]
    else:raise ValueError(f'unsupported signed envelope type {kind}; no silent conversion')
    return bytes([kind])+rlp(body)

def envelope_record(tx):
    raw=signed_envelope(tx)
    actual='0x'+keccak(raw).hex()
    expected=tx.get('hash',tx.get('txHash'))
    if expected is None or actual.lower()!=expected.lower():raise ValueError(f'transaction hash mismatch: {actual} != {expected}')
    data=hex_bytes(tx.get('input',tx.get('data','0x')))
    tokens=data.count(0)+4*(len(data)-data.count(0))
    return {'raw_signed_transaction':'0x'+raw.hex(),'transaction_hash':actual,
            'transaction_hash_verified':True,'sender_signature_recovery_verified':False,
            'calldata_bytes':len(data),'calldata_zero_bytes':data.count(0),
            'calldata_tokens_eip7623':tokens,'osaka_calldata_floor_reservation':21000+10*tokens}
