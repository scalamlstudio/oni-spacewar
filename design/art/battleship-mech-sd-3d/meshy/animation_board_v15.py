from PIL import Image, ImageDraw, ImageFont
from pathlib import Path
p=Path(__file__).resolve().parent
names=['idle','fly','dash','fire','hit','down']; frames=[1,12,24]
board=Image.new('RGB',(1200,2460),'#dddddd'); draw=ImageDraw.Draw(board)
font=ImageFont.truetype('/System/Library/Fonts/Helvetica.ttc',18)
for row,name in enumerate(names):
    for col,frame in enumerate(frames):
        img=Image.open(p/f'meshy-animation-v15-{name}-{frame}.png').convert('RGBA')
        img.thumbnail((390,390),Image.Resampling.LANCZOS)
        board.paste(img,(col*400+5,row*410+20),img)
        draw.text((col*400+10,row*410+3),f'{name.upper()} — FRAME {frame}',fill='#222222',font=font)
board.save(p/'meshy-animation-board-v15.png')
