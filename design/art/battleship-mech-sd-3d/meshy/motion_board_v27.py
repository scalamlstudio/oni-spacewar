from PIL import Image, ImageDraw, ImageFont
from pathlib import Path
p=Path(__file__).resolve().parent
poses=['idle','fly','dash','fire','hit','down']; frames=[6,12,18]
out=Image.new('RGB',(900,1980),'#dddddd'); draw=ImageDraw.Draw(out)
font=ImageFont.truetype('/System/Library/Fonts/Helvetica.ttc',17)
for row,pose in enumerate(poses):
 for col,frame in enumerate(frames):
  img=Image.open(p/f'meshy-motion-v27-{pose}-{frame}.png').convert('RGBA')
  img.thumbnail((290,290),Image.Resampling.LANCZOS)
  out.paste(img,(col*300+5,row*330+35),img)
  draw.text((col*300+8,row*330+8),f'{pose.upper()} / FRAME {frame}',font=font,fill='black')
out.save(p/'meshy-motion-board-v27.png')
