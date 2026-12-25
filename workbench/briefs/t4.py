import sys,shutil,json;sys.path.insert(0,'workbench/briefs')
from drive import *
B='/private/tmp/claude-501/s/287471830613/scratchpad/'
def run(n,port,prefs,work):
    d=B+'data_'+n;shutil.rmtree(d,ignore_errors=True);os.makedirs(d);json.dump(dict({"welcomed":True},**prefs),open(d+'/settings.json','w'))
    a=App(port,env={'IMPERATOR_DATA':d})
    try: time.sleep(4);work(a)
    finally: a.close()
def watch(a):
    a.click('Start');time.sleep(12);a.shot('w0')
def more(a):
    a.click('More choices');time.sleep(.3);a.shot('w1');print(sorted(a.buttons('RadioButton')) or a.raw('?')['tools'][0]['name'])
if __name__=='__main__':
    run('w',9322,{'mode':2,'level':1500,'other_level':2600,'human_time':False,'scheme':2},watch)
    run('m',9323,{},more)
