import sys;sys.path.insert(0,'workbench/briefs')
from drive import *
a=App()
t=[t for t in a.raw('?')['tools'] if t['name'] in('drag_element',)][0];print(json.dumps(t['inputSchema']['properties'])[-900:])
a.shot('b0')
a.drag('e2','e4');a.click('e7');a.shot('b1');a.click('e5')
a.drag('g1','f3','Right');a.drag('d2','d4','Right',{'shift':True});a.click('c4','Right');time.sleep(.3);a.shot('b2')
a.key('Tab');a.key('Up');a.key('Enter');time.sleep(.1);a.shot('b3')
a.close()
