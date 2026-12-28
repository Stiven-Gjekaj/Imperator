# The rating in brackets: the new game, a game, the screen player, and the settings.
src=open('workbench/briefs/t26.py').read().split('a=App(')[0].replace('data_persona','data_rating');exec(src)
json.dump({"welcomed":True,"side":0,"human_time":False,"level":2000},open(d+'/settings.json','w'))
def brackets(): return [k for k in texts(a) if '(' in k]
a=App(9396,env={'IMPERATOR_DATA':d,'IMPERATOR_SILENT':'1','IMPERATOR_SCREEN':'black'})
try:
    time.sleep(3);a.act('Play','Tab');time.sleep(.5);a.shot('r0');print('new game',brackets())
    [a.scroll(900) for _ in range(3)];time.sleep(.3);print('below',brackets());a.act('Play','Button');time.sleep(1.5);a.shot('r1');print('game',brackets())
    a.act('Screen player','Tab');time.sleep(.5);a.scroll(500);time.sleep(.3);a.shot('r2');print('screen',brackets())
except Exception as e: print('FAIL',repr(e)[:500]);a.shot('r_fail')
finally: a.close()
