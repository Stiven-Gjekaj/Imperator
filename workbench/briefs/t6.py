import sys;sys.path.insert(0,'workbench/briefs')
from t5 import *
os.environ['IMPERATOR_SILENT']='1'
def sett(a):
    press(a,'Settings','Tab');time.sleep(1.5);a.shot('d0');roles(a)
    for i,n in enumerate(list(a.buttons('Button'))[:7]):
        try: a.act(n,'Button');time.sleep(.6);a.shot(f'd{i+1}')
        except Exception as e: print(n,e)
def game(a):
    a.act('Library','Tab');time.sleep(.4);a.act('Open a PGN file','Button');time.sleep(1);a.act('Ana','ListItem');time.sleep(.3);a.click('Open');time.sleep(.8);a.shot('e0')
    a.key('Left');a.key('Left');a.key('n');time.sleep(.3);a.shot('e1');a.put('Note','Here Bo wins the queen.');a.act('OK');time.sleep(.3);a.shot('e2')
    a.key('?');time.sleep(.4);a.shot('e3');a.put('Find','copy');time.sleep(.3);a.shot('e4');a.key('Esc')
    a.act('Export','Button');time.sleep(.4);a.shot('e5');roles(a)
def film(a):
    a.act('GIF','Button') if 0 else None
if __name__=='__main__':
    os.environ['IMPERATOR_PICK']=S
    ts=[]
    for f,n,p,pr in ((sett,'set',9341,{}),(game,'game',9342,{'name':'Ana','scheme':2})):
        if len(sys.argv)<2 or n in sys.argv[1:]:
            try: run(n,p,pr,f)
            except Exception as e: print(n,'FAIL',repr(e)[:300])
