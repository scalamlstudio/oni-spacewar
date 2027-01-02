"""Remove an unused skin for diagnostics; animation removal is optional. Not a final rig."""
import json,struct,sys
from pathlib import Path
src,dst,*options=sys.argv[1:];data=Path(src).read_bytes();length=struct.unpack_from('<I',data,12)[0];g=json.loads(data[20:20+length]);assert all('skin' not in n for n in g['nodes']);
if '--keep-skin' not in options:g.pop('skins',None)

if '--keep-animation' not in options:g.pop('animations',None)
chunk=data[20+length:];js=json.dumps(g,separators=(',',':')).encode();js+=b' '*((-len(js))%4);Path(dst).write_bytes(struct.pack('<III',0x46546c67,2,12+8+len(js)+len(chunk))+struct.pack('<II',len(js),0x4e4f534a)+js+chunk)
