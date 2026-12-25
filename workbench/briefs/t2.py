import sys,shutil;sys.path.insert(0,'workbench/briefs')
from drive import *
d='/private/tmp/claude-501/s/287471830613/scratchpad/data2';shutil.rmtree(d,ignore_errors=True)
a=App(env={'IMPERATOR_DATA':d})
time.sleep(4);a.shot('g0');print(list(a.buttons()))
a.close()
