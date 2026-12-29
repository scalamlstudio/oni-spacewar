from pathlib import Path
p=Path(__file__).resolve().parent
s=(p/'build_default_draft_v9.py').read_text().replace('draft-v9','draft-v10')
# Replace the oversized flat brow with a curved helmet upper lip and separate crown.
s=s.replace("[(-.56,1.00),(-.48,1.17),(-.27,1.30),(.27,1.30),(.48,1.17),(.56,1.00),(.43,.89),(0,.78),(-.43,.89)]", "[(-.56,1.00),(-.49,1.15),(-.32,1.27),(-.15,1.30),(.15,1.30),(.32,1.27),(.49,1.15),(.56,1.00),(.43,.94),(0,.81),(-.43,.94)]")
s=s.replace("(0,-.02,1.34),(.24,.73,.14)","(0,-.07,1.32),(.19,.65,.12)")
# Broader sloped shoulder cap with a substantially fuller armored foot.
s=s.replace("[(s*.48,.41),(s*.54,.57),(s*.72,.65),(s*1.00,.57),(s*1.12,.39),(s*1.04,.34),(s*.78,.43),(s*.58,.32)]", "[(s*.47,.42),(s*.57,.62),(s*.79,.71),(s*1.08,.60),(s*1.19,.40),(s*1.10,.34),(s*.79,.45),(s*.56,.33)]")
s=s.replace("[(s*.08,-1.48),(s*.12,-1.31),(s*.22,-1.25),(s*.55,-1.25),(s*.67,-1.32),(s*.71,-1.48)]", "[(s*.05,-1.48),(s*.09,-1.32),(s*.19,-1.23),(s*.57,-1.23),(s*.69,-1.32),(s*.73,-1.48)]")
s=s.replace("[(s*.11,-1.46),(s*.16,-1.34),(s*.25,-1.29),(s*.53,-1.29),(s*.63,-1.35),(s*.67,-1.46)]", "[(s*.08,-1.46),(s*.13,-1.32),(s*.23,-1.26),(s*.56,-1.26),(s*.66,-1.34),(s*.70,-1.46)]")
# Concept's breastplate is a tapering central shield, not a rectangular pocket.
start=s.index('# Boolean pocket leaves')
end=s.index("box('Pelvis'",start)
s=s[:start]+"""plate('Breast shield border',[(-.34,.36),(.34,.36),(.27,.17),(.19,-.18),(.12,-.23),(-.12,-.23),(-.19,-.18),(-.27,.17)],-.45,-.39,'secondary','torso',.025)
plate('Breast shield',[(-.28,.32),(.28,.32),(.22,.17),(.16,-.15),(.11,-.19),(-.11,-.19),(-.16,-.15),(-.22,.17)],-.49,-.45,'primary','torso',.03)
"""+s[end:]
insert="""
# Additional shaped surface layers tie the ear bases into the helmet and broaden the gauntlet faces.
for side in [-1,1]:
    arm='arm.L' if side>0 else 'arm.R'
    plate('Ear root armor',[(side*.25,1.12),(side*.29,1.27),(side*.50,1.26),(side*.57,1.11),(side*.50,1.03),(side*.31,1.04)],-.27,.03,'secondary','head',.05)
    plate('Shoulder upper crest',[(side*.51,.48),(side*.62,.63),(side*.79,.68),(side*1.07,.58),(side*1.14,.46),(side*1.06,.40),(side*.79,.50),(side*.60,.39)],-.40,-.32,'primary',arm,.035)
    plate('Gauntlet outer shell',[(side*.65,-.14),(side*.73,-.07),(side*.99,-.09),(side*1.13,-.19),(side*1.15,-.35),(side*1.07,-.46),(side*.71,-.44),(side*.62,-.35)],-.49,-.42,'primary',arm,.045)
    plate('Gauntlet outer inset',[(side*.73,-.16),(side*.79,-.12),(side*.99,-.14),(side*1.06,-.21),(side*1.05,-.30),(side*.74,-.31)],-.51,-.48,'secondary',arm,.018)
"""
s=s.replace('# Splay the armour around the shoulder and hip pivots',insert+'\n# Splay the armour around the shoulder and hip pivots')
(p/'build_default_draft_v10.py').write_text(s)
(p/'compare_default_v10.py').write_text((p/'compare_default_v9.py').read_text().replace('draft-v9','draft-v10').replace('comparison-v9','comparison-v10'))
