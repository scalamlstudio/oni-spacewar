from pathlib import Path
p=Path(__file__).resolve().parent
s=(p/'build_default_draft_v7.py').read_text().replace('draft-v7','draft-v8')
s=s.replace("(.58,.43,.46)","(.61,.49,.48)")
s=s.replace("points,-.13,.14,'primary','head',.035", "points,-.22,.22,'primary','head',.065")
s=s.replace("-.151,-.13,'accent','head',.012", "-.235,-.21,'accent','head',.018")
s=s.replace("-.442,-.42,'glow'", "-.505,-.49,'glow'")
s=s.replace("-.423,-.35,'accent'", "-.50,-.46,'accent'")
s=s.replace("-.42,-.34,'primary','head',.045", "-.53,-.46,'primary','head',.045")
s=s.replace("-.38,.39,'secondary','torso'", "-.38,.46,'secondary','torso'")
s=s.replace("(s*.78,0,.03),(.42,.55,.44)","(s*.78,0,.03),(.46,.64,.46)")
s=s.replace("-.30,.27,'primary',side,.045", "-.39,.34,'primary',side,.07")
s=s.replace("-.34,-.30,'primary',side,.015", "-.43,-.39,'primary',side,.025")
s=s.replace("(s*.87,-.36,-.21)","(s*.87,-.45,-.21)")
s=s.replace("(s*.87,-.03,-.62),(.21,.22,.17)","(s*.87,-.03,-.62),(.25,.29,.20)")
s=s.replace("(s*.87+dx,-.22,-.60)","(s*.87+dx,-.29,-.60)")
s=s.replace("-.30,.27,'primary',leg,.05", "-.38,.34,'primary',leg,.075")
s=s.replace("(s*.64,-.01,-1.09),(.17,.50,.30)","(s*.64,-.01,-1.09),(.20,.62,.34)")
s=s.replace("-.54,.25,'secondary',leg,.035", "-.61,.34,'secondary',leg,.06")
s=s.replace("-.57,-.38,'primary',leg,.025", "-.64,-.50,'primary',leg,.04")
s=s.replace("(s*.40,-.55,-1.39)","(s*.40,-.64,-1.39)").replace("(s*.40,-.592,-1.39)","(s*.40,-.67,-1.39)").replace("(s*.40,-.61,z)","(s*.40,-.69,z)")
# Remove the raised insert and cut a real recessed pocket into the breast plate.
s=s.replace("plate('Chest inset',[(-.23,.30),(.23,.30),(.17,-.08),(.10,-.13),(-.10,-.13),(-.17,-.08)],-.425,-.40,'secondary','torso',.012)","""# Boolean pocket leaves the recessed surface as actual geometry.
chest=bpy.data.objects['Chest plate']
bpy.ops.mesh.primitive_cube_add(size=1, location=(0,-.415,.09))
cutter=bpy.context.object; cutter.dimensions=(.37,.12,.30)
bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
bpy.context.view_layer.objects.active=chest
mod=chest.modifiers.new('Recessed breast panel','BOOLEAN'); mod.operation='DIFFERENCE'; mod.object=cutter
bpy.ops.object.modifier_apply(modifier=mod.name)
bpy.data.objects.remove(cutter,do_unlink=True)
box('Recess floor',(0,-.36,.09),(.34,.014,.27),'secondary','torso',.02)""")
# Smooth curved armor by subdividing the bevelled ear surfaces.
s=s.replace("return finish(ob,n,zone,bone)","""if n == 'Cat ear shell':
        sub=ob.modifiers.new('Rounded shell','SUBSURF'); sub.levels=1; sub.render_levels=1
        bpy.context.view_layer.objects.active=ob
        bpy.ops.object.modifier_apply(modifier=sub.name)
        for face in ob.data.polygons: face.use_smooth=True
    return finish(ob,n,zone,bone)""")
(p/'build_default_draft_v8.py').write_text(s)
(p/'compare_default_v8.py').write_text((p/'compare_default_v7.py').read_text().replace('draft-v7','draft-v8').replace('comparison-v7','comparison-v8'))
