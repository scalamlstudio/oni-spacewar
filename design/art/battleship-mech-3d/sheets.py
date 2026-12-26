import bpy, numpy as np, os
HERE=os.path.dirname(os.path.abspath(__file__))
def sheet(paths, cols, name):
    size=256; gap=24; rows=(len(paths)+cols-1)//cols
    width=cols*size+(cols+1)*gap; height=rows*size+(rows+1)*gap
    pixels=np.empty((height,width,4),dtype=np.float32); pixels[:]=[1,0,1,1]
    for i,path in enumerate(paths):
        image=bpy.data.images.load(os.path.join(HERE,'renders',path), check_existing=False)
        rgba=np.empty(size*size*4,dtype=np.float32); image.pixels.foreach_get(rgba); rgba=rgba.reshape(size,size,4)
        x=gap+(i%cols)*(size+gap); y=height-gap-size-(i//cols)*(size+gap)
        a=rgba[:,:,3:4]; pixels[y:y+size,x:x+size,:3]=rgba[:,:,:3]*a+pixels[y:y+size,x:x+size,:3]*(1-a)
        bpy.data.images.remove(image)
    out=bpy.data.images.new(name,width=width,height=height,alpha=True)
    out.pixels.foreach_set(pixels.ravel()); out.filepath_raw=os.path.join(HERE,name); out.file_format='PNG'; out.save(); bpy.data.images.remove(out)
for look in ('grey','toon'):
    for direction in ('s','se','e','ne','n','sw','w','nw'):
        sheet(['%s-%s-%s.png'%(look,direction,p) for p in ('idle','walk-1','walk-2','walk-3','walk-4')],5,'%s-%s-sheet-v1.png'%(look,direction))
sheet(['shoulder-%s-%s.png'%(v,d) for d in ('front','three-quarter','back') for v in ('rounded','layered','shield')],3,'shoulder-turnaround-v1.png')
