exec(open('workbench/briefs/budget.py').read())
def foot(p): 
    o=subprocess.run(['footprint','-p',str(p)],capture_output=True,text=True).stdout
    return o[:2500]
for m,port in ((M,9434),(os.path.abspath('models'),9435)):
    a=App(port,env={'IMPERATOR_DATA':fresh('bud'),'IMPERATOR_MODELS':m});time.sleep(4);print(foot(a.p.pid))
    a.close()
