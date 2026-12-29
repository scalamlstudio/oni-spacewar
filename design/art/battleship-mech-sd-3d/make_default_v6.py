from pathlib import Path

p = Path(__file__).resolve().parent
s = (p / 'build_default_draft_v5.py').read_text().replace('draft-v5', 'draft-v6')
s = s.replace("(0,0,.87),(.57,.43,.46)", "(0,.08,.87),(.57,.34,.46)")
s = s.replace("box('Upper arm',(s*.78,0,.03),(.34,.39,.44)", "box('Upper arm',(s*.78,0,.03),(.39,.47,.44)")
s = s.replace("box('Thigh',(s*.38,0,-.70),(.43,.47,.40)", "box('Thigh',(s*.38,0,-.70),(.48,.57,.40)")
s = s.replace("# Existing clip names and armature are preserved.", """# Splay the armour around the shoulder and hip pivots to match the wide stance.
from mathutils import Matrix
for s in [-1, 1]:
    for group, pivot, angle in [
        ('arm.L' if s > 0 else 'arm.R', (s*.62, 0, .45), -s*.12),
        ('leg.L' if s > 0 else 'leg.R', (s*.34, 0, -.32), -s*.09),
    ]:
        pivot = Vector(pivot)
        transform = Matrix.Translation(pivot) @ Matrix.Rotation(angle, 4, 'Y') @ Matrix.Translation(-pivot)
        for obj in list(rig.children):
            if obj.type == 'MESH' and group in obj.vertex_groups:
                if obj.name.startswith(('Foot', 'Toe', 'Front toe')):
                    center = sum((obj.matrix_world @ v.co for v in obj.data.vertices), Vector()) / len(obj.data.vertices)
                    obj.matrix_world = Matrix.Translation((transform @ center) - center) @ obj.matrix_world
                else:
                    obj.matrix_world = transform @ obj.matrix_world
# Existing clip names and armature are preserved.""")
(p / 'build_default_draft_v6.py').write_text(s)
(p / 'compare_default_v6.py').write_text((p / 'compare_default_v5.py').read_text().replace('draft-v5', 'draft-v6').replace('comparison-v5', 'comparison-v6'))
