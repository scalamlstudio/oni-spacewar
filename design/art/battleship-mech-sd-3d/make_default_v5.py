from pathlib import Path

p = Path(__file__).resolve().parent
s = (p / 'build_default_draft_v4.py').read_text()
s = s.replace('draft-v4', 'draft-v5')
s = s.replace("sphere('Helmet shell',(0,0,.87),(.57,.41,.46),'secondary','head')", "shell=sphere('Helmet shell',(0,0,.87),(.57,.43,.46),'secondary','head')\nfor poly in shell.data.polygons: poly.use_smooth=True")
s = s.replace("# Trapezoid torso, stacked chest and skirt.", """# Raised rear helmet band and side cheek plates follow the turnaround.
box('Rear crown band',(0,.405,1.02),(.20,.10,.50),'primary','head',.04)
for s in [-1,1]:
    box('Cheek armor',(s*.44,-.345,.66),(.22,.18,.22),'secondary','head',.045)
    cyl('Cheek stud',(s*.43,-.445,.62),.045,.025,'accent','head')
# Trapezoid torso, stacked chest and skirt.""")
s = s.replace("# Compact pack and two short round nozzles.", """# Overlapping rear skirt plates and calf shells add depth to the rear silhouette.
for s in [-1,1]:
    leg='leg.L' if s>0 else 'leg.R'
    plate('Rear skirt panel',[(s*.18,-.34),(s*.48,-.32),(s*.58,-.58),(s*.46,-.68),(s*.20,-.62)],.38,.25,'primary','root',.025)
    box('Rear skirt inset',(s*.37,.405,-.52),(.20,.04,.12),'secondary','root',.012)
    box('Rear calf shell',(s*.40,.26,-1.06),(.46,.20,.41),'primary',leg,.06)
    box('Rear heel',(s*.40,.24,-1.38),(.53,.28,.20),'secondary',leg,.045)
    box('Front toe inset',(s*.40,-.592,-1.39),(.22,.025,.045),'secondary',leg,.006)
    for z in [-1.38,-1.40]:
        box('Toe vent slat',(s*.40,-.61,z),(.19,.012,.009),'accent',leg,.002)
# Compact pack and two short round nozzles.""")
(p / 'build_default_draft_v5.py').write_text(s)
c = (p / 'compare_default_v4.py').read_text().replace('draft-v4', 'draft-v5').replace('comparison-v4', 'comparison-v5')
(p / 'compare_default_v5.py').write_text(c)
