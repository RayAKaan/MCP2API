"""Loopback fixtures. One JSON-RPC message per line. Only synthetic data."""
import json,sys,time,os
from pathlib import Path
name=sys.argv[1];d=Path(sys.argv[2]);num=int(sys.argv[3]) if len(sys.argv)>3 else 1
def records(a):
    case=a.get('case','tiny')
    with open(d/(name+'.calls'),'a') as f:print(case, a.get('offset',0),time.monotonic(),file=f)
    if (d/(name+'.down')).exists():os._exit(17)
    time.sleep(a.get('delay',0)/1000)
    if case=='rate':return {'isError':True,'content':[{'type':'text','text':'429 rate limit'}]}
    if case=='orders':
        rows=[dict(customer='C'+str(i%997),amount=i%37-4,paid=i%3!=0,pad='x'*48) for i in range(a['size'])]
    elif case=='overflow':rows=[dict(customer='a',amount=2**62,paid=True)]*2
    elif case=='sales':
        # Two consecutive 15-day windows ending 2026-12-15. Stable upstream row IDs.
        rows=[]
        for i in range(8):
            old=100+i;new=old-[7,3,9,1,15,14,11,-3][i]
            rows.append({'source':'sale-'+str(i),'sku':(' p'+str(i)+' ').strip().upper(),'previous':old,'recent':new,'decline':old-new})
    elif case=='feedback':
        rows=[{'source':'ticket-'+str(i),'sku':'P'+str(i),'complaints':i+1} for i in range(8)]
    elif case in ('rows','short'):
        offset=a.get('offset',0);size=a['size']-int(case=='short' and offset>0)
        rows=[dict(id=i,score=(i*37)%997) for i in range(offset,offset+size)]
    elif case=='payload':rows=[{'data':'x'*a['size']}]
    else:rows=[{'id':42}]
    return {'content':[{'type':'text','text':json.dumps(rows,separators=(',',':'))}]}
for line in sys.stdin:
    q=json.loads(line);m=q['method']
    if 'id' not in q:continue
    if m=='initialize':res=dict(protocolVersion='2025-11-25',capabilities={'tools':{'listChanged':True}},serverInfo=dict(name=name,version='1'))
    elif m=='tools/list':
        with open(d/(name+'.lists'),'a') as f:print('list',file=f)
        schema=dict(type='object',properties={k:dict(type='integer',minimum=0) for k in ['delay','size','offset']})
        schema['properties']['case']={'type':'string'}
        if (d/(name+'.changed')).exists():schema['required']=['case']
        res={'tools':[dict(name='records' if not i else f'item_{i}',description='Read '+name+' records',inputSchema=schema,annotations=dict(readOnlyHint=True)) for i in range(num)]}
        if (d/'ttl').exists():res.update(ttlMs=int((d/'ttl').read_text()),cacheScope='private')
    elif m=='tools/call':
        res=records(q['params'].get('arguments',{}))
        if (d/'signal').exists():
            (d/(name+'.changed')).touch()
            print(json.dumps({'jsonrpc':'2.0','method':'notifications/tools/list_changed'}),flush=True)
    else:continue
    print(json.dumps(dict(jsonrpc='2.0',id=q['id'],result=res),separators=(',',':')),flush=True)
