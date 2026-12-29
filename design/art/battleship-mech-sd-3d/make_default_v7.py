from pathlib import Path

p = Path(__file__).resolve().parent
s = (p / 'build_default_draft_v6.py').read_text().replace('draft-v6', 'draft-v7')
s = s.replace("(0,.08,.87),(.57,.34,.46)", "(0,.05,.91),(.58,.43,.46)")
s = s.replace("plate('Brow',[(-.57,1.00),(-.48,1.20),(-.27,1.34),(.27,1.34),(.48,1.20),(.57,1.00),(.43,.89),(0,.75),(-.43,.89)],-.38,-.22,'primary','head')", "plate('Brow',[(-.56,1.00),(-.48,1.17),(-.27,1.30),(.27,1.30),(.48,1.17),(.56,1.00),(.43,.89),(0,.78),(-.43,.89)],-.42,-.34,'primary','head',.045)")
s = s.replace("    ear(s*.37)\n    # dark inset sits within ear\n    plate('Ear inset',[(s*.22,1.02),(s*.49,1.02),(s*.49,1.39)],-.095,-.075,'accent','head',.006)", """    # Sculpt a tapered, softly bevelled ear shell with an inset inner triangle.
    points=[(s*.19,1.08),(s*.21,1.43),(s*.26,1.51),(s*.32,1.48),(s*.53,1.27),(s*.55,1.07)]
    plate('Cat ear shell',points,-.13,.14,'primary','head',.035)
    plate('Cat ear inner',[(s*.25,1.17),(s*.26,1.39),(s*.31,1.42),(s*.47,1.25),(s*.48,1.15)],-.151,-.13,'accent','head',.012)""")
s = s.replace("plate('Chest core',[(-.63,.45),(.63,.45),(.52,-.16),(.33,-.30),(-.33,-.30),(-.52,-.16)],-.32,.30", "plate('Chest core',[(-.63,.45),(.63,.45),(.52,-.16),(.33,-.30),(-.33,-.30),(-.52,-.16)],-.38,.39")
s = s.replace("(s*.78,0,.03),(.39,.47,.44)", "(s*.78,0,.03),(.42,.55,.44)")
s = s.replace("(s*.38,0,-.70),(.48,.57,.40)", "(s*.38,0,-.70),(.51,.63,.40)")
s = s.replace("box('Backpack',(0,.41,.20),(.68,.31,.52)", "box('Backpack',(0,.45,.20),(.68,.39,.52)")
s = s.replace("# Overlapping rear skirt plates and calf shells add depth to the rear silhouette.", """# Fitted overlapping rear hip and calf plates.
for side in [-1,1]:
    leg='leg.L' if side>0 else 'leg.R'
    plate('Rear upper hip armor',[(side*.18,-.33),(side*.46,-.31),(side*.53,-.46),(side*.43,-.52),(side*.20,-.48)],.43,.34,'secondary','root',.025)
    plate('Rear calf overlay',[(side*.20,-.91),(side*.51,-.91),(side*.58,-1.07),(side*.53,-1.18),(side*.21,-1.18)],.39,.30,'secondary',leg,.035)
# Overlapping rear skirt plates and calf shells add depth to the rear silhouette.""")
(p / 'build_default_draft_v7.py').write_text(s)
(p / 'compare_default_v7.py').write_text((p / 'compare_default_v6.py').read_text().replace('draft-v6', 'draft-v7').replace('comparison-v6', 'comparison-v7'))
