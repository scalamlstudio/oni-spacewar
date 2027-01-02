"""Inspect rigid draft structure and glow keys; not a replacement for game contract."""
import json
import struct
import sys
from pathlib import Path

path = Path(sys.argv[1])
with path.open('rb') as f:
    magic, version, _ = struct.unpack('<4sII', f.read(12))
    if (magic, version) != (b'glTF', 2): raise ValueError('Not GLB 2')
    size, kind = struct.unpack('<II', f.read(8))
    if kind != 0x4E4F534A: raise ValueError('No JSON chunk')
    model = json.loads(f.read(size))
    size, kind = struct.unpack('<II', f.read(8))
    if kind != 0x004E4942: raise ValueError('No BIN chunk')
    binary = f.read(size)
nodes = model['nodes']
clips = {c['name']: c for c in model['animations']}
required = {'head','torso','waist','backpack','backpack_mount'} | {
    part + '_' + side for part in ('upper_arm','forearm','hand','thigh','shin','foot') for side in ('L','R')}
names = {n.get('name') for n in nodes}
assert required <= names, sorted(required-names)
assert set(clips) == {'idle','fly','dash','fire','hit','down'}, sorted(clips)
mount = next(n for n in nodes if n.get('name') == 'backpack_mount')
assert 'backpack' in [nodes[i].get('name') for i in mount.get('children', [])]
for name, clip in clips.items():
    outputs = {}
    for channel in clip['channels']:
        target = channel['target']
        if target['path'] != 'weights': continue
        acc = model['accessors'][clip['samplers'][channel['sampler']]['output']]
        view = model['bufferViews'][acc['bufferView']]
        assert acc['componentType'] == 5126 and acc['type'] == 'SCALAR'
        offset = view.get('byteOffset',0)+acc.get('byteOffset',0)
        assert view.get('byteStride',4) == 4
        values = struct.unpack_from('<'+'f'*acc['count'],binary,offset)
        outputs[nodes[target['node']]['name']] = values
    expected = 1.0 if name == 'down' else 0.0
    for target in ('glow_overlay_head','glow_overlay_backpack'):
        assert target in outputs and all(abs(v-expected)<1e-6 for v in outputs[target]), (name,target)
    print(name, 'both glow morphs', expected)
triangles = sum(model['accessors'][p['indices']]['count']//3 for mesh in model['meshes'] for p in mesh['primitives'] if 'indices' in p)
print('indexed triangles:',triangles)
print('named rigid parts and backpack socket: present')
print('NOTE: structural check only; game contract and Bevy playback are not verified.')
