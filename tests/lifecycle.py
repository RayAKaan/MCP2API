from platform3 import *
out={}
with tempfile.TemporaryDirectory() as tmp:
 d=Path(tmp);cfg=profile(d)
 def wires(n):return (d/(n+'.calls')).read_text().splitlines()
 for op in cli(cfg,'list')['operations']:cli(cfg,'grant',op['id'],op['revision'])
 with Service(cfg) as s:
    ops=s.h.post('search',json={'query':'records'}).json()['candidates']
    assert len(ops)==2
    for x in ops:assert s.h.post('inspect',json={'id':x['id']}).json()['allowed']
    plan=dict(calls=[call('sales','sales',delay=120),call('feedback','feedback',delay=120)],join=['sku','sku'],combine={'expect':8,'sort':'decline','descending':True,'limit':5})
    # Explicitly project the left-side rank in a per-source view before the join.
    plan['calls'][0]['view']=dict(expect=8,unique='sku',sort='decline',descending=True,limit=5)
    plan['combine']={'expect':5}
    out['preview']=s.run(mode='preview',**plan)
    assert not (d/'sales.calls').exists()
    v=s.run(compact=True,**plan);out['answer']=v
    assert [x['left']['decline'] for x in v['result']['rows']]==[15,14,11,9,7]
    assert all(x['left']['sku']==x['right']['sku'] for x in v['result']['rows'])
    assert abs(float(wires('sales')[0].split()[-1])-float(wires('feedback')[0].split()[-1]))<.12
    ev=s.run(mode='evidence',execution=v['receipt']);out['receipt']=ev
    assert ev['coverage']['complete'] and ev['evidence']['events'][-1]['stages'][1]['join']['pairs']==[[0,4],[1,5],[2,6],[3,2],[4,0]]
    (d/'feedback.down').touch()
    x=s.run(mode='start',**plan)['execution']
    failed=s.wait(x,['failed']);assert failed['completed']==[0] and not failed['complete']
    assert s.h.post('run',json={'mode':'result','execution':x}).status_code==422
    assert len(s.run(mode='part',execution=x,index=0)['content'])==1
    out['failure']=failed
    (d/'feedback.down').unlink()
 with Service(cfg) as s:
    assert s.h.post('run',json={'mode':'resume','execution':x}).status_code==422
    s.run(mode='resume',execution=x,confirm_repeat=True)
    out['recovered']=s.wait(x,['complete'])
    assert s.run(mode='result',execution=x)['result']==v['result']
    assert len(wires('sales'))==2
    slow=dict(calls=[call(),call('feedback',delay=1500)],serial=True)
    y=s.run(mode='start',**slow)['execution']
    for _ in range(150):
        if len(wires('feedback'))>=4:break
        time.sleep(.01)
    assert s.run(mode='status',execution=y)['completed']==[0]
 with Service(cfg) as s:
    out['interrupted']=s.wait(y,['interrupted'])
    s.run(mode='resume',execution=y,confirm_repeat=True)
    out['restarted']=s.wait(y,['complete']);assert len(wires('sales'))==3
    z=s.run(mode='start',**slow)['execution'];s.run(mode='cancel',execution=z)
    out['cancelled']=s.wait(z,['cancelled'])
    cli(cfg,'revoke','sales.records')
    for mode in ('result','status','part'):
        assert s.h.post('run',json={'mode':mode,'execution':y,'index':0}).status_code==422
    (d/'feedback.changed').touch()
 drift=next(x for x in cli(cfg,'list')['operations'] if x['id']=='feedback.records')
 assert not drift['allowed'] and 'inputSchema' in drift['drift']['changed'] and y in drift['drift']['affected_runs']
 out['drift']=drift['drift']
(root/'evidence/lifecycle.json').write_text(json.dumps(out,indent=2))
print('Discovery, concurrent top-five join, checkpoint, failure, restart, explicit resume, cancellation, revocation and schema drift passed')
