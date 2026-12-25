# The screen player on a board in memory: learn the board, then play.
import sys;sys.path.insert(0,'workbench/briefs');src=open('workbench/briefs/t14.py').read().split('from lichess')[0];exec(src)
exec(open('workbench/briefs/t14.py').read().split('import Fake')[1].split('f=Fake(')[0])
d='/private/tmp/claude-501/s/287471830613/scratchpad/data_sc';shutil.rmtree(d,ignore_errors=True);os.makedirs(d);json.dump({"welcomed":True,"sc_speed":5.0,"sc_clock":0,"sc_white":2000},open(d+'/settings.json','w'))
a=App(9392,env={'IMPERATOR_DATA':d,'IMPERATOR_SILENT':'1','IMPERATOR_SCREEN':'black'})
try:
    time.sleep(3);a.act('Screen player','Tab');time.sleep(.5);a.shot('sc0')
    a.act('Learn a different','Button');a.shot('sc1');a.act('Take the picture','Button');time.sleep(1.2);a.shot('sc2')
    print('seen',until(lambda:any(k.startswith('Try again') for k in a.buttons()),15));time.sleep(.3);a.shot('sc3')
    a.act('The boards are equal','Button');a.put('The name','My board');a.shot('sc4');a.act('Save','Button');time.sleep(.4);a.shot('sc5');print(os.listdir(d+'/boards'))
    a.scroll(900);a.act('Each player','Switch');a.act('Start','Button');time.sleep(6);a.shot('sc6')
    w=a.call('list_windows')['windowHandles'];print(len(w),'windows');m=a.w;a.w=[x for x in w if x!=m][0];a.shot('sc7');a.w=m
    a.act('Pause','Button');time.sleep(.6);a.shot('sc8');t0=texts(a);time.sleep(2);print('still',t0==texts(a));a.act('Continue','Button')
    over=lambda:any('game is over' in k for k in texts(a))
    print('over',until(over,110,'end'));a.shot('sc9');a.act('Stop','Button');time.sleep(.7);a.shot('sc10')
    a.scroll(-3000);a.act('Delete this','Button');time.sleep(.4);a.shot('sc11');a.act('Undo','Button');time.sleep(.4);print(os.listdir(d+'/boards'))
except Exception as e: print('FAIL',repr(e)[:500]);a.shot('sc_fail');print(texts(a)[-60:])
finally: a.close()
