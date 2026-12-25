# The screen player continues from a board where White already moved.
import sys;sys.path.insert(0,'workbench/briefs');src=open('workbench/briefs/t14.py').read().split('from lichess')[0];exec(src)
exec(open('workbench/briefs/t14.py').read().split('import Fake')[1].split('f=Fake(')[0])
S='/private/tmp/claude-501/s/287471830613/scratchpad/';d=S+'data_scan';shutil.rmtree(d,ignore_errors=True);os.makedirs(d)
shutil.copytree(S+'data_sc/boards',d+'/boards');json.dump({"welcomed":True,"sc_speed":5.0,"sc_clock":0,"sc_black":2000,"sc_side":1,"sc_board":"My board"},open(d+'/settings.json','w'))
a=App(9393,env={'IMPERATOR_DATA':d,'IMPERATOR_SILENT':'1','IMPERATOR_SCREEN':'white'})
try:
    time.sleep(3);a.act('Screen player','Tab');time.sleep(.5);a.scroll(900);a.shot('scan0')
    a.act('Each player','Switch');a.act('Start','Button');time.sleep(5);a.scroll(-3000);a.shot('scan1')
    print(len(a.call('list_windows')['windowHandles']),'windows');print([k for k in texts(a) if 'moves next' in k or '...' in k][:14])
    a.act('Pause','Button');time.sleep(.6);t0=texts(a);time.sleep(2);print('still',t0==texts(a));a.act('Continue','Button');time.sleep(1.5);print('goes on',t0!=texts(a))
    a.act('Stop','Button');time.sleep(.7);print('stopped',[k for k in texts(a) if 'stopped' in k][:1])
    # Again, now in the middle of the game.
    a.scroll(900);a.act('Each player','Switch');a.act('Start','Button');time.sleep(5);a.scroll(-3000);a.shot('scan2')
    print([k for k in texts(a) if 'moves next' in k or '...' in k][:14])
except Exception as e: print('FAIL',repr(e)[:500]);a.shot('scan_fail');print(texts(a)[-40:])
finally: a.close()
