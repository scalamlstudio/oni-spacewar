"""Assemble rendered stills and animation previews; requires Pillow."""
from pathlib import Path
from PIL import Image
P=Path(__file__).resolve().parent
def backdrop(im):
 im=im.convert('RGBA'); bg=Image.new('RGBA',im.size,'#23323d');bg.alpha_composite(im);return bg.convert('RGB')
sheet=Image.new('RGBA',(1920,480))
for i,n in enumerate(['front','three-quarter','side','back']):
 im=Image.open(P/f'pilot-{n}-v1.png');sheet.alpha_composite(im,(i*480,0))
sheet.save(P/'pilot-turnaround-v1.png')
for clip in ['idle','walk','interact']:
 frames=[backdrop(Image.open(f)) for f in sorted((P/clip).glob('*.png'))]
 frames[0].save(P/f'pilot-{clip}-v1.gif',save_all=True,append_images=frames[1:],duration=83,loop=0,disposal=2)
idle=[backdrop(Image.open(f)) for f in sorted((P/'idle').glob('*.png'))]
walk=[backdrop(Image.open(f)) for f in sorted((P/'walk').glob('*.png'))]
frames=[]
for i in range(len(idle)):
 im=Image.new('RGB',(640,320),'#23323d');im.paste(idle[i],(0,0));im.paste(walk[i%len(walk)],(320,0));frames.append(im)
frames[0].save(P/'pilot-idle-walk-v1.gif',save_all=True,append_images=frames[1:],duration=83,loop=0,disposal=2)
