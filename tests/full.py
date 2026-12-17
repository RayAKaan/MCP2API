from platform3 import *
import statistics,random,hashlib
old=Path(sys.argv[1]).resolve()
assert hashlib.sha256(old.read_bytes()).hexdigest()=='fc283c768a57fa81d78d13dbcb818d7bf7c83e30df7e9d822c4ebc371b1cbec0'
rng=random.Random(304)
records={}
with tempfile.TemporaryDirectory() as tmp:
 d=Path(tmp)
 a=d/'a';b=d/'b';a.mkdir();b.mkdir()
 with Service(profile(a,exe=old),18361,exe=old) as before,Service(profile(b),18362) as after:
    for n in [100,10000,100000]:
        spec=dict(**call(case='rows',size=n,offset=0),view={'sort':'score','descending':True,'limit':5,'expect':n})
        rows=sorted(range(n),key=lambda i:-(i*37%997))[:5]
        pair=[('v03',before),('v04',after)]
        for round in range(17):
            rng.shuffle(pair)
            for ver,s in pair:
                t=time.perf_counter()
                v=s.h.post('call',json=spec).raise_for_status().json()
                ms=(time.perf_counter()-t)*1000
                assert isinstance(v['receipt'],dict) and v['receipt']['ok']
                assert [r['id'] for r in v['result']['rows']]==rows and v['result']['input']==n
                if round>=2:records.setdefault(ver+'/'+str(n),[]).append(ms)
        print(n,[statistics.median(records[k+'/'+str(n)]) for k in ['v03','v04']],flush=True)
    for n in [2,5,10,20]:
        calls=[call(('sales','feedback')[i%2],delay=10) for i in range(n)]
        for trial in range(11):
            arms=[True,False];rng.shuffle(arms)
            for serial in arms:
                t=time.perf_counter()
                v=after.run(calls=calls,serial=serial)
                ms=(time.perf_counter()-t)*1000
                assert v['receipt']['returned']==n and all(json.loads(row['content'][0]['text'])==[{'id':42}] for row in v['result'])
                if trial:records.setdefault(('serial' if serial else 'auto')+'/'+str(n),[]).append(ms)
(root/'evidence/full.json').write_text(json.dumps(records,indent=1))
