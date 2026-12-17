from platform3 import *
def group(n=100):
 return dict(calls=[call(case='orders',size=n)],group=dict(key='customer',sum='amount',filter=['paid',True],limit=5))
def oracle(n):
 a={}
 for i in range(n):
    if i%3:
        k='C'+str(i%997);r=a.setdefault(k,dict(key=k,count=0,total=0))
        r['count']+=1;r['total']+=i%37-4
 return sorted(a.values(),key=lambda x:(-x['total'],x['key']))[:5]
if __name__=='__main__':
 with tempfile.TemporaryDirectory() as tmp:
    d=Path(tmp);cfg=profile(d,('sales',))
    with Service(cfg,18381) as s:
        for n in [0,1,8,94,1000,10000]:
            plan=group(n)
            assert s.run(mode='preview',**plan)['strategy']=='group'
            v=s.run(**plan)['result'];assert v['rows']==oracle(n) and v['input']==n and v['truncated']==(v['groups']>5)
            plan['group']['materialize']=True
            assert s.run(**plan)['result']==v
        for bad in [dict(limit=129),dict(limit=0),dict(sum='customer'),dict(sum='pad'),dict(filter=['missing',1])]:
            plan=group();plan['group'].update(bad)
            assert s.h.post('run',json=plan).status_code==422
        for case in ['tiny','overflow']:
            plan=group();plan['calls'][0]['args']['case']=case
            assert s.h.post('run',json=plan).status_code==422
        x=s.run(mode='start',**group())['execution'];s.wait(x,['complete'])
        rows=[];i=0
        while i!=None:
            page=s.run(mode='slice',execution=x,cursor=i,size=2)
            rows+=page['rows'];i=page['next'];assert page['remaining']==5-len(rows) and page['source_truncated']
        assert rows==oracle(100)
        cli(cfg,'revoke','sales.records')
        assert s.h.post('run',json=dict(mode='slice',execution=x)).status_code==422
        print('group parity, overflow, validation, cursor and revocation passed')
 with tempfile.TemporaryDirectory() as tmp:
    d=Path(tmp);cfg=profile(d,('sales',))
    def count():return len((d/'sales.lists').read_text().splitlines())
    (d/'ttl').write_text('600')
    with Service(cfg,18381) as s:
        n=count()
        for _ in range(5):assert s.h.post('call',json=call()).status_code==200
        assert count()==n
        time.sleep(.75)
        s.h.get('tools').raise_for_status()
        assert count()==n+1,(n,count())
        (d/'signal').touch();s.h.post('call',json=call());time.sleep(.06)
        assert s.h.post('call',json=call()).status_code==422 and count()==n+2
        assert len((d/'sales.calls').read_text().splitlines())==6
        print('five fresh reads, zero repeat lists, TTL expiration and list_changed revision refusal passed')
