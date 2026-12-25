import sys;sys.argv=['x'];src=open('workbench/briefs/t12.py').read().split('ts=[')[0];exec(src)
a,d=start('drill',9380,{})
try:
    time.sleep(4);home(a)
    for r in ('Button','ListItem','Switch'):
        try: print(r,[k for k in a.buttons(r)][:40])
        except KeyError: print(r,'none')
    a.scroll(900);time.sleep(.3);a.shot('tr_dr0')
    for _ in range(3):
        try: a.act('The bridge');break
        except KeyError: a.scroll(900)
    time.sleep(1.5);a.shot('tr_dr1')
finally: a.close()
