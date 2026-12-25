# Each page in the narrowest window.
import sys;sys.path.insert(0,'workbench/briefs');src=open('workbench/briefs/t14.py').read().split('from lichess')[0];exec(src)
d='/private/tmp/claude-501/s/287471830613/scratchpad/data_dark';shutil.rmtree(d,ignore_errors=True);os.makedirs(d);json.dump({"welcomed":True,"scheme":2},open(d+'/settings.json','w'))
a=App(9395,env={'IMPERATOR_DATA':d,'IMPERATOR_SILENT':'1','IMPERATOR_SIZE':sys.argv[1] if len(sys.argv)>1 else '1180x800'})
try:
    time.sleep(2);a.shot('dk0')
    for n,p in enumerate(['Library','Training','Play a friend','Lichess bot','Screen player','Settings']): a.act(p,'Tab');time.sleep(.3);a.shot(f'dk{n+1}')
    a.act('Play','Tab');a.act('Two people','RadioButton');a.act('Play','Button');time.sleep(1)
    a.drag('e2','e4');time.sleep(.4);a.drag('d7','d5');time.sleep(.5);a.shot('dk7')
    a.act('Resign','Button');time.sleep(.3);a.shot('dk8');a.key('Enter');time.sleep(.5);a.shot('dk9')
except Exception as e: print('FAIL',repr(e)[:500])
finally: a.close()
