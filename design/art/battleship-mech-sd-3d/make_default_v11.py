from pathlib import Path
p=Path(__file__).resolve().parent
s=(p/'build_default_draft_v10.py').read_text().replace('draft-v10','draft-v11')
s=s.replace("(0,.035,.91),(.61,.45,.43)","(0,.045,.91),(.61,.50,.45)")
# Individual sloped band pieces wrap across the curved back.
insert='''
# Radial, fitted crown strips follow the rear helmet curvature in profile.
for x in [-.30,0,.30]:
    ztop=1.31 if x==0 else 1.24
    box('Rear crown strip',(x,.42,1.08),(.13,.11,.39),'primary','head',.045,rot=(.32,0,0))
    box('Upper rear crown strip',(x,.25,ztop),(.13,.35,.11),'primary','head',.045,rot=(.15,0,0))
for side in [-1,1]:
    arm='arm.L' if side>0 else 'arm.R'
    leg='leg.L' if side>0 else 'leg.R'
    plate('Temple crown panel',[(side*.30,1.23),(side*.39,1.22),(side*.51,1.14),(side*.54,1.01),(side*.48,.98),(side*.38,1.12)],-.40,-.26,'primary','head',.035)
    # Outer ankle and heel plates increase the lower-leg volume in profile.
    box('Arm outside side armor',(side*1.10,0,-.26),(.18,.66,.30),'secondary',arm,.055)
    box('Shin outside side armor',(side*.61,0,-1.08),(.19,.65,.34),'secondary',leg,.055)
    box('Heel block',(side*.40,.30,-1.38),(.53,.32,.19),'primary',leg,.04)
'''
s=s.replace('# Splay the armour around the shoulder and hip pivots',insert+'\n# Splay the armour around the shoulder and hip pivots')
(p/'build_default_draft_v11.py').write_text(s)
(p/'compare_default_v11.py').write_text((p/'compare_default_v10.py').read_text().replace('draft-v10','draft-v11').replace('comparison-v10','comparison-v11'))
