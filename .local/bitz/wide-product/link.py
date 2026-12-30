import json
from pathlib import Path
p=Path('.local/bitz/wide-product');keep=[];decoder=json.JSONDecoder();buf='';start=True
with open('/home/codex/work/lean/ZoltraakEVM/.lake/evm-circuits.json')as f:
 eof=False
 while True:
  if not eof and len(buf)<1048576:
   chunk=f.read(1048576);eof=not chunk;buf+=chunk
  buf=buf.lstrip()
  if start:
   assert buf.startswith('[');buf=buf[1:];start=False;continue
  if buf.startswith(','):buf=buf[1:];continue
  if buf.startswith(']'):break
  try:item,end=decoder.raw_decode(buf)
  except json.JSONDecodeError:
   assert not eof;buf+=f.read(1048576);continue
  n=item['name']
  if n.startswith('copy_')or n.startswith('declare_scratch_0_')or n=='declare_anchor_0':keep.append(item)
  buf=buf[end:]
a=json.load(open(p/'source.json'))+keep;assert len(a)==len({x['name']for x in a})
(p/'linked.json').write_text(json.dumps(a,separators=(',',':')));print('components',len(a),'added',len(keep))
