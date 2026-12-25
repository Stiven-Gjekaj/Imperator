import json
a=json.load(open('tests/fixtures/boards/boards.json'))
n=tie=bad=0
for x in a:
    w=0;b=0
    for r,row in enumerate(x['board'].split('/')):
        rank=7-r
        for c in row:
            if c=='P': w+=rank-1; b+=max(6-rank,0)
            if c=='p': w+=6-rank; b+=max(rank-1,0)
    # w: true orientation, b: turned
    n+=1
    if w*2+6<b: pass
    elif b*2+6<w: bad+=1
    else: tie+=1; print(x['board'],w,b)
print(n,'ok',n-tie-bad,'tie',tie,'wrong',bad)
