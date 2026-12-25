exec(open('workbench/briefs/budget.py').read())
def foot(p):
    o=subprocess.run(['footprint','-p',str(p)],capture_output=True,text=True).stdout
    return [l.strip() for l in o.splitlines() if 'phys_footprint' in l]
def kids(p): return [int(x) for x in subprocess.run(['pgrep','-P',str(p)],capture_output=True,text=True).stdout.split()]
d=fresh('bud9');a=App(9445,env={'IMPERATOR_DATA':d,'IMPERATOR_MODELS':M,'IMPERATOR_SILENT':'1'});time.sleep(3)
try:
    a.act('Watch bots','RadioButton');
    a.put('Level','2800') if 'Level' in a.buttons('TextInput') else None
    s=a.buttons('Slider');print(list(s))
    for k,(h,e) in s.items(): print(k,a.call2('set_element_value',{'elementHandle':h,'value':'2800'}).get('isError'))
    for _ in range(6): a.scroll(400)
    a.act('Start','Button');time.sleep(25);a.shot('b9')
    print(foot(a.p.pid));[print('stockfish',foot(k),ps(k)[0]/1024) for k in kids(a.p.pid)]
except Exception as e: print('FAIL',repr(e)[:600]);a.shot('b9')
finally: a.close()
