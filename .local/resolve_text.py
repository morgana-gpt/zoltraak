from pathlib import Path
import re,sys
for n in sys.argv[1:]:
 p=Path(n);s=p.read_text();s=re.sub(r'^<<<<<<<[^\n]*\n(.*?)^=======[^\n]*\n(.*?)^>>>>>>>[^\n]*\n',lambda m:m[1]+m[2],s,flags=re.M|re.S);p.write_text(s)
