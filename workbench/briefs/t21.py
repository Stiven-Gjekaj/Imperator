# A backup of all data, a restore, and its undo.
import sys;sys.path.insert(0,'workbench/briefs');src=open('workbench/briefs/t14.py').read().split('from lichess')[0];exec(src)
S='/private/tmp/claude-501/s/287471830613/scratchpad/';d=S+'data_bak';shutil.rmtree(d,ignore_errors=True);os.makedirs(d+'/boards/wood');open(d+'/boards/wood/white-king.png','w').write('x')
json.dump({"welcomed":True,"scheme":2,"board":"walnut"},open(d+'/settings.json','w'))
f=S+'all.imperator'
if os.path.exists(f): os.remove(f)
a=App(9396,env={'IMPERATOR_DATA':d,'IMPERATOR_SILENT':'1','IMPERATOR_PICK':f})
st=lambda: {k:v for k,v in json.load(open(d+'/settings.json')).items() if k in('scheme','board')}
try:
    time.sleep(2);a.act('Library','Tab');a.act('Save all data','Button');time.sleep(1);print('backup',os.path.getsize(f),st())
    a.act('Settings','Tab');time.sleep(.3);a.act('Light','RadioButton');a.act('Forest');time.sleep(.5);os.remove(d+'/boards/wood/white-king.png');print('changed',st())
    a.act('Library','Tab');a.act('Read all data','Button');time.sleep(.5);a.shot('bk0');a.key('Enter');time.sleep(1.5)
    print('restored',st(),os.path.exists(d+'/boards/wood/white-king.png'));a.act('Settings','Tab');time.sleep(.3);a.shot('bk1')
    a.act('Undo','Button');time.sleep(1.5);print('undo',st(),os.path.exists(d+'/boards/wood/white-king.png'));a.shot('bk2')
except Exception as e: print('FAIL',repr(e)[:500])
finally: a.close()
