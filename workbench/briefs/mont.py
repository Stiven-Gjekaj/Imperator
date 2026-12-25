import sys
from PIL import Image
S='/private/tmp/claude-501/s/287471830613/scratchpad/'
i=[Image.open(S+x+'.png').convert('RGB') for x in sys.argv[2:]];w,h=i[0].size;r=(len(i)+1)//2
o=Image.new('RGB',(w*2,h*r))
for n,x in enumerate(i): o.paste(x,((n%2)*w,(n//2)*h))
o.save(S+sys.argv[1]+'.png')
