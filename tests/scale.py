from platform3 import *
import resource
report={'catalogues':[],'workflows':[],'pages':[]}
with tempfile.TemporaryDirectory() as tmp:
 d=Path(tmp)
 for n in [5,50,250,1000,5000]:
    path=d/str(n);path.mkdir()
    cfg=profile(path,('sales',),n)
    t=time.perf_counter()
    with Service(cfg) as s:
        cold=(time.perf_counter()-t)*1000
        t=time.perf_counter()
        key='sales.item_'+str(n-1)
        v=s.h.post('search',json=dict(query=key)).raise_for_status().json()
        assert v['candidates'][0]['id']==key,v
        report['catalogues'].append(dict(tools=n,cold_ms=cold,warm_search_ms=(time.perf_counter()-t)*1000))
        print(report['catalogues'][-1],flush=True)
 cfg=profile(d)
 with Service(cfg) as s:
    for n in [1,2,5,10,20]:
        for serial in (True,False):
            t=time.perf_counter()
            v=s.run(calls=[call(('sales','feedback')[i%2],delay=10) for i in range(n)],serial=serial)
            assert v['receipt']['returned']==n
            report['workflows'].append(dict(n=n,serial=serial,ms=(time.perf_counter()-t)*1000))
    v=s.run(calls=[call(case='payload',size=10*1024*1024)])
    assert len(json.loads(v['result']['content'][0]['text'])[0]['data'])==10*1024*1024
    report['ten_mib']=v['receipt']
    # Measure page processing in a separate service so a 10 MiB response cannot mask peak memory.
 with Service(cfg,port=18357) as s:
    for n in [100,1000,10000,100000,1000000]:
        size=min(10000,n)
        plan=dict(calls=[dict(**call(case='rows',size=size,offset=0),view=dict(sort='score',descending=True,limit=5,expect=n))],pages=dict(offset='offset',size=size,total=n))
        t=time.perf_counter();v=s.run(**plan)
        ms=(time.perf_counter()-t)*1000
        expected=sorted(range(min(5*997,n)),key=lambda i:-(i*37%997))[:5]
        assert [x['id'] for x in v['result']['rows']]==expected and v['result']['input']==n
        ev=s.run(mode='evidence',execution=v['receipt']['id'])
        assert sum(a.get('validated',0) for a in ev['evidence']['events'])==n
        report['pages'].append(dict(n=n,size=size,ms=ms,answer=v['result'],receipt=v['receipt']))
        print(n,ms,flush=True)
        if n==10000:
            plan['calls'][0]['view']={'aggregate':'sum:id','expect':n}
            assert s.run(**plan)['result']['value']==n*(n-1)//2
    plan['calls'][0]['args']['case']='short'
    assert s.h.post('run',json=plan).status_code==422
    report['short_page_rejected']=True
    before=s.run(mode='preview',calls=[call()])['steps'][0]['history']
    assert s.h.post('call',json=call(case='rate')).status_code==422
    after=s.run(mode='preview',calls=[call()])['steps'][0]['history']
    print(before,after,flush=True)
    assert after['limit']<before['limit'] and after['rate_limits']==1
    report['adaptive']=[before,after]
    for _ in range(16):assert s.h.post("call",json=call()).status_code==200
    recovered=s.run(mode="preview",calls=[call()])["steps"][0]["history"]
    assert after["limit"]<recovered["limit"]<=4
    report["adaptive"].append(recovered)
    try:
        report['service_status']=[x for x in Path(f'/proc/{s.p.pid}/status').read_text().splitlines() if x.startswith(('VmHWM','VmRSS'))]
    except OSError:pass
report['child_stats']={k:getattr(resource.getrusage(resource.RUSAGE_CHILDREN),k) for k in ['ru_utime','ru_stime','ru_maxrss']}
(root/'evidence/scale.json').write_text(json.dumps(report,indent=1))
