from PIL import Image, ImageDraw, ImageFont
from pathlib import Path
p=Path(__file__).resolve().parent
views=['front','threequarter','side','back','rearquarter']
poses=['idle','fly','dash','fire','hit','down']
out=Image.new('RGB',(1500,1980),'#dddddd'); draw=ImageDraw.Draw(out)
font=ImageFont.truetype('/System/Library/Fonts/Helvetica.ttc',16)
for row,pose in enumerate(poses):
 for col,view in enumerate(views):
  img=Image.open(p/f'meshy-pose-v25-{pose}-{view}.png').convert('RGBA')
  img.thumbnail((290,290),Image.Resampling.LANCZOS)
  out.paste(img,(col*300+5,row*330+35),img)
  draw.text((col*300+8,row*330+8),f'{pose.upper()} / {view.upper()} / FRAME 12',font=font,fill='black')
out.save(p/'meshy-pose-board-v25.png')
