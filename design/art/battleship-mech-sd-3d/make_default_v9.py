from pathlib import Path
p=Path(__file__).resolve().parent
s=(p/'build_default_draft_v8.py').read_text().replace('draft-v8','draft-v9')
# A flatter helmet shell and more pronounced, outward-pointing ears.
s=s.replace('(0,.05,.91),(.61,.49,.48)', '(0,.035,.91),(.61,.45,.43)')
s=s.replace('points=[(s*.19,1.08),(s*.21,1.43),(s*.26,1.51),(s*.32,1.48),(s*.53,1.27),(s*.55,1.07)]', 'points=[(s*.21,1.10),(s*.23,1.37),(s*.27,1.58),(s*.32,1.57),(s*.53,1.42),(s*.57,1.12)]')
s=s.replace("[(s*.25,1.17),(s*.26,1.39),(s*.31,1.42),(s*.47,1.25),(s*.48,1.15)]", "[(s*.27,1.19),(s*.29,1.36),(s*.30,1.49),(s*.47,1.37),(s*.50,1.19)]")
s=s.replace("(s*.78,0,.03),(.46,.64,.46)","(s*.78,0,.10),(.45,.60,.33)")
s=s.replace("(s*.38,0,-.70),(.51,.63,.40)","(s*.38,0,-.70),(.57,.67,.42)")
s=s.replace("(s*.87,-.03,-.62),(.25,.29,.20)","(s*.87,-.03,-.62),(.27,.30,.21)")
# Layered, tapered front, side, and rear armor that wraps the existing forms.
insert='''
# Crown follows the skull from forehead to back, with overlapping shell bands.
box('Crown bridge',(0,-.02,1.34),(.24,.73,.14),'primary','head',.055)
for side in [-1,1]:
    arm='arm.L' if side>0 else 'arm.R'
    leg='leg.L' if side>0 else 'leg.R'
    plate('Helmet temple band',[(side*.38,1.15),(side*.51,1.07),(side*.56,.91),(side*.53,.76),(side*.43,.73)],-.46,-.30,'secondary','head',.035)
    plate('Gauntlet layered cuff',[(side*.63,-.33),(side*.69,-.28),(side*1.06,-.30),(side*1.14,-.36),(side*1.10,-.48),(side*.68,-.47)],-.46,-.37,'secondary',arm,.035)
    plate('Gauntlet bevel face',[(side*.70,-.13),(side*.77,-.07),(side*.99,-.10),(side*1.06,-.19),(side*1.03,-.30),(side*.71,-.29)],-.46,-.42,'primary',arm,.028)
    plate('Shin layered face',[(side*.17,-1.03),(side*.24,-.94),(side*.53,-.94),(side*.61,-1.02),(side*.60,-1.17),(side*.54,-1.23),(side*.21,-1.23),(side*.16,-1.17)],-.44,-.36,'secondary',leg,.045)
    plate('Shin lower overlapping plate',[(side*.19,-1.11),(side*.59,-1.11),(side*.61,-1.23),(side*.54,-1.29),(side*.21,-1.29),(side*.17,-1.23)],-.48,-.42,'primary',leg,.032)
    plate('Rear skirt lower overlap',[(side*.20,-.48),(side*.48,-.46),(side*.56,-.61),(side*.48,-.72),(side*.22,-.68)],.47,.38,'secondary','root',.04)
    plate('Rear shin overlapping plate',[(side*.19,-1.03),(side*.55,-1.03),(side*.60,-1.15),(side*.55,-1.26),(side*.20,-1.26)],.43,.34,'secondary',leg,.04)
'''
s=s.replace('# Splay the armour around the shoulder and hip pivots',insert+'\n# Splay the armour around the shoulder and hip pivots')
(p/'build_default_draft_v9.py').write_text(s)
(p/'compare_default_v9.py').write_text((p/'compare_default_v8.py').read_text().replace('draft-v8','draft-v9').replace('comparison-v8','comparison-v9'))
