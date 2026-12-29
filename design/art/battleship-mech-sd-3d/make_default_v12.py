from pathlib import Path
p=Path(__file__).resolve().parent
s=(p/'build_default_draft_v11.py').read_text().replace('draft-v11','draft-v12')
start=s.index("plate('Brow',")
end=s.index("plate('Visor frame'",start)
s=s[:start]+'''# Curved quad-grid brow: narrow central V, receding temples and an arched crown.
verts=[]; faces=[]; cols=16; rows=6
for j in range(rows+1):
    t=j/rows
    for i in range(cols+1):
        x=-.55+1.10*i/cols; u=abs(x)/.55
        bottom=.82+.19*u; top=1.30-.13*u*u
        z=bottom*(1-t)+top*t
        y=-.55+.18*u*u+.035*t
        verts.append((x,y,z))
for j in range(rows):
    for i in range(cols):
        a=j*(cols+1)+i; faces.append((a,a+1,a+cols+2,a+cols+1))
mesh=bpy.data.meshes.new('Curved brow'); mesh.from_pydata(verts,[],faces); mesh.update()
ob=bpy.data.objects.new('Curved brow',mesh); bpy.context.collection.objects.link(ob)
bpy.context.view_layer.objects.active=ob; ob.select_set(True)
solid=ob.modifiers.new('Shell thickness','SOLIDIFY'); solid.thickness=.055; bpy.ops.object.modifier_apply(modifier=solid.name)
bevel=ob.modifiers.new('Rounded edges','BEVEL'); bevel.width=.018; bevel.segments=3; bpy.ops.object.modifier_apply(modifier=bevel.name)
for face in ob.data.polygons: face.use_smooth=True
finish(ob,'Curved brow','primary','head'); ob.select_set(False)
''' + s[end:]
# Refine rear bands and broad angled gauntlet silhouettes.
s=s.replace("for x in [-.30,0,.30]:", "for x in [0]:")
s=s.replace("(side*1.10,0,-.26),(.18,.66,.30)","(side*1.10,0,-.26),(.23,.68,.34)")
insert='''
for side in [-1,1]:
    arm='arm.L' if side>0 else 'arm.R'
    leg='leg.L' if side>0 else 'leg.R'
    # Cap and cuff armor follow the outward splay of the limb.
    plate('Beveled outer wrist band',[(side*.66,-.35),(side*.72,-.29),(side*1.08,-.31),(side*1.16,-.40),(side*1.09,-.49),(side*.70,-.48)],-.51,-.45,'secondary',arm,.04)
    plate('Ankle forward armor',[(side*.14,-1.22),(side*.22,-1.16),(side*.54,-1.16),(side*.64,-1.22),(side*.64,-1.30),(side*.14,-1.30)],-.47,-.35,'primary',leg,.035)
'''
s=s.replace('# Splay the armour around the shoulder and hip pivots',insert+'\n# Splay the armour around the shoulder and hip pivots')
(p/'build_default_draft_v12.py').write_text(s)
(p/'compare_default_v12.py').write_text((p/'compare_default_v11.py').read_text().replace('draft-v11','draft-v12').replace('comparison-v11','comparison-v12'))
