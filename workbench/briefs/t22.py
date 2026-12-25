import sys;sys.path.insert(0,'workbench/briefs');src=open('workbench/briefs/t14.py').read().split('from lichess')[0];exec(src)
d='/private/tmp/claude-501/s/287471830613/scratchpad/data_nar'
a=App(9397,env={'IMPERATOR_DATA':d,'IMPERATOR_SILENT':'1','IMPERATOR_SIZE':'800x520'})
time.sleep(2);a.shot('dr0');a.close()
