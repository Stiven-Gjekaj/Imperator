# A large text of the system on each page, and the words for a screen reader.
import sys;sys.path.insert(0,'workbench/briefs');src=open('workbench/briefs/t14.py').read().split('from lichess')[0];exec(src)
d='/private/tmp/claude-501/s/287471830613/scratchpad/data_big';shutil.rmtree(d,ignore_errors=True);os.makedirs(d);json.dump({"welcomed":True},open(d+'/settings.json','w'))
a=App(9394,env={'IMPERATOR_DATA':d,'IMPERATOR_SILENT':'1','IMPERATOR_SCALE':'1.6'})
try:
    time.sleep(2);a.shot('bg0')
    for n,p in enumerate(['Library','Training','Play a friend','Lichess bot','Screen player','Settings']): a.act(p,'Tab');time.sleep(.3);a.shot(f'bg{n+1}')
    a.act('Play','Tab');a.act('Two people','RadioButton');a.act('Play','Button');time.sleep(1)
    a.drag('e2','e4');time.sleep(.4);a.drag('d7','d5');time.sleep(.4);a.drag('e4','d5');time.sleep(.5);a.shot('bg7')
    print([k for k in a.buttons('Text') if 'pawn' in k])
    for k in ['Tab']*1: a.key(k)
except Exception as e: print('FAIL',repr(e)[:500])
finally: a.close()
