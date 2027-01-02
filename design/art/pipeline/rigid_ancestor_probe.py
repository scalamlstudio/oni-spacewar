"""Explain why the current contract rejects a rigid-part GLB.

This is a hierarchy diagnostic, not a replacement for the game contract.
"""
import json, struct, sys
from pathlib import Path
raw=Path(sys.argv[1]).read_bytes()
length,typ=struct.unpack_from('<II',raw,12)
assert typ==0x4e4f534a
asset=json.loads(raw[20:20+length])
nodes=asset['nodes']; parents={c:i for i,n in enumerate(nodes) for c in n.get('children',[])}
for name in ('torso','thigh_L','shin_L','backpack'):
    choices=[i for i,n in enumerate(nodes) if n.get('name')==name and 'mesh' in n]
    if not choices: raise ValueError('missing mesh node '+name)
    i=choices[0]; chain=[]
    while True:
        node=nodes[i]
        transform={key:node[key] for key in ('matrix','translation','rotation','scale') if key in node}
        chain.append((node.get('name',str(i)),transform))
        if i not in parents: break
        i=parents[i]
    print(name, ' -> '.join(n for n,_ in chain))
    print('  transformed nodes:', ', '.join(n for n,t in chain if t) or 'none')
print('Diagnostic only: project checker assumes identity ancestors for unskinned meshes; it does not compute these transformed bounds.')
