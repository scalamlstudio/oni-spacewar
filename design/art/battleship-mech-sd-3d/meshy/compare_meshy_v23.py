from PIL import Image, ImageDraw, ImageFont
from pathlib import Path
p=Path(__file__).resolve().parent
refdir=p.parent
views=['front','threequarter','side','back','rearquarter']
canvas=Image.new('RGB',(800,2200),(225,225,225))
d=ImageDraw.Draw(canvas)
font=ImageFont.truetype('/System/Library/Fonts/Helvetica.ttc',19)
for i,name in enumerate(views):
 y=i*440
 ref=Image.open(refdir/f'default-reference-{name}-v3.png').convert('RGB')
 ref.thumbnail((360,390),Image.Resampling.LANCZOS)
 canvas.paste(ref,((400-ref.width)//2,y+35+(390-ref.height)//2))
 model=Image.open(p/f'meshy-draft-v23-{name}.png').convert('RGBA')
 model=model.crop(model.getchannel('A').getbbox())
 model.thumbnail((350,365),Image.Resampling.LANCZOS)
 canvas.paste(model,(400+(400-model.width)//2,y+390-model.height),model)
 title=name.replace('threequarter','three-quarter front').replace('rearquarter','three-quarter back').upper()
 d.text((12,y+5),title+' - CONCEPT',font=font,fill=(30,30,30))
 d.text((412,y+5),title+' - DRAFT MODEL',font=font,fill=(30,30,30))
 d.line((0,y,800,y),fill=(170,170,170),width=2)
d.line((400,0,400,2200),fill=(170,170,170),width=2)
canvas.save(p/'meshy-comparison-v23.png')
