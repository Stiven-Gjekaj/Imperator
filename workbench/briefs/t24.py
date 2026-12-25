import sys;sys.path.insert(0,'workbench/briefs');src=open('workbench/briefs/t14.py').read().split('from lichess')[0];exec(src)
B='/private/tmp/claude-501/s/287471830613/scratchpad/';d=B+'data_lic';shutil.rmtree(d,ignore_errors=True);os.makedirs(d);json.dump({"welcomed":True},open(d+'/settings.json','w'))
a=App(9398,env={'IMPERATOR_DATA':d,'IMPERATOR_SILENT':'1','IMPERATOR_SIZE':'1180x800'})
try:
    time.sleep(2);a.act('Settings','Tab');time.sleep(.5);a.act('Program');time.sleep(.5)
    t=time.time();a.act('Show the licenses','Button');print('open',time.time()-t);time.sleep(.5);a.scroll(-3000);a.shot('lic0');a.act('Report a problem','Button');time.sleep(.5);a.shot('lic1')
finally: a.close()
